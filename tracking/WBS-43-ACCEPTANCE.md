# WBS 4.3 Envelope / Surface Schema acceptance

Date: 2026-12-01 (Asia/Seoul). All implementation is under Implement. Three subagents implemented bounded hints/surface additions, explicit references/domains, and schema-directed transforms; root integrated envelope/metadata/build identity, independent golden corpus, core parity and real Loader-to-Model validation.

## Executable scope

| Requirements | Evidence |
|---|---|
| ENV01–08 | Required/closed envelope, exact API/kinds, Unicode description/name boundaries, reserved pack fragments, Project placement/count and same-file/cross-file duplicate codes |
| ENV09–11 | Nested key positions and OSA hints; exact normalization/threshold/ties; reference and enum suggestions; misspelled append; independent16,129-pair oracle and long-input bound |
| ENV12–15 | Embedded core schema composition plus surface use/include/rules; per-document error collection, PackRef syntax/bounds, structural rule/apply validation, list operation item checks |
| ENV16–18 | Domain/amount/condition/glob expansion; opaque JSON; required/type/range/name/enum/conditional/cross-field/unknown mappings with source positions and hints |
| ENV19–22 | Explicit named/type/Extension/Brief/Domain checks with supplied pack candidates; one schema release identity; selector helper; Regex dialect reused from core |

MODEL-TRACE.yaml links all22 ENV IDs to existing named tests. Eight hand-authored schema rejection fixtures verify exact code/line/column/hint tuples, independently of runtime diagnostic capture. All15 core-valid resource seeds also pass the frontend; null/unknown-field mutations are rejected. Real filesystem Loader-to-Model tests confirm text references/raw inputs, Domain shorthand, retained operations and opaque JSON without opening nested URI strings.

## Corrections found during integration

The loader previously traversed file:// strings inside opaque JSON. It now stops at exactly the Check.schema container and Connector tool input/body boundaries, while whole Check.schema references still resolve. Regression coverage was added to the loader.

The scanner used a colon marker for an implicit block mapping's start. It now uses the first key marker, fixing parent diagnostic positions and CST preorder. A parser regression and subsequent full/fuzz checks cover the correction. Operator diagnostics map proxy indexes/selectors back to authored append/prepend elements. Mixed noncapturing/inline-flag Regex input retains the prescribed inline-flag hint.

## Executed checks

Windows stable1.94.1, Windows MSRV1.85.0 and Linux1.85.1 full workspace tests each pass104 (37syntax +31loader +36model), zeroignored. Stable fmt/strictClippy and 17syntax/19loader/22model trace checks pass. Windows60second campaigns: syntax222539, loader19003, model205214 iterations; allzero crashes/timeouts. Model reached156057 schema validations and12219 successful approvals, max13504us/input and11313152bytes sampled peak working set. Linux final 60second campaigns under 256MiB container/address-space limits pass: syntax365831 (max170804us), loader385017 (max3530us), model290071 (220608 validations,17287 accepted,max8416us). Zero crashes/timeouts in these final campaigns. The first Linux build under256MiB was killed; it was rebuilt successfully under2GiB before capped runtime execution. One loader launch failed before testing because its fixture path was readonly; the final retry supplies an isolated64MiB tmpfs. Both unsuccessful setup attempts are retained in logs, not counted as successful campaigns. All eight independent golden rejection fixtures also pass the targeted exactMSRV run. model-source-manifest.json records486 source/schema/corpus/runner hashes.

## Remaining dependency gates

- Pack loading/catalog versions/scope/application:4.4. Supplied pack documents are supported; absent packs are not fabricated.
- Final array bounds/merged identities/origins and full expected-IR scenarios:4.5 and later assembler.
- Rules phase/target/effect generation and global rule identity:4.6.
- Deprecated-version migration chain:4.8. Only the current declared API version is accepted until a real migration is supplied.
- FEP handshake/explain/selector dispatch and external diagnostic wire shape:4.11/4.9. Version metadata and typed helpers exist, but no protocol server is claimed.
- Hosted CI/nightly execution and release packaging remain unexecuted; template changes stay under Implement.

These are component dependencies, not substituted by model unit-test passes. The next WBS implementation package is4.4. Independent 4.3 scope is complete; full WBS acceptance retains the above gates.

