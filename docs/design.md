# Daily Skyscrapers — Design

Draft as of 2026-11-28.

Labels used below:

- **Decided:** fixed by the project brief. Change only with the owner's agreement.
- **Proposed:** this document's recommendation. An issue or PR may change it;
  update this document when it does.
- **Open:** to be decided in the phase named next to it.

## 1. Summary

Daily Skyscrapers serves three Skyscrapers puzzles a day, the same for every
player, and lets players compare times and watch replays.

Everything runs on Cloudflare's free plan. One Rust Worker handles the API and
Bluesky login (through atrium-oauth), D1 stores all data, and the React
frontend is served as the Worker's static assets. A native Rust CLI in GitHub
Actions generates puzzles a few days ahead; the Worker never generates or
solves puzzles. In the browser, the existing skyscrapers player and solver
(WebAssembly) handle play, hints and free play.

## 2. Goals and scope

**Decided**

- Skyscrapers only. Future growth comes from variant rules (special cells,
  non-square boards), not from other puzzle types.
- Three daily puzzles. For a given date and tier, every player gets the same
  puzzle. Difficulty comes mainly from the techniques a puzzle needs:

  | Tier         | Board | Solver difficulty |
  | ------------ | ----- | ----------------- |
  | beginner     | 4×4   | Easy–Medium       |
  | intermediate | 5×5   | Hard              |
  | advanced     | 6×6   | Expert            |

- Free play for 7×7 and 8×8.
- Players can see other players' times.
- Moves are recorded so a solve can be replayed later.
- Anti-cheat is minimal. Some cheating is acceptable; growing the number of
  daily players comes first.
- Not in v1: play-data analysis and variant rules. Move logs are still stored
  from day one, because replays need them and future analysis can reuse them.

**Not in v1** (Proposed): friends and groups, ratings, native apps, and a
second UI language.

## 3. Architecture

```
                 static assets (free, never invoke the Worker)
 Browser ─────────────────────────────────────────────► web/dist
   │  player + solver (wasm), timer, move recording
   │
   │  /api/*, /oauth/*
   ▼
 Worker (Rust, workers-rs) ──► D1: users, oauth_*, daily_puzzles, plays
   │                       ──► Secrets: OAuth private JWK, session key
   └──────────────────────────► Bluesky: authorization server, PLC directory, DoH

 GitHub Actions (daily) ── daily-gen (native Rust) ──► D1: daily_puzzles, 7 days ahead
```

| Part                       | Runs on                          | Responsibility                                                                                 |
| -------------------------- | -------------------------------- | ---------------------------------------------------------------------------------------------- |
| Frontend (`web/`)          | Browser                          | Play UI (`skyscrapers-player`), hints and checks (solver wasm), timer, move recording, replays, free play |
| daily-server (`crates/server`) | Cloudflare Workers           | Sessions, Bluesky login, serving puzzles on or after their date, storing plays, leaderboard and replay API |
| daily-core (`crates/core`) | Inside the Worker; native tests  | Pure logic: cookie signing, day boundary, play validation, streaks                             |
| daily-gen (`crates/gen`)   | GitHub Actions                   | Generating and selecting daily puzzles, emitting SQL                                           |
| D1                         | Cloudflare                       | All persistent data                                                                            |

Routing (Proposed): `wrangler.toml` serves `web/dist` with
`not_found_handling = "single-page-application"` and
`run_worker_first = ["/api/*", "/oauth/*"]`. Every other path is a static
asset. Static asset requests are free, unlimited and never invoke the Worker.

## 4. Identity and sessions

### 4.1 Session cookie (Proposed)

Every visitor gets an anonymous user id (`uid`, 128-bit random) without signing
up. All session state lives in one signed cookie, `ds_session`:

- Payload: `{ "v": 1, "uid": "…", "did": "did:plc:…" | null, "iat": <ms>, "exp": <ms> }`
- Value: `base64url(payload) + "." + base64url(HMAC-SHA256(SESSION_SECRET, base64url(payload)))`
- Attributes: `HttpOnly; Secure; SameSite=Lax; Path=/; Max-Age=34560000`
  (400 days, the maximum browsers allow). The Worker reissues the cookie when it
  is more than 30 days old.

`SameSite=Lax` is required: the cookie must be sent when the authorization
server redirects back to `/oauth/callback`.

