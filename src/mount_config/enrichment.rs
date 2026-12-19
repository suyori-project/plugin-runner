//! Per-mount AniSkip and OpenSubtitles settings.

use std::time::Duration;

use suyori_plugin_enrichment_aniskip::AniSkipConfig;
use suyori_plugin_subtitles_opensubtitles::OpenSubtitlesConfig;

use super::{
    env_non_empty, opt_pos_u64, opt_string, plugin_err, reject_unknown_keys,
    reject_unknown_secrets, resolve_secret_uri,
};
use crate::{RunnerError, RunnerPluginEntry};

pub(crate) fn build_aniskip_config(
    entry: &RunnerPluginEntry,
) -> Result<AniSkipConfig, RunnerError> {
    let id = entry.mount_id();
    let map = &entry.config;
    reject_unknown_keys(id, map, &["api_base_url", "timeout_ms", "user_agent"])?;
    reject_unknown_secrets(id, &entry.secret_files, &[])?;

    let mut cfg = AniSkipConfig::default();
    if let Some(url) =
        opt_string(id, map, "api_base_url")?.or_else(|| env_non_empty("ANISKIP_API_BASE"))
    {
        cfg = cfg.with_api_base_url(url);
    }
    if let Some(ms) = opt_pos_u64(id, map, "timeout_ms", Some("ANISKIP_TIMEOUT_MS"))? {
        cfg = cfg.with_request_timeout(Duration::from_millis(ms));
    }
    if let Some(ua) =
        opt_string(id, map, "user_agent")?.or_else(|| env_non_empty("ANISKIP_USER_AGENT"))
    {
        cfg = cfg.with_user_agent(ua);
    }
    cfg.validate().map_err(|e| plugin_err(id, e))?;
    Ok(cfg)
}

pub(crate) fn build_opensubtitles_config(
    entry: &RunnerPluginEntry,
) -> Result<OpenSubtitlesConfig, RunnerError> {
    let id = entry.mount_id();
    let map = &entry.config;
    reject_unknown_keys(
        id,
        map,
        &[
            "api_base_url",
            "timeout_ms",
            "user_agent",
            "max_payload_bytes",
            "api_key_file",
            "username_file",
            "password_file",
        ],
    )?;
    reject_unknown_secrets(
        id,
        &entry.secret_files,
        &["api_key", "username", "password"],
    )?;

    let mut cfg = OpenSubtitlesConfig::default();
    if let Some(url) =
        opt_string(id, map, "api_base_url")?.or_else(|| env_non_empty("OPENSUBTITLES_API_BASE"))
    {
        cfg = cfg.with_api_base_url(url);
    }
    if let Some(ms) = opt_pos_u64(id, map, "timeout_ms", Some("OPENSUBTITLES_TIMEOUT_MS"))? {
        cfg = cfg.with_request_timeout(Duration::from_millis(ms));
    }
    if let Some(ua) =
        opt_string(id, map, "user_agent")?.or_else(|| env_non_empty("OPENSUBTITLES_USER_AGENT"))
    {
        cfg = cfg.with_user_agent(ua);
    }
    if let Some(bytes) = opt_pos_u64(
        id,
        map,
        "max_payload_bytes",
        Some("OPENSUBTITLES_MAX_PAYLOAD_BYTES"),
    )? {
        let bytes =
            usize::try_from(bytes).map_err(|_| plugin_err(id, "max_payload_bytes is too large"))?;
        cfg = cfg.with_max_payload_bytes(bytes);
    }

    let key = resolve_secret_uri(
        id,
        entry,
        "api_key",
        "api_key_file",
        "OPENSUBTITLES_API_KEY_FILE",
    )?
    .ok_or_else(|| plugin_err(id, "an API key file is required for OpenSubtitles"))?;
    let username = resolve_secret_uri(
        id,
        entry,
        "username",
        "username_file",
        "OPENSUBTITLES_USERNAME_FILE",
    )?;
    let password = resolve_secret_uri(
        id,
        entry,
        "password",
        "password_file",
        "OPENSUBTITLES_PASSWORD_FILE",
    )?;
    cfg = cfg.with_api_key_file(&key).map_err(|e| plugin_err(id, e))?;
    match (username, password) {
        (Some(user), Some(pass)) => {
            cfg = cfg
                .with_login_files(&user, &pass)
                .map_err(|e| plugin_err(id, e))?;
        }
        (None, None) => {}
        _ => {
            return Err(plugin_err(
                id,
                "login requires both username and password files",
            ));
        }
    }
    cfg.validate().map_err(|e| plugin_err(id, e))?;
    Ok(cfg)
}
