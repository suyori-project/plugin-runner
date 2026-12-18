# Repository Instructions (`plugin-runner`)

## Scope
Optional single-port multi-plugin host (`AGPL-3.0-or-later`) mounting verified official public Suyori ConnectRPC plugins in one process under `/plugins/<id>` path prefixes alongside a runner-level `GET /healthz` probe.

## Rules
- Mount only verified official public protocol-generic plugins. Never reference private repositories, unofficial scrapers, or commercial debrid providers.
- Fail fast on invalid YAML, invalid listen addresses, empty enabled sets, unsafe mount IDs, duplicate mount IDs, or non-`file://` secret references.
- Keep `#![forbid(unsafe_code)]`, `#![warn(missing_docs)]`, zero `.unwrap()` / `.expect()` in production paths, and clean `cargo-deny` status (`wildcards = "deny"`, zero ignored advisories).
- Work on topic branches after initial bootstrap, sign commits (`git commit -S`), and open pull requests against protected `main`.
