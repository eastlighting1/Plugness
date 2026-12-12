# M1 YAML frontend acceptance ledger

Date: 2026-12-01 (Asia/Seoul). Implementation is under Implement. This ledger distinguishes the M1 completion column of WBS section 6 from packages which merely start at M1. Local implementation and execution evidence do not certify unavailable host or hosted-nightly acceptance.

## M1 completion scope

| Package | Closure evidence / remaining verification |
|---|---|
| 2.5 Pack content table | Neutral Annex B table, six sealed YAML packs, exact content/hash tests, actual PolicySet/ceiling/Shield denial vectors. Ontology profiles are delivered at M1b; cross-frontend equality remains that explicitly later gate. |
| 4.1–4.3 Syntax, Loader, model | Existing scoped reports plus whole-project FEP corpus. Loader authoring-position and error-phase corrections are tested. |
| 4.4–4.7 Packs, merge, rules, Brief | Existing scoped reports plus first three shared scenarios, rules-generated resource integration and exact source diagnostics. Core session Brief-file execution remains M2/M3 component work, not the M1 frontend compile path. |
| 4.9 Diagnostics/origins | Full wire adapter and sorting/cap/phase/origin tests; real invalid corpus covers all reachable Table 8.5 codes and pure component cases cover sealed catalog cycles and shape conflict. Final executed logs are listed below. |
| 4.11 FEP/conformance | Real line-oriented process, compile/init/detect/handshake; full-project selector and determinism tests, binary identity, limits, core consumption and security checks. Windows/MSRV/Linux execution evidence is listed below. |

The M1 start-only packages (Workcell/Tool/Fence/Policy work and 7.2/7.4 testing programs) finish at later milestones and are not silently reclassified as M1 completion gates. WBS 4.8 as a full package is M3, while the `init` capability explicitly required by the M1 handshake is implemented at M1.

## Scenario and corpus evidence

- `conformance/VERSION` pins version 1. The first three Annex F scenarios are checked in with actual YAML, raw resource snapshots and expected diagnostics: minimal-project, code-worker-basic, readonly-reviewer.
- Golden candidates were produced once, then reviewed against the normative source and independent assertions; tests never regenerate their own expected results. Independent Annex F assertions cover starter classes/deny-rule count, normalized Domain/Blueprint defaults, ordered Policy rules, Check command/no-progress defaults, sorted reviewer tools and findings schema.
- `tools/check-m1-conformance.mjs` drives the real frontend over the three golden scenarios and 200 generated two-Blueprint projects, compiling each generated project with two different selectors. It records stable resource hashes for cross-platform comparison and verifies the selector never filters returned resources. The additional Rust `m1_generated.rs` test invokes the real core reproduction API for 200 generated projects, launching two independent frontend processes per project; this runs in both operating-system Cargo suites.
- `conformance/invalid/manifest.json`, `dynamic.json`, `bounds.json`, `pure.json` and the existing syntax corpus record exact diagnostic tuples. The actual FEP invalid runner covers the reachable catalog codes, including warnings and native link escape; the two producer-boundary cases use the real resolver/merge and diagnostic adapters.
- `tools/check-m1-corpus.mjs` fails unless executed corpus reports pass, all 41 Table 8.5 codes are covered, and each priority code has at least three real-FEP cases. It does not count a constructor-only test as corpus acceptance.
- Existing safety fixtures `readonly-write-denied`, `net-closed-web-on-rejected`, and `shield-basic-secret-blocked` execute the core decision primitives. They are not claims of host runtime execution.

## Final executed checks

