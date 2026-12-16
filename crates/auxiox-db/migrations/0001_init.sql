-- Auxiox schema, milestone 1: users, devices, jobs, files and the tag-derived library.
-- Timestamps are Unix milliseconds. IDs are ULID strings (ID-001).

------------------------------------------------------------------------------------------
-- Users and auth (§7)
------------------------------------------------------------------------------------------
CREATE TABLE user (
    id               TEXT PRIMARY KEY NOT NULL,
    username         TEXT NOT NULL UNIQUE COLLATE NOCASE,
    display_name     TEXT NOT NULL,
    password_hash    TEXT NOT NULL,
    role             TEXT NOT NULL CHECK (role IN ('admin', 'member')),
    tailscale_login  TEXT UNIQUE,
    created_at       INTEGER NOT NULL,
    updated_at       INTEGER NOT NULL
);

-- A client instance (browser, phone). Revoking a device deletes its tokens (AUTH-002).
CREATE TABLE device (
    id            TEXT PRIMARY KEY NOT NULL,
    user_id       TEXT NOT NULL REFERENCES user (id) ON DELETE CASCADE,
    name          TEXT NOT NULL,
    user_agent    TEXT,
    last_ip       TEXT,
    created_at    INTEGER NOT NULL,
    last_seen_at  INTEGER NOT NULL
);
CREATE INDEX device_user ON device (user_id);

-- 256-bit random tokens, stored as SHA-256 hashes.
CREATE TABLE session_token (
    id          TEXT PRIMARY KEY NOT NULL,
    device_id   TEXT NOT NULL REFERENCES device (id) ON DELETE CASCADE,
    token_hash  BLOB NOT NULL UNIQUE,
    csrf_token  TEXT NOT NULL,
    created_at  INTEGER NOT NULL,
    expires_at  INTEGER NOT NULL
);
CREATE INDEX session_token_device ON session_token (device_id);

------------------------------------------------------------------------------------------
-- Persistent job queue (ARCH-002)
------------------------------------------------------------------------------------------
CREATE TABLE job (
    id                TEXT PRIMARY KEY NOT NULL,
    kind              TEXT NOT NULL,
    lane              TEXT NOT NULL,
    payload           TEXT NOT NULL DEFAULT '{}',
    priority          INTEGER NOT NULL DEFAULT 0,
    status            TEXT NOT NULL CHECK (status IN ('queued', 'running', 'done', 'failed', 'cancelled')),
    attempts          INTEGER NOT NULL DEFAULT 0,
    max_attempts      INTEGER NOT NULL DEFAULT 5,
    run_after         INTEGER NOT NULL,
    dedupe_key        TEXT,
    progress_done     INTEGER,
    progress_total    INTEGER,
    progress_message  TEXT,
    result            TEXT,
    error             TEXT,
    created_at        INTEGER NOT NULL,
    started_at        INTEGER,
    finished_at       INTEGER,
    updated_at        INTEGER NOT NULL
);
CREATE INDEX job_claim ON job (lane, status, priority DESC, run_after, created_at);
CREATE INDEX job_recent ON job (updated_at DESC);
-- At most one *queued* job per dedupe key; a running job may have one queued follow-up.
CREATE UNIQUE INDEX job_dedupe ON job (dedupe_key) WHERE dedupe_key IS NOT NULL AND status = 'queued';

------------------------------------------------------------------------------------------
-- Music entities (§4.2), MusicBrainz-shaped. In M1 they are derived from tags (source = 'tags').
------------------------------------------------------------------------------------------
CREATE TABLE artist (
    id              TEXT PRIMARY KEY NOT NULL,
    name            TEXT NOT NULL,
    sort_name       TEXT NOT NULL,
    name_key        TEXT NOT NULL,
    disambiguation  TEXT,
    type            TEXT,
    gender          TEXT,
    country         TEXT,
    area            TEXT,
    begin_date      TEXT,
    end_date        TEXT,
    ended           INTEGER NOT NULL DEFAULT 0,
    mbid            TEXT UNIQUE,
    discogs_id      INTEGER,
    wikidata_id     TEXT,
    source          TEXT NOT NULL DEFAULT 'tags',
    in_library      INTEGER NOT NULL DEFAULT 1,
    -- Counts of in-library credits, refreshed after every scan.
    album_count     INTEGER NOT NULL DEFAULT 0,
    track_count     INTEGER NOT NULL DEFAULT 0,
    created_at      INTEGER NOT NULL,
    updated_at      INTEGER NOT NULL
);
CREATE INDEX artist_name_key ON artist (name_key);
CREATE INDEX artist_sort ON artist (in_library, sort_name, id);

