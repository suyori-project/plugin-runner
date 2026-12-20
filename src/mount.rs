//! Plugin initialization and Axum router construction for enabled official plugins.

use crate::mount_config;
use std::sync::Arc;
use suyori_contracts::suyori::plugin::v1::{
    IndexerPluginService, IndexerPluginServiceExt, LibraryPluginService, LibraryPluginServiceExt,
};
use suyori_plugin_sdk::{PluginLifecycle, PluginServer, axum};

use crate::RunnerError;
use crate::config::{OfficialPluginKind, RunnerConfig, RunnerPluginEntry};
use crate::mount_config::{
    build_aniskip_config, build_intel_rules_config, build_library_anilist_config,
    build_mapping_ids_config, build_metadata_anidb_config, build_metadata_anilist_config,
    build_oidc_config, build_opensubtitles_config, build_source_http_config,
    build_storage_local_config,
};

/// A pre-built plugin Axum router paired with its mount identifier.
pub struct MountedPlugin {
    /// Mount identifier segment (served beneath `/plugins/<id>`).
    pub id: String,
    /// Optional official plugin kind label for diagnostics and `/healthz`.
    pub kind: Option<OfficialPluginKind>,
    /// Axum router serving `GET /healthz`, ConnectRPC procedures, and any plugin HTTP routes.
    pub router: axum::Router,
}

impl MountedPlugin {
    /// Create a [`MountedPlugin`] from a custom mount identifier and Axum router.
    pub fn new(id: impl Into<String>, router: axum::Router) -> Self {
        Self {
            id: id.into(),
            kind: None,
            router,
        }
    }

    /// Create a [`MountedPlugin`] tagged with its [`OfficialPluginKind`].
    pub fn with_kind(
        id: impl Into<String>,
        kind: OfficialPluginKind,
        router: axum::Router,
    ) -> Self {
        Self {
            id: id.into(),
            kind: Some(kind),
            router,
        }
    }
}

/// Build Axum routers for every enabled plugin declared in [`RunnerConfig`].
///
/// Enabled plugins use the settings and mounted files declared for that entry.
/// Some providers also support environment defaults, as documented in the README.
pub fn build_mounted(config: &RunnerConfig) -> Result<Vec<MountedPlugin>, RunnerError> {
    config.validate()?;
    let mut mounted = Vec::new();

    for entry in &config.plugins {
        if !entry.enabled {
            continue;
        }
        let router = build_plugin_router(entry)?;
        mounted.push(MountedPlugin::with_kind(
            entry.mount_id(),
            entry.kind,
            router,
        ));
    }

    Ok(mounted)
}

