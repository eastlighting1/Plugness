# WBS 4.4 Packs and presets acceptance

Date: 2026-12-01 (Asia/Seoul). All changes are under Implement. Three agents implemented assets/content tests, reference graphs/hash tests/fuzz, and lock/presentation/history guards. Root integrated the crate, build verification, Loader lock reads, pre-merge source plans, real filesystem tests and cross-platform checks.

## Completed independent scope

| Requirement | Executable evidence |
|---|---|
| PCK01–06 | Six packs/version1, exact16 normative YAML files; metadata/path/closed-envelope/schema checks; independent JCS vectors and UTF16 ordering; BOM/CRLF normalization; immutable RELEASED comparison during build; retained old-version synthetic catalog test |
| PCK07–10 | Strict reference error classes, duplicates, transitive scope, dependency-first and independent Blueprint orders, shared resources once, version conflict, cycle chain, depth8/9 including a longer memoized secondary path |
| PCK11–12 | Pack resources, project overrides and separate fragment layers preserved for4.5; one effective pack URI/hash input; project and lock raw-byte inputs remain sorted. Merge itself is explicitly deferred |
| PCK13–15 | Closed positioned lock parser; missing/changed entries warn; no frontend writes or lock-text API; real Loader secure cache read, raw lock hash, missing/malformed/matching cases and Linux escape fixture |
| PCK16–18 | List sorted releases; show exact normalized bytes/highest or historical version; dependency eject, provenance/snippet comments, Windows filename protection, deterministic destination-collision refusal; seven init file plans with normalized Project names and no lock |
| PCK19–25 | All pack schemas and inventories; all presets/probes load and prepare; exact starter classes/six operator rules; real core policy decisions; reviewer required schema contract; core net ceiling PLG5101; all16 Shield patterns match AnnexB and positive/negative samples |
| PCK26–27 | Three denial scenario assets consumed by tests; historical change guard plus adversarial self-tests; exact independent normative content assertions. Full compile/runtime denial and both-frontend parity remain gates below |

The checker links all27 PCK IDs to scoped tests, not27 final-acceptance passes. Build execution rejects invalid bundled assets before producing the crate. Runtime APIs return plans/data and never publish files; the core remains responsible for lock/publication. `prepare` intentionally does not call ordinary post-merge model validation on incomplete Project/Blueprint documents: pack-supplied required fields are completed by4.5. It preserves those inputs without fabricating merged IR.

## Verification

Windows stable1.94.1 and exactMSRV1.85.0 each pass131 workspace tests, zeroignored (104 prior components +27 packs). Full stable fmt/strictClippy, all four trace maps and pack guard checks pass. Final supervised Windows60second pack fuzz passes1,298,829 iterations,33,649 successful lock parses and274,053 resolved graphs; max14,470us per iteration; sampled peak8,118,272bytes at100ms. An earlier independent agent campaign passed1,409,696 iterations. Both have zero crashes/watchdog failures. The harness mutates52 lock seeds and generates dependency graphs, performs real parse/compare/resolve calls, and checks replay/invariants.

Linux Rust1.85.1 full workspace passes132 tests, zeroignored: the extra Linux test verifies lock symlink escape rejection. Final Linux60second pack fuzz under256MiB container/address-space limits passes1,364,750 iterations,35,355 successful lock parses and288,135 resolved graphs; max12,185us, zero crashes/watchdog failures. Build occurred separately under2GiB, before runtime memory limits. Current source/schema/asset/runner manifest contains550 SHA256 entries.

## Remaining integration gates

- WBS4.5: actual five-layer merge, operations, final required fields and expected IR. PCK11 is prepared, not claimed merged. Eject refuses colliding destinations until merge semantics can combine them.
- Later assembly/FEP4.11: wire dispatch of list/show/eject/init, compile invoking prepare, warning exit semantics, full probe/preset compilation. Current APIs and source plans are executable without a protocol server.
- Core Check/Shield runtime: reviewer report instance validation and secret output blocking end-to-end. Current tests prove required fields/pattern matches and actual available policy/limit decisions only.
- Ontology frontend and6.x: both products compile each pack to identical IR/snapshot IDs (PCK27).
- Hosted CI/nightly and trusted previous-release baseline: template and guard exist; local no-base run explicitly reports historical comparison NOT RUN. Build still checks current RELEASED hash consistency. The optional guard must receive an independent prior release/PR-base manifest; generating one from the proposed change is not evidence of history.

Next dependency-order package: **4.5 Merge engine**. This report completes currently independent4.4 work, not the full WBS package's future integration acceptance.

