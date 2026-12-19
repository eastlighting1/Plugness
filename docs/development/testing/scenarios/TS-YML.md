# Test Scenarios: YAML Frontend, Golden Image, Conversion (area YML)

| Item | Value |
| --- | --- |
| Area | YML |
| Part of | `Test-Scenarios.md` (PLG-TSC-001), Section 7 |
| Feature set | YAML frontend (`plugness-frontend-yaml`), golden image support, conversion (YAML side) |
| Requirement families | `FR-YML-01` to `FR-YML-19`, `FR-GLD-01` to `FR-GLD-05`, `FR-CNV-01` to `FR-CNV-03`, `YF-SYN`, `YF-LDR`, `YF-ENV`, `YF-PCK`, `YF-MRG`, `YF-RUL`, `YF-BRF`, `YF-TLS`, `YF-DGN`, `YF-GLD`, `YF-CNV`, `YF-FEP`, `YF-TST`, `RS-PACK-01` to `RS-PACK-11`, error codes `PLG-1xxx` to `PLG-5xxx` that the frontend raises |
| Annexes used | D1 (YAML frontend), B (resource kinds, pack table 3.16, types, error catalog), C (frontend protocol, pack lock, convert, freeze), F (fixtures, scenarios `SC-*`, fuzz and parity) |
| Scenarios | 25 |
| Cases | 199 (see `TC-YML.md`) |
| Standards | ISO/IEC/IEEE 29119-3 and 29119-4 (outline and technique names), ISO/IEC 25010 (quality characteristics). No formal conformance is claimed. |

## 1 Notes for the reader

- The oracle is the requirement text (`Test-Scenarios.md`, Section 2). The files of the YAML frontend are the input; the observable results are diagnostics (code, severity, file, line, column, hint), the compiled resources, the files returned by frontend methods, and exit codes of the core commands.
- Limits are the constants of the frontend build (file 1048576 bytes, 24 levels, 100000 nodes, 65536 scalar bytes, 256 key bytes, 8192 items, 256 documents, 1024 files, 16777216 bytes per project). They are provisional defaults; a changed default changes the boundary values of the cases and nothing else.
- Cases that rely on host tool names or model names in the packs carry the gate tags `G0-01` and `G0-03`. Cases for the parser carry `G0-14` per closure plan (A: event parser with pre-scan; B: own loader on an event parser; C: own subset parser). The Windows handle-path case carries `G0-12`.
- Core codes (`PLG-5101`, `PLG-6xxx`, `PLG-8xxx`) appear where the frontend must produce an IR so that the core reports them; they are checked through the core commands.

## 2 Scenarios


### TS-YML-01 Forbidden YAML constructs are rejected

| Field | Value |
| --- | --- |
| ID | TS-YML-01 |
| Title | Forbidden YAML constructs are rejected |
| Objective | Show that the parser rejects aliases, anchors, tags, merge keys, duplicate keys, unsupported directives, complex or empty keys, and bidirectional control characters, each with the stated code and position, and that it reports all errors of the first group before it stops. |
| Feature set and components | YML; iac-syntax, iac-loader |
| Trace | AC-RBL-1, AC-RBL-2, NFR-SEC-03, FR-YML-01, YF-SYN-02, YF-SYN-04, YF-SYN-05, YF-SYN-06, YF-SYN-07, YF-SYN-08, YF-SYN-16, YF-SYN-17, PLG-2001, PLG-2002, PLG-2003, PLG-2004, PLG-2005, B3 |
| Test conditions | TCOND-YML-01: Alias and anchor are rejected at the `&` or `*` token (PLG-2002).<br>TCOND-YML-02: Every tag form and the `%TAG` directive are rejected (PLG-2003).<br>TCOND-YML-03: The merge key is rejected in plain, double-quoted, and single-quoted form (PLG-2004).<br>TCOND-YML-04: A duplicate key is rejected in block and flow style, comparing decoded text (PLG-2001).<br>TCOND-YML-05: Only YAML 1.2, only scalar keys, no empty key (PLG-2005).<br>TCOND-YML-06: Bidirectional control characters are rejected in scalars, keys, and comments (PLG-2005).<br>TCOND-YML-07: PLG-2001 to PLG-2004 do not stop the file; PLG-2005 to PLG-2007 do. |
| Coverage items | Equivalence classes: alias, anchor on scalar, anchor on collection, 5 tag forms, 3 merge-key styles, block and flow duplicate, `a` equals `"a"`, `a` differs from `A`; boundary characters U+202A, U+202E, U+2066, U+2069 rejected and U+2029, U+206A accepted; error codes PLG-2001 to PLG-2005. |
| Technique | Equivalence partitioning; boundary value analysis; syntax testing; error guessing |
| Quality characteristic | Security; functional suitability |
| Level and mode | Unit; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Parser `iac-syntax` built with the default constants; files are given as bytes to the parser, without a project. |
| Scenario flow | Feed each malformed file to the parser; collect the diagnostics; compare code, line, column, message fragment, and hint with the expected values; feed the matching accepted variant and expect no diagnostic. |
| Pass criteria | Every rejected input gives exactly the listed diagnostics in order; every accepted variant gives none; no input crashes the parser. |
| Gate | none |
| Cases | TC-YML-001 to TC-YML-008 |

### TS-YML-02 Accepted syntax, scalar typing, encoding, and positions

| Field | Value |
| --- | --- |
| ID | TS-YML-02 |
| Title | Accepted syntax, scalar typing, encoding, and positions |
| Objective | Show that the accepted YAML subset is read as the YAML 1.2 core schema defines, that encoding faults are rejected, and that every node has a 1-based line, column, and byte offset that survive CRLF, CR, a BOM, and multi-byte characters. |
| Feature set and components | YML; iac-syntax, iac-model |
| Trace | FR-YML-01, FR-YML-14, YF-DGN-02, YF-SYN-01, YF-SYN-03, YF-SYN-09, YF-SYN-10, YF-SYN-12, YF-SYN-13, RS-TYPE-07, RS-TYPE-24, PLG-2005, PLG-2007, PLG-3106, PLG-3107 |
| Test conditions | TCOND-YML-08: Every accepted construct of the subset produces the expected data.<br>TCOND-YML-09: Scalar typing follows the core schema table; keys are never typed.<br>TCOND-YML-10: Only well-formed UTF-8 is accepted; a BOM is stripped; control characters are rejected.<br>TCOND-YML-11: Positions count characters, not bytes, and are independent of the line terminator.<br>TCOND-YML-12: A concrete syntax tree keeps comments and styles for `fmt`.<br>TCOND-YML-13: A plain number for a UsdAmount field is converted from its lexeme; other non-string scalars are rejected. |
| Coverage items | Typing table rows (null, boolean, integer, float, string) with boundary 2^53-1 and 2^53; escape list accepted and rejected; encoding classes (valid, invalid byte, NUL, control, BOM, UTF-16); line terminators LF, CRLF, CR. |
| Technique | Equivalence partitioning; boundary value analysis; syntax testing |
| Quality characteristic | Functional suitability; portability |
| Level and mode | Unit; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Parser and surface validator built with default constants. |
| Scenario flow | Parse accepted documents and compare the data tree with the expected JSON; parse faulty bytes and compare diagnostics; compare positions. |
| Pass criteria | Data trees, diagnostics, and positions equal the expected values for every input. |
| Gate | none |
| Cases | TC-YML-009 to TC-YML-016 |

### TS-YML-03 Syntax and size limits at and beyond the boundary

| Field | Value |
| --- | --- |
| ID | TS-YML-03 |
| Title | Syntax and size limits at and beyond the boundary |
| Objective | Show that every parser, loader, and output limit rejects the value one beyond the limit with the right code and message, and accepts the value on the limit. |
| Feature set and components | YML; iac-syntax, iac-loader, iac-model |
| Trace | FR-YML-01, YF-DGN-05, YF-FEP-06, YF-LDR-05, YF-LDR-16, YF-MRG-15, YF-SYN-08, YF-SYN-11, YF-SYN-16, PLG-1005, PLG-2006 |
| Test conditions | TCOND-YML-14: Each limit of the syntax limit table accepts N and rejects N+1.<br>TCOND-YML-15: Loader limits (file bytes, project bytes, file count, include entries) accept N and reject N+1.<br>TCOND-YML-16: Output limits (diagnostics, IR resources, IR bytes, IR depth, set arguments) accept N and reject N+1.<br>TCOND-YML-17: The first exceeded limit is reported with name, value, and limit. |
| Coverage items | Boundary values: file_bytes 1048576/1048577, documents 256/257, depth 24/25, nodes 100000/100001, scalar_bytes 65536/65537, key_bytes 256/257, collection_items 8192/8193, include_entries 1024/1025, files 1024/1025, project bytes 16777216/16777217, diagnostics 1000/1001, resources 2048/2049, set args 256/257; codes PLG-1005, PLG-2006. |
| Technique | Boundary value analysis |
| Quality characteristic | Security; performance efficiency |
| Level and mode | Unit; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Frontend built with the default constants. Harness generators build files of exact sizes (the generator `gen` produces the named shape and prints its measured size). |
| Scenario flow | Generate the boundary input, parse or compile, and compare the diagnostics; generate the input beyond the boundary and compare the diagnostics. |
| Pass criteria | On the limit: no limit diagnostic. Beyond the limit: exactly the stated diagnostic and no crash. |
| Gate | none |
| Cases | TC-YML-017 to TC-YML-021 |

