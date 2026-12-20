//! Typed YAML + environment configuration helpers for mounted plugins.

mod core_plugins;
mod enrichment;
mod indexers;
mod media_plugins;
mod metadata;
mod opt_in;
mod provider;
mod trackers;

pub(crate) use indexers::{newznab, prowlarr, torznab};
pub(crate) use metadata::{tmdb, tvdb};
pub(crate) use opt_in::{discord, nntp, webhook};
pub(crate) use trackers::{mal, simkl, trakt};

use std::collections::BTreeMap;

use serde_json::Value;

use crate::RunnerError;
use crate::config::{RunnerPluginEntry, validate_file_uri};

pub(crate) use core_plugins::{
    build_library_anilist_config, build_metadata_anidb_config, build_metadata_anilist_config,
    build_oidc_config,
};
pub(crate) use enrichment::{build_aniskip_config, build_opensubtitles_config};
pub(crate) use media_plugins::{
    build_intel_rules_config, build_mapping_ids_config, build_source_http_config,
    build_storage_local_config,
};

pub(crate) fn resolve_secret_uri(
    plugin_id: &str,
    entry: &RunnerPluginEntry,
    secret_key: &str,
    config_key: &str,
    env_key: &str,
) -> Result<Option<String>, RunnerError> {
    let configured = opt_file_uri(plugin_id, &entry.config, config_key)?;
    if let Some(uri) = entry.secret_files.get(secret_key) {
        validate_file_uri(plugin_id, secret_key, uri)?;
        return Ok(Some(uri.trim().to_owned()));
    }
    if let Some(uri) = configured {
        return Ok(Some(uri));
    }
    if let Some(uri) = env_non_empty(env_key) {
        validate_file_uri(plugin_id, env_key, &uri)?;
        return Ok(Some(uri));
    }
    Ok(None)
}

pub(crate) fn reject_unknown_keys(
    plugin_id: &str,
    map: &BTreeMap<String, Value>,
    allowed: &[&str],
) -> Result<(), RunnerError> {
    for key in map.keys() {
        if !allowed.contains(&key.as_str()) {
            return Err(plugin_err(plugin_id, format!("unknown config key `{key}`")));
        }
    }
    Ok(())
}

pub(crate) fn reject_unknown_secrets(
    plugin_id: &str,
    map: &BTreeMap<String, String>,
    allowed: &[&str],
) -> Result<(), RunnerError> {
    for key in map.keys() {
        if !allowed.contains(&key.as_str()) {
            return Err(plugin_err(
                plugin_id,
                format!("unknown secret_files key `{key}`"),
            ));
        }
    }
    Ok(())
}

pub(crate) fn opt_string(
    plugin_id: &str,
    map: &BTreeMap<String, Value>,
    key: &str,
) -> Result<Option<String>, RunnerError> {
    let Some(val) = map.get(key) else {
        return Ok(None);
    };
    let raw = val
        .as_str()
        .ok_or_else(|| plugin_err(plugin_id, format!("`{key}` must be a string")))?;
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(plugin_err(plugin_id, format!("`{key}` must not be empty")));
    }
    Ok(Some(trimmed.to_owned()))
}

pub(crate) fn opt_file_uri(
    plugin_id: &str,
    map: &BTreeMap<String, Value>,
    key: &str,
) -> Result<Option<String>, RunnerError> {
    let Some(uri) = opt_string(plugin_id, map, key)? else {
        return Ok(None);
    };
    validate_file_uri(plugin_id, key, &uri)?;
    Ok(Some(uri))
}

pub(crate) fn opt_bool(
    plugin_id: &str,
    map: &BTreeMap<String, Value>,
    key: &str,
) -> Result<Option<bool>, RunnerError> {
    let Some(val) = map.get(key) else {
        return Ok(None);
    };
    val.as_bool()
        .map(Some)
        .ok_or_else(|| plugin_err(plugin_id, format!("`{key}` must be a boolean")))
}

