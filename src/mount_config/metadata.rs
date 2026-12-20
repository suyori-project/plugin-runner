//! Movie and show metadata provider configuration.

use super::provider::Provider;
use crate::{RunnerError, RunnerPluginEntry};
use std::time::Duration;
use suyori_plugin_metadata_tmdb::{TmdbAuthMode, TmdbConfig};
use suyori_plugin_metadata_tvdb::TvdbConfig;

pub(crate) fn tmdb(entry: &RunnerPluginEntry) -> Result<TmdbConfig, RunnerError> {
    let p = Provider::new(
        entry,
        "TMDB",
        &["api_base", "image_base", "auth_mode", "language"],
        &["api_key"],
    )?;
    let mut cfg = TmdbConfig::default();
    if let Some(base) = p.url("api_base")? {
        cfg = cfg.with_api_base(base);
    }
    if let Some(base) = p.url("image_base")? {
        cfg = cfg.with_image_base(base);
    }
    if let Some(mode) = p.string("auth_mode")? {
        cfg = cfg.with_auth_mode(
            TmdbAuthMode::parse(&mode).map_err(|_| p.error("invalid TMDB auth_mode"))?,
        );
    }
    if let Some(lang) = p.string("language")? {
        cfg = cfg.with_default_language(lang);
    }
    if let Some(timeout) = p.timeout()? {
        cfg = cfg.with_request_timeout(timeout);
    }
    cfg = cfg
        .with_api_key_file(&p.required_file("api_key")?)
        .map_err(|_| p.error("cannot load TMDB credential"))?;
    cfg.validate()
        .map_err(|_| p.error("invalid TMDB settings"))?;
    Ok(cfg)
}

pub(crate) fn tvdb(entry: &RunnerPluginEntry) -> Result<TvdbConfig, RunnerError> {
    let p = Provider::new(
        entry,
        "TVDB",
        &["api_base", "token_ttl_secs"],
        &["api_key", "pin"],
    )?;
    let mut cfg = TvdbConfig::default();
    if let Some(base) = p.url("api_base")? {
        cfg = cfg.with_api_base(base);
    }
    if let Some(ttl) = p.positive("token_ttl_secs")? {
        let ttl = Duration::from_secs(ttl);
        if std::time::Instant::now().checked_add(ttl).is_none() {
            return Err(p.error("token_ttl_secs exceeds the platform timer range"));
        }
        cfg = cfg.with_token_ttl(ttl);
    }
    if let Some(timeout) = p.timeout()? {
        cfg = cfg.with_request_timeout(timeout);
    }
    cfg = cfg
        .with_api_key_file(&p.required_file("api_key")?)
        .map_err(|_| p.error("cannot load TVDB credential"))?;
    if let Some(file) = p.file("pin")? {
        cfg = cfg
            .with_pin_file(&file)
            .map_err(|_| p.error("cannot load TVDB PIN"))?;
    }
    cfg.validate()
        .map_err(|_| p.error("invalid TVDB settings"))?;
    Ok(cfg)
}
