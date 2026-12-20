//! Opt-in mount configuration is validated before the runner starts listening.

use std::path::Path;
use suyori_plugin_runner::{MountedPlugin, RunnerConfig, RunnerError, build_mounted};

const KINDS: &[&str] = &[
    "metadata_tmdb",
    "metadata_tvdb",
    "library_simkl",
    "library_trakt",
    "library_mal",
    "indexer_prowlarr",
    "indexer_torznab",
    "indexer_newznab",
    "source_nntp",
    "notify_webhook",
    "presence_discord",
];

fn mount(input: &str) -> Result<Vec<MountedPlugin>, RunnerError> {
    let cfg = RunnerConfig::from_yaml_str(input)?;
    build_mounted(&cfg)
}

fn reject(entry: &str) {
    let error = mount(&format!("plugins: [{{{entry}}}]"))
        .err()
        .expect("invalid settings accepted");
    assert!(
        !error.to_string().contains("inline-sentinel"),
        "unsafe diagnostic"
    );
}

#[test]
fn missing_configuration_rejected_only_on_enabled_entries() {
    for kind in KINDS {
        reject(&format!("kind: {kind}"));
        reject(&format!("kind: {kind}, config: {{timeout_ms: 0}}"));
        reject(&format!(
            "kind: {kind}, secret_files: {{unknown: inline-sentinel}}"
        ));
        let plugins = mount(&format!(
            "plugins:
  - kind: metadata_anilist
  - kind: {kind}
    enabled: false
    id: metadata_anilist
    config: {{unknown: true}}
    secret_files: {{api_key: inline-sentinel}}"
        ))
        .expect("disabled entries must not read credentials or reserve IDs");
        assert_eq!(plugins.len(), 1);
        assert_eq!(plugins[0].id, "metadata_anilist");
    }
}

#[test]
fn mounted_credential_aliases_and_multiple_instances() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("app");
    std::fs::write(&path, "fixture-app\n").unwrap();
    let file = format!("file://{}", path.display());
    let yaml=format!("plugins:
  - kind: library_trakt
    id: primary
    config: {{client_id: example, oauth_redirect_uri: 'https://client.example.org/callback'}}
  - kind: library_trakt
    id: secondary
    config: {{client_id_file: {file}, timeout_ms: 2500}}
  - kind: identity_oidc
    config: {{issuer_url: 'https://login.example.org'}}
    secret_files: {{client_id: {file}, client_secret: {file}}}
  - kind: library_anilist
    secret_files: {{client_id: {file}}}
  - kind: library_simkl
    config: {{client_id_file: {file}, client_secret_file: {file}}}
  - kind: library_mal
    config: {{client_id: public-app}}
  - kind: metadata_tmdb
    config: {{image_base: 'https://image.example.org/t/p', api_key_file: {file}, auth_mode: bearer}}
  - kind: metadata_tvdb
    config: {{api_key_file: {file}, pin_file: {file}}}
  - kind: indexer_prowlarr
    config: {{base_url: 'https://gateway.example.org/path', api_key_file: {file}, indexer_ids: [1,2]}}
  - kind: indexer_torznab
    config: {{endpoint: 'https://gateway.example.org/api', api_key_file: {file}, categories: [5040], indexer_name: primary}}
  - kind: indexer_newznab
    config: {{endpoint: 'https://gateway.example.org/api', api_key_file: {file}, max_payload_bytes: 1024}}");
    let mounted = mount(&yaml).expect("mount all aliases");
    assert_eq!(mounted.len(), 11);
    assert_eq!(mounted[0].id, "primary");
    assert_eq!(mounted[1].id, "secondary");
    for plugin in &mounted[2..] {
        assert_eq!(plugin.kind.unwrap().as_str(), plugin.id);
    }
}

