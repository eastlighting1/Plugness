-- Schema 2: repeated host-session history, with one active attempt per session.
-- Caller validates existing data and executes this entire migration transactionally.
DROP INDEX ux_attempts_session;
CREATE UNIQUE INDEX ux_attempts_session ON attempts (domain, session_id) WHERE ended IS NULL;
CREATE TRIGGER attempts_session_insert BEFORE INSERT ON attempts
BEGIN
    SELECT CASE WHEN EXISTS (
        SELECT 1 FROM attempts WHERE domain=NEW.domain AND attempt_id=NEW.attempt_id
    ) OR EXISTS (
        SELECT 1 FROM attempts WHERE domain=NEW.domain AND session_id=NEW.session_id
        AND (task_id IS NOT NEW.task_id OR host IS NOT NEW.host
             OR (NEW.ended IS NULL AND ended IS NULL))
    ) THEN RAISE(ABORT, 'attempt session identity conflict') END;
END;
CREATE TRIGGER attempts_session_update BEFORE UPDATE ON attempts
BEGIN
    SELECT CASE WHEN NEW.domain IS NOT OLD.domain OR NEW.attempt_id IS NOT OLD.attempt_id
        OR NEW.task_id IS NOT OLD.task_id OR NEW.session_id IS NOT OLD.session_id
        OR NEW.host IS NOT OLD.host OR EXISTS (
            SELECT 1 FROM attempts WHERE domain=NEW.domain AND session_id=NEW.session_id
            AND (domain IS NOT OLD.domain OR attempt_id IS NOT OLD.attempt_id)
            AND (task_id IS NOT NEW.task_id OR host IS NOT NEW.host
                 OR (NEW.ended IS NULL AND ended IS NULL))
        ) THEN RAISE(ABORT, 'attempt session identity conflict') END;
END;
UPDATE schema_meta SET value=2 WHERE domain='*' AND key IN ('db_schema','ledger_schema');
