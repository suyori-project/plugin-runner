# Runner conformance fixtures

The Node service listens on the runner container's loopback address. It replays public protocol samples for selected requests. The harness generates application identifiers, keys and per-profile tokens in a temporary directory and checks them on the expected routes. No account or upstream API credentials are required.

The samples in `samples/` come from the pinned provider tests. Each link describes the original source and projections.

| Source | Use in the runner |
| --- | --- |
| [`anilist-airing.json`, `anilist-finished.json`](https://github.com/suyori-project/plugin-metadata-anilist/blob/e31af7e952f832997b6440fed4330d986959e99c/tests/fixtures/README.md) | Public AniList records with a next airing and a sparse historical schedule. |
| [`tmdb-v3.json`](https://github.com/suyori-project/plugin-metadata-tmdb/blob/a8f7e57f5efe251391802b20e59bd2cec2e7847b/tests/fixtures/README.md) | Configuration, movie 11, series 1399 and season 1 from TMDB's v3 examples. |
| [`series-18.json`, `series-301.json`, `episodes-241.json`](https://github.com/suyori-project/plugin-metadata-tvdb/blob/3fd533e7edc0ecbfb06e5c0c1747397fc32d9009/tests/fixtures/README.md) | Published TVDB extended series and episode records, including a next air date without an episode number. |
| [`opensubtitles-search.json`](https://github.com/suyori-project/plugin-subtitles-opensubtitles/blob/8a40253dfd85515100be9c04174753db4e151d5a/tests/fixtures/README.md) | Six OpenSubtitles search rows with language, trust and download counts from the published OpenAPI example. |
| [`anime.json`, `activities.json`](https://github.com/suyori-project/plugin-library-simkl/blob/e7e7508c330c762d9001e0fc8fe4466a9781732d/tests/fixtures/README.md) | Simkl's activity and anime examples. |
| [`watched-shows.json`](https://github.com/suyori-project/plugin-library-trakt/blob/826a163b0c683d5c2eb9cf1b7fc9b8fe353ce0d7/tests/fixtures/README.md) | The published Trakt watch history projection with explicit episode progress. |
| [`list.json`](https://github.com/suyori-project/plugin-library-mal/blob/f489b26cbada056bf84457dd06e05427146e6394/tests/fixtures/README.md) | The first row of the MyAnimeList example and an empty paging object for a single page. |
| [`prowlarr-v1-search.json`](https://github.com/suyori-project/plugin-indexer-prowlarr/blob/c7fb9acd031d4e0ca8c3f8d507ae0a8b3b1d6170/tests/fixtures/README.md) | Sanitized Prowlarr v1 search result. |
| [`torznab-tvsearch.xml`, `torznab-caps.xml`](https://github.com/suyori-project/plugin-indexer-torznab/blob/00aa23f4d73cbccacc84c36cf3c2ef8c581579f9/tests/fixtures/README.md) | Torznab capabilities and show search. |
| [`newznab-tvsearch.xml`, `newznab-caps.xml`](https://github.com/suyori-project/plugin-indexer-newznab/blob/27ae22a28e9b7b42b03445210f55919398f89239/tests/fixtures/README.md) | Newznab capabilities and show search. |

The fixture server replays stored dates independently of today's date. It builds TMDB's season 8 response from the season summary and finale, and adds a synthetic scheduled episode for series 40000. It splits TVDB episodes and subtitle rows across pages, repeating one subtitle file to check deduplication. The hash and format variants, login, probe, quota and file responses are test inputs.

The server substitutes its loopback base path and a temporary credential for the reserved search-result host and placeholder key. It redirects each authenticated release download to a static test document and rejects any credentials on the static request. The production image excludes these fixtures.

The mapping plugin independently downloads the public dataset revision pinned in [plugin-runner.yaml](plugin-runner.yaml). A second container reuses the cache with the feed address mapped to loopback.

The container suite creates a disposable test authority, server certificate, credentials and two yEnc articles from a generated H.264/AAC clip. [The peer process](peers.mjs) serves NNTP over loopback TLS, verifies the configured username and password and handles STAT, BODY and QUIT. Its separate Unix socket checks the Discord handshake and responds to heartbeat frames. No account or external webhook is used by these fixtures.
