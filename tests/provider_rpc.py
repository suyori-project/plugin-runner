"""Test category RPCs against the runner's independently built service."""

import base64
import json

import metadata_rpc

TRACKERS = {
    "simkl": ("ANIME", "37089"),
    "trakt": ("SHOW", "170689"),
    "mal": ("ANIME", "31646"),
}
RULES = "ReleaseIntelligencePluginService"
DEFAULT_PACKS = {"anime-quality", "movies-trash", "shows-trash", "tv-safe-compat"}
OPTIONAL_PACKS = {"quality_balanced", "anime_preservation", "tv_safe_hdr"}
INDEXERS = ("prowlarr", "torznab", "newznab")
PROVIDERS = (
    {"metadata_tmdb", "metadata_tvdb"}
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
        signals = runner.rpc(
            "intel_rules", "AnalyzeCandidates", {"media": media, "candidates": [candidate]}, RULES
        )
        assert {"local-high-definition", "shows-trash"} <= {
            s["metadata"]["pack_id"] for s in signals["signals"]
        }
    print("Three ID searches, credential-free payloads and scoped rule signals passed", flush=True)


def packs(runner):
    items = runner.rpc("intel_rules", "ListRulePacks", {}, RULES)["packs"]
    return {item["packId"]: item["revision"] for item in items}


def rules(runner):
    revisions = packs(runner)
    assert revisions.keys() == DEFAULT_PACKS | OPTIONAL_PACKS | {"local-high-definition"}

    def analyze(domain, candidates):
        request = {"media": {"domain": "MEDIA_DOMAIN_" + domain}, "candidates": candidates}
        result = runner.rpc("intel_rules", "AnalyzeCandidates", request, RULES)
        matches = {}
        for signal in result.get("signals", []):
            meta = signal["metadata"]
            pack = meta["pack_id"]
            assert meta["pack_revision"] == revisions[pack]
            if pack in OPTIONAL_PACKS:
                key = (signal["candidateId"], pack, signal["signalKey"])
                assert key not in matches
                matches[key] = signal
        return matches

    video = analyze(
        "SHOW",
        [
            {"candidateId": "p5", "title": "Series", "dolbyVisionProfile": "DOLBY_VISION_PROFILE_DV_ONLY"},
            {
                "candidateId": "p81",
                "title": "Series.DV.P5",
                "dolbyVisionProfile": "DOLBY_VISION_PROFILE_DV_HDR10",
            },
            {"candidateId": "unknown", "title": "Series.Dolby.Vision"},
        ],
    )
    only = video.pop(("p5", "tv_safe_hdr", "tv_dv_only"))
    fallback = video.pop(("p81", "tv_safe_hdr", "tv_dv_hdr10"))
    assert only["scoreDeltaHint"] < 0 and only["badges"]
    assert fallback["scoreDeltaHint"] == 14 and fallback["badges"]
    assert not video

    tracks = [
        {
            "candidateId": "dual",
            "title": "Example",
            "audioLanguages": ["ja", "en"],
            "subtitleLanguages": ["en-GB"],
            "revisionTag": "v2",
        },
        {
            "candidateId": "swapped",
            "title": "Example JPN Audio English Subs",
            "audioLanguages": ["en"],
            "subtitleLanguages": ["ja"],
        },
    ]
    hints = {key: value["scoreDeltaHint"] for key, value in analyze("ANIME", tracks).items()}
    assert hints == {
        ("dual", "anime_preservation", "preservation_japanese"): 16,
        ("dual", "anime_preservation", "preservation_english_subs"): 10,
        ("dual", "anime_preservation", "preservation_dual"): 5,
        ("dual", "anime_preservation", "preservation_revision"): 4,
        ("dual", "quality_balanced", "quality_revision"): 8,
    }
    assert analyze("MOVIE", tracks).keys() == {("dual", "quality_balanced", "quality_revision")}
    print("Dolby Vision base layers, typed languages, domain and rule revisions passed", flush=True)


def exercise(runner):
    metadata_rpc.exercise(runner)
    lists(runner)
    releases(runner)
    rules(runner)