Endpoints that need an identity (marked in section 8) verify the HMAC without
a database read, and mint a fresh `uid` when the cookie is missing or invalid.
Public endpoints neither read nor set the cookie, so their responses stay
cacheable. The `users` row is created lazily, on the first play submission or
login, so crawlers and one-off visits cost no D1 writes.

Trade-off: an issued cookie can't be revoked on its own. If that is ever
needed, add `users.session_version` and include it in the payload. To rotate
`SESSION_SECRET`, accept the previous key (`SESSION_SECRET_PREVIOUS`) for a
while.

CSRF: state-changing endpoints are `POST` with JSON bodies, and the Worker
rejects requests whose `Origin` is not the site's origin.

### 4.2 Bluesky login

**Decided:** atrium-oauth, running in the Worker.

**Proposed** details:

- Confidential client: `token_endpoint_auth_method = private_key_jwt` with
  ES256, `client_id = {PUBLIC_URL}/oauth/client-metadata.json`,
  `jwks_uri = {PUBLIC_URL}/oauth/jwks.json`, scope `atproto`.
- The private key is the `OAUTH_PRIVATE_JWK` secret: a P-256 JWK with a `kid`.
  To rotate, publish the new key next to the old one in the JWKS, switch
  signing to it, then remove the old one.
- atrium wiring:
  - `HttpClient` implemented on `worker::Fetch`.
  - Handle resolution with `DohDnsTxtResolver` (Cloudflare DoH) plus HTTPS
    well-known. DID resolution with `CommonDidResolver` (plc.directory).
  - `StateStore` and `SessionStore` backed by D1.
  - workers-rs handles wrapped in `SendWrapper`, because atrium requires
    `Send + Sync` even on wasm32.
- Local development: Bluesky accepts a confidential client only at a public
  https `client_id`. With `OAUTH_CLIENT_MODE=loopback`, `wrangler dev` uses
  atrium's `AtprotoLocalhostClientMetadata`: a public loopback client with no
  keys, redirecting to `http://127.0.0.1:8787/oauth/callback`.

Feasibility (2026-11-27): an experiment built this setup with atrium main and
workers-rs 0.9 without changing atrium. The bundle was 1,699 KiB
uncompressed, 658 KiB gzipped; the limit is 64 MiB uncompressed. One ES256
signature took about 1 ms in wasm on V8. A login step needs two to four
signatures plus key generation, about 3–5 ms of CPU: inside the 10 ms limit,
but only by about a factor of two. Phase 1 measures it on the real platform.
The experiment did not reach a real Bluesky login.

Endpoints:

- `GET /oauth/login?handle=…&returnTo=…`: resolves the handle, sends a pushed
  authorization request and redirects to the authorization server. `handle` is
  optional; without it, login starts at the `https://bsky.social` entryway.
  `returnTo` must be a same-origin path. It travels through atrium's `state`.
- `GET /oauth/callback`: exchanges the code, gets the DID, links it (4.3),
  reissues the cookie and redirects to `returnTo`.
- `POST /oauth/logout`: issues a new anonymous `uid`. The old `uid` stays
  attached to the DID, so logging in again returns to it.

### 4.3 Linking an anonymous user to a DID (Proposed)

- The cookie's user has no DID and the DID is new: attach the DID to this user.
- The DID already belongs to another user (the player logged in on another
  device): switch the cookie to that user. Move the anonymous user's plays to
  it where that user has no play for the same date and tier, and drop the
  rest. The move can wait for Phase 3, when plays exist.
- The cookie's user already has a different DID: treat it as logout plus
  login.
- `users.handle` is refreshed from the DID document at every login.

### 4.4 Bluesky tokens

**Open, Phase 1.** Recommendation: don't keep them.

v1 only needs to know who the player is. atrium's callback writes the session
(DPoP key and tokens) to the `SessionStore`. Deleting that row right after the
callback means the site holds no Bluesky credentials. Keep tokens only when a
feature needs the Bluesky API, such as posting a result, and request the extra
scopes then.

## 5. Daily puzzles

### 5.1 Tiers

**Decided:** tier sizes and difficulty bands (section 2).

**Proposed:** tier settings live in `crates/gen/tiers.toml`: size, allowed
difficulties, and selection filters.

**Open, Phase 2:**

- Whether the advanced tier may include Master puzzles, which need
  assume-and-find-a-contradiction techniques.
- Filters that drop extreme puzzles within a tier, for example on the texture
  and bottleneck metrics in skyscrapers' `docs/logic-solver-analysis.md`. Within
  5×5 Hard, the number of stalls varies from 1 to 8.

