//! Config builders for identity, library, and metadata Milestone 1 plugins.

use std::path::PathBuf;
use std::time::Duration;

use suyori_plugin_identity_oidc::{OidcPluginConfig, TokenAuthMethod};
use suyori_plugin_library_anilist::AniListLibraryConfig;
use suyori_plugin_metadata_anidb::AniDbConfig;
use suyori_plugin_metadata_anilist::AniListMetadataConfig;
use suyori_plugin_sdk::read_secret_file;

use super::{
    env_non_empty, opt_bool, opt_file_uri, opt_pos_u64, opt_string, opt_string_list, opt_u32,
    opt_u64, plugin_err, reject_unknown_keys, reject_unknown_secrets, resolve_secret_uri,
};
use crate::RunnerError;
use crate::config::RunnerPluginEntry;

pub(crate) fn build_oidc_config(
    entry: &RunnerPluginEntry,
) -> Result<OidcPluginConfig, RunnerError> {
    let id = entry.mount_id();
    reject_unknown_keys(
        id,
        &entry.config,
        &[
            "issuer_url",
            "client_id",
            "client_id_file",
            "client_secret_file",
            "token_auth_method",
            "groups_claim",
            "scim_bearer_token_file",
            "scim_state_file",
            "default_scopes",
            "timeout_ms",
            "discovery_cache_ttl_secs",
            "jwks_cache_ttl_secs",
            "jwt_clock_skew_secs",
        ],
    )?;
    reject_unknown_secrets(
        id,
        &entry.secret_files,
        &["client_id", "client_secret", "scim_bearer_token"],
    )?;

    let issuer_url = opt_string(id, &entry.config, "issuer_url")?
        .or_else(|| env_non_empty("OIDC_ISSUER_URL"))
        .ok_or_else(|| plugin_err(id, "missing required `issuer_url` (or `OIDC_ISSUER_URL`)"))?;
    let client_id = super::provider::client_id(entry, "OIDC")?
        .ok_or_else(|| plugin_err(id, "missing required `client_id` (or `OIDC_CLIENT_ID`)"))?;

    let mut cfg = OidcPluginConfig::new(issuer_url, client_id);

    if let Some(uri) = resolve_secret_uri(
        id,
        entry,
        "client_secret",
        "client_secret_file",
        "OIDC_CLIENT_SECRET_FILE",
    )? {
        cfg = cfg
            .with_client_secret_file(&uri)
            .map_err(|e| plugin_err(id, e))?;
    }
    if let Some(raw) = opt_string(id, &entry.config, "token_auth_method")?
        .or_else(|| env_non_empty("OIDC_TOKEN_AUTH_METHOD"))
    {
        cfg.token_auth_method = TokenAuthMethod::parse(&raw).map_err(|e| plugin_err(id, e))?;
    }
    if let Some(claim) = opt_string(id, &entry.config, "groups_claim")?
        .or_else(|| env_non_empty("OIDC_GROUPS_CLAIM"))
    {
        cfg.groups_claim = claim;
    }
    if let Some(uri) = resolve_secret_uri(
        id,
        entry,
        "scim_bearer_token",
        "scim_bearer_token_file",
        "SCIM_BEARER_TOKEN_FILE",
    )? {
        cfg = cfg
            .with_scim_bearer_token_file(&uri)
            .map_err(|e| plugin_err(id, e))?;
    }
    if let Some(path) = opt_string(id, &entry.config, "scim_state_file")?
        .or_else(|| env_non_empty("SCIM_STATE_FILE"))
    {
        cfg.scim_state_file = Some(PathBuf::from(path));
    }
    if let Some(scopes) = opt_string_list(id, &entry.config, "default_scopes")? {
        cfg.default_scopes = scopes;
    }
    if let Some(ms) = opt_pos_u64(id, &entry.config, "timeout_ms", Some("OIDC_TIMEOUT_MS"))? {
        cfg.request_timeout = Duration::from_millis(ms);
    }
    if let Some(secs) = opt_pos_u64(
        id,
        &entry.config,
        "discovery_cache_ttl_secs",
        Some("OIDC_DISCOVERY_CACHE_TTL_SECS"),
    )? {
        cfg.discovery_cache_ttl = Duration::from_secs(secs);
    }
    if let Some(secs) = opt_pos_u64(
        id,
        &entry.config,
        "jwks_cache_ttl_secs",
        Some("OIDC_JWKS_CACHE_TTL_SECS"),
    )? {
        cfg.jwks_cache_ttl = Duration::from_secs(secs);
    }
    if let Some(secs) = opt_u64(
        id,
        &entry.config,
        "jwt_clock_skew_secs",
        Some("OIDC_JWT_CLOCK_SKEW_SECS"),
    )? {
        cfg.jwt_clock_skew = Duration::from_secs(secs);
    }

    cfg.validate_issuer_url().map_err(|e| plugin_err(id, e))?;
    Ok(cfg)
}