| Check | Result |
|---|---|
| New scenario Rust tests | 2 passed in the full checker |
| New model literal invalid corpus | 24 cases passed in one corpus test |
| New dynamic/wire invalid corpus | 5 tests passed, including native junction escape |
| Real FEP scenarios/determinism | Final Windows run: three golden scenarios and 200 generated projects, 406 compile calls passed; Rust two-process/200-project test also passed on Windows/MSRV/Linux |
| Real FEP invalid corpus / all-code gate | 61 actual binary cases passed; 39 reachable codes plus 2 actual producer/wire cases cover all 41 Table 8.5 codes; each priority code has at least three real-FEP cases. `m1-invalid-fep.log`, `m1-corpus-coverage.log` |
| Windows stable full checker | 280 tests passed, no ignored tests; fmt, trace/security checks and strict all-target Clippy passed. `m1-windows-stable.log`; final pack-method/diagnostic delta: 110 library/process tests and strict Clippy passed (`m1-windows-final-delta.log`, `m1-windows-final-clippy.log`) |
| Windows exact Rust 1.85.0 | Full baseline 274 tests passed; after final changes all workspace library tests rerun: 107 passed (includes six added tests). `m1-windows-msrv.log`, `m1-windows-msrv-final-libs.log`; final pack delta: 108 library tests and five core pack-lock tests passed (`m1-windows-msrv-pack-delta.log`, `m1-core-pack-lock-msrv.log`) |
| Linux Rust 1.85.1 checks | Full baseline 277 tests passed; final workspace-library/server-process/core-pack-lock delta 114 passed, then final diagnostics 11 passed. `m1-linux-suite.log`, `m1-linux-final-delta.log`, `m1-linux-fuzz-build.log`. Clippy is absent from the pinned offline Linux image; strict lint evidence is the completed Windows all-target run. |
| Cross-platform resource hashes | All three reviewed scenario hashes match exactly across Windows/Linux. `m1-cross-platform.json`, `m1-real-conformance.log`, `m1-linux-conformance.json` |
| Core real-frontend CLI/reproduce/snapshot integration | Windows actual CLI: three scenarios reproduce successfully, but validate returns exit 1 because actual host tool inventory is unavailable; no snapshot acceptance claimed. Modified core: 450 tests passed, 11 pre-existing ignored tests, strict Clippy passed. `m1-cli-win32.json`, `m1-core-tests.log`, `m1-core-clippy.log` |
| Windows performance | All 13 valid near-limit cases accepted; 252–7,897 ms, all below the 10-second margin and 30-second deadline; sampled peak working set 111,407,104 bytes. Exact Rust 1.85.0 debug build. `m1-performance-windows.jsonl`, `m1-performance-supervisor.log` |
| Linux performance | All 13 valid near-limit cases accepted, maximum 6,057 ms; Docker and virtual-memory limits both 256 MiB. `m1-performance-linux.jsonl` |
| Actual lightweight FEP methods | Windows handshake/detect/init7/list/show6 all below 10 seconds; Linux handshake/detect/init7 maximum 8.929 ms, with pack methods additionally exercised through the core's bounded pack-lock calls. `m1-light-performance-windows.json`, `m1-linux-conformance.json` |
| Actual core wire corpus | All 61 captured real-FEP responses accepted by production `frontend_result::compile`: 59 error results and two nonnull-IR warning results, no protocol or schema errors on Windows and Linux. `m1-core-wire.log`, `m1-linux-core-wire.log` |
| Core pack lock / seven presets | Seven actual init plans, core-created lock, read-only current `--check`, and warning-free frontend compile passed on Windows and Linux. Linux also verifies missing-lock --check returns 10 without writing. Every CLI reproduction succeeds; final snapshot acceptance remains blocked by missing actual host inventory. `m1-presets-win32.json`, `m1-linux-conformance.json` |
| Windows fuzz campaigns | Changed syntax, loader, model, merge, rules and new did-you-mean target each ran 60 seconds under the 256 MiB supervisor with no findings. Per-target stdout and supervisor logs record seeds, iterations and maxima. |
| Linux fuzz campaigns | Each target ran 60 seconds under 256 MiB without findings: syntax 353,809 iterations, loader 343,771, model 269,683, merge 315,727, rules 25,860, hints 9,856. `m1-linux-final-fuzz.log` and hints evidence; logs preserve seed/family counts. |
| Source manifest | `m1-source-manifest.json`: SHA-256 for frontend source/assets/corpora/tools, consumed local core source/schema and normative WBS/D1 inputs; rerun `tools/seal-m1-evidence.mjs` after source changes. |

## Explicit external and later-milestone boundaries

A local run cannot supply a historical hosted nightly report or validate a repository account/workflow deployment that is not connected. The checked-in CI workflow remains an inactive template unless explicitly deployed. Nightly one-hour fuzz scheduling is not equivalent to a completed nightly execution. Ontology compilation/parity arrives at M1b; session host execution and production runtime enforcement arrive later. These limits must be stated in final status, not relabelled as passed.

D1 lists fmt/export fuzz targets in a broad M1 test obligation although those product capabilities are M3. Their later-stage acceptance must remain visible; this does not authorize advertising unimplemented FEP capabilities. The implemented M1 targets are executed locally and their seed/campaign evidence is tracked separately.

The performance fixtures cover combined file/project/resource volume, one-file bytes, scalar bytes, YAML depth, documents, collection items, key bytes, AST nodes, IR bytes, includes, run overrides, template depth and diagnostic volume. Sealed pack depth cannot be increased by project input; native link-chain boundaries are covered separately rather than fabricating a portable performance fixture. Derived parser fuel, hint distance and the fuzz watchdog are not independent valid-project size parameters. These measurements describe the local machines, not an unspecified certified reference machine.

Integration corrections include final-only JSONSchema `required[value]` origin serialization (without changing source positions or arbitrary JSON arrays), C5 reference checks separated from post-merge Brief validation, exact Brief target-kind diagnostics, accurate rule-generated names and reference-stage priority, duplicate JSON request rejection, and normal PLG-2006 responses for IR resource overflow. Successful reproduction is exposed even when subsequent core runtime validation remains pending.

YF-PCK-13 requires core-written lock files at M1. The previously absent `plugness pack lock [--check]` is now implemented using verified compile inputs and matching `packs.list`/`packs.show` hashes, input rechecks, bounded path-safe observation and atomic publication. `--check` never writes and returns 10 for drift. Only the two necessary read-only pack methods were connected early and truthfully advertised alongside init; this does not complete the rest of WBS 4.8. Missing-lock warnings now preserve their exact alternate message and supply a valid pack metadata origin.

