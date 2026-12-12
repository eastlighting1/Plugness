# M0 / WBS 3.2 narrow conformance evidence

This increment now includes four focused integration tests in
`../plugness/crates/plugness-ir/tests/m0_conformance.rs`. It is not completion of
the 652-requirement WBS 3.2 package or a full requirement-to-result matrix.
No production source was modified. Existing tests were inspected to avoid merely
repeating scalar canonicalization and snapshot projection examples.

## Requirement-oriented evidence

| Requirement | Existing evidence inspected | New coverage / remaining limit |
| --- | --- | --- |
| IR-23, IR-26 canonical UTF-16 key order and deterministic hash input | `src/canonical.rs` tests scalar ordering, escapes, integers and basic arrays | `ir23_ir26_composed_nested_utf16_golden_has_independent_digest` combines nested maps/arrays, both safe-integer endpoints, supplementary/BMP ordering, escaped controls, slash preservation and composed/decomposed Unicode. Exact bytes and a fixed independent digest are asserted. Equivalent surrogate-escape spelling gives the same digest without collapsing distinct Unicode keys. |
| IR-24 forbidden NUL/unpaired surrogates | `src/canonical.rs` tests direct NUL and one unpaired surrogate; `tests/document.rs` tests JSON ingress | New nested object/array raw-JSON cases cover invalid surrogate keys/values and NUL keys/values through parse then canonical hash. Valid paired surrogates remain accepted. The generic JSON parser can decode NUL; the canonical boundary rejects it before hashing. This test does not invent a parser-only rejection requirement. |
| IR-25 safe integer profile | Existing `numeric_boundaries_and_lexical_forms` covers fractions/exponents/overflow | New golden combines both exact safe endpoints with other canonical features. No claim of exhaustive lexical-number fuzzing. |
| RS-TYPE-20 / ADR-042(c), IR-27–29 | Schema normalization and existing document idempotence tests | `rs_type20_nested_schema_required_sets_use_utf16_but_preserve_free_text` verifies required-set ordering at two depths, supplementary/BMP order, duplicate rejection at inner depth, full normalization idempotence and byte-exact decomposed/CRLF/tab description preservation. |
| IR-30–35 snapshot ordering, projection and integrity | `src/snapshot.rs` tests candidate projection, semantic-field sensitivity, sidecar exclusion and reader integrity | Existing tests were retained, not copied into a new self-derived golden. A broad independently produced normalized-resource/snapshot vector corpus remains to be built. |
| IR-20–22, IR-36 publication/sidecar atomicity | Pure snapshot tests plus separate core publication integration tests | Outside this pure IR increment. Cross-platform filesystem failure/atomic-replace evidence is not implied by a canonical hash test. |
| WBS 3.2 semantic/capability/catalog/parameter acceptance | Existing IR modules, resource integration suites and generated schema/catalog checks | These tests cover neither all resource requirements nor every diagnostic code and stage. Full case mapping and independently reviewed expected diagnostics remain open. |

Source paths in the middle column are relative to
`../plugness/crates/plugness-ir/`. Normative references are in
`../SRS-Annexes/B-ir-and-resource-specification.md`, sections 4.1–4.4 and
RS-TYPE-20, and `../WBS.md` entries 3.2 and its children.

## Independent expected value

The golden JSON string was written directly according to UTF-16 ordering and
IR-23 escaping rules. Its UTF-8 bytes were hashed separately with PowerShell/.NET
`System.Security.Cryptography.SHA256.HashData` and `UTF8.GetBytes`, not the
implementation's `canonical::hash` or another call to the code under test.
The resulting lowercase digest is:

`f9a63205ca03bbc04049433037cd7f3e6fac04d592636462e2e1183cf7e232db`

The literal bytes and digest are fixed in the test and shared as
`../Test/conformance/m0/canonical-nested.json`, which the Rust test consumes.
The fixture has `schema:1`, `id`, `requirements`, a JSON `input`, the exact
expected `canonical` string, and lowercase `sha256`. Node/Python readers can
consume these fields without extracting Rust literals. This independent hash
calculation validates the byte commitment; it is not an independent general JCS
implementation or a cross-language conformance runner.

## Executed validation and open work

On the current Windows workspace:

- `cargo test --manifest-path Implement/plugness/Cargo.toml -p plugness-ir --test m0_conformance --offline`: **3 passed, 0 failed**.
- Same manifest/package/test target with `cargo clippy --offline -- -D warnings`:
  **passed**.

An initial exploratory parser-only assertion for NUL failed. Inspection showed
that generic parsing and canonical rejection are separate boundaries; the final
test checks the required pre-hash rejection instead. No production behavior was
changed to satisfy that overly narrow assertion.

No full checker, Linux runner, Rust 1.85 run, frontend compilation, or real-host
probe was executed for this increment. Next evidence work is a versioned shared
corpus spanning normalized resources and expected diagnostics, consumed by the
required runners with explicit requirement/case IDs. These three tests close
specific combinations, not M0 or WBS 3.2 acceptance.

## Shared resource corpus expansion

Four additional schema-1 fixtures use `operation: "normalize_spec"`, explicit
`kind`, `name`, `spec`, and `project`, with either `expected.value` or
`expected.diagnostics` (exact `{code,key_path}` pairs). The Rust integration test
consumes all four and checks exact normalized values/idempotence or the complete
diagnostic multiset, not just the presence of one expected error.

| Fixture | Independent expectation source | Assertion |
| --- | --- | --- |
| `cache-normalize.json` | Annex B RS-CACHE-01..04 and RS-TYPE-06 | Task types sorted, 120s → 2m, empty data version and 10000 maximum-entry defaults. |
| `egress-normalize.json` | RS-EGRESS-01..06, RS-ENV-12 | Host/port sorting, explicit request-size preservation, IP/response-size/level defaults. |
| `cache-diagnostics.json` | RS-ENV-15, RS-CACHE-04 and error catalog | Unknown option PLG-3104 and zero maximum entries PLG-3107 at exact paths; neither error suppresses the other. |
| `cache-duplicate.json` | RS-CACHE-01 and normalization duplicate rule | Repeated task type gives exactly PLG-3110 at its canonical set-element path. |

Expected values and diagnostics were written from the normative field/default
and error tables before running the implementation, not captured from its output.
Existing individual unit examples remain; this addition makes these composed
resource/diagnostic cases shared data with executable exact comparisons.

Latest focused result after expansion: **4 Rust tests passed** (one test consumes
four resource vectors); strict target Clippy passed. The earlier 3-test result
above is the previous increment. Only the canonical fixture is currently suitable
for the root's canonical Node/Python runner; normalization vectors remain
Rust-only until those operations have real adapters. They must not be counted as
cross-runner normalization passes merely because other runners load the JSON.

Root integration: the Node and Python runners now consume all five shared
fixtures through examples/m0-conformance.rs and compare exact expected results.
Both passed on Windows with the existing Python 3.14.3 interpreter. These are
language callers of the same Rust implementation, not independent engines or
production CLI/daemon bindings. check.mjs runs Node and runs Python when
PLUGNESS_TEST_PYTHON explicitly identifies an interpreter; otherwise it prints
NOT RUN. Earlier Rust-only observations describe the pre-integration checkpoint.