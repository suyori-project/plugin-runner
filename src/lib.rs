//! Multi-plugin ConnectRPC host mounting official public Suyori plugins in one process.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

use std::collections::BTreeSet;
use std::future::Future;
use std::net::SocketAddr;
use std::path::Path;

use serde::{Deserialize, Serialize};
use suyori_contracts::connectrpc::{Router, Server};
use thiserror::Error;
use tokio::sync::watch;

/// Errors raised while loading runner configuration or starting plugin listeners.
#[derive(Debug, Error)]
pub enum RunnerError {
    /// Failed reading runner YAML configuration from disk.
    #[error("failed reading runner config `{path}`: {source}")]
    Io {
        /// Config file path.
        path: String,
        /// Underlying IO error.
        #[source]
        source: std::io::Error,
    },

    /// Failed parsing runner YAML configuration.
    #[error("invalid runner YAML configuration: {0}")]
    Yaml(#[from] serde_norway::Error),

    /// Declarative runner configuration invariant failure.
    #[error("invalid runner configuration: {0}")]
    InvalidConfig(String),

    /// Individual plugin failed to initialize from its configuration/environment.
    #[error("failed initializing plugin `{plugin}`: {detail}")]
    PluginInit {
        /// Plugin identifier.
        plugin: String,
        /// Error detail.
        detail: String,
    },

    /// Listener bind error.
    #[error("failed binding plugin `{plugin}` on `{addr}`: {detail}")]
    Bind {
        /// Plugin identifier.
        plugin: String,
        /// Requested socket address.
        addr: SocketAddr,
        /// Error detail.
        detail: String,
    },
}

/// Official public plugin kinds mountable by `suyori-plugin-runner`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OfficialPluginKind {
    /// OpenID Connect and SCIM 2.0 identity plugin.
    IdentityOidc,
    /// AniList library synchronization plugin.
    LibraryAnilist,
    /// Simkl library synchronization plugin.
    LibrarySimkl,
    /// Trakt library synchronization plugin.
    LibraryTrakt,
    /// MyAnimeList library synchronization plugin.
    LibraryMal,
    /// AniList metadata, catalog, and recommendation plugin.
    MetadataAnilist,
    /// AniDB metadata and episode plugin.
    MetadataAnidb,
    /// TMDB metadata and catalog plugin.
    MetadataTmdb,
    /// TVDB metadata plugin.
    MetadataTvdb,
    /// External ID and episode-offset mapping plugin.
    MappingIds,
    /// Declarative release scoring rule-pack intelligence plugin.
    IntelRules,
    /// Prowlarr generic indexer plugin.
    IndexerProwlarr,
    /// Generic Torznab indexer plugin.
    IndexerTorznab,
    /// Generic Newznab indexer plugin.
    IndexerNewznab,
    /// Generic HTTP/HTTPS streaming source plugin.
    SourceHttp,
    /// Generic NNTP-over-TLS streaming source plugin.
    SourceNntp,
    /// Local filesystem read-only storage plugin.
    StorageLocal,
    /// OpenSubtitles subtitle provider plugin.
    SubtitlesOpensubtitles,
    /// AniSkip intro/outro/recap segment enrichment plugin.
    EnrichmentAniskip,
    /// Generic HMAC-signed HTTP webhook notification plugin.
    NotifyWebhook,
    /// Optional Discord activity presence plugin.
    PresenceDiscord,
}

impl OfficialPluginKind {
    /// Canonical plugin manifest identifier.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::IdentityOidc => "identity_oidc",
            Self::LibraryAnilist => "library_anilist",
            Self::LibrarySimkl => "library_simkl",
            Self::LibraryTrakt => "library_trakt",
            Self::LibraryMal => "library_mal",
            Self::MetadataAnilist => "metadata_anilist",
            Self::MetadataAnidb => "metadata_anidb",
            Self::MetadataTmdb => "metadata_tmdb",
            Self::MetadataTvdb => "metadata_tvdb",
            Self::MappingIds => "mapping_ids",
            Self::IntelRules => "intel_rules",
            Self::IndexerProwlarr => "indexer_prowlarr",
            Self::IndexerTorznab => "indexer_torznab",
            Self::IndexerNewznab => "indexer_newznab",
            Self::SourceHttp => "source_http",
            Self::SourceNntp => "source_nntp",
            Self::StorageLocal => "storage_local",
            Self::SubtitlesOpensubtitles => "subtitles_opensubtitles",
            Self::EnrichmentAniskip => "enrichment_aniskip",
            Self::NotifyWebhook => "notify_webhook",
            Self::PresenceDiscord => "presence_discord",
        }
    }
}

