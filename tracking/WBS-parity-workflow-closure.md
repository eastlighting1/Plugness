# Scenario workflow closure

2026-12-03 local Windows evidence. All changes and versioned fixtures are under Implement.

The central corpus now contains all 78 Annex F primary scenario identifiers plus 31 variants (109 stored manifests). Presence is not a completion verdict. The complete current-candidate sweep is `parity-full-current-08`; its result must be read before claiming all rows pass.

## Executed workflow evidence

- `parity-workflows-current-01`: pack-eject and readonly runtime pass; retains initial failures for subsequent fixes.
- `parity-workflows-current-02`: eight of nine rows passed, including real net-closed fence decisions, Shield input flag/oversize block/output-secret block, Reader/Fingerprint baseline, reconciled frontend-specific rule conflict and exact core rejection scenarios. Live adapter failed before sidecar input stamps were added.
- `parity-live-current-04`: live schema export on each frontend, 39 hand-authored resource annotations, and five authenticated immutable live.set refusals per frontend passed. The adapter copies actual source inputs and verifies their hashes before publication.
- `parity-regressions-current-03b`: real plan --host fixtures passed both frontends after the known-tool inventory fix. Synthetic host declarations are test fixtures, not qualified host capabilities.
- `parity-golden-merge-current-05`: all three merge rows passed after pack-lock generation and explicit unused-policy warning/context-check oracles. Initial golden failure was caused by unused lock entries in the copied fixture.
- `parity-golden-current-06`: both actual CLI freeze/verify workflows passed, source drift gives exit 10/PLG-8201, removed pack content gives PLG-8202, and the exact frozen image executes through the native fake host with all authoring inputs/snapshots unavailable. The recorded session fingerprint contains that image's golden_id; execution and Trail pass. This invokes production config_run through a native test fixture, not the product CLI launcher.
- `WBS-parity-frontend-faults-03.log`: ten actual native adversarial FEP modes passed the core publication-check boundary, exact diagnostics and preservation/readability of an old published generation. The fixture reads fake-mode.json.

## Explicit external conditions

The eleventh FEP mode, network, has implemented positive-control and isolated-job tests. It requires a controlled reachable endpoint and an OS-enforced no-network job. The ordinary corpus row says `internal_passed` and keeps the network condition in its evidence. See `plugness/conformance/scenarios/err-frontend-faults/network-job.md`.

Independent Linux/Windows reports are still required for cross-platform comparison. A local Windows report is not a cross-platform verdict. Native fake-host execution is not real Claude/Codex host qualification.

## Build and runner contracts

- Build `plugness-core` example `scenario-runtime`; supply `--runtime`.
- Build `plugness-core --features test-support,failpoints --test session_e2e --no-run`; set `PLUGNESS_PARITY_SESSION_TESTS` to that executable. Its fake-codex dependency must be built from test-hosts.
- Build `plugness-core --features test-fixtures --test frontend_process --no-run`; set `PLUGNESS_PARITY_FRONTEND_TESTS` to that executable. Keep the generated plugness-test-frontend executable at its build path.
- Compatibility rows must build these harnesses against the selected source; a test executable with embedded build paths is not a portable deployment artifact.
- Run `plugness-onto/tools/run-parity-corpus.py` with the exact core/frontend bundle. Source frontends and bundled frontends must have identical bytes. Results retain failures and do not retry to pass.

`closure-parity-current-04-bin` is a verification fixture bundle, not a release candidate. Earlier bundles/results are retained as historical evidence and do not imply current-source coverage.
