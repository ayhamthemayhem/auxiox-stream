# Auxiox

A self-hosted music server for people who care about album information, credits and sound
quality. It is one Rust binary with an embedded web app (an installable PWA) and a SQLite
database. It runs on a NAS, a Raspberry Pi, a Mac or a Windows PC. Use it anywhere through
Tailscale, with no open ports.

The full product specification is [AUXIOX_SPEC.md](AUXIOX_SPEC.md).

## Status

| Milestone | | |
|---|---|---|
| **M1 — Foundation and scanning** | done | server, config, database, job queue, accounts, tag scanner, album grouping, stable file IDs, API, PWA for browsing the library |
| **M2 — Metadata and credits** | done | MusicBrainz, Discogs, AcoustID, cover art, credits, search |
| M3 — Playback in the PWA | next | streaming, gapless, queue sync; tempo and key analysis is already in |
| M4 — Outside the house | | Tailscale identities, offline downloads |
| M5 — Zones and hi-res | | DAC output, Squeezebox, UPnP, AirPlay |
| M6 — Tag writing and polish | | |

Already in place: releases from GitHub with **automatic updates** ([docs/updates.md](docs/updates.md)),
builds for Linux, macOS, Windows and Docker, and CI on all three operating systems.

Built ahead of M3: the analysis pass detects each track's **tempo (BPM) and musical key**,
shown as Camelot codes (`8A`) with the key name and Open Key alongside. Values a DJ tagger
wrote take precedence. The tracks page sorts and filters by tempo and key, can widen a key
to the keys that mix with it, and can match what's playing
([docs/spikes/tempo-key.md](docs/spikes/tempo-key.md)).

Also built ahead of M3:

- **Playlists**, private by default and shared per playlist, read-only or editable. Make one
  from an album, an artist, a filtered track list, a selection or a person's credits; add to
  one from any track's menu; reorder by dragging or with the keyboard; and "Order for mixing"
  puts the tracks in Camelot and tempo order, with the step between each pair written out.
  Entries whose file disappears keep their place and come back when the file does
  ([ADR 0008](docs/decisions/0008-playlists-ahead-of-m3.md)).
- **Playing from anywhere**: search results, album and playlist cards, artist pages and a
  person's credits play straight away; every track has Play next and Add to queue; the queue
  panel shows what's next and where it came from; phones get a full-screen player.

What M1 can do:

- Scans FLAC, ALAC/AAC/MP4, MP3, Ogg Vorbis and Opus, WAV, AIFF, WavPack, APE, Musepack and
  DSD (DSF/DFF), with hi-res and multichannel files. It reads Picard and MusicBrainz tags.
- Groups files into albums, editions and discs: deluxe editions, box sets split over `CD1/`
  and `CD2/` folders, vinyl side numbering, compilations.
- Splits credits like `A feat. B` and `A (featuring B)`, and keeps names such as AC/DC
  together.
- When one person is listed twice (once from file tags, once from MusicBrainz), an admin
  folds the tag entry into the other with "Same person as…", and later scans keep it there
  ([ADR 0009](docs/decisions/0009-editions-offline-actions-search-reasons-artist-merge.md)).
- Files keep their ID when they are moved, renamed or retagged, so history and playlists
  survive library reorganisation.
- Watches the library folders and rescans what changes, with a full rescan every 24 h as a
  safety net. A first scan of 50,000 tracks takes about 42 s on an M-series Mac.
- Measures loudness (EBU R128), true peak and a Chromaprint fingerprint in the background.
- The PWA has albums with edition tabs, artists with "Appears on", tracks, light and dark
  themes, and an admin page for users, scans, jobs and updates.

The player streams the original file for now. Transcoding profiles, gapless playback, loudness
normalisation and a queue synced across devices come with M3.

## Install

### Binary

Download the archive for your platform from the repository's **Releases** page:

| Platform | Archive |
|---|---|
| Linux x86_64 | `auxiox-<version>-x86_64-unknown-linux-musl.tar.gz` |
| Linux arm64 (Raspberry Pi 4/5, most NAS) | `auxiox-<version>-aarch64-unknown-linux-musl.tar.gz` |
| macOS Apple silicon | `auxiox-<version>-aarch64-apple-darwin.tar.gz` |
| macOS Intel | `auxiox-<version>-x86_64-apple-darwin.tar.gz` |
| Windows | `auxiox-<version>-x86_64-pc-windows-msvc.zip` |

