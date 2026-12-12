# WBS 4.11 Protocol server and conformance acceptance

Date: 2026-12-01 (Asia/Seoul). All implementation remains under Implement. The executable YAML frontend and actual core integration are implemented; completed execution evidence and the remaining external gates are recorded in M1-ACCEPTANCE.md.

## Implemented behavior

- `plugness-frontend-yaml` is a line-oriented JSON-RPC server with strict request/parameter validation, handshake-before-use, exact protocol/IR version negotiation, truthful `init`, `packs.list`, and `packs.show` capabilities, detect, whole-project compile and bounded input/output handling. The two read-only pack methods are connected early to satisfy M1 YF-PCK-13 lock refresh: list returns six sealed catalog entries; show returns all embedded LF files including metadata and their content hash, with exact unknown-pack errors. This does not complete WBS4.8: fmt, eject and the remaining M3 tools stay unadvertised.
- The production compile path connects Loader, envelope/surface validation, sealed packs, contribution merge, rules, Brief/reference checks, positioned diagnostics and IR assembly. Configuration errors return normal results with null IR; protocol faults remain JSON-RPC errors and do not corrupt subsequent request handling.
- Selector.domain is validated; selector.blueprint directs unprefixed overrides without filtering resources. The binary identity is computed from the running executable and cached. Input paths are canonical, sorted and deduplicated; resource limits and complete origin paths are validated.
- The core client launches the real binary with its lock hash, validates its handshake and result, normalizes the returned IR and compares two independent processes using the existing reproduce API. This replaces fake-only integration evidence for the YAML path.
- The first three Annex F scenarios are stored as actual YAML with reviewed raw-resource snapshots and independent normalized semantic assertions. A Rust test generates 200 distinct projects and runs 400 independent frontend processes; a separate protocol runner verifies that alternate selectors preserve both Blueprints.
- The invalid corpus exercises the actual binary, including native junction/symlink escape, warning continuation and every reachable Table 8.5 diagnostic. Sealed catalog-cycle and prevalidated merge-shape cases execute their actual producer and wire adapter instead of fabricating project failures.

## Verification

| Check | Result |
|---|---|
| Protocol / actual core-client tests | Passed Windows stable/MSRV; Linux final delta recorded in the aggregate M1 ledger |
| Three golden scenarios and 200 generated selector projects | Final Windows real-FEP run passed, 406 compile calls; all three reviewed resource hashes match the final Linux run |
| Two-process reproduction of 200 projects | Passed Windows stable/MSRV and Linux: 200 projects and 400 independent processes per run; Linux baseline completed in 541.12 seconds on the mounted workspace |
| Full invalid corpus and 41-code gate | 61 cases passed; all 41 codes covered; all 61 real responses also pass the production core wire validator |
| Core CLI validate/reproduce/snapshot integration | See executed evidence in M1-ACCEPTANCE.md |
| Dependency/security checks | Passed: strict Clippy and normal-dependency/runtime-source security audit |
| Fuzz campaigns / startup benchmark | See executed evidence in M1-ACCEPTANCE.md |
| Cross-platform resource hashes and source manifest | See resource hashes and m1-source-manifest.json in the aggregate M1 ledger |

## Scope and remaining gates

The M1 server advertises only implemented capabilities; full WBS4.8 tooling and4.10 export belong to M3. Ontology compilation and parity belong to M1b and later integration. Actual host/session execution is not a YAML compile acceptance claim. Hosted CI activation and completed one-hour nightly histories require their external environment; a checked-in workflow template is not a hosted execution. M1-ACCEPTANCE.md retains these limits and is the final aggregate evidence ledger.
