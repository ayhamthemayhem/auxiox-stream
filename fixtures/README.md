# Fixture library

The test library from spec §13.2. All of its audio is generated (tones and silence), so the
library is small, legal to share, and the same on every machine. It is not committed;
generate it:

```sh
cargo xtask fixtures                        # → fixtures/library (ignored by git)
cargo xtask fixtures --ffmpeg ffmpeg        # also the AAC gapless track, encoded by ffmpeg
```

The generator lives in `crates/auxiox-fixtures` (`fixture_albums()` in `src/library.rs`). It
writes FLAC, WAV, MP3 (with a LAME header), Ogg Opus, DSF and DFF itself, with Picard-style
tags and embedded or folder covers.

| # | Fixture | Checks |
|---|---|---|
| 1 | Album tagged by Picard with all MusicBrainz IDs | direct MBID match (M2) |
| 2 | The same album untagged: only folder and file names | grouped by folder; AcoustID lookup and review queue (M2) |
| 3 | Original and deluxe remaster with a bonus disc | two editions of one album; the deluxe has 2 discs |
| 4 | Various-artists compilation with featured artists | `(featuring …)` credits split; "Appears on" |
| 5 | Box set split over `CD1/` … `CD3/` | one release with 3 discs and 12 tracks |
| 6 | Vinyl rip numbered A1, A2, B1, B2 | side numbering kept |
| 7 | AC/DC, Earth, Wind & Fire | never split into several artists |
| 8 | Japanese album with a transliterated sort name | non-Latin titles and sorting |
| 9 | 24/192 FLAC, 5.1 FLAC, DSD64 DSF, DSD128 DFF | quality labels, channels, DSD |
| 10 | Gapless set: FLAC tone across tracks; MP3 and Opus with encoder delay and padding (AAC with `--ffmpeg`) | gapless metadata read (playback in M3) |
| 11 | Partial album: tracks 1, 2 and 5 of 8 | missing tracks shown |
| 12 | Tracks with different release MBIDs | review queue (M2) |
| 13 | Discogs release ID in the tags | Discogs credits with track ranges and ANVs (M2 adds the recorded API response) |
| 14 | A soundtrack and a DJ mix | release types |
| – | Loose singles in one folder | grouped as an "Unsorted" album |

`crates/auxiox-scanner/tests/fixture_library.rs` scans a fresh copy and checks the results.
It then moves a folder, retags a file and deletes one, and checks that file IDs stay the same.
`scripts/e2e.sh` browses the same library in a real browser.

Every metadata bug that gets fixed also gets a fixture here (spec §0 rule 5), and a check in
the scanner test or, from M2, a golden JSON file.