CREATE TABLE artist_credit (
    id          TEXT PRIMARY KEY NOT NULL,
    credit_key  TEXT NOT NULL UNIQUE,
    name        TEXT NOT NULL
);

CREATE TABLE artist_credit_name (
    artist_credit_id  TEXT NOT NULL REFERENCES artist_credit (id) ON DELETE CASCADE,
    position          INTEGER NOT NULL,
    artist_id         TEXT NOT NULL REFERENCES artist (id) ON DELETE CASCADE,
    credited_as       TEXT NOT NULL,
    join_phrase       TEXT NOT NULL DEFAULT '',
    PRIMARY KEY (artist_credit_id, position)
);
CREATE INDEX artist_credit_name_artist ON artist_credit_name (artist_id);

CREATE TABLE release_group (
    id                  TEXT PRIMARY KEY NOT NULL,
    title               TEXT NOT NULL,
    sort_title          TEXT NOT NULL,
    primary_type        TEXT,
    secondary_types     TEXT NOT NULL DEFAULT '[]',
    first_release_date  TEXT,
    artist_credit_id    TEXT REFERENCES artist_credit (id),
    mbid                TEXT UNIQUE,
    discogs_master_id   INTEGER,
    group_key           TEXT NOT NULL UNIQUE,
    source              TEXT NOT NULL DEFAULT 'tags',
    in_library          INTEGER NOT NULL DEFAULT 1,
    -- Summaries of the in-library editions, refreshed after every scan.
    year                INTEGER,
    artist_sort         TEXT,
    edition_count       INTEGER NOT NULL DEFAULT 0,
    cover_image_id      TEXT,
    quality             TEXT,
    added_at            INTEGER,
    created_at          INTEGER NOT NULL,
    updated_at          INTEGER NOT NULL
);
CREATE INDEX release_group_library ON release_group (in_library, sort_title, id);
CREATE INDEX release_group_year ON release_group (in_library, year, id);
CREATE INDEX release_group_added ON release_group (in_library, added_at, id);
CREATE INDEX release_group_credit ON release_group (artist_credit_id);

CREATE TABLE release (
    id                  TEXT PRIMARY KEY NOT NULL,
    release_group_id    TEXT NOT NULL REFERENCES release_group (id),
    title               TEXT NOT NULL,
    disambiguation      TEXT,
    status              TEXT,
    date                TEXT,
    country             TEXT,
    script              TEXT,
    language            TEXT,
    barcode             TEXT,
    packaging           TEXT,
    artist_credit_id    TEXT REFERENCES artist_credit (id),
    mbid                TEXT UNIQUE,
    discogs_release_id  INTEGER,
    source              TEXT NOT NULL DEFAULT 'tags',
    in_library          INTEGER NOT NULL DEFAULT 1,
    -- Summaries of the local files, refreshed after every scan.
    format              TEXT,
    track_count         INTEGER NOT NULL DEFAULT 0,
    local_track_count   INTEGER NOT NULL DEFAULT 0,
    duration_ms         INTEGER NOT NULL DEFAULT 0,
    cover_image_id      TEXT,
    quality             TEXT,
    added_at            INTEGER,
    created_at          INTEGER NOT NULL,
    updated_at          INTEGER NOT NULL
);
CREATE INDEX release_group_of ON release (release_group_id);

CREATE TABLE label (
    id          TEXT PRIMARY KEY NOT NULL,
    name        TEXT NOT NULL,
    name_key    TEXT NOT NULL,
    type        TEXT,
    country     TEXT,
    mbid        TEXT UNIQUE,
    discogs_id  INTEGER,
    label_code  INTEGER,
    source      TEXT NOT NULL DEFAULT 'tags',
    created_at  INTEGER NOT NULL,
    updated_at  INTEGER NOT NULL
);
CREATE UNIQUE INDEX label_tag_key ON label (name_key) WHERE mbid IS NULL;

CREATE TABLE release_label (
    release_id      TEXT NOT NULL REFERENCES release (id) ON DELETE CASCADE,
    position        INTEGER NOT NULL,
    label_id        TEXT REFERENCES label (id),
    catalog_number  TEXT,
    PRIMARY KEY (release_id, position)
);
CREATE INDEX release_label_label ON release_label (label_id);

