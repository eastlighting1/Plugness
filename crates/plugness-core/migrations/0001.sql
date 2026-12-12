-- Schema 1: SRS Annex E 13.2. Caller owns BEGIN IMMEDIATE and connection PRAGMAs.
CREATE TABLE tasks (
    domain TEXT NOT NULL,
    task_id TEXT NOT NULL,
    parent_task_id TEXT,
    blueprint TEXT NOT NULL,
    contract_version INTEGER NOT NULL DEFAULT 1 CHECK (contract_version >= 1),
    state TEXT NOT NULL CHECK (state IN ('queued','claimed','running','waiting','checking','reconcile','cancelling','done','failed','cancelled')),
    reason TEXT,
    epoch INTEGER NOT NULL DEFAULT 0 CHECK (epoch >= 0),
    lease_owner TEXT,
    lease_expires INTEGER,
    attempt_count INTEGER NOT NULL DEFAULT 0,
    created INTEGER NOT NULL,
    updated INTEGER NOT NULL,
    origin TEXT NOT NULL CHECK (origin IN ('plugness','host')),
    not_before INTEGER NOT NULL DEFAULT 0,
    waiting_deadline INTEGER,
    PRIMARY KEY (domain, task_id),
    FOREIGN KEY (domain, parent_task_id) REFERENCES tasks (domain, task_id),
    CHECK ((lease_owner IS NULL AND lease_expires IS NULL)
        OR (lease_owner IS NOT NULL AND lease_expires IS NOT NULL AND state IN ('claimed','running','waiting')))
);
CREATE INDEX ix_tasks_claim ON tasks (domain, state, not_before, created, task_id);
CREATE INDEX ix_tasks_parent ON tasks (domain, parent_task_id);
CREATE INDEX ix_tasks_lease ON tasks (lease_expires) WHERE lease_expires IS NOT NULL;

CREATE TABLE attempts (
    domain TEXT NOT NULL,
    attempt_id TEXT NOT NULL,
    task_id TEXT NOT NULL,
    contract_version INTEGER NOT NULL,
    session_id TEXT NOT NULL,
    host TEXT NOT NULL CHECK (host IN ('claude','codex')),
    fingerprint TEXT NOT NULL,
    started INTEGER NOT NULL,
    ended INTEGER,
    outcome TEXT CHECK (outcome IN ('submitted','aborted','lost')),
    artifact_keys TEXT NOT NULL DEFAULT '[]',
    check_failures INTEGER NOT NULL DEFAULT 0,
    last_heartbeat INTEGER,
    host_pid INTEGER,
    PRIMARY KEY (domain, attempt_id),
    FOREIGN KEY (domain, task_id) REFERENCES tasks (domain, task_id),
    CHECK ((ended IS NULL AND outcome IS NULL) OR (ended IS NOT NULL AND outcome IS NOT NULL))
);
CREATE UNIQUE INDEX ux_attempts_session ON attempts (domain, session_id);
CREATE INDEX ix_attempts_task ON attempts (domain, task_id, started);

CREATE TABLE handles (
    domain TEXT NOT NULL,
    handle TEXT NOT NULL,
    session_id TEXT,
    task_id TEXT,
    version INTEGER NOT NULL DEFAULT 0,
    updated INTEGER NOT NULL,
    PRIMARY KEY (domain, handle),
    -- RS-TYPE-03 equivalent without an application-defined regexp function.
    CHECK (instr(handle, '@') BETWEEN 2 AND 65
        AND length(handle) - instr(handle, '@') BETWEEN 1 AND 64
        AND substr(handle, 1, 1) GLOB '[a-z0-9]'
        AND substr(handle, instr(handle, '@') + 1, 1) GLOB '[a-z0-9]'
        AND substr(handle, 1, instr(handle, '@') - 1) NOT GLOB '*[^a-z0-9-]*'
        AND substr(handle, instr(handle, '@') + 1) NOT GLOB '*[^a-z0-9-]*')
);
CREATE UNIQUE INDEX ux_handles_active ON handles (domain, session_id) WHERE session_id IS NOT NULL;
CREATE INDEX ix_handles_task ON handles (domain, task_id);

