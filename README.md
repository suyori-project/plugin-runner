# Suyori Plugin Runner

Run official [Suyori](https://github.com/suyori-project) plugins in a single container or binary. Each enabled plugin serves ConnectRPC methods and a health probe under `/plugins/<id>` on one listener. For example, point a storage client to `http://plugin-runner:50051/plugins/storage_local`. The local storage plugin also serves signed byte ranges at `/plugins/<id>/files/{*path}`.

The runner is licensed under `AGPL-3.0-or-later`. For deployment in separate processes, use each plugin repository's standalone binary.

## Configuration

Mount a YAML file at `/etc/suyori/plugin-runner.yaml`, set `SUYORI_RUNNER_CONFIG`, or pass `--config <path>`. The listener defaults to `0.0.0.0:50051`. Set `SUYORI_LISTEN_ADDR` or pass `--listen <addr>` to override it.

The [bundled configuration](config/plugin-runner.default.yaml) starts seven plugins. Each plugin uses its kind as the default mount ID. Set a unique `id` to customize the path or run multiple instances of the same kind.

| Plugin kind | Bundled configuration | Setup |
| --- | --- | --- |
| `library_anilist`, `metadata_anilist`, `metadata_anidb` | Enabled | Configure provider settings for your deployment. |
| `mapping_ids` | Enabled | Supply local datasets or a remote feed. An empty mapping store reports degraded health. |
| `enrichment_aniskip` | Enabled | Use the default AniSkip API or set `api_base_url`. |
| `intel_rules`, `source_http` | Enabled | Configure rule packs and permitted hosts as needed. |
| `identity_oidc` | Opt in | Set the issuer, client ID and secret file. |
| `storage_local` | Opt in | Mount a read-only media root and a signing key file. |
| `subtitles_opensubtitles` | Opt in | Mount an OpenSubtitles API key file. Login also requires both username and password files. |

### Playback and subtitle settings

This example mounts only ID mapping, AniSkip and OpenSubtitles.

```yaml
plugins:
  - kind: mapping_ids
    config:
      dataset_paths:
        - /etc/suyori/datasets/anime-lists.json
  - kind: enrichment_aniskip
    config:
      api_base_url: https://api.aniskip.com
      timeout_ms: 10000
  - kind: subtitles_opensubtitles
    config:
      api_base_url: https://api.opensubtitles.com/api/v1
      timeout_ms: 15000
      max_payload_bytes: 10485760
    secret_files:
      api_key: file:///run/secrets/opensubtitles_api_key
      username: file:///run/secrets/opensubtitles_username
      password: file:///run/secrets/opensubtitles_password
```

AniSkip and OpenSubtitles also accept a `user_agent`. YAML settings override the corresponding plugin environment variables. Use absolute `file:///` references for credentials. Omit both account files for API-key-only access. The runner rejects missing API keys, partial login settings and unknown configuration keys on enabled plugins.

For automatic [dataset refresh](https://github.com/suyori-project/plugin-mapping-ids), add `dataset_urls` with public HTTPS URLs and a dedicated writable `cache_dir` under the mapping plugin's `config`. Mount that directory on persistent storage writable by UID 65532. The default `refresh_interval_secs` is 86400. Cached datasets let the runner start during a feed outage.

### Health probes

`GET /healthz` reports listener readiness and lists each mount's ID, kind and path. Check individual providers with `GET /plugins/<id>/healthz` or the ConnectRPC method `/plugins/<id>/suyori.plugin.v1.PluginService/HealthCheck`.

## Building and testing

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --locked
cargo deny check
```

The container test needs Python 3, Podman, a Node fixture image and access to a pinned public Fribb dataset. It generates temporary credentials and runs provider fixtures inside the runner's network namespace. It checks the stock configuration, all ten mounts, ID resolution, intro timing, subtitle download, provider outage and recovery, and restart with an offline mapping feed.

```bash
podman build -t localhost/suyori-plugin-runner:test .
python3 tests/container_runner.py localhost/suyori-plugin-runner:test
```

Use `--engine docker` with an image built by Docker.

## Further reading

- [Deployment guides](https://github.com/suyori-project/docs)
- [Wire contracts](https://github.com/suyori-project/contracts)
- [Contribution guidelines](https://github.com/suyori-project/.github/blob/main/CONTRIBUTING.md)
