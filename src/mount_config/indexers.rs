//! Generic authenticated XML and REST release search.

use super::{env_non_empty, provider::Provider};
use crate::{RunnerError, RunnerPluginEntry};
use serde_json::Value;
use std::time::Duration;
use suyori_plugin_indexer_newznab::NewznabConfig;
use suyori_plugin_indexer_prowlarr::ProwlarrConfig;
use suyori_plugin_indexer_torznab::TorznabConfig;

const XML_KEYS: &[&str] = &[
    "endpoint",
    "indexer_name",
    "categories",
    "max_payload_bytes",
];

fn ids(p: &Provider<'_>, key: &str, env: &str) -> Result<Vec<u32>, RunnerError> {
    let invalid = || {
        p.error(format!(
            "`{key}` must be a nonempty array of positive integers"
        ))
    };
    let values = match p.entry.config.get(key) {
        Some(Value::Array(items)) => items
            .iter()
            .map(|v| {
                v.as_u64()
                    .and_then(|n| u32::try_from(n).ok())
                    .ok_or_else(invalid)
            })
            .collect::<Result<Vec<_>, _>>()?,
        Some(_) => return Err(invalid()),
        None => match env_non_empty(env) {
            Some(raw) => raw
                .split(',')
                .map(|s| s.trim().parse::<u32>().map_err(|_| invalid()))
                .collect::<Result<Vec<_>, _>>()?,
            None => return Ok(Vec::new()),
        },
    };
    if values.is_empty() || values.contains(&0) {
        return Err(invalid());
    }
    Ok(values)
}

fn limits(p: &Provider<'_>, timeout: &mut Duration, max: &mut usize) -> Result<(), RunnerError> {
    if let Some(t) = p.timeout()? {
        if t > Duration::from_secs(120) {
            return Err(p.error("timeout_ms must be at most 120000"));
        }
        *timeout = t;
    }
    if let Some(n) = p.positive("max_payload_bytes")? {
        *max = usize::try_from(n)
            .map_err(|_| p.error("max_payload_bytes exceeds the platform limit"))?;
    }
    Ok(())
}

pub(crate) fn prowlarr(entry: &RunnerPluginEntry) -> Result<ProwlarrConfig, RunnerError> {
    let p = Provider::new(
        entry,
        "PROWLARR",
        &["base_url", "indexer_ids", "max_payload_bytes"],
        &["api_key"],
    )?;
    let mut cfg =
        ProwlarrConfig::from_secret_file(p.required_url("base_url")?, &p.required_file("api_key")?)
            .map_err(|_| p.error("invalid Prowlarr endpoint or credential file"))?;
    cfg.indexer_ids = ids(&p, "indexer_ids", "PROWLARR_INDEXER_IDS")?
        .into_iter()
        .map(|n| i32::try_from(n).map_err(|_| p.error("indexer ID exceeds i32 range")))
        .collect::<Result<_, _>>()?;
    limits(&p, &mut cfg.timeout, &mut cfg.max_payload_bytes)?;
    Ok(cfg)
}

pub(crate) fn torznab(entry: &RunnerPluginEntry) -> Result<TorznabConfig, RunnerError> {
    let p = Provider::new(entry, "TORZNAB", XML_KEYS, &["api_key"])?;
    let mut cfg =
        TorznabConfig::from_secret_file(p.required_url("endpoint")?, &p.required_file("api_key")?)
            .map_err(|_| p.error("invalid Torznab endpoint or credential file"))?;
    if let Some(name) = p.string("indexer_name")? {
        cfg.indexer_name = name;
    }
    cfg.categories = ids(&p, "categories", "TORZNAB_CATEGORIES")?;
    limits(&p, &mut cfg.timeout, &mut cfg.max_payload_bytes)?;
    Ok(cfg)
}

pub(crate) fn newznab(entry: &RunnerPluginEntry) -> Result<NewznabConfig, RunnerError> {
    let p = Provider::new(entry, "NEWZNAB", XML_KEYS, &["api_key"])?;
    let mut cfg =
        NewznabConfig::from_secret_file(p.required_url("endpoint")?, &p.required_file("api_key")?)
            .map_err(|_| p.error("invalid Newznab endpoint or credential file"))?;
    if let Some(name) = p.string("indexer_name")? {
        cfg.indexer_name = name;
    }
    cfg.categories = ids(&p, "categories", "NEWZNAB_CATEGORIES")?;
    limits(&p, &mut cfg.timeout, &mut cfg.max_payload_bytes)?;
    Ok(cfg)
}
