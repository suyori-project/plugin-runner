"""Test category RPCs against the runner's independently built service."""

import base64
import json

TRACKERS = {
    "simkl": ("ANIME", "37089"),
    "trakt": ("SHOW", "170689"),
    "mal": ("ANIME", "31646"),
}
METADATA = {
    "tmdb": ("MOVIE", "11", 1977),
    "tvdb": ("SHOW", "390647", 2020),
}
INDEXERS = ("prowlarr", "torznab", "newznab")
PROVIDERS = (
    {"metadata_" + p for p in METADATA}
    | {"library_" + p for p in TRACKERS}
    | {"indexer_" + p for p in INDEXERS}
)
SHARED_FILES = (
    "client_secret",
    "signing_key",
    "api_key",
    "username",
    "password",
    "session",
    "oidc_id",
    "anilist_id",
    "anilist_secret",
    "tmdb_key",
    "tvdb_key",
    "tvdb_pin",
    "tvdb_token",
    "prowlarr_key",
    "torznab_key",
    "newznab_key",
    "simkl_id",
    "simkl_secret",
    "simkl_access",
    "trakt_id",
    "trakt_access",
    "mal_id",
    "mal_secret",
    "mal_access",
)


def lookup(runner):
    for name, (kind, value, year) in METADATA.items():
        body = {"externalId": {"domain": "MEDIA_DOMAIN_" + kind, "provider": name, "value": value}}
        result = runner.rpc("metadata_" + name, "GetMediaMetadata", body, "MetadataPluginService")
        record = result["metadata"]
        assert any(x["provider"] == name and x["value"] == value for x in record["externalIds"]), name
        assert record["releaseYear"] == year, name
    print("TMDB movie and TVDB series metadata passed", flush=True)


def lists(runner):
    for name, (kind, value) in TRACKERS.items():
        domain = "MEDIA_DOMAIN_" + kind
        access = (runner.mount / (name + "_access")).read_text().strip()
        body = {"domain": domain, "auth": {"accessToken": access}}
        result = runner.rpc("library_" + name, "ListRemoteEntries", body, "LibraryPluginService")
        item = result["entries"][0]["externalId"]
        assert item["domain"] == domain and item["value"] == value and item["provider"] == name, name
    print("Three authenticated tracker list reads passed", flush=True)


def releases(runner):
    service = "IndexerPluginService"
    media = {
        "canonicalId": "0194f000-0000-7000-8000-000000000001",
        "domain": "MEDIA_DOMAIN_SHOW",
        "externalIds": [{"provider": "tvdb", "value": "1234", "confidence": 1}],
    }
    request = {"media": media, "episode": {"seasonNumber": 1, "episodeNumber": 5}, "maxResults": 5}
    for name in INDEXERS:
        plugin = "indexer_" + name
        caps = runner.rpc(plugin, "GetIndexerCapabilities", {}, service)["capabilities"]
        assert "tvdb" in caps["supportedIdProviders"], name
        result = runner.rpc(plugin, "SearchByIds", request, service)
        assert "apikey" not in json.dumps(result).lower()
        (candidate,) = result["candidates"]
        assert candidate["candidateId"] == "release-1" and "S01E05" in candidate["title"], name
        body = {key: candidate[key] for key in ("candidateId", "payloadUri")}
        file = runner.rpc(plugin, "FetchReleasePayload", body, service)
        payload = base64.b64decode(file["payload"], validate=True)
        if name == "newznab":
            assert file["contentType"] == "application/x-nzb" and b"id@example.invalid" in payload
        else:
            assert (
                file["contentType"] == "application/x-bittorrent" and payload == b"d4:infod4:name7:exampleee"
            )
        rules(runner, media, candidate)
    print("Three ID searches, credential-free payloads and scoped rule signals passed", flush=True)


def rules(runner, media, candidate):
    service = "ReleaseIntelligencePluginService"
    names = runner.rpc("intel_rules", "ListRulePacks", {}, service)["packs"]
    assert {p["packId"] for p in names} == {
        "local-high-definition",
        "anime-quality",
        "movies-trash",
        "shows-trash",
        "tv-safe-compat",
    }
    req = {"media": media, "candidates": [candidate]}
    signals = runner.rpc("intel_rules", "AnalyzeCandidates", req, service)["signals"]
    assert {"local-high-definition", "shows-trash"} <= {s["metadata"]["pack_id"] for s in signals}


def exercise(runner):
    lookup(runner)
    lists(runner)
    releases(runner)
