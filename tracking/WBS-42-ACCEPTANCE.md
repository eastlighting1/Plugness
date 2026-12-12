# WBS 4.2 Loader acceptance evidence

Date: 2026-12-01 (Asia/Seoul). Implementation: plugness-iac/crates/iac-loader. All changes remain below Implement. Three subagents implemented secure filesystem handling, field references, and independent integration tests; root integrated the loader and final review corrections.

## Implemented scope

| Requirement | Evidence |
|---|---|
| LDR01–02 | Exact-name upward locate, root-only detect, no content parsing in detect; entry handle containment checked |
| LDR03–08 | Four ordered groups, immediate kind folders/extensions, nontransitive entry includes, UTF-16 sorting, deduplication, original document indexes and empty-document skipping |
| LDR09–13 | Portable lexical path rejection; NFC/full-casefold collisions including ancestor directories; component-wise symlink/junction resolution; 40/41-hop boundary and loops; native Windows ordinal comparison; real-handle check/open swap rejection |
| LDR14 | No environment reads/interpolation; embedded typed-field and conditional-field checks; literal free text preserved |
| LDR15 | Four allowed field expansions, lexical single-line recognition, block/multiline literal preservation, BOM/LF/UTF-8/size checks, mapping-only structured references |
| LDR16 | Exact/+1 1 MiB file, 16 MiB project, 1,024 files and 1,024 include entries; bounded unique discovery candidates |
| LDR17–18 | Data-reference readability without expansion/hash input; SecretRef remains opaque and validates only typed fields |
| LDR19 | Unique logical path entries, SHA-256 over raw bytes, UTF-16-sorted inputs; BOM/CRLF raw hashes tested |

LOADER-TRACE.yaml and check-loader-trace.mjs enforce 19 IDs linked to existing tests. Core schema assets are embedded at build time; selecting a type does not imply implementing full C3 schema validation. Parser diagnostics retain per-file positions and aggregate across discovered files before any field expansion; an invalid entry cannot provide includes.

## Security and determinism review

Content reads are entry/kind/include/extension YAML or explicitly selected file-reference fields. Data-reference checks open verified handles without reading their content and intentionally do not appear in inputs. Directory inspection uses metadata and verified handle-based listing; ignored files are not opened for classification. The main load API does not scan the project tree. Lower-level Context/SecureRoot primitives remain explicit caller APIs for future pack work.

Windows uses GetFinalPathNameByHandleW, GetFileInformationByHandleEx and CompareStringOrdinal through an isolated documented unsafe module. Linux uses /proc/self/fd, with O_NONBLOCK before checking regular file type. Unknown reparse points/unsupported platforms fail closed. Native containment is separate from stronger portable Unicode collision checks. A regression specifically rejects conflating Kelvin sign with K, dotted I with i+combining dot, and sharp-s with SS for Windows containment. Link-target parent segments are interpreted only after preceding links, avoiding lexical-collapse mistakes.

Selected files, documents and inputs are ordered deterministically. Native streaming directory enumeration order is not an output/read order. If several invalid directory entries exist, discovery can fail on whichever invalid name the native enumerator encounters first; full cross-platform diagnostic ordering of simultaneous discovery errors remains a documented limitation for the later diagnostic integration. This does not alter successful project read/document order or collected parser diagnostic order.

## Executed checks

Windows stable Rust 1.94.1: 66 passed (30 loader + 36 syntax), zero ignored; fmt, strict Clippy and both trace checkers passed. Windows Rust 1.85.0: 66 passed. Linux Rust 1.85.1: 66 passed, including Linux-only 40/41-hop and link-target parent-segment tests (Windows instead runs native ordinal comparison regression). Final 60-second loader fuzz: Windows 24,304 iterations, zero crashes/timeouts, slowest input 6,165 microseconds, sampled peak working set 7,315,456 bytes; Linux 376,421 iterations, zero crashes/timeouts, slowest input 3,794 microseconds under 256 MiB address-space/container caps. Both use 123 seeds. Logs: loader-windows-stable.log, loader-windows-msrv.log, loader-linux-final.log, loader-fuzz-windows.stdout.log, loader-fuzz-supervisor.log. The currently executable independent Loader scope is complete; next implementation package is 4.3.

## Dependencies not claimed complete

- Actual FEP request dispatch around detect: 4.11.
- Full envelope/surface schema validation and transformed IR: 4.3 and later compiler/assembler work.
- Pack dependency cycles, bundled pack content and packs.lock input accounting: 4.4 (there are no pack reads in this loader slice).
- Expected-IR scenarios, product integration, hosted/nightly CI execution.

The deterministic loader mutation harness uses 123 seeds, actual load calls, known-file containment assertions, and an independent five-second watchdog. Linux runs enforce a 256 MiB address-space/container cap; Windows observes working-set peaks at 100 ms intervals (not a hard allocation cap). It is not coverage-guided fuzzing. The inactive CI template includes 60-second change campaigns and hourly-duration nightly campaigns.

