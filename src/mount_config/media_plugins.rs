//! Config builders for mapping, intelligence, source, and storage plugins.

use std::path::PathBuf;
use std::time::Duration;

use suyori_plugin_intel_rules::IntelRulesConfig;
use suyori_plugin_mapping_ids::MappingPluginConfig;
use suyori_plugin_source_http::{HttpAuth, HttpSourceConfig};
use suyori_plugin_storage_local::LocalStorageConfig;
use url::Url;

use super::{
    env_non_empty, opt_bool, opt_bool_or_env, opt_file_uri, opt_pos_u32_or_env, opt_pos_u64,
    opt_string, opt_string_list, opt_u32, plugin_err, reject_unknown_keys, reject_unknown_secrets,
    resolve_secret_uri,
};
use crate::RunnerError;
use crate::config::RunnerPluginEntry;

pub(crate) fn build_mapping_ids_config(
    entry: &RunnerPluginEntry,
) -> Result<MappingPluginConfig, RunnerError> {
    let id = entry.mount_id();
    reject_unknown_keys(
        id,
        &entry.config,
        &[
            "dataset_file",
            "dataset_paths",
            "dataset_urls",
            "cache_dir",
            "refresh_interval_secs",
            "episode_rules_path",
            "max_batch_size",
        ],
    )?;
    reject_unknown_secrets(id, &entry.secret_files, &[])?;

    let mut cfg = MappingPluginConfig::from_env().map_err(|e| plugin_err(id, e))?;
    if let Some(path) = opt_string(id, &entry.config, "dataset_file")? {
        cfg.dataset_file = Some(PathBuf::from(path));
    }
    if let Some(paths) = opt_string_list(id, &entry.config, "dataset_paths")? {
        cfg.dataset_paths = paths.into_iter().map(PathBuf::from).collect();
    }
    if let Some(urls) = opt_string_list(id, &entry.config, "dataset_urls")? {
        if urls.is_empty() {
            return Err(plugin_err(
                id,
                "`dataset_urls` must contain at least one URL",
            ));
        }
        cfg.dataset_urls = urls;
    }
    if let Some(path) = opt_string(id, &entry.config, "cache_dir")? {
        cfg.cache_dir = Some(PathBuf::from(path));
    }
    if let Some(secs) = opt_pos_u64(id, &entry.config, "refresh_interval_secs", None)? {
        cfg.refresh_interval_secs = secs;
    }
    if let Some(path) = opt_string(id, &entry.config, "episode_rules_path")? {
        cfg.episode_rules_path = Some(PathBuf::from(path));
    }
    if let Some(max_batch) = opt_u32(id, &entry.config, "max_batch_size")? {
        cfg.max_batch_size = max_batch;
    }
    cfg.validate().map_err(|e| plugin_err(id, e))?;
    Ok(cfg)
}

pub(crate) fn build_intel_rules_config(
    entry: &RunnerPluginEntry,
) -> Result<IntelRulesConfig, RunnerError> {
    let id = entry.mount_id();
    reject_unknown_keys(
        id,
        &entry.config,
        &[
            "rule_packs_dir",
            "rule_pack_paths",
            "rule_pack_urls",
            "bundled_packs",
            "refresh_interval_secs",
            "cache_dir",
        ],
    )?;
    reject_unknown_secrets(id, &entry.secret_files, &[])?;

    let mut cfg = IntelRulesConfig::from_env().map_err(|e| plugin_err(id, e))?;
    if let Some(dir) = opt_string(id, &entry.config, "rule_packs_dir")? {
        cfg.rule_packs_dir = Some(PathBuf::from(dir));
    }
    if let Some(paths) = opt_string_list(id, &entry.config, "rule_pack_paths")? {
        cfg.rule_pack_paths = paths.into_iter().map(PathBuf::from).collect();
    }
    if let Some(urls) = opt_string_list(id, &entry.config, "rule_pack_urls")? {
        if urls.is_empty() {
            return Err(plugin_err(
                id,
                "rule_pack_urls requires at least one HTTPS URL",
            ));
        }
        cfg.rule_pack_urls = urls;
    }
    if let Some(ids) = opt_string_list(id, &entry.config, "bundled_packs")? {
        if ids.is_empty() {
            return Err(plugin_err(id, "bundled_packs requires at least one ID"));
        }
        cfg.bundled_packs = Some(ids);
    }
    if let Some(dir) = opt_string(id, &entry.config, "cache_dir")? {
        cfg.cache_dir = Some(PathBuf::from(dir));
    }
    if let Some(secs) = opt_pos_u64(id, &entry.config, "refresh_interval_secs", None)? {
        cfg.refresh_interval_secs = secs;
    }
    Ok(cfg)
}

