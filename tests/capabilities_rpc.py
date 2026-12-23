"""Verify v1.1.0 category capability RPCs for every mounted plugin."""

ANIME = "MEDIA_DOMAIN_ANIME"
SHOW = "MEDIA_DOMAIN_SHOW"
MOVIE = "MEDIA_DOMAIN_MOVIE"
ALL_DOMAINS = {ANIME, SHOW, MOVIE}
DISCORD_PROFILE = "cd3ebd75-f9da-47b6-a9f8-8d571df45b60"


def _caps(runner, plugin, service, method):
    return runner.rpc(plugin, method, {}, service)["capabilities"]


def _check_identity(runner):
    caps = _caps(runner, "identity_oidc", "IdentityPluginService", "GetIdentityCapabilities")
    assert caps["supportsOidcPkce"] and caps["supportsInboundScim"] and caps["supportsGroupClaims"]


def _check_libraries(runner):
    expected = {
        "library_anilist": ("anilist", {ANIME}),
        "library_mal": ("mal", {ANIME}),
        "library_simkl": ("simkl", ALL_DOMAINS),
        "library_trakt": ("trakt", {SHOW, MOVIE}),
    }
    for plugin, (native, domains) in expected.items():
        caps = _caps(runner, plugin, "LibraryPluginService", "GetLibraryCapabilities")
        assert set(caps["supportedDomains"]) == domains, plugin
        assert caps["nativeIdProvider"] == native, plugin
        assert native in caps["supportedIdProviders"], plugin


def _check_metadata_and_recommendations(runner):
    expected = {
        "metadata_anilist": ("anilist", {ANIME}),
        "metadata_anidb": ("anidb", {ANIME}),
        "metadata_tmdb": ("tmdb", {SHOW, MOVIE}),
        "metadata_tvdb": ("tvdb", {SHOW, MOVIE}),
    }
    for plugin, (native, domains) in expected.items():
        caps = _caps(runner, plugin, "MetadataPluginService", "GetMetadataCapabilities")
        assert set(caps["supportedDomains"]) == domains, plugin
        assert caps["nativeIdProvider"] == native, plugin
        assert native in caps["supportedIdProviders"], plugin

    for plugin, (seed, domains) in {
        "metadata_anilist": ("anilist", {ANIME}),
        "metadata_tmdb": ("tmdb", {SHOW, MOVIE}),
    }.items():
        caps = _caps(runner, plugin, "RecommendationPluginService", "GetRecommendationCapabilities")
        assert set(caps["supportedDomains"]) == domains, plugin
        assert seed in caps["supportedSeedIdProviders"], plugin


def _check_discovery_and_rules(runner):
    mapping = _caps(runner, "mapping_ids", "MappingPluginService", "GetMappingCapabilities")
    assert set(mapping["supportedDomains"]) == ALL_DOMAINS
    assert {"anilist", "mal"} <= set(mapping["providers"])

    for plugin in ("indexer_prowlarr", "indexer_torznab", "indexer_newznab"):
        caps = _caps(runner, plugin, "IndexerPluginService", "GetIndexerCapabilities")
        assert "tvdb" in caps["supportedIdProviders"], plugin
        assert caps["supportedDomains"], plugin

    intel = _caps(
        runner,
        "intel_rules",
        "ReleaseIntelligencePluginService",
        "GetReleaseIntelligenceCapabilities",
    )
    assert set(intel["supportedDomains"]) == ALL_DOMAINS
    assert intel["supportsRulePacks"] and intel["supportsCandidateAnnotations"]


def _check_media_and_playback(runner):
    http_source = _caps(runner, "source_http", "SourcePluginService", "GetSourceCapabilities")
    assert "RELEASE_PROTOCOL_HTTP_DIRECT" in http_source["supportedProtocols"]
    assert http_source["supportsByteRangeStream"]

    nntp_source = _caps(runner, "source_nntp", "SourcePluginService", "GetSourceCapabilities")
    assert "RELEASE_PROTOCOL_USENET_NZB" in nntp_source["supportedProtocols"]
    assert nntp_source["supportsByteRangeStream"]

    storage = _caps(runner, "storage_local", "StoragePluginService", "GetStorageCapabilities")
    assert storage["readOnly"] and storage["supportsDirectUrl"] and storage["supportsByteRange"]

    subs = _caps(runner, "subtitles_opensubtitles", "SubtitlesPluginService", "GetSubtitleCapabilities")
    assert set(subs["supportedDomains"]) == ALL_DOMAINS
    assert {"srt", "ass", "vtt"} <= set(subs["supportedFormats"])
    assert subs["supportsFileHashSearch"]
    assert "opensubtitles_moviehash" in subs["supportedHashAlgorithms"]

    enrichment = _caps(
        runner, "enrichment_aniskip", "PlaybackEnrichmentPluginService", "GetEnrichmentCapabilities"
    )
    assert set(enrichment["supportedDomains"]) == {ANIME}
    assert enrichment["supportsSegments"]
    assert "MEDIA_SEGMENT_KIND_INTRO" in enrichment["supportedSegmentKinds"]


def _check_social(runner):
    notify = _caps(runner, "notify_webhook", "NotificationsPluginService", "GetNotificationCapabilities")
    assert "sync.conflict" in notify["supportedEventTypes"]

    presence = _caps(runner, "presence_discord", "PresencePluginService", "GetPresenceCapabilities")
    assert presence["boundProfileId"] == DISCORD_PROFILE


COVERED = {
    "identity_oidc",
    "library_anilist",
    "library_mal",
    "library_simkl",
    "library_trakt",
    "metadata_anilist",
    "metadata_anidb",
    "metadata_tmdb",
    "metadata_tvdb",
    "mapping_ids",
    "indexer_prowlarr",
    "indexer_torznab",
    "indexer_newznab",
    "intel_rules",
    "source_http",
    "source_nntp",
    "storage_local",
    "subtitles_opensubtitles",
    "enrichment_aniskip",
    "notify_webhook",
    "presence_discord",
}


def exercise(runner, expected_plugins):
    assert COVERED == expected_plugins, sorted(COVERED ^ expected_plugins)
    _check_identity(runner)
    _check_libraries(runner)
    _check_metadata_and_recommendations(runner)
    _check_discovery_and_rules(runner)
    _check_media_and_playback(runner)
    _check_social(runner)
    print(f"All {len(COVERED)} v1.1.0 category capability RPCs verified", flush=True)
