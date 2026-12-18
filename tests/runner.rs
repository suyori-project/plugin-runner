use std::fs;
use std::path::Path;

use http::Uri;
use serde_json::Value;
use suyori_contracts::connectrpc::Protocol;
use suyori_contracts::connectrpc::client::ClientConfig;
use suyori_contracts::suyori::plugin::v1::{
    GetStorageDirectUrlRequest, ListStorageItemsRequest, StoragePluginServiceClient,
};
use suyori_plugin_runner::{
    BoundRunner, DEFAULT_LISTEN_ADDR, MountedPlugin, RunnerConfig, build_mounted, validate_mount_id,
};
use suyori_plugin_sdk::axum::{Json, Router as AxumRouter, routing::get};
use suyori_plugin_sdk::build_http_client;
use suyori_plugin_sdk::conformance::assert_plugin_conformance_uri;
use tokio::net::TcpListener;
use tokio::sync::oneshot;

#[test]
fn runner_config_validation_enforces_invariants() {
    // 1. Minimal config uses default single-port listen address.
    let valid = RunnerConfig::from_yaml_str(
        r#"
plugins:
  - kind: metadata_anilist
  - kind: mapping_ids
"#,
    )
    .expect("minimal config valid");
    assert_eq!(valid.listen, DEFAULT_LISTEN_ADDR);
    assert_eq!(valid.plugins[0].mount_id(), "metadata_anilist");
    assert_eq!(valid.plugins[0].mount_path(), "/plugins/metadata_anilist");

    // 2. Duplicate implicit mount IDs are rejected.
    let dup_implicit = RunnerConfig::from_yaml_str(
        r#"
plugins:
  - kind: mapping_ids
  - kind: mapping_ids
"#,
    );
    assert!(dup_implicit.is_err());

    // 3. Same kind with distinct explicit mount IDs is permitted.
    let distinct_ids = RunnerConfig::from_yaml_str(
        r#"
listen: "127.0.0.1:50051"
plugins:
  - kind: mapping_ids
    id: mapping_primary
  - kind: mapping_ids
    id: mapping_secondary
"#,
    );
    assert!(distinct_ids.is_ok());

    // 4. Duplicate explicit mount IDs are rejected.
    let dup_explicit = RunnerConfig::from_yaml_str(
        r#"
plugins:
  - kind: mapping_ids
    id: shared_id
  - kind: intel_rules
    id: shared_id
"#,
    );
    assert!(dup_explicit.is_err());

    // 5. Empty or all-disabled plugin set is rejected.
    let all_disabled = RunnerConfig::from_yaml_str(
        r#"
plugins:
  - kind: mapping_ids
    enabled: false
"#,
    );
    assert!(all_disabled.is_err());

    // 6. Invalid listen SocketAddr is rejected.
    let bad_listen = RunnerConfig::from_yaml_str(
        r#"
listen: "not-a-socket-addr"
plugins:
  - kind: mapping_ids
"#,
    );
    assert!(bad_listen.is_err());

    // 7. Unsafe path-segment mount IDs are rejected.
    for bad_id in ["", "../escape", "nested/path", "has space", "dot.name"] {
        assert!(
            validate_mount_id(bad_id).is_err(),
            "mount id `{bad_id}` must be rejected"
        );
    }

    // 8. Non-file:// secret reference is rejected.
    let inline_secret = RunnerConfig::from_yaml_str(
        r#"
plugins:
  - kind: storage_local
    config:
      root_dir: "/tmp"
    secret_files:
      signing_key: "inline-not-allowed"
"#,
    );
    assert!(inline_secret.is_err());
}

#[test]
fn default_container_config_parses_and_mounts_cleanly() {
    let default_cfg_path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("config/plugin-runner.default.yaml");
    let cfg = RunnerConfig::from_file(&default_cfg_path).expect("default config valid");
    let mounted = build_mounted(&cfg).expect("default plugins mount");
    assert_eq!(mounted.len(), 6);
}

#[test]
fn plugin_mount_rejects_unknown_config_keys_and_missing_required_fields() {
    let unknown_key = RunnerConfig::from_yaml_str(
        r#"
plugins:
  - kind: intel_rules
    config:
      nonexistent_option: true
"#,
    )
    .expect("yaml valid");
    assert!(build_mounted(&unknown_key).is_err());

    let missing_root = RunnerConfig::from_yaml_str(
        r#"
plugins:
  - kind: storage_local
"#,
    )
    .expect("yaml valid");
    assert!(build_mounted(&missing_root).is_err());

    let disabled_skipped = RunnerConfig::from_yaml_str(
        r#"
plugins:
  - kind: mapping_ids
  - kind: storage_local
    enabled: false
"#,
    )
    .expect("yaml valid");
    let mounted = build_mounted(&disabled_skipped).expect("disabled plugin skipped");
    assert_eq!(mounted.len(), 1);
    assert_eq!(mounted[0].id, "mapping_ids");
}

