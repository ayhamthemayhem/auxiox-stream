-- Playlists (§4.3, AUTH-007): owned by one user, private or shared with every user of the
-- server, read-only or editable. Timestamps are Unix milliseconds; IDs are ULID strings.
CREATE TABLE playlist (
    id           TEXT PRIMARY KEY NOT NULL,
    owner_id     TEXT NOT NULL REFERENCES user (id) ON DELETE CASCADE,
    -- Trimmed by the server before it is stored.
    name         TEXT NOT NULL CHECK (name = trim(name) AND length(name) BETWEEN 1 AND 200),
    description  TEXT,
    -- 'read': every user sees it; 'edit': every user may also add, remove and reorder items.
    sharing      TEXT NOT NULL DEFAULT 'private' CHECK (sharing IN ('private', 'read', 'edit')),
    created_at   INTEGER NOT NULL,
    updated_at   INTEGER NOT NULL
);
CREATE INDEX playlist_owner ON playlist (owner_id, updated_at DESC);
CREATE INDEX playlist_shared ON playlist (sharing, updated_at DESC) WHERE sharing <> 'private';

-- One entry of a playlist. The file is the stable reference (ID-002: a moved or retagged
-- file keeps its ID); the track is a hint for display and for finding another copy when the
-- file is gone. The snapshot columns keep an entry readable, greyed, when both are gone
-- (DM-002). Positions are 0-based and dense. IDs may come from the client (OFF-004).
CREATE TABLE playlist_item (
    id             TEXT PRIMARY KEY NOT NULL,
    playlist_id    TEXT NOT NULL REFERENCES playlist (id) ON DELETE CASCADE,
    position       INTEGER NOT NULL,
    audio_file_id  TEXT REFERENCES audio_file (id) ON DELETE SET NULL,
    track_id       TEXT REFERENCES track (id) ON DELETE SET NULL,
    title          TEXT NOT NULL,
    artist_credit  TEXT,
    length_ms      INTEGER,
    added_by       TEXT REFERENCES user (id) ON DELETE SET NULL,
    added_at       INTEGER NOT NULL,
    UNIQUE (playlist_id, position)
);
CREATE INDEX playlist_item_file ON playlist_item (audio_file_id) WHERE audio_file_id IS NOT NULL;
CREATE INDEX playlist_item_track ON playlist_item (track_id) WHERE track_id IS NOT NULL;
CREATE INDEX playlist_item_added_by ON playlist_item (added_by) WHERE added_by IS NOT NULL;

-- What each entry plays now: its own file while that is on disk and belongs to a track;
-- otherwise the best live copy of its track, chosen as the track list chooses (lossless,
-- then the highest sample rate); otherwise nothing (the entry is missing, shown greyed).
CREATE VIEW playlist_entry AS
SELECT i.id, i.playlist_id, i.position, i.audio_file_id, i.track_id, i.title, i.artist_credit, i.length_ms,
       i.added_by, i.added_at,
       COALESCE(
           (SELECT f.id FROM audio_file f JOIN file_track_link l ON l.audio_file_id = f.id
            WHERE f.id = i.audio_file_id AND f.deleted_at IS NULL),
           (SELECT l.audio_file_id FROM file_track_link l JOIN audio_file f ON f.id = l.audio_file_id
            WHERE l.track_id = i.track_id AND f.deleted_at IS NULL
            ORDER BY f.is_lossless DESC, f.sample_rate DESC, f.id LIMIT 1)) AS play_file_id
FROM playlist_item i;