### TS-YML-04 Parser robustness and parser-gate closure plans

| Field | Value |
| --- | --- |
| ID | TS-YML-04 |
| Title | Parser robustness and parser-gate closure plans |
| Objective | Show that no input makes the parser panic, loop, or recurse without bound, that fuzz targets and regressions are part of CI, and that each parser closure plan of the open parser fact gives the same results on the same corpus. |
| Feature set and components | YML; iac-syntax, CI |
| Trace | NFR-SEC-03, FR-YML-01, FR-YML-02, YF-SYN-03, YF-SYN-04, YF-SYN-05, YF-SYN-06, YF-SYN-07, YF-SYN-12, YF-SYN-14, YF-SYN-15, YF-TST-06, PLG-2005, PLG-2006, B5 |
| Test conditions | TCOND-YML-18: Nesting, truncation, and binary garbage give one diagnostic and no crash.<br>TCOND-YML-19: Run time is bounded by the parse fuel.<br>TCOND-YML-20: All eight fuzz targets run in CI and a fixed crash is replayed.<br>TCOND-YML-21: Closure plan A (event parser with a pre-scan) gives the corpus results.<br>TCOND-YML-22: Closure plan B (own loader on an event parser) gives the corpus results.<br>TCOND-YML-23: Closure plan C (own subset parser) gives the corpus results. |
| Coverage items | Input classes: deep nesting, truncated, tab indentation, binary, 64 KiB random; fuzz targets syntax, loader_paths, merge, template, rules, didyoumean, fmt, export; closure plans A, B, C each on the same 12 corpus files. |
| Technique | Random testing; error guessing; metamorphic testing |
| Quality characteristic | Security; reliability |
| Level and mode | Unit and system; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Corpus `corpus/valid`, `corpus/invalid`, and fuzz seeds are present. Plan cases run the same corpus on a build of the stated plan. |
| Scenario flow | Run adversarial inputs; run the fuzz targets for the stated time; run the shared corpus on each closure plan and compare the diagnostics list with the expected file. |
| Pass criteria | Zero crashes, zero panics, zero runs above 5 s, memory below 256 MiB; each plan reproduces the expected diagnostics of the corpus. |
| Gate | GATE G0-14 |
| Cases | TC-YML-022 to TC-YML-027 |

### TS-YML-05 Loader discovery, file set, and reading order

| Field | Value |
| --- | --- |
| ID | TS-YML-05 |
| Title | Loader discovery, file set, and reading order |
| Objective | Show that the loader finds the entry file upward, reads only the files the rules allow in a deterministic order, treats multi-document files as several resources, and lists every file it opened. |
| Feature set and components | YML; iac-loader |
| Trace | AC-RBL-3, IR-03, NFR-PORT-01, FR-FEP-04, FR-YML-03, FR-YML-05, YF-LDR-01, YF-LDR-02, YF-LDR-03, YF-LDR-04, YF-LDR-05, YF-LDR-06, YF-LDR-07, YF-LDR-08, YF-LDR-19, IF-FEP-18, PLG-1001, PLG-1007, PLG-1301, PLG-2008, B6 |
| Test conditions | TCOND-YML-24: The entry file is found by an upward search; `detect` is cheap and does not parse.<br>TCOND-YML-25: Kind folders and `include` are read as stated, non-recursively, with `.yaml` only.<br>TCOND-YML-26: No file outside the permitted list is opened.<br>TCOND-YML-27: The reading order is by UTF-16 code units of the project-relative path, independent of the directory listing.<br>TCOND-YML-28: Extension declarations are read by convention.<br>TCOND-YML-29: Multi-document files give one resource per document.<br>TCOND-YML-30: `inputs` lists every opened file once with its SHA-256. |
| Coverage items | Equivalence classes: entry above, entry missing, `.yml`, subdirectory, include file, include directory, include missing, glob character, extension dir with and without file; order boundary case U+FF5E against U+1F600; document counts 0, 1, 3; codes PLG-1001, PLG-1007, PLG-1301, PLG-2008. |
| Technique | Equivalence partitioning; decision table testing; metamorphic testing |
| Quality characteristic | Functional suitability; portability |
| Level and mode | Integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | A project root `R` with `plugness.yaml` (Project `my-app`, `domains: [default]`) and the stated additional files. A file-access trace (opened paths in order) is available. |
| Scenario flow | Run the loader or `plugness validate --json` on the prepared tree; compare diagnostics, the resources, the file-access trace, and `inputs`. |
| Pass criteria | Diagnostics and traces equal the expected values; no file outside the allowed list appears in the trace. |
| Gate | none |
| Cases | TC-YML-028 to TC-YML-034 |

### TS-YML-06 Path containment: traversal, links, junctions, reserved names

| Field | Value |
| --- | --- |
| ID | TS-YML-06 |
| Title | Path containment: traversal, links, junctions, reserved names |
| Objective | Show that no file outside the project root is read through a path, a link, a junction, a race, or a `file://` value, and that unsafe or ambiguous path spellings are rejected the same way on both operating systems. |
| Feature set and components | YML; iac-loader |
| Trace | NFR-PORT-02, NFR-SEC-03, FR-YML-04, YF-LDR-09, YF-LDR-10, YF-LDR-11, YF-LDR-12, YF-LDR-13, YF-LDR-15, YF-LDR-17, YF-TST-10, RS-TYPE-09, PLG-1002, PLG-1003, PLG-1006, PLG-1007, B5 |
| Test conditions | TCOND-YML-31: Path syntax rules of the project path type are enforced before any open.<br>TCOND-YML-32: Links and junctions leaving the root are rejected; links staying inside are allowed.<br>TCOND-YML-33: Link loops and chains above 40 hops are cycles.<br>TCOND-YML-34: A link swapped after the check is caught.<br>TCOND-YML-35: Reserved device names, trailing dot or space, and case or normalization collisions are rejected on both systems.<br>TCOND-YML-36: A `file://` target outside the root is rejected. |
| Coverage items | Path partitions (leading slash, drive, backslash, empty segment, dot, dotdot, 240 and 241 characters, control character); link kinds (symlink to file, directory symlink, junction, inside link); hops 40 and 41; reserved names CON PRN AUX NUL COM1-COM9 LPT1-LPT9 with and without extension, COM0 and CON1 accepted; collisions by case and by NFC; codes PLG-1002, PLG-1003, PLG-1006, PLG-1007. |
| Technique | Equivalence partitioning; boundary value analysis; error guessing; random testing |
| Quality characteristic | Security; portability |
| Level and mode | Integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Project root `R`; for link cases the target outside the root is `/outside/secret.yaml` (Linux) or `D:\outside\secret.yaml` (Windows) containing a valid Policy. The harness creates links at test time. |
| Scenario flow | Reference the path through `include`, a kind folder, or `file://`; compile; check the diagnostic and the file-access trace; check that the outside file is never opened. |
| Pass criteria | Every outside or unsafe path gives the stated code and the trace never shows a read of an outside file. |
| Gate | GATE G0-12 (the Windows handle-path case only) |
| Cases | TC-YML-035 to TC-YML-044 |

### TS-YML-07 No interpolation, secret references, and file references

| Field | Value |
| --- | --- |
| ID | TS-YML-07 |
| Title | No interpolation, secret references, and file references |
| Objective | Show that environment variables are never read or expanded, that secrets stay references, and that `file://` values are resolved, normalized, size-checked, and recorded as inputs. |
| Feature set and components | YML; iac-loader, iac-model |
| Trace | IR-03, FR-YML-04, FR-YML-06, YF-LDR-06, YF-LDR-14, YF-LDR-15, YF-LDR-16, YF-LDR-17, YF-LDR-18, YF-LDR-19, RS-TYPE-08, PLG-1004, PLG-1005, PLG-2007, PLG-3107, B3 |
| Test conditions | TCOND-YML-37: `${...}` is literal text in free text and an error in pattern-typed fields.<br>TCOND-YML-38: Only the allow list of environment variables is read.<br>TCOND-YML-39: `secret://name` is passed through unchanged and a malformed reference is rejected.<br>TCOND-YML-40: `file://` is resolved for the four fields, normalized to LF, size-checked, added to inputs; never for a block scalar.<br>TCOND-YML-41: A reference in `context.references` is checked for existence but not read. |
| Coverage items | Fields: free text, Name, ProjectPath, Url, HostPattern, Duration; secret name lengths 64 and 65; file sizes 65536 and 65537; line ends LF, CRLF, CR; BOM; block scalar versus plain scalar; codes PLG-1004, PLG-1005, PLG-2007, PLG-3107. |
| Technique | Equivalence partitioning; boundary value analysis |
| Quality characteristic | Security; functional suitability |
| Level and mode | Integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Project FX-CW; environment variable `API=https://evil.example` and `HOME=/home/test` set in the process that starts the core. |
| Scenario flow | Compile projects that contain the stated values; compare the IR value, the diagnostics, and the file-access and environment trace. |
| Pass criteria | Literal values are kept, errors have the stated codes, and the trace shows no environment read outside the allow list. |
| Gate | none |
| Cases | TC-YML-045 to TC-YML-050 |

