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
| `source_nntp` | Opt in | Choose a news server and the client-facing signed stream prefix. |
| `notify_webhook` | Opt in | Mount the receiver URL and signing key and restrict the destination host. |
| `presence_discord` | Opt in | Bind a profile to a Discord account and local IPC socket. |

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

For inbound provisioning, mount the credential at `secret_files.scim_bearer_token` on `identity_oidc`. Set `config.scim_state_file` to a path in a writable persistent directory so Group membership survives restarts. Check the [identity plugin storage requirements](https://github.com/suyori-project/plugin-identity-oidc#provisioning) before sharing that directory across replicas.

TMDB accepts `api_base`, `image_base`, `language` and `auth_mode` (`auto`, `bearer` or `api_key`). TVDB accepts `api_base` and `token_ttl_secs`. Prowlarr accepts `indexer_ids`. Torznab and Newznab accept `indexer_name` and `categories`. Use lists of positive integers for IDs and categories. All three indexers accept `max_payload_bytes`.

### Release rules

With no custom sources, `intel_rules` loads four default packs. Three optional packs add signals for release quality (`quality_balanced`), anime audio and subtitle languages (`anime_preservation`) and Dolby Vision compatibility (`tv_safe_hdr`). Core decides how to rank candidates.

Setting a custom directory, file list or URL list selects those sources alone. An explicit `bundled_packs` list replaces the defaults. This example keeps the four defaults alongside the optional packs and local rules.

```yaml
plugins:
  - kind: intel_rules
    config:
      rule_packs_dir: /etc/suyori/rules
      bundled_packs:
        - anime-quality
        - movies-trash
        - shows-trash
        - tv-safe-compat
        - quality_balanced
        - anime_preservation
        - tv_safe_hdr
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

### News, notifications and presence

These three mounts use only the YAML and files for that entry. Include just the ones you need. Each accepts an optional positive `timeout_ms`.

```yaml
plugins:
  - kind: source_nntp
    config:
      host: news.example.org
      stream_base_url: https://media.example.org/plugins/source_nntp/streams
    secret_files:
      user: file:///run/secrets/news_user
      password: file:///run/secrets/news_password
  - kind: notify_webhook
    config:
      allowed_host: receiver.example.org
    secret_files:
      url: file:///run/secrets/receiver_url
      signing_secret: file:///run/secrets/receiver_key
  - kind: presence_discord
    config:
      application_id: "123456789012345678"
      user_id: "234567890123456789"
      profile_id: "cd3ebd75-f9da-47b6-a9f8-8d571df45b60"
      ipc_path: /run/discord/discord-ipc-0
```

[NNTP](https://github.com/suyori-project/plugin-source-nntp) uses implicit TLS on port 563 by default. Set `port` to change it. Supply both account files or neither. A private news server can use a mounted PEM bundle in `secret_files.ca`. Set `session_ttl_secs` from 1 to 86400 and `probe_sample_segments` from 1 to 3 if needed.

The stream URL must end in `/plugins/<id>/streams` using your mount ID. Expose only that route to media clients through HTTPS. Preserve the signed path, query string and Range header, redact them from logs, and route each session back to the issuing runner. Restarting the runner invalidates outstanding URLs. Keep the ConnectRPC and health endpoints internal.

[Webhook notifications](https://github.com/suyori-project/plugin-notify-webhook) require an HTTPS URL in a file because the receiver path can contain a secret. Set `allowed_host` to the destination hostname. To reach a receiver on an RFC 1918 network, supply one exact DNS name and its dedicated PEM certificate authority in `secret_files.private_ca`. The health probe checks configuration and delivery history without sending a test message.

[Discord presence](https://github.com/suyori-project/plugin-presence-discord) requires a local Unix socket accessible to the runner user. Mount a dedicated directory with just the socket. Use the Discord application's numeric ID, the intended Discord user's numeric ID and the Suyori profile UUID. Replace all three example values. The plugin checks the connected account and reports unhealthy if it cannot reach the expected desktop session. The optional `large_image_key` selects an application asset.

### Health probes

`GET /healthz` reports listener readiness and lists each mount's ID, kind and path. Check individual providers with `GET /plugins/<id>/healthz` or the ConnectRPC method `/plugins/<id>/suyori.plugin.v1.PluginService/HealthCheck`.

## Building and testing

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo deny check
```

The container suite requires Python 3, OpenSSL, FFmpeg with libx264, Docker or Podman and access to the pinned Node image and public Fribb dataset. Run `./tests/container.sh` with Docker or `CONTAINER_RUNTIME=podman ./tests/container.sh` with Podman.

The suite builds the production image and checks its seven stock mounts, then verifies all 21 mounts with [loopback fixtures](tests/fixtures/README.md). It checks airing dates and episode artwork, tracker lists, release search and payloads, Dolby Vision and language signals, ID resolution, intro timing, subtitle ranking and download. It also checks rate limiting, provider isolation, recovery and a restart with the mapping feed offline.

Other checks cover SCIM persistence and storage outages, notification capabilities, the Discord IPC handshake and the signed NNTP route with a generated video spanning two articles.

## Further reading

- [Deployment guides](https://github.com/suyori-project/docs)
- [Wire contracts](https://github.com/suyori-project/contracts)
- [Contribution guidelines](https://github.com/suyori-project/.github/blob/main/CONTRIBUTING.md)
