# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

An installable PWA (SvelteKit, static SPA) served by the Auxiox server. Native mobile apps are a
v1 non-goal (AUXIOX_SPEC.md §1.2). Target browsers: current Chrome/Edge, Firefox and Safari on
macOS, Safari on iOS/iPadOS, Chrome on Android (§1.3).

## Users

- **Primary: the owner and their household.** Several people sharing one self-hosted library,
  each with their own history, favourites and playlists (§1.3). The owner also administers it:
  library folders, metadata sources and keys, the review queue, users, updates.
- Others may self-host Auxiox from the public repository, but they are not who the product is
  designed for. Features and copy need not explain themselves to strangers beyond what the
  household needs.

## Product Purpose

A self-hosted, local-first music server that makes a personal library feel as good to play as a
streaming service and sound as good as the files allow, with the most complete album
information and credits of any self-hosted server (§1.1, G1–G5).

Success: the household reaches for Auxiox instead of a streaming app, at home and away, and
finds out who made the music while listening.

## Positioning

- **Playback feel and hi-res fidelity define Auxiox, equally.** When goals conflict, these two
  win: playback that starts instantly, plays gapless, stays in sync across devices and works away
  from home (G2), and sound that is as good as the files allow, bit-perfect hi-res and DSD at home
  (G3). Credits depth (G1) matters, but never at the cost of either. (Confirmed by the owner,
  2026-12-16.)
- **Power tools for building listening:** BPM and musical-key detection (shown in Camelot
  notation) and playlist creation, including smart playlists. (Confirmed by the owner,
  2026-12-16.)
- What neighbouring servers cannot truthfully claim: liner-note-grade credits merged from
  MusicBrainz, Discogs and tags, with track ranges and sources, browsable by any credited
  person, label or studio, and "play everything this person played on"; Roon-style zones and
  bit-perfect output, in one lightweight binary reached privately over Tailscale.

## Operating Context

All of these scenes are real and daily (confirmed):

- **Phone, out and about:** over Tailscale on cellular, often one-handed; offline downloads
  (M4).
- **Desk, while working:** a desktop browser beside other work; queue, search, credits.
- **Home listening:** choosing albums for speakers, a DAC or a hi-fi, often from a phone or
  tablet acting as a remote (zones, M5).
- **Digging and research:** exploring credits, producers, editions and labels: who made this
  and what else did they make.
- **Building playlists:** by hand and by rules, using BPM, Camelot key, credits and quality.

The server runs on the household's own hardware (NAS, Raspberry Pi, Mac or Windows PC) with
the library on local or USB storage; the first real deployment is a Mac mini with a
folder-per-genre/artist/album library of a few thousand tracks, reached over the tailnet.
Remote access is only through Tailscale, never the public internet (§11).

## Capabilities and Constraints

- **Built (M1–M2):** scanning of every common format incl. hi-res and DSD; album, edition and
  disc grouping; stable file IDs; matching to MusicBrainz with a review queue; enrichment from
  Discogs, Cover Art Archive, Wikipedia/Wikidata/Commons, Last.fm, ListenBrainz; merged credits;
  album, person, label, studio and work pages; overrides; search; accounts and roles (admin,
  member); self-updating releases; a minimal original-quality player.
- **Planned:** M3 playback (gapless, normalisation, server-side queue, sync, history,
  favourites, ratings, smart playlists, home screen), M4 outside the house (adaptive quality,
  offline downloads), M5 zones and hi-res outputs, M6 optional tag writing. ADR 0006 lists the
  album-page parts waiting on these.
- **Requested, not yet in AUXIOX_SPEC.md:** BPM and musical-key detection per track (key shown
  in Camelot notation, e.g. 8A), usable in sorting, filtering and smart playlist rules. Open
  decisions: which milestone, the analysis method, and whether existing BPM/key tags are
  trusted or re-measured. Playlists and smart playlists are already specified (M3, DISC-003).
- **Technical constraints:** one binary, one config file, SQLite; fast with 50k+ tracks; PWA
  first-load JS ≤ 200 KB gzipped, Lighthouse performance ≥ 90 on mobile for Home and Album
  (PWA-003); responsive from 360 px phones to desktop (§12.1).
- **Privacy:** the browser talks only to the Auxiox server (artwork from outside sources is
  fetched and served by the server); outbound requests go only to the metadata sources.
- **Terminology:** *album* = release group; *edition* = release; *person* = any credited
  artist; *credits* = liner notes; *zones* = playback targets; *review queue* = matches waiting
  for a decision; *overrides* = user edits that survive refreshes.

## Brand Commitments

- The name **Auxiox** is fixed (repository, binary, PWA manifest).
- Open: the current icon (`web/static/icon.svg`) and the current look were made during
  development and have not been confirmed as brand assets. No voice guide exists yet.

## Evidence on Hand

- The fixture library (`cargo xtask fixtures`) with the in-process fixture world gives complete,
  realistic demo data for every page, including credits, editions and review cases.
- The owner's real library on the Mac mini, for testing with real tags and artwork.
- Measured: a first scan of 50,000 tracks takes about 42 s on an M-series Mac (README).
- None: no external users, testimonials, reviews or usage metrics. Do not invent any.

## Product Principles

1. **Keep the music moving.** Starting, continuing and controlling playback is never more than
   one step away and never waits on metadata.
2. **Fidelity is first-class.** The sound is as good as the file and the output allow, and the
   listener can always see what quality is playing and why (format, rate, bit depth, the signal
   path).
3. **Liner notes are a place to explore.** Every credited person, label, studio and work leads
   somewhere playable; information shows where it came from and under what licence.
4. **One library, five contexts.** Every surface works one-handed on a phone outside, beside
   work on a desktop, as a remote at home, in a long research session, and while building a
   playlist.
5. **Private, and respectful of the collection.** The household's library and listening stay on
   its own hardware and tailnet; files never change without an explicit preview; the user's
   decisions (matches, overrides, hidden credits) survive every refresh.

## Accessibility & Inclusion

WCAG 2.2 AA; full keyboard control; screen reader labels; reduced-motion support (§12.1).
