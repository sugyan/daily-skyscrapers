# Daily Skyscrapers

A daily logic puzzle site. Every day brings new puzzles that can be solved by
pure logic. Everyone gets the same puzzles, so after solving you can compare
your time with other players and watch replays of how they solved them.
Skyscrapers comes first, with three puzzles a day; other genres may follow.

> **Status:** not launched yet, and "Daily Skyscrapers" is a working title. The
> site is being built in phases, following [`docs/design.md`](docs/design.md),
> which also marks what is decided and what is still open. This README
> describes the planned first version.

## Skyscrapers

Fill an N×N grid with skyscrapers of height 1 to N, so that each row and each
column contains every height exactly once. A clue outside the grid tells how
many skyscrapers are visible from that side, looking along the row or column:
a taller skyscraper hides every shorter one behind it.

## What the site offers

- **Three daily Skyscrapers puzzles,** the same for every player on a given
  day:

  | Tier         | Board | Difficulty  |
  | ------------ | ----- | ----------- |
  | Beginner     | 4×4   | Easy–Medium |
  | Intermediate | 5×5   | Hard        |
  | Advanced     | 6×6   | Expert      |

  Difficulty is set mainly by the solving techniques a puzzle needs.
- **Leaderboards** for each day's puzzles.
- **Replays:** moves on the daily puzzles are recorded, so a solve can be
  played back later.
- **Free play** on 7×7 and 8×8 Skyscrapers boards.
- **Bluesky login** to keep your records across devices. Playing doesn't
  require an account.

Anti-cheat is kept deliberately light: getting more people to play every day
matters more than a perfectly fair leaderboard.

## Built on

The Skyscrapers engine comes from
[sugyan/skyscrapers](https://github.com/sugyan/skyscrapers): a generator that
turns any seed into a puzzle, a logic solver that rates each puzzle by the
techniques it needs, and the React player. Fresh seeds mean Skyscrapers puzzles
never run out, and the solver means every daily Skyscrapers puzzle has a
solution path that can be explained step by step.

The site runs on Cloudflare's free plan: one Rust Worker
([workers-rs](https://github.com/cloudflare/workers-rs)) for the API and
Bluesky login through [atrium](https://github.com/atrium-rs/atrium), D1 for
storage, and a Vite + React frontend served as static assets. Daily puzzles are
generated ahead of time in GitHub Actions.

## Documentation

- [`docs/design.md`](docs/design.md): architecture, data model, HTTP API and
  the phase plan.
- [`AGENTS.md`](AGENTS.md): repository layout, commands and conventions for
  contributors, human or agent.

## License

MIT. See [LICENSE](LICENSE).
