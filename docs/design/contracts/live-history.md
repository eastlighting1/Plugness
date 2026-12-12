# Pure Live history validation

`plugness_ir::live_history` implements the **PROPOSED** history layout in Annex E
13.3.2 and project-wide revision sequence from 4.5. This is a pure byte parser;
it does not open files, append, lock, recover, rebuild, or write Trail records.

`History::parse(bytes)` accepts empty history as revision zero; otherwise each
record must be canonical JSON followed by LF, with no blank lines, CRLF, BOM,
duplicate object members, extra fields, or unfinished final record. Revisions
must be exactly 1..n across all scopes. Error exposes a one-based line and static
cause (line zero denotes the whole-input byte bound). LF completion is a local
strictness decision to detect interrupted appends.

All eight fields are required. Scope uses `live_document::Scope` (DomainId and
optional Name-validated session). `keys` uses the shared Live key lexical
validator and each change has exactly `before` and `after`. Operations are set,
unset, remove_scope, recovered. Actor is text, approval ID text or null, and
digest is 64 lowercase hexadecimal characters. Time is an integer; no clock
ordering is inferred. Canonical JSON's existing safe-integer and depth limits
apply throughout, including values. This is narrower than the proposed int64
revision range because the existing canonical JSON contract uses safe integers.

Resource limits are local parser safeguards: 16 MiB per input, 1 MiB per line,
100,000 entries, plus existing JSON recursion and canonical depth checks.
Bounds are checked before parsing/allocation of entry structures.

`entries()` preserves append order, `revision()` returns the project counter,
and `latest(scope)` includes remove_scope tombstones. Callers decide whether a
missing file is legitimate using that tombstone. `Entry::verify_values(values)`
requires an object and checks its canonical SHA-256 against file_sha256.

History parsing only validates digest syntax; digest matching needs the actual
resulting values supplied by the caller. Masked before/after values cannot
reconstruct secrets. Live Schema applicability, immutable/approval fields,
authorization, operation-specific change semantics, revision/file consistency,
and removal digest policy remain caller/integration responsibilities. Therefore
this parser alone is not full corrupt-store handling or history recovery.
