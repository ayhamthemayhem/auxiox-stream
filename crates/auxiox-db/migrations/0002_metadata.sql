-- Auxiox schema, milestone 2: metadata from MusicBrainz and the other sources, credits,
-- matching and review, search. Timestamps are Unix milliseconds; IDs are ULID strings.

------------------------------------------------------------------------------------------
-- Matching state (§6.4, §6.5)
------------------------------------------------------------------------------------------
-- Several local albums may now play the same release (a FLAC and an MP3 copy of one
-- edition, or a tagged and an untagged copy).
DROP INDEX local_album_release;
CREATE INDEX local_album_release ON local_album (release_id);

-- How the current match was made: tag_mbid, discogs_id, search, fingerprint, user.
ALTER TABLE local_album ADD COLUMN match_source TEXT;
ALTER TABLE local_album ADD COLUMN match_score REAL;
-- One line for the review list, and why an album is unmatched.
ALTER TABLE local_album ADD COLUMN match_summary TEXT;
ALTER TABLE local_album ADD COLUMN match_error TEXT;
-- REV-006: a user decision is never overridden by automatic matching.
ALTER TABLE local_album ADD COLUMN match_by_user INTEGER NOT NULL DEFAULT 0;
-- The matcher looks at albums whose request is newer than their last check.
ALTER TABLE local_album ADD COLUMN match_requested_at INTEGER;
ALTER TABLE local_album ADD COLUMN match_checked_at INTEGER;
-- SRC-003: albums the user opens or plays move to the front.
ALTER TABLE local_album ADD COLUMN match_priority INTEGER NOT NULL DEFAULT 0;
CREATE INDEX local_album_match_queue ON local_album (match_priority DESC, match_requested_at)
    WHERE match_requested_at IS NOT NULL;
CREATE INDEX local_album_status ON local_album (match_status, match_score);

-- MATCH-002: files of a matched album that align to no track of the release.
ALTER TABLE audio_file ADD COLUMN match_flag TEXT;
-- AcoustID answer for the file's Chromaprint: JSON list of recording MBIDs.
ALTER TABLE audio_file ADD COLUMN acoustid_recordings TEXT;
ALTER TABLE audio_file ADD COLUMN acoustid_at INTEGER;

-- REV-002: candidates shown in the review queue, with the scoring explanation.
CREATE TABLE match_candidate (
    id              TEXT PRIMARY KEY NOT NULL,
    local_album_id  TEXT NOT NULL REFERENCES local_album (id) ON DELETE CASCADE,
    source          TEXT NOT NULL,           -- musicbrainz | discogs
    source_id       TEXT NOT NULL,           -- release MBID or Discogs release ID
    found_by        TEXT NOT NULL,           -- tag_mbid | discogs_id | search | fingerprint | manual
    score           REAL NOT NULL,
    explanation     TEXT NOT NULL,           -- auxiox_match::Score as JSON
    summary         TEXT NOT NULL,           -- edition details as JSON (title, date, labels, …)
    created_at      INTEGER NOT NULL,
    UNIQUE (local_album_id, source, source_id)
);
CREATE INDEX match_candidate_album ON match_candidate (local_album_id, score DESC);

------------------------------------------------------------------------------------------
-- Entities from MusicBrainz (§4.2)
------------------------------------------------------------------------------------------
-- When the entity's own details (aliases, members, links, description) were last fetched,
-- and how urgently they are wanted (pages the user opens go first).
ALTER TABLE artist ADD COLUMN fetched_at INTEGER;
ALTER TABLE artist ADD COLUMN enrich_priority INTEGER NOT NULL DEFAULT 0;
ALTER TABLE artist ADD COLUMN image_id TEXT;
ALTER TABLE artist ADD COLUMN credit_count INTEGER NOT NULL DEFAULT 0;
CREATE INDEX artist_mbid_pending ON artist (enrich_priority DESC, created_at) WHERE mbid IS NOT NULL AND fetched_at IS NULL;
CREATE INDEX artist_discogs ON artist (discogs_id) WHERE discogs_id IS NOT NULL;

ALTER TABLE release_group ADD COLUMN disambiguation TEXT;
ALTER TABLE release_group ADD COLUMN fetched_at INTEGER;
ALTER TABLE release_group ADD COLUMN enrich_priority INTEGER NOT NULL DEFAULT 0;

