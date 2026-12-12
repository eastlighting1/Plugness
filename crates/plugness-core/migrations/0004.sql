-- Artifact backend metadata is immutable alongside the content identity.
ALTER TABLE artifact_index ADD COLUMN media_type TEXT NOT NULL DEFAULT 'application/octet-stream';
CREATE TRIGGER artifact_media_immutable BEFORE UPDATE OF media_type ON artifact_index
WHEN NEW.media_type IS NOT OLD.media_type
BEGIN SELECT RAISE(ABORT, 'artifact media type is immutable'); END;
UPDATE schema_meta SET value=4 WHERE domain='*' AND key='db_schema';