### TS-YML-08 Envelope, kinds, names, unknown keys, and hints

| Field | Value |
| --- | --- |
| ID | TS-YML-08 |
| Title | Envelope, kinds, names, unknown keys, and hints |
| Objective | Show that every document has a valid envelope, that kind, version, names, duplicates, and unknown keys are checked with the codes and hints the specification gives, and that the hint algorithm gives the stated suggestion or key list. |
| Feature set and components | YML; iac-model |
| Trace | FR-YML-07, FR-YML-17, YF-ENV-01, YF-ENV-02, YF-ENV-03, YF-ENV-04, YF-ENV-05, YF-ENV-06, YF-ENV-07, YF-ENV-08, YF-ENV-09, YF-ENV-10, YF-ENV-11, YF-ENV-12, YF-ENV-18, YF-ENV-19, RS-ENV-06, RS-ENV-07, PLG-3101, PLG-3102, PLG-3103, PLG-3104, PLG-3105, PLG-3106, PLG-3107, PLG-3108, PLG-3109, PLG-3111, PLG-3114, PLG-3115, PLG-4001, PLG-4002, PLG-4003, PLG-4004 |
| Test conditions | TCOND-YML-42: The four envelope members are required; extra members are rejected.<br>TCOND-YML-43: The version, kind, and name rules reject wrong values with a hint.<br>TCOND-YML-44: Project is allowed once in the entry file only; duplicate resources are detected.<br>TCOND-YML-45: Unknown keys at any depth give PLG-3104 at the key with a hint.<br>TCOND-YML-46: The did-you-mean algorithm uses edit distance with transposition, case folding, threshold, and tie rules.<br>TCOND-YML-47: Free-key maps validate keys by their key type. |
| Coverage items | Kinds: 15 accepted, 3 near misses, 1 far miss; names 1, 64, 65 characters, leading hyphen, underscore, reserved name; description 512 and 513; hint classes (close, case-only, transposition, tie, none, more than 8 candidates); codes PLG-3101 to PLG-3104, PLG-3108, PLG-3109, PLG-3111, PLG-3114, PLG-4002. |
| Technique | Equivalence partitioning; boundary value analysis; decision table testing; syntax testing |
| Quality characteristic | Usability; functional suitability |
| Level and mode | Unit and integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Project with `plugness.yaml` and the stated resource files; a unit entry point for the hint function `didyoumean(unknown, candidates)`. |
| Scenario flow | Compile the faulty documents and compare codes, positions, messages, and hints; call the hint function with the listed inputs. |
| Pass criteria | Codes, positions, and hint texts equal the expected values. |
| Gate | none |
| Cases | TC-YML-051 to TC-YML-060 |

### TS-YML-09 Surface shorthands, regex dialect, domains, and opaque values

| Field | Value |
| --- | --- |
| ID | TS-YML-09 |
| Title | Surface shorthands, regex dialect, domains, and opaque values |
| Objective | Show that the four shorthands are expanded to the IR form, that domains of a monorepo are validated, that regular expressions outside the linear-time dialect are rejected, and that opaque JSON values are neither interpreted nor merged. |
| Feature set and components | YML; iac-model |
| Trace | FR-YML-07, FR-YML-08, FR-YML-12, FR-YML-18, YF-ENV-13, YF-ENV-14, YF-ENV-15, YF-ENV-16, YF-ENV-17, YF-ENV-20, YF-ENV-21, YF-ENV-22, YF-FEP-14, RS-POLICY-08, RS-POLICY-15, RS-TYPE-13, CHK-6011, PLG-3104, PLG-3106, PLG-3107, PLG-4004, PLG-5002, ADR-050 |
| Test conditions | TCOND-YML-48: Domain string items, plain numbers for money, multi-key match, and a single glob string are expanded.<br>TCOND-YML-49: Invalid combinations of shorthands are rejected.<br>TCOND-YML-50: Domains are unique, path-normalized, limited to 256, and checked by name.<br>TCOND-YML-51: Regex values outside the dialect are rejected with a hint; allowed constructs are accepted.<br>TCOND-YML-52: List operators are accepted only on lists and only with their two keys.<br>TCOND-YML-53: JSON values of Check and Connector tools are opaque.<br>TCOND-YML-54: `rules` has two meanings by kind; `use` has a count limit. |
| Coverage items | Shorthand forms (domains string, UsdAmount number, match 2 and 4 keys, glob string, glob list 64 and 65); domain count 256 and 257; regex constructs (inline flag, back-reference, look-around, possessive, repetition 1000 and 1001, length 0, 1, 1024, 1025); `use` count 64 and 65; codes PLG-3104, PLG-3106, PLG-3107, PLG-4004, PLG-5002. |
| Technique | Equivalence partitioning; boundary value analysis; syntax testing |
| Quality characteristic | Functional suitability; usability |
| Level and mode | Unit and integration; all |
| Priority | P2 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Project FX-CW with the stated additions. |
| Scenario flow | Compile the documents and compare the frontend IR and the diagnostics. |
| Pass criteria | IR excerpts and diagnostics equal the expected values. |
| Gate | none |
| Cases | TC-YML-061 to TC-YML-067 |

### TS-YML-10 Pack references, scope, and application order

| Field | Value |
| --- | --- |
| ID | TS-YML-10 |
| Title | Pack references, scope, and application order |
| Objective | Show that pack references need an integer version, remote content is refused, scope and dependency rules hold, and packs are applied in the stated order without repeats. |
| Feature set and components | YML; iac-packs, iac-model |
| Trace | SC-err-pack-no-version, FR-YML-04, FR-YML-08, FR-YML-09, FR-YML-11, YF-ENV-13, YF-LDR-13, YF-MRG-05, YF-PCK-07, YF-PCK-08, YF-PCK-09, YF-PCK-10, YF-PCK-12, PLG-1003, PLG-1101, PLG-1102, PLG-1103, PLG-1401, PLG-2006, PLG-3107, PLG-3114, PLG-3115, B5 |
| Test conditions | TCOND-YML-55: Reference syntax and the failure classes are told apart (no version, unknown pack, unknown version, remote scheme, malformed).<br>TCOND-YML-56: A pack of scope `project` is valid only in the Project; scope `any` in both.<br>TCOND-YML-57: Dependencies are applied first, in `uses` order, once per list; Blueprint expansion skips packs already applied.<br>TCOND-YML-58: Cycles, depth above 8, and two versions of one pack are errors.<br>TCOND-YML-59: The `use` list takes 1 to 64 references without duplicates. |
| Coverage items | Reference forms (7); scopes (project in Blueprint, any in both); expansion cases (single, dependency, two Blueprints, Project plus Blueprint); chain depth 8 and 9; cycle length 2; version conflict; codes PLG-1003, PLG-1101, PLG-1102, PLG-1103, PLG-1401, PLG-2006, PLG-3107, PLG-3114, PLG-3115. |
| Technique | Equivalence partitioning; boundary value analysis; decision table testing |
| Quality characteristic | Functional suitability; security |
| Level and mode | Integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Bundled packs at version 1. A test pack tree adds packs `ta@1`, `tb@1` (`tb` uses `ta`), `tc@1` (cycle with `td@1`), `td@1`, a chain `ch1@1` to `ch9@1` (each uses the next), `ta@2`, and a pack `tscope@1` with scope `project`. |
| Scenario flow | Compile projects with the listed `use:` entries and compare the diagnostics, the resource set, and the `inputs` pack entries. |
| Pass criteria | Diagnostics and application order equal the expected values. |
| Gate | none |
| Cases | TC-YML-068 to TC-YML-072 |

### TS-YML-11 Pack integrity, lock file, and pack methods

