//! These mounts never inherit another instance's destinations or credentials.

use std::time::Duration;

use suyori_plugin_notify_webhook::WebhookNotifyConfig;
use suyori_plugin_presence_discord::DiscordPresenceConfig;
use suyori_plugin_sdk::read_secret_file;
use suyori_plugin_source_nntp::{NntpCredentials, NntpServerConfig, NntpSourceConfig};
use url::Url;

use super::{opt_pos_u64, opt_string, plugin_err, reject_unknown_keys, reject_unknown_secrets};
use crate::{RunnerError, RunnerPluginEntry};

struct Settings<'a>(&'a RunnerPluginEntry);

impl<'a> Settings<'a> {
    fn new(
        entry: &'a RunnerPluginEntry,
        keys: &[&str],
        files: &[&str],
    ) -> Result<Self, RunnerError> {
        reject_unknown_keys(entry.mount_id(), &entry.config, keys)?;
        reject_unknown_secrets(entry.mount_id(), &entry.secret_files, files)?;
        Ok(Self(entry))
    }

    fn error(&self, detail: impl ToString) -> RunnerError {
        plugin_err(self.0.mount_id(), detail.to_string())
    }

    fn optional(&self, name: &str) -> Result<Option<String>, RunnerError> {
        let value = opt_string(self.0.mount_id(), &self.0.config, name)?;
        if value
            .as_deref()
            .is_some_and(|s| s.chars().any(char::is_control))
        {
            return Err(self.error(format!("invalid `{name}`")));
        }
        Ok(value)
    }

    fn required(&self, name: &str) -> Result<String, RunnerError> {
        self.optional(name)?
            .ok_or_else(|| self.error(format!("missing `{name}`")))
    }

    fn required_file(&self, key: &str) -> Result<&str, RunnerError> {
        self.0
            .secret_files
            .get(key)
            .map(String::as_str)
            .ok_or_else(|| self.error(format!("missing `{key}` file")))
    }

    fn number(&self, key: &str) -> Result<Option<u64>, RunnerError> {
        opt_pos_u64(self.0.mount_id(), &self.0.config, key, None)
    }

    fn timeout(&self) -> Result<Option<Duration>, RunnerError> {
        Ok(self.number("timeout_ms")?.map(Duration::from_millis))
    }
}

pub(crate) fn webhook(entry: &RunnerPluginEntry) -> Result<WebhookNotifyConfig, RunnerError> {
    let settings = Settings::new(
        entry,
        &["allowed_host", "timeout_ms"],
        &["url", "signing_secret", "private_ca"],
    )?;
    // Receivers often embed credentials in a URL path. Never echo that URL.
    let target = read_secret_file(settings.required_file("url")?)
        .map_err(|_| settings.error("cannot read webhook URL"))?;
    let mut config = WebhookNotifyConfig::default()
        .with_default_url(target.expose())
        .with_allowed_hosts([settings.required("allowed_host")?])
        .with_signing_secret_file(settings.required_file("signing_secret")?)
        .map_err(|e| settings.error(e))?;
    if let Some(uri) = entry.secret_files.get("private_ca") {
        config = config
            .with_private_ca_file(uri)
            .map_err(|e| settings.error(e))?;
    }
    if let Some(timeout) = settings.timeout()? {
        config = config.with_request_timeout(timeout);
    }
    config.validate().map_err(|e| settings.error(e))?;
    Ok(config)
}

pub(crate) fn discord(entry: &RunnerPluginEntry) -> Result<DiscordPresenceConfig, RunnerError> {
    let settings = Settings::new(
        entry,
        &[
            "application_id",
            "user_id",
            "profile_id",
            "ipc_path",
            "large_image_key",
            "timeout_ms",
        ],
        &[],
    )?;
    let mut config = DiscordPresenceConfig::default()
        .with_application_id(settings.required("application_id")?)
        .with_user_id(settings.required("user_id")?)
        .with_profile_id(settings.required("profile_id")?)
        .with_ipc_path(settings.required("ipc_path")?);
    if let Some(asset) = settings.optional("large_image_key")? {
        config = config.with_large_image_key(asset);
    }
    if let Some(timeout) = settings.timeout()? {
        config = config.with_request_timeout(timeout);
    }
    config.validate().map_err(|e| settings.error(e))?;
    Ok(config)
}

pub(crate) fn nntp(entry: &RunnerPluginEntry) -> Result<NntpSourceConfig, RunnerError> {
    let settings = Settings::new(
        entry,
        &[
            "host",
            "port",
            "timeout_ms",
            "stream_base_url",
            "session_ttl_secs",
            "probe_sample_segments",
        ],
        &["user", "password", "ca"],
    )?;
    let stream_base_url = settings.required("stream_base_url")?;
    let suffix = format!("{}/streams", entry.mount_path());
    if !Url::parse(&stream_base_url)
        .is_ok_and(|url| url.path().ends_with(&suffix) && url.port() != Some(0))
    {
        return Err(settings.error(format!("expected stream_base_url ending in {suffix}")));
    }

    let mut server = NntpServerConfig::tls(settings.required("host")?);
    if let Some(port) = settings.number("port")? {
        server.port = port
            .try_into()
            .map_err(|_| settings.error("invalid NNTP port"))?;
    }
    if let Some(timeout) = settings.timeout()? {
        server.connect_timeout = timeout;
        server.command_timeout = timeout;
    }
    if let Some(uri) = entry.secret_files.get("ca") {
        server
            .set_ca_file(uri)
            .map_err(|_| settings.error("invalid NNTP CA file"))?;
    }
    if entry.secret_files.contains_key("user") || entry.secret_files.contains_key("password") {
        let credentials = NntpCredentials::from_files(
            settings.required_file("user")?,
            settings.required_file("password")?,
        )
        .map_err(|_| settings.error("invalid NNTP credential files"))?;
        server.credentials = Some(credentials);
    }

    let mut config = NntpSourceConfig {
        server: Some(server),
        stream_base_url,
        ..Default::default()
    };
    if let Some(ttl) = settings.number("session_ttl_secs")? {
        config.session_ttl = Duration::from_secs(ttl);
    }
    if let Some(n) = settings.number("probe_sample_segments")? {
        config.probe_sample_segments = n
            .try_into()
            .map_err(|_| settings.error("invalid probe_sample_segments"))?;
    }
    config.validate().map_err(|e| settings.error(e))?;
    Ok(config)
}
