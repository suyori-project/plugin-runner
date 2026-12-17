# Suyori Plugin Runner

Optional multi-plugin host for running multiple official [Suyori](https://github.com/suyori-project) plugins inside a single container or binary, licensed under `AGPL-3.0-or-later`.

Each enabled plugin runs its own ConnectRPC listener on a configured address while sharing a single process lifecycle and graceful shutdown handler. Operators who prefer isolated per-plugin pods or containers can run each plugin repository's standalone binary instead.

## Supported Official Plugins

- Identity: `identity_oidc`
- Libraries: `library_anilist`, `library_simkl`, `library_trakt`, `library_mal`
- Metadata & Mapping: `metadata_anilist`, `metadata_anidb`, `metadata_tmdb`, `metadata_tvdb`, `mapping_ids`
- Indexers & Intelligence: `indexer_prowlarr`, `indexer_torznab`, `indexer_newznab`, `intel_rules`
- Sources & Storage: `source_http`, `source_nntp`, `storage_local`
- Subtitles, Enrichment & Social: `subtitles_opensubtitles`, `enrichment_aniskip`, `notify_webhook`, `presence_discord`

## Configuration

Set `SUYORI_RUNNER_CONFIG` (or pass `--config <path>`) pointing to a declarative YAML file:

```yaml
plugins:
  - kind: metadata_anilist
    listen: "0.0.0.0:8103"
  - kind: mapping_ids
    listen: "0.0.0.0:8105"
  - kind: intel_rules
    listen: "0.0.0.0:8109"
```

Individual plugin settings and `file://` secret paths are read from each plugin's documented environment variables.

## Building and Testing

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --locked
```

## Documentation & Contributing

- Deployment guides: [`suyori-project/docs`](https://github.com/suyori-project/docs)
- Wire contracts: [`suyori-project/contracts`](https://github.com/suyori-project/contracts)
- Contribution guidelines: [`CONTRIBUTING.md`](https://github.com/suyori-project/.github/blob/main/CONTRIBUTING.md)
