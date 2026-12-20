//! Single-port multiplexed ConnectRPC host mounting verified official public Suyori plugins.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod config;
pub mod mount;
mod mount_config;
pub mod server;

use std::net::SocketAddr;

use thiserror::Error;

pub use config::{
    DEFAULT_LISTEN_ADDR, ENV_LISTEN_ADDR, OfficialPluginKind, RunnerConfig, RunnerPluginEntry,
    validate_mount_id,
};
pub use mount::{MountedPlugin, build_mounted};
pub use server::{BoundRunner, MountedPluginInfo, build_multiplexed_router};

/// Errors raised while loading runner configuration, initializing plugins, or serving traffic.
#[derive(Debug, Error)]
pub enum RunnerError {
    /// Failed reading runner YAML configuration from disk.
    #[error("failed reading runner config `{path}`: {source}")]
    Io {
        /// Config file path.
        path: String,
        /// Underlying I/O error.
        #[source]
        source: std::io::Error,
    },

    /// Failed parsing runner YAML configuration.
    #[error("invalid runner YAML configuration at {location}", location = yaml_location(.0))]
    Yaml(#[from] serde_norway::Error),

    /// Declarative runner configuration invariant failure.
    #[error("invalid runner configuration: {0}")]
    InvalidConfig(String),

    /// Individual plugin failed to initialize from its configuration or environment.
    #[error("failed initializing plugin `{plugin}`: {detail}")]
    PluginInit {
        /// Mounted plugin identifier.
        plugin: String,
        /// Safe error detail (never includes decrypted secret values).
        detail: String,
    },

    /// Single-port TCP listener bind error.
    #[error("failed binding runner listener on `{addr}`: {detail}")]
    Bind {
        /// Requested socket address.
        addr: SocketAddr,
        /// Underlying bind error detail.
        detail: String,
    },

    /// Runtime server error while serving HTTP/ConnectRPC traffic.
    #[error("runner server failed: {0}")]
    Serve(String),
}

// Avoid diagnostic strings containing malformed inline credentials.
fn yaml_location(error: &serde_norway::Error) -> String {
    error
        .location()
        .map(|p| format!("line {}, column {}", p.line(), p.column()))
        .unwrap_or_else(|| "unknown location".to_owned())
}