fn build_plugin_router(entry: &RunnerPluginEntry) -> Result<axum::Router, RunnerError> {
    let mount_id = entry.mount_id().to_owned();
    let map_err = |detail: String| RunnerError::PluginInit {
        plugin: mount_id.clone(),
        detail,
    };

    match entry.kind {
        OfficialPluginKind::IdentityOidc => {
            let cfg = build_oidc_config(entry)?;
            Ok(suyori_plugin_identity_oidc::build_axum_router(cfg))
        }
        OfficialPluginKind::LibraryAnilist => {
            let cfg = build_library_anilist_config(entry)?;
            Ok(suyori_plugin_library_anilist::build_axum_router(cfg))
        }
        OfficialPluginKind::MetadataTmdb => Ok(suyori_plugin_metadata_tmdb::build_axum_router(
            mount_config::tmdb(entry)?,
        )),
        OfficialPluginKind::MetadataTvdb => Ok(suyori_plugin_metadata_tvdb::build_axum_router(
            mount_config::tvdb(entry)?,
        )),
        OfficialPluginKind::LibrarySimkl => Ok(library(
            suyori_plugin_library_simkl::SimklLibraryPlugin::new(mount_config::simkl(entry)?),
        )),
        OfficialPluginKind::LibraryTrakt => Ok(library(
            suyori_plugin_library_trakt::TraktLibraryPlugin::new(mount_config::trakt(entry)?),
        )),
        OfficialPluginKind::LibraryMal => Ok(library(
            suyori_plugin_library_mal::MalLibraryPlugin::new(mount_config::mal(entry)?),
        )),
        OfficialPluginKind::IndexerProwlarr => Ok(indexer(
            suyori_plugin_indexer_prowlarr::ProwlarrPlugin::new(mount_config::prowlarr(entry)?),
        )),
        OfficialPluginKind::IndexerTorznab => Ok(indexer(
            suyori_plugin_indexer_torznab::TorznabPlugin::new(mount_config::torznab(entry)?),
        )),
        OfficialPluginKind::IndexerNewznab => Ok(indexer(
            suyori_plugin_indexer_newznab::NewznabPlugin::new(mount_config::newznab(entry)?),
        )),
        OfficialPluginKind::MetadataAnilist => {
            let cfg = build_metadata_anilist_config(entry)?;
            Ok(suyori_plugin_metadata_anilist::build_axum_router(cfg))
        }
        OfficialPluginKind::MetadataAnidb => {
            let cfg = build_metadata_anidb_config(entry)?;
            suyori_plugin_metadata_anidb::try_build_axum_router(cfg)
                .map_err(|e| map_err(e.to_string()))
        }
        OfficialPluginKind::MappingIds => {
            let cfg = build_mapping_ids_config(entry)?;
            suyori_plugin_mapping_ids::try_build_axum_router(cfg)
                .map_err(|e| map_err(e.to_string()))
        }
        OfficialPluginKind::EnrichmentAniskip => {
            let cfg = build_aniskip_config(entry)?;
            Ok(suyori_plugin_enrichment_aniskip::build_axum_router(cfg))
        }
        OfficialPluginKind::SubtitlesOpensubtitles => {
            let cfg = build_opensubtitles_config(entry)?;
            Ok(suyori_plugin_subtitles_opensubtitles::build_axum_router(
                cfg,
            ))
        }
        OfficialPluginKind::IntelRules => {
            let cfg = build_intel_rules_config(entry)?;
            suyori_plugin_intel_rules::try_build_axum_router(cfg)
                .map_err(|e| map_err(e.to_string()))
        }
        OfficialPluginKind::SourceHttp => {
            let cfg = build_source_http_config(entry)?;
            suyori_plugin_source_http::try_build_axum_router(cfg)
                .map_err(|e| map_err(e.to_string()))
        }
        OfficialPluginKind::SourceNntp => {
            suyori_plugin_source_nntp::try_build_axum_router(mount_config::nntp(entry)?)
                .map_err(|e| map_err(e.to_string()))
        }
        OfficialPluginKind::NotifyWebhook => Ok(suyori_plugin_notify_webhook::build_server(
            mount_config::webhook(entry)?,
        )
        .into_axum_router()),
        OfficialPluginKind::PresenceDiscord => {
            let plugin = suyori_plugin_presence_discord::DiscordPresencePlugin::new(
                mount_config::discord(entry)?,
            );
            Ok(suyori_plugin_presence_discord::server(plugin).into_axum_router())
        }
        OfficialPluginKind::StorageLocal => {
            let cfg = build_storage_local_config(entry)?;
            Ok(suyori_plugin_storage_local::build_axum_router(cfg))
        }
    }
}

// Register lifecycle and category methods on the same instance so that credentials,
// caches and upstream health state stay scoped to this mount.
fn library<P: LibraryPluginService + PluginLifecycle + Clone>(plugin: P) -> axum::Router {
    PluginServer::with_lifecycle(plugin.clone())
        .register(|router| Arc::new(plugin).register(router))
        .into_axum_router()
}

fn indexer<P: IndexerPluginService + PluginLifecycle + Clone>(plugin: P) -> axum::Router {
    PluginServer::with_lifecycle(plugin.clone())
        .register(|router| Arc::new(plugin).register(router))
        .into_axum_router()
}
