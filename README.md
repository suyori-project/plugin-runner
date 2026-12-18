# Suyori Plugin Runner

Optional single-port multiplexed host for running verified official [Suyori](https://github.com/suyori-project) plugins inside a single container or binary, licensed under `AGPL-3.0-or-later`.

All enabled plugins are served from one TCP listener (`0.0.0.0:50051` by default, overridable via `SUYORI_LISTEN_ADDR` or `--listen`) and mounted under `/plugins/<id>` path prefixes (for example, `http://plugin-runner:50051/plugins/storage_local`). Each mounted plugin exposes its ConnectRPC procedures and `/healthz` endpoint beneath its prefix (and `storage_local` exposes its signed byte-range media server under `/plugins/<id>/files/{*path}`). The runner also exposes a top-level `GET /healthz` JSON readiness endpoint listing all mounted plugins and their paths.

Operators who prefer isolated per-plugin pods or containers can run each plugin repository's standalone binary instead.

## Verified Milestone 1 Official Plugins

`plugin-runner` bundles only verified official public plugins. The following 8 Milestone 1 plugins are currently included:

- Identity: `identity_oidc`
- Library: `library_anilist`
- Metadata & Mapping: `metadata_anilist`, `metadata_anidb`, `mapping_ids`
- Release Intelligence: `intel_rules`
- Sources & Storage: `source_http`, `storage_local`

Additional official plugins will be added to `plugin-runner` as they reach milestone verification.

## Configuration

Set `SUYORI_RUNNER_CONFIG` (or pass `--config <path>`) pointing to a declarative YAML file (default `/etc/suyori/plugin-runner.yaml`). Override the listener bind address with `SUYORI_LISTEN_ADDR` or `--listen <addr>`.

```yaml
listen: "0.0.0.0:50051"

plugins:
  - kind: identity_oidc
    id: identity_oidc
    config:
      issuer_url: "https://idp.example.com"
      client_id: "suyori"
    secret_files:
      client_secret: "file:///run/secrets/oidc_client_secret"

  - kind: library_anilist
  - kind: metadata_anilist
  - kind: metadata_anidb
  - kind: mapping_ids
    config:
      dataset_paths:
        - "/etc/suyori/datasets/anime-lists.json"
  - kind: intel_rules
    config:
      rule_packs_dir: "/etc/suyori/rules"
  - kind: source_http
  - kind: storage_local
    id: storage_local
    config:
      root_dir: "/media"
      public_base_url: "http://plugin-runner:50051/plugins/storage_local/files"
    secret_files:
      signing_key: "file:///run/secrets/storage_signing_key"
```

Each plugin starts from its documented environment variables and applies any explicit `config` or `secret_files` overrides from YAML. Secret paths in `secret_files` and `*_file` config fields must use `file://` URIs.

### Runner Health Endpoint

`GET /healthz` returns `200 OK` JSON listing every mounted plugin:

```json
{
  "status": "ok",
  "plugins": [
    { "id": "storage_local", "kind": "storage_local", "path": "/plugins/storage_local" }
  ]
}
```

## Building and Testing

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --locked
cargo deny check
```

## Documentation & Contributing

- Deployment guides: [`suyori-project/docs`](https://github.com/suyori-project/docs)
- Wire contracts: [`suyori-project/contracts`](https://github.com/suyori-project/contracts)
- Contribution guidelines: [`CONTRIBUTING.md`](https://github.com/suyori-project/.github/blob/main/CONTRIBUTING.md)
