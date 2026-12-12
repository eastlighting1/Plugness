# M3 verification record

Date: 2026-12-02. Counts below describe executed suites, not acceptance-case
coverage percentages. Overlapping delta reruns are not added to a workspace's
unique test count.

| Check | Observed result | Evidence |
| --- | --- | --- |
| Windows core workspace | 1,120 tests passed across final core integration/library and disjoint remaining-workspace runs | `evidence/m3-core-tests-final.log`, `m3-core-lib-final.log`, `m3-core-workspace-rest.log` |
| Windows native permission checks | Fourteen pipe/junction tests passed separately; one loopback probe passed | `M3-HOST-COVERAGE.md` lists exact logs |
| Core unique executable total | 1,135 passing tests including those fifteen explicit checks; helper entry points are not counted again | Host ledger |
| Core strict Clippy | Workspace, all targets/features, warnings denied | `evidence/m3-core-clippy-final.log` |
| YAML workspace | 301 tests in the final inventory; the expensive 1,000-case campaign was run explicitly | `m3-final-test-inventory.log`, `m3-fmt-export-1000.log`, `M3-YAML-COVERAGE.md` |
| Ontology workspace | 42 tests: prior 41-test inventory plus the final ToolName naming regression. The affected nine-test project suite and strict Clippy/fmt passed | `m3-final-test-inventory.log`, `M3-YAML-COVERAGE.md` |
| Final ToolName portability delta | The new normal/dotted/leading-underscore/declared-Connector regression passed on Windows Rust 1.85.0 and Linux Rust 1.85.1; Linux unique M3 total is now 91 | `evidence/m3-toolname-msrv.log`, `evidence/m3-toolname-linux.log` |
| Final CLI/tool delta | Parser and CLI suites plus actual frontend init/format/schema/migrate/freeze/convert tests; implicit init requires a unique installed frontend | `evidence/m3-cli-final-delta.log`, `m3-tools-final-delta.log` |
| Windows Rust 1.85.0 compile | All targets in core, YAML and ontology checked | `evidence/m3-msrv-*-check.log` |
| Windows Rust 1.85.0 ontology | Complete 38-test run passed before structural-canonical delta; all five graph tests, including two new canonical tests, subsequently passed | `evidence/m3-msrv-onto-tests-final.log`, `m3-msrv-canonical.log` |
| Windows Rust 1.85.0 runtime | Thirty-four host tests passed; measured apply one, native session E2E sixteen, preflight four passed | `evidence/m3-msrv-host-tests-final.log`, `m3-msrv-runtime-tests.log` |
| Linux Rust 1.85.1 M3 slice | Eighty tests passed, including the forty-test ontology workspace and native host/Golden/conversion/bundle libraries | `evidence/m3-linux-final.log` |
| Native Linux runtime | Nine additional tests passed: source-free Golden E2E, shared Run/deadline coordinator, four preflight checks, sealed apply, executable-shim link protection and explicit loopback probe | `evidence/m3-linux-native-runtime.log`, exact binary paths in `m3-linux-runtime-artifacts.jsonl` |
| Linux final delta | Five graph tests reran after the named-list-tail refinement; one new scalar-partition process test passed; final core workspace all-target/all-feature compile check passed. Ninety distinct M3 tests passed across the Linux runs; the five reruns are not added again | `evidence/m3-linux-final-delta.log` |
| Fresh diagnostic catalogue | Sixty-one FEP corpus cases, actual model/kernel/loader boundaries and forty-one FEP explain replies satisfy exact code-set equality | `m3-explain-coverage-current.log`, `m3-invalid-*-current.*` |
| Seeded properties | File order, set order, prepend/append, pack line endings, single-edit suggestions: 1,000 cases each, 5,000 total passed | `m3-tc187-seeded.log` |
| Formatter/export properties | 1,000 completed generated cases, two actual in-memory export/recompiles per case, formatter fixed point/comment preservation/read-back equality; zero failures. Eight scalar partitions also crossed both actual frontend processes | `m3-fmt-export-1000.log`, ontology `dual_frontend` test |

The formatter/export campaign completed in 552.24 seconds using four independent
workers with an asserted final completion counter. Its interrupted serial
attempt is not counted as a completed campaign.

Final review artifact: `dist/m3-windows-x64-complete/VALIDATION.md`. The actual
CLI result is `m3-product-c21eed817cd9405fbf67b94a6339b3b0/result.json`.
The source/fixture inventory records 2,264 files in
`evidence/m3-source-manifest.json`, aggregate SHA-256
`a0530906c6f9a34bba0f3c47f613088fcae36c25386d9102fcdcd5600531eefa`.
It excludes build artifacts, logs, symlinks and non-source extensions; it is not
a replacement for the bundle's actual executable hashes.

The first core run retained one Windows session cleanup failure; the focused
sixteen-test run and final complete integration run passed. The first final core
library build still contained an obsolete assertion that declaration inventories
were empty; source correction and the complete 344-test library rerun passed.
Earlier failed logs remain available rather than being overwritten into success.

The first Linux invocation passed the frontend tests but its shell script was
edited while Bash was reading it, producing a command error afterward. The
replacement invocation used a frozen script copy and exited successfully. This
is a runner failure, not a product pass or product failure.

Windows file-symlink creation still needs the unavailable privilege (1314).
Linux full worktree acceptance retains the supported Git-version prerequisite
from M2. Native Linux runtime fixtures use tmpfs because Windows Docker bind
mounts do not implement the required no-replace rename semantics. The local
container checks are offline and are not hosted CI or production-host evidence.