```sh
tar -xzf auxiox-*.tar.gz && cd auxiox-*/
cp auxiox.example.toml auxiox.toml       # set [library] paths
./auxiox                                 # http://127.0.0.1:8420
```

Open `http://127.0.0.1:8420` and create the administrator account. Put the binary in a folder
that the user running it can write to, so that it can update itself.

Install **ffmpeg** too (`brew install ffmpeg`, `sudo apt install ffmpeg`, or
`winget install --id Gyan.FFmpeg`). Auxiox needs it to analyse Opus, DSD, WavPack, APE and
Musepack files. If it is not on the `PATH` of the user running Auxiox, set
`transcode.ffmpeg_path` to its full path. The admin page shows which ffmpeg Auxiox found, and
files that failed without it are analysed again at the next scan. The Docker image includes it.

The macOS binaries are not signed yet. After a browser download, run
`xattr -d com.apple.quarantine auxiox`, or allow it once in *System Settings → Privacy &
Security*.

### Linux service (systemd)

```ini
# /etc/systemd/system/auxiox.service
[Unit]
Description=Auxiox music server
After=network-online.target
Wants=network-online.target

[Service]
User=auxiox
ExecStart=/opt/auxiox/auxiox --config /etc/auxiox/auxiox.toml
Restart=on-failure

[Install]
WantedBy=multi-user.target
```

```sh
sudo useradd --system --home-dir /var/lib/auxiox --create-home auxiox
sudo install -d -o auxiox /opt/auxiox && sudo install -o auxiox auxiox /opt/auxiox/
sudo install -d /etc/auxiox && sudo cp auxiox.example.toml /etc/auxiox/auxiox.toml
# edit /etc/auxiox/auxiox.toml: [library] paths, and [server] data_dir = "/var/lib/auxiox"
sudo systemctl enable --now auxiox
```

### Docker

```yaml
services:
  auxiox:
    image: ghcr.io/OWNER/REPOSITORY:latest   # lower case, as on GitHub
    ports: ["127.0.0.1:8420:8420"]
    volumes:
      - ./auxiox-data:/data
      - /path/to/music:/music:ro
    restart: unless-stopped
```

The image reads the library from `/music` and keeps its data in `/data`. It updates by
pulling: `docker compose pull && docker compose up -d`. For access from other devices, use
the Tailscale sidecar in [docs/remote-access.md](docs/remote-access.md#docker).

## Configure

Every setting has a default. [auxiox.example.toml](auxiox.example.toml) lists them all.
Auxiox reads `--config <file>`, `$AUXIOX_CONFIG`, `./auxiox.toml` or the user config folder.
Environment variables override the file: `AUXIOX_<SECTION>__<KEY>`, for example
`AUXIOX_LIBRARY__PATHS='["/music"]'`.

Most installs only need:

```toml
[library]
paths = ["/path/to/music"]
```

## Use it on other devices

Auxiox listens on localhost only. Put `tailscale serve` in front of it to get an HTTPS
address that works at home and away; [docs/remote-access.md](docs/remote-access.md) has the
steps for each platform. Then open that address on your phone and add the app to the home
screen.

## Updates

Release builds check GitHub when they start and every 6 hours. They install new releases
by themselves (checksum-verified, test-run first) and restart. Admins see the status and
release notes under *Admin → Updates*. Pushing to `main` publishes a release once CI passes.
[docs/updates.md](docs/updates.md) covers when a push releases, private repositories,
rolling back, and turning updates off.

## Documentation

- [docs/development.md](docs/development.md): building, running and testing locally
- [docs/updates.md](docs/updates.md): releases and the self-updater
- [docs/remote-access.md](docs/remote-access.md): Tailscale setup
- [docs/external-apis.md](docs/external-apis.md): external endpoints and limits, with the date each was checked
- [docs/decisions/](docs/decisions/): where the code departs from the spec, and why
- [fixtures/README.md](fixtures/README.md): the generated test library

## Licence

[0BSD](LICENSE) (Zero-Clause BSD): use, copy, modify and distribute it for any purpose,
with or without fee, with no conditions, not even attribution.

Release builds also contain open-source libraries under their own licences. Every archive
lists them in `THIRD-PARTY-LICENSES.txt`.
