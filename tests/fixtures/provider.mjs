// Test-only loopback origins for the runner's container conformance tests.
import { startPeers } from "./peers.mjs";
import { providers } from "./providers.mjs";
import { readFileSync } from "node:fs";
import { createServer } from "node:http";

process.on("SIGTERM", () => process.exit(0));
const secret = name => readFileSync("/fixture/" + name, "utf8").trim();
startPeers(secret);
const origin = "http://127.0.0.1:4000";
const subtitle = "1\n00:00:00,000 --> 00:00:01,500\nTest cue\n";
const interval = { startTime: 6.576, endTime: 96.576 };

createServer(async (req, res) => {
  const { pathname, searchParams } = new URL(req.url, origin);
  const send = (status, body) => {
    res.writeHead(status, { "content-type": "application/json" });
    res.end(JSON.stringify(body));
  };
  if (pathname === "/.well-known/openid-configuration") {
    return send(200, {
      issuer: origin, authorization_endpoint: origin + "/authorize",
      token_endpoint: origin + "/token", jwks_uri: origin + "/jwks",
    });
  }
  if (pathname === "/graphql") return send(200, { data: { __typename: "Query" } });
  if (pathname.startsWith("/v2/skip-times/")) {
    if (req.headers["user-agent"] !== "Runner-AniSkip") return send(400, {});
    if (pathname === "/v2/skip-times/1/1") return send(404, { found: false });
    if (pathname !== "/v2/skip-times/52991/2") return send(400, {});
    return send(200, {
      found: true, statusCode: 200, results: [
        { interval, skipType: "op", skipId: "opening", episodeLength: 1566.565 },
      ],
    });
  }
  if (pathname === "/cdn/subtitle.srt") {
    if (req.headers.authorization || req.headers["api-key"]) return send(403, {});
    res.writeHead(200, { "content-type": "text/plain" });
    return res.end(subtitle);
  }
  if (!pathname.startsWith("/api/v1/")) return providers(req, res, origin, secret, send);
  if (req.headers["api-key"] !== secret("api_key") ||
      req.headers["user-agent"] !== "Runner-Subtitles") return send(403, {});
  let body = "";
  for await (const data of req) body += data;
  if (pathname === "/api/v1/login" && req.method === "POST") {
    const login = JSON.parse(body);
    if (login.username !== secret("username") || login.password !== secret("password")) {
      return send(401, {});
    }
    return send(200, { status: 200, token: secret("session") });
  }
  if (req.headers.authorization !== "Bearer " + secret("session")) return send(401, {});
  if (pathname === "/api/v1/infos/formats") {
    return send(200, { data: { output_formats: ["srt", "webvtt"] } });
  }
  if (pathname === "/api/v1/subtitles" && searchParams.get("parent_imdb_id") === "4154" &&
      searchParams.get("episode_number") === "5") {
    return send(200, {
      page: 1, per_page: 50, total_count: 1, total_pages: 1, data: [
        { id: "8520224", type: "subtitle", attributes: {
          language: "fr", files: [{ file_id: 9443515, file_name: "subtitle.srt" }],
        } },
      ],
    });
  }
  if (pathname === "/api/v1/download" && req.method === "POST" &&
      JSON.parse(body).file_id === 9443515) {
    return send(200, {
      link: origin + "/cdn/subtitle.srt", file_name: "subtitle.srt", requests: 3, remaining: 97,
    });
  }
  send(404, {});
}).listen(4000, "127.0.0.1");
