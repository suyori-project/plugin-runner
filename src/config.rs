//! Declarative configuration types and validation for `suyori-plugin-runner`.

use std::collections::{BTreeMap, BTreeSet};
use std::net::SocketAddr;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::RunnerError;

/// Default single-port TCP bind address for `suyori-plugin-runner`.
pub const DEFAULT_LISTEN_ADDR: &str = "0.0.0.0:50051";

/// Environment variable overriding [`RunnerConfig::listen`].
pub const ENV_LISTEN_ADDR: &str = "SUYORI_LISTEN_ADDR";

/// Maximum length for a mounted plugin path segment identifier.
const MAX_MOUNT_ID_LEN: usize = 64;

/// Official public plugin kinds mountable by `suyori-plugin-runner`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OfficialPluginKind {
    /// OpenID Connect and SCIM 2.0 identity plugin.
    IdentityOidc,
    /// AniList library synchronization plugin.
    LibraryAnilist,
    /// Simkl public API and OAuth.
    LibrarySimkl,
    /// Trakt library synchronization with PKCE.
    LibraryTrakt,
    /// MyAnimeList library synchronization.
    LibraryMal,
    /// TMDB movie and show metadata, catalog and recommendations.
    MetadataTmdb,
    /// TVDB movie and show metadata.
    MetadataTvdb,
    /// Prowlarr REST release search.
    IndexerProwlarr,
    /// Torznab XML release search.
    IndexerTorznab,
    /// Newznab XML release search.
    IndexerNewznab,
    /// AniList metadata, catalog, and recommendation plugin.
    MetadataAnilist,
    /// AniDB metadata and episode plugin.
    MetadataAnidb,
    /// External ID and episode-offset mapping plugin.
    MappingIds,
    /// AniSkip episode intro and outro segments.
    EnrichmentAniskip,
    /// OpenSubtitles subtitle search and download.
    SubtitlesOpensubtitles,
    /// Declarative release scoring rule-pack intelligence plugin.
    IntelRules,
    /// Generic HTTP/HTTPS direct media source plugin.
    SourceHttp,
    /// NNTP article source with a signed HTTP range route.
    SourceNntp,
    /// HMAC-signed notifications to an HTTPS receiver.
    NotifyWebhook,
    /// Profile-bound presence over Discord desktop IPC.
    PresenceDiscord,
    /// Read-only local filesystem media storage plugin.
    StorageLocal,
}

impl OfficialPluginKind {
    /// Canonical plugin manifest identifier and default mount segment.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::IdentityOidc => "identity_oidc",
            Self::LibraryAnilist => "library_anilist",
            Self::LibrarySimkl => suyori_plugin_library_simkl::PLUGIN_ID,
            Self::LibraryTrakt => suyori_plugin_library_trakt::PLUGIN_ID,
            Self::LibraryMal => suyori_plugin_library_mal::PLUGIN_ID,
            Self::MetadataTmdb => suyori_plugin_metadata_tmdb::PLUGIN_ID,
            Self::MetadataTvdb => suyori_plugin_metadata_tvdb::PLUGIN_ID,
            Self::IndexerProwlarr => "indexer_prowlarr",
            Self::IndexerTorznab => "indexer_torznab",
            Self::IndexerNewznab => "indexer_newznab",
            Self::MetadataAnilist => "metadata_anilist",
            Self::MetadataAnidb => "metadata_anidb",
            Self::MappingIds => "mapping_ids",
            Self::EnrichmentAniskip => suyori_plugin_enrichment_aniskip::PLUGIN_ID,
            Self::SubtitlesOpensubtitles => suyori_plugin_subtitles_opensubtitles::PLUGIN_ID,
            Self::IntelRules => "intel_rules",
            Self::SourceHttp => "source_http",
            Self::SourceNntp => suyori_plugin_source_nntp::PLUGIN_ID,
            Self::NotifyWebhook => suyori_plugin_notify_webhook::PLUGIN_ID,
            Self::PresenceDiscord => suyori_plugin_presence_discord::PLUGIN_ID,
            Self::StorageLocal => "storage_local",
        }
    }
}

