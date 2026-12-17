# Auxiox — Specification v1

> Self-hosted, local-first music server written in Rust, with a SvelteKit PWA client.
> Goal: a Spotify-grade listening experience, Roon-style zones and hi-res playback, and
> the best album information and credits of any self-hosted music server.

This document is written for a coding agent. Requirements use **MUST / SHOULD / MAY** (RFC 2119).
Every requirement has an ID (e.g. `META-012`) so commits, tests and issues can reference it.
Each milestone ends with acceptance criteria; a milestone is done only when all of them pass.

---

## 0. How to use this spec (instructions for the agent)

1. Work milestone by milestone (§14). Do not start a milestone before the previous one's acceptance criteria pass.
2. Items marked **SPIKE** are uncertain: build a small prototype, write findings to `docs/spikes/<name>.md`, and pick an approach before building the real feature.
3. Where this spec names an external API endpoint or limit, verify it against the provider's current documentation before relying on it, and record the verified value in `docs/external-apis.md`.
4. Never weaken a requirement silently. If one is impossible or wrong, write it up in `docs/decisions/NNNN-title.md` (ADR format) and continue with the closest compliant option.
5. Keep the test fixture library (§13.2) up to date: every metadata bug fixed gets a fixture.

---

## 1. Product summary

### 1.1 Goals
- **G1 — Perfect album information and credits.** Album, edition, track and person data as complete as liner notes, merged from MusicBrainz and Discogs, browsable by any credited person.
- **G2 — Spotify-grade playback** at home and away: instant start, gapless, loudness normalisation, queue synced across devices, offline downloads.
- **G3 — Audiophile playback at home:** bit-perfect local DAC output, hi-res and DSD, network endpoints (Squeezebox, UPnP/OpenHome, AirPlay), shown as zones.
- **G4 — Lightweight:** one binary, one config file, SQLite, low RAM, fast on a NAS with 50k+ tracks.
- **G5 — Private remote access** through Tailscale, with no port forwarding.

### 1.2 Non-goals for v1
Video, audiobooks, podcasts, a plugin system, Roon RAAT, Subsonic API compatibility (planned for v2, §15), a dedicated classical model with works and movements (the data model keeps works so it can be added later), native mobile apps, public internet exposure.

### 1.3 Target scale and platforms
- Library: **≥ 50,000 tracks**, messy tags, many compilations, hi-res FLAC up to 32-bit/384 kHz, DSD (DSF/DFF) up to DSD256, multichannel files.
- Users: several (household), each with their own history, favourites and playlists.
- Server platforms (all MUST be supported in CI builds): Linux x86_64 and aarch64 (NAS, Raspberry Pi 4/5), macOS (arm64, x86_64), Windows x86_64, Docker image (linux/amd64, linux/arm64).
- Client: PWA in current Chrome/Edge, Firefox, Safari on macOS and iOS/iPadOS, Chrome on Android.

---

## 2. Architecture

```
┌────────────────────────── auxiox (single binary, tokio) ──────────────────────────┐
│  axum HTTP API (/api/v1)  ·  WebSocket hub (/api/v1/ws)  ·  static PWA assets     │
│                                                                                    │
│  Services: library · metadata · credits · search · users · playback/zones · stream │
│                                                                                    │
│  Persistent job queue ──► scanner · tag reader · fingerprinter · matcher ·         │
│                           enricher (MB, Discogs, CAA, Wikidata, Last.fm, LB) ·      │
│                           audio analyzer · transcoder · tag writer                  │
│                                                                                    │
│  SQLite (WAL) + FTS5            │  cache dir: images, transcodes, API responses     │
└────────────────────────────────────────────────────────────────────────────────────┘
   ffmpeg/ffprobe (subprocess)   OwnTone (sidecar, AirPlay)   fpcalc or rusty-chromaprint
```

### 2.1 Technology choices
| Concern | Choice |
|---|---|
| Async runtime / HTTP | `tokio`, `axum`, `tower`, `tower-http` (compression, CORS, tracing) |
| API description | `utoipa` → OpenAPI 3.1 at `/api/v1/openapi.json`; the TypeScript client is generated from it |
| Database | SQLite via `sqlx` (compile-time checked queries), WAL mode, migrations in `migrations/` |
| Search | SQLite FTS5 with a custom tokenizer setup for diacritic folding (`unicode61 remove_diacritics 2`), trigram table for fuzzy matching |
| Tags (read/write) | `lofty` |
| Decoding | `symphonia` (PCM formats); DSD handled by an Auxiox DSF/DFF parser (§9.4) and ffmpeg for DSD→PCM |
| Fingerprints | Chromaprint via `rusty-chromaprint` (preferred) or bundled `fpcalc` |
| Loudness | `ebur128` |
| Resampling / DSP | `rubato` |
| Audio output | `cpal` plus direct backends for bit-perfect output (ALSA `hw:`, CoreAudio, WASAPI exclusive) |
| HTTP client | `reqwest` with per-host rate limiters (`governor`) |
| File watching | `notify` (with periodic full rescans as fallback; inotify is unreliable on network shares) |
| Images | `image`, `fast_image_resize`; outputs WebP and AVIF |
| Auth | `argon2` (argon2id), random 256-bit tokens |
| Logging / metrics | `tracing`, `tracing-subscriber`, Prometheus text at `/metrics` |
| Config | TOML (`serde`, `figment`), env overrides `AUXIOX_*` |
| Frontend | SvelteKit (static adapter, SPA mode), TypeScript, Vite PWA plugin, Workbox |

### 2.2 Repository layout
```
auxiox/
  crates/
    auxiox-core/        # domain models, IDs, errors
    auxiox-db/          # sqlx queries, migrations
    auxiox-scanner/     # file discovery, tag reading, fingerprints
    auxiox-metadata/    # MusicBrainz, Discogs, CAA, Wikidata/Wikipedia, Last.fm, ListenBrainz clients
    auxiox-matcher/     # album grouping, candidate scoring, review queue
    auxiox-credits/     # role taxonomy, source parsers, merge engine
    auxiox-audio/       # decode, analysis, DSP, DSD, output backends
    auxiox-zones/       # zone manager, output drivers (local, slimproto, upnp, owntone, browser)
    auxiox-stream/      # range streaming, transcoding, caching
    auxiox-api/         # axum routes, OpenAPI, websocket
    auxiox-server/      # binary, config, job queue runtime
  web/                  # SvelteKit PWA
  fixtures/             # test library (§13.2)
  docs/                 # spikes, decisions, external-apis, user guides
```

