//! `suyori-plugin-runner` entrypoint mounting enabled official public Suyori plugins.

#![forbid(unsafe_code)]

use std::path::PathBuf;
use std::process::ExitCode;

use suyori_plugin_runner::{BoundRunner, RunnerConfig, build_mounted_from_env};

#[tokio::main]
async fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .json()
        .init();

    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            tracing::error!(error = %err, "suyori-plugin-runner exited with error");
            ExitCode::FAILURE
        }
    }
}

async fn run() -> Result<(), String> {
    let config_path = parse_config_path();
    let cfg = RunnerConfig::from_file(&config_path).map_err(|e| e.to_string())?;
    let mounted = build_mounted_from_env(&cfg).map_err(|e| e.to_string())?;
    let bound = BoundRunner::bind(mounted)
        .await
        .map_err(|e| e.to_string())?;
    bound
        .serve_until(wait_for_shutdown_signal())
        .await
        .map_err(|e| e.to_string())
}

fn parse_config_path() -> PathBuf {
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--config"
            && let Some(val) = args.next()
        {
            return PathBuf::from(val);
        }
    }
    std::env::var("SUYORI_RUNNER_CONFIG")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("/etc/suyori/plugin-runner.yaml"))
}

async fn wait_for_shutdown_signal() {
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
