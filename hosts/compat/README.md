# Compatibility rows

`matrix.yaml` is YAML using its JSON subset. Each row specifies its own core,
protocol, IR, frontend versions and conformance version. A pinned row cannot
substitute `main` for its core. The initial pinned range is 0.1.x; `latest-main`
is separate. Functional local evidence does not establish published provenance.

1. In each source build, package its product bundle, exact source archive,
   direct Rust conformance runner, vector validator and compiled ET-BPT/POL/TRL
   test executables with `Implement/tools/compat/package-compatibility.py`. Its source
   identity declaration must be bound to the actual CI build by candidate
   verification; packaging alone is not an attestation. Keep these test harnesses
   in this CI artifact, separately from the public product distribution.
2. Supply every row's independently selected artifact root to
   `compatibility-plan.py --matrix Implement/hosts/compat/matrix.yaml
   --row latest-main=LATEST_ROOT --row pinned-0.1=PINNED_ROOT
   --build-root Implement/dist/NEW_HARNESS_DIRECTORY --out PLAN.json`.
   The resolver rejects missing rows, escaping paths and mismatched file hashes.
   It extracts each verified source archive and rebuilds native fixtures, Rust
   runners and exact smoke test targets there. Copied Cargo test executables
   embed their original fixture paths and are never treated as portable tests.
   Keep the extracted source trees until execution finishes. Builds are offline
   unless `--online` explicitly permits dependency fetching (used by CI).
3. Execute `run-compatibility.py --artifacts PLAN.json --parity PARITY_EXECUTABLE
   --out NEW_RESULT_DIRECTORY`. Optional `--corpus`, `--scenarios` and `--python`
   select explicit inputs. The runner verifies each row's binary/version/lock,
   runs complete parity and all ten conformance sets, then executes the three
   named smoke tests. A zero-test filter is a failure. No debug parity filter is
   propagated. Each step retains its command, exit code, log and SHA-256.
   Reader/native session harness paths are passed explicitly and come from the
   same row source. Missing older-source harness targets fail preparation.
4. Run independently on Windows and Linux. `result.json` identifies each row and
   platform; failed pinned rows set `release_blocked`, while failed latest rows
   set `latest_failure_report_required`. The M7 workflow template invokes this
   runner; installation, actual independent artifact availability and hosted run
   history remain deployment prerequisites.

The earlier `tools/compat/test-compatibility.ps1` and historical M7 reports retain their
original limited scope (latest core with two frontend sets). They are not full
evidence for this row contract. Current source changes require a fresh run.
