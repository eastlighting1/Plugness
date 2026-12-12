# Current M0 verification environments

Updated 2026-12-01. The local runs below completed successfully. Hosted workflow
activation/publication has not occurred; all implementation stays under Implement.

| Executed environment | Result | Evidence |
|---|---|---|
| Windows x64, Rust stable 1.94.1 | 999 ordinary Rust tests passed, 16 default exclusions; fmt, strict Clippy, schemas/catalog/defaults/license/corpus/operation/trace checks passed | check-m0-latest.log |
| Windows x64, exact Rust 1.85.0 | Full workspace suite: 999 passed, same 16 exclusions | msrv-workspace-tests.log |
| Linux x64, Rust 1.85.1 | 511 passed, zero ignored: types/IR, native process lifecycle, fake frontend and file publication | linux-msrv-latest.log |
| Windows unrestricted local I/O | 14 normally ignored named-pipe/junction tests passed separately | windows-native-latest.log |
| Node / Python callers | Eight identical corpus cases passed per caller; Linux Python also passed all eight | m0-node-results.json, m0-python-results.json and full/Linux logs |

The 16 default exclusions are not sixteen unknown failures: fourteen were run
successfully in the separate physical-I/O run; one is an internal subprocess
fixture (invoked by its supervising tests); one Windows file-symlink fixture
could not be created because this user token lacks the required privilege
(OS error 1314). Its attempted execution is preserved in
windows-native-symlink-attempt.log. No operating-system security setting or user
privilege was changed to make it pass. Directory junction tests passed, but do
not replace the unexecuted file-symlink assertion.

## Reproduction

- `node Implement/tools/check.mjs`; set `PLUGNESS_TEST_PYTHON` to an actual Python
  executable to include that caller (otherwise it explicitly reports NOT RUN).
- `Implement/ci/msrv.ps1` uses the isolated previously installed 1.85.0 toolchain
  under Implement/.toolchains/rustup and the existing locked dependency cache.
- `Implement/ci/run-linux.ps1` invokes the digest-pinned official Rust image and
  local-linux.sh. Network is disabled; source and cached dependencies are
  read-only; only target output is writable. CPU/memory and Cargo jobs are bounded.
- `ci/verify.mjs` retains pure/portable slices for hosted use.

The Rust image's actual compiler is 1.85.1, not exact 1.85.0. Exact-floor testing
was performed on Windows. Initial build attempts hit disk exhaustion; verified
workspace build artifacts were removed and low-size profiles were used for the
successful reruns. Toolchain/image downloads were developer environment setup,
not product install-time behavior or a change to the user's normal Rust default.

## Hosted and product boundaries

(Superseded 2026-12-13: the template was removed and .github/workflows/ci.yml is the active workflow.) At the time, ci/m0-workflow.yml.template remained inactive because placing an active root
.github workflow would violate the required Implement-only location. It defines
Windows/Linux stable plus exact 1.85.0 pure jobs, with an explicit online fetch
phase followed by offline locked verification. A future destination repository
must activate it; the template is not a claimed hosted result.

The Linux suite does not include Windows-specific Workcell/private-directory/
pipe implementations. Full product Linux daemon/store/Workcell parity still
requires those later runtime implementations. Neither local suite substitutes
for real host-model gates or both real frontend products. The Node/Python
adapter is a Rust test caller, not the complete product facade binding.