CREATE TABLE leases (
    domain TEXT NOT NULL,
    lease_id TEXT NOT NULL,
    task_id TEXT NOT NULL,
    owner TEXT NOT NULL,
    granted INTEGER NOT NULL,
    lease_ms INTEGER NOT NULL CHECK (lease_ms > 0),
    expires INTEGER NOT NULL,
    released INTEGER,
    release_reason TEXT,
    PRIMARY KEY (domain, lease_id),
    FOREIGN KEY (domain, task_id) REFERENCES tasks (domain, task_id)
);
CREATE INDEX ix_leases_task ON leases (domain, task_id);
CREATE INDEX ix_leases_open ON leases (expires) WHERE released IS NULL;

CREATE TABLE trail (
    schema INTEGER NOT NULL DEFAULT 1,
    domain TEXT NOT NULL,
    seq INTEGER NOT NULL CHECK (seq >= 1),
    type TEXT NOT NULL CHECK (type IN ('session_start','session_end','decision','shield','check_result','state_transition','config_change','config_applied','approval_request','approval_decision','control','delegation','message','acceptance','write_intent','write_result','host_event','redaction','egress','cache_hit','usage_unknown','unmanaged_session')),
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

CREATE TABLE approvals (
    domain TEXT NOT NULL,
    approval_id TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('ask','live_change','reconcile')),
    session_id TEXT,
    task_id TEXT,
    status TEXT NOT NULL CHECK (status IN ('pending','approved','denied','timeout','cancelled','consumed')),
    subject_digest TEXT NOT NULL,
    subject_summary TEXT NOT NULL,
    requested INTEGER NOT NULL,
    expires INTEGER NOT NULL,
    decided INTEGER,
    decided_by TEXT,
    consumed INTEGER,
    PRIMARY KEY (domain, approval_id)
);
CREATE INDEX ix_approvals_open ON approvals (domain, status, expires);
CREATE INDEX ix_approvals_task ON approvals (domain, task_id);

CREATE TABLE hub_queue (
    domain TEXT NOT NULL,
    message_id TEXT NOT NULL,
    seq INTEGER NOT NULL,
    from_handle TEXT NOT NULL,
    to_handle TEXT NOT NULL,
    task_id TEXT,
    type TEXT NOT NULL CHECK (type IN ('assign','amend','question','progress','submit','cancel')),
    payload TEXT NOT NULL,
    chain TEXT NOT NULL DEFAULT '[]',
    enqueued INTEGER NOT NULL,
    deliver_after INTEGER NOT NULL DEFAULT 0,
    delivery_count INTEGER NOT NULL DEFAULT 0,
    state TEXT NOT NULL CHECK (state IN ('queued','delivered','acked')),
    PRIMARY KEY (domain, message_id)
);
CREATE INDEX ix_hub_queue_next ON hub_queue (domain, to_handle, state, seq);

CREATE TABLE hub_dead (
    domain TEXT NOT NULL,
    message_id TEXT NOT NULL,
    raw TEXT NOT NULL,
    reason TEXT NOT NULL,
    detail TEXT,
    dead_at INTEGER NOT NULL,
    PRIMARY KEY (domain, message_id, dead_at)
);
CREATE INDEX ix_hub_dead_time ON hub_dead (domain, dead_at);

CREATE TABLE result_cache (
    domain TEXT NOT NULL,
    key TEXT NOT NULL,
    blueprint_hash TEXT NOT NULL,
    data_version TEXT NOT NULL,
    plugness_version TEXT NOT NULL,
    result BLOB NOT NULL,
    created INTEGER NOT NULL,
    expires INTEGER NOT NULL,
    hit_count INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (domain, key)
);
CREATE INDEX ix_result_cache_bp ON result_cache (domain, blueprint_hash);
CREATE INDEX ix_result_cache_exp ON result_cache (expires);

