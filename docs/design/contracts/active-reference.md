# Active snapshot reference, internal format 1

IR-36 and DR-RBL-12 require a reference-file swap after complete snapshot and
origin-sidecar writes. They do not specify that file's serialization. The core
artifact backend uses `.plugness/state/active.json` with canonical JSON plus one
LF, containing exactly `schema: 1` and `snapshot_id: "sha256:<64 lowercase hex>"`.
It is separate from the host-managed-file record `applied.json` (IF-HOST-54).

The reader accepts only this closed, canonical format, at most 256 bytes, from
a regular file. A missing reference means no active snapshot. An invalid
reference or unavailable/corrupt referenced artifact is an error; the reader
does not choose an older generation as a fallback. It captures one digest and
loads that generation's hash-verified snapshot and origin sidecar.

Publication prepares indexes and sidecar bytes before writing. It stores the
immutable snapshot, replaces the origin sidecar, then atomically replaces the
reference using a same-directory temporary file. Windows sharing violations
32/33 use up to four attempts with 2 ms intervals; these retry parameters are
internal policy, not new SRS timing requirements. Other failures are returned
without deleting the previous reference. Complete unreferenced artifacts may
remain after a failed final step.

The artifact backend checks integrity, not semantic approval. The separate
`config_publish::check` path runs source loading and static validation internally,
then binds its exact candidate bytes, sidecar, indexes, source observations and
extension hashes into a private-field, single-use `Checked` value. It accepts
neither a public inspection report nor a plan result as authorization. Unrun
applicable rules and unresolved diagnostics remain pending; configuration errors
are rejected. Catalog baseline tool classifications cannot be removed by caller
extensions. Publication rechecks extension hashes and all observed source files
before the first artifact write, and consumes the checked value.

Host-independent validation/pinning does not require all unrelated runtime/G0
work. This path does not authorize tool execution, host file application, or
runtime enforcement. The CLI has not yet been wired to this API.

Verification covers real snapshot/sidecar write failures, an injected final
reference failure, Windows sharing failures, and concurrent reference reads.
These checks do not claim crash durability of directory entries, a filesystem
snapshot against concurrent source edits, Linux execution, or kill-at-every-step
fault coverage.
