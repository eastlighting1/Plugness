# Apply backup record

The pure `backup_record` module implements IF-HOST-53's backup directory suffix
and manifest encoding. It performs no filesystem access and reads no clock.
`directory(timestamp, snapshot)` accepts `YYYYMMDDTHHMMSSZ` with Gregorian
years 0001–9999, a valid date, hours 00–23 and minutes/seconds 00–59. It returns
`<timestamp>-<first eight snapshot hex digits>`. Leap-second syntax is rejected.

`encode(snapshot, host, files)` accepts `claude` or `codex`, sorts rows by project
path, and writes canonical JSON followed by one LF:

```json
{"schema":1,"snapshot_id":"sha256:<hex>","host":"claude","files":[{"path":"CLAUDE.md","existed":false,"sha256_before":null}]}
```

`File.sha256_before` is the hash of exact original bytes, with no line-ending
normalization. `None` means absent; an existing empty file has its SHA-256 hash
and `existed: true`. The caller must hash bytes it actually observed and copy
those same bytes. Encoding is not evidence that a backup exists.

Paths must be non-root portable `ProjectPath` values. Duplicate paths,
conservative Unicode uppercase aliases, file/ancestor collisions, overlap with
the backup manifest `backup.json`, and overlap with `.plugness/state/backups`
are rejected. Case-fold rejection is conservative, not a complete filesystem
identity model. Containment, symlinks/reparse points, fresh observations,
exclusive directory creation, atomic publication and cleanup belong to the
effectful layer. An existing backup directory must never be silently reused or
overwritten. No-op apply must skip backup creation entirely (IF-HOST-47).

## Effectful backup phase

Core `apply_backup::prepare` validates the complete path set, observes bounded
original bytes, checks proposal hashes, and filters byte-identical targets.
`Prepared::store` re-reads changed originals before any mutation, exclusively
claims a timestamp directory, publishes independent byte copies, and writes
`backup.json` last. An unchanged set returns `None` without creating directories.
A timestamp collision refuses to merge; a failure may leave an incomplete backup
directory but never changes managed files or `applied.json`.

The caller must complete plan gates and confirmation before storing. This API is
not yet the CLI apply transaction: target writes, per-file partial states and
applied-record publication remain separate. A successful backup does not freeze
originals; the future writer must recheck them immediately before replacement.
Directory traversal rejects observed symlinks/reparse points and non-directories.
This is not protection against hostile concurrent ancestor swaps. Unix symlink
coverage is present but was not executed by the Windows verification run.

## Target replacement phase

`apply_files::execute` validates proposals and completes backups before the first
managed-target write. Targets run in sorted path order with fresh before-hash
checks; newly created parents are checked before a second observation. Replacement
uses the existing atomic-file helper. On the first failure remaining targets are
not written; the report distinguishes unchanged, written, failed and not-written.
Internal `.plugness/state` targets are rejected. This phase never publishes
`applied.json`; the transaction coordinator must retain its previous version on
failure and commit a validated merged record only after all target writes succeed.
Confirmation and full plan gates remain caller obligations, not inferred from a
successful backup. Concurrent hostile ancestor swaps remain outside the current
static containment checks.
