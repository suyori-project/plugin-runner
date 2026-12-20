"""Check the metadata and episode fields consumed by Core's airing schedule."""

import time
from datetime import datetime

SERVICE = "MetadataPluginService"
ANIME = "MEDIA_DOMAIN_ANIME"
SHOW = "MEDIA_DOMAIN_SHOW"
MOVIE = "MEDIA_DOMAIN_MOVIE"


def key(provider, domain, value):
    return {"provider": provider, "domain": domain, "value": str(value)}


AIRING = key("anilist", ANIME, 195604)
FINISHED = key("anilist", ANIME, 154587)
FILM = key("tmdb", MOVIE, 11)
SERIES = key("tmdb", SHOW, 1399)
DATED = key("tvdb", SHOW, 400879)


def detail(runner, external):
    plugin = "metadata_" + external["provider"]
    data = runner.rpc(plugin, "GetMediaMetadata", {"externalId": external}, SERVICE)["metadata"]
    assert data["domain"] == external["domain"]
    assert any(external.items() <= item.items() for item in data["externalIds"])
    return data


def episodes(runner, external, **options):
    plugin = "metadata_" + external["provider"]
    body = {"externalId": external, **options}
    return runner.rpc(plugin, "GetEpisodesMetadata", body, SERVICE)["episodes"]


def no_schedule(item):
    assert "nextAiringAt" not in item and "nextAiringEpisode" not in item


def anilist(runner):
    ongoing = detail(runner, AIRING)
    assert ongoing["backdropUrl"].endswith("/195604-lQpCzTziSA17.jpg")
    assert ongoing["nextAiringEpisode"] == 13
    assert ongoing["nextAiringAt"] == "2026-12-26T14:00:00Z"
    body = {"externalIds": [AIRING, FINISHED]}
    batch = runner.rpc("metadata_anilist", "BatchGetMediaMetadata", body, SERVICE)["items"]
    assert len(batch) == 2 and ongoing in batch
    no_schedule(next(item for item in batch if item["totalEpisodes"] == 28))
    schedule = episodes(runner, AIRING)
    assert len(schedule) == 13
    assert schedule[-1]["episodeRef"]["episodeNumber"] == ongoing["nextAiringEpisode"]
    assert schedule[-1]["airedAt"] == ongoing["nextAiringAt"] and "stillUrl" not in schedule[-1]
    sparse = episodes(runner, FINISHED)
    assert len(sparse) == 28 and "airedAt" not in sparse[0]
    assert sparse[4]["airedAt"] == "2023-10-06T14:00:00Z"
    assert [i["episodeRef"]["episodeNumber"] for i in sparse if "stillUrl" in i] == [1, 5, 28]


def tmdb(runner):
    film = detail(runner, FILM)
    assert film["releaseYear"] == 1977 and film["backdropUrl"].endswith("/2w4xG178RpB4MDAIfTkqAuSJzec.jpg")
    no_schedule(film)
    body = {"externalIds": [SERIES, key("tmdb", SHOW, 40000)]}
    ended, upcoming = runner.rpc("metadata_tmdb", "BatchGetMediaMetadata", body, SERVICE)["items"]
    assert ended["domain"] == SHOW and ended["backdropUrl"].endswith("/6LWy0jvMpmjoS9fojNgHIKoWL05.jpg")
    no_schedule(ended)
    assert upcoming["nextAiringEpisode"] == 1 and upcoming["nextAiringAt"] == "2036-02-29T00:00:00Z"
    assert "backdropUrl" not in upcoming
    rows = episodes(runner, SERIES)
    expected = [
        (1, 1, "2011-04-17", "9hGF3WUkBf7cSjMg0cdMDHJkByd.jpg"),
        (1, 2, "2011-04-24", "l0GJx3IR8YasbztTJi5uK0XqkEo.jpg"),
        (8, 6, "2019-05-19", "zBi2O5EJfgTS6Ae0HdAYLm9o2nf.jpg"),
    ]
    assert len(rows) == len(expected)
    for row, (season, number, day, image) in zip(rows, expected):
        ref = row["episodeRef"]
        assert (ref["seasonNumber"], ref["episodeNumber"]) == (season, number)
        assert row["airedAt"] == f"{day}T00:00:00Z"
        assert row["stillUrl"] == "https://image.tmdb.org/t/p/original/" + image
        assert "isFiller" not in row and "isRecap" not in row


def tvdb(runner):
    archived = key("tvdb", SHOW, 390647)
    assert detail(runner, archived)["releaseYear"] == 2020
    dated = detail(runner, DATED)
    assert dated["nextAiringAt"] == "2023-07-03T00:00:00Z"
    assert "nextAiringEpisode" not in dated and "backdropUrl" not in dated
    body = {"externalIds": [archived, DATED]}
    batch = runner.rpc("metadata_tvdb", "BatchGetMediaMetadata", body, SERVICE)["items"]
    assert len(batch) == 2 and dated in batch
    rows = episodes(runner, key("tvdb", SHOW, 70369), seasonNumber=1)
    assert len(rows) == 2
    for row, number, day, value in zip(rows, [1, 2], ["1968-02-20", "1971-03-01"], [5705, 5706]):
        assert row["episodeRef"]["episodeNumber"] == number
        assert row["airedAt"] == f"{day}T00:00:00Z"
        assert row["stillUrl"] == f"https://artworks.thetvdb.com/banners/episodes/70369/{value}.jpg"


def rate_limit(runner):
    flag = runner.mount / "anilist-limited"
    flag.touch()
    try:
        before = int(time.time())
        runner.rpc_error(
            "metadata_anilist", "GetMediaMetadata", {"externalId": AIRING}, SERVICE, 429, "resource_exhausted"
        )
        bucket = runner.rpc("metadata_anilist", "GetRateLimitStatus")["buckets"][0]
        reset = datetime.strptime(bucket["resetAt"], "%Y-%m-%dT%H:%M:%S%z").timestamp()
        assert int(bucket.get("remaining", 0)) == 0 and before + 35 <= reset <= int(time.time()) + 35
        assert runner.health("metadata_anilist") == "HEALTH_STATE_DEGRADED"
        assert runner.health("metadata_tmdb") == "HEALTH_STATE_HEALTHY"
        assert runner.request("/healthz")["status"] == "ok"
    finally:
        flag.unlink()
    assert runner.health("metadata_anilist") == "HEALTH_STATE_HEALTHY"
    assert detail(runner, AIRING)["nextAiringEpisode"] == 13
    print("AniList Retry-After, isolated degraded health and recovery passed", flush=True)


def outage(runner):
    for external in (AIRING, FILM, DATED):
        plugin = "metadata_" + external["provider"]
        runner.rpc_error(plugin, "GetMediaMetadata", {"externalId": external}, SERVICE, 503, "unavailable")


def exercise(runner):
    for external in (AIRING, SERIES, DATED):
        plugin = "metadata_" + external["provider"]
        anime = external["domain"] == ANIME
        caps = runner.rpc(plugin, "GetMetadataCapabilities", {}, SERVICE)["capabilities"]
        assert set(caps["supportedDomains"]) == ({ANIME} if anime else {SHOW, MOVIE})
        assert caps["supportsEpisodes"] and caps["supportsArtwork"]
        wrong = {**external, "domain": SHOW if anime else ANIME}
        runner.rpc_error(plugin, "GetMediaMetadata", {"externalId": wrong}, SERVICE, 400, "invalid_argument")
    anilist(runner)
    tmdb(runner)
    tvdb(runner)
    print("AniList, TMDB and TVDB airing dates, sparse artwork, seasons and pagination passed", flush=True)
