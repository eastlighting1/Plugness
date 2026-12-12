# Reader residual closure

Implementation: `plugness-ir::reader` owns the pure projection and bounded candidate index. `service_reader` prepares or loads source-bound snapshots and applies caller/authentication rules. A cache hit re-hashes every consumed source and checks extension content; directory discovery detects additions and deletions. A failed refresh cannot return a previous successful configuration. Candidate cache keys include semantic snapshot ID, IR version and resolver version, and conditions are evaluated per request. Queries do not publish an active snapshot.

Build diagnostics now travel from the real checked build through snapshot publication into a canonical, snapshot-bound diagnostics sidecar. Pinned and attempt queries restore them. Older snapshots without a sidecar remain readable; a present corrupt sidecar returns a failure. The checked-publication regression observes a real `PLG-6003` warning before and after publication.

The additive A3 spellings `config`, `context`, `limit`, `next_cursor`, `error` and `frontend` coexist with the C wire fields. Conflicting selector/context aliases are rejected. `read --params` carries typed Reader requests through the CLI without silently coercing malformed input into a different request. Existing CLI options remain supported. No owner review or acceptance decision is implied by this compatibility implementation.

Secret-valued configuration keys are masked while `secret://` references and unresolved-condition key descriptors remain visible. Supplied known secret literals are masked at the service boundary, including build error diagnostics. Pagination uses an explicit bounded limit, and cursors remain tied to snapshot, filter and caller-visible inventory.

## Evidence

- `WBS-reader-pure-tests.log`: 4 pure Reader regressions (cache isolation, per-request conditions, aliases/conflicts, masking, pagination).
- `WBS-reader-alias-tests.log`: existing Reader/core tests, 6 passed; one subprocess fixture intentionally not invoked directly.
- `WBS-reader-build-warnings.log`: real checked-build warning archived and restored.
- `WBS-reader-diagnostics.log`: sidecar corruption and content-open counter regression.
- `Test/conformance/reader/reader-v1.json`: 60 explicit stored cases with independent expectations, ten per operation. The native session harness also checks six authenticated visibility denials using a real admitted session token and Gate, rather than a constructed caller label.
- `tools/test-reader-vectors.mjs` and `.py`: actual Rust service, Node Reader API, Python sync/async Reader APIs, `read` CLI and direct daemon comparisons. Arrays compare whole under subset matching. Full returned values must match across surfaces, including fields absent from subset expectations.
- `tools/measure-reader-content-reads.py`: production Reader calls over 100 source files, resident/new-process repetitions, source changes, response size and explicitly scoped actual content-open counters. These are development-machine observations, not ENV-E acceptance results. Frontend subprocess and rg internals are not included in the core counter.

## Exact specification boundaries

DR-RDR-07's fixed-snapshot projection now lives in a crate with no process/socket execution dependency or call path. A cold or changed `latest` request must still run the configured frontend to satisfy DR-RDR-17's immediate freshness contract. Making the entire service query process-free would require a precomputed/watch-only contract and an explicit not-ready response on first use. That changes existing successful cold-latest behavior; it is not silently claimed as satisfied by renaming preparation.

VT-CNF-18 literally asks for pending, paging, all selectors and application values for every operation, although operation contracts do not define paging/pending for every operation. The stored corpus exercises supported behavior and explicit rejection of unsupported parameters; it does not fabricate pending rules or pagination for diagnostics/run_config. Authenticated denial, latest freshness and application evidence are additionally covered by production-path regressions. The exact six-by-ten cross-product wording remains a baseline interpretation question, not an unimplemented supported operation.

VT-CNF-10's human PR review and release publication are not claimed by locally authoring or running vectors. No expected values are rewritten by the test runner.