CREATE TABLE medium (
    id           TEXT PRIMARY KEY NOT NULL,
    release_id   TEXT NOT NULL REFERENCES release (id) ON DELETE CASCADE,
    position     INTEGER NOT NULL,
    format       TEXT,
    title        TEXT,
    track_count  INTEGER NOT NULL DEFAULT 0,
    UNIQUE (release_id, position)
);

CREATE TABLE recording (
    id                TEXT PRIMARY KEY NOT NULL,
    title             TEXT NOT NULL,
    artist_credit_id  TEXT REFERENCES artist_credit (id),
    length_ms         INTEGER,
    isrcs             TEXT NOT NULL DEFAULT '[]',
    mbid              TEXT UNIQUE,
    video             INTEGER NOT NULL DEFAULT 0,
    source            TEXT NOT NULL DEFAULT 'tags',
    created_at        INTEGER NOT NULL,
    updated_at        INTEGER NOT NULL
);

CREATE TABLE track (
    id                TEXT PRIMARY KEY NOT NULL,
    medium_id         TEXT NOT NULL REFERENCES medium (id) ON DELETE CASCADE,
    position          INTEGER NOT NULL,
    number            TEXT NOT NULL,
    title             TEXT NOT NULL,
    artist_credit_id  TEXT REFERENCES artist_credit (id),
    length_ms         INTEGER,
    recording_id      TEXT REFERENCES recording (id),
    mbid              TEXT,
    created_at        INTEGER NOT NULL,
    updated_at        INTEGER NOT NULL
);
CREATE INDEX track_medium ON track (medium_id, position);
CREATE INDEX track_credit ON track (artist_credit_id);
CREATE INDEX track_title ON track (title COLLATE NOCASE, id);

------------------------------------------------------------------------------------------
-- Files on disk and how they group into albums (§5)
------------------------------------------------------------------------------------------
CREATE TABLE local_album (
    id              TEXT PRIMARY KEY NOT NULL,
    folder          TEXT NOT NULL,
    group_key       TEXT NOT NULL,
    title           TEXT,
    artist_name     TEXT,
    year            INTEGER,
    file_count      INTEGER NOT NULL DEFAULT 0,
    disc_count      INTEGER NOT NULL DEFAULT 1,
    is_unsorted     INTEGER NOT NULL DEFAULT 0,
    tag_summary     TEXT NOT NULL DEFAULT '{}',
    match_status    TEXT NOT NULL DEFAULT 'unmatched'
                    CHECK (match_status IN ('unmatched', 'review', 'matched', 'not_on_musicbrainz')),
    release_id      TEXT REFERENCES release (id) ON DELETE SET NULL,
    created_at      INTEGER NOT NULL,
    updated_at      INTEGER NOT NULL
);
CREATE INDEX local_album_folder ON local_album (folder);
CREATE UNIQUE INDEX local_album_release ON local_album (release_id) WHERE release_id IS NOT NULL;

CREATE TABLE audio_file (
    id                TEXT PRIMARY KEY NOT NULL,
    path              TEXT NOT NULL,
    folder            TEXT NOT NULL,
    library_root      TEXT NOT NULL,
    size              INTEGER NOT NULL,
    mtime_ns          INTEGER NOT NULL,
    fingerprint       TEXT NOT NULL,
    payload_size      INTEGER NOT NULL,
    chromaprint       TEXT,
    container         TEXT NOT NULL,
    codec             TEXT,
    sample_rate       INTEGER,
    bit_depth         INTEGER,
    channels          INTEGER,
    channel_layout    TEXT,
    duration_ms       INTEGER NOT NULL DEFAULT 0,
    bitrate           INTEGER,
    is_lossless       INTEGER NOT NULL DEFAULT 0,
    is_dsd            INTEGER NOT NULL DEFAULT 0,
    dsd_rate          INTEGER,
    encoder_delay     INTEGER,
    encoder_padding   INTEGER,
    rg_track_gain     REAL,
    rg_track_peak     REAL,
    rg_album_gain     REAL,
    rg_album_peak     REAL,
    lufs              REAL,
    true_peak_db      REAL,
    raw_tags          TEXT NOT NULL DEFAULT '{}',
    picture_hash      TEXT,
    picture_mime      TEXT,
    local_album_id    TEXT REFERENCES local_album (id) ON DELETE SET NULL,
    disc_number       INTEGER,
    track_number      INTEGER,
    analyzed_at       INTEGER,
    analysis_error    TEXT,
    deleted_at        INTEGER,
    created_at        INTEGER NOT NULL,
    updated_at        INTEGER NOT NULL
);
CREATE UNIQUE INDEX audio_file_path ON audio_file (path) WHERE deleted_at IS NULL;
CREATE INDEX audio_file_fingerprint ON audio_file (fingerprint, duration_ms);
CREATE INDEX audio_file_folder ON audio_file (folder);
CREATE INDEX audio_file_album ON audio_file (local_album_id, disc_number, track_number);
CREATE INDEX audio_file_pending_analysis ON audio_file (analyzed_at) WHERE analyzed_at IS NULL AND deleted_at IS NULL;
CREATE INDEX audio_file_deleted ON audio_file (deleted_at) WHERE deleted_at IS NOT NULL;