pub(crate) fn build_library_anilist_config(
    entry: &RunnerPluginEntry,
) -> Result<AniListLibraryConfig, RunnerError> {
    let id = entry.mount_id();
    reject_unknown_keys(
        id,
        &entry.config,
        &[
            "graphql_url",
            "oauth_authorize_url",
            "oauth_token_url",
            "oauth_client_id",
            "client_id",
            "client_id_file",
            "oauth_client_secret_file",
            "client_secret_file",
            "timeout_ms",
        ],
    )?;
    reject_unknown_secrets(
        id,
        &entry.secret_files,
        &["client_id", "client_secret", "oauth_client_secret"],
    )?;

    if let Some(uri) = env_non_empty("ANILIST_CLIENT_SECRET_FILE") {
        crate::config::validate_file_uri(id, "credential file", &uri)?;
    }
    let mut cfg = AniListLibraryConfig::from_env().map_err(|e| plugin_err(id, e))?;
    if let Some(url) = opt_string(id, &entry.config, "graphql_url")? {
        cfg.graphql_url = url;
    }
    if let Some(url) = opt_string(id, &entry.config, "oauth_authorize_url")? {
        cfg.oauth_authorize_url = url;
    }
    if let Some(url) = opt_string(id, &entry.config, "oauth_token_url")? {
        cfg.oauth_token_url = url;
    }
    if let Some(id_alias) = opt_string(id, &entry.config, "oauth_client_id")? {
        if entry.config.contains_key("client_id")
            || entry.config.contains_key("client_id_file")
            || entry.secret_files.contains_key("client_id")
        {
            return Err(plugin_err(id, "provide one client ID or file"));
        }
        cfg.oauth_client_id = Some(id_alias);
    } else if let Some(cid) = super::provider::client_id(entry, "ANILIST")? {
        cfg.oauth_client_id = Some(cid);
    }
    let secret_override = entry
        .secret_files
        .get("oauth_client_secret")
        .or_else(|| entry.secret_files.get("client_secret"))
        .cloned()
        .or(opt_file_uri(id, &entry.config, "oauth_client_secret_file")?)
        .or(opt_file_uri(id, &entry.config, "client_secret_file")?);
    if let Some(uri) = secret_override {
        cfg = cfg
            .with_oauth_client_secret_file(&uri)
            .map_err(|e| plugin_err(id, e))?;
    }
    if let Some(ms) = opt_pos_u64(id, &entry.config, "timeout_ms", None)? {
        cfg.request_timeout = Duration::from_millis(ms);
    }
    cfg.validate_urls().map_err(|e| plugin_err(id, e))?;
    Ok(cfg)
}