-- MusicBrainz and Discogs fetch times of a release; Discogs-only extras (format
-- descriptions, matrix/runout, notes) as JSON.
ALTER TABLE release ADD COLUMN fetched_at INTEGER;
ALTER TABLE release ADD COLUMN discogs_fetched_at INTEGER;
ALTER TABLE release ADD COLUMN discogs_extras TEXT;
ALTER TABLE release ADD COLUMN mb_quality TEXT;
CREATE INDEX release_discogs ON release (discogs_release_id) WHERE discogs_release_id IS NOT NULL;

ALTER TABLE label ADD COLUMN disambiguation TEXT;
ALTER TABLE label ADD COLUMN fetched_at INTEGER;

ALTER TABLE recording ADD COLUMN disambiguation TEXT;
ALTER TABLE recording ADD COLUMN first_release_date TEXT;

CREATE TABLE artist_alias (
    id          TEXT PRIMARY KEY NOT NULL,
    artist_id   TEXT NOT NULL REFERENCES artist (id) ON DELETE CASCADE,
    name        TEXT NOT NULL,
    sort_name   TEXT,
    name_key    TEXT NOT NULL,
    locale      TEXT,
    is_primary  INTEGER NOT NULL DEFAULT 0,
    type        TEXT,
    source      TEXT NOT NULL
);
CREATE UNIQUE INDEX artist_alias_unique ON artist_alias (artist_id, name, IFNULL(locale, ''));
CREATE INDEX artist_alias_key ON artist_alias (name_key);

CREATE TABLE artist_member (
    id          TEXT PRIMARY KEY NOT NULL,
    group_id    TEXT NOT NULL REFERENCES artist (id) ON DELETE CASCADE,
    member_id   TEXT NOT NULL REFERENCES artist (id) ON DELETE CASCADE,
    roles       TEXT NOT NULL DEFAULT '[]',   -- instruments and attributes, JSON
    begin_date  TEXT,
    end_date    TEXT,
    ended       INTEGER NOT NULL DEFAULT 0,
    original    INTEGER NOT NULL DEFAULT 0,
    source      TEXT NOT NULL
);
CREATE UNIQUE INDEX artist_member_unique ON artist_member (group_id, member_id, IFNULL(begin_date, ''));
CREATE INDEX artist_member_member ON artist_member (member_id);

CREATE TABLE work (
    id              TEXT PRIMARY KEY NOT NULL,
    title           TEXT NOT NULL,
    type            TEXT,
    iswcs           TEXT NOT NULL DEFAULT '[]',
    languages       TEXT NOT NULL DEFAULT '[]',
    disambiguation  TEXT,
    mbid            TEXT UNIQUE,
    source          TEXT NOT NULL,
    created_at      INTEGER NOT NULL,
    updated_at      INTEGER NOT NULL
);

CREATE TABLE recording_work (
    recording_id  TEXT NOT NULL REFERENCES recording (id) ON DELETE CASCADE,
    work_id       TEXT NOT NULL REFERENCES work (id) ON DELETE CASCADE,
    attributes    TEXT NOT NULL DEFAULT '[]',   -- live, instrumental, cover, partial, medley
    PRIMARY KEY (recording_id, work_id)
);
CREATE INDEX recording_work_work ON recording_work (work_id);

-- Writers of a work (composer, lyricist, …), independent of any release (PER-003 Writing).
CREATE TABLE work_credit (
    work_id      TEXT NOT NULL REFERENCES work (id) ON DELETE CASCADE,
    artist_id    TEXT NOT NULL REFERENCES artist (id) ON DELETE CASCADE,
    role         TEXT NOT NULL,
    role_raw     TEXT NOT NULL,
    credited_as  TEXT,
    attributes   TEXT NOT NULL DEFAULT '[]',
    source       TEXT NOT NULL,
    PRIMARY KEY (work_id, artist_id, role)
);
CREATE INDEX work_credit_artist ON work_credit (artist_id);

CREATE TABLE place (
    id              TEXT PRIMARY KEY NOT NULL,
    name            TEXT NOT NULL,
    name_key        TEXT NOT NULL,
    type            TEXT,
    address         TEXT,
    area            TEXT,
    coordinates     TEXT,
    disambiguation  TEXT,
    begin_date      TEXT,
    end_date        TEXT,
    mbid            TEXT UNIQUE,
    discogs_id      INTEGER,
    source          TEXT NOT NULL,
    fetched_at      INTEGER,
    created_at      INTEGER NOT NULL,
    updated_at      INTEGER NOT NULL
);
CREATE INDEX place_name_key ON place (name_key);

