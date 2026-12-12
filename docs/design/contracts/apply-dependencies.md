# Auxiliary apply dependency observations

`apply_dependencies::capture` reads explicitly supplied `Spec` entries containing
a root, project-relative path, expected SHA-256 and size limit. Expected hashes
must come from the already loaded manifest, frontend lock or verified binary
selection. This reader compares bytes with that evidence; it does not establish
new trust or discover missing dependencies.

Each root is bound to its canonical directory. Before reading any file, capture
rejects duplicate canonical-root/path identities using conservative uppercase
folding. Bounded reads retain before/after size, millisecond modification time and
raw byte hash. Recheck requires the same expected hash and original size/time;
same-length edits with restored timestamps still fail on hash. Missing files,
unsafe paths and read errors fail rather than replacing the baseline.

Observed symlink/reparse ancestors and final targets are rejected before and
after reads. These checks supplement source_reader containment, but do not prove
immunity to concurrent hostile path swaps, hardlink aliases or filesystem-specific
short-name aliases. Root aliases are resolved at capture. No files or directories
are created and no frontend code is executed.

An empty input list yields explicitly empty evidence. Successful capture does
not assert completeness of manifest/frontend/lock/pack inventory, protocol
compatibility, capability probes or full plan acceptance. The apply coordinator
must supply the complete relevant inventory and recheck it under its transaction
lock before backup and final record commit.

Tests cover same-size edits with restored mtime, metadata-only changes, removal,
wrong expected hashes, bounded reads, duplicate case aliases and path traversal.
Unix link tests are platform-specific and do not establish Windows junction
execution coverage.

Integration: source-bound transactions can attach one or more dependency seals;
these are rechecked under the apply lock before backup and before record commit.
Plan/apply preparation also reobserves the exact loaded host manifest hash after
frontend compilation, rejecting changes made while the frontend was running.
Complete frontend lock/executable inventory selection is still a coordinator
obligation; an empty or incomplete seal is not proof that all dependencies were
observed.
