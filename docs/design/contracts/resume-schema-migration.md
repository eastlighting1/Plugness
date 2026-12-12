# Resume attempt history: schema 2 decision

WBS 3.5.1 and 3.6.4.2 / 3.7.1 require stored host sessions to survive retries.
DR-SVL-01 selects a stored host session and RT-SES-24 requires a new attempt
when it resumes. Annex E section 13.2.2's unconditional unique
`(domain, session_id)` index prevents that required behavior. This implementation
decision gives the explicit resume behavior precedence over the conflicting
index definition; it does not rewrite the original baseline or migration 0001.

Migration 0002 changes that index to uniqueness among active attempts
(`ended IS NULL`). A completed/lost/aborted row can coexist with a new attempt
for the same Domain, task, host and stored session. Two active attempts for the
same Domain/session cannot coexist. The session's history cannot be reassigned
to another task or host. Identical session strings in separate Domains remain
independent, preserving the existing Domain boundary.

SQLite REPLACE can delete rows that conflict with uniqueness constraints.
Before-write triggers therefore reject replacement of an existing attempt or
active session, including `INSERT OR REPLACE` and `UPDATE OR REPLACE`; relying
on a DELETE trigger would depend on SQLite's recursive-trigger setting.
See [SQLite conflict handling](https://www.sqlite.org/lang_conflict.html).
Attempt identity updates are rejected; ordinary end/outcome updates remain
available. This is not a completed Ledger transition API or retention policy.

The schema versions become database 2, ledger 2, Trail 1. A writable Store
upgrades version 1 in one IMMEDIATE transaction. A failed migration rolls back
the index, triggers and version updates, retaining the previous data. Read-only
opens may inspect supported version 1 or 2 without performing a migration.
Mixed or future version tuples are refused. Migration does not create attempts,
launch hosts, claim tasks, alter the Trail, or prove a checkpoint can be restored.

The initial version/object check uses one read snapshot, avoiding mixed versions
when another opener commits an upgrade concurrently. This snapshot ends before
WAL configuration. WAL transition retries only SQLite `DatabaseBusy`, with one
configured busy-timeout budget shared across attempts; zero timeout does not
retry. The IMMEDIATE migration transaction rechecks the current schema. Version
2 opens also check the expected session index and guard-trigger definitions and
refuse missing or altered objects rather than silently repairing them.