-- Instruments, seeded from the instrument attributes MusicBrainz relationships carry.
CREATE TABLE instrument (
    id        TEXT PRIMARY KEY NOT NULL,
    name      TEXT NOT NULL,
    name_key  TEXT NOT NULL UNIQUE,
    mbid      TEXT UNIQUE
);

------------------------------------------------------------------------------------------
-- Credits (§6.2). One row per credited target, role and instrument on a release, merged
-- from every source (CR-007). See docs/decisions/0005-credits-per-release.md.
------------------------------------------------------------------------------------------
CREATE TABLE credit (
    id                 TEXT PRIMARY KEY NOT NULL,
    release_id         TEXT NOT NULL REFERENCES release (id) ON DELETE CASCADE,
    credit_key         TEXT NOT NULL,           -- target|role|instrument: stable across refreshes
    -- 'release' applies to the whole release; 'tracks' to the tracks in credit_track.
    scope_type         TEXT NOT NULL CHECK (scope_type IN ('release', 'tracks')),
    -- Where the claim was made in the source model: release_group, release, medium,
    -- recording, work.
    origin             TEXT NOT NULL,
    artist_id          TEXT REFERENCES artist (id) ON DELETE CASCADE,
    label_id           TEXT REFERENCES label (id) ON DELETE CASCADE,
    place_id           TEXT REFERENCES place (id) ON DELETE SET NULL,
    credited_as        TEXT,
    role               TEXT NOT NULL,
    category           TEXT NOT NULL,
    role_raw           TEXT NOT NULL,
    instrument_id      TEXT REFERENCES instrument (id),
    instrument         TEXT,
    attributes         TEXT NOT NULL DEFAULT '[]',
    note               TEXT,
    date_begin         TEXT,
    date_end           TEXT,
    -- CR-004: a Discogs track range that could not be resolved (credit kept at release level).
    unresolved_tracks  TEXT,
    sources            TEXT NOT NULL DEFAULT '[]',   -- [{source, ref, role_raw}]
    confidence         REAL NOT NULL DEFAULT 1.0,
    hidden             INTEGER NOT NULL DEFAULT 0,
    position           INTEGER NOT NULL DEFAULT 0,
    UNIQUE (release_id, credit_key)
);
CREATE INDEX credit_artist ON credit (artist_id, role) WHERE artist_id IS NOT NULL;
CREATE INDEX credit_label ON credit (label_id) WHERE label_id IS NOT NULL;
CREATE INDEX credit_place ON credit (place_id) WHERE place_id IS NOT NULL;
CREATE INDEX credit_role ON credit (role);

CREATE TABLE credit_track (
    credit_id  TEXT NOT NULL REFERENCES credit (id) ON DELETE CASCADE,
    track_id   TEXT NOT NULL REFERENCES track (id) ON DELETE CASCADE,
    PRIMARY KEY (credit_id, track_id)
);
CREATE INDEX credit_track_track ON credit_track (track_id);

-- CR-003: role strings no mapping table knows, for the admin "unmapped roles" report.
CREATE TABLE unmapped_role (
    source        TEXT NOT NULL,
    role_raw      TEXT NOT NULL,
    count         INTEGER NOT NULL DEFAULT 0,
    example       TEXT,
    first_seen    INTEGER NOT NULL,
    last_seen     INTEGER NOT NULL,
    PRIMARY KEY (source, role_raw)
);

------------------------------------------------------------------------------------------
-- Descriptions, links, tags, listener data, images
------------------------------------------------------------------------------------------
CREATE TABLE description (
    entity_type  TEXT NOT NULL,
    entity_id    TEXT NOT NULL,
    language     TEXT NOT NULL,
    text         TEXT NOT NULL,
    source       TEXT NOT NULL,
    source_url   TEXT,
    license      TEXT,
    fetched_at   INTEGER NOT NULL,
    PRIMARY KEY (entity_type, entity_id, language, source)
);

CREATE TABLE external_link (
    entity_type  TEXT NOT NULL,
    entity_id    TEXT NOT NULL,
    kind         TEXT NOT NULL,   -- musicbrainz, discogs, wikipedia, wikidata, official, bandcamp, …
    url          TEXT NOT NULL,
    source       TEXT NOT NULL,
    PRIMARY KEY (entity_type, entity_id, url)
);

-- Folksonomy tags (Last.fm); MusicBrainz genres stay in entity_genre.
CREATE TABLE entity_tag (
    entity_type  TEXT NOT NULL,
    entity_id    TEXT NOT NULL,
    name         TEXT NOT NULL,
    source       TEXT NOT NULL,
    weight       REAL NOT NULL DEFAULT 1.0,
    PRIMARY KEY (entity_type, entity_id, name, source)
);

