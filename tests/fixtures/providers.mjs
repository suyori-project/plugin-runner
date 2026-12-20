// Generated test credentials live exclusively in the read-only fixture mount.
import { existsSync, readFileSync } from "node:fs";

const read = file => readFileSync(new URL("./samples/" + file, import.meta.url), "utf8");
const sample = file => JSON.parse(read(file));
const tmdb = sample("tmdb-v3.json");
const show = tmdb["tv/{series_id}"];
const series = sample("episodes-241.json");
const anime = new Map(["airing", "finished"].map(name => {
  const { data: { Media } } = sample("anilist-" + name + ".json");
  return [Media.id, Media];
}));
const stamp = "2026-07-03T09:00:00Z";

async function graphql(req, res, send) {
  if (req.method !== "POST") return send(405, {});
  let body = "";
  for await (const chunk of req) body += chunk;
  if (existsSync("/fixture/anilist-limited")) {
    res.setHeader("Retry-After", "35");
    return send(429, { errors: [{ message: "quota exceeded" }] });
  }
  const { query, variables } = JSON.parse(body);
  const fields = query.replace(/\s+/g, " ");
  if (fields.includes("__typename")) return send(200, { data: { __typename: "Query" } });
  if (!fields.includes("type: ANIME")) return send(400, {});
  if (fields.includes("AnimeEpisodes")) {
    if (variables.page !== 1 || variables.perPage !== 50 ||
        !fields.includes("airingSchedule(page: $page, perPage: $perPage)") ||
        !fields.includes("nodes { episode airingAt }") ||
        !fields.includes("streamingEpisodes { title thumbnail }")) return send(400, {});
  } else if (!fields.includes("nextAiringEpisode { episode airingAt }") ||
             !fields.includes("bannerImage")) return send(400, {});
  if (fields.includes("BatchAnimeById")) {
    const media = variables.ids.map(id => anime.get(id));
    return send(200, { data: { Page: { media } } });
  }
  return send(200, { data: { Media: anime.get(variables.id) ?? null } });
}