CREATE TABLE artifact_index (
    domain TEXT NOT NULL,
    key TEXT NOT NULL,
    task_id TEXT NOT NULL,
    attempt_id TEXT,
    name TEXT NOT NULL,
    version INTEGER NOT NULL DEFAULT 1,
    checksum TEXT NOT NULL,
    size INTEGER NOT NULL,
    location TEXT NOT NULL,
    created INTEGER NOT NULL,
    late INTEGER NOT NULL DEFAULT 0 CHECK (late IN (0,1)),
    ref_tasks TEXT NOT NULL DEFAULT '[]',
    PRIMARY KEY (domain, key)
);
CREATE INDEX ix_artifact_task ON artifact_index (domain, task_id);
CREATE TRIGGER artifact_index_immutable BEFORE UPDATE ON artifact_index
WHEN NEW.checksum IS NOT OLD.checksum OR NEW.location IS NOT OLD.location OR NEW.version IS NOT OLD.version
BEGIN SELECT RAISE(ABORT, 'artifact version content is immutable'); END;
CREATE TRIGGER artifact_index_no_replace BEFORE INSERT ON artifact_index
WHEN EXISTS (SELECT 1 FROM artifact_index WHERE domain = NEW.domain AND key = NEW.key)
BEGIN SELECT RAISE(ABORT, 'artifact replacement is forbidden'); END;

-- E13.2.10 explicitly specifies FTS5; NOT NULL and composite PK constraints
-- cannot be declared on virtual-table columns. The scoped adapter must enforce
-- domain/index_version presence on writes and filters on reads.
CREATE VIRTUAL TABLE knowledge_fts USING fts5(
    domain UNINDEXED,
    index_version UNINDEXED,
    doc_id UNINDEXED,
    doc_version UNINDEXED,
    chunk_id UNINDEXED,
    path UNINDEXED,
    line_start UNINDEXED,
    line_end UNINDEXED,
    body,
    tokenize='unicode61'
);

CREATE TABLE usage (
    domain TEXT NOT NULL,
    attempt_id TEXT NOT NULL,
    turn_no INTEGER NOT NULL CHECK (turn_no >= 1),
    task_id TEXT NOT NULL,
    session_id TEXT NOT NULL,
    started INTEGER NOT NULL,
    ended INTEGER,
    model TEXT,
    tokens_input INTEGER,
    tokens_output INTEGER,
    tokens_cache_read INTEGER,
    tokens_cache_write INTEGER,
    cost_micro_usd INTEGER,
    estimated INTEGER NOT NULL DEFAULT 0 CHECK (estimated IN (0,1)),
    price_table_version TEXT,
    day INTEGER NOT NULL,
    applied_rev INTEGER NOT NULL DEFAULT 0,
    tool_digest TEXT,
    repeat_count INTEGER NOT NULL DEFAULT 0,
    diff_digest TEXT,
    PRIMARY KEY (domain, attempt_id, turn_no)
);
CREATE INDEX ix_usage_session ON usage (domain, session_id);
CREATE INDEX ix_usage_task ON usage (domain, task_id);
CREATE INDEX ix_usage_day ON usage (domain, day);

CREATE TABLE metrics_buffer (
    domain TEXT NOT NULL,
    metric_id INTEGER NOT NULL,
    name TEXT NOT NULL,
    unit TEXT NOT NULL,
    value INTEGER NOT NULL,
    labels TEXT NOT NULL,
    observed INTEGER NOT NULL,
    exported INTEGER,
    PRIMARY KEY (domain, metric_id)
);
CREATE INDEX ix_metrics_pending ON metrics_buffer (domain, exported, observed);

CREATE TABLE schema_meta (
    domain TEXT NOT NULL DEFAULT '*',
    key TEXT NOT NULL,
    value INTEGER NOT NULL,
    PRIMARY KEY (domain, key)
);
INSERT INTO schema_meta (domain, key, value) VALUES
    ('*', 'db_schema', 1), ('*', 'trail_schema', 1), ('*', 'ledger_schema', 1);