pub(crate) fn opt_bool_or_env(
    plugin_id: &str,
    map: &BTreeMap<String, Value>,
    key: &str,
    env_key: &str,
) -> Result<Option<bool>, RunnerError> {
    if let Some(flag) = opt_bool(plugin_id, map, key)? {
        return Ok(Some(flag));
    }
    let Some(raw) = env_non_empty(env_key) else {
        return Ok(None);
    };
    match raw.to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => Ok(Some(true)),
        "0" | "false" | "no" | "off" => Ok(Some(false)),
        _ => Err(plugin_err(
            plugin_id,
            format!("`{env_key}` must be a boolean"),
        )),
    }
}

pub(crate) fn opt_u64(
    plugin_id: &str,
    map: &BTreeMap<String, Value>,
    key: &str,
    env_key: Option<&str>,
) -> Result<Option<u64>, RunnerError> {
    if let Some(val) = map.get(key) {
        let n = val.as_u64().ok_or_else(|| {
            plugin_err(plugin_id, format!("`{key}` must be a non-negative integer"))
        })?;
        return Ok(Some(n));
    }
    let Some(ek) = env_key.and_then(env_non_empty) else {
        return Ok(None);
    };
    ek.parse::<u64>()
        .map(Some)
        .map_err(|e| plugin_err(plugin_id, format!("invalid integer for `{key}`: {e}")))
}

pub(crate) fn opt_pos_u64(
    plugin_id: &str,
    map: &BTreeMap<String, Value>,
    key: &str,
    env_key: Option<&str>,
) -> Result<Option<u64>, RunnerError> {
    let Some(n) = opt_u64(plugin_id, map, key, env_key)? else {
        return Ok(None);
    };
    if n == 0 {
        return Err(plugin_err(
            plugin_id,
            format!("`{key}` must be greater than zero"),
        ));
    }
    Ok(Some(n))
}

pub(crate) fn opt_u32(
    plugin_id: &str,
    map: &BTreeMap<String, Value>,
    key: &str,
) -> Result<Option<u32>, RunnerError> {
    let Some(n) = opt_u64(plugin_id, map, key, None)? else {
        return Ok(None);
    };
    u32::try_from(n)
        .map(Some)
        .map_err(|_| plugin_err(plugin_id, format!("`{key}` out of u32 range")))
}

pub(crate) fn opt_pos_u32_or_env(
    plugin_id: &str,
    map: &BTreeMap<String, Value>,
    key: &str,
    env_key: &str,
) -> Result<Option<u32>, RunnerError> {
    let Some(n) = opt_pos_u64(plugin_id, map, key, Some(env_key))? else {
        return Ok(None);
    };
    u32::try_from(n)
        .map(Some)
        .map_err(|_| plugin_err(plugin_id, format!("`{key}` out of u32 range")))
}

pub(crate) fn opt_string_list(
    plugin_id: &str,
    map: &BTreeMap<String, Value>,
    key: &str,
) -> Result<Option<Vec<String>>, RunnerError> {
    let Some(val) = map.get(key) else {
        return Ok(None);
    };
    match val {
        Value::String(s) => Ok(Some(
            s.split(',')
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(ToOwned::to_owned)
                .collect(),
        )),
        Value::Array(items) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                let s = item
                    .as_str()
                    .map(str::trim)
                    .filter(|v| !v.is_empty())
                    .ok_or_else(|| {
                        plugin_err(
                            plugin_id,
                            format!("`{key}` entries must be non-empty strings"),
                        )
                    })?;
                out.push(s.to_owned());
            }
            Ok(Some(out))
        }
        _ => Err(plugin_err(
            plugin_id,
            format!("`{key}` must be a string or list of strings"),
        )),
    }
}

pub(crate) fn env_non_empty(key: &str) -> Option<String> {
    std::env::var(key)
        .ok()
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty())
}

pub(crate) fn plugin_err(plugin_id: &str, detail: impl ToString) -> RunnerError {
    RunnerError::PluginInit {
        plugin: plugin_id.to_owned(),
        detail: detail.to_string(),
    }
}
