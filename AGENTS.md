# Repository Instructions (`plugin-runner`)

## Scope
Optional multi-plugin host (`AGPL-3.0-or-later`) mounting official public Suyori ConnectRPC plugins in one process, each bound to its own declarative TCP address.

## Rules
- Mount only official public protocol-generic plugins. Never reference private repositories, unofficial scrapers, or commercial debrid providers.
- Fail fast on invalid YAML, duplicate plugin kinds, or colliding listen addresses.
- Keep `#![forbid(unsafe_code)]`, `#![warn(missing_docs)]`, zero `.unwrap()` / `.expect()` in production paths, and clean `cargo-deny` status (`wildcards = "deny"`, zero ignored advisories).
- Work on topic branches after initial bootstrap, sign commits (`git commit -S`), and open pull requests against protected `main`.
