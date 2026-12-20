//! Application credentials and endpoints for per-user OAuth providers.

use super::provider::Provider;
use crate::{RunnerError, RunnerPluginEntry};
use suyori_plugin_library_mal::MalConfig;
use suyori_plugin_library_simkl::SimklConfig;
use suyori_plugin_library_trakt::TraktConfig;

const APP_FILES: &[&str] = &["client_id", "client_secret"];

pub(crate) fn simkl(entry: &RunnerPluginEntry) -> Result<SimklConfig, RunnerError> {
    let p = Provider::new(
        entry,
        "SIMKL",
        &[
            "client_id",
            "api_base",
            "oauth_authorize_url",
            "oauth_token_url",
        ],
        APP_FILES,
    )?;
    let mut cfg = SimklConfig::default()
        .with_client_id(p.client_id()?)
        .with_client_secret_file(&p.required_file("client_secret")?)
        .map_err(|_| p.error("cannot load Simkl client secret"))?;
    if let Some(url) = p.url("api_base")? {
        cfg = cfg.with_api_base(url);
    }
    if let Some(url) = p.url("oauth_authorize_url")? {
        cfg = cfg.with_oauth_authorize_url(url);
    }
    if let Some(url) = p.url("oauth_token_url")? {
        cfg = cfg.with_oauth_token_url(url);
    }
    if let Some(timeout) = p.timeout()? {
        cfg = cfg.with_request_timeout(timeout);
    }
    cfg.validate_urls()
        .map_err(|_| p.error("invalid Simkl endpoint"))?;
    Ok(cfg)
}

pub(crate) fn trakt(entry: &RunnerPluginEntry) -> Result<TraktConfig, RunnerError> {
    let p = Provider::new(
        entry,
        "TRAKT",
        &[
            "client_id",
            "api_base",
            "oauth_authorize_url",
            "oauth_token_url",
            "oauth_redirect_uri",
        ],
        APP_FILES,
    )?;
    let mut cfg = TraktConfig::default().with_client_id(p.client_id()?);
    if let Some(url) = p.url("api_base")? {
        cfg = cfg.with_api_base(url);
    }
    if let Some(url) = p.url("oauth_authorize_url")? {
        cfg = cfg.with_oauth_authorize_url(url);
    }
    if let Some(url) = p.url("oauth_token_url")? {
        cfg = cfg.with_oauth_token_url(url);
    }
    if let Some(url) = p.string("oauth_redirect_uri")? {
        cfg = cfg.with_oauth_redirect_uri(url);
    }
    if let Some(timeout) = p.timeout()? {
        cfg = cfg.with_request_timeout(timeout);
    }
    // Accepted by Trakt for legacy deployments. Public PKCE grants do not send this secret.
    if let Some(file) = p.file("client_secret")? {
        cfg = cfg
            .with_client_secret_file(&file)
            .map_err(|_| p.error("cannot load Trakt client secret"))?;
    }
    cfg.validate_urls()
        .map_err(|_| p.error("invalid Trakt endpoint or callback"))?;
    Ok(cfg)
}

pub(crate) fn mal(entry: &RunnerPluginEntry) -> Result<MalConfig, RunnerError> {
    let p = Provider::new(
        entry,
        "MAL",
        &["client_id", "api_base", "oauth_base"],
        APP_FILES,
    )?;
    let mut cfg = MalConfig::default().with_client_id(p.client_id()?);
    if let Some(url) = p.url("api_base")? {
        cfg = cfg.with_api_base(url);
    }
    if let Some(url) = p.url("oauth_base")? {
        cfg = cfg.with_oauth_base(url);
    }
    if let Some(timeout) = p.timeout()? {
        cfg = cfg.with_request_timeout(timeout);
    }
    if let Some(file) = p.file("client_secret")? {
        cfg = cfg
            .with_client_secret_file(&file)
            .map_err(|_| p.error("cannot load MyAnimeList client secret"))?;
    }
    cfg.validate_urls()
        .map_err(|_| p.error("invalid MyAnimeList endpoint"))?;
    Ok(cfg)
}
