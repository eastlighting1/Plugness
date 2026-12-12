# SC-policy-extension
 · Y+O · M2
- *Intent.* A rule extension referenced from a Policy; its code hash is pinned.
- *Exercises.* POL. FR-POL-04, FR-OPS-06, DR-POL-05, RS-POLICY-07, CHK-6021.
- *Input.* `Extension/path-guard` (`type: rule`, `run: ["node","ext.js"]`, `timeout: 2s`, `protocol: 1`, `code_sha256`) and `Policy.spec.extensions: [path-guard]`.
- *Expected.* Extension and Policy in the IR; no PLG-6021. A second source without `code_sha256` gives PLG-6021 as a warning (`expect: ir+diagnostics` in the variant file `expected.diagnostics.nohash.json`).

