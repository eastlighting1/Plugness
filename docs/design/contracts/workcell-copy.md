# Copy-mode population

WBS 3.6.1.2, DR-WCL-03/04: `workcell_copy::populate` consumes a fresh
EmptyWorkcell reservation and copies an explicitly selected source directory.
It is the copy-mode primitive; it does not yet choose Git versus copy or start
a session. A CopiedWorkcell is returned only on complete success.

The root-relative `.plugness/state` subtree is excluded before it is opened;
the comparison is case-insensitive on Windows. Other `.plugness` content and
nested `other/.plugness/state` remain ordinary source data. A destination inside
the source is allowed only within that excluded subtree. Other overlap,
including self-copy and a source within the destination, is rejected. The
destination must initially be empty; all target creation is exclusive and never
overwrites a collision.

Existing directory ancestry is bound without following links or junctions.
Each source file is opened read-only with no write/delete sharing and verified
on that handle as a regular single-link disk file, without a reparse point.
The source ACL is not required to be private. New files receive protected
current-user/SYSTEM ACLs and are checked on their creation handles. Reads,
writes and SHA-256 computation stream through a 64KiB heap buffer. File size is
checked against the bounded byte budget and the held source's initial size;
successful files are synced before they enter the captured manifest.

The manifest has schema 1, `workcell_mode:copy`, and entries sorted by relative
UTF-8 path. File entries record path, kind, size and SHA-256; directory entries
preserve empty directories. The manifest hash uses the common canonical JSON
implementation. It describes the actual captured bytes/file set, not an atomic
snapshot of an entire source tree concurrently edited by another process.
It is returned in memory; copy_baseline::Store can now persist the original
bytes and manifest (see `copy-baseline.md`). It is not yet published as a
Fingerprint, session record or checkpoint.

Limits default to 100,000 discovered entries, 1GiB copied bytes and depth 64;
these are implementation resource safeguards, not new normative defaults.
Depth configuration is capped at 128 and byte values must fit canonical safe
integers. Enumeration consumes a shared entry budget before storing names, so
large sibling lists across recursion cannot bypass the entry bound.

On failure, no CopiedWorkcell is returned and partial directories/files remain.
Nothing is deleted, reused or retried implicitly. This preserves evidence and
does not bypass diff-before-delete requirements. Recovery, session binding of
the baseline, Git checkpoint initialization/fallback manifests, resume,
root creation and terminal cleanup remain unfinished. Linux native file access
is still Unsupported.

Tests cover binary files, empty directories, canonical manifest/hash, exclusion
scope/case, destination overlap, pre-existing content, entry/byte/depth limits,
and hardlink refusal. Native tests inspect actual file ACLs and sharing behavior.
Windows file-symlink creation failed with OS error 1314 even in an unrestricted
test run, so that dedicated physical test remains explicitly ignored/unverified;
the same-handle reparse rejection is implemented and directory junction rejection
was separately verified. No permission policy was weakened to make tests pass.
