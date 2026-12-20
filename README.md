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
| `metadata_tmdb`, `metadata_tvdb` | Opt in | Mount a separate `api_key` file for each service. TVDB accepts an additional `pin` file. |
| `library_simkl`, `library_trakt`, `library_mal` | Opt in | Supply an OAuth client ID for each service and a client secret for Simkl or a confidential MyAnimeList application. |
| `indexer_prowlarr` | Opt in | Configure `base_url` and mount an `api_key` file. |
| `indexer_torznab`, `indexer_newznab` | Opt in | Configure the full API `endpoint` and mount an `api_key` file for each service. |

### Provider settings

Add the desired entries to your YAML file. Omit an entry or set `enabled: false` to disable it. The runner skips disabled entries before checking credentials or reserving mount IDs. Unknown settings, invalid endpoints or missing required files on an enabled plugin prevent startup.

```yaml
plugins:
  - kind: metadata_tmdb
    config:
      auth_mode: bearer
      language: en-US
    secret_files:
      api_key: file:///run/secrets/tmdb
  - kind: library_simkl
    secret_files:
      client_id: file:///run/secrets/simkl_id
      client_secret: file:///run/secrets/simkl_secret
  - kind: indexer_torznab
    config:
      endpoint: https://indexer.example.org/1/api
      categories: [5040]
      timeout_ms: 15000
    secret_files:
      api_key: file:///run/secrets/indexer
```

Use absolute `file:///` references in `secret_files`. Each of these eight providers also accepts a file reference under `config` with a `_file` suffix, such as `api_key_file`. Choose one form per field. Credentials belong in mounted files, separate from endpoint URLs. Explicit settings take precedence over the plugin's environment defaults. All eight accept a positive `timeout_ms`.

For OIDC and the library plugins you can use `config.client_id` for public IDs, `config.client_id_file` or `secret_files.client_id`. Per-profile access tokens arrive through the library RPCs. Trakt uses public-client PKCE and supports an exact HTTPS `oauth_redirect_uri`. For custom endpoints, the trackers support `api_base` and either `oauth_authorize_url` and `oauth_token_url` (Simkl and Trakt) or `oauth_base` (MyAnimeList).

TMDB accepts `api_base`, `image_base`, `language` and `auth_mode` (`auto`, `bearer` or `api_key`). TVDB accepts `api_base` and `token_ttl_secs`. Prowlarr accepts `indexer_ids`. Torznab and Newznab accept `indexer_name` and `categories`. Use lists of positive integers for IDs and categories. All three indexers accept `max_payload_bytes`.

### Release rules

With no custom sources, `intel_rules` loads all four bundled packs. Setting a custom directory, file list or URL list selects those sources alone. To use local rules alongside shipped packs, choose the bundles explicitly.

```yaml
plugins:
  - kind: intel_rules
    config:
      rule_packs_dir: /etc/suyori/rules
      bundled_packs: [anime-quality, movies-trash, shows-trash, tv-safe-compat]
      refresh_interval_secs: 900
      cache_dir: /var/cache/suyori/rules
```

Use `rule_pack_paths` for individual files or `rule_pack_urls` for public HTTPS sources. See [rule pack configuration](https://github.com/suyori-project/plugin-intel-rules) for source checks and SHA-256 pins. Give the cache a separate writable directory. A custom directory with no rules and no selected bundles leaves the plugin unhealthy.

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

The container suite requires Python 3, Docker or Podman and access to the pinned Node image and public Fribb dataset. Run `./tests/container.sh` with Docker or `CONTAINER_RUNTIME=podman ./tests/container.sh` with Podman.

The suite builds the production image and checks its seven stock mounts, then verifies all 18 mounts with [loopback fixtures](tests/fixtures/README.md). It exercises metadata, tracker lists, release search and payloads, rule selection, ID resolution, intro timing and subtitle download. It repeats the checks after a provider outage and after a restart with the mapping feed offline.

## Further reading

- [Deployment guides](https://github.com/suyori-project/docs)
- [Wire contracts](https://github.com/suyori-project/contracts)
- [Contribution guidelines](https://github.com/suyori-project/.github/blob/main/CONTRIBUTING.md)
