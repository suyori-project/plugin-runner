"""Test a non-root runner image with loopback providers and a pinned public Fribb dataset."""

import argparse
import base64
import contextlib
import json
import os
from pathlib import Path
import secrets
import shutil
import subprocess
import tempfile
import time
import urllib.error
import urllib.request


FIXTURES = Path(__file__).resolve().parent / "fixtures"
OPENER = urllib.request.build_opener(urllib.request.ProxyHandler({}))
SKIP = "enrichment_aniskip"
SUBS = "subtitles_opensubtitles"
DEFAULT = {
    "library_anilist", "metadata_anilist", "metadata_anidb", "source_http",
    "intel_rules", "mapping_ids", SKIP,
}
ALL = DEFAULT | {"identity_oidc", "storage_local", SUBS}


class Runner:
    def __init__(self, engine, image, root):
        self.engine = engine
        self.image = image
        self.cache = root / "cache"
        self.cache.mkdir()
        self.mount = root / "fixture"
        shutil.copytree(FIXTURES, self.mount)
        (self.mount / "media").mkdir()
        self.secrets = []
        for field in ("api_key", "username", "password", "session", "client_secret", "signing_key"):
            value = secrets.token_hex(24)
            (self.mount / field).write_text(value + "\n")
            self.secrets.append(value)
        self.flags = ["--read-only", "--cap-drop=ALL", "--security-opt=no-new-privileges"]
        if os.getuid() == 0:
            os.chown(self.cache, 65532, 65532)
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
            args.extend(["-v", f"{self.mount}:/fixture:ro", "-v", f"{self.cache}:/cache:rw"])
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
            "run", "-d", *self.flags, "--network", "container:" + self.cid,
            "-v", f"{self.mount}:/fixture:ro", "docker.io/library/node:24-alpine",
            "node", "/fixture/provider.mjs",
        ).splitlines()[-1]
        try:
            self.wait_for(lambda: self.health(SUBS), lambda state: state == "HEALTH_STATE_HEALTHY")
            yield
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
        return self.request(path, body or {})

    def health(self, plugin):
        return self.rpc(plugin, "HealthCheck")["state"]

    def conformance(self):
        self.wait_for(lambda: self.health("mapping_ids"), lambda state: state == "HEALTH_STATE_HEALTHY")
        for plugin in sorted(ALL):
            assert self.rpc(plugin, "GetManifest")["manifest"]["id"] == plugin, plugin
            assert self.health(plugin) == "HEALTH_STATE_HEALTHY", plugin
            assert self.request(f"/plugins/{plugin}/healthz")["state"] == "healthy", plugin
        print("Ten manifests and ten healthy ConnectRPC and HTTP probes passed", flush=True)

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
        segments = self.rpc(SKIP, "GetPlaybackSegments", {
            "media": {"domain": "MEDIA_DOMAIN_ANIME", "externalIds": [mal]},
            "episode": {"kind": "EPISODE_KIND_REGULAR", "episodeNumber": 2},
        }, "PlaybackEnrichmentPluginService")["segments"]
        assert segments[0]["kind"] == "MEDIA_SEGMENT_KIND_INTRO"
        assert (segments[0]["startSeconds"], segments[0]["endSeconds"]) == (6.576, 96.576)
        imdb = {"provider": "imdb", "value": "tt0004154", "domain": "MEDIA_DOMAIN_SHOW"}
        tracks = self.rpc(SUBS, "SearchSubtitles", {
            "media": {"domain": "MEDIA_DOMAIN_SHOW", "externalIds": [imdb]},
            "episode": {"seasonNumber": 1, "episodeNumber": 5},
        }, "SubtitlesPluginService")["tracks"]
        assert tracks[0]["trackId"] == "os:9443515"
        file = self.rpc(SUBS, "FetchSubtitle", {"trackId": tracks[0]["trackId"]}, "SubtitlesPluginService")
        assert file["format"] == "srt" and b"Test cue" in base64.b64decode(file["payload"])
        print(f"ID resolution, intro and subtitle download passed, revision={revision}", flush=True)
        return revision

    def test(self):
        with self.start(default=True):
            print("Stock configuration started with seven mounts", flush=True)
        with self.start():
            with self.providers():
                self.conformance()
                revision = self.playback()
            assert self.health(SKIP) == "HEALTH_STATE_UNHEALTHY"
            assert self.health(SUBS) == "HEALTH_STATE_UNHEALTHY"
            assert self.check_mapping()[0] == revision
            with self.providers():
                self.conformance()
                assert self.playback() == revision
        assert len(list(self.cache.glob("*.cache"))) == 1
        with self.start(offline=True), self.providers():
            self.conformance()
            assert self.playback() == revision
        print("Provider outage and recovery, offline restart and cache persistence passed", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("image")
    parser.add_argument("--engine", choices=["docker", "podman"], default="podman")
    options = parser.parse_args()
    with tempfile.TemporaryDirectory() as directory:
        Runner(options.engine, options.image, Path(directory)).test()