#[test]
fn malformed_credentials_endpoints_and_limits_do_not_reveal_values() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("app");
    std::fs::write(&path, "fixture-app").unwrap();
    let file = format!("file://{}", path.display());
    let blank = dir.path().join("empty");
    std::fs::write(&blank, "\n").unwrap();
    reject(&format!(
        "kind: library_mal, config: {{client_id_file: 'file://{}'}}",
        blank.display()
    ));
    for entry in [
        "kind: inline-sentinel",
        "kind: metadata_tmdb, api_key: inline-sentinel",
        "kind: metadata_tmdb, config: {api_key_file: KEY, api_key: inline-sentinel}",
        "kind: metadata_tmdb, config: {api_key_file: KEY, auth_mode: inline-sentinel}",
        "kind: metadata_tmdb, config: {api_key_file: KEY, image_base: 'https://inline-sentinel@example.org/'}",
        "kind: metadata_tmdb, config: {api_key_file: KEY, api_base: 'https://example.org/?token=inline-sentinel'}",
        "kind: metadata_tmdb, config: {api_key_file: KEY}, secret_files: {api_key: KEY}",
        "kind: metadata_tvdb, secret_files: {api_key: KEY, pin: inline-sentinel}",
        "kind: metadata_tvdb, config: {api_key_file: KEY, token_ttl_secs: 0}",
        "kind: metadata_tvdb, config: {api_key_file: KEY, timeout_ms: -1}",
        "kind: metadata_tvdb, config: {api_key_file: KEY, api_base: 'file:///tmp'}",
        "kind: metadata_tvdb, config: {api_key_file: 'file://relative'}",
        "kind: metadata_tvdb, config: {api_key_file: 'file:///missing/key'}",
        "kind: metadata_tvdb, config: {api_key_file: 'file:///tmp/key?token=inline-sentinel'}",
        "kind: metadata_tvdb, config: {api_key_file: 'file:////host/share'}",
        "kind: library_simkl, config: {client_id: app, client_secret: inline-sentinel}",
        "kind: library_simkl, config: {client_id: app}",
        "kind: library_simkl, config: {client_id: app, client_secret_file: KEY, oauth_token_url: 'https://example.org#inline-sentinel'}",
        "kind: library_trakt, config: {client_id: app, oauth_redirect_uri: 'http://example.org/auth'}",
        "kind: library_trakt, config: {client_id: app, timeout_ms: 0}",
        "kind: library_anilist, config: {oauth_client_id: app}, secret_files: {client_id: KEY}",
        "kind: library_mal, config: {client_id_file: KEY, client_id: app}",
        "kind: library_mal, config: {client_id_file: KEY, client_secret_file: inline-sentinel}",
        "kind: library_mal, secret_files: {client_id: KEY, password: KEY}",
        "kind: library_mal, secret_files: {client_id: KEY}, config: {client_id_file: KEY}",
        "kind: indexer_prowlarr, config: {api_key_file: KEY, base_url: URL, indexer_ids: [2147483648]}",
        "kind: indexer_prowlarr, config: {api_key_file: KEY, base_url: URL, indexer_ids: [0]}",
        "kind: indexer_torznab, config: {api_key_file: KEY, endpoint: URL, timeout_ms: 120001}",
        "kind: indexer_torznab, config: {api_key_file: KEY, endpoint: URL, categories: [12, '13']}",
        "kind: indexer_newznab, config: {api_key_file: KEY, endpoint: URL, categories: []}",
        "kind: indexer_newznab, config: {api_key_file: KEY, endpoint: URL, max_payload_bytes: 0}",
        "kind: indexer_newznab, config: {api_key_file: KEY, endpoint: URL, indexer_name: ''}",
    ] {
        reject(
            &entry
                .replace("KEY", &file)
                .replace("URL", "'https://gateway.example.org/api'"),
        );
    }
}

#[test]
fn rule_pack_sources_are_composable_and_validate_before_loading() {
    let rules = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/rules");
    let dir = rules.display();
    for settings in [
        format!("rule_packs_dir: {dir}"),
        format!("rule_pack_paths: [{dir}/custom.yaml]"),
        format!(
            "rule_packs_dir: {dir}, bundled_packs: [anime-quality, shows-trash], refresh_interval_secs: 60"
        ),
        "bundled_packs: [movies-trash, tv-safe-compat]".to_owned(),
        "bundled_packs: [quality_balanced, anime_preservation, tv_safe_hdr]".to_owned(),
    ] {
        let yaml = format!("plugins: [{{kind: intel_rules, config: {{{settings}}}}}]");
        assert_eq!(mount(&yaml).expect("rule packs").len(), 1);
    }
    for settings in [
        "rule_pack_urls: []",
        "rule_pack_urls: ['http://localhost/rules']",
        "rule_pack_urls: ['https://example.org/rules#sha256=invalid']",
        "rule_pack_urls: ['https://example.org/rules?key=inline-sentinel']",
        "bundled_packs: [invalid]",
        "bundled_packs: [anime-quality, anime-quality]",
        "bundled_packs: []",
        "refresh_interval_secs: 0",
        "refresh_interval_secs: 31536001",
        "cache_dir: false",
    ] {
        reject(&format!("kind: intel_rules, config: {{{settings}}}"));
    }
    reject(&format!(
        "kind: intel_rules, config: {{rule_packs_dir: {dir}, cache_dir: {dir}}}"
    ));
}
