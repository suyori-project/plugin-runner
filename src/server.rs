//! Single-port path-prefix multiplexing router and bound server lifecycle.

use std::collections::BTreeSet;
use std::future::Future;
use std::net::SocketAddr;
use std::sync::Arc;

use serde::Serialize;
use suyori_plugin_sdk::axum::http::StatusCode;
use suyori_plugin_sdk::axum::routing::get;
use suyori_plugin_sdk::axum::{Json, Router};
use tokio::net::TcpListener;

use crate::RunnerError;
use crate::config::validate_mount_id;
use crate::mount::MountedPlugin;

/// Metadata describing a single mounted plugin exposed by the runner and `GET /healthz`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MountedPluginInfo {
    /// Mounted plugin identifier segment.
    pub id: String,
    /// Official plugin kind name when built from [`crate::OfficialPluginKind`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// URL mount prefix (`/plugins/<id>`).
    pub path: String,
}

#[derive(Debug, Serialize)]
struct RunnerHealthResponse {
    status: &'static str,
    plugins: Vec<MountedPluginInfo>,
}

/// Assemble a single multiplexed Axum [`Router`] exposing `GET /healthz` and every plugin nested
/// beneath `/plugins/<id>`.
pub fn build_multiplexed_router(
    mounted: Vec<MountedPlugin>,
) -> Result<(Router, Vec<MountedPluginInfo>), RunnerError> {
    if mounted.is_empty() {
        return Err(RunnerError::InvalidConfig(
            "runner must mount at least one plugin".into(),
        ));
    }

    let mut seen_ids = BTreeSet::new();
    let mut infos = Vec::with_capacity(mounted.len());
    let mut app = Router::new();

    for plugin in mounted {
        validate_mount_id(&plugin.id)?;
        if !seen_ids.insert(plugin.id.clone()) {
            return Err(RunnerError::InvalidConfig(format!(
                "duplicate mounted plugin id `{}`",
                plugin.id
            )));
        }

        let mount_path = format!("/plugins/{}", plugin.id);
        infos.push(MountedPluginInfo {
            id: plugin.id,
            kind: plugin.kind.map(|k| k.as_str().to_owned()),
            path: mount_path.clone(),
        });
        app = app.nest(&mount_path, plugin.router);
    }

    let health_plugins = Arc::new(infos.clone());
    app = app.route(
        "/healthz",
        get(move || {
            let plugins = Arc::clone(&health_plugins);
            async move {
                (
                    StatusCode::OK,
                    Json(RunnerHealthResponse {
                        status: "ok",
                        plugins: (*plugins).clone(),
                    }),
                )
            }
        }),
    );

    Ok((app, infos))
}

/// Bound single-port multiplexed plugin runner ready to serve HTTP and ConnectRPC traffic.
pub struct BoundRunner {
    local_addr: SocketAddr,
    listener: TcpListener,
    router: Router,
    plugins: Vec<MountedPluginInfo>,
}

impl BoundRunner {
    /// Bind a single TCP listener at `addr` serving all `mounted` plugins under `/plugins/<id>`
    /// plus `GET /healthz`.
    pub async fn bind(addr: SocketAddr, mounted: Vec<MountedPlugin>) -> Result<Self, RunnerError> {
        let (router, plugins) = build_multiplexed_router(mounted)?;
        let listener = TcpListener::bind(addr)
            .await
            .map_err(|err| RunnerError::Bind {
                addr,
                detail: err.to_string(),
            })?;
        let local_addr = listener.local_addr().map_err(|err| RunnerError::Bind {
            addr,
            detail: err.to_string(),
        })?;
        Ok(Self {
            local_addr,
            listener,
            router,
            plugins,
        })
    }

    /// Construct a [`BoundRunner`] from a pre-bound [`TcpListener`].
    ///
    /// Useful when callers need to know the ephemeral port before constructing plugin URLs.
    pub fn from_listener(
        listener: TcpListener,
        mounted: Vec<MountedPlugin>,
    ) -> Result<Self, RunnerError> {
        let (router, plugins) = build_multiplexed_router(mounted)?;
        let local_addr = listener.local_addr().map_err(|err| RunnerError::Bind {
            addr: SocketAddr::from(([0, 0, 0, 0], 0)),
            detail: err.to_string(),
        })?;
        Ok(Self {
            local_addr,
            listener,
            router,
            plugins,
        })
    }

    /// Return the actual bound local socket address (useful when binding port `0` in tests).
    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    /// Return metadata for every plugin mounted on this runner.
    pub fn mounted_plugins(&self) -> &[MountedPluginInfo] {
        &self.plugins
    }

    /// Return the full `http://<local_addr>/plugins/<id>` endpoint URI for a mounted plugin.
    pub fn plugin_endpoint_uri(&self, mount_id: &str) -> Option<String> {
        self.plugins
            .iter()
            .find(|p| p.id == mount_id)
            .map(|p| format!("http://{}{}", self.local_addr, p.path))
    }

    /// Serve all mounted plugins over the single TCP listener until `shutdown` resolves.
    pub async fn serve_until<F>(self, shutdown: F) -> Result<(), RunnerError>
    where
        F: Future<Output = ()> + Send + 'static,
    {
        for plugin in &self.plugins {
            tracing::info!(
                plugin = %plugin.id,
                kind = plugin.kind.as_deref().unwrap_or("custom"),
                path = %plugin.path,
                addr = %self.local_addr,
                "mounted official plugin on multiplexed runner"
            );
        }
        suyori_contracts::connectrpc::axum::serve(self.listener, self.router)
            .with_graceful_shutdown(shutdown)
            .await
            .map_err(|err| RunnerError::Serve(err.to_string()))
    }

    /// Serve until Ctrl-C or SIGTERM is received.
    pub async fn serve_until_signal(self) -> Result<(), RunnerError> {
        self.serve_until(shutdown_signal()).await
    }
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };

    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut sig) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            sig.recv().await;
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
}
