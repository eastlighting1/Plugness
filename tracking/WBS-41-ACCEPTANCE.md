# WBS 4.1 syntax acceptance evidence

Date: 2026-12-01 (Asia/Seoul). Scope: locally executable strict YAML syntax work. This report does not certify the loader, C3 resource-field routing, scenario-to-IR compilation, formatter or product protocol server.

## Requirement evidence

All 17 YF-SYN rows link to existing named tests through plugness-iac/tests/TRACE.yaml. The checker rejects absent/duplicate IDs and nonexistent tests.

| Requirements | Implementation and checks |
|---|---|
| 01, 12, 17 | Strict UTF-8/BOM/control/bidi checks; exact Unicode columns, byte offsets and mixed newline positions |
| 02, 03 | YAML 1.2 directives, styles/escapes, documents, compact flow pairs and nested flow-state regressions |
| 04–08 | Anchors/aliases/tags/merge/decoded duplicate rejection; every occurrence; nonempty scalar string keys and limits |
| 09 | YAML 1.2 scalar resolution, safe-integer range, decimal source preservation |
| 10 | Reusable surface scalar helper and real core amount normalization; C3 field selection remains 4.3 |
| 11 | Exact and +1 file/document/depth/node/scalar/key/item boundaries |
| 13 | Lossless CST spans, styles, parent/child roles, comment and blank-line ownership, multiline-quote trailing comments |
| 14 | Shared actual-input-byte/node fuel; sticky exhaustion; precharged CST passes; 10,000 random inputs <=64 KiB, each <1 second |
| 15 | Depth-8192 attack rejected at configured depth; deterministic mutation campaign and independent 5-second watchdog |
| 16 | Recoverable diagnostics before scanner/raw fatal errors are retained; no AST on failure |

The corpus has 228 accepted and 177 rejected distinct inputs. Rejection positions are derived independently from source in the corpus generator, not recorded from parser output. There are 36 Rust test functions (1 internal + 12 conformance + 7 CST/position/fuzz regressions + 5 parser regressions + 8 strict + 3 scalar).

## Complexity and resource review

Input is capped at 1 MiB before decoding. UTF-8 validation, raw-character validation and position indexing are bounded linear passes. Scanner lookahead holds at most 16 characters; collection starts are emitted without buffering arbitrary collection keys. Simple-key/flow state is bounded by collection depth; scalar scanning consumes characters monotonically. Reader collection limits are checked before additional recursion, with at most 24 nested collections. Duplicate-key BTree operations have fixed maximum 8,192 entries and 256-byte keys. CST sweeps operate in source order; quoted/block spans do not sort or repeatedly search the entire source. These bounds establish bounded work per input byte/node for the configured grammar, not a literal count of machine instructions.

The shared counter charges each actual UTF-8 byte delivered to scanner lookahead and each produced node. A fixed linear precharge covers CST construction; exhausted input cannot be mistaken for a successful EOF. Oversize input is defensively PLG-2006 here; loader PLG-1005 dispatch belongs to 4.2. The preprocessing passes have the hard byte bound, but are not individually charged as scanner input.

## Executed results

Windows stable: 36 passed, fmt and strict Clippy passed (windows-stable.log). Windows Rust 1.85.0: 36 passed (windows-msrv.log). Linux Rust 1.85.1: 36 tests passed; 60-second fuzz under 256 MiB address-space/container limits: 354,811 iterations, zero crashes, slowest input 171,177 microseconds (linux-final.log). Older linux-msrv.log/linux-fuzz.log runs are superseded. Rustdoc with warnings denied also passed (rustdoc.log). Windows final 600-second campaign passed: 3,748,328 iterations, zero crashes/timeouts, longest input 221,859 microseconds, 410 seeds, peak working set 39,616,512 bytes (100 ms sampling; fuzz.stdout.log and fuzz-supervisor.log). Logs live in plugness-iac/evidence.

## Remaining integration dependencies

WBS 4.1's shared wording also requires scenarios to compile to expected IR. That depends on loader/schema/merge/compiler work and is not replaced by a parser pass. YF-SYN-10's scalar operation is tested here, but actual resource-field routing is 4.3. Full formatter comment preservation in emitted output, remote CI/nightly execution, and the later frontend fuzz targets remain their respective work packages. The currently executable WBS 4.1 syntax scope is complete. The next implementation package in dependency order is 4.2; the dependent C3/scenario acceptance gates above remain explicitly open.


## Defect discovered by the campaign

The first long campaign found a panic at deterministic iteration 1,481,186: `ey@: >` followed by an indented Arabic character without a final newline. Upstream scanner block-scalar code shadowed the indicator marker with the content marker. CST interpreted that content byte as the indicator and sliced through a multibyte UTF-8 character. The derivative now retains the lexical indicator marker. A permanent saved binary seed, a directory-wide saved-input regression test, and exact indicator-position checks for literal/folded/chomp variants cover the defect. The failed campaign is retained as fuzz-found-block-marker.log and is not reported as a pass. Full checks and the long campaign are rerun after this fix.


