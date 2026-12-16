# Development

## Prerequisites

- **Rust** 1.94 or newer, installed with [rustup](https://rustup.rs), plus the `rustfmt` and
  `clippy` components.
- **Node.js** 24 with npm, for the PWA in `web/`.
- **ffmpeg** (optional). The analysis job uses it to decode Opus, DSD, WavPack, APE and
  Musepack, and `cargo xtask fixtures --ffmpeg ffmpeg` uses it to encode the AAC gapless
  fixture. Without it, those files get an analysis error and the rest works.
- **sqlx-cli** (only if you change SQL): `cargo install sqlx-cli --no-default-features --features sqlite`.
- **cargo-deny** (optional, CI runs it): `cargo install cargo-deny`.
- **cargo-about** (optional, CI and releases run it):
  `cargo install cargo-about --locked --features cli`.

## Layout

```
crates/
  auxiox-core       IDs, artist-credit splitting, quality labels, events, version
  auxiox-db         SQLite: migrations and every query (sqlx, compile-time checked)
  auxiox-scanner    discovery, tag reading, audio fingerprints, album grouping, watcher, analysis
  auxiox-metadata   clients for MusicBrainz, Cover Art Archive, Discogs, AcoustID, Wikidata,
                    Wikipedia, Commons, Last.fm, ListenBrainz: rate limits, retries, HTTP cache
  auxiox-credits    role taxonomy, MusicBrainz/Discogs/tag credit parsing, the merge (CR-007/008)
  auxiox-match      candidate scoring and file-to-track alignment
  auxiox-enrich     the metadata pipeline: match, ingest, enrich, review decisions, worker
  auxiox-stream     byte ranges and validators for /api/v1/stream (transcoding comes in M3)
  auxiox-api        axum routes under /api/v1, auth, OpenAPI document, embedded PWA
  auxiox-server     the `auxiox` binary: config, job runtime, self-updater, CLI
  auxiox-fixtures   generated test audio (FLAC, WAV, MP3, Opus, DSF, DFF), the fixture library,
                    and the fixture world: fake metadata sources that know the fixtures
xtask/              fixtures, synthetic library, scan benchmark
web/                SvelteKit PWA (Svelte 5), built to web/build and embedded in the binary
scripts/            API client generation, sqlx metadata, e2e, updater test, release
docs/               decisions (ADRs), spikes, external APIs, guides
```

## Run it locally

```sh
cargo xtask fixtures                      # writes a small test library to fixtures/library
cp auxiox.example.toml auxiox.toml        # auxiox.toml is ignored by git
# in auxiox.toml: [library] paths = ["fixtures/library"]
# and [server] data_dir = "auxiox-data"   (also ignored by git)
# Relative paths are relative to the folder of the configuration file.
cargo run -p auxiox-server                # http://127.0.0.1:8420
```

The first visit asks you to create the administrator account.

To work on the PWA with hot reload, keep the server running and start Vite:

```sh
cd web
npm install
npm run dev                               # http://localhost:5173
```

Vite proxies `/api` (including the WebSocket) and `/metrics` to `http://127.0.0.1:8420`.
Set `AUXIOX_DEV_SERVER` to point it at another server.

A server binary embeds whatever is in `web/build` when it is compiled. Run `npm run build`
before `cargo build --release` to ship the current UI. Without a build, the server serves a
short page that says so, and the API still works.

Other useful commands:

```sh
cargo run -p auxiox-server -- --help
cargo run -p auxiox-server -- reset-password admin   # asks for a new password
AUXIOX_LOG=debug cargo run -p auxiox-server          # or AUXIOX_LOG=auxiox_scanner=trace
AUXIOX_LOG_FORMAT=json cargo run -p auxiox-server
```

Debug builds never update themselves (see [updates.md](updates.md)).

## Checks

These are the commands CI runs (`.github/workflows/ci.yml`):

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test --workspace --locked
cargo deny check
cargo about generate --locked --fail -m crates/auxiox-server/Cargo.toml about.hbs -o /dev/null

cd web
npm ci
npm run lint          # prettier + eslint
npm run check         # svelte-check (types)
npm test              # vitest
npm run build

scripts/gen-api.sh && git diff --exit-code web/src/lib/api   # API client up to date
scripts/e2e.sh                                               # browser tests
```

### Browser tests

`scripts/e2e.sh` builds the PWA and the release server and generates the fixture library. It
then starts a server on port 18421 with an empty data folder and the fixture world as its
metadata sources (see below), waits for the first scan and the metadata run, and runs
Playwright in desktop Chrome and a Pixel 7 profile. The first time, run
`npx playwright install chromium` in `web/`. `SHOTS=/some/folder scripts/e2e.sh` also saves
screenshots.

### Updater test

`scripts/test-update.sh` runs the full self-update path against a local fake of the GitHub
API: it installs on launch, then installs from the admin API. It needs Python 3. See
[updates.md](updates.md#testing-the-updater).

### Scan performance

```sh
cargo xtask synth --tracks 50000          # ~200 MB of near-silent FLAC in target/synthetic-library
cargo xtask bench-scan                    # first scan and no-change rescan against the §5 targets
```

On an M-series Mac, the first scan of 50k tracks takes about 42 s (target ≤ 300 s), and a
no-change rescan takes 0.3 s (target ≤ 30 s).

## Database and queries

Migrations live in `crates/auxiox-db/migrations` and run when the server starts. Before a
pending migration runs, the existing database is copied to
`auxiox-schema-<N>.backup.db`. Never edit a migration that has been released; add a new one.

Queries use sqlx's compile-time checked macros. Builds check them against the committed
`.sqlx/` metadata (`SQLX_OFFLINE=true` in `.cargo/config.toml`), so no database is needed to
build. After changing a query or adding a migration:

```sh
scripts/sqlx-prepare.sh                   # rebuilds .sqlx/ from a scratch database
```

Commit the `.sqlx/` changes together with the query.

## API and the PWA client

The OpenAPI document is generated from the route annotations (utoipa). The PWA's TypeScript
types are generated from it:

```sh
scripts/gen-api.sh                        # writes web/src/lib/api/openapi.json and schema.d.ts
```

Run it after changing a route or a DTO, and commit the result. CI fails when they are out of
date. `cargo run -p auxiox-server -- openapi` prints the document.

## Fixtures

`cargo xtask fixtures` writes the §13.2 fixture library (see
[fixtures/README.md](../fixtures/README.md)). The scanner's integration test
(`crates/auxiox-scanner/tests/fixture_library.rs`) generates its own copy in a temporary
folder. Spec §0 rule 5: every metadata bug that gets fixed also gets a fixture.

## Metadata without the internet

Tests never call MusicBrainz, Discogs or the other sources. `auxiox_fixtures::world` is an
in-process fake of all of them that answers for the fixture library (rate-limit pacing is
off), including the awkward cases: an untagged rip with two candidate editions, three
editions of one album, a Discogs-only release, credits with track ranges and unknown roles.

- `crates/auxiox-enrich/tests/fixture_world.rs` runs the whole pipeline over the fixture
  library and compares each album with a golden file in `crates/auxiox-enrich/tests/golden/`.
  After an intended change, `AUXIOX_UPDATE_GOLDEN=1 cargo test -p auxiox-enrich` rewrites
  them; read the diff before committing it.
- `crates/auxiox-api/tests/api.rs` does the same through the HTTP router: album and person
  pages, play all, the review queue, overrides, and streaming with byte ranges.
- To click through the UI with matched data, build the server with the fake sources and turn
  them on:

  ```sh
  AUXIOX_FIXTURE_WORLD=1 cargo run -p auxiox-server --features fixture-world
  ```

  The feature is never part of a release build. Without the variable, a build that has it
  still uses the real sources.

## Licences

Auxiox is 0BSD. A new dependency must have a licence on the allow list in `deny.toml`
(`about.toml` repeats it). `cargo deny check` enforces this, and CI also checks that
`cargo-about` finds the licence text of every crate. `scripts/third-party-licenses.sh`
builds the `THIRD-PARTY-LICENSES.txt` that ships with each release. The web part comes from
`web/third-party-licenses.ts`, a Vite plugin that lists the npm packages in the client
bundle.

## Releasing

See [updates.md](updates.md). In short: `scripts/release.sh patch`, then push to `main`.

## Decisions and spikes

- `docs/decisions/NNNN-title.md`: why the code departs from the spec, or makes a choice the
  spec leaves open. Write one instead of weakening a requirement silently (spec §0 rule 4).
- `docs/spikes/<name>.md`: findings of the prototypes the spec marks as SPIKE (M3 onwards).
- `docs/external-apis.md`: every external endpoint and limit, checked against the provider's
  documentation, with the date.