/// Single mounted plugin entry inside [`RunnerConfig`].
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunnerPluginEntry {
    /// Official public plugin kind to mount.
    pub kind: OfficialPluginKind,
    /// Optional mount identifier override (defaults to [`OfficialPluginKind::as_str`]).
    ///
    /// Mounted at `/plugins/<mount_id>`.
    #[serde(default)]
    pub id: Option<String>,
    /// Optional enable toggle (defaults to `true`).
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// Optional per-plugin configuration overrides (merged on top of plugin env variables).
    #[serde(default)]
    pub config: BTreeMap<String, Value>,
    /// Optional per-plugin `file://` secret file references (e.g. `client_secret`, `signing_key`).
    #[serde(default)]
    pub secret_files: BTreeMap<String, String>,
}

impl RunnerPluginEntry {
    /// Return the resolved mount segment identifier (`id` if set, otherwise `kind.as_str()`).
    pub fn mount_id(&self) -> &str {
        self.id.as_deref().unwrap_or_else(|| self.kind.as_str())
    }

    /// Return the HTTP mount prefix `/plugins/<mount_id>`.
    pub fn mount_path(&self) -> String {
        format!("/plugins/{}", self.mount_id())
    }
}

/// Top-level declarative `suyori-plugin-runner` configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunnerConfig {
    /// Single multiplexed TCP bind address (defaults to `0.0.0.0:50051`).
    #[serde(default = "default_listen_addr")]
    pub listen: String,
    /// Enabled official public plugins mounted under `/plugins/<id>`.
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

    /// Apply process environment overrides such as `SUYORI_LISTEN_ADDR`, then re-validate.
    pub fn apply_env_overrides(&mut self) -> Result<(), RunnerError> {
        if let Ok(raw) = std::env::var(ENV_LISTEN_ADDR) {
            let trimmed = raw.trim();
            if !trimmed.is_empty() {
                self.listen = trimmed.to_owned();
            }
        }
        self.validate()
    }

    /// Parse and return the validated TCP socket address for the single multiplexed listener.
    pub fn listen_addr(&self) -> Result<SocketAddr, RunnerError> {
        self.listen.trim().parse().map_err(|err| {
            RunnerError::InvalidConfig(format!("invalid listen address `{}`: {err}", self.listen))
        })
    }

    /// Verify listen socket address, non-empty enabled set, valid unique mount IDs, and `file://` secrets.
    pub fn validate(&self) -> Result<(), RunnerError> {
        let _ = self.listen_addr()?;

        let mut seen_ids = BTreeSet::new();
        let mut enabled_count = 0usize;

        for entry in &self.plugins {
            if !entry.enabled {
                continue;
            }
            enabled_count += 1;

            let mount_id = entry.mount_id();
            validate_mount_id(mount_id)?;

            if !seen_ids.insert(mount_id.to_owned()) {
                return Err(RunnerError::InvalidConfig(format!(
                    "duplicate enabled plugin mount id `{mount_id}`"
                )));
            }

            for (secret_key, secret_uri) in &entry.secret_files {
                validate_file_uri(mount_id, secret_key, secret_uri)?;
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

/// Validate that `id` is a safe single URL path segment containing only ASCII alphanumeric
/// characters, `_`, or `-`.
pub fn validate_mount_id(id: &str) -> Result<(), RunnerError> {
    if id.is_empty() || id.len() > MAX_MOUNT_ID_LEN {
        return Err(RunnerError::InvalidConfig(format!(
            "invalid plugin mount id `{id}`: length must be 1..={MAX_MOUNT_ID_LEN}"
        )));
    }
    if !id
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return Err(RunnerError::InvalidConfig(format!(
            "invalid plugin mount id `{id}`: only ASCII alphanumeric, `_`, and `-` are allowed"
        )));
    }
    Ok(())
}

pub(crate) fn validate_file_uri(
    plugin_id: &str,
    field: &str,
    uri: &str,
) -> Result<(), RunnerError> {
    let trimmed = uri.trim();
    match trimmed.strip_prefix("file://") {
        Some(path)
            if Path::new(path).is_absolute()
                && !path.starts_with("//")
                && path.len() > 1
                && !path.contains(['?', '#'])
                && !path.chars().any(char::is_control)
                && trimmed == uri =>
        {
            Ok(())
        }
        _ => Err(RunnerError::InvalidConfig(format!(
            "plugin `{plugin_id}` secret field `{field}` must be an absolute `file:///` URI"
        ))),
    }
}

fn default_listen_addr() -> String {
    DEFAULT_LISTEN_ADDR.to_owned()
}

const fn default_true() -> bool {
    true
}