### 5.2 Generation (Proposed)

- A scheduled GitHub Actions workflow runs `daily-gen` once a day. It makes
  sure puzzles exist for the next 7 days and never changes existing rows.
- Each seed comes from the OS random number generator. The puzzle is
  `generate(ChaCha20Rng::seed_from_u64(seed), params)`, the same call the
  browser's `generate_puzzle` makes. A stored seed therefore reproduces its
  puzzle in free play with the same generator version.
- Output is SQL (`INSERT OR IGNORE INTO daily_puzzles …`), applied with
  `wrangler d1 execute DB --remote --file …` using a Cloudflare API token from
  GitHub secrets.
- Secrecy: the workflow must not print puzzles, seeds or solutions, and must
  not upload them as artifacts. Puzzles sit in D1 before their date; only the
  API's date check hides them.
- The stored puzzle is canonical. Generator changes never alter past or
  scheduled puzzles. `generator_rev` records the skyscrapers commit that made
  each one.

Why not elsewhere:

- In the Worker: generating a 6×6 Expert puzzle would exceed the 10 ms CPU
  limit.
- In the browser, from a seed the server derives (for example
  `HMAC(secret, date + tier)`): the server could not store or verify the
  puzzle, and every player would pay the generation time.

### 5.3 Day boundary

**Open, Phase 2:** midnight in Japan time or midnight UTC.

One constant in `daily-core` defines the site's day for both the API (what
"today" is) and daily-gen. Japan time suits the first audience; UTC is neutral
for players elsewhere.

### 5.4 Serving (Proposed)

- `GET /api/daily/{date}` returns 404 when `date` is after today.
- The response includes the solution, because `<Player>` needs it for checks
  and for detecting completion. Reading it from the network response is a
  known cheat that the anti-cheat policy accepts.
- A puzzle never changes once it is published, so responses can be cached at
  the edge. Check whether edge caching works on `*.workers.dev`; if it doesn't,
  caching arrives with the custom domain in Phase 5.

## 6. Plays, leaderboard and replays

### 6.1 Recording a play (Proposed)

- The timer starts when the player reveals the puzzle with a Start button and
  stops when the puzzle is complete.
- **Open, Phase 3:** whether the timer pauses while the tab is hidden. The log
  records `hide` and `show` events, so the rule can change later.
- The frontend records every action that reaches the player's reducer, with its
  time, plus events outside the reducer: hint requested, `hide`, `show`. This
  needs new hooks in `skyscrapers-player` (section 10).
- `POST /api/plays` body:
  `{ date, tier, timeMs, hintsUsed, checksUsed, finalBoard, log }`.
- Server checks. They are cheap and intentionally minimal:
  - The puzzle exists and its date is not in the future.
  - `finalBoard` equals the stored solution.
  - `timeMs` is at least a floor per board size.
  - `log` is at most 64 KB.
  - One play per user, date and tier; the first completion wins.
  - `official = 1` only when the play is submitted on the puzzle's date. Later
    plays (archive) are kept but not ranked.
- Possible later addition: the puzzle response carries a signed start token,
  so the server can check `timeMs` against its own clock.

### 6.2 Replay log format (Proposed)

- Versioned JSON: `{ "v": 1, "events": [[dt, code, ...args], ...] }`, where
  `dt` is milliseconds since the previous event.
- Frequent actions (select cell, set value, toggle candidate, clear) use short
  codes. Rare ones, such as `APPLY_HINT`, keep their full `GameAction` JSON.
  The codec lives in `web/src/replay/`, with round-trip tests against
  `GameAction`.
- Estimate: about 10 bytes per event, so a 6×6 solve with a few hundred events
  is roughly 3–8 KB.
- Playback feeds the events through the player's `gameReducer`, which the
  player package must export (section 10).
- The Worker stores the log as opaque text and checks only its size, to save
  CPU.

### 6.3 Leaderboard (Proposed)

- Top N reads the ranking index:
  `SELECT … FROM plays WHERE date = ? AND tier = ? AND official = 1 ORDER BY time_ms LIMIT 50`.
- Public data (top N, the time distribution) and per-player data (my rank) are
  separate endpoints, so the public responses can be cached.
