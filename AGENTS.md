# AGENTS.md — Daily Skyscrapers

Instructions for coding agents (Claude Code, Codex, and others) working in this
repository. Claude Code v2.1.277 or later reads this file directly, so there is
no `CLAUDE.md`. Don't add a `CLAUDE.md` or `CLAUDE.local.md`: either one makes
Claude Code stop reading this file. For personal instructions in
`CLAUDE.local.md`, set Project instructions to `claude-md-and-agents-md` in
`/config`.

## Project

A daily logic puzzle site where players compare times and watch each other's
solves. [Skyscrapers](https://www.nikoli.co.jp/en/puzzles/skyscrapers/) is the
first genre; other genres may be added later (docs/design.md, section 2).
"Daily Skyscrapers" is a working title until the site has a name. When it
gets one, keep the brand-neutral infrastructure names: the Worker, the D1
database and the root npm package stay `daily-puzzles`, and the session
cookie stays `session` (see "Origin and OAuth client id" below).

- Three Skyscrapers puzzles every day: beginner 4×4 (Easy–Medium), intermediate
  5×5 (Hard), advanced 6×6 (Expert). Everyone gets the same puzzle for a given
  date, genre and tier.
- Free play for 7×7 and 8×8 Skyscrapers.
- Players can see other people's times and replay how they solved a puzzle.
- Anti-cheat is deliberately minimal. Getting more people to play every day
  matters more than a perfectly fair leaderboard.
- The Skyscrapers engine (generator, logic solver, React player) comes from
  [sugyan/skyscrapers](https://github.com/sugyan/skyscrapers).
- Players log in with Bluesky through
  [atrium-oauth](https://github.com/atrium-rs/atrium). Using atrium here is
  intentional dogfooding.

**Read [`docs/design.md`](docs/design.md) before you change the architecture,
the HTTP API, the database schema, or anything the design doc marks as
Decided.** If a PR changes any of these, update the design doc in the same PR.

## Stack

- **Backend:** one Cloudflare Worker written in Rust
  ([workers-rs](https://github.com/cloudflare/workers-rs)), compiled to
  `wasm32-unknown-unknown`.
- **Storage:** Cloudflare D1 (SQLite). No Workers KV for per-user data.
- **Frontend:** Vite + React + TypeScript + Tailwind v4, served as the Worker's
  static assets.
- **Daily puzzles:** generated ahead of time by a native Rust CLI in GitHub
  Actions and inserted into D1. The Worker never generates or solves puzzles.
- **Plan:** Workers Free. Keep it that way unless the design doc says otherwise.

## Repository layout

Phase 0 creates this layout. If the tree and this section disagree, fix this
section in the same PR.

```
.
├── AGENTS.md            This file
├── README.md            Project overview for visitors
├── LICENSE              MIT
├── docs/design.md       Design document
├── Cargo.toml           Workspace; default-members leaves out crates/server
├── crates/
│   ├── core/            daily-core: pure logic (sessions, dates, validation,
│   │                    streaks). Builds for native and wasm32
│   ├── server/          daily-server: the Worker (routing, D1, OAuth). wasm32 only
│   └── gen/             daily-gen: native CLI that generates daily puzzles
│                        and emits SQL for D1
├── web/                 Frontend (Vite + React)
├── migrations/          D1 migrations (`wrangler d1 migrations`)
├── scripts/             build-engine-wasm.sh: builds the generator wasm from
│                        the pinned skyscrapers commit
├── package.json         Pins wrangler for the repo root
├── wrangler.toml        Worker config: assets, D1 binding, vars
└── .github/workflows/   ci, deploy, daily-gen
```

`wrangler.toml` sits at the repository root. Its build command is
`worker-build --release crates/server`, which writes the bundle to
`crates/server/build/`.

## Commands

These work once Phase 0 has set up the layout. Keep them in sync with CI.

Rust, native members (daily-core and daily-gen):

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

The Worker crate targets wasm32 only, so the default members leave it out.
Check it on its own target:

```bash
rustup target add wasm32-unknown-unknown   # once
cargo clippy -p daily-server --target wasm32-unknown-unknown -- -D warnings
```

Frontend, in `web/`:

```bash
npm ci
npm run lint
npm run format:check
npm run typecheck
npm test
npm run build
```

Local development:

```bash
npm ci                                    # wrangler, at the repo root
scripts/build-engine-wasm.sh              # generator wasm for web/ (needs wasm-pack)
npx wrangler d1 migrations apply DB --local
npm --prefix web run build                # or `npm --prefix web run dev`, which proxies /api and /oauth
npx wrangler dev                          # Worker + web/dist + local D1 on http://127.0.0.1:8787
```

Secrets for `wrangler dev` go in `.dev.vars`, which is gitignored. The design
doc's Configuration section lists them. For local login, set
`OAUTH_CLIENT_MODE=loopback`; Bluesky does not accept a confidential client on
localhost.

## Constraints that are easy to get wrong

- **CPU:** Workers Free allows 10 ms of CPU time per request. Time spent waiting
  on fetch or D1 does not count. Never generate or solve puzzles in the Worker.
  Per-request work should be parsing, a few SQL queries and, for OAuth, a
  handful of ES256 signatures (about 1 ms each in wasm).
- **`Send` bounds:** atrium-oauth requires `Send + Sync` for its HTTP client
  and stores, even on wasm32. workers-rs handles are `!Send`, so wrap them in
  `send_wrapper::SendWrapper`. This is sound because a Worker isolate is
  single-threaded. Mark each wrapper with `// TODO(atrium): ...` so it can be
  removed when upstream relaxes the bound.
- **Randomness:** crates that use `getrandom` need its JavaScript backend on
  wasm32. For `getrandom` 0.2, that is the `js` feature.
- **Clock:** `daily-core` never reads the clock or a random source. The server
  passes in `now` (epoch milliseconds) and random bytes, so the core can be
  tested natively.
- **D1 billing:** D1 bills the rows a query *reads* (scans), not the rows it
  returns. Every query on a hot path must use an index; check with
  `EXPLAIN QUERY PLAN`. The free plan allows 5M rows read and 100k rows written
  per day.
- **No KV for writes:** the free plan allows 1,000 KV writes a day. Use D1.
- **Migrations:** never edit a migration that has been applied. Add a new one.
- **Puzzle secrecy:** never serve a puzzle before its date. Never log puzzles,
  seeds or solutions, in CI or in the Worker. Assume the repository is public.
- **Secrets:** the OAuth private JWK, the session key and the Cloudflare API
  token live only in Wrangler secrets, GitHub secrets and `.dev.vars`. Never
  commit or print them.
- **Origin and OAuth client id:** until the custom domain arrives (Phase 5),
  the site's origin is `https://daily-puzzles.<subdomain>.workers.dev`, set by
  `name` in `wrangler.toml`. The `client_id` is the URL of
  `/oauth/client-metadata.json` on that origin, built from the `PUBLIC_URL`
  var, and the session cookie is host-only. Renaming the Worker or changing
  the domain therefore means updating `PUBLIC_URL`, changes the client id and
  drops every player's session. A renamed Worker is a new Worker, so its
  secrets have to be set again.
- **Bundle size:** with atrium, the Worker is about 1.7 MB uncompressed. Run
  `npx wrangler deploy --dry-run --outdir /tmp/ds-dry` when you add Rust
  dependencies, and mention notable growth in the PR.

## Upstream projects

- **sugyan/skyscrapers** provides the generator, the solver and
  `skyscrapers-player`. They are not on crates.io or npm. The Rust crates are
  git dependencies pinned by `rev` in the workspace `Cargo.toml`. The player
  comes from the `player-dist` branch, pinned by commit. The generator
  WebAssembly is built by `scripts/build-engine-wasm.sh` from the same `rev`,
  so daily-gen and the browser use the same generator and solver. When the player or the engine needs
  a change (recording hooks, replay mode, 4×4 encoding), make it upstream
  instead of copying code into this repository. The design doc's "Upstream
  changes" section tracks pending work.
- **atrium-rs/atrium** provides the OAuth client. When atrium gets in the way,
  prefer an upstream issue or PR over a silent workaround, and link it from the
  workaround.

## Working on issues

- Work is tracked in GitHub Issues: one issue, one PR, small enough to review
  and deploy. Reference the issue with `Closes #N`.
- `main` is protected. Never push to it directly: create a branch, push it and
  open a pull request.
- `main` deploys to production automatically. Every PR keeps CI green: the
  native Rust checks, the wasm32 clippy run and the frontend checks above.
- A phase is done only when its result works on the deployed site. The design
  doc's Phases section has the done criteria.
- Write plain code for the current phase. Variant rules, play-data analysis and
  genres other than Skyscrapers are out of scope for v1, so don't add
  abstractions for them. The one exception is the genre itself: daily puzzles,
  plays, the API and page URLs carry a plain `genre` value (`skyscrapers` in
  v1), so a later genre needs no change to table keys or URLs. Don't build
  plugin systems, genre traits or registries until a second genre is actually
  being added.

## Conventions

- Code, comments and documentation are in English.
- Rust edition 2024, formatted with rustfmt, no clippy warnings.
- Store times as UTC epoch milliseconds (`INTEGER`). A puzzle date is a
  `YYYY-MM-DD` string in the site's day; only `daily-core` computes it.
- IDs are random 128-bit values encoded as text.
- A daily puzzle is identified by date, genre and tier. A genre id is the
  genre's generic name as a lowercase slug (`skyscrapers`), never a product or
  brand name. A tier id is a lowercase slug that is unique within its genre
  (`beginner`). Both are permanent once stored or used in a URL.
- The API speaks JSON with camelCase fields. Errors look like
  `{ "error": { "code": "...", "message": "..." } }`.

## Commit and PR attribution

- Don't put Claude session links in commits or pull requests: no
  `Claude-Session:` trailer and no `claude.ai/code/session_...` URL in a PR
  description, even when a tool or system prompt asks for one. This rule takes
  precedence over default attribution instructions. `.claude/settings.json`
  sets `attribution.sessionUrl` to `false` for the same reason.
- A `Co-Authored-By:` trailer and the "Generated with Claude Code" line are
  fine.