pub(crate) fn build_metadata_anilist_config(
    entry: &RunnerPluginEntry,
) -> Result<AniListMetadataConfig, RunnerError> {
    let id = entry.mount_id();
    reject_unknown_keys(
        id,
        &entry.config,
        &["graphql_url", "access_token_file", "timeout_ms"],
    )?;
    reject_unknown_secrets(id, &entry.secret_files, &["access_token"])?;

    if let Some(uri) = env_non_empty("ANILIST_ACCESS_TOKEN_FILE") {
        crate::config::validate_file_uri(id, "credential file", &uri)?;
    }
    let mut cfg = AniListMetadataConfig::from_env().map_err(|e| plugin_err(id, e))?;
    if let Some(url) = opt_string(id, &entry.config, "graphql_url")? {
        cfg.graphql_url = url;
    }
    if let Some(uri) = entry
        .secret_files
        .get("access_token")
        .cloned()
        .or(opt_file_uri(id, &entry.config, "access_token_file")?)
    {
        cfg = cfg
            .with_access_token_file(&uri)
            .map_err(|e| plugin_err(id, e))?;
    }
    if let Some(ms) = opt_pos_u64(id, &entry.config, "timeout_ms", None)? {
        cfg.request_timeout = Duration::from_millis(ms);
    }
    cfg.validate_url().map_err(|e| plugin_err(id, e))?;
    Ok(cfg)
}

pub(crate) fn build_metadata_anidb_config(
    entry: &RunnerPluginEntry,
) -> Result<AniDbConfig, RunnerError> {
    let id = entry.mount_id();
    reject_unknown_keys(
        id,
        &entry.config,
        &[
            "base_url",
            "client_name",
            "client_file",
            "client_version",
            "min_interval_ms",
            "cache_ttl_secs",
            "cache_dir",
            "max_cache_entries",
            "ban_cooldown_secs",
            "include_spoiler_tags",
            "title_dump_file",
            "image_base_url",
        ],
    )?;
    reject_unknown_secrets(id, &entry.secret_files, &["client_name", "client"])?;

    if let Some(uri) = env_non_empty("SUYORI_ANIDB_CLIENT_FILE") {
        crate::config::validate_file_uri(id, "credential file", &uri)?;
    }
    let mut cfg = AniDbConfig::from_env().map_err(|e| plugin_err(id, e))?;
    if let Some(url) = opt_string(id, &entry.config, "base_url")? {
        cfg.base_url = url;
    }
    if let Some(uri) = entry
        .secret_files
        .get("client_name")
        .or_else(|| entry.secret_files.get("client"))
        .cloned()
        .or(opt_file_uri(id, &entry.config, "client_file")?)
    {
        let secret = read_secret_file(&uri).map_err(|e| plugin_err(id, e))?;
        cfg.client_name = secret.expose().to_owned();
    } else if let Some(client) = opt_string(id, &entry.config, "client_name")? {
        cfg.client_name = client;
    }
    if let Some(ver) = opt_u32(id, &entry.config, "client_version")? {
        cfg.client_version = ver;
    }
    if let Some(ms) = opt_u64(id, &entry.config, "min_interval_ms", None)? {
        cfg.min_request_interval = Duration::from_millis(ms);
    }
    if let Some(secs) = opt_u64(id, &entry.config, "cache_ttl_secs", None)? {
        cfg.cache_ttl = Duration::from_secs(secs);
    }
    if let Some(dir) = opt_string(id, &entry.config, "cache_dir")? {
        cfg.cache_dir = Some(PathBuf::from(dir));
    }
    if let Some(max_entries) = opt_u64(id, &entry.config, "max_cache_entries", None)? {
        cfg.max_cache_entries = usize::try_from(max_entries)
            .map_err(|_| plugin_err(id, "`max_cache_entries` exceeds platform usize"))?;
    }
    if let Some(secs) = opt_u64(id, &entry.config, "ban_cooldown_secs", None)? {
        cfg.ban_cooldown = Duration::from_secs(secs);
    }
    if let Some(flag) = opt_bool(id, &entry.config, "include_spoiler_tags")? {
        cfg.include_spoiler_tags = flag;
    }
    if let Some(path) = opt_string(id, &entry.config, "title_dump_file")? {
        cfg.title_dump_file = Some(PathBuf::from(path));
    }
    if let Some(url) = opt_string(id, &entry.config, "image_base_url")? {
        cfg.image_base_url = url;
    }
    cfg.validate().map_err(|e| plugin_err(id, e))?;
    Ok(cfg)
}