- Rank and percentile come from `COUNT(*)` range queries, which read as many
  rows as they count. That is fine for hundreds of players. At about 1,000
  players per tier, uncached rank checks alone would approach the free plan's
  5M rows read per day. At that point, cache each date and tier's sorted
  times for about a minute and compute ranks in the Worker by binary search.
- **Open, Phase 4:**
  - How times with hints or checks appear: marked, listed separately, or
    excluded.
  - Whether the beginner tier shows times, or only completion and streaks.
  - Display names: Bluesky handle, nickname, or anonymous.
  - When other players' replays become visible: after you solve the puzzle,
    or the next day.

### 6.4 Streaks (Proposed)

A streak counts consecutive days with at least one daily puzzle (any tier)
completed on its own date. It is computed from the player's recent plays with a
bounded `LIMIT`; there is no separate table.

## 7. Data model (D1)

Proposed initial migration:

```sql
-- One row per player, anonymous or linked to Bluesky.
CREATE TABLE users (
  id           TEXT PRIMARY KEY,          -- uid from the session cookie
  did          TEXT UNIQUE,               -- Bluesky DID; NULL while anonymous
  handle       TEXT,                      -- last known handle, refreshed at login
  display_name TEXT,                      -- optional nickname (Open, Phase 4)
  created_at   INTEGER NOT NULL,          -- epoch ms
  updated_at   INTEGER NOT NULL
);

-- atrium StateStore: authorization state that lives a few minutes.
CREATE TABLE oauth_states (
  key        TEXT PRIMARY KEY,
  data       TEXT NOT NULL,               -- JSON of atrium InternalStateData
  expires_at INTEGER NOT NULL
);

-- atrium SessionStore. May stay empty (section 4.4).
CREATE TABLE oauth_sessions (
  did        TEXT PRIMARY KEY,
  data       TEXT NOT NULL,               -- JSON of atrium Session (DPoP key and tokens)
  updated_at INTEGER NOT NULL
);

CREATE TABLE daily_puzzles (
  date          TEXT NOT NULL,            -- YYYY-MM-DD in the site's day
  tier          TEXT NOT NULL CHECK (tier IN ('beginner', 'intermediate', 'advanced')),
  n             INTEGER NOT NULL,
  difficulty    TEXT NOT NULL,            -- solver rating: easy | medium | hard | expert | master
  seed          TEXT NOT NULL,            -- u64 as decimal text (does not fit SQLite's i64)
  puzzle        TEXT NOT NULL,            -- JSON, same shape as generate_puzzle's `puzzle`
  solution      TEXT NOT NULL,            -- JSON, same shape as generate_puzzle's `solution`
  generator_rev TEXT NOT NULL,            -- sugyan/skyscrapers commit
  created_at    INTEGER NOT NULL,
  PRIMARY KEY (date, tier)
);

CREATE TABLE plays (
  id          TEXT PRIMARY KEY,
  user_id     TEXT NOT NULL REFERENCES users (id),
  date        TEXT NOT NULL,
  tier        TEXT NOT NULL,
  time_ms     INTEGER NOT NULL,
  hints_used  INTEGER NOT NULL DEFAULT 0,
  checks_used INTEGER NOT NULL DEFAULT 0,
  official    INTEGER NOT NULL,           -- 1 = submitted on the puzzle's date (ranked)
  created_at  INTEGER NOT NULL,
  UNIQUE (user_id, date, tier),           -- also serves history and streak queries
  FOREIGN KEY (date, tier) REFERENCES daily_puzzles (date, tier)
);
CREATE INDEX plays_ranking ON plays (date, tier, official, time_ms);

-- Replay logs, kept apart so ranking queries never touch them.
CREATE TABLE play_logs (
  play_id TEXT PRIMARY KEY REFERENCES plays (id),
  log     TEXT NOT NULL                   -- section 6.2
);
```

Puzzle JSON uses the same shape as the `PuzzleResult` that skyscrapers'
`generate_puzzle` returns, so the frontend can reuse `convertPuzzleResult`
from `skyscrapers-player`.

## 8. HTTP API (Proposed)