CREATE TABLE file_track_link (
    audio_file_id  TEXT PRIMARY KEY NOT NULL REFERENCES audio_file (id) ON DELETE CASCADE,
    track_id       TEXT NOT NULL REFERENCES track (id) ON DELETE CASCADE,
    link_source    TEXT NOT NULL CHECK (link_source IN ('tags', 'tag_mbid', 'matcher', 'user')),
    confidence     REAL NOT NULL DEFAULT 1.0
);
CREATE INDEX file_track_link_track ON file_track_link (track_id);

------------------------------------------------------------------------------------------
-- Genres, images, overrides, provenance
------------------------------------------------------------------------------------------
CREATE TABLE genre (
    id        TEXT PRIMARY KEY NOT NULL,
    name      TEXT NOT NULL,
    name_key  TEXT NOT NULL UNIQUE
);

CREATE TABLE entity_genre (
    entity_type  TEXT NOT NULL,
    entity_id    TEXT NOT NULL,
    genre_id     TEXT NOT NULL REFERENCES genre (id) ON DELETE CASCADE,
    source       TEXT NOT NULL,
    weight       REAL NOT NULL DEFAULT 1.0,
    PRIMARY KEY (entity_type, entity_id, genre_id, source)
);
CREATE INDEX entity_genre_genre ON entity_genre (genre_id);

CREATE TABLE image (
    id           TEXT PRIMARY KEY NOT NULL,
    entity_type  TEXT NOT NULL,
    entity_id    TEXT NOT NULL,
    kind         TEXT NOT NULL,
    source       TEXT NOT NULL,
    source_ref   TEXT NOT NULL,
    hash         TEXT,
    mime         TEXT,
    width        INTEGER,
    height       INTEGER,
    source_url   TEXT,
    attribution  TEXT,
    license      TEXT,
    created_at   INTEGER NOT NULL,
    updated_at   INTEGER NOT NULL,
    UNIQUE (entity_type, entity_id, kind, source)
);

-- DM-001: user (user_id set) and global (user_id NULL) corrections.
CREATE TABLE field_override (
    id           TEXT PRIMARY KEY NOT NULL,
    entity_type  TEXT NOT NULL,
    entity_id    TEXT NOT NULL,
    field        TEXT NOT NULL,
    value        TEXT NOT NULL,
    user_id      TEXT REFERENCES user (id) ON DELETE CASCADE,
    created_at   INTEGER NOT NULL
);
CREATE UNIQUE INDEX field_override_unique ON field_override (entity_type, entity_id, field, IFNULL(user_id, ''));

-- ARCH-006: where each externally sourced field came from.
CREATE TABLE provenance (
    entity_type  TEXT NOT NULL,
    entity_id    TEXT NOT NULL,
    field        TEXT NOT NULL,
    source       TEXT NOT NULL,
    source_id    TEXT,
    fetched_at   INTEGER NOT NULL,
    PRIMARY KEY (entity_type, entity_id, field, source)
);

-- MATCH-004: user-editable names that are never split into several artists.
CREATE TABLE artist_nosplit (
    name_key  TEXT PRIMARY KEY NOT NULL,
    name      TEXT NOT NULL
);

-- Small key/value store for server state (e.g. last full scan).
CREATE TABLE kv (
    key    TEXT PRIMARY KEY NOT NULL,
    value  TEXT NOT NULL
);