-- Global listener and play counts (§6.7 section 6), labelled with source and date.
CREATE TABLE listener_stat (
    entity_type  TEXT NOT NULL,
    entity_id    TEXT NOT NULL,
    source       TEXT NOT NULL,
    listeners    INTEGER,
    plays        INTEGER,
    fetched_at   INTEGER NOT NULL,
    PRIMARY KEY (entity_type, entity_id, source)
);

-- Several images of one kind and source (CAA booklet pages), in order.
CREATE TABLE image_v2 (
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
    position     INTEGER NOT NULL DEFAULT 0,
    comment      TEXT,
    created_at   INTEGER NOT NULL,
    updated_at   INTEGER NOT NULL,
    UNIQUE (entity_type, entity_id, kind, source, source_ref)
);
INSERT INTO image_v2 (id, entity_type, entity_id, kind, source, source_ref, hash, mime, width, height, source_url,
                      attribution, license, created_at, updated_at)
    SELECT id, entity_type, entity_id, kind, source, source_ref, hash, mime, width, height, source_url,
           attribution, license, created_at, updated_at
    FROM image;
DROP TABLE image;
ALTER TABLE image_v2 RENAME TO image;
CREATE INDEX image_entity ON image (entity_type, entity_id, kind, position);

------------------------------------------------------------------------------------------
-- Editions (ED-003): preferred edition per user ('' = the admin's global choice).
------------------------------------------------------------------------------------------
CREATE TABLE preferred_edition (
    release_group_id  TEXT NOT NULL REFERENCES release_group (id) ON DELETE CASCADE,
    user_id           TEXT NOT NULL,
    release_id        TEXT NOT NULL REFERENCES release (id) ON DELETE CASCADE,
    PRIMARY KEY (release_group_id, user_id)
);

------------------------------------------------------------------------------------------
-- Secrets set in the admin UI (CFG-002), encrypted with the key in data_dir/secret.key.
------------------------------------------------------------------------------------------
CREATE TABLE secret (
    name        TEXT PRIMARY KEY NOT NULL,
    nonce       BLOB NOT NULL,
    ciphertext  BLOB NOT NULL,
    updated_at  INTEGER NOT NULL
);

------------------------------------------------------------------------------------------
-- Search (§6.10): one document per searchable entity; FTS5 trigram index over its folded
-- text (case and diacritics removed before indexing).
------------------------------------------------------------------------------------------
CREATE TABLE search_doc (
    rowid        INTEGER PRIMARY KEY,
    entity_type  TEXT NOT NULL,   -- artist, release_group, track, work, label, place, playlist
    entity_id    TEXT NOT NULL,
    name         TEXT NOT NULL,   -- shown
    subtitle     TEXT,            -- shown (artist, year, …)
    text         TEXT NOT NULL,   -- folded name and aliases: what the free text matches
    -- Folded fields for SRCH-003 filters.
    artist_text  TEXT,
    album_text   TEXT,
    label_text   TEXT,
    genre_text   TEXT,
    roles        TEXT,            -- people: the roles they are credited with
    format       TEXT,            -- media formats and file types
    quality      TEXT,            -- lossy | lossless | hires | dsd | mixed
    year         INTEGER,
    image_id     TEXT,
    boost        REAL NOT NULL DEFAULT 0,
    UNIQUE (entity_type, entity_id)
);
CREATE VIRTUAL TABLE search_fts USING fts5 (text, content = 'search_doc', content_rowid = 'rowid', tokenize = 'trigram');
CREATE TRIGGER search_doc_ai AFTER INSERT ON search_doc BEGIN
    INSERT INTO search_fts (rowid, text) VALUES (new.rowid, new.text);
END;
CREATE TRIGGER search_doc_ad AFTER DELETE ON search_doc BEGIN
    INSERT INTO search_fts (search_fts, rowid, text) VALUES ('delete', old.rowid, old.text);
END;
CREATE TRIGGER search_doc_au AFTER UPDATE ON search_doc BEGIN
    INSERT INTO search_fts (search_fts, rowid, text) VALUES ('delete', old.rowid, old.text);
    INSERT INTO search_fts (rowid, text) VALUES (new.rowid, new.text);
END;

-- Every existing album is waiting for its first match.
UPDATE local_album SET match_requested_at = updated_at WHERE match_requested_at IS NULL;
