# Release order and compatibility evidence (WBS 2.6)

NFR-DC-07 requires core (IR crate) → frontends → core with `frontends.lock`.
The executable row definition is `hosts/compat/matrix.yaml`; the
contract summary is `tools/compat/compatibility-matrix.json`.
`node Implement/tools/compat/compatibility.mjs` validates its version axes against the
current Rust constants and workspace version. It checks prerequisites only.

1. Build/test and release an exact core IR crate and schema asset version.
2. Build/test both product frontends against that exact contract, retaining
   executable identities, versions and hashes for Windows x64 and Linux x64.
3. Generate and validate the core frontend lock from those artifacts, then
   build/test the core distribution with that lock.
4. A nightly cross-repository job must execute every versioned matrix row:
   latest core with latest frontends, and pinned core with pinned frontends.
   Store artifact identities, platform, commands and results for each set.

`package-compatibility.py` packages the source archive, production bundle and
smoke target declarations. `compatibility-plan.py` verifies the package and
rebuilds each row's native harness from its own retained source. The runner
executes full parity, ten-set conformance and ET-BPT/POL/TRL for that row's core.
`test-compatibility.ps1` delegates to this runner; it no longer substitutes the
latest core for a pinned row. Artifact publication and workflow installation
remain separate actions. Current implementation changes await validation.