/// Single plugin listener entry inside [`RunnerConfig`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunnerPluginEntry {
    /// Official public plugin kind to mount.
    pub kind: OfficialPluginKind,
    /// Dedicated TCP socket bind address (e.g. `0.0.0.0:8101`).
    pub listen: String,
    /// Optional enable toggle (defaults to `true`).
    #[serde(default = "default_true")]
    pub enabled: bool,
}

/// Top-level declarative `suyori-plugin-runner` configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunnerConfig {
    /// Enabled official plugins and their listen addresses.
    pub plugins: Vec<RunnerPluginEntry>,
}

impl RunnerConfig {
    /// Load and validate a [`RunnerConfig`] YAML file from disk.
    pub fn from_file(path: impl AsRef<Path>) -> Result<Self, RunnerError> {
        let path_ref = path.as_ref();
        let raw = std::fs::read_to_string(path_ref).map_err(|source| RunnerError::Io {
            path: path_ref.display().to_string(),
            source,
        })?;
        Self::from_yaml_str(&raw)
    }

    /// Parse and validate a [`RunnerConfig`] YAML document.
    pub fn from_yaml_str(raw: &str) -> Result<Self, RunnerError> {
        let cfg: Self = serde_norway::from_str(raw)?;
        cfg.validate()?;
        Ok(cfg)
    }

    /// Verify non-empty enabled set, unique plugin kinds, valid socket addresses, and no bind collisions.
    pub fn validate(&self) -> Result<(), RunnerError> {
        let mut seen_kinds = BTreeSet::new();
        let mut seen_addrs = BTreeSet::new();
        let mut enabled_count = 0usize;

        for entry in &self.plugins {
            if !entry.enabled {
                continue;
            }
            enabled_count += 1;
            if !seen_kinds.insert(entry.kind) {
                return Err(RunnerError::InvalidConfig(format!(
                    "duplicate enabled plugin kind `{}`",
                    entry.kind.as_str()
                )));
            }
            let addr: SocketAddr = entry.listen.parse().map_err(|err| {
                RunnerError::InvalidConfig(format!(
                    "invalid listen address `{}` for `{}`: {err}",
                    entry.listen,
                    entry.kind.as_str()
                ))
            })?;
            if addr.port() != 0 && !seen_addrs.insert(addr) {
                return Err(RunnerError::InvalidConfig(format!(
                    "duplicate listen address `{addr}` across plugins"
                )));
            }
        }

        if enabled_count == 0 {
            return Err(RunnerError::InvalidConfig(
                "runner configuration must enable at least one plugin".into(),
            ));
        }

        Ok(())
    }
}

/// A pre-built plugin router paired with its target bind address.
pub struct MountedPlugin {
    /// Plugin identifier for logging and diagnostics.
    pub name: String,
    /// Target bind address (`port 0` allowed for ephemeral test ports).
    pub listen: SocketAddr,
    /// ConnectRPC router implementing `PluginService` + category services.
    pub router: Router,
}

/// Active bound plugin listener ready to serve.
pub struct BoundMountedPlugin {
    /// Plugin identifier.
    pub name: String,
    /// Actual bound local socket address.
    pub local_addr: SocketAddr,
    router: Router,
    bound: suyori_contracts::connectrpc::server::BoundServer,
}

/// Collection of bound plugin listeners running under one coordinated shutdown lifecycle.
pub struct BoundRunner {
    plugins: Vec<BoundMountedPlugin>,
}

impl BoundRunner {
    /// Bind every [`MountedPlugin`] to its TCP listener fail-fast before serving traffic.
    pub async fn bind(mounted: Vec<MountedPlugin>) -> Result<Self, RunnerError> {
        let mut bound_plugins = Vec::with_capacity(mounted.len());
        for plugin in mounted {
            let bound = Server::bind(plugin.listen)
                .await
                .map_err(|err| RunnerError::Bind {
                    plugin: plugin.name.clone(),
                    addr: plugin.listen,
                    detail: err.to_string(),
                })?;
            let local_addr = bound.local_addr().map_err(|err| RunnerError::Bind {
                plugin: plugin.name.clone(),
                addr: plugin.listen,
                detail: err.to_string(),
            })?;
            bound_plugins.push(BoundMountedPlugin {
                name: plugin.name,
                local_addr,
                router: plugin.router,
                bound,
            });
        }
        Ok(Self {
            plugins: bound_plugins,
        })
    }