| Method and path                      | Cookie   | Purpose                                         | Phase |
| ------------------------------------ | -------- | ----------------------------------------------- | ----- |
| `GET /api/health`                    | –        | Liveness check                                  | 0     |
| `GET /oauth/client-metadata.json`    | –        | OAuth client metadata                           | 1     |
| `GET /oauth/jwks.json`               | –        | Public keys for `private_key_jwt`               | 1     |
| `GET /oauth/login`                   | –        | Start login                                     | 1     |
| `GET /oauth/callback`                | yes      | Finish login and link the DID                   | 1     |
| `POST /oauth/logout`                 | yes      | Switch to a new anonymous identity              | 1     |
| `GET /api/me`                        | yes      | `{ uid, did, handle, displayName }`             | 1     |
| `GET /api/daily`                     | –        | Today's date and three puzzles                  | 2     |
| `GET /api/daily/{date}`              | –        | A past date's puzzles; 404 for future dates     | 2     |
| `POST /api/plays`                    | yes      | Submit a completed play                         | 3     |
| `GET /api/me/plays`                  | yes      | My history and streak                           | 3     |
| `GET /api/me/daily/{date}`           | yes      | My result for each tier on that date            | 3     |
| `GET /api/leaderboard/{date}/{tier}` | –        | Top N and the time distribution                 | 4     |
| `GET /api/me/rank/{date}/{tier}`     | yes      | My rank and percentile                          | 4     |
| `GET /api/plays/{id}/replay`         | depends  | Replay log; visibility rule is Open (6.3)       | 4     |

## 9. Configuration (Proposed)

| Name                      | Kind              | Purpose                                                        |
| ------------------------- | ----------------- | -------------------------------------------------------------- |
| `PUBLIC_URL`              | var               | Site origin, used for `client_id` and redirects                |
| `OAUTH_CLIENT_MODE`       | var               | `confidential` when deployed, `loopback` for `wrangler dev`    |
| `OAUTH_PRIVATE_JWK`       | secret            | ES256 private key as a JWK with `kid`                          |
| `SESSION_SECRET`          | secret            | HMAC key for `ds_session`                                      |
| `SESSION_SECRET_PREVIOUS` | secret (optional) | Previous key, accepted during rotation                         |
| `DB`                      | D1 binding        | The database                                                   |
| `ASSETS`                  | assets binding    | `web/dist`                                                     |
| `CLOUDFLARE_API_TOKEN`, `CLOUDFLARE_ACCOUNT_ID` | GitHub secrets | Deploys, migrations and daily-gen                 |

## 10. Upstream changes

| Repository        | Change                                                                                                                                                                 | Needed by |
| ----------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------- |
| sugyan/skyscrapers | `<Player>` hooks: observe every action that reaches the reducer, with a timestamp (including `FILL_ALL_CANDIDATES`, which the hint flow dispatches internally), hint requests, and completion | Phase 3   |
| sugyan/skyscrapers | Export `gameReducer` and `createInitialState`, or add a read-only replay mode to `<Player>`                                                                           | Phase 4   |
| sugyan/skyscrapers | `decodePuzzle` accepts only n = 5–9. Needed only if share URLs or storage use the compact encoding for 4×4                                                             | Phase 5   |
| sugyan/skyscrapers | Optional: publish the generator WebAssembly the way `player-dist` publishes the player. Until then, CI builds it with `wasm-pack` from the pinned commit             | Phase 0–2 |
| atrium-rs/atrium   | On wasm32, drop the `Send + Sync` bounds on `OAuthClient`'s type parameters, so `SendWrapper` is unnecessary                                                          | Any time  |
| atrium-rs/atrium   | Document that `getrandom`'s `js` feature is needed when `default-client` is off                                                                                       | Any time  |
| atrium-rs/atrium   | Consider a crate with a Workers `HttpClient` and D1 stores, extracted from this repository                                                                            | After Phase 1 |

## 11. Platform limits and budget

Free-plan limits, with estimates for 1,000 daily players who each solve three
puzzles:

| Resource         | Free limit               | Estimate                                                                    |
| ---------------- | ------------------------ | --------------------------------------------------------------------------- |
| Worker requests  | 100,000 per day          | About 15,000 (around 15 API calls per player; static assets are free)       |
| Worker CPU       | 10 ms per request        | Under 1 ms for typical calls; 3–5 ms per login step (to measure in Phase 1)  |
| D1 rows written  | 100,000 per day          | About 20,000 (each play writes about six rows: the play, its index entries and its log) |
| D1 rows read     | 5,000,000 per day        | Depends on rank queries; see 6.3                                            |
| D1 storage       | 5 GB                     | Replay logs of 3–8 KB: roughly 10–25 MB per day                             |

Workers Paid ($5 a month) raises all of these. It is the first fallback if the
free plan stops being enough.

## 12. Phases

