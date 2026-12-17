use std::net::SocketAddr;

use suyori_plugin_enrichment_aniskip::AniSkipConfig;
use suyori_plugin_intel_rules::IntelRulesConfig;
use suyori_plugin_mapping_ids::MappingPluginConfig;
use suyori_plugin_metadata_anilist::AniListMetadataConfig;
use suyori_plugin_presence_discord::DiscordPresenceConfig;
use suyori_plugin_runner::{BoundRunner, MountedPlugin, RunnerConfig};
use suyori_plugin_sdk::conformance::assert_plugin_conformance_tcp;
use suyori_plugin_storage_local::LocalStorageConfig;
use tokio::sync::oneshot;

#[test]
fn runner_config_rejects_duplicates_and_port_collisions() {
    let valid = RunnerConfig::from_yaml_str(
        r#"
plugins:
  - kind: metadata_anilist
    listen: "127.0.0.1:8103"
  - kind: mapping_ids
    listen: "127.0.0.1:8105"
"#,
    );
    assert!(valid.is_ok());

    let dup_kind = RunnerConfig::from_yaml_str(
        r#"
plugins:
  - kind: mapping_ids
    listen: "127.0.0.1:8105"
  - kind: mapping_ids
    listen: "127.0.0.1:8106"
"#,
    );
    assert!(dup_kind.is_err());

    let port_collision = RunnerConfig::from_yaml_str(
        r#"
plugins:
  - kind: mapping_ids
    listen: "127.0.0.1:8105"
  - kind: intel_rules
    listen: "127.0.0.1:8105"
"#,
    );
    assert!(port_collision.is_err());
}

#[tokio::test]
async fn runner_hosts_multiple_official_plugins_over_tcp_with_conformance() {
    let dir = tempfile::tempdir().expect("tempdir");
    let ephemeral: SocketAddr = "127.0.0.1:0".parse().expect("addr");

    let mounted = vec![
        MountedPlugin {
            name: "metadata_anilist".into(),
            listen: ephemeral,
            router: suyori_plugin_metadata_anilist::build_router(AniListMetadataConfig::default()),
        },
        MountedPlugin {
            name: "mapping_ids".into(),
            listen: ephemeral,
            router: suyori_plugin_mapping_ids::build_router(MappingPluginConfig::default()),
        },
        MountedPlugin {
            name: "intel_rules".into(),
            listen: ephemeral,
            router: suyori_plugin_intel_rules::build_router(IntelRulesConfig::default()),
        },
        MountedPlugin {
            name: "storage_local".into(),
            listen: ephemeral,
            router: suyori_plugin_storage_local::build_router(LocalStorageConfig::new(dir.path())),
        },
        MountedPlugin {
            name: "enrichment_aniskip".into(),
            listen: ephemeral,
            router: suyori_plugin_enrichment_aniskip::build_router(AniSkipConfig::default()),
        },
        MountedPlugin {
            name: "presence_discord".into(),
            listen: ephemeral,
            router: suyori_plugin_presence_discord::build_router(DiscordPresenceConfig::default()),
        },
    ];

    let bound = BoundRunner::bind(mounted).await.expect("bind runner");
    let endpoints = bound.bound_endpoints();
    assert_eq!(endpoints.len(), 6);

    let (tx, rx) = oneshot::channel::<()>();
    let serve_task = tokio::spawn(async move {
        bound
            .serve_until(async {
                let _ = rx.await;
            })
            .await
            .expect("serve_until clean");
    });

    for (name, addr) in endpoints {
        assert_plugin_conformance_tcp(addr)
            .await
            .unwrap_or_else(|e| panic!("conformance failed for `{name}` at {addr}: {e}"));
    }

    let _ = tx.send(());
    serve_task.await.expect("runner drained cleanly");
}