| Field | Value |
| --- | --- |
| ID | TS-YML-11 |
| Title | Pack integrity, lock file, and pack methods |
| Objective | Show that pack identity and content hash are stable and independent of line ends, that released versions never change, that the lock file is compared at every compile and written only by the core, and that the pack methods list, show, and eject give the exact content. |
| Feature set and components | YML; iac-packs; core pack lock |
| Trace | SC-pack-eject, SC-pack-net-closed-denial, SC-pack-readonly-denial, SC-pack-shield-basic-denial, FR-YML-09, FR-YML-10, FR-YML-19, YF-DGN-09, YF-PCK-01, YF-PCK-02, YF-PCK-03, YF-PCK-04, YF-PCK-05, YF-PCK-06, YF-PCK-13, YF-PCK-14, YF-PCK-15, YF-PCK-16, YF-PCK-17, YF-PCK-18, YF-PCK-19, YF-PCK-26, YF-PCK-27, YF-TST-03, RS-PACK-10, IF-CLI-22, IF-FEP-25, IF-FEP-26, IF-FEP-27, IF-FEP-29, PLG-1201, PLG-3104, PLG-3105, PLG-3106, B3 |
| Test conditions | TCOND-YML-60: A pack has a name, an integer version, and a directory that agrees with its metadata.<br>TCOND-YML-61: The content hash follows the stated algorithm and ignores line ends and BOM.<br>TCOND-YML-62: Released versions cannot change.<br>TCOND-YML-63: The lock lists every pack in effect, sorted; a difference is a warning at compile and drift at `pack lock --check`.<br>TCOND-YML-64: The frontend writes no lock file and returns no lock text.<br>TCOND-YML-65: `packs.list`, `packs.show`, `packs.eject` return the stated content; old versions are served.<br>TCOND-YML-66: Every released pack passes its probe project and a change to a safety pack needs a denial scenario. |
| Coverage items | Metadata key set; scope values; description 1, 256, 257 characters; hash vectors (LF, CRLF, BOM, changed file, reordered `uses`); lock cases (matching, wrong hash, missing entry, missing file, malformed); methods (list 6 entries, show known/unknown/old version, eject with and without `uses`, reserved file name); codes PLG-1201, PLG-3104, PLG-3105, PLG-3106. |
| Technique | Equivalence partitioning; boundary value analysis; metamorphic testing; state transition testing |
| Quality characteristic | Reliability; security; maintainability |
| Level and mode | Integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Frontend build with the six bundled packs. `conformance/packs/hash/*` vectors. Project FX-CW with `.plugness/packs.lock` written by `plugness pack lock`. |
| Scenario flow | Compute and compare hashes; compile with a matching and a modified lock; call the pack methods through the FEP; run `plugness pack lock` and `pack lock --check`. |
| Pass criteria | Hashes equal the vectors; warnings and exit codes equal the stated values; the frontend leaves the file system unchanged. |
| Gate | none |
| Cases | TC-YML-073 to TC-YML-080 |

### TS-YML-12 Bundled packs equal the neutral pack table

| Field | Value |
| --- | --- |
| ID | TS-YML-12 |
| Title | Bundled packs equal the neutral pack table |
| Objective | Show that each of the six bundled packs contains exactly the resources, keys, values, rule order, and patterns that the pack table fixes, that each behaves as intended on sample calls, and that a pack used alone compiles cleanly. |
| Feature set and components | YML; iac-packs |
| Trace | SC-pack-net-closed-denial, SC-pack-readonly-denial, FR-YML-10, FR-YML-11, YF-PCK-20, YF-PCK-21, YF-PCK-22, YF-PCK-23, YF-PCK-24, YF-PCK-25, YF-PCK-27, RS-PACK-01, RS-PACK-02, RS-PACK-03, RS-PACK-04, RS-PACK-05, RS-PACK-06, RS-PACK-07, RS-PACK-08, RS-PACK-09, RS-PACK-10, RS-PACK-11, CHK-6001, CHK-6005, CHK-6010, CHK-6012, B13, B5 |
| Test conditions | TCOND-YML-67: `shield-basic` holds the 6 input and 10 output patterns, with no inline flags, sorted by id.<br>TCOND-YML-68: `readonly` denies the five write tools by name, allows `Read`, and sets a project ceiling.<br>TCOND-YML-69: `code-worker` allows reads, git queries, and writes in the Workcell; asks for other shell commands.<br>TCOND-YML-70: `reviewer` adds the report Check to `readonly`.<br>TCOND-YML-71: `net-closed` has an empty Egress and a project ceiling that makes any host an error.<br>TCOND-YML-72: `starter` has the Classes, the Domain, the level, and six protected operator deny rules.<br>TCOND-YML-73: Each pack used alone equals the table and compiles without error. |
| Coverage items | Six packs; per pack: every resource, field, rule order, and value of the table; sample calls (allow, ask, deny, no_rule) and pattern samples (6 input, 10 output); the differences list of the first draft (git show, PowerShell, Grep, Glob rules) checked absent. |
| Technique | Requirements-based testing; equivalence partitioning; decision table testing |
| Quality characteristic | Security; functional suitability |
| Level and mode | Integration and system; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Each pack is used alone in a minimal project: Project `m` with `use: [plugness:pack/<name>@1]` and one Blueprint `w` with `instructions: work` and the keys the pack leaves open (`tools: [Read]` for `starter`, `shield-basic`, `net-closed`). Decision vectors run on the decision function with the compiled snapshot. |
| Scenario flow | Compile the minimal project; compare the resources with the table; run the sample calls and pattern samples. |
| Pass criteria | Resources equal the table field by field; decisions and matches equal the expected values; no error from `validate`. |
| Gate | GATE G0-01, GATE G0-03 |
| Cases | TC-YML-081 to TC-YML-089 |

### TS-YML-13 Five-layer merge, origins, and canonical order

| Field | Value |
| --- | --- |
| ID | TS-YML-13 |
| Title | Five-layer merge, origins, and canonical order |
| Objective | Show that defaults, packs, project, Blueprint, and run arguments merge in the stated order with the stated rules for maps, scalars, and lists, that every value has an origin, and that the output order does not depend on the file system. |
| Feature set and components | YML; iac-merge, iac-model |
| Trace | AC-RBL-3, AC-RBL-7, SC-merge-order, FR-YML-08, FR-YML-16, YF-ENV-17, YF-MRG-01, YF-MRG-02, YF-MRG-03, YF-MRG-04, YF-MRG-05, YF-MRG-06, YF-MRG-07, YF-MRG-09, YF-MRG-11, YF-MRG-13, YF-MRG-14, YF-MRG-17, YF-MRG-18, YF-MRG-20, YF-PCK-08, YF-PCK-09, YF-PCK-11, YF-RUL-12, RS-ENV-12, RS-PARAM-115, RS-PROJECT-04, PLG-5001, B6 |
| Test conditions | TCOND-YML-74: A higher layer overrides a lower layer; layer 4 pack fragments come before the Blueprint document.<br>TCOND-YML-75: Maps merge deeply; scalars override; lists replace, an empty list clears.<br>TCOND-YML-76: A project document of the same kind and name as a pack document merges over it.<br>TCOND-YML-77: The frontend fills no default.<br>TCOND-YML-78: Opaque JSON values are replaced as a whole and `required` arrays are sorted.<br>TCOND-YML-79: A shape mismatch is an error.<br>TCOND-YML-80: Every leaf has an origin with layer, source, and position or key path.<br>TCOND-YML-81: Sets and resources are emitted in canonical order, independent of file order. |
| Coverage items | Layers 2, 3, 4a, 4b, 5 in pairs; worked examples 1, 3, 4, 8 of the merge chapter; list replacement with `[]`; mismatch pairs (map-scalar, map-list, list-scalar); origin kinds (project, blueprint, pack, run, rule) and list-element origins. |
| Technique | Requirements-based testing; decision table testing; metamorphic testing; state transition testing |
| Quality characteristic | Functional suitability; maintainability |
| Level and mode | Unit and integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Test pack tree with `tpa@1` (Blueprint fragment `class: fast`, `tools: [Read]`) and `tpb@1` (fragment `class: deep`, `tools: [Grep]`), both scope `any`. Project FX-CW files unless stated. |
| Scenario flow | Compile the stated project; read the frontend IR and its origin map; compare values and origins. |
| Pass criteria | Values and origins equal the expected lists; repeated compiles with permuted file order are byte-equal. |
| Gate | none |
| Cases | TC-YML-090 to TC-YML-100 |

### TS-YML-14 List operators, protected deny rules, limits, and run arguments

| Field | Value |
| --- | --- |
| ID | TS-YML-14 |
| Title | List operators, protected deny rules, limits, and run arguments |
| Objective | Show that `$append` and `$prepend` follow the formula, that limit violations are never clamped by the frontend, that deny rules accumulate and cannot be removed, and that `--set` run arguments act as the last layer with the stated restrictions. |
| Feature set and components | YML; iac-merge, iac-model |
| Trace | IR-42, ISS-C-07, SC-limits-violation, SC-merge-append-prepend, FR-FEP-03, FR-YML-08, FR-YML-11, YF-ENV-14, YF-FEP-03, YF-MRG-08, YF-MRG-10, YF-MRG-12, YF-MRG-15, YF-MRG-19, YF-TST-07, RS-PROJECT-37, IF-CLI-14, IF-FEP-19, PLG-2006, PLG-3104, PLG-3106, PLG-3107, PLG-3114, PLG-4004, PLG-5101, B5 |
| Test conditions | TCOND-YML-82: `prepend ++ base ++ append` holds for lists, sets, and ordered name lists.<br>TCOND-YML-83: Duplicate rules differ by list type.<br>TCOND-YML-84: An absent base uses the schema default list.<br>TCOND-YML-85: A value above a project limit reaches the IR unchanged.<br>TCOND-YML-86: Project deny rules accumulate; duplicate ids, non-deny rules, and Blueprint limits are rejected.<br>TCOND-YML-87: `--set` targets the right resource, in order, with the stated forms and restrictions.<br>TCOND-YML-88: `selector` never restricts the IR. |
| Coverage items | List types (set, ordered names, ordered objects); operator forms (append, prepend, both, on absent base); limit cases (fence, tools element); deny rule cases (accumulate, same id, allow, Blueprint `limits`, empty replacement, operator form); `--set` forms (unprefixed, prefixed, list, string `on`, `$append`, 7 refused targets, 256 and 257 arguments); codes PLG-3104, PLG-3106, PLG-3107, PLG-3114, PLG-5002, PLG-5101, PLG-2006. |
| Technique | Equivalence partitioning; boundary value analysis; random testing; decision table testing |
| Quality characteristic | Functional suitability; security |
| Level and mode | Unit and integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Project FX-CW; Policies `p1`, `p2`, `p3`, `extra` exist; Shield `mine` exists. |
| Scenario flow | Compile with the stated operators or arguments; compare the IR lists and the diagnostics; run the core `validate` for the limit cases. |
| Pass criteria | Lists equal the formula; limit violations are reported by the core (PLG-5101) and never by the frontend; refused `--set` targets give PLG-3114. |
| Gate | none |
| Cases | TC-YML-101 to TC-YML-109 |

