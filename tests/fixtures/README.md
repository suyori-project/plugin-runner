# Runner conformance fixtures

The Node service listens on the runner container's loopback address. It replays public protocol samples for selected requests. The harness generates application identifiers, keys and per-profile tokens in a temporary directory and checks them on the expected routes. No account or upstream API credentials are required.

The samples in `samples/` come from the pinned provider tests. Each link describes the original source and projections.

| Source | Use in the runner |
| --- | --- |
| [`tmdb-v3.json`](https://github.com/suyori-project/plugin-metadata-tmdb/blob/c982be9f899f20094ff28dc166c7cba3a8fc7384/tests/fixtures/README.md) | Configuration and movie 11 from the TMDB v3 examples. Other routes are omitted. |
| [`series-18.json`](https://github.com/suyori-project/plugin-metadata-tvdb/blob/5734c66458c38a9606247fe2143e4d6b976bd357/tests/fixtures/README.md) | A published TVDB extended series response. |
| [`anime.json`, `activities.json`](https://github.com/suyori-project/plugin-library-simkl/blob/e7e7508c330c762d9001e0fc8fe4466a9781732d/tests/fixtures/README.md) | Simkl's activity and anime examples. |
| [`watched-shows.json`](https://github.com/suyori-project/plugin-library-trakt/blob/826a163b0c683d5c2eb9cf1b7fc9b8fe353ce0d7/tests/fixtures/README.md) | The published Trakt watch history projection with explicit episode progress. |
| [`list.json`](https://github.com/suyori-project/plugin-library-mal/blob/f489b26cbada056bf84457dd06e05427146e6394/tests/fixtures/README.md) | The first row of the MyAnimeList example and an empty paging object for a single page. |
| [`prowlarr-v1-search.json`](https://github.com/suyori-project/plugin-indexer-prowlarr/blob/c7fb9acd031d4e0ca8c3f8d507ae0a8b3b1d6170/tests/fixtures/README.md) | Sanitized Prowlarr v1 search result. |
| [`torznab-tvsearch.xml`, `torznab-caps.xml`](https://github.com/suyori-project/plugin-indexer-torznab/blob/00aa23f4d73cbccacc84c36cf3c2ef8c581579f9/tests/fixtures/README.md) | Torznab capabilities and show search. |
| [`newznab-tvsearch.xml`, `newznab-caps.xml`](https://github.com/suyori-project/plugin-indexer-newznab/blob/27ae22a28e9b7b42b03445210f55919398f89239/tests/fixtures/README.md) | Newznab capabilities and show search. |

The fixture server substitutes its loopback base path and a temporary credential for the reserved search-result host and placeholder key. It redirects each authenticated download to a static test document and rejects any credentials on the static request. The login, probe, supplemental list, pagination and file responses are test inputs. The production image excludes these fixtures.

The mapping plugin independently downloads the public dataset revision pinned in [plugin-runner.yaml](plugin-runner.yaml). A second container reuses the cache with the feed address mapped to loopback.

The container suite creates a disposable test authority, server certificate, credentials and two yEnc articles from a generated H.264/AAC clip. [The peer process](peers.mjs) serves NNTP over loopback TLS, verifies the configured username and password and handles STAT, BODY and QUIT. Its separate Unix socket checks the Discord handshake and responds to heartbeat frames. No account or external webhook is used by these fixtures.