export async function providers(req, res, origin, secret, send) {
  const { pathname: path, searchParams: q, search } = new URL(req.url, origin);
  const bearer = key => req.headers.authorization === "Bearer " + secret(key);
  const reject = () => send(403, {});
  const queryIs = values => Object.entries(values).every(([k, v]) => q.get(k) === v);
  if (path === "/graphql") return graphql(req, res, send);
  if (path.startsWith("/3/")) {
    if (!queryIs({ api_key: secret("tmdb_key") }) || req.headers.authorization) return reject();
    if (path === "/3/configuration") return send(200, tmdb.configuration);
    if (q.get("language") !== "en-US") return send(400, {});
    if (path === "/3/movie/11") return send(200, tmdb["movie/{movie_id}"]);
    if (path === "/3/tv/1399") return send(200, show);
    if (path === "/3/tv/1399/season/1") return send(200, tmdb["tv/{series_id}/season/{season_number}"]);
    if (path === "/3/tv/1399/season/8") {
      return send(200, { ...show.seasons[1], episodes: [show.last_episode_to_air] });
    }
    if (path === "/3/tv/40000") {
      return send(200, {
        id: 40000, status: "Returning Series", seasons: [{ season_number: 2 }],
        next_episode_to_air: { show_id: 40000, season_number: 2, episode_number: 1, air_date: "2036-02-29" },
      });
    }
  }
  if (path.startsWith("/v4/")) {
    if (path === "/v4/login" && req.method === "POST") {
      let data = "";
      for await (const chunk of req) data += chunk;
      const { apikey, pin } = JSON.parse(data);
      if (apikey !== secret("tvdb_key") || pin !== secret("tvdb_pin")) return reject();
      return send(200, { status: "success", data: { token: secret("tvdb_token") } });
    }
    if (!bearer("tvdb_token")) return reject();
    if (path === "/v4/languages") return send(200, { status: "success", data: [{ id: "eng" }] });
    if (queryIs({ meta: "translations", short: "false" })) {
      if (path === "/v4/series/390647/extended") return send(200, sample("series-18.json"));
      if (path === "/v4/series/400879/extended") return send(200, sample("series-301.json"));
    }
    if (path === "/v4/series/70369/episodes/default" && queryIs({ season: "1" })) {
      const page = q.get("page");
      if (page !== "0" && page !== "1") return send(400, {});
      return send(200, {
        status: "success",
        data: {
          series: { id: series.id, originalLanguage: series.originalLanguage },
          episodes: [series.episodes[Number(page)]],
        },
        links: { next: page === "0" ? "https://example.invalid/next" : null, page_size: 1 },
      });
    }
  }

  if (q.has("access_token")) return reject();
  if (path.startsWith("/simkl/")) {
    if (req.headers["simkl-api-key"] !== secret("simkl_id")) return reject();
    if (path === "/simkl/sync/activities" && !req.headers.authorization) return send(401, {});
    if (!bearer("simkl_access")) return reject();
    if (path === "/simkl/sync/activities") return send(200, sample("activities.json"));
    if (path === "/simkl/sync/all-items/anime") return send(200, sample("anime.json"));
  }
  if (path.startsWith("/trakt/")) {
    if (req.headers["trakt-api-key"] !== secret("trakt_id") || req.headers["trakt-api-version"] !== "2") {
      return reject();
    }
    if (path === "/trakt/genres/shows" && !req.headers.authorization) return send(200, [{ slug: "drama" }]);
    if (!bearer("trakt_access")) return reject();
    if (path === "/trakt/sync/last_activities") {
      return send(200, { all: stamp, movies: { watched_at: stamp }, episodes: { watched_at: stamp },
        shows: { rated_at: "2026-07-02T10:00:00Z" } });
    }
    if (path === "/trakt/sync/watched/shows" && q.get("extended") === "progress") {
      for (const key of ["page", "page-count", "item-count", "limit"]) {
        res.setHeader("x-pagination-" + key, "1");
      }
      return send(200, sample("watched-shows.json"));
    }
    if (["/trakt/sync/watchlist/shows", "/trakt/sync/ratings/shows"].includes(path)) return send(200, []);
  }
  if (path.startsWith("/mal/")) {
    if (req.headers["x-mal-client-id"] !== secret("mal_id")) return reject();
    if (path === "/mal/v2/anime/ranking" && !req.headers.authorization &&
        queryIs({ ranking_type: "all", limit: "1" })) return send(200, { data: [{ node: { id: 51 } }] });
    if (!bearer("mal_access")) return reject();
    const list = sample("list.json");
    if (path === "/mal/v2/users/@me/animelist" && queryIs({ offset: "0", nsfw: "true" })) {
      return send(200, list);
    }
    if (path === "/mal/v2/anime/31646") return send(200, {
      id: 31646, my_list_status: { ...list.data[0].list_status, comments: "fixture", num_times_rewatched: 0 },
    });
  }

  const rest = req.headers["x-api-key"] === secret("prowlarr_key") && !q.has("apikey");
  const xml = kind => !req.headers["x-api-key"] && q.getAll("apikey").length === 1 &&
    q.get("apikey") === secret(kind + "_key");
  const release = (file, kind) => read(file)
    .replaceAll("http://prowlarr.example.invalid:9696", origin + "/gateway")
    .replaceAll("REDACTED", secret(kind + "_key"));
  if (path === "/gateway/api/v1/health" && rest) return send(200, []);
  if (path === "/gateway/api/v1/search" && rest &&
      q.get("query") === "{TvdbId:1234} {Season:1} {Episode:5}" && q.getAll("indexerIds").join() === "1,2") {
    return send(200, JSON.parse(release("prowlarr-v1-search.json", "prowlarr")));
  }
  const protocol = path.startsWith("/gateway/1/") ? "torznab" : "newznab";
  if (["/gateway/1/api", "/gateway/2/api"].includes(path) && xml(protocol)) {
    const mode = q.get("t");
    if (mode !== "caps" && !queryIs({ t: "tvsearch", tvdbid: "1234", season: "1", ep: "5", cat: "5040" })) {
      return reject();
    }
    res.writeHead(200, { "content-type": "application/xml" });
    return res.end(release(protocol + "-" + mode + ".xml", protocol));
  }
  if (["/gateway/1/download", "/gateway/2/download"].includes(path)) {
    const ok = rest && protocol === "torznab" && q.get("link") === "opaquedownloadUrl" ||
      xml(protocol) && q.get("link") === "opaque";
    if (!ok) return reject();
    res.writeHead(302, { location: protocol === "torznab" ? "/release.torrent" : "/release.nzb" });
    return res.end();
  }
  if (path.startsWith("/release.") && !search && !req.headers["x-api-key"] && !req.headers.authorization) {
    if (path === "/release.torrent") return res.end("d4:infod4:name7:exampleee");
    if (path === "/release.nzb") return res.end(
      '<?xml version="1.0"?><nzb xmlns="http://www.newzbin.com/DTD/2003/nzb">' +
      '<file poster="test" date="1764774060" subject="fixture"><groups><group>example.invalid</group>' +
      '</groups><segments><segment bytes="1" number="1">id@example.invalid</segment></segments></file></nzb>'
    );
  }
  send(404, {});
}