### TS-YML-15 Rules shorthand compiles every `when` value

| Field | Value |
| --- | --- |
| ID | TS-YML-15 |
| Title | Rules shorthand compiles every `when` value |
| Objective | Show that the `rules:` shorthand is checked, resolved to its target Blueprint, and compiled into the Blueprint, Policy, Brief, Check, Shield, and Watch resources of the mapping table, for all seven `when` values, with origins. |
| Feature set and components | YML; iac-rules, iac-merge |
| Trace | SC-rules-shorthand, FR-YML-12, FR-YML-13, FR-YML-16, YF-LDR-17, YF-RUL-01, YF-RUL-02, YF-RUL-03, YF-RUL-04, YF-RUL-05, YF-RUL-06, YF-RUL-07, YF-RUL-08, YF-RUL-09, YF-RUL-10, YF-RUL-11, YF-RUL-12, YF-RUL-13, YF-RUL-14, YF-RUL-15, YF-RUL-17, YF-RUL-18, CHK-6002, PLG-1004, PLG-3104, PLG-3105, PLG-3107, PLG-3108, PLG-3109, PLG-3111, PLG-3114, PLG-4001, PLG-4003, PLG-5003, PLG-5004, PLG-6002, B3, GLO 4.2.26, ADR-059 |
| Test conditions | TCOND-YML-89: The rule keys, the id pattern, the target forms, and the allowed `apply` keys per `when` are enforced.<br>TCOND-YML-90: Each `apply` key compiles to the stated field with the stated operation.<br>TCOND-YML-91: Generated resources have the stated names and contents.<br>TCOND-YML-92: Requirement levels are raised by the maximum.<br>TCOND-YML-93: Rules in a Blueprint file target that Blueprint only.<br>TCOND-YML-94: `on_unavailable` defaults to the core default and is written only when given.<br>TCOND-YML-95: No string expression is accepted.<br>TCOND-YML-96: Values created by a rule carry the rule origin. |
| Coverage items | `when` values: before_assignment, before_turn, on_input, before_tool, after_tool, on_complete, on_period (all seven); apply keys: guardrails.file_access, paths, network, shell, web, egress, enforcement; context.references, context.brief; tools.references; output.required_fields; check.reference; policy.rules; shield.references, shield.input.patterns, shield.output.pii.patterns; budget.reference; watch.alarms; target forms role, blueprint, handle; id lengths 40 and 41; name length 64 and 65. |
| Technique | Requirements-based testing; decision table testing; equivalence partitioning; boundary value analysis |
| Quality characteristic | Functional suitability |
| Level and mode | Integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Project `docs-repo` (Domain `docs`, `use: [starter@1]`) and Blueprint `document-reviewer` (`use: [reviewer@1]`, `handle: reviewer@docs`, `instructions: review`, `class: standard`, `tools: [Read, Grep, link-checker]`, `fence: {fs: read_only, net: off}`, `check: report-format`), Check `report-format` with `schema: {type: object, required: [findings, evidence, unchecked_items]}`, and the file `docs/review-criteria.md`. The tool `link-checker` is a plain name here; only the frontend IR is compared. |
| Scenario flow | Add a rule to `plugness.yaml` or the Blueprint file; compile; compare generated resources, field values, and origins. |
| Pass criteria | Generated resources and fields equal the table; invalid rules give the stated codes. |
| Gate | GATE G0-01 |
| Cases | TC-YML-110 to TC-YML-120 |

### TS-YML-16 Rule conflicts and layer strength

| Field | Value |
| --- | --- |
| ID | TS-YML-16 |
| Title | Rule conflicts and layer strength |
| Objective | Show that two rules, or a rule and an explicit value, that set one target to different values are an error that file order cannot resolve, while equal values, union targets, and lower layers do not conflict. |
| Feature set and components | YML; iac-rules, iac-merge |
| Trace | AC-RBL-5, SC-err-rule-conflict, FR-YML-12, YF-MRG-15, YF-MRG-16, YF-RUL-09, YF-RUL-14, YF-RUL-16, PLG-5003 |
| Test conditions | TCOND-YML-97: Different values for one scalar target from two rules are PLG-5003.<br>TCOND-YML-98: A rule against an explicit Blueprint or project value is PLG-5003; equal values are not.<br>TCOND-YML-99: A rule overrides a pack value; a run argument overrides a rule.<br>TCOND-YML-100: Union, max, prepend, and append targets never conflict.<br>TCOND-YML-101: The result does not depend on the order of rule files. |
| Coverage items | Scalar targets fence.fs, fence.paths, fence.net, fence.shell, web, egress, check, budget, on_unavailable; sources rule-rule, rule-explicit, rule-pack, rule-run; union targets tools, shield, requires; permutations of 3 rule files. |
| Technique | Decision table testing; metamorphic testing; state transition testing |
| Quality characteristic | Functional suitability; reliability |
| Level and mode | Integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Project and Blueprint `coder` as in FX-CW (`use: [code-worker@1]`). |
| Scenario flow | Compile projects with the stated rules; compare diagnostics and values; permute the rule files. |
| Pass criteria | Conflicts give one PLG-5003 per target at the position of the later rule in id order; no conflict gives the stated value. |
| Gate | none |
| Cases | TC-YML-121 to TC-YML-124 |

### TS-YML-17 Brief templates and instances

| Field | Value |
| --- | --- |
| ID | TS-YML-17 |
| Title | Brief templates and instances |
| Objective | Show that the logic-less template grammar is enforced, that rendering follows the stated semantics and fails on missing variables, that template and instance forms are checked, and that the four default variables and their value rules hold. |
| Feature set and components | YML; iac-model, reference renderer |
| Trace | FR-YML-12, FR-YML-16, YF-BRF-01, YF-BRF-02, YF-BRF-03, YF-BRF-04, YF-BRF-05, YF-BRF-06, YF-BRF-07, YF-BRF-08, YF-BRF-09, YF-BRF-10, YF-BRF-11, YF-BRF-12, YF-BRF-13, RS-BRIEF-04, RS-BRIEF-07, RS-BRIEF-08, RS-BRIEF-09, RS-BRIEF-12, RS-BRIEF-13, IF-CLI-14, CHK-6017, PLG-3104, PLG-3105, PLG-3106, PLG-3107, PLG-3114, PLG-4001, PLG-4003, B3 |
| Test conditions | TCOND-YML-102: Only the listed constructs are valid; everything else is a syntax error with the construct and line.<br>TCOND-YML-103: Nesting up to 8 and names up to 64 characters.<br>TCOND-YML-104: Rendering is logic-less, never rescans values, and never substitutes an empty value for a missing one.<br>TCOND-YML-105: Template and instance are told apart; instances are checked against their template.<br>TCOND-YML-106: The four default names are required; their value rules hold.<br>TCOND-YML-107: `HEAD` stays unresolved in the IR.<br>TCOND-YML-108: Template errors have the position of the offending character.<br>TCOND-YML-109: A run-time Brief file is checked by the core with the same rules. |
| Coverage items | Constructs: var, if, each, this, escape, standalone line; rejected constructs (11); depth 8 and 9; name 64 and 65; value types string, integer, boolean, list; base_commit forms HEAD, none, 40 hex, 64 hex, 41 hex, 3 chars; task_id lengths 64 and 65; codes PLG-3105, PLG-3106, PLG-3107, PLG-3114, PLG-4001, PLG-4003. |
| Technique | Syntax testing; boundary value analysis; equivalence partitioning; decision table testing |
| Quality characteristic | Functional suitability; security |
| Level and mode | Unit and integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | The reference renderer and the vectors `conformance/brief/render/*` (at least 40). Template Brief `review-task` with `required: [base_commit, done_criteria, goal, task_id]` and the template of the specification example. |
| Scenario flow | Compile Brief documents; render templates with value sets; compare diagnostics and output text byte for byte. |
| Pass criteria | Output text equals the expected text; errors have the stated code and position. |
| Gate | none |
| Cases | TC-YML-125 to TC-YML-132 |

### TS-YML-18 Tools: init presets, fmt, and migrate

