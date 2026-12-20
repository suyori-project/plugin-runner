//! `suyori-plugin-runner` entrypoint mounting enabled official public Suyori plugins on one port.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

use std::path::PathBuf;
use std::process::ExitCode;

use suyori_plugin_runner::{BoundRunner, RunnerConfig, build_mounted};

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

struct CliArgs {
    config_path: PathBuf,
    listen_override: Option<String>,
}

async fn run() -> Result<(), String> {
    let args = parse_cli_args()?;
    let mut cfg = RunnerConfig::from_file(&args.config_path).map_err(|e| e.to_string())?;
    cfg.apply_env_overrides().map_err(|e| e.to_string())?;
    if let Some(listen) = args.listen_override {
        cfg.listen = listen;
        cfg.validate().map_err(|e| e.to_string())?;
    }

    let listen_addr = cfg.listen_addr().map_err(|e| e.to_string())?;
    let mounted = build_mounted(&cfg).map_err(|e| e.to_string())?;
    let bound = BoundRunner::bind(listen_addr, mounted)
        .await
        .map_err(|e| e.to_string())?;

    tracing::info!(
        addr = %bound.local_addr(),
        plugin_count = bound.mounted_plugins().len(),
        "suyori-plugin-runner listening on single multiplexed port"
    );
    bound.serve_until_signal().await.map_err(|e| e.to_string())
}

fn parse_cli_args() -> Result<CliArgs, String> {
    let mut config_path: Option<PathBuf> = None;
    let mut listen_override: Option<String> = None;

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--config" => {
                let val = args
                    .next()
                    .ok_or_else(|| "--config requires a path argument".to_owned())?;
                config_path = Some(PathBuf::from(val));
            }
            "--listen" => {
                let val = args
                    .next()
                    .ok_or_else(|| "--listen requires a socket address argument".to_owned())?;
                listen_override = Some(val);
            }
            other => {
                return Err(format!("unknown argument `{other}`"));
            }
        }
    }

    let resolved_config = config_path
        .or_else(|| {
            std::env::var("SUYORI_RUNNER_CONFIG")
                .ok()
                .map(PathBuf::from)
        })
        .unwrap_or_else(|| PathBuf::from("/etc/suyori/plugin-runner.yaml"));

    Ok(CliArgs {
        config_path: resolved_config,
        listen_override,
    })
}
