use std::path::Path;

use suyori_plugin_runner::{DEFAULT_LISTEN_ADDR, RunnerConfig, build_mounted, validate_mount_id};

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
    assert_eq!(mounted.len(), 7);
    assert!(mounted.iter().any(|p| p.id == "enrichment_aniskip"));
    assert!(!mounted.iter().any(|p| p.id == "subtitles_opensubtitles"));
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

#[test]
fn enrichment_rejects_invalid_settings_and_inline_credentials_without_echoing_values() {
    let root = tempfile::tempdir().expect("tempdir");
    let key = root.path().join("key");
    std::fs::write(&key, "test-key").expect("write key");
    let key = format!("file://{}", key.display());
    for entry in [
        "kind: enrichment_aniskip, config: {timeout_ms: 0}",
        "kind: enrichment_aniskip, config: {api_base_url: 'file:///tmp'}",
        "kind: enrichment_aniskip, config: {ua: sample}",
        "kind: enrichment_aniskip, secret_files: {unexpected: 'file:///tmp/a'}",
        "kind: subtitles_opensubtitles, secret_files: {api_key: inline-sentinel}",
        "kind: subtitles_opensubtitles, api_key: inline-sentinel",
        "kind: subtitles_opensubtitles, config: {api_key: inline-sentinel}",
        "kind: subtitles_opensubtitles, config: {api_key_file: inline-sentinel}",
        "kind: subtitles_opensubtitles, config: {api_key_file: 'file://relative'}",
        "kind: subtitles_opensubtitles, config: {api_key_file: 'file:///missing/key'}",
        "kind: subtitles_opensubtitles, secret_files: {api_key: KEY}, config: {api_key_file: inline-sentinel}",
        "kind: subtitles_opensubtitles, secret_files: {api_key: KEY, username: KEY}",
        "kind: subtitles_opensubtitles, secret_files: {api_key: KEY, password: KEY}",
        "kind: subtitles_opensubtitles, secret_files: {api_key: KEY, typo: KEY}",
        "kind: subtitles_opensubtitles, secret_files: {api_key: KEY}, config: {max_payload_bytes: 67108865}",
        "kind: subtitles_opensubtitles, config: {api_key_file: KEY, timeout_ms: 120001}",
        "kind: subtitles_opensubtitles, config: {api_key_file: KEY, api_base_url: 'http://example.org'}",
        "kind: mapping_ids, config: {dataset_urls: ['https://example.org/map.json']}",
        "kind: mapping_ids, config: {dataset_urls: ['http://localhost/map.json'], cache_dir: '/tmp'}",
        "kind: mapping_ids, config: {dataset_urls: []}",
        "kind: mapping_ids, config: {refresh_interval_secs: 0}",
    ] {
        let yaml = format!("plugins: [{{{}}}]", entry.replace("KEY", &key));
        let err = RunnerConfig::from_yaml_str(&yaml)
            .and_then(|cfg| build_mounted(&cfg))
            .err()
            .unwrap_or_else(|| panic!("accepted {entry}"));
        assert!(!err.to_string().contains("inline-sentinel"));
    }
}