| Field | Value |
| --- | --- |
| ID | TS-YML-18 |
| Title | Tools: init presets, fmt, and migrate |
| Objective | Show that `init` returns the seven presets within the line budget and that they compile warning-free, that `fmt` writes the canonical form without losing comments or meaning, and that `migrate` plans first, never writes, and never changes meaning. |
| Feature set and components | YML; iac-tools; core CLI init, fmt, migrate |
| Trace | SC-minimal-project, FR-YML-14, FR-YML-15, YF-PCK-15, YF-SYN-13, YF-TLS-01, YF-TLS-02, YF-TLS-03, YF-TLS-04, YF-TLS-05, YF-TLS-06, YF-TLS-07, YF-TLS-08, YF-TLS-09, YF-TLS-10, YF-TLS-11, YF-TST-07, IF-CLI-13, IF-CLI-19, IF-CLI-21, IF-FEP-21, IF-FEP-22, IF-FEP-23, IF-FEP-29, PLG-2005, PLG-3102 |
| Test conditions | TCOND-YML-110: Seven presets exist; an unknown preset is refused with the list.<br>TCOND-YML-111: Each preset has the stated files, at most 20 lines (50 for multi-agent), and compiles without a diagnostic.<br>TCOND-YML-112: The project name is derived from the root directory name.<br>TCOND-YML-113: `fmt` orders keys, sets style, quotes only when needed, keeps comments, is idempotent and meaning-preserving.<br>TCOND-YML-114: `fmt` refuses unparsable files and writes nothing itself.<br>TCOND-YML-115: `migrate` returns a plan only; unknown targets are refused; meaning is preserved; a chain of steps is applied in order. |
| Coverage items | Presets (7) x files and lines; names from root `My App 2026!`, `!!!`, 70-character name; key order for Project and Blueprint; quoting classes (`"true"`, `"123"`, `"null"`, `"a: b"`, plain); `changed` true/false; migration chain a to c; codes PLG-2005, PLG-3102; errors unknown_preset, unknown_target. |
| Technique | Equivalence partitioning; boundary value analysis; metamorphic testing; scenario testing |
| Quality characteristic | Usability; maintainability; functional suitability |
| Level and mode | System; all |
| Priority | P2 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Empty directories for `init`; FX-CW-like projects for `fmt`; a test build with a synthetic migration registry `v-a -> v-b -> v-c`. |
| Scenario flow | Call the FEP methods or the core commands; write returned files through the core; compile; compare the contents, line counts, and diagnostics. |
| Pass criteria | Contents and counts equal the expected values; compiled presets have no diagnostic; `fmt` is idempotent. |
| Gate | none |
| Cases | TC-YML-133 to TC-YML-141 |

### TS-YML-19 Schema export and explain

