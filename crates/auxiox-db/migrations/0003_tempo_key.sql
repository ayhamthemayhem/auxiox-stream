-- SCAN-009: tempo (BPM) and musical key per file, detected from the audio by the analysis
-- pass and read from tags (BPM/TBPM/tmpo, INITIALKEY/KEY/TKEY). Keys are stored as a code:
-- 0–11 are C…B major, 12–23 are C…B minor (auxiox_audio::Key::code).
ALTER TABLE audio_file ADD COLUMN bpm REAL;
ALTER TABLE audio_file ADD COLUMN bpm_confidence REAL;
ALTER TABLE audio_file ADD COLUMN musical_key INTEGER CHECK (musical_key BETWEEN 0 AND 23);
ALTER TABLE audio_file ADD COLUMN key_confidence REAL;
ALTER TABLE audio_file ADD COLUMN tag_bpm REAL;
ALTER TABLE audio_file ADD COLUMN tag_key INTEGER CHECK (tag_key BETWEEN 0 AND 23);

-- Which revision of the analysis produced the stored results (auxiox_scanner::analysis::
-- REVISION). Files below the current revision are analysed again, so existing libraries get
-- tempo and key without a rescan. Revision 1 was loudness, true peak and Chromaprint.
ALTER TABLE audio_file ADD COLUMN analysis_revision INTEGER NOT NULL DEFAULT 0;
UPDATE audio_file SET analysis_revision = 1 WHERE analyzed_at IS NOT NULL;

DROP INDEX audio_file_pending_analysis;
CREATE INDEX audio_file_analysis_revision ON audio_file (analysis_revision) WHERE deleted_at IS NULL;