    /// Return `(plugin_name, bound_socket_addr)` for every active plugin listener.
    pub fn bound_endpoints(&self) -> Vec<(String, SocketAddr)> {
        self.plugins
            .iter()
            .map(|p| (p.name.clone(), p.local_addr))
            .collect()
    }

    /// Serve all mounted plugins concurrently until `shutdown` resolves.
    pub async fn serve_until<F>(self, shutdown: F) -> Result<(), RunnerError>
    where
        F: Future<Output = ()> + Send,
    {
        let (tx, rx) = watch::channel(false);
        let mut handles = Vec::with_capacity(self.plugins.len());

        for plugin in self.plugins {
            let mut plugin_rx = rx.clone();
            let name = plugin.name;
            let addr = plugin.local_addr;
            tracing::info!(plugin = %name, addr = %addr, "mounted official plugin listening");
            handles.push(tokio::spawn(async move {
                let res = plugin
                    .bound
                    .serve_with_graceful_shutdown(plugin.router, async move {
                        let _ = plugin_rx.changed().await;
                    })
                    .await;
                if let Err(err) = res {
                    tracing::error!(plugin = %name, error = %err, "mounted plugin exited with error");
                }
            }));
        }

        shutdown.await;
        tracing::info!("shutdown signal received; draining mounted plugins");
        let _ = tx.send(true);
        for handle in handles {
            let _ = handle.await;
        }
        Ok(())
    }
}

/// Build routers for all enabled plugins in [`RunnerConfig`] from their documented environment settings.
pub fn build_mounted_from_env(config: &RunnerConfig) -> Result<Vec<MountedPlugin>, RunnerError> {
    config.validate()?;
    let mut mounted = Vec::new();
    for entry in &config.plugins {
        if !entry.enabled {
            continue;
        }
        let listen: SocketAddr = entry.listen.parse().map_err(|err| {
            RunnerError::InvalidConfig(format!("invalid listen `{}`: {err}", entry.listen))
        })?;
        let router = build_plugin_router_from_env(entry.kind)?;
        mounted.push(MountedPlugin {
            name: entry.kind.as_str().to_string(),
            listen,
            router,
        });
    }
    Ok(mounted)
}

