-- M4 queue leases, explicit dispatch attribution and persisted contracts/notes.
ALTER TABLE leases ADD COLUMN policy_id TEXT NOT NULL DEFAULT 'explicit';
ALTER TABLE hub_queue ADD COLUMN lease_token TEXT;
ALTER TABLE hub_queue ADD COLUMN lease_expires INTEGER;
ALTER TABLE hub_queue ADD COLUMN acked_at INTEGER;
CREATE TRIGGER clear_finished_handles AFTER UPDATE OF state ON tasks
WHEN NEW.state IN ('done','failed','cancelled') AND OLD.state NOT IN ('done','failed','cancelled')
BEGIN
 UPDATE handles SET session_id=NULL,version=version+1,updated=NEW.updated
 WHERE domain=NEW.domain AND task_id=NEW.task_id AND session_id IS NOT NULL;
END;
CREATE TABLE task_contracts (
 domain TEXT NOT NULL, task_id TEXT NOT NULL, version INTEGER NOT NULL,
 body TEXT NOT NULL, brief TEXT NOT NULL, created INTEGER NOT NULL,
 PRIMARY KEY(domain,task_id,version),
 FOREIGN KEY(domain,task_id) REFERENCES tasks(domain,task_id)
);
CREATE TABLE notifications (
 domain TEXT NOT NULL, notification_id TEXT NOT NULL, digest TEXT NOT NULL,
 status TEXT NOT NULL CHECK(status IN ('reserved','delivered','failed')),
 detail TEXT NOT NULL, PRIMARY KEY(domain,notification_id)
);
CREATE TABLE route_requests (
 domain TEXT NOT NULL, approval_id TEXT NOT NULL, request TEXT NOT NULL,
 candidates TEXT NOT NULL, PRIMARY KEY(domain,approval_id)
);
CREATE TABLE shared_notes (
 domain TEXT NOT NULL, name TEXT NOT NULL, seq INTEGER NOT NULL,
 author TEXT NOT NULL, text TEXT NOT NULL, prev_hash TEXT NOT NULL, hash TEXT NOT NULL,
 created INTEGER NOT NULL, PRIMARY KEY(domain,name,seq)
);
CREATE TABLE approvals_m4 (
 domain TEXT NOT NULL, approval_id TEXT NOT NULL,
 kind TEXT NOT NULL CHECK(kind IN ('ask','live_change','reconcile','route_review')),
 session_id TEXT, task_id TEXT,
 status TEXT NOT NULL CHECK(status IN ('pending','approved','denied','timeout','cancelled','consumed')),
 subject_digest TEXT NOT NULL, subject_summary TEXT NOT NULL,
 requested INTEGER NOT NULL, expires INTEGER NOT NULL, decided INTEGER, decided_by TEXT, consumed INTEGER,
 PRIMARY KEY(domain,approval_id)
);
INSERT INTO approvals_m4 SELECT * FROM approvals;
DROP TABLE approvals;
ALTER TABLE approvals_m4 RENAME TO approvals;
CREATE INDEX ix_approvals_open ON approvals(domain,status,expires);
CREATE INDEX ix_approvals_task ON approvals(domain,task_id);
CREATE TABLE runtime_turns(domain TEXT NOT NULL, task_id TEXT NOT NULL, attempt_id TEXT NOT NULL, session_id TEXT NOT NULL, turn_no INTEGER NOT NULL, started INTEGER NOT NULL, PRIMARY KEY(domain,task_id,turn_no));
CREATE TABLE hub_receipts(domain TEXT NOT NULL,message_id TEXT NOT NULL,task_id TEXT NOT NULL,processed INTEGER NOT NULL,PRIMARY KEY(domain,message_id));
CREATE TABLE task_authority(domain TEXT NOT NULL,task_id TEXT NOT NULL,tools TEXT NOT NULL,thread TEXT NOT NULL,budget TEXT NOT NULL,scope TEXT NOT NULL,PRIMARY KEY(domain,task_id));
CREATE TRIGGER task_authority_immutable BEFORE UPDATE ON task_authority BEGIN SELECT RAISE(ABORT,'task authority is immutable'); END;
CREATE TABLE note_alerts(domain TEXT NOT NULL,session_id TEXT NOT NULL,name TEXT NOT NULL,detected INTEGER NOT NULL,PRIMARY KEY(domain,session_id));
UPDATE schema_meta SET value=5 WHERE domain='*' AND key='db_schema';

CREATE TABLE hub_inputs(seq INTEGER PRIMARY KEY AUTOINCREMENT,domain TEXT NOT NULL,task_id TEXT NOT NULL,message_id TEXT NOT NULL,payload TEXT NOT NULL,delivered_attempt TEXT,UNIQUE(domain,message_id));
