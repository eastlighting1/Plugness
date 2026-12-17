# Versioned local conformance corpus

`MANIFEST.json` pins the raw bytes, count and version of every Annex F vector
document. `tools/conformance/conformance-manifest.py` verifies this inventory; its explicit
`--write` mode authors a manifest and never changes expectations. The Rust
`plugness-conformance` validator additionally checks format, operations, IDs,
surface declarations and confined fixture paths before execution.

`tools/conformance/conformance-cross.mjs` executes supported sets through Rust production
functions, Node, Python (async and sync), CLI and daemon. Each expected result is
checked independently, then entire normalized surface results are compared.
Annex F subset mode compares arrays whole. The CLI uses the actual `explain`
command for diagnostic vectors and the operator conformance command for pure or
isolated state fixtures. Live sequence fixtures call the authenticated production
Live service on a fresh published snapshot and real SQLite/file stores.

Current stored sets are cjson 40, Reader 60, fingerprint 34, CMP 50, Ledger 106,
snapshot-ID 60, Live 70, diagnostic explanations 221, and the decision combine
category 36, plus 24 authored native hook vectors pending execution. A stored count does not establish acceptance: decision still needs
the remaining pipeline categories, hook still needs its complete native execution and actual first-call host attachment, and cross-platform acceptance remains separately required. Reader is wired into
the aggregate runner with `--reader-rust` and `--session-tests`; the runner checks
that the 50 pinned and 10 admitted-session fixture IDs exactly cover the stored
60-vector set, preserving all five surface outputs. A default full run fails while
a required set is missing or below its Annex F minimum; targeted `--set` execution
never certifies that the full inventory is complete.
Per-set execution reports under `target/conformance-*` identify the exact core
binary and corpus manifest. They do not establish Linux or release compatibility.

`author-snapshot-vectors.py` and `author-live-vectors.py` are explicit authoring
tools with contract-derived expectations; they do not query production outputs.
Snapshot equality expectations are independently hashed with Python. Actual
YAML/Ontology compilation and parity are verified by the scenario matrix, not
inferred merely from changing the IR frontend metadata.

## Preserved M0 corpus

`m0-manifest.json` lists each executable fixture, requirement IDs, operation and
exact file SHA-256. Regenerate with `node tools/conformance/conformance-corpus.mjs`;
`--check` refuses drift. Expected values are written from the specification,
not recorded from successful implementation outputs. Canonical digest provenance
is in [`M0-32-COVERAGE.md`](https://github.com/eastlighting1/Plugness/blob/v0.1.6/tracking/M0-32-COVERAGE.md).

Operations: canonical serialization/hash; resource normalization or exact
diagnostics; early decision gates with an explicit clock and default-deny policy.
The decision adapter fixes unrelated extension/web/Shield inputs and is not a
general policy/configuration loader. The fixtures assert the entire result,
including decision stages and time. `m0/resources/annex-b-fields.json` is a
separate normative schema table used by the Rust field/constraint tests, not an
executable Node/Python operation fixture.

Rust tests consume these inputs. `m0-conformance` is a **test-only** Rust adapter;
Node and Python runners invoke it, compare identical expected values, and emit
schema-1 JSON with runner, case IDs, requirements and pass results. Unknown
operations, execution errors, empty corpora and mismatches fail the process.
This is shared-library behavior through language callers, not independent
language engines and not the future product CLI/daemon/facade protocol.

This directory is a versioned local artifact. No remote release asset has been
published and no full 1,968-case acceptance claim is made.