fn build_plugin_router_from_env(kind: OfficialPluginKind) -> Result<Router, RunnerError> {
    let map_err = |detail: String| RunnerError::PluginInit {
        plugin: kind.as_str().to_string(),
        detail,
    };

    match kind {
        OfficialPluginKind::IdentityOidc => {
            let cfg = suyori_plugin_identity_oidc::OidcPluginConfig::from_env()
                .map_err(|e| map_err(e.to_string()))?;
            Ok(suyori_plugin_identity_oidc::build_router(cfg))
        }
        OfficialPluginKind::LibraryAnilist => {
            let cfg = suyori_plugin_library_anilist::AniListLibraryConfig::from_env()
                .map_err(|e| map_err(e.to_string()))?;
            Ok(suyori_plugin_library_anilist::build_router(cfg))
        }
        OfficialPluginKind::LibrarySimkl => {
            let cfg = suyori_plugin_library_simkl::SimklConfig::from_env()
                .map_err(|e| map_err(e.to_string()))?;
            Ok(suyori_plugin_library_simkl::build_router(cfg))
        }
        OfficialPluginKind::LibraryTrakt => {
            let cfg = suyori_plugin_library_trakt::TraktConfig::from_env()
                .map_err(|e| map_err(e.to_string()))?;
            Ok(suyori_plugin_library_trakt::build_router(cfg))
        }
        OfficialPluginKind::LibraryMal => {
            let cfg = suyori_plugin_library_mal::MalConfig::from_env()
                .map_err(|e| map_err(e.to_string()))?;
            Ok(suyori_plugin_library_mal::build_router(cfg))
        }
        OfficialPluginKind::MetadataAnilist => {
            let cfg = suyori_plugin_metadata_anilist::AniListMetadataConfig::from_env()
                .map_err(|e| map_err(e.to_string()))?;
            Ok(suyori_plugin_metadata_anilist::build_router(cfg))
        }
        OfficialPluginKind::MetadataAnidb => {
            let cfg = suyori_plugin_metadata_anidb::AniDbConfig::from_env()
                .map_err(|e| map_err(e.to_string()))?;
            suyori_plugin_metadata_anidb::try_build_router(cfg).map_err(|e| map_err(e.to_string()))
        }
        OfficialPluginKind::MetadataTmdb => {
            let cfg = suyori_plugin_metadata_tmdb::TmdbConfig::from_env()
                .map_err(|e| map_err(e.to_string()))?;
            Ok(suyori_plugin_metadata_tmdb::build_router(cfg))
        }
        OfficialPluginKind::MetadataTvdb => {
            let cfg = suyori_plugin_metadata_tvdb::TvdbConfig::from_env()
                .map_err(|e| map_err(e.to_string()))?;
            Ok(suyori_plugin_metadata_tvdb::build_router(cfg))
        }
        OfficialPluginKind::MappingIds => {
            let cfg = suyori_plugin_mapping_ids::MappingPluginConfig::from_env()
                .map_err(|e| map_err(e.to_string()))?;
            suyori_plugin_mapping_ids::try_build_router(cfg).map_err(|e| map_err(e.to_string()))
        }
        OfficialPluginKind::IntelRules => {
            let cfg = suyori_plugin_intel_rules::IntelRulesConfig::from_env()
                .map_err(|e| map_err(e.to_string()))?;
            suyori_plugin_intel_rules::try_build_router(cfg).map_err(|e| map_err(e.to_string()))
        }
        OfficialPluginKind::IndexerProwlarr => {
            let cfg = suyori_plugin_indexer_prowlarr::ProwlarrConfig::from_env()
                .map_err(|e| map_err(e.to_string()))?;
            Ok(suyori_plugin_indexer_prowlarr::build_router(cfg))
        }
        OfficialPluginKind::IndexerTorznab => {
            let cfg = suyori_plugin_indexer_torznab::TorznabConfig::from_env()
                .map_err(|e| map_err(e.to_string()))?;
            Ok(suyori_plugin_indexer_torznab::build_router(cfg))
        }
        OfficialPluginKind::IndexerNewznab => {
            let cfg = suyori_plugin_indexer_newznab::NewznabConfig::from_env()
                .map_err(|e| map_err(e.to_string()))?;
            Ok(suyori_plugin_indexer_newznab::build_router(cfg))
        }
        OfficialPluginKind::SourceHttp => {
            let cfg = suyori_plugin_source_http::HttpSourceConfig::from_env()
                .map_err(|e| map_err(e.to_string()))?;
            Ok(suyori_plugin_source_http::build_router(cfg))
        }
        OfficialPluginKind::SourceNntp => {
            let cfg = suyori_plugin_source_nntp::NntpSourceConfig::from_env()
                .map_err(|e| map_err(e.to_string()))?;
            Ok(suyori_plugin_source_nntp::build_router(cfg))
        }
        OfficialPluginKind::StorageLocal => {
            let cfg = suyori_plugin_storage_local::LocalStorageConfig::from_env()
                .map_err(|e| map_err(e.to_string()))?;
            Ok(suyori_plugin_storage_local::build_router(cfg))
        }
        OfficialPluginKind::SubtitlesOpensubtitles => {
            let cfg = suyori_plugin_subtitles_opensubtitles::OpenSubtitlesConfig::from_env()
                .map_err(|e| map_err(e.to_string()))?;
            Ok(suyori_plugin_subtitles_opensubtitles::build_router(cfg))
        }
        OfficialPluginKind::EnrichmentAniskip => {
            let cfg = suyori_plugin_enrichment_aniskip::AniSkipConfig::from_env()
                .map_err(|e| map_err(e.to_string()))?;
            Ok(suyori_plugin_enrichment_aniskip::build_router(cfg))
        }
        OfficialPluginKind::NotifyWebhook => {
            let cfg = suyori_plugin_notify_webhook::WebhookNotifyConfig::from_env()
                .map_err(|e| map_err(e.to_string()))?;
            Ok(suyori_plugin_notify_webhook::build_router(cfg))
        }
        OfficialPluginKind::PresenceDiscord => {
            let cfg = suyori_plugin_presence_discord::DiscordPresenceConfig::from_env()
                .map_err(|e| map_err(e.to_string()))?;
            Ok(suyori_plugin_presence_discord::build_router(cfg))
        }
    }
}

const fn default_true() -> bool {
    true
}
