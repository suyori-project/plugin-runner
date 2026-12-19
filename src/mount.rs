//! Plugin initialization and Axum router construction for enabled official plugins.

use suyori_plugin_sdk::axum;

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
/// Each plugin loads defaults from its documented environment variables and applies any
/// declarative `config` and `secret_files` overrides from YAML.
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
        OfficialPluginKind::StorageLocal => {
            let cfg = build_storage_local_config(entry)?;
            Ok(suyori_plugin_storage_local::build_axum_router(cfg))
        }
    }
}