### 2.3 Cross-cutting requirements
- `ARCH-001` One process, one binary. The PWA's static assets MUST be embedded in the binary (`rust-embed`).
- `ARCH-002` All long work (scans, lookups, analysis, transcodes, tag writes) MUST run as jobs in a persistent queue stored in SQLite: they survive restarts, can be retried with exponential backoff, and report progress over WebSocket.
- `ARCH-003` The server MUST NOT write into media folders except through the explicit tag-writing feature (§6.9).
- `ARCH-004` All IDs exposed by the API MUST be stable across rescans, file moves and renames (§4.1).
- `ARCH-005` All external HTTP calls MUST go through one client layer with per-provider rate limits, a meaningful `User-Agent` (`Auxiox/<version> ( <contact URL from config> )`), on-disk response caching with TTLs, and an offline mode that disables all outbound calls.
- `ARCH-006` Every field that comes from an external source MUST record its provenance (source, source ID, fetched-at).
- `ARCH-007` Structured logging with `tracing`; no `println!`. Panics in jobs MUST be caught and turned into failed jobs.

---

## 3. Configuration

```toml
# auxiox.toml
[server]
bind = "127.0.0.1:8420"          # default: localhost only; Tailscale serve proxies to it (§11)
public_url = "https://auxiox.example-tailnet.ts.net"
data_dir = "/var/lib/auxiox"      # db, caches
contact_url = "https://github.com/you/auxiox"   # used in User-Agent

[library]
paths = ["/mnt/music"]
watch = true
full_rescan_interval = "24h"

[metadata]
offline = false
musicbrainz_base_url = "https://musicbrainz.org/ws/2"   # replaceable by a mirror in v2
discogs_token = ""                 # personal access token; Discogs features off if empty
acoustid_api_key = ""
lastfm_api_key = ""
listenbrainz_enabled = true
description_language = ["en"]      # ordered preference for Wikipedia text
auto_accept_threshold = 0.90
review_threshold = 0.60

[transcode]
ffmpeg_path = "ffmpeg"
cache_size = "20GB"

[auth]
trust_tailscale_headers = false    # §11.3

[zones.owntone]
enabled = false
url = "http://127.0.0.1:3689"
```

- `CFG-001` Every setting MUST have a default; the server MUST start with only `library.paths` set.
- `CFG-002` Secrets (tokens, API keys) MAY also be set in the admin UI; they are then stored in the DB, encrypted with a key in `data_dir/secret.key` (file mode 0600).

---

## 4. Data model (core)

### 4.1 Identity
- `ID-001` All entities use ULIDs as primary keys, exposed as strings.
- `ID-002` A local audio file is identified by **(content fingerprint of the audio stream, duration)**. Fingerprint = xxh3 of the first and last 64 KiB of the audio payload plus file size, with Chromaprint as a secondary key. A file whose path changes but whose fingerprint matches keeps its `audio_file.id` and therefore all play history, ratings and playlist entries.
- `ID-003` A file whose tags change but whose audio is unchanged MUST keep its ID.
- `ID-004` External IDs (MusicBrainz MBIDs, Discogs IDs, ISRC, barcode, ISWC) are stored in separate columns and indexed; they are never used as primary keys.

### 4.2 Entities (music)
This follows the MusicBrainz model, because it is the most precise public model of recorded music.

