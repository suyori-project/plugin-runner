# Third-Party Notices

`suyori-project/plugin-runner` is licensed under `AGPL-3.0-or-later`.

The direct runtime dependencies in [Cargo.toml](Cargo.toml) are audited by `cargo-deny` using [deny.toml](deny.toml).

- Official Suyori plugin crates, including the metadata, tracker, indexer, enrichment, subtitle, source, notification and presence plugins, use `AGPL-3.0-or-later`.
- `suyori-contracts`, `suyori-plugin-sdk`, `serde`, `serde_json`, `serde_norway`, `thiserror` and `url` use `MIT OR Apache-2.0`.
- `tokio`, `tracing` and `tracing-subscriber` use `MIT`.

The container test retrieves [Fribb's anime-lists dataset](https://github.com/Fribb/anime-lists) at runtime. [Provider sample sources](tests/fixtures/README.md) document the response projections used by the test harness. The distributed image contains no test fixtures, provider datasets or credentials.
