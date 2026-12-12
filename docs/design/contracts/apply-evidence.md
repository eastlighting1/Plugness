# Prepared apply evidence

`apply_evidence::capture` constructs a private-field seal from a canonical project
root, a document whose computed candidate ID matches the proposed snapshot, fresh
bounded local-input observations and observed extension code. All declared
extensions must be pinned and match for this seal; this is an evidence boundary,
not a broader claim that unpinned extensions are schema-invalid. No files are
written and no code is executed.

The active reference is captured as an optional concurrency baseline, independently
of the candidate ID. First apply with no active reference and apply of newer source
with an older active reference are valid. Requiring equality would prevent the
stale-source recovery prescribed by FR-FEP-11/PLG-9003 and the apply compilation
path of DR-RBL-01. Reference changes across capture/recheck are rejected.

`Seal::matches` binds the canonical root and snapshot ID. `Seal::recheck` verifies
input raw-byte hashes/stamps, extension hashes and the active baseline again. The
transaction should call it under the apply lock and before final record commit.
Candidate IDs cover resources only, so equal IDs do not replace source observation.

Scope limits: this does not prove complete semantic/host acceptance, host manifest
freshness, frontend binary or lock-file identity, remote pack availability, or
stored active-artifact integrity. Pack inputs are not local files and follow the
shared source reader's pack exclusion. A malformed active reference is an explicit
error; a baseline ID is not certification of its artifacts. Publication/activation
of the new candidate is a separate coordinator step. Rechecks detect observed
changes, not hostile concurrent filesystem swaps or ABA. The caller supplies the
same text-classification policy for extension hashing at capture and recheck.
