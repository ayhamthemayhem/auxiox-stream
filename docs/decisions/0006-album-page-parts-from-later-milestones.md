# 0006 — Album page parts that arrive with later milestones

- Status: accepted
- Date: 2026-12-16
- Requirements: §6.7 (header and sections 1, 6, 9), §14 M2 "album page shows every section of
  §6.7", STR-001, M3, M4, M6

## Context

M2 is done when the album page shows every section of §6.7. Some parts of those sections show
data, or offer actions, that other milestones build:

| §6.7 part | Needs | Milestone |
|---|---|---|
| Header: add to queue | the server-side queue | M3 |
| Header: favourite, rate | favourites and ratings | M3 (home screen and smart playlists use them) |
| Header: download | offline downloads | M4 |
| 1. Tracklist: personal play count | play history | M3 |
| 6. Listener data: your plays, last played, your rating, household plays | play history, ratings | M3 |
| 9. Admin actions: write tags to files | tag writing (§6.9) | M6 |

## Decision

- M2 ships all nine sections. Within them, the parts in the table appear when their milestone
  delivers the data or the action. They are not shown as disabled controls in the meantime.
- Section 6 shows the global listener figures from Last.fm and ListenBrainz now, labelled with
  the source and the date fetched, which is the part M2 builds.
- "Play" and "shuffle" work in M2: `GET /api/v1/stream/{id}` serves the original file with
  `Range`, `HEAD`, `ETag` and `If-Range` (STR-001, `profile=original` only), and the PWA has a
  minimal player that plays a list. This also makes "play all" on the person page's Credits tab
  work. M3 replaces the player and adds the streaming profiles (STR-002..005).

## Consequences

- The M3, M4 and M6 work must add these parts to the album page. This table is the checklist
  for that, since those milestones' "done when" criteria do not mention the album page.
- The interim player does not do gapless playback, loudness normalisation or queue sync.
  Those are M3's acceptance criteria.
