# 0009 — Editions in matching progress, offline actions, why a hit matched, merging tag artists

- Status: accepted
- Date: 2026-12-17
- Requirements: SRC-002, ARCH-005, SRCH-001, SRCH-002, MATCH-005, CR-006

## Context

The third design critique found four places where the product said or allowed something the
spec does not quite cover:

- Matching progress read "Matched 15 of 23 albums" while the library listed 21 albums. The count
  is of album folders (`local_album`), and two editions of one album are two folders.
- In offline mode (ARCH-005) the match buttons stayed live and failed when pressed.
- Typo-tolerant search (SRCH-002) returned hits whose names do not contain the query ("harbour"
  finds "Golden Hour"), with nothing to say why.
- The same person could be listed twice: an artist known only from file tags and the
  MusicBrainz artist of the same name. MATCH-005 merges a tag artist when its tags carry the
  MBID, but not when the MusicBrainz artist arrives through another album, and CR-006 forbids
  merging two artists only because their names are equal.

## Decision

- **SRC-002 counts editions.** The progress line reads "Matched 3,120 of 5,480 editions": one
  edition per album folder, which is what matching works through. The spec's example says
  "albums"; the unit is what changed, not the requirement.
- **Offline mode turns matching actions off.** With outbound calls disabled, every action that
  needs a metadata source (match, search MusicBrainz, match again automatically) is disabled,
  with the reason beside it, and the review page says its queue is on hold.
- **Search hits say why they matched.** `SearchHit.matched` is `null` when the name contains the
  query, `"spelling"` for a typo-tolerant match on the name, and `"other_text"` when the match
  is in an alias, a credit or the description. The web app writes it as "Close spelling",
  "Under another name" or "In the description".
- **Admins merge tag artists by hand ("Same person as…").** `POST
  /api/v1/library/artists/{id}/merge` with `{ "into": … }` folds an artist known only from file
  tags into another artist: its album, recording and track credits (reusing an identical
  credit when one exists), liner credits (their keys follow the new target), works,
  memberships, aliases and per-entity rows move over, and it is deleted. Only a tag-only artist
  can be folded in (400 otherwise); two MusicBrainz identities are two people. The folded name
  is kept as an alias with source `merge`, and `resolve_artist` checks those aliases after
  name-only artists, so a later scan of the same tags lands on the merged artist instead of
  creating the duplicate again. Nothing merges by name alone (CR-006); a person decides.
- The artists list labels every tag-only artist "From file tags", not only the ones whose name
  is shared, so the label means the same thing everywhere.

## Consequences

- A merge cannot be undone from the UI; the sheet says so. Undoing it means a rescan after
  deleting the `merge` alias.
- Counts, orphans and the search index refresh after a merge (the same refresh as a review
  decision), and connected clients reload through `LibraryChanged`.
- The OpenAPI document gains `SearchHit.matched`, `MergeArtistBody` and the merge path.