#[tokio::test]
async fn single_port_multiplexed_runner_hosts_all_eight_m1_plugins_with_conformance_and_streaming()
{
    let temp = tempfile::tempdir().expect("tempdir");

    // Prepare temp fixtures for plugins requiring files or directories.
    let media_dir = temp.path().join("media");
    fs::create_dir_all(media_dir.join("anime")).expect("create media dir");
    let sample_payload: Vec<u8> =
        b"SUYORI-SAMPLE-MEDIA-PAYLOAD-0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ".to_vec();
    let sample_file = media_dir.join("anime/Episode 01.mp4");
    fs::write(&sample_file, &sample_payload).expect("write sample media");

    let signing_key_path = temp.path().join("storage-signing.key");
    fs::write(&signing_key_path, "test-hmac-signing-key-m1-runner\n").expect("write signing key");

    let oidc_secret_path = temp.path().join("oidc-client.secret");
    fs::write(&oidc_secret_path, "test-oidc-client-secret\n").expect("write oidc secret");

    let mapping_dataset_path = temp.path().join("anime-ids.json");
    fs::write(
        &mapping_dataset_path,
        r#"[{"anilist_id": 1, "anidb_id": 23, "mal_id": 1}]"#,
    )
    .expect("write mapping dataset");

    let rules_dir = temp.path().join("rules");
    fs::create_dir_all(&rules_dir).expect("create rules dir");

    // Start a tiny loopback OIDC discovery server so identity_oidc health_check returns 200 OK.
    let oidc_listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind mock oidc");
    let oidc_addr = oidc_listener.local_addr().expect("oidc addr");
    let oidc_issuer = format!("http://{oidc_addr}");
    let oidc_doc = serde_json::json!({
        "issuer": oidc_issuer,
        "authorization_endpoint": format!("http://{oidc_addr}/authorize"),
        "token_endpoint": format!("http://{oidc_addr}/token"),
        "jwks_uri": format!("http://{oidc_addr}/jwks"),
    });
    let oidc_router = AxumRouter::new().route(
        "/.well-known/openid-configuration",
        get(move || {
            let doc = oidc_doc.clone();
            async move { Json(doc) }
        }),
    );
    let (oidc_tx, oidc_rx) = oneshot::channel::<()>();
    let oidc_task = tokio::spawn(async move {
        suyori_contracts::connectrpc::axum::serve(oidc_listener, oidc_router)
            .with_graceful_shutdown(async move {
                let _ = oidc_rx.await;
            })
            .await
            .expect("mock oidc server");
    });

    // Pre-bind ephemeral loopback port so storage_local issues real signed URLs targeting it.
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind ephemeral port");
    let addr = listener.local_addr().expect("local addr");
    let storage_files_base = format!("http://{addr}/plugins/storage_local/files");

    let yaml = format!(
        r#"
listen: "{addr}"
plugins:
  - kind: identity_oidc
    id: identity_oidc
    config:
      issuer_url: "{oidc_issuer}"
      client_id: "suyori-test"
    secret_files:
      client_secret: "file://{oidc_secret}"
  - kind: library_anilist
  - kind: metadata_anilist
  - kind: metadata_anidb
  - kind: mapping_ids
    config:
      dataset_paths:
        - "{mapping_dataset}"
  - kind: intel_rules
    config:
      rule_packs_dir: "{rules_dir}"
  - kind: source_http
  - kind: storage_local
    id: storage_local
    config:
      root_dir: "{media_dir}"
      public_base_url: "{storage_files_base}"
    secret_files:
      signing_key: "file://{signing_key}"
"#,
        oidc_secret = oidc_secret_path.display(),
        mapping_dataset = mapping_dataset_path.display(),
        rules_dir = rules_dir.display(),
        media_dir = media_dir.display(),
        signing_key = signing_key_path.display(),
    );

    let cfg = RunnerConfig::from_yaml_str(&yaml).expect("valid all-8 M1 config");
    let mounted = build_mounted(&cfg).expect("build all 8 M1 plugins");
    assert_eq!(mounted.len(), 8);

    let bound = BoundRunner::from_listener(listener, mounted).expect("attach bound listener");
    assert_eq!(bound.mounted_plugins().len(), 8);

    let plugin_uris: Vec<(String, String)> = bound
        .mounted_plugins()
        .iter()
        .map(|p| {
            let uri = bound
                .plugin_endpoint_uri(&p.id)
                .expect("endpoint uri for mounted plugin");
            (p.id.clone(), uri)
        })
        .collect();

    let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();
    let serve_task = tokio::spawn(async move {
        bound
            .serve_until(async move {
                let _ = shutdown_rx.await;
            })
            .await
            .expect("runner drained cleanly");
    });

    // 1. Verify runner-level GET /healthz returns 200 OK JSON listing all 8 plugins.
    let http = reqwest::Client::new();
    let health_resp = http
        .get(format!("http://{addr}/healthz"))
        .send()
        .await
        .expect("GET /healthz");
    assert_eq!(health_resp.status(), reqwest::StatusCode::OK);
    let health_json: Value = health_resp.json().await.expect("healthz json");
    assert_eq!(health_json["status"], "ok");
    let listed = health_json["plugins"]
        .as_array()
        .expect("healthz plugins array");
    assert_eq!(listed.len(), 8);
    assert!(
        listed
            .iter()
            .any(|p| p["id"] == "storage_local" && p["path"] == "/plugins/storage_local")
    );
    assert!(
        listed
            .iter()
            .any(|p| p["id"] == "identity_oidc" && p["path"] == "/plugins/identity_oidc")
    );

    // 2. Verify every mounted plugin passes full SDK contract conformance over real TCP + prefix
    //    and responds to its nested GET /plugins/<id>/healthz probe.
    for (id, uri_str) in &plugin_uris {
        let uri: Uri = uri_str.parse().expect("valid plugin uri");
        assert_plugin_conformance_uri(&uri)
            .await
            .unwrap_or_else(|err| panic!("conformance failed for `{id}` at `{uri_str}`: {err}"));

        let plugin_health = http
            .get(format!("{uri_str}/healthz"))
            .send()
            .await
            .unwrap_or_else(|err| panic!("GET {uri_str}/healthz failed: {err}"));
        assert_eq!(
            plugin_health.status(),
            reqwest::StatusCode::OK,
            "plugin `{id}` /healthz should return 200 OK"
        );
    }

    // 3. End-to-end storage_local playback streaming through the multiplexed runner:
    //    ListStorageItems -> GetStorageDirectUrl -> HTTP GET Range: bytes=0-15 -> 206 Partial Content.
    let storage_base_uri: Uri = format!("http://{addr}/plugins/storage_local")
        .parse()
        .expect("storage base uri");
    let transport = build_http_client(&storage_base_uri).expect("http client");
    let storage_client = StoragePluginServiceClient::new(
        transport,
        ClientConfig::new(storage_base_uri).with_protocol(Protocol::Connect),
    );

    let list_resp = storage_client
        .list_storage_items(ListStorageItemsRequest::default())
        .await
        .expect("ListStorageItems over /plugins/storage_local")
        .into_owned();
    assert_eq!(list_resp.items.len(), 1);
    let item = &list_resp.items[0];
    assert_eq!(item.path, "anime/Episode 01.mp4");

    let direct_resp = storage_client
        .get_storage_direct_url(GetStorageDirectUrlRequest {
            item_id: item.item_id.clone(),
            ttl_seconds: 300,
            ..Default::default()
        })
        .await
        .expect("GetStorageDirectUrl over /plugins/storage_local")
        .into_owned();
    assert!(
        direct_resp
            .url
            .starts_with(&format!("http://{addr}/plugins/storage_local/files/")),
        "unexpected direct url: {}",
        direct_resp.url
    );

    let range_resp = http
        .get(&direct_resp.url)
        .header(reqwest::header::RANGE, "bytes=0-15")
        .send()
        .await
        .expect("HTTP GET signed media range");
    assert_eq!(range_resp.status(), reqwest::StatusCode::PARTIAL_CONTENT);
    assert_eq!(
        range_resp
            .headers()
            .get(reqwest::header::CONTENT_RANGE)
            .and_then(|v| v.to_str().ok()),
        Some(format!("bytes 0-15/{}", sample_payload.len()).as_str())
    );
    let range_bytes = range_resp.bytes().await.expect("read partial body");
    assert_eq!(&range_bytes[..], &sample_payload[0..16]);

    // Unsigned direct request to /plugins/storage_local/files/... must be rejected (403 Forbidden).
    let unsigned_resp = http
        .get(format!(
            "http://{addr}/plugins/storage_local/files/anime/Episode%2001.mp4"
        ))
        .send()
        .await
        .expect("unsigned GET");
    assert_eq!(unsigned_resp.status(), reqwest::StatusCode::FORBIDDEN);

    let _ = shutdown_tx.send(());
    serve_task.await.expect("runner task joined");
    let _ = oidc_tx.send(());
    oidc_task.await.expect("mock oidc task joined");
}

#[tokio::test]
async fn bound_runner_bind_supports_ephemeral_port_and_custom_mount_ids() {
    let router = suyori_plugin_mapping_ids::build_axum_router(
        suyori_plugin_mapping_ids::MappingPluginConfig::default(),
    );
    let mounted = vec![MountedPlugin::new("custom_mapping-01", router)];
    let bound = BoundRunner::bind("127.0.0.1:0".parse().expect("addr"), mounted)
        .await
        .expect("bind runner");
    let addr = bound.local_addr();
    let endpoint = bound
        .plugin_endpoint_uri("custom_mapping-01")
        .expect("custom mount endpoint");
    assert_eq!(endpoint, format!("http://{addr}/plugins/custom_mapping-01"));

    let (tx, rx) = oneshot::channel::<()>();
    let serve_task = tokio::spawn(async move {
        bound
            .serve_until(async move {
                let _ = rx.await;
            })
            .await
            .expect("serve cleanly");
    });

    let uri: Uri = endpoint.parse().expect("valid uri");
    assert_plugin_conformance_uri(&uri)
        .await
        .expect("custom mount conformance");

    let _ = tx.send(());
    serve_task.await.expect("joined");
}
