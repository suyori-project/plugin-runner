"""Test a non-root runner image with loopback providers and a pinned public Fribb dataset."""

import argparse
import base64
import contextlib
import json
import os
import secrets
import shutil
import subprocess
import tempfile
import time
import urllib.error
import urllib.request
from pathlib import Path

import metadata_rpc
import provider_rpc
from identity_rpc import Identity
from news_rpc import exercise_news, prepare
from provider_rpc import PROVIDERS, SHARED_FILES

FIXTURES = Path(__file__).resolve().parent / "fixtures"
OPENER = urllib.request.build_opener(urllib.request.ProxyHandler({}))
SKIP = "enrichment_aniskip"
SUBS = "subtitles_opensubtitles"
DEFAULT = {
    "library_anilist",
    "metadata_anilist",
    "metadata_anidb",
    "source_http",
    "intel_rules",
    "mapping_ids",
    SKIP,
}
ALL = (
    DEFAULT
    | {"identity_oidc", "storage_local", SUBS, "notify_webhook", "presence_discord", "source_nntp"}
    | PROVIDERS
)
NODE = "docker.io/library/node@sha256:315dfd2667ee8871f17e3ff68ceb3712a85c42f50356853103d1d341e7b5fb70"


class Runner:
    def __init__(self, engine, image, root):
        self.engine = engine
        self.image = image
        self.cache = root / "cache"
        self.cache.mkdir()
        self.mount = root / "fixture"
        shutil.copytree(FIXTURES, self.mount)
        (self.mount / "media").mkdir()
        self.ipc = root / "ipc"
        self.ipc.mkdir(mode=0o700)
        self.peer = root / "peer"
        self.peer.mkdir()
        self.nzb = prepare(self.peer, self.mount)
        receiver = "https://receiver.example.org/" + secrets.token_hex(12)
        (self.mount / "receiver_url").write_text(receiver)
        self.secrets = [receiver]
        for field in (*SHARED_FILES, "news_user", "news_pass", "receiver_key", "scim_grant"):
            value = secrets.token_hex(24)
            (self.mount / field).write_text(value + "\n")
            self.secrets.append(value)
        self.flags = ["--read-only", "--cap-drop=ALL", "--security-opt=no-new-privileges"]
        if os.getuid() == 0:
            os.chown(self.cache, 65532, 65532)
            os.chown(self.ipc, 65532, 65532)
        elif self.engine == "podman":
            self.flags.append("--userns=keep-id:uid=65532,gid=65532")
        else:
            self.flags.extend(["--user", f"{os.getuid()}:{os.getgid()}"])

    def command(self, *args):
        return subprocess.check_output(
            [self.engine, *args], text=True, timeout=90, stderr=subprocess.STDOUT
        ).strip()

    def check_redaction(self, text):
        if any(secret in text for secret in self.secrets):
            raise AssertionError("fixture credential leaked into a response or log")

    @contextlib.contextmanager
    def start(self, default=False, offline=False):
        args = ["run", "-d", *self.flags, "-p", "127.0.0.1::50051"]
        if not default:
            args.extend(
                [
                    "-v",
                    f"{self.mount}:/fixture:ro",
                    "-v",
                    f"{self.cache}:/cache:rw",
                    "-v",
                    f"{self.ipc}:/ipc:ro",
                ]
            )
        if offline:
            args.extend(["--add-host", "raw.githubusercontent.com:127.0.0.1"])
        args.append(self.image)
        if not default:
            args.extend(["--config", "/fixture/plugin-runner.yaml"])
        self.cid = self.command(*args).splitlines()[-1]
        try:
            addr = self.command("port", self.cid, "50051/tcp").splitlines()[0]
            self.base = f"http://{addr}"
            info = self.wait_for(lambda: self.request("/healthz"), lambda data: data["status"] == "ok")
            expected = DEFAULT if default else ALL
            assert {p["id"] for p in info["plugins"]} == expected
            for plugin in info["plugins"]:
                assert plugin["path"] == "/plugins/" + plugin["id"]
            yield
            logs = self.command("logs", self.cid)
            self.check_redaction(logs)
            if offline:
                assert "public addresses" in logs, "outage did not reach the mapping DNS policy"
        finally:
            self.command("rm", "-f", self.cid)

    @contextlib.contextmanager
    def providers(self):
        # The fixture shares only the runner's loopback. No host provider ports are exposed.
        fixture = self.command(
            "run",
            "-d",
            *self.flags,
            "--network",
            "container:" + self.cid,
            "-v",
            f"{self.mount}:/fixture:ro",
            "-v",
            f"{self.ipc}:/ipc:rw",
            "-v",
            f"{self.peer}:/peer:ro",
            NODE,
            "node",
            "/fixture/provider.mjs",
        ).splitlines()[-1]
        try:
            self.wait_for(lambda: self.health(SUBS), lambda state: state == "HEALTH_STATE_HEALTHY")
            yield
        finally:
            try:
                self.check_redaction(self.command("logs", fixture))
            finally:
                self.command("rm", "-f", fixture)

    def request(self, path, body=None):
        headers = {"Content-Type": "application/json", "Connect-Protocol-Version": "1"}
        data = None if body is None else json.dumps(body).encode()
        req = urllib.request.Request(self.base + path, data=data, headers=headers)
        with OPENER.open(req, timeout=5) as response:
            raw = response.read().decode()
            self.check_redaction(raw)
            return json.loads(raw)

    @staticmethod
    def wait_for(query, ready):
        deadline = time.monotonic() + 60
        while time.monotonic() < deadline:
            try:
                result = query()
                if ready(result):
                    return result
            except (urllib.error.URLError, TimeoutError, ConnectionError):
                pass
            time.sleep(0.25)
        raise AssertionError("timed out waiting for the runner or a provider")

    def rpc(self, plugin, method, body=None, service="PluginService"):
        path = f"/plugins/{plugin}/suyori.plugin.v1.{service}/{method}"
        try:
            return self.request(path, body or {})
        except urllib.error.HTTPError as exc:
            self.check_redaction(exc.read().decode())
            raise AssertionError(f"{plugin} {method} returned HTTP {exc.code}") from None

    def rpc_error(self, plugin, method, body, service, status, code):
        path = f"/plugins/{plugin}/suyori.plugin.v1.{service}/{method}"
        try:
            self.request(path, body)
        except urllib.error.HTTPError as exc:
            raw = exc.read().decode()
            self.check_redaction(raw)
            assert exc.code == status and json.loads(raw)["code"] == code, (plugin, method, exc.code)
            return
        raise AssertionError(f"{plugin} {method} unexpectedly succeeded")

    def health(self, plugin):
        return self.rpc(plugin, "HealthCheck")["state"]

    def check_unmounted(self, plugin):
        # GetManifest's empty protobuf request needs no body bytes. An absent
        # route can return 404 before a client finishes sending a JSON body.
        req = urllib.request.Request(
            f"{self.base}/plugins/{plugin}/suyori.plugin.v1.PluginService/GetManifest",
            data=b"",
            headers={"Content-Type": "application/proto", "Connect-Protocol-Version": "1"},
        )
        try:
            with OPENER.open(req, timeout=5):
                raise AssertionError(f"unconfigured plugin mounted: {plugin}")
        except urllib.error.HTTPError as exc:
            self.check_redaction(exc.read().decode())
            assert exc.code == 404, plugin

    def conformance(self):
        self.wait_for(lambda: self.health("mapping_ids"), lambda state: state == "HEALTH_STATE_HEALTHY")
        for plugin in sorted(ALL):
            assert self.rpc(plugin, "GetManifest")["manifest"]["id"] == plugin, plugin
            assert self.rpc(plugin, "ValidateConfig").get("valid"), plugin
            assert self.health(plugin) == "HEALTH_STATE_HEALTHY", plugin
            assert self.request(f"/plugins/{plugin}/healthz")["state"] == "healthy", plugin
        print("All 21 manifests and healthy ConnectRPC and HTTP probes passed", flush=True)
        provider_rpc.exercise(self)
        caps = self.rpc("presence_discord", "GetPresenceCapabilities", {}, "PresencePluginService")
        assert caps["capabilities"]["boundProfileId"] == "cd3ebd75-f9da-47b6-a9f8-8d571df45b60"
        caps = self.rpc("notify_webhook", "GetNotificationCapabilities", {}, "NotificationsPluginService")
        assert "sync.conflict" in caps["capabilities"]["supportedEventTypes"]
        exercise_news(self)

    def check_mapping(self):
        revision = self.rpc("mapping_ids", "GetDatasetRevision", {}, "MappingPluginService")
        assert int(revision["totalMappings"]) > 20000
        source = {"provider": "anilist", "domain": "MEDIA_DOMAIN_ANIME", "value": "154587"}
        result = self.rpc("mapping_ids", "ResolveIds", {"source": source}, "MappingPluginService")
        mal = next(x for x in result["result"]["resolved"] if x["provider"] == "mal")
        assert mal["value"] == "52991"
        return revision["revision"], mal

    def playback(self):
        revision, mal = self.check_mapping()
        segments = self.rpc(
            SKIP,
            "GetPlaybackSegments",
            {
                "media": {"domain": "MEDIA_DOMAIN_ANIME", "externalIds": [mal]},
                "episode": {"kind": "EPISODE_KIND_REGULAR", "episodeNumber": 2},
            },
            "PlaybackEnrichmentPluginService",
        )["segments"]
        assert segments[0]["kind"] == "MEDIA_SEGMENT_KIND_INTRO"
        assert (segments[0]["startSeconds"], segments[0]["endSeconds"]) == (6.576, 96.576)
        self.subtitles()
        print(f"ID resolution, intro and ranked subtitle download passed, revision={revision}", flush=True)
        return revision

    def subtitles(self):
        service = "SubtitlesPluginService"
        imdb = {"provider": "imdb", "value": "tt0004154", "domain": "MEDIA_DOMAIN_SHOW"}
        episode = {
            "media": {"domain": "MEDIA_DOMAIN_SHOW", "externalIds": [imdb]},
            "episode": {"seasonNumber": 1, "episodeNumber": 5},
        }

        def search(body, expected):
            tracks = self.rpc(SUBS, "SearchSubtitles", body, service)["tracks"]
            assert [item["trackId"] for item in tracks] == [f"os:{value}" for value in expected]
            assert all(item["sourcePluginId"] == SUBS for item in tracks)
            return tracks

        # Language preference wins first. Trust then breaks ties ahead of popularity.
        french = [1348525, 1348886, 9443515]
        english = [1349324, 7703193, 1349583]
        search({**episode, "languages": ["FR", "en", "fr"]}, french + english)
        search({**episode, "languages": ["en", "fr"]}, english + french)
        episode["languages"] = ["fr", "en"]
        episode["fileName"] = "Desperate Housewives S01E05 Come In, Stranger (VO+STFR&EN)_track4.mkv"
        selected = search(episode, [9443515, 1348525, 1348886, *english])[0]
        assert selected["matchConfidence"] == 0.95 and selected["language"] == "fr"
        file = self.rpc(SUBS, "FetchSubtitle", {"trackId": selected["trackId"]}, service)
        assert file["format"] == "srt" and b"Test cue" in base64.b64decode(file["payload"], validate=True)

        anime = {
            "media": {"domain": "MEDIA_DOMAIN_ANIME"},
            "fileName": "Orbit.S02E04.mkv",
            "fileHash": "1234567890ABCDEF",
        }
        ranked = search(anime, [202, 201, 203])
        assert ranked[0]["matchConfidence"] == 1 and ranked[1]["matchConfidence"] == 0.95
        assert [item["format"] for item in ranked] == ["srt", "ass", "vtt"]

    def test(self):
        identity = Identity(self)
        with self.start(default=True):
            assert provider_rpc.packs(self).keys() == provider_rpc.DEFAULT_PACKS
            for plugin in sorted(ALL - DEFAULT):
                self.check_unmounted(plugin)
            print("Stock configuration started with seven mounts and 14 omitted routes", flush=True)
        with self.start():
            with self.providers():
                self.conformance()
                revision = self.playback()
                metadata_rpc.rate_limit(self)
                identity.provision()
            for plugin in sorted(
                PROVIDERS | {SKIP, SUBS, "metadata_anilist", "source_nntp", "presence_discord"}
            ):
                assert self.health(plugin) == "HEALTH_STATE_UNHEALTHY", plugin
                try:
                    self.request(f"/plugins/{plugin}/healthz")
                except urllib.error.HTTPError as exc:
                    self.check_redaction(exc.read().decode())
                    assert exc.code == 503, plugin
                else:
                    raise AssertionError(f"outage hidden by HTTP probe for {plugin}")
            assert self.request("/healthz")["status"] == "ok"
            metadata_rpc.outage(self)
            self.rpc_error(
                SUBS,
                "SearchSubtitles",
                {"fileName": "Orbit.mkv"},
                "SubtitlesPluginService",
                503,
                "unavailable",
            )
            provider_rpc.rules(self)
            assert self.check_mapping()[0] == revision
            with self.providers():
                self.conformance()
                assert self.playback() == revision
        assert len(list(self.cache.glob("*.cache"))) == 1
        with self.start(offline=True), self.providers():
            self.conformance()
            assert self.playback() == revision
            identity.check_after_restart()
        with self.start(offline=True), self.providers():
            identity.check_deletion()
        print("Provider outage and recovery, offline restart and cache persistence passed", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("image")
    parser.add_argument("--engine", choices=["docker", "podman"], default="podman")
    options = parser.parse_args()
    with tempfile.TemporaryDirectory() as directory:
        Runner(options.engine, options.image, Path(directory)).test()
