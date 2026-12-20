//! Settings shared by optional provider mounts.

use super::{
    env_non_empty, opt_pos_u64, opt_string, plugin_err, reject_unknown_keys,
    reject_unknown_secrets, resolve_secret_uri,
};
use crate::{RunnerError, RunnerPluginEntry, config::validate_file_uri};
use std::time::Duration;
use suyori_plugin_sdk::read_secret_file;
use url::Url;

pub(super) struct Provider<'a> {
    pub(super) entry: &'a RunnerPluginEntry,
    prefix: &'static str,
}

impl<'a> Provider<'a> {
    pub(super) fn new(
        entry: &'a RunnerPluginEntry,
        prefix: &'static str,
        settings: &[&str],
        files: &[&str],
    ) -> Result<Self, RunnerError> {
        let id = entry.mount_id();
        let aliases: Vec<String> = files.iter().map(|key| format!("{key}_file")).collect();
        let mut keys = settings.to_vec();
        keys.push("timeout_ms");
        keys.extend(aliases.iter().map(String::as_str));
        reject_unknown_keys(id, &entry.config, &keys)?;
        reject_unknown_secrets(id, &entry.secret_files, files)?;
        for (key, alias) in files.iter().zip(aliases.iter()) {
            if entry.config.contains_key(alias) && entry.secret_files.contains_key(*key) {
                return Err(plugin_err(id, format!("provide one file for `{key}`")));
            }
        }
        Ok(Self { entry, prefix })
    }

    fn env_key(&self, key: &str) -> String {
        format!("{}_{}", self.prefix, key.to_ascii_uppercase())
    }

    pub(super) fn error(&self, detail: impl ToString) -> RunnerError {
        plugin_err(self.entry.mount_id(), detail)
    }

    pub(super) fn string(&self, key: &str) -> Result<Option<String>, RunnerError> {
        let value = opt_string(self.entry.mount_id(), &self.entry.config, key)?
            .or_else(|| env_non_empty(&self.env_key(key)));
        if value
            .as_deref()
            .is_some_and(|s| s.chars().any(char::is_control))
        {
            return Err(self.error(format!("invalid `{key}`")));
        }
        Ok(value)
    }

    pub(super) fn url(&self, key: &str) -> Result<Option<String>, RunnerError> {
        let value = self.string(key)?;
        if let Some(raw) = &value {
            let valid = Url::parse(raw).is_ok_and(|url| {
                matches!(url.scheme(), "http" | "https")
                    && url.host().is_some()
                    && url.username().is_empty()
                    && url.password().is_none()
                    && url.query().is_none()
                    && url.fragment().is_none()
            });
            if !valid {
                return Err(self.error(format!(
                    "expected a credential-free HTTP(S) URL for `{key}`"
                )));
            }
        }
        Ok(value)
    }

    pub(super) fn required_url(&self, key: &str) -> Result<String, RunnerError> {
        self.url(key)?
            .ok_or_else(|| self.error(format!("missing `{key}`")))
    }

    pub(super) fn file(&self, key: &str) -> Result<Option<String>, RunnerError> {
        let field = format!("{key}_file");
        resolve_secret_uri(
            self.entry.mount_id(),
            self.entry,
            key,
            &field,
            &self.env_key(&field),
        )
    }

    pub(super) fn required_file(&self, key: &str) -> Result<String, RunnerError> {
        self.file(key)?
            .ok_or_else(|| self.error(format!("missing `{key}` file")))
    }

    pub(super) fn positive(&self, key: &str) -> Result<Option<u64>, RunnerError> {
        opt_pos_u64(
            self.entry.mount_id(),
            &self.entry.config,
            key,
            Some(&self.env_key(key)),
        )
    }

    pub(super) fn timeout(&self) -> Result<Option<Duration>, RunnerError> {
        Ok(self.positive("timeout_ms")?.map(Duration::from_millis))
    }

    pub(super) fn client_id(&self) -> Result<String, RunnerError> {
        client_id(self.entry, self.prefix)?
            .ok_or_else(|| self.error("missing `client_id` or its mounted file"))
    }
}

// Public client IDs may be configured directly, or mounted alongside the app secret.
// A declared YAML ID takes precedence over environment fallbacks, whichever form is used.
pub(super) fn client_id(
    entry: &RunnerPluginEntry,
    prefix: &str,
) -> Result<Option<String>, RunnerError> {
    let id = entry.mount_id();
    let mut plain = opt_string(id, &entry.config, "client_id")?;
    let mut uri = super::opt_file_uri(id, &entry.config, "client_id_file")?;
    if let Some(file) = entry.secret_files.get("client_id") {
        if uri.is_some() {
            return Err(plugin_err(id, "provide one file for `client_id`"));
        }
        uri = Some(file.clone());
    }
    if plain.is_none() && uri.is_none() {
        uri = env_non_empty(&format!("{prefix}_CLIENT_ID_FILE"));
        plain = env_non_empty(&format!("{prefix}_CLIENT_ID"));
    }
    if let Some(file) = uri {
        if plain.is_some() {
            return Err(plugin_err(id, "provide one `client_id` or file"));
        }
        validate_file_uri(id, "client_id", &file)?;
        plain = Some(
            read_secret_file(&file)
                .map_err(|_| plugin_err(id, "cannot read client ID file"))?
                .expose()
                .to_owned(),
        );
    }
    if plain
        .as_ref()
        .is_some_and(|s| s.contains("://") || s.chars().any(char::is_control))
    {
        return Err(plugin_err(id, "invalid client ID"));
    }
    Ok(plain)
}