Each phase ends with a deploy to `*.workers.dev` and a check on the live site.
Login comes first because it is the least certain part. Daily puzzles work
with anonymous ids, so phases 1 and 2 can swap if login gets stuck.

| Phase                       | Done when                                                                                          | Decide first                               |
| --------------------------- | -------------------------------------------------------------------------------------------------- | ------------------------------------------ |
| 0. Foundation               | The current web app (free play) is served by the Worker, `/api/health` responds, and a push to `main` deploys | —                              |
| 1. Login                    | The owner logs in with Bluesky on the deployed site, and login CPU time stays under 10 ms           | Token retention (4.4)                      |
| 2. Daily puzzles            | Every device gets the same three puzzles on the same day, and tomorrow's can't be fetched           | Day boundary (5.3), tier filters (5.1)     |
| 3. Records                  | Plays and move logs are saved; history and streak show correctly over several days                 | Log codec (6.2), hidden-tab rule (6.1)     |
| 4. Leaderboard and replays  | Another account's play appears in the leaderboard and its replay plays back                        | Open items in 6.3                          |
| 5. Launch prep              | Share text, archive, solution walkthrough and custom domain are in place, so the site can be shared | Domain name                               |

Phase 0 checklist:

- Cargo workspace with `crates/core`, `crates/server` and `crates/gen`.
  `default-members` leaves out `crates/server`.
- `wrangler.toml` with assets, the D1 binding and the build command, plus a
  root `package.json` that pins wrangler.
- `web/` app that renders `<PuzzleApp>` with a `WasmEngine`, as
  skyscrapers-web does.
- `scripts/build-engine-wasm.sh`: builds the generator WebAssembly with
  `wasm-pack` from the skyscrapers `rev` pinned in the workspace `Cargo.toml`,
  so daily-gen and the browser always use the same generator and solver. CI
  and local development both use it.
- An empty first migration.
- CI for the native Rust checks, wasm32 clippy and the frontend checks.
- Deploy workflow: on `main`, run `wrangler d1 migrations apply --remote`, then
  `wrangler deploy`.

Work that runs alongside the phases: the upstream changes in section 10.

## 13. Open questions

| Question                                                         | Decide in |
| ---------------------------------------------------------------- | --------- |
| Keep or discard Bluesky tokens (4.4)                             | Phase 1   |
| Merge rules when an anonymous player logs in on a second device (4.3) | Phase 1–3 |
| Day boundary: Japan time or UTC (5.3)                            | Phase 2   |
| Whether the advanced tier may include Master (5.1)               | Phase 2   |
| Tier filters for extreme puzzles (5.1)                           | Phase 2   |
| Whether the timer pauses on hidden tabs (6.1)                    | Phase 3   |
| How hint and check use shows on the leaderboard (6.3)            | Phase 4   |
| Whether the beginner tier shows times (6.3)                      | Phase 4   |
| Display names (6.3)                                              | Phase 4   |
| When other players' replays become visible (6.3)                 | Phase 4   |
| Domain name                                                      | Phase 5   |

## 14. Alternatives considered

- **Fly.io** (native Rust and tokio, from $2.19 a month): atrium works
  unchanged there. It is the fallback if Workers doesn't work out.
- **Workers KV for sessions and OAuth state:** the free plan allows only
  1,000 writes a day.
- **Generating daily puzzles in the Worker, or in the browser from a
  server-derived seed:** see 5.2.
- **A sessions table instead of a signed cookie:** costs a D1 read on every
  request, and nothing in v1 needs server-side revocation.
- **A public OAuth client:** it would need no key management, but a backend
  should be a confidential client, and this project wants to exercise atrium's
  keyset support.

## 15. References

- Cloudflare Workers limits: https://developers.cloudflare.com/workers/platform/limits/
- Cloudflare Workers pricing: https://developers.cloudflare.com/workers/platform/pricing/
- Static assets configuration: https://developers.cloudflare.com/workers/static-assets/binding/
- Static assets billing: https://developers.cloudflare.com/workers/static-assets/billing-and-limitations/
- D1 pricing: https://developers.cloudflare.com/d1/platform/pricing/
- D1 indexes and rows read: https://developers.cloudflare.com/d1/best-practices/use-indexes/
- KV pricing: https://developers.cloudflare.com/kv/platform/pricing/
- atrium: https://github.com/atrium-rs/atrium
- skyscrapers: https://github.com/sugyan/skyscrapers
