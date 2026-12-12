# M7 performance implementation and observations

These measurements are local observations, not ENV-E qualification. The workstation was concurrently building several workspaces, used its recorded balanced power plan and active antivirus, and most measurements use the development profile. `M7-performance-environment.json` records the actual CPU/RAM/OS/compiler/storage/power/AV fields. No power or antivirus settings were changed.

## Measured production functions and frontend processes

The eight in-process Policy-selection/decide cases each executed100000 measured calls after10000 warm-ups, at clock1760000000000, with50rules/10tools, first/middle/last/no match,5/15/30POSIX tokens and pathdepth10. Observed development p95 ranged0.3679–0.4253ms, below the1ms target **in this local run**. The raw sampler is not Criterion and excludes filesystem resolution/storage; this is not the complete qualified PRF-05 claim. Raw samples and fixed-seed nearest-rank/95%bootstrap reports are preserved.

The frontend pilot executes actual FEP compile and core validate, including process startup. Each row below has20observations after3warm-ups; state is explicitly `warm-filesystem-new-process`. Both100-file fixtures have200resources across14kinds; they are source projects, not simulated timings. Validation may report pending host evidence: elapsed traversal is measured, not a host-admission acceptance result. These are development-profile observations and must not be extrapolated to release-profile performance.

| Scenario/frontend/operation | p95(ms) | Source files | Resources |
|---|---:|---:|---:|
|code-worker-basic-yaml-compile|491.790|5|5|
|code-worker-basic-yaml-validate|1929.412|5|5|
|code-worker-basic-onto-compile|937.160|6|5|
|code-worker-basic-onto-validate|2436.363|6|5|
|all-kinds-yaml-compile|470.068|15|15|
|all-kinds-yaml-validate|1900.047|15|15|
|all-kinds-onto-compile|1065.614|16|15|
|all-kinds-onto-validate|2432.067|16|15|
|100-file-yaml-compile|606.853|100|200|
|100-file-yaml-validate|1977.500|100|200|
|100-file-onto-compile|1890.010|100|200|
|100-file-onto-validate|3426.965|100|200|

`M7-frontend-final-raw.jsonl` and `M7-frontend-performance.json` contain the12final rows. Earlier failed fixture experiments remain in their logs: an unpinned Extension was inappropriate for the14-kind measurement fixture; empty authored Shield specs were not a canonical export input. The corrected fixture omits the extra Extension and explicitly sets Shield.on_flag. Partial failed runs are not combined as successful rows.

Reader results are in M7-READER-PERFORMANCE.md. It records64actual IPC pilot queries across14-kind/500-role projects, two operations and first/repeated/after-change states. Repeated p95 misses the5ms target by a wide margin because current Reader queries recompile current source. Two release observations are individual samples, not p95 or evidence of improvement. File reads are `null`, not a guessed zero: an instrumented counter remains missing.

## Runtime and statistical tools

`m7-runtime-performance.mjs` requires an already admitted disposable fake-host session. It probes that an actual decision receipt was committed before bulk sampling, supports20000sequential/20000four-client samples,30seconds at1/4/16clients, exactly5KiB one-shot payloads and1000process calls. Concurrent opposite-decision probes verify request/response association; one-shot timing excludes independent Trail verification probes and requires exactly the expected added receipts. Test clock updates are outside the timed interval and explicitly test-only. Runtime execution results are recorded separately when the on-demand fixture completes.

The completed local pilot is `M7-runtime-observed.log`, `M7-runtime-observed/fixture-proof.json` and `M7-runtime-performance.json`. The fake-host fixture contains14resource kinds;854Trail records verify successfully. This uses the development all-features executable and a test clock, not the production bundle or a vendor gate. After100warm-ups, p95 is22.2175ms for one client (20samples),38.3917ms for four clients (20samples), and54.7433ms for new-process5KiB hooks (10samples). All three local targets are missed; `qualified_reference_run` is false.

The short throughput pilot records40.125,137.648 and138.774 successful committed decisions/second for1,4and16clients respectively. At16clients,12of198requests fail closed with `PLG-9001 decision_timeout`; these are excluded from successful throughput and retained explicitly in the report. The1and4client rows have no failed requests. The loop requested one second per row and includes draining outstanding requests, so actual durations are1.022,1.024and1.340seconds. This is not the prescribed30-second qualification campaign. Completing the measurement harness does not turn timeout failures into a performance pass. Earlier aborting pilot logs remain historical evidence.

A final sampler review added an exact match on the actual `host_reply` error field and a unique-receipt assertion within each throughput row. Its independently rerun result is `M7-runtime-unique.log`, `M7-runtime-unique/` and `M7-runtime-unique-performance.json`:860Trail records verified;52/137/182 unique successful receipts at1/4/16clients, with51.695/133.181/139.344 successes/second. The16client row records11timeouts among193requests. Latest p95 values are17.9188ms (one client,20samples),57.5540ms (four clients,20samples) and58.0074ms (one-shot,10samples), all target misses. This final run supersedes the earlier sampler for explicit throughput uniqueness evidence; both observations remain available and neither qualifies as the prescribed release campaign.

`m7-performance.py` computes nearest-rank p50/p95/p99/max and a fixed-seed1000-resample p95interval using the exact empirical-bootstrap order-statistic distribution. Seven tests cover known1000/7value inputs, warm-up boundaries, missing hardware fields, invalid durations/thresholds, duplicate cases, run identity/dates and deliberate two-night slowdowns. Comparison never updates the baseline. An undated comparison is explicitly not a qualified nightly verdict.

The SQLite test observes sqlite3_commit_hook:1000alternating allow/deny final records yield1000commits; a second1000record negative control with an extra durable no-op update transaction yields2000commits. The empty-transaction behavior is not guessed. This checks the production record boundary and actual patched SQLite3.54.1.

## Protocol disposition

| Requirements | Current evidence | Remaining qualification/implementation |
|---|---|---|
|VT-PRF-01/02|Actual environment fields recorded|Dedicated ENV-E/no-other-load/release reference run|
|VT-PRF-03/04|Explicit cache/process labels; warm-up and statistic tests|Full protocol cache conditioning on the reference runner|
|VT-PRF-05 / NFR-PERF-01|8×100000actual Policy/decide samples|Criterion fixture and dedicated release qualification|
|VT-PRF-06/07/13 / NFR-PERF-02/03|Actual IPC/hook sampler with receipt/correlation verification|Prescribed platform/reference-run budgets; cold60-second quiet campaign; measured apply fallback judgment|
|VT-PRF-08 / NFR-PERF-04|Both100-file/200resource actual compile+validate timings|50warm/20cold qualified runs, fake-frontend comparison|
|VT-PRF-09 / NFR-PERF-05|Actual Reader pilot states/bytes/latencies|File-read instrumentation, full10000/100/100budgets, baseline comparison; observed target miss retained|
|VT-PRF-10 / NFR-PERF-06|1000commit exact count plus2000negative-control count passed|No additional transaction-boundary implementation gap claimed|
|VT-PRF-11 / NFR-PERF-07|20compile observations ×3scenarios ×2frontends|Qualified runner/profile report; local measurements remain valid within stated scope|
|VT-PRF-12|Deterministic two-night comparison, identity/date/invalid-data guards and negative tests|Two genuinely dated nightly runs and reviewed baseline commit|

No timing miss is hidden as a test pass. Some remaining rows are instrumentation/campaign work, not an external-host prerequisite. The release-gate report must keep their exact boundaries.
