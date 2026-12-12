# Shared Brief render vectors

These literal UTF-8 fixtures are shared contracts for frontend reference and future core renderer checks. `manifest.json` lists each case and its required/optional variable declarations. Each case has a template, a raw JSON values object, and exactly one byte-exact text oracle or an error-code/key-path oracle. Expected outputs are checked-in literals, never derived by the implementation under test.

The reference runner is `iac-tools/tests/brief_vectors.rs`. It checks all 66 cases and repeated-render equality. The set includes D1's example, every grammar construct and rejected construct, depth/name boundaries, each/if truthiness, current-item scope, standalone lines, CRLF and CR normalization, escapes, non-rescanned values, missing/type failures, UTF-8 and the 8192-byte core rendering boundary. The pure reference module has a separate one-million-work-step guard against empty nested loops; it reports PLG-8407 as a render failure.

Core runtime execution and frontend protocol dispatch are not supplied by this fixture set. A core renderer must run these same fixtures before claiming rendering parity.