| Field | Value |
| --- | --- |
| ID | TS-YML-19 |
| Title | Schema export and explain |
| Objective | Show that the editor schemas are composed from the core schemas with the surface additions, are deterministic, and keep their annotations, and that `explain` covers every code the frontend can emit and no other. |
| Feature set and components | YML; iac-tools; core CLI schema, explain |
| Trace | FR-YML-14, FR-YML-17, YF-FEP-13, YF-TLS-12, YF-TLS-13, YF-TLS-14, YF-TLS-15, YF-TLS-16, YF-TST-04, RS-LIVE-01, IF-CLI-18, IF-CLI-20, IF-FEP-16, IF-FEP-20, IF-FEP-24, PLG-1001, PLG-1002, PLG-1003, PLG-1004, PLG-1005, PLG-1006, PLG-1007, PLG-1101, PLG-1102, PLG-1103, PLG-1201, PLG-1301, PLG-1401, PLG-2001, PLG-2002, PLG-2003, PLG-2004, PLG-2005, PLG-2006, PLG-2007, PLG-2008, PLG-3101, PLG-3102, PLG-3103, PLG-3104, PLG-3105, PLG-3106, PLG-3107, PLG-3108, PLG-3109, PLG-3111, PLG-3114, PLG-3115, PLG-4001, PLG-4002, PLG-4003, PLG-4004, PLG-5001, PLG-5002, PLG-5003, PLG-5004, GLO 4.2.26 |
| Test conditions | TCOND-YML-116: 17 schema files are returned with the surface additions of the specification.<br>TCOND-YML-117: Strictness stays: no unknown key is accepted by the composed schema.<br>TCOND-YML-118: Annotations are kept; output bytes are stable.<br>TCOND-YML-119: `explain` returns cause, resolution, and example for the 41 codes, and refuses others.<br>TCOND-YML-120: The code catalog equals the set of codes the corpus emits.<br>TCOND-YML-121: Core codes are explained by the core, frontend codes by the frontend. |
| Coverage items | 15 kind files + `resource.schema.json` + `pack-meta.schema.json`; surface additions (use, include, rules, $append/$prepend, UsdAmount number, Domain string, file://, multi-key match, glob string); 41 codes; unknown code classes (core code, nonexistent code). |
| Technique | Requirements-based testing; equivalence partitioning; metamorphic testing |
| Quality characteristic | Usability; maintainability |
| Level and mode | System; all |
| Priority | P2 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Frontend build with the embedded core schema asset. |
| Scenario flow | Call `schema` and `explain`; validate sample documents against the composed schemas; compare bytes of two runs. |
| Pass criteria | Sample documents validate or fail as stated; bytes are equal; explain fields are non-empty. |
| Gate | none |
| Cases | TC-YML-142 to TC-YML-146 |

### TS-YML-20 Diagnostics: record, position, order, and origin

| Field | Value |
| --- | --- |
| ID | TS-YML-20 |
| Title | Diagnostics: record, position, order, and origin |
| Objective | Show that every diagnostic has the full record, the right position and message, a stable order, no secret text, an origin, and that errors stop the pipeline at the right step while warnings do not. |
| Feature set and components | YML; iac-model |
| Trace | AC-RBL-1, AC-RBL-3, EI-4, NFR-SEC-04, FR-YML-09, FR-YML-16, FR-YML-17, YF-DGN-01, YF-DGN-02, YF-DGN-03, YF-DGN-04, YF-DGN-06, YF-DGN-07, YF-DGN-08, YF-DGN-09, YF-DGN-10, YF-FEP-13, IF-FEP-16, CHK-6005, PLG-1001, PLG-1201, PLG-2001, PLG-2005, PLG-3102, PLG-3104, PLG-3105, PLG-3106, PLG-3107, PLG-3114, PLG-4001, PLG-4002, PLG-5001, PLG-5003, PLG-5004 |
| Test conditions | TCOND-YML-122: The record has all members and a fixed `frontend` and `more`.<br>TCOND-YML-123: Positions follow the position table for each situation.<br>TCOND-YML-124: Messages use the catalog templates; long values are cut.<br>TCOND-YML-125: Secret-shaped values are redacted.<br>TCOND-YML-126: The list is sorted and stable; all errors of the failing step are reported; warnings do not stop.<br>TCOND-YML-127: Two-place messages name both places.<br>TCOND-YML-128: `resource`, `keyPath`, and `origin` are set where a resource value is concerned. |
| Coverage items | Situations of the position table (10 rows); steps C1 to C5 codes; sort keys; redaction forms (AWS key form, GitHub token form); long value 80 and 81 characters; warnings PLG-1201, PLG-5004, PLG-3102. |
| Technique | Requirements-based testing; equivalence partitioning; decision table testing; metamorphic testing |
| Quality characteristic | Usability; security |
| Level and mode | Integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Projects built for each row; `plugness validate --json` returns the diagnostics array. |
| Scenario flow | Compile the faulty projects; compare the diagnostic objects member by member. |
| Pass criteria | Members, positions, texts, and orders equal the expected values. |
| Gate | none |
| Cases | TC-YML-147 to TC-YML-154 |

### TS-YML-21 Golden image: freeze, verify, run, and diff

| Field | Value |
| --- | --- |
| ID | TS-YML-21 |
| Title | Golden image: freeze, verify, run, and diff |
| Objective | Show that a golden image is frozen, content-addressed, and self-contained, that verification reports drift of sources and packs, that a run from the image reads no source file, that the image id enters the Run Fingerprint, and that the frontend supplies a complete, environment-independent, reproducible compile. |
| Feature set and components | YML; golden image (core), iac-loader, iac-packs |
| Trace | AC-RBL-3, NFR-PORT-01, SC-golden-image, FR-GLD-01, FR-GLD-02, FR-GLD-03, FR-GLD-04, FR-GLD-05, YF-GLD-01, YF-GLD-02, YF-GLD-03, YF-GLD-04, YF-GLD-05, YF-LDR-06, YF-LDR-19, YF-PCK-12, IF-CLI-23, IF-CLI-24, IF-CLI-25, PLG-8201, PLG-8202, B6, B8, GLO 4.2.16, GLO 4.2.19 |
| Test conditions | TCOND-YML-129: `freeze` writes `.plugness/golden/<id>.json` with IR, pack lock, frontend lock, manifest version, and the content of every pack used.<br>TCOND-YML-130: An unchanged project freezes to the same id and verifies as equal.<br>TCOND-YML-131: A changed source or pack content is drift (exit 10, PLG-8201); a missing pack content is PLG-8202.<br>TCOND-YML-132: `run --golden` reads no source file.<br>TCOND-YML-133: The golden id is a field of the Run Fingerprint.<br>TCOND-YML-134: The frontend lists every influencing file in `inputs` and never reads state, golden, generated, live, schema, or ejected folders.<br>TCOND-YML-135: The IR does not depend on path, user, host, time, operating system, or locale.<br>TCOND-YML-136: `diff` shows IR-level differences and exits 0. |
| Coverage items | Image members (5); freeze x 2 (same id); verify equal, source drift, pack drift, after revert; run with sources deleted; missing pack entry; fingerprint with and without golden; six ignored folders; two directories x two operating systems x two locales; diff of two images; codes PLG-8201, PLG-8202; exit codes 0, 10, 1, 3. |
| Technique | Scenario testing; state transition testing; equivalence partitioning; metamorphic testing |
| Quality characteristic | Reliability; security; portability |
| Level and mode | System; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Project FX-CW plus `docs/a.md` referenced as `instructions: file://docs/a.md` in `coder.yaml`; `plugness pack lock` has run; fake Claude host from the verification annex; `frontends.lock` present. |
| Scenario flow | Follow the scenario SC-golden-image: freeze; verify; edit a source and verify; delete sources and run from the image; damage the image; check the Run Fingerprint. |
| Pass criteria | The ids, exit codes, and codes of every step equal the expected values, and the file-access trace of the run shows no source read. |
| Gate | none |
| Cases | TC-YML-155 to TC-YML-163 |

### TS-YML-22 Export to YAML files and conversion

| Field | Value |
| --- | --- |
| ID | TS-YML-22 |
| Title | Export to YAML files and conversion |
| Objective | Show that `export` renders any valid IR as an expanded YAML project in the stated layout and form, with origin comments and safe quoting, that compiling the result gives the same `resources`, and that the output is deterministic and canonical. |
| Feature set and components | YML; iac-tools (export); core convert |
| Trace | NFR-PORT-01, SC-roundtrip-onto-to-yaml, SC-roundtrip-yaml-to-onto, FR-CNV-01, FR-CNV-02, FR-CNV-03, YF-CNV-01, YF-CNV-02, YF-CNV-03, YF-CNV-04, YF-CNV-05, YF-CNV-06, YF-CNV-07, YF-CNV-08, YF-CNV-09, YF-CNV-10, YF-FEP-09, YF-TST-09, RS-TYPE-07, RS-TYPE-24, IF-CLI-26, IF-FEP-28, PLG-3104, B13, B6, GLO 4.2.25, ADR-072 |
| Test conditions | TCOND-YML-137: Layout: one resource per file, sorted paths, only three roots.<br>TCOND-YML-138: Form: modeline, envelope, full spec, no surface constructs.<br>TCOND-YML-139: Origin comments follow the comment table for every layer.<br>TCOND-YML-140: Special strings are quoted or blocked so that they read back unchanged.<br>TCOND-YML-141: The result recompiles to the same snapshot ID, checked by the method itself.<br>TCOND-YML-142: The output is deterministic and in the canonical `fmt` form.<br>TCOND-YML-143: An IR from the ontology frontend is accepted.<br>TCOND-YML-144: Invalid IR is refused; no pack, shorthand, or `$append` is restored. |
| Coverage items | 15 kinds; paths (Extension, reserved name `nul`); origin layers (pack, project, blueprint, run, default, inferred, other, none); quoted values (`on`, `off`, UsdAmount, Duration, `file://` text); roundtrip mismatch injection; codes -32602 invalid_ir, -32004 export_roundtrip_mismatch; exit codes of convert (0, 1, 3). |
| Technique | Requirements-based testing; equivalence partitioning; metamorphic testing; fault injection |
| Quality characteristic | Portability; maintainability; functional suitability |
| Level and mode | System; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | IR of FX-CW compiled by the YAML frontend (with origins); the conformance IRs of `SC-all-kinds`; an IR of `SC-class-level-rules` compiled by the ontology frontend. |
| Scenario flow | Call `export` with the IR; inspect the files; compile the files; compare snapshot IDs; run `plugness convert`. |
| Pass criteria | Files and comments equal the expected texts; snapshot IDs are equal; the self-check detects an injected defect. |
| Gate | none |
| Cases | TC-YML-164 to TC-YML-173 |

### TS-YML-23 Frontend protocol, purity, and determinism

| Field | Value |
| --- | --- |
| ID | TS-YML-23 |
| Title | Frontend protocol, purity, and determinism |
| Objective | Show that the YAML frontend is a well-behaved protocol server (handshake, detect, compile, other methods), reports problems as diagnostics, uses no network, process, file write, or extra environment, keeps no state, is a pure function of its inputs, survives a panic, and meets the time limits. |
| Feature set and components | YML; plugness-frontend-yaml; core frontend protocol |
| Trace | NFR-PERF-04, NFR-SEC-03, FR-CNV-02, FR-YML-02, FR-YML-07, FR-YML-17, YF-ENV-20, YF-FEP-01, YF-FEP-02, YF-FEP-03, YF-FEP-04, YF-FEP-05, YF-FEP-07, YF-FEP-08, YF-FEP-09, YF-FEP-10, YF-FEP-11, YF-FEP-12, YF-FEP-14, YF-LDR-19, YF-SYN-15, YF-TST-08, YF-TST-11, IF-FEP-01, IF-FEP-02, IF-FEP-03, IF-FEP-05, IF-FEP-08, IF-FEP-09, IF-FEP-11, IF-FEP-13, IF-FEP-14, IF-FEP-17, IF-FEP-19, IF-FEP-29, IF-FEP-30, PLG-8101, B6, ADR-072 |
| Test conditions | TCOND-YML-145: `handshake` truthfully lists the capabilities; a method before `handshake` is refused.<br>TCOND-YML-146: `compile` params and result have the stated shape; errors are diagnostics.<br>TCOND-YML-147: Protocol faults use JSON-RPC errors; the process continues.<br>TCOND-YML-148: Standard output carries only responses; the process exits 0 within 5 s after end of input.<br>TCOND-YML-149: No network, no process, no write, only allowed reads and environment variables.<br>TCOND-YML-150: Results are reproducible: equal `resources` on repeated and cross-platform runs.<br>TCOND-YML-151: No state is kept between compiles.<br>TCOND-YML-152: A panic gives `frontend_failure` and the next request works.<br>TCOND-YML-153: Compile at 90 percent of the limits is fast. |
| Coverage items | Methods handshake, detect, compile; error codes -32700, -32600, -32601, -32602, -32001, -32004; sources of nondeterminism (map order, threads, time, locale, TZ, file order); 200 generated projects x 2 OS; time targets 10 s and 30 s. |
| Technique | Scenario testing; requirements-based testing; fault injection; metamorphic testing; random testing |
| Quality characteristic | Reliability; compatibility; performance efficiency; security |
| Level and mode | System; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | The frontend binary started by the harness with an allow-listed environment and project root as working directory. |
| Scenario flow | Send JSON-RPC lines on standard input and read standard output and standard error; observe the file-access and process trace. |
| Pass criteria | Responses equal the expected shapes and errors; traces show only allowed actions; reproducibility runs show no difference. |
| Gate | none |
| Cases | TC-YML-174 to TC-YML-183 |

### TS-YML-24 Test obligations of the YAML frontend repository

| Field | Value |
| --- | --- |
| ID | TS-YML-24 |
| Title | Test obligations of the YAML frontend repository |
| Objective | Show that the repository carries the tests, corpora, fuzz targets, property tests, platform runs, security tests, and measurements that the specification demands, so that every frontend requirement has an executable check. |
| Feature set and components | YML; plugness-iac repository, CI |
| Trace | NFR-MNT-05, NFR-PERF-07, NFR-PORT-01, NFR-SEC-03, FR-CNV-02, FR-YML-14, FR-YML-17, FR-YML-19, YF-CNV-07, YF-LDR-09, YF-LDR-10, YF-LDR-11, YF-LDR-12, YF-MRG-08, YF-MRG-17, YF-PCK-04, YF-PCK-19, YF-SYN-03, YF-SYN-09, YF-SYN-17, YF-TLS-03, YF-TLS-06, YF-TST-01, YF-TST-02, YF-TST-03, YF-TST-04, YF-TST-05, YF-TST-07, YF-TST-08, YF-TST-10, YF-TST-11, YF-TST-12, YF-TST-13, PLG-1002, PLG-1005, PLG-1006, PLG-1007, PLG-2002, PLG-2005, PLG-2006 |
| Test conditions | TCOND-YML-154: Every YF requirement has a test mapped in the trace file.<br>TCOND-YML-155: The shared and denial scenarios exist and compile to the expected IR or codes.<br>TCOND-YML-156: The invalid corpus covers every code of the catalog; the syntax corpus is large enough.<br>TCOND-YML-157: Property tests run with 1000 cases each.<br>TCOND-YML-158: CI runs on Linux and Windows and compares hashes.<br>TCOND-YML-159: The security test list gives the stated code and no crash.<br>TCOND-YML-160: Listings in the specification compile to the stated result.<br>TCOND-YML-161: Coverage and performance records exist. |
| Coverage items | Trace file entries (one per YF ID); 13 shared scenarios; 3 denial scenarios; corpus counts (3 per listed code, 150/150 syntax); 8 properties; 17 security inputs; 7 crates; benchmark outputs. |
| Technique | Requirements-based testing; scenario testing; random testing |
| Quality characteristic | Maintainability; reliability; security |
| Level and mode | System (CI); all |
| Priority | P2 |
| Environment | ENV-1, ENV-2, ENV-5 |
| Preconditions | Repository `plugness-iac` at the release commit; CI runners on Linux x64 and Windows x64; reference machine for measurements. |
| Scenario flow | Run the CI scripts and inspect the artifacts they produce. |
| Pass criteria | Every check passes; artifacts exist; counts meet the minimum. |
| Gate | none |
| Cases | TC-YML-184 to TC-YML-191 |

### TS-YML-25 Reconciled field names, conditional fields, constraint codes and frontend failures

| Field | Value |
| --- | --- |
| ID | TS-YML-25 |
| Title | Reconciled field names, conditional fields, constraint codes and frontend failures |
| Objective | Show that the YAML frontend follows the decisions of Annex G for conditional fields (`notify_target`, OTLP endpoint), Watch alarm members and operators, current field names, the error code of a failure inside the frontend, and the code of each kind of generic constraint violation of Annex B Section 7.7 (repeated unique id, repeated set element, self reference of a delegate entry, glob grammar, cross-field rule). |
| Feature set and components | YML; schema check (stage 3), frontend protocol |
| Trace | FR-YML-02, FR-YML-07, YF-ENV-02, YF-ENV-09, YF-ENV-11, YF-ENV-12, YF-FEP-04, YF-FEP-11, YF-FEP-14, IF-FEP-13, RS-ENV-13, RS-PROJECT-40, RS-WATCH-02, RS-TYPE-12, RS-BLUEPRINT-19, RS-SHIELD-12, RS-PROJECT-52, IR-57, IR-58, IR-59, IR-60, IR-61, IR-62, IR-63, PLG-3104, PLG-3107, PLG-3110, PLG-3111, PLG-3114, PLG-3115, ADR-051, ADR-058, ADR-059, ADR-062, ADR-065, ADR-072, ADR-075, ADR-082 |
| Test conditions | TCOND-YML-162 Conditional `notify_target` and OTLP endpoint.<br>TCOND-YML-163 Alarm members and operators.<br>TCOND-YML-164 Superseded and current names.<br>TCOND-YML-165 `-32004` for an unreadable asset or executable.<br>TCOND-YML-166 Repeated id in a list of unique ids: PLG-3107 at the later element.<br>TCOND-YML-167 Repeated set element PLG-3110; self reference PLG-3107.<br>TCOND-YML-168 Glob grammar: PLG-3107.<br>TCOND-YML-169 Cross-field rules: PLG-3115. |
| Coverage items | Notify values stdout, file, webhook with and without target; seven operators; five removed alarm members; ten superseded keys; four lists of unique ids; set duplicates in `delegate` and `domains`; twelve glob forms; four cross-field rules with two boundary values; OTLP endpoint absent, malformed, and valid. |
| Technique | Decision table testing; error guessing; fault injection |
| Quality characteristic | Functional correctness; reliability |
| Level and mode | Unit and integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | The YAML frontend binary; the Test data of the cases. |
| Scenario flow | Compile each variant and compare diagnostics with the expected codes; inject the asset fault and read the reply. |
| Pass criteria | The stated code and position appear; no superseded name is accepted. |
| Gate | none |
| Cases | TC-YML-192 to TC-YML-199 |

## Coverage summary

| Requirement family | Scenarios |
| --- | --- |
| Beliefs | TS-YML-01, TS-YML-04, TS-YML-05, TS-YML-06, TS-YML-07, TS-YML-10, TS-YML-11, TS-YML-12, TS-YML-13, TS-YML-14, TS-YML-15, TS-YML-17, TS-YML-21, TS-YML-22, TS-YML-23 |
| CHK | TS-YML-09, TS-YML-12, TS-YML-15, TS-YML-17, TS-YML-20 |
| FR-CNV | TS-YML-22, TS-YML-23, TS-YML-24 |
| FR-FEP | TS-YML-05, TS-YML-14 |
| FR-GLD | TS-YML-21 |
| FR-YML | TS-YML-01, TS-YML-02, TS-YML-03, TS-YML-04, TS-YML-05, TS-YML-06, TS-YML-07, TS-YML-08, TS-YML-09, TS-YML-10, TS-YML-11, TS-YML-12, TS-YML-13, TS-YML-14, TS-YML-15, TS-YML-16, TS-YML-17, TS-YML-18, TS-YML-19, TS-YML-20, TS-YML-23, TS-YML-24 |
| Glossary | TS-YML-15, TS-YML-19, TS-YML-21, TS-YML-22 |
| IF-CLI | TS-YML-11, TS-YML-14, TS-YML-17, TS-YML-18, TS-YML-19, TS-YML-21, TS-YML-22 |
| IF-FEP | TS-YML-05, TS-YML-11, TS-YML-14, TS-YML-18, TS-YML-19, TS-YML-20, TS-YML-22, TS-YML-23 |
| PLG-1xxx | TS-YML-03, TS-YML-05, TS-YML-06, TS-YML-07, TS-YML-10, TS-YML-11, TS-YML-15, TS-YML-19, TS-YML-20, TS-YML-24 |
| PLG-2xxx | TS-YML-01, TS-YML-02, TS-YML-03, TS-YML-04, TS-YML-05, TS-YML-07, TS-YML-10, TS-YML-14, TS-YML-18, TS-YML-19, TS-YML-20, TS-YML-24 |
| PLG-3xxx | TS-YML-02, TS-YML-07, TS-YML-08, TS-YML-09, TS-YML-10, TS-YML-11, TS-YML-14, TS-YML-15, TS-YML-17, TS-YML-18, TS-YML-19, TS-YML-20, TS-YML-22 |
| PLG-4xxx | TS-YML-08, TS-YML-09, TS-YML-14, TS-YML-15, TS-YML-17, TS-YML-19, TS-YML-20 |
| PLG-5xxx | TS-YML-09, TS-YML-13, TS-YML-14, TS-YML-15, TS-YML-16, TS-YML-19, TS-YML-20 |
| PLG-6xxx | TS-YML-15 |
| PLG-8xxx | TS-YML-21, TS-YML-23 |
| RS-BRIEF | TS-YML-17 |
| RS-ENV | TS-YML-08, TS-YML-13 |
| RS-LIVE | TS-YML-19 |
| RS-PACK | TS-YML-11, TS-YML-12 |
| RS-PARAM | TS-YML-13 |
| RS-POLICY | TS-YML-09 |
| RS-PROJECT | TS-YML-13, TS-YML-14 |
| RS-TYPE | TS-YML-02, TS-YML-06, TS-YML-07, TS-YML-09, TS-YML-22 |
| YF-BRF | TS-YML-17 |
| YF-CNV | TS-YML-22, TS-YML-24 |
| YF-DGN | TS-YML-02, TS-YML-03, TS-YML-11, TS-YML-20 |
| YF-ENV | TS-YML-08, TS-YML-09, TS-YML-10, TS-YML-13, TS-YML-14, TS-YML-23 |
| YF-FEP | TS-YML-03, TS-YML-09, TS-YML-14, TS-YML-19, TS-YML-20, TS-YML-22, TS-YML-23 |
| YF-GLD | TS-YML-21 |
| YF-LDR | TS-YML-03, TS-YML-05, TS-YML-06, TS-YML-07, TS-YML-10, TS-YML-15, TS-YML-21, TS-YML-23, TS-YML-24 |
| YF-MRG | TS-YML-03, TS-YML-10, TS-YML-13, TS-YML-14, TS-YML-16, TS-YML-24 |
| YF-PCK | TS-YML-10, TS-YML-11, TS-YML-12, TS-YML-13, TS-YML-18, TS-YML-21, TS-YML-24 |
| YF-RUL | TS-YML-13, TS-YML-15, TS-YML-16 |
| YF-SYN | TS-YML-01, TS-YML-02, TS-YML-03, TS-YML-04, TS-YML-18, TS-YML-23, TS-YML-24 |
| YF-TLS | TS-YML-18, TS-YML-19, TS-YML-24 |
| YF-TST | TS-YML-04, TS-YML-06, TS-YML-11, TS-YML-14, TS-YML-18, TS-YML-19, TS-YML-22, TS-YML-23, TS-YML-24 |
| IR-57 to IR-63 (Annex B Section 7.7, generic constraint codes) | TS-YML-08, TS-YML-14, TS-YML-25 |
| ADR (reconciliation decisions): ADR-050, ADR-051, ADR-058, ADR-059, ADR-062, ADR-065, ADR-072, ADR-075, ADR-082 | TS-YML-09, TS-YML-15, TS-YML-22, TS-YML-23, TS-YML-25 |
