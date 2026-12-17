-- SCAN-007: failed analyses are tried again. `analysis_env` is what the last attempt ran
-- with (auxiox_scanner::analysis::environment: the server version and the ffmpeg it found).
-- A file whose analysis failed is due again when that changes, and otherwise once a day.
-- Failures recorded before this migration have none, so they are retried once at the next
-- analysis pass.
ALTER TABLE audio_file ADD COLUMN analysis_env TEXT;
CREATE INDEX audio_file_analysis_failed ON audio_file (analyzed_at)
    WHERE analysis_error IS NOT NULL AND deleted_at IS NULL;
