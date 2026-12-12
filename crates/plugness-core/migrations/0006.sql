-- ADR-031 adds artifact and index_build without changing existing chain bytes.
DROP TRIGGER trail_no_delete;
DROP TRIGGER trail_no_update;
DROP TRIGGER trail_no_replace;
CREATE TABLE trail_v6 (
    schema INTEGER NOT NULL DEFAULT 1,
    domain TEXT NOT NULL,
    seq INTEGER NOT NULL CHECK (seq >= 1),
    type TEXT NOT NULL CHECK (type IN ('session_start','session_end','decision','shield','check_result','state_transition','config_change','config_applied','approval_request','approval_decision','control','delegation','message','acceptance','write_intent','write_result','host_event','redaction','egress','cache_hit','usage_unknown','unmanaged_session','artifact','index_build','alarm')),
    time INTEGER NOT NULL,
    session TEXT,
    task TEXT,
    attempt TEXT,
    actor TEXT NOT NULL CHECK (actor IN ('agent','operator','plugness','host')),
    live_revision INTEGER NOT NULL DEFAULT 0,
    payload TEXT,
    payload_digest TEXT NOT NULL,
    prev_hash TEXT NOT NULL,
    hash TEXT NOT NULL,
    PRIMARY KEY (domain, seq)
);
INSERT INTO trail_v6 SELECT * FROM trail;
DROP TABLE trail;
ALTER TABLE trail_v6 RENAME TO trail;
CREATE INDEX ix_trail_session ON trail (domain, session, seq);
CREATE INDEX ix_trail_task ON trail (domain, task, seq);
CREATE INDEX ix_trail_type ON trail (domain, type, seq);
CREATE UNIQUE INDEX ux_trail_hash ON trail (domain, hash);
CREATE TRIGGER trail_no_update BEFORE UPDATE ON trail
WHEN NOT (NEW.payload IS NULL
    AND NEW.schema IS OLD.schema AND NEW.domain IS OLD.domain AND NEW.seq IS OLD.seq
    AND NEW.type IS OLD.type AND NEW.time IS OLD.time AND NEW.session IS OLD.session
    AND NEW.task IS OLD.task AND NEW.attempt IS OLD.attempt AND NEW.actor IS OLD.actor
    AND NEW.live_revision IS OLD.live_revision AND NEW.payload_digest IS OLD.payload_digest
    AND NEW.prev_hash IS OLD.prev_hash AND NEW.hash IS OLD.hash)
BEGIN SELECT RAISE(ABORT, 'trail is append-only except payload redaction'); END;
CREATE TRIGGER trail_no_delete BEFORE DELETE ON trail
BEGIN SELECT RAISE(ABORT, 'trail deletion is forbidden'); END;
-- REPLACE otherwise removes a conflicting row without DELETE triggers when
-- recursive_triggers is off. This guard protects both unique identities.
CREATE TRIGGER trail_no_replace BEFORE INSERT ON trail
WHEN EXISTS (SELECT 1 FROM trail WHERE domain = NEW.domain AND (seq = NEW.seq OR hash = NEW.hash))
BEGIN SELECT RAISE(ABORT, 'trail replacement is forbidden'); END;



CREATE TABLE knowledge_versions (
 domain TEXT NOT NULL, name TEXT NOT NULL, version INTEGER NOT NULL,
 index_id TEXT NOT NULL, documents INTEGER NOT NULL, chunks INTEGER NOT NULL,
 created INTEGER NOT NULL, PRIMARY KEY(domain,version)
);
CREATE TABLE knowledge_current (
 domain TEXT NOT NULL, name TEXT NOT NULL, version INTEGER NOT NULL,
 PRIMARY KEY(domain,name), FOREIGN KEY(domain,version) REFERENCES knowledge_versions(domain,version)
);
CREATE TABLE knowledge_pins (
 domain TEXT NOT NULL, session TEXT NOT NULL, version INTEGER NOT NULL,
 PRIMARY KEY(domain,session), FOREIGN KEY(domain,version) REFERENCES knowledge_versions(domain,version)
);
CREATE TABLE watch_state (
 domain TEXT NOT NULL, alarm TEXT NOT NULL, state TEXT NOT NULL,
 since INTEGER NOT NULL, evaluated INTEGER NOT NULL,
 PRIMARY KEY(domain,alarm)
);
CREATE TABLE watch_bookkeeping (
 domain TEXT NOT NULL, key TEXT NOT NULL, value INTEGER NOT NULL,
 PRIMARY KEY(domain,key)
);
CREATE TABLE watch_notifications (
 domain TEXT NOT NULL, alarm TEXT NOT NULL, time INTEGER NOT NULL,
 payload TEXT NOT NULL, attempted INTEGER NOT NULL DEFAULT 0,
 PRIMARY KEY(domain,alarm,time)
);
CREATE TABLE input_shield_state (
 domain TEXT NOT NULL, session TEXT NOT NULL,
 flagged INTEGER NOT NULL CHECK(flagged IN (0,1)),
 PRIMARY KEY(domain,session)
);
UPDATE schema_meta SET value=6 WHERE domain='*' AND key='db_schema';
