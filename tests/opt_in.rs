//! Verify mount isolation, early configuration errors and diagnostics.
use std::fs;
use suyori_plugin_runner::{MountedPlugin, RunnerConfig, RunnerError, build_mounted};

fn mount(entry: &str) -> Result<Vec<MountedPlugin>, RunnerError> {
    build_mounted(&RunnerConfig::from_yaml_str(&format!(
        "plugins: [{entry}]"
    ))?)
}

fn reject(entry: &str) {
    let error = mount(entry).err().expect("invalid configuration must fail");
    assert!(!error.to_string().contains("sensitive-value"));
}

#[test]
fn signed_endpoint_matches_mount() {
    let base = "https://cdn.example.org/prefix/plugins/news/streams";
    let entry = |url: &str, extra: &str| {
        format!(
            "{{kind: source_nntp, id: news, config: {{host: news.example.org, stream_base_url: '{url}'{extra}}}}}"
        )
    };
    let mounts = mount(&entry(
        base,
        ", port: 563, timeout_ms: 500, session_ttl_secs: 60, probe_sample_segments: 2",
    ))
    .expect("TLS mount");
    assert_eq!(mounts[0].id, "news");
    assert_eq!(mounts[0].kind.map(|k| k.as_str()), Some("source_nntp"));
    for bad in [
        "https://cdn.example.org/streams",
        "https://cdn.example.org/plugins/other/streams",
        "https://sensitive-value@example.org/plugins/news/streams",
        "https://cdn.example.org/plugins/news/streams?sensitive-value",
        "https://cdn.example.org:0/plugins/news/streams",
    ] {
        reject(&entry(bad, ""));
    }
    for opt in [
        "port: 65536",
        "session_ttl_secs: 86401",
        "timeout_ms: 120001",
        "probe_sample_segments: 4",
        "password: sensitive-value",
        "tls: false",
    ] {
        reject(&entry(base, &format!(", {opt}")));
    }
    for file in ["user", "password", "ca", "unknown"] {
        reject(&format!(
            "{{kind: source_nntp, id: news, config: {{host: news.example.org, stream_base_url: '{base}'}}, secret_files: {{{file}: file:///does-not-exist}}}}"
        ));
    }
}

#[test]
fn webhook_uses_only_mounted_destinations_and_keys() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().display();
    let entry = |host: &str| {
        format!(
            "{{kind: notify_webhook, config: {{allowed_host: '{host}'}}, secret_files: {{url: file://{path}/url, signing_secret: file://{path}/key}}}}"
        )
    };
    let host = "receiver.example.org";
    fs::write(
        dir.path().join("url"),
        "https://receiver.example.org/sensitive-value",
    )
    .expect("url");
    reject(&entry(host));
    fs::write(dir.path().join("key"), "sensitive-value").expect("key");
    assert_eq!(
        mount(&entry(host)).expect("valid files")[0].id,
        "notify_webhook"
    );
    reject(&entry("other.example.org"));
    for url in [
        "http://receiver.example.org/sensitive-value",
        "https://sensitive-value@receiver.example.org",
        "https://127.0.0.1/sensitive-value",
    ] {
        fs::write(dir.path().join("url"), url).expect("url");
        reject(&entry(host));
    }
}

#[cfg(unix)]
#[test]
fn discord_requires_both_bindings_and_an_absolute_socket() {
    let entry = "{kind: presence_discord, config: {application_id: '123456789012345678', user_id: '234567890123456789', profile_id: 'cd3ebd75-f9da-47b6-a9f8-8d571df45b60', ipc_path: /run/ipc/discord-ipc-0}}";
    assert_eq!(mount(entry).expect("bound IPC")[0].id, "presence_discord");
    for part in ["user_id", "profile_id", "application_id", "ipc_path"] {
        reject(&entry.replace(part, "unknown"));
    }
    reject(&entry.replace("/run/", "relative/"));
    reject(&entry.replace("234567890123456789", "abc"));
    reject(&entry.replace("cd3ebd75-f9da-47b6-a9f8-8d571df45b60", "default"));
}
