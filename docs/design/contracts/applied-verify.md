# Applied managed-byte verification

`applied_verify::verify(host, snapshot, record, bytes)` validates a mutable typed
file record through the strict applied-record encoder, then verifies proposed
managed bytes without I/O. Only `claude` and `codex` host names are accepted.

- Whole files use the LF-normalized managed hash, preserving binary bytes.
- Blocks require matching managed hash and exactly the supplied snapshot identity.
  Optional `block_lines` must equal the located block's actual normalized count.
- JSON entries require a known host/path adapter: Claude `.mcp.json` or
  `.claude/settings.json`. Adapter ownership metadata and both per-entry and
  aggregate hashes must match. Unknown adapters and missing metadata fail.

All adapter results other than `ok` fail, including missing managed data, stale
snapshots, malformed JSON and modified content. User-owned shared-file bytes are
outside this projection: the commit coordinator must separately retain and
compare complete target hashes. Successful verification is not host acceptance,
path-write authorization, proof of a static instruction policy, or a complete
apply transaction. Whole/block path authorization remains with the coordinator.

## Transaction binding

`apply_transaction::prepare` is read-only and captures the existing applied record,
validates each proposed managed hash, binds matching target/record paths and
preflights exact original hashes. Removing old selected-host paths is refused
until a cleanup workflow exists. Proposed outputs must fit the subsequent read
limit. Selected host inventory is merged while other hosts remain unchanged.

After caller-controlled full plan acceptance and confirmation, `Prepared::execute`
checks the old record, runs backup and target phases, then verifies every resulting
full-file hash. It rechecks the old record before atomically publishing canonical
merged bytes. Equal record bytes skip replacement. Target or commit failures retain
the prior record and return explicit target/record status with backup locations.
A commit failure can leave new target bytes and an old record: this is intentional
visible partial state, not rollback or successful completion.

Snapshot acceptance/freshness, generated-file completeness and the CLI confirmation
flow are not established by this storage API. It is not yet exposed as successful
CLI apply. Static containment and rereads do not prevent hostile concurrent swaps
against unrelated writers. Cooperative transaction locking is described in apply-lock.md.

## Source-bound execution

`Prepared::with_evidence` binds sealed source observations to the same canonical
project root and candidate digest, producing `Bound`. Its execute path rechecks
under the apply OS lock before any backups, and again after target replacement
before applied-record commit. A late evidence failure leaves explicit partial
state and usable backups, rather than recording success. The unbound Prepared
executor remains a lower-level storage primitive; future production apply must
use bound execution and supply the other acceptance evidence.

A new candidate may legitimately differ from the previous active snapshot:
apply recompiles changed sources (DR-RBL-01). Active is a competing-publication
baseline, not an equality prerequisite against the new candidate. Resources-only
candidate identity does not substitute for input-byte/stamp observations.
