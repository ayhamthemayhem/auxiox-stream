# 0008 — Playlists ahead of M3

- Status: accepted
- Date: 2026-12-17
- Requirements: AUTH-007, ID-002, SRCH-001, Q-002, DISC-003, API-006, §6 (Playlist screen), M3

## Context

Plain playlists are in the data model (`playlist`, `playlist_item`) and the screens list, but no
milestone's "done when" names them. M3 brings the server-side queue, history and smart
playlists (DISC-003), which build on the same tables. People wanted to make playlists now, from
albums, artists, the track list and a person's credits, and to order them for DJ mixing with
the tempo and key the analysis pass already detects.

## Decision

- Playlists ship now, before the rest of M3. Smart playlists (DISC-003) stay in M3.
- **Sharing (AUTH-007).** Each playlist is `private` (the default), `read` (everyone on the
  server can see and play it) or `edit` (everyone can also add, remove and reorder). Only the
  owner renames, describes, changes sharing or deletes. Someone else's private playlist answers
  404, not 403, so its existence does not leak; a read-only share answers 403 to writes.
- **Entries survive the library (ID-002).** An entry keeps the file it was added from, the
  track, and a snapshot of title, artist and length. It plays its own file while that exists,
  then the best live copy of the same track (lossless and highest rate first), and otherwise
  stays in its place, greyed, under its snapshot. Deleting a file never deletes an entry.
- **Order is dense and checked.** Positions are 0..n−1. A reorder sends the full list of entry
  IDs and gets 409 when the set changed meanwhile (another editor), so two editors cannot
  interleave a half-applied order. Adding skips entries already present unless asked not to,
  and reports what it skipped, so the UI can offer "Add again".
- **Ordering for mixing is client-side.** "Order for mixing" sorts by Camelot distance and
  tempo (half and double time count as equal, one step round the wheel weighs as much as 3 %
  tempo): greedy from the first track, then 2-opt for up to 400 tracks. Tracks without a key
  or tempo go last. The result is saved as an ordinary reorder.
- **Queue context (Q-002).** Playing a playlist sets the queue's "playing from" to it. The
  queue itself stays in the browser until M3's server-side queue.
- Search returns playlists the user can see (SRCH-001); the API group is `playlists`
  (API-006).

## Consequences

- M3's smart playlists must reuse `playlist` with a rule column (or a sibling table) and the
  same sharing levels, and show in the same lists.
- M3's server-side queue must keep the playlist as the queue item's context.
- M4's offline downloads (OFF-001) can download a playlist as its playable entries; missing
  entries are skipped.
- A playlist holds at most 10,000 entries.