pub(crate) fn build_source_http_config(
    entry: &RunnerPluginEntry,
) -> Result<HttpSourceConfig, RunnerError> {
    let id = entry.mount_id();
    reject_unknown_keys(
        id,
        &entry.config,
        &[
            "allowed_hosts",
            "allow_http",
            "allow_private_hosts",
            "timeout_secs",
            "session_ttl_secs",
            "user_agent",
            "bearer_token_file",
            "basic_username",
            "basic_user_file",
            "basic_password_file",
        ],
    )?;
    reject_unknown_secrets(
        id,
        &entry.secret_files,
        &["bearer_token", "basic_user", "basic_password"],
    )?;

    let mut cfg = HttpSourceConfig::from_env().map_err(|e| plugin_err(id, e))?;
    if let Some(hosts) = opt_string_list(id, &entry.config, "allowed_hosts")? {
        cfg.allowed_hosts = hosts.into_iter().map(|h| h.to_ascii_lowercase()).collect();
    }
    if let Some(flag) = opt_bool(id, &entry.config, "allow_http")? {
        cfg.allow_http = flag;
    }
    if let Some(flag) = opt_bool(id, &entry.config, "allow_private_hosts")? {
        cfg.allow_private_hosts = flag;
    }
    if let Some(secs) = opt_pos_u64(id, &entry.config, "timeout_secs", None)? {
        cfg.request_timeout = Duration::from_secs(secs);
    }
    if let Some(secs) = opt_pos_u64(id, &entry.config, "session_ttl_secs", None)? {
        cfg.session_ttl = Duration::from_secs(secs);
    }
    if let Some(ua) = opt_string(id, &entry.config, "user_agent")? {
        cfg.user_agent = ua;
    }

    let bearer_uri = entry
        .secret_files
        .get("bearer_token")
        .cloned()
        .or(opt_file_uri(id, &entry.config, "bearer_token_file")?);
    let basic_pass_uri = entry
        .secret_files
        .get("basic_password")
        .cloned()
        .or(opt_file_uri(id, &entry.config, "basic_password_file")?);

    if bearer_uri.is_some() && basic_pass_uri.is_some() {
        return Err(plugin_err(
            id,
            "configure either bearer_token or basic_password, not both",
        ));
    }
    if let Some(uri) = bearer_uri {
        cfg.auth = Some(HttpAuth::bearer_from_file(&uri).map_err(|e| plugin_err(id, e))?);
    } else if let Some(pass_uri) = basic_pass_uri {
        let user_uri = entry
            .secret_files
            .get("basic_user")
            .cloned()
            .or(opt_file_uri(id, &entry.config, "basic_user_file")?);
        if let Some(u_uri) = user_uri {
            cfg.auth =
                Some(HttpAuth::basic_from_files(&u_uri, &pass_uri).map_err(|e| plugin_err(id, e))?);
        } else if let Some(user) = opt_string(id, &entry.config, "basic_username")? {
            cfg.auth = Some(
                HttpAuth::basic_from_password_file(user, &pass_uri)
                    .map_err(|e| plugin_err(id, e))?,
            );
        } else {
            return Err(plugin_err(
                id,
                "`basic_password_file` requires `basic_username` or `basic_user_file`",
            ));
        }
    }
    Ok(cfg)
}

pub(crate) fn build_storage_local_config(
    entry: &RunnerPluginEntry,
) -> Result<LocalStorageConfig, RunnerError> {
    let id = entry.mount_id();
    reject_unknown_keys(
        id,
        &entry.config,
        &[
            "root_dir",
            "root",
            "url_base",
            "public_base_url",
            "signing_key_file",
            "enable_sha256",
            "default_url_ttl_secs",
            "max_url_ttl_secs",
            "default_page_size",
            "max_page_size",
        ],
    )?;
    reject_unknown_secrets(id, &entry.secret_files, &["signing_key"])?;

    let root = opt_string(id, &entry.config, "root_dir")?
        .or(opt_string(id, &entry.config, "root")?)
        .or_else(|| env_non_empty("SUYORI_STORAGE_ROOT"))
        .ok_or_else(|| plugin_err(id, "missing required `root_dir` (or `SUYORI_STORAGE_ROOT`)"))?;

    let mut cfg = LocalStorageConfig::new(PathBuf::from(root));

    if let Some(url_base) = opt_string(id, &entry.config, "url_base")?
        .or(opt_string(id, &entry.config, "public_base_url")?)
        .or_else(|| env_non_empty("SUYORI_STORAGE_URL_BASE"))
    {
        Url::parse(&url_base).map_err(|e| plugin_err(id, format!("invalid `url_base`: {e}")))?;
        cfg.url_base = url_base;
    }
    if let Some(uri) = resolve_secret_uri(
        id,
        entry,
        "signing_key",
        "signing_key_file",
        "SUYORI_STORAGE_SIGNING_KEY_FILE",
    )? {
        cfg = cfg
            .with_signing_key_file(&uri)
            .map_err(|e| plugin_err(id, e))?;
    }
    if let Some(flag) = opt_bool_or_env(
        id,
        &entry.config,
        "enable_sha256",
        "SUYORI_STORAGE_ENABLE_SHA256",
    )? {
        cfg.enable_sha256 = flag;
    }
    if let Some(ttl) = opt_pos_u32_or_env(
        id,
        &entry.config,
        "default_url_ttl_secs",
        "SUYORI_STORAGE_DEFAULT_URL_TTL_SECS",
    )? {
        cfg.default_url_ttl_secs = ttl;
    }
    if let Some(ttl) = opt_pos_u32_or_env(
        id,
        &entry.config,
        "max_url_ttl_secs",
        "SUYORI_STORAGE_MAX_URL_TTL_SECS",
    )? {
        cfg.max_url_ttl_secs = ttl;
    }
    if let Some(size) = opt_u32(id, &entry.config, "default_page_size")? {
        if size == 0 {
            return Err(plugin_err(
                id,
                "`default_page_size` must be greater than zero",
            ));
        }
        cfg.default_page_size = size;
    }
    if let Some(size) = opt_u32(id, &entry.config, "max_page_size")? {
        if size == 0 {
            return Err(plugin_err(id, "`max_page_size` must be greater than zero"));
        }
        cfg.max_page_size = size;
    }
    if cfg.default_url_ttl_secs > cfg.max_url_ttl_secs {
        cfg.default_url_ttl_secs = cfg.max_url_ttl_secs;
    }
    Ok(cfg)
}
