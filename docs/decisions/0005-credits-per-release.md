# 0005 — Store merged credits per release

- Status: accepted
- Date: 2026-12-16
- Requirements: §6.2 credit model (`scope_type`, `scope_id`, `track_positions`), CR-001, CR-007, DM-001, PER-003, §6.7 section 4

## Context

§6.2 describes a credit row whose scope is one of `release_group`, `release`, `medium`,
`track`, `recording` or `work`. The same credit then lives at different levels depending on
the source: MusicBrainz says "producer" on each recording, Discogs says "Producer (tracks 1 to 3)"
on the release, and tags say `PRODUCER` on each file. CR-007 merges these into one credit, and
the album page shows the merged result ("Bass — Pino Palladino (tracks 2, 5, 9)"). The person
page counts and plays credits per release and per track.

Storing each claim at its source scope would make every page merge the claims again, and it
gives a hidden credit (a user correction) no stable row to live on.

## Decision

- Credits are merged when a release is built or refreshed (`auxiox-credits` does the merge), and
  stored **per release**: one `credit` row per credited target (artist, label or place), role
  and instrument on that release. `scope_type` is `release` (the whole release) or `tracks`, with
  the tracks in `credit_track`. This replaces `track_positions`.
- `origin` keeps the level the claim came from (`release_group`, `release`, `medium`,
  `recording`, `work`), and `sources` keeps every source with its own reference and raw role,
  so the model loses nothing §6.2 asks for.
- Writers of a work are also stored once per work in `work_credit`, independent of releases,
  for the person page's Writing tab and for covers on other releases.
- A credit row is identified by `credit_key` (target, role, instrument) within its release, so
  `hidden` and other user decisions survive a refresh (DM-001): a refresh updates rows in place
  and only deletes credits that no source makes any more.

## Consequences

- A recording that appears on two releases has its credits stored twice, once per release.
  That costs space, not correctness, and keeps every page query to one table and one join.
- Changing the merge rules needs a rebuild of the stored credits. The metadata worker rebuilds
  them from the cached source responses ("Refresh metadata" in the admin UI), without network
  access.
