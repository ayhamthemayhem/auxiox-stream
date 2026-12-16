# 0001 — Fingerprint the audio payload size, not the file size

- Status: accepted
- Date: 2026-12-15
- Requirements: ID-002, ID-003, TAGW-005, SCAN-005

## Context

ID-002 defines a file's identity as "xxh3 of the first and last 64 KiB of the audio payload
plus file size". ID-003 says a file whose tags change but whose audio does not MUST keep its
ID, and TAGW-005 says writing tags must leave the fingerprint unchanged.

The file size includes the tags. Adding a lyric, a ReplayGain value or a cover changes the
size, so a fingerprint that includes the file size changes on every tag edit. The scanner would
then see the edited file as a new file, and ID-003 and TAGW-005 would both fail.

## Decision

The fingerprint is xxh3-128 over the first and last 64 KiB of the audio payload, plus the
**payload length** (not the file length). The duration is the second part of the identity key,
as ID-002 says.

`crates/auxiox-scanner/src/payload.rs` finds the payload for each container:

| Container | Payload |
|---|---|
| FLAC | the frames after the last metadata block |
| MP4/M4A | the `mdat` box |
| WAV / AIFF | the `data` / `SSND` chunk |
| DSF / DFF | the `data` / `DSD ` chunk |
| Ogg (`.ogg`, `.oga`, `.opus`, `.spx`) | the bodies of the audio pages; the page headers are skipped, because their sequence numbers shift when the comment header grows |
| MP3, AAC, WavPack, APE, Musepack | the file without a leading ID3v2 tag and without trailing ID3v1, APEv2 and Lyrics3 tags |

A payload of 128 KiB or less is hashed whole. A container that cannot be parsed falls back to
the MP3 rule.

## Consequences

- Tag edits, embedded art changes and padding changes keep the ID. The fixture tests check
  this: a FLAC file is retagged and keeps its ID
  (`crates/auxiox-scanner/tests/fixture_library.rs`).
- Remuxing or re-encoding changes the payload and therefore the ID. That is intended: it is a
  different file.
- Two byte-identical copies of the same audio in different folders have the same fingerprint.
  The scanner keeps both: a fingerprint match only re-links a path that has disappeared.
- The secondary key, Chromaprint, is computed by the analysis job and stored in
  `audio_file.chromaprint`. It does not re-link files yet. Many releases of one recording share
  a Chromaprint, so it can confirm a match only together with album context. That logic comes
  with the AcoustID matching in M2.