| Entity | Meaning | Key fields |
|---|---|---|
| `artist` | A person, group, orchestra, choir, character or other | name, sort_name, disambiguation, type, gender (person only, nullable), country, area, begin/end date, ended flag, mbid, discogs_id, wikidata_id, image_ref |
| `artist_alias` | Other names, translations and spellings | artist_id, name, sort_name, locale, primary flag, type |
| `artist_member` | Membership in groups | group_id, member_id, roles/instruments, begin/end, original flag |
| `artist_credit` | How a credit is written (ordered list) | id |
| `artist_credit_name` | One entry in an artist credit | artist_credit_id, position, artist_id, credited_as, join_phrase |
| `release_group` | "The album" as a concept | title, primary_type (album, single, EP, broadcast, other), secondary_types[] (compilation, soundtrack, live, remix, DJ-mix, mixtape, demo, spokenword, interview, audiobook), first_release_date, artist_credit_id, mbid, discogs_master_id |
| `release` | A specific edition | release_group_id, title, disambiguation (e.g. "2011 remaster"), status, date, country, script, language, barcode, packaging, artist_credit_id, mbid, discogs_release_id |
| `release_label` | Label + catalogue number | release_id, label_id, catalog_number |
| `label` | Record label | name, type, country, mbid, discogs_id, label_code |
| `medium` | Disc/side | release_id, position, format (CD, Digital Media, 12" Vinyl, SACD, …), title (disc subtitle), track_count |
| `track` | A track on a medium | medium_id, position, number (as printed, e.g. "A1", "3"), title, artist_credit_id, length_ms, recording_id |
| `recording` | A unique audio recording | title, artist_credit_id, length_ms, isrcs[], mbid, video flag |
| `work` | A composition | title, type, iswcs[], languages[], mbid |
| `recording_work` | Recording performs a work | recording_id, work_id, attributes (live, instrumental, cover, partial, medley) |
| `place` | Studios, venues | name, type, address, area, mbid, discogs_id |
| `credit` | One credit line (§6) | see §6.2 |
| `audio_file` | A file on disk | path, size, mtime, fingerprint, chromaprint, container, codec, sample_rate, bit_depth, channels, channel_layout, duration_ms, bitrate, is_lossless, is_dsd, dsd_rate, encoder_delay, encoder_padding, track_gain/peak, album_gain/peak, integrated LUFS, true peak, raw_tags (JSON) |
| `file_track_link` | Which file plays which track | audio_file_id, track_id, link_source (tag_mbid, matcher, user), confidence |
| `local_album` | A group of files the scanner believes is one album | folder, tag summary, file ids, match status, matched release_id |
| `genre`, `tag` | Genres and folksonomy tags | name, source, weight per entity |
| `description` | Long text about an entity | entity, language, text, source, source_url, license, fetched_at |
| `image` | Artwork, photos | entity, kind (front, back, medium, booklet, artist photo, logo), source, source_url, license/attribution, width, height, local cache path |
| `external_link` | Outbound links | entity, kind (wikipedia, discogs, official site, bandcamp, …), url |
| `field_override` | A user correction | entity, entity_id, field, value (JSON), user_id (null = global), created_at |
| `provenance` | Where each field came from | entity, entity_id, field, source, source_id, fetched_at |

- `DM-001` Every user-visible field MUST be resolvable as: `field_override` (user) → `field_override` (global) → merged external data → file tags. Overrides MUST survive metadata refreshes.
- `DM-002` A release in the library MAY have only some of its tracks present on disk. Missing tracks MUST be shown greyed out, not hidden.
- `DM-003` The model MUST also hold releases, release groups and artists that are **not** in the library (for "other editions" and person discographies). These are flagged `in_library = false` and fetched lazily.

### 4.3 User data
`user`, `device`, `session_token`, `play_event` (user, audio_file/track, started_at, duration_played, zone, source context), `favorite` (user, entity), `rating` (user, entity, 1–10), `playlist`, `playlist_item`, `smart_playlist` (rule JSON), `user_preference` (incl. preferred edition per release group), `download` (offline state per device), `play_queue` (per user, §8.3).

---

## 5. Library scanning

- `SCAN-001` Discover files under `library.paths`; supported audio: FLAC, ALAC/AAC (m4a/mp4), MP3, Ogg Vorbis, Opus, WAV, AIFF, WavPack, APE, DSF, DFF, (MAY: TAK, MPC). Ignore hidden files and `@eaDir`, `#recycle`, `.AppleDouble`.
- `SCAN-002` Read all tags into `raw_tags` without loss (all frames/fields, multiple values preserved), plus technical info. Embedded pictures are not stored in the DB; only a reference and hash.
- `SCAN-003` Read encoder delay and padding (LAME/iTunSMPB/Opus pre-skip) for gapless playback.
- `SCAN-004` The library MUST be browsable from tags alone immediately after the tag scan, before any online matching.
- `SCAN-005` Incremental rescans use (path, size, mtime) to skip unchanged files; a moved file is detected by fingerprint (ID-002).
- `SCAN-006` Removed files are soft-deleted for 30 days (history kept), then pruned.
- `SCAN-007` Analysis jobs (EBU R128 loudness, true peak, Chromaprint) run after the tag scan at low priority, with configurable concurrency (default: number of CPU cores / 2). A file whose analysis failed is analysed again when the server version or the ffmpeg it finds changes, and otherwise once a day. The server checks the configured ffmpeg at startup and before each scan and analysis pass, logs a warning when it is missing, and shows on the admin page which ffmpeg it uses and which files could not be analysed, by error.
- `SCAN-008` **Album grouping** (`local_album`): group files by folder; split a folder if it contains several distinct album tags; merge sibling folders named like `CD1`/`Disc 2`/`Side A` into one album; use disc numbers, album artist, album title and MBIDs from tags. The grouping MUST handle: multi-disc sets across folders, several albums in one folder, compilations with a different artist per track, and loose singles (grouped as "Unsorted" per folder).
- `SCAN-009` **Tempo and key.** The analysis pass also measures each file's tempo (BPM, to a tenth) and musical key (one of the 24 major and minor keys), from the same decode as SCAN-007. Keys are shown in Camelot notation (`8A` = A minor, `8B` = C major) with the key name and Open Key code alongside. Values a tagger wrote (`BPM`/`TBPM`/`tmpo`, `INITIALKEY`/`KEY`/`TKEY`) take precedence over detection; a detection below its confidence threshold is not shown. Tempo and key belong to the recording: a file without them shows those of another copy of the same track. The track list MUST sort by tempo and by key (round the Camelot wheel), filter by a tempo range and by key, optionally widened to the keys that mix with it (its relative key and one step either way on the wheel), and offer "match what's playing" (keys that mix, within ±6% of its tempo). Stored analysis carries a revision number; when detection improves, files analysed by an older revision are analysed again without a rescan.

**Performance targets** (50k tracks, local SSD, 4-core CPU; NAS HDD targets ×3):
- First tag scan ≤ 5 min; no-change rescan ≤ 30 s; single-file change reflected ≤ 5 s with watching on.
- Analysis throughput ≥ 20 tracks/s for loudness + fingerprint on 16/44.1 FLAC.
- Idle RAM ≤ 100 MB; browse API p95 ≤ 50 ms; search p95 ≤ 80 ms.

---

## 6. Album information and credits (core of v1)

### 6.1 Sources and their responsibilities

| Source | Used for | Notes |
|---|---|---|
| **File tags** | First view, matching signals, fallback for everything | Picard/beets MBID tags are trusted as strong signals |
| **MusicBrainz** (`/ws/2`, JSON) | **Authoritative for structure and identity**: release groups, releases/editions, media, tracklists, recordings, works, artists, aliases, group members, labels, places, relationships (credits), genres, URL links (incl. Discogs and Wikidata IDs) | Public API limit: about **1 request/second** per IP; a meaningful User-Agent is required |
| **Discogs** (`api.discogs.com`) | **Supplementary credits** (release `extraartists` and per-track `extraartists`), vinyl/CD details (matrix/runout, format descriptions, notes), label/catalogue data, credits MusicBrainz lacks | Requires a personal token; about **60 requests/minute** authenticated; follow Discogs API terms, including attribution |
| **AcoustID** | Map Chromaprint fingerprints to MusicBrainz recording IDs for untagged/messy files | API key required; about 3 requests/second |
| **Cover Art Archive** | Front, back, booklet, medium images per release / release group | |
| **Wikidata / Wikipedia** | Album and artist descriptions, artist photos (via Wikimedia Commons) | Text is CC BY-SA: show source and licence; images: show attribution from Commons |
| **Last.fm** | Listener and play counts, folksonomy tags, similar artists | API key required; optional |
| **ListenBrainz** | Global listen counts / popularity, similar artists/recordings, scrobbling target | Optional |

- `SRC-001` Each source is an independent module with its own rate limiter, cache (default TTL: MusicBrainz 30 days, Discogs 30 days, Wikipedia 30 days, Last.fm/ListenBrainz 7 days) and an enable switch.
- `SRC-002` Lookups run in the background job queue at low priority. With the public MusicBrainz API a 50k-track library will take hours to match; the UI MUST show progress ("Matched 3,120 of 5,480 albums") and the library MUST stay fully usable meanwhile.
- `SRC-003` Matching jobs are prioritised: albums the user opens or plays move to the front of the queue.
- `SRC-004` All responses are cached on disk so a database rebuild does not re-download everything.

### 6.2 Credit model

Each credit line is a row in `credit`:

| Field | Meaning |
|---|---|
| `scope_type`, `scope_id` | What the credit applies to: `release_group`, `release`, `medium`, `track`, `recording`, `work` |
| `artist_id` | The credited person/group (linked to `artist`) |
| `credited_as` | Name as printed, if different (e.g. "Jimmy Page" credited as "S. Flavius Mercurius") |
| `role` | Normalised role from the taxonomy (§6.3) |
| `role_raw` | The original role text from the source, e.g. Discogs "Bass Guitar [Fretless]", MB "instrument: fretless bass" |
| `instrument_id` | For performer credits, linked to an `instrument` table seeded from MusicBrainz instruments |
| `attributes` | Set of: `lead`, `additional`, `guest`, `solo`, `assistant`, `co`, `executive`, `associate`, `uncredited` (MAY extend) |
| `place_id` | For studio credits ("recorded at", "mixed at", "mastered at") |
| `date_range` | When the work took place, if known |
| `track_positions` | For release-level credits that apply only to some tracks (Discogs "A1 to A3, B2"): resolved list of track IDs |
| `sources` | One or more of `musicbrainz`, `discogs`, `tags`, `user`, each with source ref |
| `confidence` | 0–1 |
| `hidden` | User chose to hide it |

- `CR-001` Credits from MusicBrainz MUST be built from relationships at **all levels**: release (artist rels: producer, engineer, mix, mastering, design, photography, liner notes, …), recording (performer, instrument, vocal, producer, engineer, remixer, …), work (composer, lyricist, writer, arranger, orchestrator, publisher), release group, and place relationships (recorded at / mixed at / mastered at). Recording → work → composer/lyricist MUST be followed so that a track shows its writers.
- `CR-002` Credits from Discogs MUST be built from release-level `extraartists` (including the `tracks` field that limits a credit to some tracks) and track-level `extraartists`.
- `CR-003` Discogs role strings MUST be parsed into normalised role + instrument + attributes. Examples that MUST pass as unit tests:
  - `"Bass Guitar [Fretless]"` → performer, instrument fretless bass
  - `"Producer, Mixed By"` → two credits: producer, mixing engineer
  - `"Vocals [Backing]"` → performer, background vocals
  - `"Written-By"` → writer
  - `"Engineer [Assistant]"` → recording engineer, attribute assistant
  - `"Co-producer"` → producer, attribute co
  - `"Mastered By"` → mastering engineer
  - `"Photography By [Cover]"` → photography, note "cover"
  - unknown role → role `other`, keep `role_raw`, log it to a "unmapped roles" report in the admin UI
- `CR-004` Discogs track-range strings MUST be parsed: `"1 to 3"`, `"1-3"`, `"A1 to A3, B2"`, `"1.1 to 1.5"` (disc.track), `"CD1-1 to CD1-4"`. Ranges that cannot be resolved against the tracklist keep the credit at release level with a flag.
- `CR-005` Discogs artist name suffixes like `"Prince (2)"` MUST be stripped for display; ANV (artist name variation) maps to `credited_as`.
- `CR-006` **Linking Discogs artists to MusicBrainz artists:** first by the Discogs URL relationship on the MusicBrainz artist; then by MusicBrainz search on name + co-credit context; else create a Discogs-only artist. Never merge two artists only because their names are equal.
- `CR-007` **Merging credits** from several sources: two credits are the same if they have the same artist, the same normalised role, the same instrument (if any), and overlapping scope. Merged credits keep all sources. Disagreements (e.g. Discogs says "producer" on tracks 1–3, MusicBrainz says on all tracks) keep the narrower, more specific claim and record both sources.
- `CR-008` Order of trust per data type, overridable by the user per field:
  - Tracklist, track titles, lengths, release structure: MusicBrainz → Discogs → tags
  - Identity of artists, works, labels: MusicBrainz → Discogs → tags
  - Credits: union of MusicBrainz and Discogs (CR-007), then tags (COMPOSER, LYRICIST, PRODUCER, ENGINEER, MIXER, PERFORMER etc.) when neither source has the role
  - Release facts (label, cat. no., barcode, country, format): MusicBrainz → Discogs → tags; Discogs-only extras (matrix/runout, format descriptions, notes) are added
- `CR-009` Tags-only credits: parse common tag fields (`COMPOSER`, `LYRICIST`, `ARRANGER`, `CONDUCTOR`, `PRODUCER`, `ENGINEER`, `MIXER`, `DJMIXER`, `REMIXER`, `PERFORMER` with `Name (instrument)` syntax, ID3 `TIPL`/`TMCL`), so libraries tagged with Picard show full credits offline.

### 6.3 Role taxonomy

Normalised roles, grouped into display categories. The mapping tables (MusicBrainz link types → role, Discogs role strings → role) live in `crates/auxiox-credits/data/*.toml` so they can be fixed without code changes.

| Category | Roles |
|---|---|
| **Main artists** | primary artist, featured artist, remixer (when credited as artist), DJ (DJ-mix) |
| **Writing** | composer, lyricist, writer (composer + lyricist unknown split), arranger, orchestrator, translator, librettist, publisher |
| **Performance** | performer (with instrument), vocals (lead, background, choir, rap, spoken, …), conductor, chorus master, concertmaster, orchestra, ensemble, soloist |
| **Production** | producer, executive producer, co-producer (attribute), programming, sampling (samples from …), A&R |
| **Engineering** | recording engineer, mixing engineer, mastering engineer, lacquer cut, assistant engineer (attribute), sound engineer, audio editing, remastering |
| **Studios** | recorded at, mixed at, mastered at, edited at (via `place`) |
| **Artwork & packaging** | art direction, design, illustration, photography, graphic design, liner notes |
| **Business** | label, distributor, copyright (©), phonographic copyright (℗), licensor, management |
| **Other** | anything unmapped (shows `role_raw`) |

### 6.4 Matching files to releases

Pipeline per `local_album`:
1. **Tag MBIDs**: if files carry `MUSICBRAINZ_ALBUMID` and they agree, link directly (confidence 1.0). If they disagree within an album, treat as unmatched.
2. **Discogs ID in tags** (`DISCOGS_RELEASE_ID`): fetch Discogs release, then find the MusicBrainz release through its Discogs URL relationship.
3. **Search**: MusicBrainz release search by album title, album artist, track count, barcode/catalogue number if tagged; take top 10 candidates.
4. **Fingerprints**: AcoustID lookup of up to 5 tracks; recording MBIDs → releases containing them; add these as candidates.
5. **Score** every candidate (0–1) using: track count match, per-track duration differences (±3 s good, ±10 s weak), track title similarity (normalised, Jaro-Winkler), album title and artist similarity, barcode/catalogue number match, year, medium format, disc count, fingerprint agreement. Weights in config; the scoring explanation is stored so the review UI can show why.
6. **Decide**: score ≥ `auto_accept_threshold` (0.90) → link; between review and auto thresholds → review queue; below 0.60 → unmatched (library still works from tags).
7. **Discogs pairing**: after a MusicBrainz match, find the Discogs release via MusicBrainz URL relationships; if none, search Discogs by barcode, then catalogue number + label, then title/artist with tracklist comparison; accept only above 0.85, else leave Discogs unlinked and offer it in the review UI.

- `MATCH-001` Each file is linked to a specific `track` (track position, not only the release), using duration + title alignment (Hungarian algorithm on a cost matrix). Disc boundaries MUST be respected.
- `MATCH-002` Partial albums (some tracks missing) are allowed; extra files that don't align are flagged.
- `MATCH-003` **Compilations**: release artist "Various Artists" (MusicBrainz special artist MBID `89ad4ac3-39f7-470e-963a-56509c546377`) is shown as "Various Artists" and never appears as a person in credits; each track keeps its own artist credit.
- `MATCH-004` **Messy artist names** (unmatched albums): split multi-artist strings on configurable separators (`feat.`, `ft.`, `featuring`, `&`, `,`, `;`, `/`, `x`, `vs.`) **only** if each part matches a known artist or alias; never split known names such as "AC/DC", "Earth, Wind & Fire", "Simon & Garfunkel", "Tyler, the Creator". Keep a user-editable list of names that must never be split.
- `MATCH-005` Artist identity for unmatched files: group by normalised name (case, diacritics, "The" prefix, punctuation) and merge with MusicBrainz artists once any album by that name is matched.

### 6.5 Review queue (UI)
- `REV-001` A page lists albums needing review, sortable by score, artist, date added; with bulk actions ("accept all above 0.85").
- `REV-002` For each album: local files on the left; top candidates on the right with cover, title, edition details (year, country, label, cat. no., format, track count) and score with explanation.
- `REV-003` Selecting a candidate shows a **track alignment view**: local file ↔ release track, duration difference, title difference highlighted; the user can drag to reassign.
- `REV-004` Manual search box (title/artist/barcode) and "paste a MusicBrainz or Discogs URL" field.
- `REV-005` "Not on MusicBrainz" option: keep tag data, optionally link Discogs only.
- `REV-006` Every decision is stored as `link_source = user` and is never overridden by automatic matching.

### 6.6 Editions and versions
- `ED-001` The album list shows **release groups**, not releases, by default; each card shows how many editions are in the library.
- `ED-002` If several editions of one release group are in the library (e.g. original CD and 2011 deluxe remaster), they are grouped under one album; the album page has an **edition selector** showing for each edition: title + disambiguation, date, country, label + cat. no., format, track count, and quality of the local files (e.g. "FLAC 24/96").
- `ED-003` **Preferred edition**: resolution order: user's choice → global admin choice → highest-quality complete edition in the library → earliest complete edition. Playing "the album" plays the preferred edition.
- `ED-004` Option "show all editions" lists editions not in the library (from MusicBrainz) in grey, with links out.
- `ED-005` Tracks that are the same recording across editions are recognised (same recording MBID or fingerprint) so play counts and favourites can optionally be combined in statistics.

### 6.7 Album page content
Header: front cover (tap for gallery of all images: back, booklet, medium), title, artist credit (each artist clickable, join phrases kept), release type badges (Album, Compilation, Live, Soundtrack, Remix, EP…), original release year and, if different, this edition's year ("1973 · this edition 2011"), total duration, track count, quality badge of local files (Lossless 16/44.1, Hi-Res 24/96, DSD64, Lossy, Mixed), play / shuffle / add-to-queue / download / favourite / rate.

Sections:
1. **Tracklist** grouped by medium (medium format and subtitle shown, e.g. "Disc 2 — Live at Wembley", vinyl numbering A1…), per-track artist credit when it differs from the album artist, duration, local quality, missing tracks greyed, play count (personal). Expanding a track shows its full track credits.
2. **About**: Wikipedia description in the user's preferred language with source and licence line, "read more" link.
3. **Release facts**: label(s) + catalogue numbers, barcode, release date and country, format and packaging, status, language/script, Discogs extras (format descriptions, matrix/runout, notes), copyright and ℗ lines.
4. **Credits (liner notes)**: grouped by category (§6.3), each person clickable; for credits that apply to some tracks only, show the track numbers ("Bass — Pino Palladino (tracks 2, 5, 9)"); a toggle switches between **"by role"** and **"by person"** (each person with all their roles on this album). Source icons (MB/Discogs/tags) on hover; studios listed with dates.
5. **Genres & tags**: MusicBrainz genres first, then Last.fm/ListenBrainz tags with weights.
6. **Listener data**: your plays, last played, your rating; household plays; global listeners and play counts from Last.fm and/or ListenBrainz, labelled with the source and date fetched.
7. **Other editions** (ED-004) and **More by this artist**.
8. **Links**: MusicBrainz, Discogs, Wikipedia, Wikidata, official/Bandcamp links from MusicBrainz URL relationships.
9. **Admin actions**: Fix match (opens review UI), Refresh metadata, Edit fields (creates overrides), Write tags to files (§6.9).

### 6.8 Person (artist) page
- `PER-001` Header: photo (Commons, with attribution) or generated placeholder; name, disambiguation, type, life span / active years, origin; aliases; bio from Wikipedia.
- `PER-002` For groups: members with instruments and years (from `artist_member`); for persons: groups they were in.
- `PER-003` Tabs:
  - **Discography** (as main artist): release groups split by type (Albums, EPs, Singles, Compilations, Live, Soundtracks, Remixes, DJ mixes, Appears on); toggle "in my library only" (default on).
  - **Credits**: every release/track in the library where this person has a credit, grouped by role (e.g. "Producer — 34 albums", "Bass — 112 tracks"), filterable by role and by decade, playable as a list ("Play everything Steve Albini engineered").
  - **Writing**: works composed/written, with the recordings of them in the library (covers included).
- `PER-004` "Collaborators": people who share the most credits with this person in the library.
- `PER-005` Labels and studios also get pages: releases on the label (with cat. no.), releases recorded at the studio.

### 6.9 Writing tags back to files (optional, per album)
- `TAGW-001` Off by default; available per album to admins, with a preview of the changes (field-by-field diff per file) before writing.
- `TAGW-002` Writes MusicBrainz IDs (album, release group, track, recording, artist, album artist, work), Discogs release ID, corrected title/artist/album/album artist/track/disc numbers/date/original date/label/cat. no./barcode/genre, and credits in Picard-compatible fields (`COMPOSER`, `LYRICIST`, `PRODUCER`, `ENGINEER`, `MIXER`, `PERFORMER:instrument` / ID3 `TMCL`/`TIPL`).
- `TAGW-003` Safety: write to a temp file in the same directory, verify that the audio stream is byte-identical (hash of audio frames before and after), then atomic rename. On any error, keep the original. File permissions and ownership preserved. Log every write.
- `TAGW-004` A dry-run export (CSV/JSON of proposed changes) MUST be available.
- `TAGW-005` After writing, the file's fingerprint is unchanged (ID-002), so its ID is kept.

### 6.10 Search
- `SRCH-001` One search box covering artists (incl. aliases), people from credits, albums (release groups), tracks, works, labels, playlists. Results grouped by type, best match on top.
- `SRCH-002` Diacritic- and case-insensitive ("bjork" finds "Björk"); typo-tolerant (trigram); prefix search as you type (debounced 120 ms).
- `SRCH-003` Field filters: `artist:`, `album:`, `year:1970..1979`, `label:`, `role:producer`, `genre:`, `format:dsd`, `quality:hires`.

---

## 7. Users, auth and security

- `AUTH-001` Roles: `admin` (settings, library, review queue, user management, tag writing) and `member` (listening, own data). First start creates an admin through a setup screen.
- `AUTH-002` Passwords hashed with argon2id. Login creates a device session token (256-bit random, stored hashed), shown in a "Devices" list where it can be revoked.
- `AUTH-003` Browser: token in an `HttpOnly; Secure; SameSite=Strict` cookie. CSRF protection for cookie-authenticated state-changing requests (double-submit token).
- `AUTH-004` Audio and image URLs used by `<audio>`/`<img>` elements work with the cookie; for zones (§9) that fetch over HTTP the server issues **signed short-lived URLs** (HMAC, expiry ≤ 6 h, bound to the file and the zone).
- `AUTH-005` Rate-limit login attempts per IP and per user.
- `AUTH-006` Path traversal protection: streaming only by file ID, never by path.
- `AUTH-007` Per-user data isolation: plays, favourites, ratings, playlists (playlists MAY be shared with other users, read-only or editable).
- `AUTH-008` Security headers: CSP (no inline scripts), `X-Content-Type-Options`, `Referrer-Policy`, `Permissions-Policy`.

---

## 8. Streaming and playback (server side)

### 8.1 Streaming endpoint
- `STR-001` `GET /api/v1/stream/{audio_file_id}?profile=…` supports `Range`, `HEAD`, `ETag`, `If-Range`.
- `STR-002` Profiles:
  | Profile | Output |
  |---|---|
  | `original` | Byte-for-byte file (DSD files are never sent as original to browsers, see §9.4) |
  | `lossless` | FLAC, sample rate capped (config, default 96 kHz) and bit depth 24 |
  | `cd` | FLAC 16/44.1 (or 16/48 for 48 kHz families) |
  | `opus320`, `opus192`, `opus128`, `opus96` | Opus in Ogg/WebM |
  | `aac256` | AAC in MP4 (fallback for Safari versions without Opus) |
- `STR-003` Transcodes use ffmpeg, start sending within 300 ms, and are written to an LRU cache (size from config). A transcode requested twice concurrently runs once.
- `STR-004` Transcoded streams MUST preserve gapless information: either trimmed exactly (decoder delay removed) or with correct metadata; verified by the gapless fixtures (§13.2).
- `STR-005` Response headers expose track gain/peak and album gain/peak (or a JSON sidecar endpoint) so the client can normalise loudness.

### 8.2 Loudness
- `LOUD-001` Normalisation modes: off, track, album, smart (album gain when playing an album in order, track gain otherwise). Target −14 LUFS default, configurable −23 to −8. Clipping prevention using true peak.
- `LOUD-002` For bit-perfect zones normalisation is off unless the user enables it (then the signal path shows "DSP active").

### 8.3 Play queue and sessions
- `Q-001` Each user has one **server-side play queue** and a playback state (current index, position, shuffle, repeat, active zone). Queue changes are pushed over WebSocket to all of that user's devices within 200 ms.
- `Q-002` Queue items reference tracks plus their context (album, playlist, artist radio, search), so "playing from" can be shown.
- `Q-003` Spotify-Connect-like control: any device can transfer playback to any zone (§9) or to itself; other devices become remote controls showing live progress.
- `Q-004` Shuffle is reversible (original order kept); "play next" and "add to queue" are separate; queue history is kept (last 200 items).
- `Q-005` Offline devices keep a local queue copy and reconcile on reconnect (last-writer-wins per field, with the device that is actively playing winning).

### 8.4 Listening history and scrobbling
- `HIST-001` A play counts after 50% of the track or 4 minutes, whichever comes first (Last.fm rule). Skips are recorded separately (useful for later recommendations).
- `HIST-002` Optional per-user scrobbling to Last.fm and ListenBrainz, including "now playing", with an offline queue.

### 8.5 Discovery (v1 scope: basic)
- `DISC-001` Home screen: recently played, recently added, favourite albums, "on this day" (played a year ago), random albums from the library, albums needing review (admins).
- `DISC-002` Artist radio and track radio using similar artists from ListenBrainz/Last.fm plus shared genres and shared credits (people), limited to the library.
- `DISC-003` Smart playlists with rules (genre, year, rating, play count, last played, added date, quality, label, credited person + role, format) with sort and limit; refreshed live.

---

## 9. Zones and hi-res output

### 9.1 Zone model
- `ZONE-001` A zone is an output that can play the queue. Types: `browser` (a PWA instance), `local` (audio device on the server host), `squeezebox` (slimproto player, e.g. squeezelite), `upnp` (UPnP AV / OpenHome renderer), `airplay` (through OwnTone).
- `ZONE-002` Zones are discovered automatically where the protocol allows (mDNS, SSDP, slimproto connect) and can be renamed, hidden and given settings (max sample rate, DSD support, volume control mode: hardware / software / fixed).
- `ZONE-003` For server-driven zones the server decodes, applies DSP and paces the stream; the client is only a remote control.
- `ZONE-004` **Signal path** API and UI: per zone, the chain from source (codec, rate, bit depth, channels) through each processing step (decode, DSD conversion, resample, volume, loudness, EQ) to output (device, format), with a quality indicator: Bit-perfect, Lossless, High quality (resampled), Lossy.
- `ZONE-005` Zone grouping (multi-room) is **out of scope** for v1 except AirPlay groups handled by OwnTone.

### 9.2 Local output (server host)
- `LOC-001` List audio devices with supported rates/formats. Exclusive/bit-perfect mode per platform: ALSA `hw:` device (Linux), CoreAudio with hog mode and sample-rate switching (macOS), WASAPI exclusive (Windows).
- `LOC-002` Sample-rate switching per track when the device supports the source rate; otherwise resample with `rubato` to the highest supported rate of the same family (44.1k vs 48k).
- `LOC-003` Gapless between tracks of the same format; a short, clean transition (no clicks) when the device rate must change.
- `LOC-004` DSD: native DSD where the OS/driver supports it (ALSA `DSD_U32_BE` etc.), DoP otherwise, or DSD→PCM conversion (setting).
- `LOC-005` Volume: hardware mixer if present, else software volume (64-bit float, dithered to output depth), or fixed for external preamps.

### 9.3 Network outputs
- `SB-001` **Squeezebox (slimproto)**: implement the server side so `squeezelite` players connect on TCP 3483 and stream over HTTP. Support the formats squeezelite announces (FLAC, PCM, DSD/DoP), hi-res rates, gapless, volume, pause/seek, metadata. Discovery via UDP 3483.
- `UPNP-001` **UPnP AV / OpenHome**: act as control point; discover MediaRenderers via SSDP; read `GetProtocolInfo` to choose the best format; use `SetNextAVTransportURI` for gapless where supported; prefer the OpenHome Playlist service when present. Serve audio via signed URLs (AUTH-004). Poll or subscribe (GENA) for state.
- `AIR-001` **AirPlay** through **OwnTone** as a sidecar: Auxiox controls OwnTone through its JSON API (outputs list, enable/disable outputs, volume, play a stream). Auxiox feeds OwnTone a stream (pipe or HTTP) of the current queue. Each OwnTone output becomes an `airplay` zone. The UI MUST state that AirPlay is limited to CD quality (16/44.1 lossless).
- `AIR-002` **SPIKE**: decide between an HTTP stream source and a pipe/FIFO for feeding OwnTone, measuring start latency, seek behaviour and track-change gaps. Document in `docs/spikes/owntone.md`.
- `CAST-001` Chromecast: out of scope for v1.

### 9.4 DSD handling
- `DSD-001` Parse DSF and DFF (DSD64–DSD256, stereo and multichannel), including ID3 tags in DSF.
- `DSD-002` To browsers: transcode to PCM FLAC (default 24/88.2 for DSD64, 24/176.4 for DSD128+ but capped by the client profile).
- `DSD-003` To zones: native or DoP where supported, else PCM conversion; shown in the signal path.

---

## 10. API

- `API-001` REST + JSON under `/api/v1`, described by OpenAPI 3.1 (`utoipa`). Errors use RFC 9457 problem+json.
- `API-002` List endpoints use cursor pagination (`?cursor=&limit=`, max 500), stable sorting, and field selection for heavy objects (`?include=credits,editions`).
- `API-003` ETags on entity endpoints; `304` support.
- `API-004` Images: `GET /api/v1/images/{id}?size=64|128|256|512|1024|original&format=webp|avif|jpeg`, cached, with immutable cache headers.
- `API-005` WebSocket `/api/v1/ws` with typed events: `queue.updated`, `playback.state`, `zone.updated`, `zone.added`, `zone.removed`, `job.progress`, `library.changed`, `review.updated`. Clients resubscribe after reconnect and request a state snapshot.
- `API-006` Main resource groups: `auth`, `users`, `devices`, `library` (artists, release-groups, releases, tracks, recordings, works, labels, places, genres), `credits`, `search`, `images`, `stream`, `queue`, `zones`, `playlists`, `history`, `favorites`, `ratings`, `review`, `jobs`, `admin` (settings, sources, scans, logs, unmapped roles), `downloads`.
- `API-007` The TypeScript client in `web/src/lib/api/` is generated from the OpenAPI file in CI; a mismatch fails the build.

---

## 11. Remote access with Tailscale

- `TS-001` Default bind is `127.0.0.1:8420`. The documented setup is: install Tailscale on the host, then `tailscale serve` to proxy HTTPS on the tailnet (MagicDNS name with a valid certificate) to the local port. Write this as `docs/remote-access.md` with commands for Linux, macOS, Windows and Docker (sidecar container sharing the network namespace).
- `TS-002` The PWA requires HTTPS for its service worker and install. Recommend that users use the `*.ts.net` HTTPS address **also at home**, so the installed PWA has one origin everywhere (offline downloads are per origin).
- `TS-003` Optional `auth.trust_tailscale_headers`: when enabled, requests from `127.0.0.1` that carry Tailscale identity headers added by `tailscale serve` (user login) are mapped to an Auxiox user with the same login (admin maps it once). Headers from any other source address MUST be ignored.
- `TS-004` Do not use or document Tailscale Funnel (public exposure) for v1.
- `TS-005` LAN discovery protocols (mDNS, SSDP, slimproto broadcast) do not cross the tailnet: zones on the home network are controllable remotely through the server, but a remote browser plays only to itself.
- `TS-006` Bind to the LAN interface MAY be enabled for UPnP renderers and squeezelite players that must fetch audio from the server (they need the server's LAN address); signed URLs (AUTH-004) protect these streams.

---

## 12. Web client (PWA)

### 12.1 Stack and structure
- SvelteKit, `adapter-static` in SPA mode, TypeScript strict, served by the server (ARCH-001).
- State: Svelte stores; server data through a small query cache keyed by API path; WebSocket client with automatic reconnect.
- Styling: CSS custom properties, light/dark/system themes, accent colour taken from the current album art (computed on the server and delivered with the image metadata).
- Accessibility: WCAG 2.2 AA; full keyboard control; screen reader labels; reduced motion support.
- Layout: responsive from 360 px phones to desktop. Desktop: sidebar + main + queue panel + bottom player bar. Mobile: bottom tabs (Home, Search, Library, Downloads) + mini player + full-screen now-playing.

### 12.2 Screens
Home · Search · Library (Albums, Artists, Tracks, Playlists, Genres, Labels, with sort/filter by quality, year, added date, format, review state) · Album (§6.7) · Person (§6.8) · Label / Studio · Playlist / Smart playlist editor · Queue · Now playing (large art, lyrics placeholder for v2, credits of the current track, signal path) · Zones picker · Downloads · Settings (playback, quality per network, normalisation, theme, scrobbling, devices) · Admin (library paths, sources and API keys, jobs, review queue, unmapped roles, users, logs).

### 12.3 Browser playback engine
- `PB-001` **Instant start**: first audio within 300 ms on LAN/tailnet for a cached or original stream.
- `PB-002` **Gapless** between consecutive tracks for all profiles. **SPIKE `gapless-web`**: compare (a) Media Source Extensions (and `ManagedMediaSource` on iOS Safari) appending fMP4 segments of consecutive tracks with exact timestamp offsets and trimmed priming samples, against (b) Web Audio with streaming decode of the next track. Test on iOS Safari, macOS Safari, Android Chrome, desktop Chrome and Firefox. Acceptance: no audible gap or click on the gapless fixtures (§13.2), memory under 150 MB on phones for hi-res albums. Keep a fallback of two preloaded `<audio>` elements for unsupported browsers and label it "near-gapless" in settings.
- `PB-003` Preload the next track 20 s before the current one ends (or earlier on slow networks).
- `PB-004` Loudness normalisation from the server's gain values (LOUD-001), applied with a Web Audio gain node.
- `PB-005` Crossfade 0–12 s (off by default; automatically disabled within albums played in order).
- `PB-006` Media Session API: title, artist, album, artwork (several sizes), position state, and handlers for play, pause, next, previous, seek, so lock-screen and headphone controls work.
- `PB-007` Playback continues in the background on Android and desktop. On iOS the limitations of PWAs for background audio and storage MUST be tested and documented in `docs/ios.md`, with workarounds (e.g. keeping one continuous media element when possible).

### 12.4 Adaptive quality (outside the house)
- `AQ-001` Quality settings per connection type: Home/Wi-Fi (default `original`, DSD → `lossless`), Cellular (default `opus192`), with an "Auto" mode.
- `AQ-002` Auto mode measures throughput of recent downloads and buffer health; it chooses the highest profile that keeps ≥ 30 s buffer, switching at track boundaries only (never mid-track) to keep gapless playback.
- `AQ-003` The now-playing screen shows the active profile and why ("Opus 192 · cellular").

### 12.5 Offline downloads
- `OFF-001` Download albums, playlists (incl. smart playlists, refreshed on sync) and "Liked songs" at a chosen profile (default `opus192` on phones, configurable).
- `OFF-002` Storage: Cache Storage or OPFS (choose in the gapless spike, since playback must read from it). Call `navigator.storage.persist()` and show used/available storage; let the user set a limit.
- `OFF-003` Range requests must work for cached audio (seek in offline tracks).
- `OFF-004` Offline mode: when the server is unreachable, the app switches to downloaded content, the UI marks unavailable items, and plays/ratings/favourites/queue changes are queued and synced later (idempotent, with client-generated IDs).
- `OFF-005` Metadata needed to browse downloaded albums offline (album pages incl. credits, artwork) is stored in IndexedDB.
- `OFF-006` Downloads resume after interruption and run in the background where the browser allows (Background Fetch on Chromium; foreground otherwise).

### 12.6 PWA requirements
- `PWA-001` Web app manifest with icons (maskable), standalone display, theme colours, shortcuts (Resume, Search, Downloads).
- `PWA-002` Service worker: precache the app shell; network-first for API; cache-first for images; dedicated handling for audio (OFF-002/003). App updates show a "new version available — reload" prompt; never update mid-playback without consent.
- `PWA-003` Lighthouse PWA checks and performance ≥ 90 on mobile for Home and Album pages; JS bundle for first load ≤ 200 KB gzipped.

---

## 13. Quality and testing

### 13.1 Test levels
- Unit tests for parsers (Discogs roles and track ranges, tag fields, performer syntax), scoring, merge rules.
- Integration tests with **recorded** HTTP responses (no live API calls in CI) for MusicBrainz, Discogs, AcoustID, CAA, Wikipedia, Last.fm, ListenBrainz.
- Golden tests: for each fixture album, the expected merged credits and album page JSON are stored; changes need review.
- End-to-end tests (Playwright) for login, browse, play, queue sync between two browser contexts, offline download and offline play.
- Audio tests: gapless (sample-exact join check by decoding the output), loudness values against reference tools, bit-perfect check (local null output backend that hashes the PCM it receives).
- Load test: synthetic 100k-track library (generated tagged silence files) for scan and API performance targets.

### 13.2 Fixture library (`fixtures/`)
Small, legally safe audio (generated tones/silence) with realistic tags, covering at least:
1. Album tagged by Picard with all MBIDs
2. Same album, untagged, only file names
3. Two editions of one album (original + deluxe remaster with bonus disc)
4. Various-artists compilation with featured artists
5. Multi-disc box set split over `CD1/CD2` folders
6. Vinyl rip with A/B side numbering
7. Artist names that must not be split (AC/DC, Earth, Wind & Fire)
8. Non-Latin script album (Japanese) with transliterated alias
9. Hi-res FLAC 24/192, multichannel 5.1 FLAC, DSF DSD64, DFF DSD128
10. Gapless set: MP3 (LAME), AAC (iTunSMPB), Opus, FLAC with a continuous tone across track boundaries
11. Partial album (tracks missing)
12. Album with mismatched tag MBIDs between tracks
13. Album with Discogs credits that use track ranges and ANVs (recorded API responses)
14. A soundtrack and a DJ mix

### 13.3 CI
`cargo fmt --check`, `cargo clippy -D warnings`, tests on Linux/macOS/Windows, `cargo deny` (licences, advisories), frontend lint/typecheck/tests, OpenAPI client drift check, release builds for all targets, multi-arch Docker image.

---

## 14. Milestones and acceptance criteria

### M1 — Foundation and scanning
Server skeleton, config, DB and migrations, job queue, auth with setup screen, tag scanner, album grouping, file IDs, basic API, PWA shell with login and library browsing from tags.
**Done when:** fixture library and a synthetic 50k library scan within targets (§5); moving a folder keeps all file IDs; library is browsable in the PWA; CI is green on all platforms.

### M2 — Metadata and credits (G1)
MusicBrainz, Discogs, AcoustID, CAA, Wikipedia/Wikidata, Last.fm, ListenBrainz clients; matching pipeline; review queue; credit parsing and merging; editions; album, person, label and studio pages; overrides; search.
**Done when:** all 14 fixtures produce the expected golden album/credit JSON; Discogs role and range parsing tests pass; review queue works for fixtures 2, 3 and 12; album page shows every section of §6.7; person page "Credits" tab lists every credit with working "play all"; overrides survive a forced refresh; offline mode shows tag-based credits (CR-009).

### M3 — Playback in the PWA (G2)
Streaming profiles, transcode cache, loudness analysis, tempo and key analysis (SCAN-009, built ahead of the rest of M3), server-side queue, WebSocket sync, gapless spike + implementation, Media Session, history, scrobbling, smart playlists, home screen.
**Done when:** gapless fixtures play without gaps in all target browsers (or the documented fallback is active on any that cannot); queue changes appear on a second device within 200 ms; start latency ≤ 300 ms on LAN.

### M4 — Outside the house (G5)
Tailscale docs and header trust, adaptive quality, offline downloads and offline mode, sync of offline actions, iOS documentation.
**Done when:** on a phone over cellular via Tailscale, an album plays in Auto mode, switches profile at a track boundary under throttling, and a downloaded album plays in airplane mode with seeking; plays made offline appear in history after reconnecting.

### M5 — Zones and hi-res (G3)
Zone manager, local output with bit-perfect paths, DSD, squeezelite (slimproto), UPnP/OpenHome, AirPlay through OwnTone, signal path, transfer playback between zones.
**Done when:** the null-output bit-perfect test passes for 16/44.1, 24/96, 24/192; squeezelite plays 24/192 FLAC and DSD64 (DoP) gaplessly; a UPnP renderer plays an album with gapless transitions where it supports `SetNextAVTransportURI`; an AirPlay speaker plays through OwnTone; the PWA can move playback from itself to any zone and back.

### M6 — Optional tag writing and polish
Tag writing with preview and verification (§6.9), admin reports, performance tuning, documentation.
**Done when:** writing tags to fixture 2 then rescanning yields a direct MBID match (step 1 of §6.4) and an unchanged audio hash; docs cover install on all platforms.

---

## 15. Later (v2+), not to be built now
Subsonic/OpenSubsonic API (with API-key auth extension so clients like Symfonium and Feishin work), synced lyrics, classical works/movements view, audio-similarity analysis (`bliss-audio`) for radio, multi-room sync (Snapcast), Chromecast, native AirPlay sender in Rust, local MusicBrainz mirror support, audiobooks, video, native apps.

---

## 16. Open questions to settle during the spikes
1. Gapless strategy per browser and its effect on offline storage (PB-002, OFF-002).
2. OwnTone feeding method (AIR-002).
3. Background audio and storage eviction on iOS PWAs (PB-007).
4. Exact current rate limits and terms for each external API (§0 step 3).
