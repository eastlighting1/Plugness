# SQLite schema and migrations

Current database/ledger schema is 2 and Trail schema remains 1. Migration 0001
is preserved as the original baseline below. Migration 0002 supports repeated
attempts for a resumed host session while preserving history and excluding
concurrent active attempts for that session; see
[the schema 2 decision](resume-schema-migration.md).

Migration `crates/plugness-core/migrations/0001.sql` implements the fourteen
logical tables in SRS Annex E §13.2. It contains only schema creation and initial
`schema_meta` rows; connection PRAGMAs and transaction boundaries belong to the
store. The store must use `.plugness/state/plugness.db`, WAL, foreign keys ON,
synchronous FULL, and the configured `store.busy_timeout` (default 5000 ms), per
E §13.1 and RT-REC-02. Migration must run inside one `BEGIN IMMEDIATE` transaction.

The version rows are `('*','db_schema',1)`, `('*','trail_schema',1)`, and
`('*','ledger_schema',1)`. The binary must inspect all supported schema-version
keys before applying any migration and refuse a higher version (RT-DAT-09).
This migration is deliberately not idempotent SQL: replaying it against existing
tables is an error, rather than silently accepting a partial or unrelated schema.

All thirteen ordinary tables have `domain TEXT NOT NULL` and domain-first primary
keys. Every explicit unique index starts with domain. The non-unique expiration
indexes intentionally match the dictionary's unscoped expiration columns. The
declared composite foreign keys are tasks' parent task, attempts' task, and leases'
task; extra foreign keys are not inferred from names of optional identifiers.
The dictionary's types, nullability, defaults, state/kind sets, lease pairing,
attempt completion pairing and boolean checks are expressed in SQL.

Trail updates are forbidden except for setting payload to NULL while every other
column remains identical. Trail deletion is forbidden. An additional insertion
guard blocks replacement through either unique identity, because SQLite REPLACE
can bypass DELETE triggers when recursive triggers are disabled. Artifact content
checksum, location and version changes are forbidden; replacement is also blocked.
These guards do not themselves append redaction evidence, compute hash chains,
authorize retention, or prove record-before-execute. Those operations require the
store/runtime transaction APIs. A caller must not receive unrestricted SQL access.

## Explicit specification limits

- E §13.2.10 requires `knowledge_fts` to be an FTS5 virtual table with exactly the
  listed columns and `unicode61` tokenizer. SQLite FTS5 does not support NOT NULL
  or composite primary-key constraints on those columns, and creates internal
  shadow tables. Consequently the broad RT-DAT-01 "all fourteen" wording cannot
  be satisfied entirely by SQLite schema constraints together with the exact
  prescribed virtual-table definition. The future Knowledge adapter must enforce
  domain/index-version presence and both filters. Schema enumeration must count
  fourteen logical tables, excluding FTS5 shadow tables. No blanket RT-DAT-01
  completion is claimed until the adapter/tests resolve that requirement.
- Handles use an equivalent SQL GLOB/length check for Annex B RS-TYPE-03 instead
  of requiring a custom SQLite regexp function. Annex A1 DR-HDL-01 uses a stricter
  letter-first Domain pattern, whereas Annex B permits a digit first. The schema
  follows the resource type pattern; declared Domain membership and scoped-row
  consistency remain adapter validation, not silently invented SQL constraints.
- JSON columns remain TEXT as specified. RFC 8785 canonicality is not expressible
  by ordinary SQLite JSON validity checks and must be enforced by typed writers.
- File ACLs/modes, further schema evolution, retention scheduling and
  chain verification are separate RT-DAT-14/15 deliverables. Creating the tables
  does not complete WBS 3.5.1.

## Rust connection boundary

`sqlite_store::Store::open` requires a typed DomainId and explicit project root.
Public configuration/version calls also require that same Domain; the raw
connection is private. Bundled rusqlite 0.32.1 initializes the migration inside
BEGIN IMMEDIATE and validates schema_meta db/trail/ledger versions. Unknown
nonempty schemas and unsupported version tuples are refused rather than overwritten.
Connections use WAL, synchronous FULL, foreign_keys ON and caller-configurable
busy_timeout (default 5000ms, RT-REC-02). Version checking precedes persistent
journal-mode changes. A writable version-1 open migrates atomically to version 2;
read-only opens accept both supported versions without migration. Reopening a
current database does not rerun migration.

Windows tests execute the actual bundled database, inspect all14 logical tables
and domain-first primary keys (FTS exception above), exercise cross-domain FK and
state checks, Trail mutation/delete/replace rejection and payload-null redaction,
and hold one writer while another times out. Dropping the first transaction
rolls back its insert and releases the writer lock.

This is the schema/connection foundation, not complete WBS3.5.1. Domain-scoped
runtime CRUD and transaction services, full column-by-column conformance tests,
retention chain verification, future migration paths, integrity recovery, and
RT-DAT-14 Linux modes/Windows current-user-only ACL verification remain pending.
The current path checks are not a hostile concurrent filesystem sandbox.
