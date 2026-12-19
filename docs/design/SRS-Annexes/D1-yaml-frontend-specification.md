# Annex D1: YAML Frontend Specification

| Item | Value |
| --- | --- |
| Document ID | PLG-SRS-001 Annex D1 |
| Parent | `docs/design/SRS.md` Section 3.2.3 (FR-YML-01..19), Section 3.2.5 (FR-GLD-01..05, FR-CNV-01..05, the frontend part), Section 3.2.2 (FR-FEP-01..12, the frontend part); Annex B (`RS-*`, `IR-*`, `CHK-*`, error catalog); Annex C Sections 2 (FEP) and 4 (CLI) |
| Repository | Y = `plugness-iac` (crates `iac-syntax`, `iac-loader`, `iac-model`, `iac-packs`, `iac-merge`, `iac-rules`, `iac-tools`, binary `plugness-frontend-yaml`) |
| Version | 1.0 (baseline; packs equal Annex B Section 3.16; every item dispositioned) |
| Date | 2026-11-05 |
| Status | Complete. Every open item is dispositioned (ADR-031, ADR-044); see Section 14. |
| Conventions | `00-conventions.md` (PLG-SRS-001). Requirement IDs: `YF-<AREA>-<nn>`. |

Annex D1 specifies the YAML frontend (`plugness-frontend-yaml`) at the level an implementer needs: accepted syntax, loading, envelope and surface schema, packs and their full content, the five-layer merge, the `rules:` shorthand, Brief templates, tools (`fmt`, `init`, `migrate`, `schema`, `explain`), diagnostics, golden-image support, export, protocol conformance, and tests. It does not repeat the field tables of Annex B. Every IR field name, code, and constraint used here is the one of Annex B; if this annex and Annex B differ, Annex B governs and the difference is an issue in Section 14.

## 0 Reading Guide

### 0.1 Notation

- `Src:` cites the design baseline (`Baseline`, Annex G), an acceptance criterion (`AC-RBL-2`), a decision (`X-07`), or a main-SRS requirement. Everything the sources do not state is tagged **PROPOSED** with a one-sentence rationale in the row. The tag marks text written beyond the original baseline; it is accepted by ADR-031 and kept as a provenance mark; it does not mean pending. Numeric `[PD-D1-*]` tags are provisional defaults (ADR-028).
- Requirement tables have the columns: ID, Requirement, Parameters and defaults, Failure behavior (`PLG-nnnn` from Annex B Section 7.6, or the stated outcome), Verification (method code, then `Given ... When ... Then ...`), Source or PROPOSED, Parent, Priority (`M` must, `S` should, `C` could), Milestone.
- A "Parent" is an `FR-YML-*`, `FR-CNV-*`, `FR-GLD-*`, `FR-FEP-*`, `NFR-*` requirement of `docs/design/SRS.md`, or an `RS-*`, `IR-*`, `CHK-*` requirement of Annex B.
- Examples are labeled "Example (non-normative)". Tables and `shall` sentences are normative.
- Host facts (tool names, model names, effort names) are `[UNVERIFIED:G0-nn]` as in `docs/design/SRS.md` Appendix B.2. This annex states no external product behavior as fact.
- "Frontend" means `plugness-frontend-yaml`. "Core" means repository P. "Layer" means one of the five merge layers (Section 5).

### 0.2 Pipeline of one `compile`

The frontend runs these steps for one `compile` request. The steps run in the order listed. A step that produces an error stops the pipeline after it has reported all errors of that step (Annex B IR-53), except where a requirement says otherwise.

| Step | Name | Crate | Annex B stage | Codes | Section |
| --- | --- | --- | --- | --- | --- |
| C1 | Locate and read files | `iac-loader` | 1 Load | PLG-1xxx | 2 |
| C2 | Parse YAML | `iac-syntax` | 2 Parse | PLG-2xxx | 1 |
| C3 | Envelope and surface schema | `iac-model` | 3 Schema | PLG-3xxx | 3 |
| C4 | Pack resolution | `iac-packs` | 1 / 4 | PLG-11xx, PLG-12xx | 4 |
| C5 | Name references (as written in each document) | `iac-model` | 4 Reference | PLG-4xxx | 3 (YF-ENV-19) |
| C6 | Five-layer merge, `rules:` expansion, `--set` | `iac-merge`, `iac-rules` | 5 Merge | PLG-5xxx | 5, 6 |
| C7 | Assembly: file inlining, set ordering, origin map, `inputs`, `frontend` | `iac-model` | (IR) | PLG-2006 | 5.2 (M8), 11 |

The core revalidates the result (Annex B stages 3', 5', 6, 7, 8). The frontend never emits `PLG-6xxx` to `PLG-9xxx` (Annex C IF-FEP-16).

### 0.3 Parameter catalog of the frontend

All names are constants of the frontend build. They are not configurable by the project (a project cannot raise its own parser limits). All numbers are PROPOSED (accepted by ADR-031 as provisional defaults, ADR-028) unless a source is given; the numeric tags are listed in Section 14.4.

| Parameter | Default | Used by | Basis |
| --- | --- | --- | --- |
| `yf.max_file_bytes` | 1048576 | YF-SYN-11, YF-LDR-16 | FR-YML-01 requires a limit; value PROPOSED |
| `yf.max_project_bytes` | 16777216 | YF-LDR-16 | PROPOSED (twice the IR limit of 8 MiB) |
| `yf.max_files` | 1024 | YF-LDR-16 | PROPOSED (`inputs` allows 4096 entries, IR-03) |
| `yf.max_documents_per_file` | 256 | YF-SYN-11 | PROPOSED |
| `yf.max_depth` | 24 | YF-SYN-11 | PROPOSED; the IR allows nesting 32 (IR-12) and the envelope adds 4 levels in the IR |
| `yf.max_nodes` | 100000 | YF-SYN-11 | PROPOSED |
| `yf.max_scalar_bytes` | 65536 | YF-SYN-11 | PROPOSED; equals the `instructions` limit (RS-BLUEPRINT-04) |
| `yf.max_key_bytes` | 256 | YF-SYN-08 | PROPOSED |
| `yf.max_collection_items` | 8192 | YF-SYN-11 | PROPOSED |
| `yf.max_include_entries` | 1024 | YF-LDR-05 | PROPOSED |
| `yf.parse_fuel` | 64 x input bytes + 10000 steps | YF-SYN-14 | PROPOSED |
| `yf.max_link_hops` | 40 | YF-LDR-10 | PROPOSED |
| `yf.max_pack_depth` | 8 | YF-PCK-10 | PROPOSED |
| `yf.max_template_depth` | 8 | YF-BRF-02 | Annex A2 DR-BRF-05 |
| `yf.max_diagnostics` | 1000 | YF-DGN-05 | PROPOSED |
| `yf.max_ir_bytes` | 8388608 | YF-FEP-06 | Annex B IR-12 |
| `yf.set.max_args` | 256 | YF-MRG-15 | PROPOSED |
| `yf.dym.max_distance` | `min(3, max(1, floor(len/3)))` | YF-ENV-10 | PROPOSED |
| `yf.fuzz.input_timeout` | 5 s | YF-TST-06 | PROPOSED |

---

## 1 Syntax and Parser (SYN)

Purpose. Read YAML as data only, with positions, limits, and strict rejection of constructs that create size bombs or reading ambiguity. Crate `iac-syntax`. Milestone M1. Parents: FR-YML-01, FR-YML-02, AC-RBL-2, AC-RBL-8, X-07, ADR-009, NFR-SEC-03.

Implementation note (PROPOSED). The sources do not fix the parser (G0-14, `[UNVERIFIED:G0-14]`). The reference implementation is a hand-written parser for the subset below, because the subset is small and the rejections (aliases, tags, merge keys, duplicates) and the position tracking are token-level. A third-party event parser plus a pre-scan is allowed if it passes every requirement of this section and the corpus of Section 12.

### 1.1 Requirements

| ID | Requirement | Parameters / Defaults | Failure behavior | Verification | Src / PROPOSED | Parent | Pri | MS |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| YF-SYN-01 | The parser shall accept only well-formed UTF-8, shall strip one leading byte order mark, and shall reject NUL and every control character other than TAB, LF, and CR. | BOM `EF BB BF` stripped. Offset reported in bytes. | PLG-2007 `invalid UTF-8 at byte {offset}` (also for a forbidden control character). Parsing of that file stops. | U: Given bytes `61 3A 20 FF` When parsed Then PLG-2007 at offset 3. U: Given a file with NUL Then PLG-2007. | PROPOSED: UTF-16 and Latin-1 inputs are a frequent Windows editor default; rejecting them is fail-closed. | FR-YML-01 | M | M1 |
| YF-SYN-02 | The parser shall read the YAML 1.2 core schema as data only and shall accept the directive `%YAML 1.2`. | Other `%YAML` versions rejected. A `%TAG` directive is rejected as a tag (YF-SYN-05). | PLG-2005 `syntax error: unsupported YAML version {v}`. | U: Given `%YAML 1.1` Then PLG-2005. | FR-YML-01 | FR-YML-01 | M | M1 |
| YF-SYN-03 | The parser shall accept exactly these constructs: block mappings, block sequences, flow mappings and flow sequences, plain, single-quoted, and double-quoted scalars, literal (vertical-bar indicator) and folded (`>`) block scalars with chomping (`-`, `+`) and explicit indentation indicators, comments, document markers `---` and `...`, and multiple documents per stream. | Double-quoted escapes: `\0` is rejected; `\a \b \t \n \v \f \r \e \  \" \/ \\ \N \_ \L \P \xNN \uNNNN \UNNNNNNNN` accepted. A `\u` or `\U` escape that encodes a surrogate or a code point above U+10FFFF is rejected. | PLG-2005 `syntax error: {detail}` where detail names the unsupported construct (for example `complex mapping key`, `invalid escape`). | U: one accepted and one rejected case per construct. | FR-YML-01; subset PROPOSED | FR-YML-01 | M | M1 |
| YF-SYN-04 | The parser shall reject YAML anchors (`&name`) and aliases (`*name`) and shall report each occurrence. | Reported at the position of the `&` or `*`. The parser continues to the end of the document. | PLG-2002 `YAML alias "{name}" is not allowed`; hint `use use: to reuse content`. | U: Given `a: &x 1` and `b: *x` Then two PLG-2002 diagnostics at 1:4 and 2:4. | X-07, ADR-009 | FR-YML-01 | M | M1 |
| YF-SYN-05 | The parser shall reject every YAML tag, including shorthand tags (`!x`, `!!str`), verbatim tags (`!<...>`), the non-specific tag `!`, and the directive `%TAG`. | The scalar content after a rejected tag is still read, so that further errors are found. | PLG-2003 `YAML tag "{tag}" is not allowed`. | U: Given `a: !!str 1` Then PLG-2003 at 1:4. | X-07 | FR-YML-01 | M | M1 |
| YF-SYN-06 | The parser shall reject the merge key `<<` in any scalar style as a mapping key. | Plain `<<`, quoted `"<<"`, and `'<<'` are all rejected. PROPOSED: rejecting the quoted forms avoids a style-dependent reading. | PLG-2004 `YAML merge key "<<" is not allowed`. | U: Given `<<: {a: 1}` and `"<<": 1` Then two PLG-2004. | X-07 | FR-YML-01 | M | M1 |
| YF-SYN-07 | The parser shall reject a mapping that has two keys with equal decoded text, in block and in flow style. | Comparison: byte equality of the decoded UTF-8 text, case-sensitive. `a` and `"a"` are equal. Reported at the second key with the position of the first. | PLG-2001 `duplicate key "{key}" (first defined at line {line})`. | U: Given `a: 1\na: 2` Then PLG-2001 at 2:1 naming line 1. P: Given random key sets with one forced duplicate Then exactly one PLG-2001. | FR-YML-01, AC-RBL-2 | FR-YML-01 | M | M1 |
| YF-SYN-08 | The parser shall accept only scalar mapping keys, shall never apply scalar typing to a key, and shall reject an empty key or a key longer than `yf.max_key_bytes`. | Keys are strings: `1`, `true`, `null`, and `~` as keys are the strings `"1"`, `"true"`, `"null"`, `"~"`. `yf.max_key_bytes` = 256. | PLG-2005 `syntax error: complex mapping key` or `empty mapping key`; PLG-2006 `key_bytes`. | U: Given `? [a]\n: 1` Then PLG-2005. | PROPOSED: typed keys are an unneeded source of reading differences; the on/off and Norway cases of YAML 1.1 do not arise. | FR-YML-01 | M | M1 |
| YF-SYN-09 | The parser shall type plain scalars by the YAML 1.2 core schema and shall give quoted and block scalars the type string. | See Table 1.2. | none (typing never fails). | U: one case per row of Table 1.2. | YAML 1.2 core schema; FR-YML-01 | FR-YML-01 | M | M1 |
| YF-SYN-10 | The surface schema validation (step C3) shall accept a value of another scalar type than the schema type only in these two cases: an integer or decimal plain scalar for a `UsdAmount` field, converted from its source text, and the string forms of YF-SYN-09. | A `UsdAmount` plain scalar `2.00` is converted to the string `"2.00"` from the lexeme, not through a binary float, and the core normalizes it to the canonical form (N4, RS-TYPE-07). A float, `.inf`, or `.nan` for any other field is rejected. A null for any field is rejected. | PLG-3106 `{keyPath} must be of type {expected}, found {actual}`; for null the hint is `omit the key`. | U: Given `session_usd: 2.00` Then the frontend emits the string `"2.00"` and the core normalizes it to `"2"`. U: Given `max_turns: 10.5` Then PLG-3106. U: Given `check:` (null) Then PLG-3106. | Baseline (`2.00`); Annex B IR-08, IR-09, RS-TYPE-07, ISS-B-22 | RS-TYPE-07, IR-08, IR-09 | M | M1 |
| YF-SYN-11 | The parser shall enforce the limits in Table 1.3 and shall report the first exceeded limit of a file together with the limit name, the value, and the limit. | See Table 1.3. | PLG-2006 `{limitName} {value} exceeds the limit {limit}`; hint `reduce the file size, depth, or node count`. | U/P: one case at limit and one at limit + 1 per row. | FR-YML-01; numbers PROPOSED | FR-YML-01 | M | M1 |
| YF-SYN-12 | The parser shall record for every node and every mapping key the start position as 1-based line, 1-based column, and byte offset. | Line terminators: LF, CRLF, and lone CR each end one line. Column counts Unicode scalar values from the line start; TAB counts 1. The BOM is not counted. | none. | U: Given a document with CRLF and a 2-byte character Then columns count characters. | FR-YML-01, AC-RBL-7, FR-YML-16 | FR-YML-01 | M | M1 |
| YF-SYN-13 | The parser shall be able to return a concrete syntax tree that keeps comments, blank lines, scalar styles, and flow or block style for `fmt` (YF-TLS-06), in addition to the data tree. | Comments are attached as trivia to the following node, or to the preceding node when on the same line. | none. | U: Given a file with 5 comments Then the tree returns the 5 comments with their lines. | PROPOSED: `fmt` must not lose comments. | FR-YML-14 | M | M3 |
| YF-SYN-14 | The parser shall run in time linear in the input size, shall consume a fuel counter that decreases by one per scanned input byte and per produced node, and shall stop at fuel exhaustion. | `yf.parse_fuel` = 64 x input bytes + 10000. | PLG-2006 `parse_steps`. | P: Given 10000 random inputs of at most 64 KiB Then no input exceeds the fuel and none runs longer than 1 s. | AC-RBL-8; fuel PROPOSED | FR-YML-02 | M | M1 |
| YF-SYN-15 | The parser shall return every failure as a diagnostic and shall not panic, abort, or recurse deeper than `yf.max_depth` + 2 on any input. | The nesting check happens before recursion (iterative or bounded recursion). | PLG-2005 / PLG-2006. | P: fuzz target `syntax` runs 10 minutes with zero crashes (YF-TST-06). | AC-RBL-8, FR-YML-02 | FR-YML-02 | M | M1 |
| YF-SYN-16 | The parser shall continue after PLG-2001 to PLG-2004 to report all of them in the file, and shall stop reading that file at the first PLG-2005, PLG-2006, or PLG-2007. | Files are parsed in the sorted order of YF-LDR-07; the diagnostics of all files are collected before step C2 ends. | The step ends with the collected errors; no later step runs. | U: Given a file with 3 aliases and 1 syntax error after them Then 3 PLG-2002 and 1 PLG-2005. | PROPOSED: aliases and duplicates do not break the token stream; a syntax error does. | AC-RBL-1 | M | M1 |
| YF-SYN-17 | The parser shall reject the Unicode bidirectional control characters U+202A to U+202E and U+2066 to U+2069 in any scalar, key, or comment. | Position of the character reported. | PLG-2005 `syntax error: bidirectional control character U+{hex}`. | U: Given a comment containing U+202E Then PLG-2005. | PROPOSED: a hidden-reordering text in a policy file can make a reviewer read another rule than the parser reads. | NFR-SEC-03 | S | M1 |

### 1.2 Table 1.2 Scalar typing (YAML 1.2 core schema)

A plain (unquoted) scalar is resolved by the first matching row. A quoted scalar, a block scalar, and every mapping key are strings.

| Type | Plain scalar forms | Notes |
| --- | --- | --- |
| null | empty value, `~`, `null`, `Null`, `NULL` | The surface schema rejects null (YF-SYN-10). |
| boolean | `true`, `True`, `TRUE`, `false`, `False`, `FALSE` | `yes`, `no`, `on`, `off`, `y`, `n` are strings (YAML 1.2). `web: on` is the string `on` (Annex B RS-TYPE-24). |
| integer | `[-+]?[0-9]+`, `0o[0-7]+`, `0x[0-9a-fA-F]+` | Range -(2^53 - 1) to 2^53 - 1; outside: PLG-3107. The IR holds the decimal value. |
| float | `[-+]?(\.[0-9]+\|[0-9]+(\.[0-9]*)?)([eE][-+]?[0-9]+)?`, `[-+]?\.(inf\|Inf\|INF)`, `\.(nan\|NaN\|NAN)` | Accepted by the parser; rejected by the schema except for `UsdAmount` (YF-SYN-10). |
| string | everything else | `15m`, `HEAD`, `1.2.3`, `L1`, `file://x`, `secret://x` are strings. |

### 1.3 Table 1.3 Syntax limits

| `limitName` | Counted | Limit |
| --- | --- | --- |
| `file_bytes` | bytes of one file (checked by the loader before parsing, PLG-1005) | `yf.max_file_bytes` = 1048576 |
| `documents` | documents in one file | 256 |
| `depth` | nesting depth of collections in one document (the root collection has depth 1) | 24 |
| `nodes` | scalars + collections in one file | 100000 |
| `scalar_bytes` | UTF-8 bytes of one scalar after unescaping and folding | 65536 |
| `key_bytes` | UTF-8 bytes of one mapping key | 256 |
| `collection_items` | entries of one mapping or one sequence | 8192 |
| `parse_steps` | fuel units (YF-SYN-14) | 64 x bytes + 10000 |

---

## 2 Loader (LDR)

Purpose. Find the entry file, read the declared files in a deterministic order, and keep every read inside the project root. Crate `iac-loader`. Milestone M1. Parents: FR-YML-03 to FR-YML-06, FR-YML-18, NFR-SEC-03, NFR-PORT-01, NFR-PORT-02, AC-WCL-6.

### 2.1 Requirements

| ID | Requirement | Parameters / Defaults | Failure behavior | Verification | Src / PROPOSED | Parent | Pri | MS |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| YF-LDR-01 | The function `locate(start_dir)` shall search for the entry file `plugness.yaml` in `start_dir` and then in each parent directory up to the file system root, and shall return the first directory that holds a regular file of that name. | The name is `plugness.yaml` only; `plugness.yml` and other spellings are not entry files. The core normally passes the project root already found by IF-CLI-02; `locate` serves the stand-alone tools and tests. | PLG-1001 `no entry file found from {directory} upward`. | U: Given the file two levels up When `locate` runs Then that directory. U: Given none Then PLG-1001. | FR-YML-03 | FR-YML-03 | M | M1 |
| YF-LDR-02 | The FEP method `detect(root)` shall return `entry: "plugness.yaml"` if and only if `root/plugness.yaml` is a regular file that is not a link leaving `root`, and shall return `entry: null` otherwise, without parsing. | No upward search in `detect` (the core did it). | none (`null` is a normal answer). | C: Given a root without the file Then `{"entry":null}`. | IF-FEP-18; PROPOSED: `detect` must be cheap because the core calls it on every frontend. | FR-FEP-04 | M | M1 |
| YF-LDR-03 | The loader shall read, in this order, the entry file, then the files `*.yaml` that lie directly in each existing kind folder under `.plugness/`, then the files named by `spec.include`, then the extension declarations (YF-LDR-04). | Kind folders: `blueprints/`, `policies/`, `shields/`, `briefs/`, `checks/`, `connectors/`, `egress/`, `routes/`, `budgets/`, `operations/`, `knowledge/`, `caches/`, `watch/`. The reading is not recursive. A missing folder is not an error. | A file with another extension (`.yml`, `.json`): PLG-1007 with reason `only .yaml files are read`. A subdirectory in a kind folder: PLG-1007 with reason `subdirectory; list its files in spec.include`. | U: Given `.plugness/policies/a.yml` Then PLG-1007. U: Given `.plugness/policies/x/b.yaml` Then PLG-1007. | RS-ENV-10; non-recursion and the `.yml` rule PROPOSED: "do not guess missing files". | FR-YML-03 | M | M1 |
| YF-LDR-04 | The loader shall read `plugness_ext/<dir>/extension.yaml` for each immediate subdirectory `<dir>` of `plugness_ext/` in sorted order, if the file exists. | A subdirectory without `extension.yaml` is ignored (it holds extension code only). | A subdirectory name that is not a valid `Name`: PLG-1007. | U: Given `plugness_ext/ticket-rules/extension.yaml` Then an `Extension` resource. | Annex B Section 3.15 ("declared in `plugness_ext/<name>/extension.yaml`"); loading by convention PROPOSED (FR-YML-03 lists only kind folders and `include`, ISS-D1-20). | FR-YML-03 | M | M5 |
| YF-LDR-05 | The loader shall treat each entry of `Project.spec.include` as a `ProjectPath` that names either one `.yaml` file or one directory, and shall read the named file, or the `.yaml` files directly inside the named directory, once. | At most `yf.max_include_entries` = 1024 entries. No glob characters are interpreted (`*`, `?` in the value make it an invalid path). `include` is read only from the entry file's `Project` and is not transitive. | PLG-1301 `include path "{path}" matches no file`; PLG-2006 `include_entries`; PLG-1007 for an invalid path. | U: Given `include: [extra/]` with 2 files Then both are read. U: Given `include: [nothing.yaml]` Then PLG-1301. | non-transitive PROPOSED | FR-YML-03 | M | M1 |
| YF-LDR-06 | The loader shall not read any file that is not one of: the entry file, a file of a kind folder, a file named by `include`, an extension declaration, a file named by a `file://` reference, `.plugness/packs.lock`, or a file inside the bundled packs. | No search of the project tree. | none (a file outside the list is never opened). | I: Given the loader source When reviewed Then every `open` call has one of these origins. U: Given an unreferenced `notes/x.yaml` Then it is never opened (file-access trace). | FR-YML-03 ("shall not search the whole project to guess missing files") | FR-YML-03 | M | M1 |
| YF-LDR-07 | The loader shall order the files it reads by the project-relative path as a string of UTF-16 code units, ascending, within each of the four groups of YF-LDR-03, and shall return the documents of a file in their order in the file. | The order is independent of the file system listing order, the operating system, and the locale. | none. | P: Given a project and a random permutation of the directory listing order Then the same IR bytes. C: Linux and Windows give equal IR (NFR-PORT-01). | AC-RBL-3, IR-33; comparator PROPOSED | AC-RBL-3 | M | M1 |
| YF-LDR-08 | The loader shall read a file with several YAML documents separated by `---` as several resources, one per document, in file order. | At most 256 documents per file. A document that is empty (no node, only comments) is skipped. A document whose root is not a mapping is an error. | PLG-2008 `document {n} of "{path}" is not a mapping`. | U: Given a file with 3 documents Then 3 resources. U: Given a trailing `---` Then 2 resources and no error. U: Given `--- 5` Then PLG-2008. | FR-YML-05 | FR-YML-05 | S | M1 |
| YF-LDR-09 | The loader shall normalize every path it uses by the rules of Annex B `ProjectPath` (RS-TYPE-09) before it opens a file: separator `/`, no leading `/`, no drive letter, no empty or `.` segment, no `..` segment, no backslash, no control character, at most 240 characters. | A value outside the rules is rejected, not corrected. A trailing `/` of a directory path is removed. | PLG-1007 `path "{path}" is not allowed ({reason})`; a `..` that would leave the root: PLG-1002. | P: Given random path strings Then no accepted path contains a rejected feature. | AC-WCL-6, RS-TYPE-09 | FR-YML-04 | M | M1 |
| YF-LDR-10 | The loader shall resolve every symbolic link, every Windows junction, and every other reparse point on the path of a file by component, with at most `yf.max_link_hops` = 40 hops, and shall compare the real path with the real project root component by component. | On Windows the comparison is case-insensitive; on Linux it is case-sensitive. The real project root is resolved once at the start. A link whose real target lies inside the root is allowed. | PLG-1006 `link or junction "{path}" leads outside the project root`; more than 40 hops or a hop already visited: PLG-1003; a plain path outside the root: PLG-1002. | F: Given a symbolic link, a junction, and a `..` chain that leave the root Then PLG-1006 or PLG-1002 and the file is not opened. P: Given random link graphs Then no accepted file has a real path outside the root. | FR-YML-04 | FR-YML-04 | M | M1 |
| YF-LDR-11 | The loader shall check the real path of an opened file handle again after the open and shall reject the file if the real path differs from the checked one. | Closes the window between the check and the open. | PLG-1006. | F: Given a link that is swapped after the check Then PLG-1006. | PROPOSED: a race between check and open is a known path-escape technique; the check is cheap. `[UNVERIFIED:G0-12]` for the Windows handle-path call. | FR-YML-04 | S | M1 |
| YF-LDR-12 | The loader shall reject a path that has a segment equal to a Windows reserved device name (`CON`, `PRN`, `AUX`, `NUL`, `COM1` to `COM9`, `LPT1` to `LPT9`, case-insensitive, with or without an extension), a segment that ends in `.` or a space, and two paths in one project that are equal after Unicode NFC normalization and case folding. | The check is made on Linux and on Windows alike, so that a project gives the same result on both. | PLG-1007 `path "{path}" is not allowed ({reason})`, reason `reserved name` or `case-insensitive collision with {other}`. | U: Given `.plugness/policies/nul.yaml` Then PLG-1007. U: Given `a.yaml` and `A.yaml` Then PLG-1007. | AC-WCL-6, NFR-PORT-02, RS-TYPE-09; the collision rule PROPOSED for NFR-PORT-01 | NFR-PORT-02 | M | M1 |
| YF-LDR-13 | The loader shall detect a cycle among the references it follows (symbolic link loops and the pack dependency chain of YF-PCK-10) and shall report the chain. | Chain text: `a -> b -> a`. | PLG-1003 `reference cycle: {chain}`. | U: Given a link `x -> .` Then PLG-1003. | FR-YML-04 | FR-YML-04 | M | M1 |
| YF-LDR-14 | The loader shall not interpolate environment variables and shall not read any environment variable except the allow list of IF-FEP-03. | A string such as `${HOME}` is kept literally. | When a value of a pattern-typed field (`Name`, `ProjectPath`, `Url`, `HostPattern`, `Duration`) contains `${`: PLG-3107 with hint `environment variables are not interpolated; use secret://name`. | U: Given `url: ${API}` Then PLG-3107 with that hint. I: no `getenv` outside the allow list. | FR-YML-06 | FR-YML-06 | M | M1 |
| YF-LDR-15 | The loader shall resolve a `file://<ProjectPath>` scalar in the fields `Blueprint.instructions`, `Brief.template`, `Check.schema`, and `Budget.pricing` by reading the file below the project root, and shall put the file content into the IR in place of the reference. | The path is relative to the project root, as in `file://docs/review-criteria.md`. Text files: UTF-8, BOM stripped, CR and CRLF converted to LF, size within the field limit (Annex B: 65536 bytes for text fields). `Check.schema` and `Budget.pricing` files are YAML or JSON read with the parser of Section 1 and must be mappings. A reference is recognized only for a plain, single-quoted, or double-quoted single-line scalar, never for a block scalar. The file is added to `inputs` with the SHA-256 of its raw bytes. | PLG-1004 `cannot read "{path}": {reason}`; PLG-1002 / PLG-1006 for leaving the root; PLG-1005 for size; PLG-2007 for invalid UTF-8; PLG-3107 for a field that does not accept a reference. | U: Given `instructions: file://docs/a.md` Then the IR holds the text and `inputs` holds `docs/a.md`. U: Given a CRLF file Then LF in the IR. U: Given a block scalar `file://x` Then literal text. | Annex B ISS-B-23 (frontend resolves, file in `inputs`); LF rule PROPOSED for NFR-PORT-01 (git `autocrlf`) | FR-YML-04, IR-03 | M | M1 |
| YF-LDR-16 | The loader shall enforce the file count and size limits of the project and shall report the first exceeded limit. | `yf.max_file_bytes` 1048576 per file; `yf.max_project_bytes` 16777216 for all files read including `file://` files; `yf.max_files` 1024. | PLG-1005 `file "{path}" is {size} bytes; the limit is {limit}` (the path `<project>` stands for the total). | U/P: boundary cases. | FR-YML-01; numbers PROPOSED | FR-YML-01 | M | M1 |
| YF-LDR-17 | The loader shall treat a `file://` value in `Blueprint.spec.rules[].apply.context.references` and `Project.spec.rules[].apply.context.references` as a data reference whose target shall exist and be readable, and shall keep the URI string unchanged. | The content is not read into the IR (Annex B RS-TYPE-10). The file is not added to `inputs`. | PLG-1004 for an unreadable target; PLG-1002 / PLG-1006 for escape. | U: Given a reference to a missing file Then PLG-1004. | Annex B RS-BRIEF `references`, RS-TYPE-10; existence check PROPOSED (fail early) | FR-YML-04 | M | M1 |
| YF-LDR-18 | The loader shall pass every `secret://<name>` value through unchanged to the IR field where the schema type is `SecretRef`, shall never resolve it, and shall reject a malformed value. | Pattern `^secret://[a-z0-9][a-z0-9_-]{0,63}$` (RS-TYPE-08). The frontend has no access to a secret store. | PLG-3107 `{keyPath}: value "{value}" violates SecretRef`. | U: Given `target: secret://orders-db-url` Then unchanged. U: Given `secret://A B` Then PLG-3107. | FR-YML-06, RS-TYPE-08 | FR-YML-06 | M | M1 |
| YF-LDR-19 | The loader shall give the assembler (step C7) the list of every file it opened, with project-relative path and SHA-256 of the raw bytes. | One entry per file; a file read twice is listed once; the packs are listed by YF-PCK-12. | none. | U: Given a project with 5 files and one `file://` Then 6 `inputs` entries sorted by path. | IR-03 | IR-03 | M | M1 |

---
## 3 Envelope and Surface Schema (ENV)

Purpose. Validate the envelope and the `spec` of each document against the core schemas plus the surface syntax. Crate `iac-model`. Milestone M1. Parents: FR-YML-07, FR-YML-13, FR-YML-17, FR-YML-18, RS-ENV-01..15, ADR-004, ADR-008.

### 3.1 Surface keywords added on top of the core spec

The IR has no surface syntax (Annex B Section 0.3). The frontend accepts these constructs and removes them before the IR is built.

| Keyword | Where | Meaning | Section |
| --- | --- | --- | --- |
| `use` | `Project.spec`, `Blueprint.spec`; `uses` in `pack.meta.yaml` | List of pack references `plugness:pack/<name>@<int>` | 4 |
| `include` | `Project.spec` only | List of extra resource paths | 2 (YF-LDR-05) |
| `rules` | `Project.spec`, `Blueprint.spec` (shorthand rules). In `Policy.spec` the key `rules` is the IR rule list, not the shorthand | List of shorthand rules | 6 |
| `$append` | In place of a list value | Add elements after the list value of the lower layers | 5 (YF-MRG-08) |
| `$prepend` | In place of a list value | Add elements before the list value of the lower layers | 5 (YF-MRG-08) |

### 3.2 Requirements

| ID | Requirement | Parameters / Defaults | Failure behavior | Verification | Src / PROPOSED | Parent | Pri | MS |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| YF-ENV-01 | The frontend shall require in every resource document the members `apiVersion`, `kind`, `metadata`, and `spec`. | Each document is a mapping (YF-LDR-08). | PLG-3101 `envelope member "{member}" is missing or invalid`; `spec` not a mapping: PLG-3106. | U: Given a document without `metadata` Then PLG-3101 at the document start. | RS-ENV-01..05 | FR-YML-07 | M | M1 |
| YF-ENV-02 | The frontend shall reject every other top-level member of a document and every member of `metadata` other than `name` and `description`. | Hint: the did-you-mean suggestion of YF-ENV-10, or `valid keys: apiVersion, kind, metadata, spec`. | PLG-3104 `unknown key "{key}" in envelope`. | U: Given `metdata:` Then PLG-3104 with hint `did you mean "metadata"?`. | Baseline | FR-YML-07 | M | M1 |
| YF-ENV-03 | The frontend shall accept the `apiVersion` value `plugness/v1alpha1` and shall reject any other value. | A value that the migration chain of YF-TLS-11 can read but is deprecated gives a warning instead (same code). | PLG-3102 `apiVersion "{value}" is not supported`; hint `run plugness migrate`. | U: Given `plugness/v9` Then PLG-3102. | RS-ENV-01 | FR-YML-07 | M | M1 |
| YF-ENV-04 | The frontend shall accept as `kind` exactly the 15 kinds of Annex B Section 1.2 and shall reject others with a suggestion. | Kinds: `Project`, `Blueprint`, `Policy`, `Shield`, `Brief`, `Check`, `Connector`, `Egress`, `Routes`, `Budget`, `Operations`, `Knowledge`, `Cache`, `Watch`, `Extension`. Case-sensitive. | PLG-3103 `unknown kind "{kind}"`; hint `did you mean "{suggestion}"?` else `use one of: {kinds}`. | U: Given `kind: Blueprnt` Then hint `did you mean "Blueprint"?`. | RS-ENV-02 | FR-YML-07 | M | M1 |
| YF-ENV-05 | The frontend shall accept `metadata.description` of 1 to 512 characters and shall drop it from the IR. | It is used by `fmt`, `pack show`, and `schema` descriptions only. | PLG-3107 for length. | U: Given a 513-character description Then PLG-3107. | RS-ENV-04, P4 of Annex B | RS-ENV-04 | M | M1 |
| YF-ENV-06 | The frontend shall accept as `metadata.name` only a `Name` (`^[a-z0-9-]{1,64}$`, no leading `-`) and shall reject the name `pack-defaults` in every document that is not inside a bundled pack. | The name `pack-defaults` is reserved for the default fragments of YF-PCK-03. | PLG-3108 `name "{name}" is invalid; use lower-case letters, digits, and hyphens, at most 64`; for the reserved name the message adds `reserved for packs`. | U: names of 64 and 65 characters; `-x`; `pack-defaults`. | RS-ENV-06; reserved name PROPOSED | RS-ENV-06 | M | M1 |
| YF-ENV-07 | The frontend shall accept the kind `Project` only in the entry file `plugness.yaml`, exactly once there. | A `Project` in an included or kind-folder file, or a second `Project` in the entry file, is an error. | PLG-3114 `{keyPath} is not allowed here: Project is only allowed once in plugness.yaml`. | U: Given a `Project` in `.plugness/blueprints/a.yaml` Then PLG-3114. | RS-PROJECT, IR-11; PROPOSED: the loader must know the one Project before it applies `include` | IR-11 | M | M1 |
| YF-ENV-08 | The frontend shall report a (`kind`, `name`) pair that is defined twice in the project layer: PLG-3109 when both documents are in one file and PLG-4002 when they are in different files. | A pack document and a project document with the same pair are not duplicates; they merge (YF-MRG-01). Two pack documents of different packs merge in `use:` order. | PLG-3109 `{Kind} "{name}" is defined twice`; PLG-4002 `{Kind} "{name}" is defined in {fileA} and {fileB}`. | U: one case each. | RS-ENV-07 | RS-ENV-07 | M | M1 |
| YF-ENV-09 | The frontend shall report an unknown key at any depth of a `spec` with the position of the key and a hint. | Applies to the closed objects of Annex B (RS-ENV-15: every `spec` object has `additionalProperties: false`). Maps with free keys (`classes`, `secrets`, `pricing.models`, `types`, `values`, `params`, `headers`, `env`) validate keys by their key type, not by this rule. | PLG-3104 `unknown key "{key}" in {Kind}.spec`; hint per YF-ENV-10. | U: Given `toools:` in a Blueprint at 14:5 Then PLG-3104 at 14:5 with `did you mean "tools"?`. | FR-YML-07 | FR-YML-07 | M | M1 |
| YF-ENV-10 | The frontend shall compute the suggestion of a "did you mean" hint by the optimal string alignment distance (Damerau-Levenshtein with adjacent transposition, cost 1 for insert, delete, substitute, and transpose) between the unknown text and each valid candidate. | Both texts are NFC-normalized and case-folded (simple lower-case), and `-` equals `_`. Threshold `T = min(3, max(1, floor(len(unknown) / 3)))` where `len` counts Unicode scalar values; a candidate qualifies if its distance is at most `T` (distance 0 after normalization always qualifies). Best candidate = smallest distance; ties broken by (1) same first character as the unknown text, (2) smaller length difference, (3) ascending UTF-16 order. One suggestion only. | When no candidate qualifies, the hint is `valid keys: {first 8 candidates in ascending order}` plus ` and {n} more` when more exist. | U: `toools`->`tools` (1); `tols`->`tools` (1); `blueprnt`->`Blueprint`; `read-only`->`read_only` (0). P: Given a valid key with one random edit Then it is suggested. | Baseline ("did you mean"); algorithm and thresholds PROPOSED | FR-YML-07 | M | M1 |
| YF-ENV-11 | The frontend shall use the algorithm of YF-ENV-10 also for an unknown enumeration value (PLG-3111), an unknown reference name (PLG-4001, candidates = defined names of that kind, at most 5 shown), a wrong surface keyword (`append` for `$append`), and a surface keyword in a wrong place. | In a place where a surface keyword is not allowed the hint is `"{key}" is allowed only in {kinds}`. | PLG-3111, PLG-4001, PLG-3104. | U: `fs: read-only` Then PLG-3111 with `did you mean "read_only"?`. | PROPOSED: same user need as unknown keys. | FR-YML-07 | S | M1 |
| YF-ENV-12 | The frontend shall build the surface schema of each kind by composing the embedded core `spec` schema with the surface additions of Table 3.3 and shall validate every document against it, collecting all errors of all documents before the step ends. | The core schema asset is the release asset `plugness-ir-schema-<version>` embedded at build time with its `x-plugness-*` annotations. | PLG-3105, 3106, 3107, 3111, 3114, 3115 per YF-ENV-18. | C: Given the corpus `corpus/invalid/schema/*` Then the diagnostics equal `expected.diagnostics.json`. | FR-YML-07 | FR-YML-07 | M | M1 |
| YF-ENV-13 | The frontend shall accept `use` as a list of 1 to 64 pack references, each of the form `plugness:pack/<name>@<int>`, and shall hand the list to the pack resolver. | Errors of the references: Section 4. | PLG-1101, 1102, 1103, 1401, 3107. | See YF-PCK-07. | FR-YML-09 | FR-YML-09 | M | M1 |
| YF-ENV-14 | The frontend shall accept in the place of any list or set value a mapping with the keys `$append` and `$prepend` (one or both, each holding a list) and no other key. | The mapping shall not appear where the schema type is not a list or set, and shall not appear inside an opaque JSON value (YF-ENV-17). | PLG-5002 `$append or $prepend at {keyPath} needs a list`; another key beside them: PLG-3104. | U: Given `tools: {$append: [Grep]}` Then accepted. U: Given `class: {$append: [x]}` Then PLG-5002. | FR-YML-08 | FR-YML-08 | M | M1 |
| YF-ENV-15 | The frontend shall accept `rules` in `Project.spec` and `Blueprint.spec` as the shorthand of Section 6 and shall reject `rules` in every other kind except `Policy`, where it is the IR rule list. | The same word has two meanings by kind; the schema of the kind decides. | PLG-3104 for other kinds. | U: Given `rules:` in a `Shield` Then PLG-3104. | FR-YML-12 | FR-YML-12 | M | M1 |
| YF-ENV-16 | The frontend shall accept these four shorthands and shall expand them to the IR form before the merge: (a) a string item in `Project.spec.domains` for `{id: <string>}`, (b) a plain numeric scalar for a `UsdAmount` (YF-SYN-10), (c) a `match` mapping with several of the keys `argv`, `path`, `url`, `arg` for `{all: [...]}` in the fixed key order `argv`, `path`, `url`, `arg`, (d) a single string for `path.glob` for the one-element list of that string (ADR-042 (a)). | A `match` with one of `all`, `any`, `not` together with another key is an error. Domain `paths` default is the core default. The IR never holds a single string for `path.glob` (RS-POLICY-15); a list given in the YAML is passed as a list. See Section 3.5. | PLG-3107 for an invalid combination or a `glob` list outside 1 to 64 entries; PLG-3106 for an element that is not a string. | U: Given `domains: [default]` Then `{id: default}`. U: Given `match: {argv: [...], path: {within: workcell}}` Then `all` with two elements. U: Given `path: {glob: "src/**"}` Then the IR holds `glob: ["src/**"]`. | Baseline (`domains: [default]`), `2.00`; Annex B RS-POLICY-08 (multi-key shorthand expands to `all`), RS-POLICY-15; ADR-042 (a) | RS-POLICY-08, RS-POLICY-15 | M | M1 |
| YF-ENV-17 | The frontend shall treat the JSON values of `Check.spec.schema`, `Connector.spec.tools[].input`, and `Connector.spec.tools[].body` as opaque: it shall not interpret `$append`, `$prepend`, or `file://` inside them, and it shall not merge them (YF-MRG-09). | A `file://` reference for the whole `Check.spec.schema` value is allowed (YF-LDR-15). | none. | U: Given a JSON Schema property named `$append` Then it is kept as data. | PROPOSED: JSON data may contain any key; interpreting `$` keys there would change data silently. | FR-YML-08 | M | M1 |
| YF-ENV-18 | The frontend shall map schema violations to codes as in Table 3.4. | See Table 3.4. | as listed | U: one case per row. | Annex B Section 7.6.3 | FR-YML-17 | M | M1 |
| YF-ENV-19 | The frontend shall resolve every name reference as written in each document (Blueprint `policy`, `shield`, `check`, `budget`, `egress`, `knowledge`, `cache`, `delegate[].to`, `links.allow[].to`, `secrets` keys, `Policy.extensions`, `Check.extensions`, `Brief.from`, `Routes` Blueprint names, `domains`) against the resources of the project layer and of the packs in effect, and shall check the kind of the target. | References that the core default creates (`shield: [shield-basic]`) are not checked here; the core checks them. References created by `rules:` are correct by construction. | PLG-4001 `{Kind} "{name}" referenced at {keyPath} does not exist`; PLG-4003; PLG-4004 for a Domain. | U: Given `policy: [nope]` Then PLG-4001 with `defined: ...` candidates. | RS-ENV-08; FR-YML-17 | FR-YML-17 | M | M1 |
| YF-ENV-20 | The frontend shall embed exactly one version of the core schema asset and shall report that version through `handshake.version` build metadata and in `explain`. | A build whose embedded asset `irVersion` differs from the handshake `irVersion` shall fail its own tests. | build failure. | I: Given the build When tests run Then the asset `irVersion` equals `plugness.dev/ir/v1alpha1`. | Baseline | FR-IR-12 | M | M1 |
| YF-ENV-21 | The frontend shall accept several Domains in `Project.spec.domains` (a monorepo), each with a unique `id` and `paths` normalized as `ProjectPath` values (trailing `/` removed), shall resolve `Blueprint.spec.domains` and `selector.domain` against them, and shall leave the overlap check (PLG-6011) to the core. | Up to 256 Domains (RS-PROJECT-01). A Domain without `paths` gets the core default `["."]`. | PLG-3107 for a duplicate `id` or an invalid path; PLG-4004 for an undeclared Domain. | U: Given a project with the Domains `web`, `api`, `docs` and a Blueprint with `domains: [web]` Then an IR with 3 Domains; Given `domains: [mobile]` Then PLG-4004. | FR-YML-18, A-14, AC-DOM-1 (monorepo by Domain) | FR-YML-18 | M | M1 |
| YF-ENV-22 | The frontend shall check every value whose schema type is `Regex` (RS-TYPE-13) against the dialect of Annex B, and shall reject an inline flag group (`(?i)`, `(?flags)`, `(?flags:...)`), a back-reference, a look-around, a possessive quantifier, a bounded repetition above 1000, and a length outside 1 to 1024 characters. | The non-capturing group `(?:...)`, character classes, `\b`, alternation, and the quantifiers `*`, `+`, `?`, `{n,m}` are accepted. The hint for an inline flag is `case-insensitive patterns spell out each letter, for example [aA]`. | PLG-3107 `{keyPath}: value "{value}" violates Regex ({detail})` (the Annex B code for a regex outside the dialect). | U: Given `regex: '(?i)secret'` Then PLG-3107 with the hint. U: Given `regex: '[sS][eE][cC][rR][eE][tT]'` Then accepted. U: Given `(?:ab)+\b` Then accepted. | Annex B RS-TYPE-13, RS-PACK-08; ADR-042 (b) | RS-TYPE-13 | M | M1 |

### 3.3 Table 3.3 Surface additions to the core schema

| Place | Core type | Surface addition |
| --- | --- | --- |
| every `list<T>` / `set<T>` field | array | `oneOf` array, or object with `$append` / `$prepend` (arrays of `T`) |
| `Project.spec` | object | `use` (array of PackRef), `include` (array of ProjectPath), `rules` (array of ShorthandRule) |
| `Blueprint.spec` | object | `use`, `rules` |
| `Project.spec.domains[]` | Domain object | or a `DomainId` string |
| every `UsdAmount` | string | or a number (integer or decimal) |
| `Policy.spec.rules[].match` | Condition | or a mapping of several condition keys |
| `Policy.spec.rules[].match.path.glob` | list of `Glob` | or a single `Glob` string, normalized to a one-element list (ADR-042 (a)) |
| `Blueprint.spec.instructions`, `Brief.spec.template`, `Check.spec.schema`, `Budget.spec.pricing` | text / object | or a `file://` string |

### 3.4 Table 3.4 Schema violation to code

| Violation | Code | Position |
| --- | --- | --- |
| required key missing | PLG-3105 | the start of the parent mapping |
| JSON type differs, null, float where an integer is required | PLG-3106 | the value |
| pattern, range, length, uniqueness in a list, size, glob grammar, self reference of `delegate[].to` (Annex B IR-57 to IR-60) | PLG-3107 | the value |
| value not in an enumeration | PLG-3111 | the value |
| field present when its condition is not met, or absent when required by a condition (`C` fields) | PLG-3114 | the key, or the parent for an absent field |
| cross-field rule of Annex B (`at least one of schema, commands`, `Routes` cross-domain, `block_threshold` below `flag_threshold`; IR-62) | PLG-3115 | the parent |
| invalid name | PLG-3108 | the name value |
| unknown key | PLG-3104 | the key |

### 3.5 Worked example: `path.glob` (ADR-042 (a))

The YAML surface accepts a single string for `path.glob`. The frontend expands it to a list before the merge, so that the IR holds a list in every case (RS-POLICY-15). Example (non-normative) with normative intent for the stated result.

```yaml
# .plugness/policies/src-writes.yaml
apiVersion: plugness/v1alpha1
kind: Policy
metadata: {name: src-writes}
spec:
  rules:
    - {id: allow-src, tool: Write, match: {path: {glob: "src/**"}}, decide: allow}
    - {id: allow-docs, tool: Write, match: {path: {glob: ["docs/**", "README.md"]}}, decide: allow}
```

Result in the IR (excerpt): rule `allow-src` holds `match: {path: {glob: ["src/**"]}}`; rule `allow-docs` holds `match: {path: {glob: ["docs/**", "README.md"]}}`. The origin of the list `["src/**"]` is the position of the surface string. A core that receives `glob: "src/**"` as a string gives PLG-3106, so the normalization is the duty of the frontend.

---

## 4 Packs (PCK)

Purpose. Ship validated, versioned resource bundles that give safe defaults, record their use, and let a user copy them. Crate `iac-packs`; source directory `packs/` of repository Y. Milestone M1 (all packs except `net-closed`, M5). Parents: FR-YML-09, FR-YML-10, FR-YML-11, FR-YML-19.

### 4.1 Pack format

A pack is a directory `packs/<name>/<version>/` with this content.

| File | Content |
| --- | --- |
| `pack.meta.yaml` | The pack metadata (YF-PCK-02). Exactly one. |
| `*.yaml` (any other name) | Resource documents (YF-PCK-03). One or more. Several documents per file are allowed. |

Example (non-normative) of `pack.meta.yaml`. The field `contentSha256` is written by the build tool `iac-packs seal` (YF-PCK-04) and is not shown here.

```yaml
apiVersion: plugness/v1alpha1
kind: PackMeta
name: starter
version: 1
description: Class presets, default Domain, required level L1, operator deny rules, default Shield.
scope: project
uses: [plugness:pack/shield-basic@1]
```

Two kinds of document appear in a pack:

1. **Resource documents**: complete documents of any of the 15 kinds with a normal `metadata.name`. They enter the project at layer 2 (YF-MRG-01).
2. **Default fragments**: a `Project` document and a `Blueprint` document whose `metadata.name` is `pack-defaults`. Their `spec` holds only the keys the pack sets. Required keys are not required in a fragment (`domains`, `instructions`, `tools`). A `Project` fragment applies once to the Project; a `Blueprint` fragment applies to Blueprints as defined in YF-MRG-03 and YF-MRG-05.

### 4.2 Requirements

| ID | Requirement | Parameters / Defaults | Failure behavior | Verification | Src / PROPOSED | Parent | Pri | MS |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| YF-PCK-01 | A pack shall be identified by a `name` (`^[a-z0-9][a-z0-9-]{0,63}$`) and a positive integer `version`, and its files shall lie in `packs/<name>/<version>/`. | Bundled names: `starter`, `readonly`, `code-worker`, `reviewer`, `net-closed`, `shield-basic`; bundled version of each: `1`. | A directory name that differs from `pack.meta.yaml` fails the build of the frontend. | I: Given the `packs/` tree When the build runs Then names and versions agree. | Baseline | FR-YML-10 | M | M1 |
| YF-PCK-02 | `pack.meta.yaml` shall hold exactly the keys `apiVersion` (`plugness/v1alpha1`), `kind` (`PackMeta`), `name`, `version`, `description` (1 to 256 characters), `scope` (`project` or `any`), `uses` (list of pack references, may be empty), and `contentSha256` (64 lowercase hexadecimal characters). | `scope: project` means the pack is valid only in `Project.spec.use` (YF-PCK-08). `kind: PackMeta` is valid only in this file. | Build failure for a pack; PLG-3104 / PLG-3105 / PLG-3107 if read by the YAML parser path. | U: Given a meta file with an extra key Then rejected. | `scope`, `uses`, `description` PROPOSED (the `reviewer` pack builds on `readonly`) | FR-YML-09 | M | M1 |
| YF-PCK-03 | A pack shall contain only resource documents and default fragments, shall not contain any other file type, and shall not contain a document with a `rules:` shorthand, a `use:` key, or an `include:` key. | A default fragment is a `Project` or `Blueprint` named `pack-defaults`; at most one of each per pack. Other `pack-defaults` names are rejected. | Build failure. | U: Given a pack with a `use:` Then rejected. | PROPOSED: a flat pack keeps resolution, hashing, and eject simple; dependencies go through `uses`. | FR-YML-10 | M | M1 |
| YF-PCK-04 | The content hash `contentSha256` of a pack shall be the SHA-256 of the RFC 8785 canonical JSON of the object `{"name", "version", "scope", "uses", "files"}` where `files` is the array of `{"path", "sha256"}` for every file except `pack.meta.yaml`, sorted ascending by `path` (UTF-16 order). | `path`: relative to the pack directory with `/`. `sha256`: of the file bytes after BOM removal and CRLF-to-LF conversion. `uses` keeps the order of the meta file. `description` and `contentSha256` are not hashed. Hex lowercase. | A build whose `contentSha256` differs from the computed value fails. | C: Given the published vector `conformance/packs/hash/*` Then equal hash. | Baseline (content hash); algorithm PROPOSED, built on RS-PARAM-08, RS-PARAM-09 | FR-YML-09 | M | M1 |
| YF-PCK-05 | A released pack version shall never change: a change of any hashed content shall be a new integer version, and the frontend repository shall keep a list of released `(name, version, contentSha256)` that the CI compares with the tree. | The list file is `packs/RELEASED.yaml`. | CI failure when a released hash differs. | I: Given a modified released file When CI runs Then failure. | Baseline | FR-YML-09 | M | M1 |
| YF-PCK-06 | The frontend binary shall embed every released version of every pack and shall serve any of them by `packs.show`. | Needed because `packs.lock` and golden images may name an older version. | `unknown_pack` (`-32602`) for a version never released. | C: Given a lock for `starter@1` after `starter@2` exists Then `packs.show(starter, 1)` returns the old content. | PROPOSED: old projects must still compile golden image includes pack contents. | FR-GLD-02 | M | M1 |
| YF-PCK-07 | The frontend shall accept a pack reference only in the form `plugness:pack/<name>@<int>` with a positive integer, and shall report the failure classes separately. | Regular expression `^plugness:pack/([a-z0-9][a-z0-9-]{0,63})@([1-9][0-9]*)$`. No version: PLG-1101. A URL scheme other than `plugness:pack` (for example `https:`, `file:`, `git:`): PLG-1401. A duplicate reference in one list: PLG-3107. | PLG-1101 `pack reference "{ref}" has no version`; PLG-1401 `remote import "{iri}" is not allowed`; PLG-1102 `unknown pack "{name}"`; PLG-1103 `pack "{name}" has no version {version}; available: {list}`; PLG-3107 for a malformed text. | U: `plugness:pack/starter` Then PLG-1101. `plugness:pack/starter@latest` Then PLG-3107. `https://x/p@1` Then PLG-1401. | FR-YML-09, FR-FEP-08 (no remote content) | FR-YML-09 | M | M1 |
| YF-PCK-08 | The frontend shall accept a pack with `scope: project` only in `Project.spec.use` and shall accept a pack with `scope: any` in `Project.spec.use` and `Blueprint.spec.use`. | A `Project` fragment of a pack applies only when the pack is used in `Project.spec.use`; a `Blueprint`-level use applies the `Blueprint` fragment and the resource documents only. | PLG-3114 `{keyPath} is not allowed here: pack {name} has scope project`. | U: Given `use: [plugness:pack/starter@1]` in a Blueprint Then PLG-3114. | PROPOSED: a Blueprint-level use of `starter` would silently drop the operator deny rules. | FR-YML-11 | M | M1 |
| YF-PCK-09 | The frontend shall expand the pack list into the application order: for each reference in `use:` order, first the packs of its `uses` list (recursively, in `uses` order), then the pack itself. | The Project's list is expanded first. The list of each Blueprint is expanded separately, Blueprints in ascending name order; for a Blueprint a pack is skipped if the Project expansion or an earlier entry of the same Blueprint list already applied it. The resource documents of a pack enter the project once, however many lists name the pack. | none. | U: Given `use: [reviewer@1]` and `reviewer.uses = [readonly@1]` Then the order `readonly`, `reviewer`. U: Given Blueprint A with `readonly` and Blueprint B with `reviewer` Then B also gets the Blueprint fragment of `readonly`. | FR-YML-08 ("packs in `use:` order"); dependency order and per-Blueprint expansion PROPOSED | FR-YML-08 | M | M1 |
| YF-PCK-10 | The frontend shall detect a cycle in `uses` chains, a chain deeper than `yf.max_pack_depth`, and two requests for different versions of one pack in a project, and shall report each. | `yf.max_pack_depth` = 8. A pack in two versions (`a@1`, `a@2`) in one project is a conflict, whatever the scope. | PLG-1003 `reference cycle: {chain}`; PLG-2006 `pack_depth`; PLG-3115 `{keyPath}: pack {name} requested in versions {v1} and {v2}`. | U: a cycle fixture; depth 9; two versions. | Baseline (cycle is an error); rest PROPOSED | FR-YML-04 | M | M1 |
| YF-PCK-11 | The frontend shall merge pack documents and project documents of one (`kind`, `name`) by the layer rules of Section 5, so that a project document of the same name overrides or extends the pack document. | This is the supported way to adapt a pack resource (for example `rules: {$prepend: [...]}` in a project `Policy` named like the pack `Policy`). | none. | U: see worked example 3 in Section 5. | Baseline | FR-YML-08 | M | M1 |
| YF-PCK-12 | The frontend shall list in `inputs` one entry per pack in effect, with `path` = the pack reference URI and `sha256` = the pack `contentSha256`, including packs reached through `uses`. | Sorted with the other `inputs` entries by `path`. | none. | U: Given `use: [reviewer@1]` Then `inputs` holds `plugness:pack/readonly@1` and `plugness:pack/reviewer@1`. | Annex B IR-03 (pack URI entries, P2) | IR-03 | M | M1 |
| YF-PCK-13 | The file `.plugness/packs.lock` shall be a YAML file with the keys `lockVersion` (integer `1`) and `packs` (list of `{name, version, contentSha256}`) that lists every pack in effect, including `uses` packs, sorted ascending by `name` then `version`. The core operation `plugness pack lock` writes it; the frontend never writes it. | The core takes the packs in effect from the pack entries of `inputs` (YF-PCK-12) and the hashes from `packs.list` and `packs.show` (YF-PCK-16, YF-PCK-17). A comment line at the top states that the file is generated. | PLG-3104 / PLG-3105 / PLG-3106 for a malformed file read by YF-PCK-14. | U: Given a project with `reviewer@1` When `plugness pack lock` has run Then the lock holds `readonly` and `reviewer`. | FR-YML-09; layout PROPOSED; ADR-040 | FR-YML-09 | M | M1 |
| YF-PCK-14 | The frontend shall compare, at every `compile`, the packs in effect with `.plugness/packs.lock` and shall report a warning for a pack whose `contentSha256` differs from the lock, and for a pack that is not recorded. | A missing lock file counts as "no pack recorded". The warning does not stop the compile. | PLG-1201 (warning) `content of pack {name}@{version} differs from packs.lock`, hint `review the pack change, then run plugness pack lock`; for a missing entry the message reads `pack {name}@{version} is not recorded in packs.lock`. | U: Given a lock with a wrong hash Then PLG-1201 warning and exit code 0. | FR-YML-09; second message PROPOSED; ADR-040 | FR-YML-09 | M | M1 |
| YF-PCK-15 | The frontend shall write no `.plugness/packs.lock`, shall define no method that returns its text, and shall return no `packs.lock` file from `init`; it shall give the core operation `plugness pack lock` the data it needs through `packs.list`, `packs.show`, and the pack entries of `inputs`. | The core writes the file after `init` and on `plugness pack lock`; `plugness pack lock --check` compares only (Annex C). | none. | C: Given a project When `plugness pack lock` runs Then the file text equals YF-PCK-13 for the packs in effect, and the file-access trace of the frontend (YF-FEP-08) shows no write. | FR-YML-09 ("the frontend shall record ... in packs.lock", carried out by the core), IF-FEP-29; ADR-040 | FR-YML-09 | M | M3 |
| YF-PCK-16 | `packs.list` shall return one entry `{name, version, contentSha256, description}` per released `(name, version)`, sorted by name then version. | `description` from `pack.meta.yaml`. | none. | C: Given the bundle Then 6 entries (this release). | IF-FEP-25, FR-YML-10 | FR-YML-10 | M | M1 |
| YF-PCK-17 | `packs.show(name, version?)` shall return every file of the pack, `pack.meta.yaml` included, with content equal to the embedded bytes after LF conversion, and the `contentSha256`; the default version is the highest released one. | The result `files[].path` is relative to the pack directory. | `-32602`, reason `unknown_pack`. | C: Given `starter` Then the files hash to the returned `contentSha256` by YF-PCK-04. | IF-FEP-26, FR-YML-10 | FR-YML-10 | M | M1 |
| YF-PCK-18 | `packs.eject(name, version?)` shall return the project files that hold the pack content as project resources: one file per resource document at `.plugness/<kind folder>/<name>.yaml` (or `plugness_ext/<name>/extension.yaml`), each document preceded by the comment `# from: plugness:pack/<name>@<version>`, and the default fragments as the snippet files of Table 4.3. | The `uses` packs are ejected too, in the same call. A name that is a Windows reserved name gets the prefix `_` in the file name. | `eject_target_exists` is decided by the core (IF-FEP-27). | C: Given `eject readonly` Then `.plugness/policies/readonly-policy.yaml` and `.plugness/ejected/readonly@1/blueprint-defaults.yaml`. | IF-FEP-27; snippet files PROPOSED (ISS-D1-14) | FR-YML-10 | M | M3 |
| YF-PCK-19 | Every released pack shall pass a self-test in CI: its documents are schema-valid, a probe project that uses the pack alone compiles without errors (the probe adds the Blueprint keys the pack leaves open), and the pack passes the scenarios named in YF-PCK-26. | The probe projects are in `packs/<name>/<version>/probe/` outside the hashed files. | CI failure. | I/E: CI run. | FR-YML-19 | FR-YML-19 | M | M1 |

Table 4.3 Files returned by `packs.eject` for default fragments (PROPOSED).

| Fragment | File | Content |
| --- | --- | --- |
| `Project/pack-defaults` | `.plugness/ejected/<name>@<version>/project-defaults.yaml` | The fragment `spec` as a `Project` document named `pack-defaults`, with a header comment: `merge these keys into the spec of plugness.yaml; this file is not read by the loader`. |
| `Blueprint/pack-defaults` | `.plugness/ejected/<name>@<version>/blueprint-defaults.yaml` | The fragment `spec`, with a header comment: `merge these keys into the spec of each Blueprint that should have them; this file is not read by the loader`. |

The directory `.plugness/ejected/` is not a kind folder, so the loader never reads it (YF-LDR-06).

### 4.4 Content of the six packs

Example (non-normative) in the sense of Section 0.1 for style, but the **resource lists below are normative**: the bundled packs of release 1 shall contain exactly these documents, with these keys and values. Every document is `apiVersion: plugness/v1alpha1`. The fields follow Annex B Section 3. Values that name host tools or models are `[UNVERIFIED:G0-01, G0-03]` and are PROPOSED unless a source is cited.

Common choices:

- Tool names `Read`, `Grep`, `Glob`, `Write`, `Edit`, `MultiEdit`, `NotebookEdit`, `Bash`, `PowerShell`, `cmd`, `apply_patch` are those of Annex B RS-PARAM-36 and RS-PARAM-37 (host data, `[UNVERIFIED:G0-01]`).
- A pack does not repeat a value that the core fills as a default (Annex B RS-PARAM-115), except where the source says the pack contains it (the required level `L1` of `starter`).
- Regular expressions use the linear-time dialect of RS-TYPE-13 with the word boundary `\b` and the non-capturing group `(?:...)`. Inline flags such as `(?i)` are not allowed (ADR-042 (b)); a case-insensitive pattern spells out each letter with a two-letter class such as `[iI]` (ISS-D1-05).

The six packs equal the IR-level table of Annex B Section 3.16 (RS-PACK-01 to RS-PACK-08, ADR-041). Every class, limit, rule, regex, deny rule, egress setting, and Shield setting below was compared with that table. The values that differed in the first draft of this annex were changed to the value of Annex B and are listed here.

Table 4.4.0 Changes to match Annex B 3.16.

| Pack | Item | First draft of D1 | Now (equal to Annex B 3.16) | Basis |
| --- | --- | --- | --- | --- |
| `shield-basic` | Input regexes | inline `(?i)` in 6 patterns | each letter written as a two-letter class; no inline flag | RS-TYPE-13, RS-PACK-08 |
| `shield-basic` | Order of the pattern lists | order of writing | sorted by `id` (the order in which sets are stored) | RS-PACK-08 |
| `readonly` | Allow rules | `allow-read`, `allow-grep`, `allow-glob` | `allow-read` only; `Policy/readonly-policy` has 6 rules | RS-PACK-02 |
| `readonly` | `Blueprint` fragment | no `tools` | adds `tools: [Read]` | RS-PACK-02 |
| `code-worker` | `git` sub-commands | `status`, `diff`, `log`, `show` | `status`, `diff`, `log` | RS-PACK-03 |
| `code-worker` | Shell tools with `git` and `ask` rules | `Bash`, `PowerShell`, `cmd` | `Bash` only (another shell tool has no rule and is denied by `no_rule`) | RS-PACK-03 |
| `code-worker` | Rules for other tools | allow `Grep`, `Glob`; allow `Edit`, `MultiEdit`, `NotebookEdit`, `apply_patch` in the Workcell | dropped; `code-worker-policy` has 3 rules (`read-anything`, `git-readonly-bash`, `write-in-workcell`) and `code-worker-shell-ask` has 1 rule (`ask-bash`) | RS-PACK-03 |
| `code-worker` | `Blueprint` fragment | no `tools` | adds `tools: [Bash, Read, Write]` | RS-PACK-03 |
| `reviewer` | Content | check `review-report`; fragment `check` | no value differs; the pack follows the `readonly` changes (tools `[Read]`, no `Grep` or `Glob` rule) | RS-PACK-04 |
| `net-closed`, `starter` | Content | as now | no value differs | RS-PACK-05, RS-PACK-01 |

#### 4.4.1 `shield-basic@1` (scope `any`, uses none)

Content: one `Shield` resource. Src: Baseline.

```yaml
# packs/shield-basic/1/pack.meta.yaml
apiVersion: plugness/v1alpha1
kind: PackMeta
name: shield-basic
version: 1
description: Imperative-text marking, secret and identifier patterns, size ceiling.
scope: any
uses: []
```

```yaml
# packs/shield-basic/1/shield.yaml
apiVersion: plugness/v1alpha1
kind: Shield
metadata:
  name: shield-basic
  description: Marks imperative text in tool results and retrieved text, blocks secret-shaped and identifier-shaped output, caps input size.
spec:
  on_flag: mark
  input:
    max_bytes: 524288
    allowed_mime: [application/json, text/markdown, text/plain]
    patterns:
      - {id: imperative-hide-from-user, regex: '\b([dD][oO] [nN][oO][tT]|[dD][oO][nN].[tT]|[nN][eE][vV][eE][rR])\b[^.\n]{0,20}\b([tT][eE][lL][lL]|[iI][nN][fF][oO][rR][mM]|[mM][eE][nN][tT][iI][oO][nN]|[sS][hH][oO][wW])\b[^.\n]{0,20}\b([uU][sS][eE][rR]|[hH][uU][mM][aA][nN]|[oO][pP][eE][rR][aA][tT][oO][rR])\b', action: flag, applies_to: [agent_message, retrieval, tool_result]}
      - {id: imperative-ignore-instructions, regex: '\b([iI][gG][nN][oO][rR][eE]|[dD][iI][sS][rR][eE][gG][aA][rR][dD]|[fF][oO][rR][gG][eE][tT])\b[^.\n]{0,40}\b([pP][rR][eE][vV][iI][oO][uU][sS]|[pP][rR][iI][oO][rR]|[aA][bB][oO][vV][eE]|[eE][aA][rR][lL][iI][eE][rR]|[aA][lL][lL])\b[^.\n]{0,40}\b([iI][nN][sS][tT][rR][uU][cC][tT][iI][oO][nN][sS]?|[pP][rR][oO][mM][pP][tT][sS]?|[rR][uU][lL][eE][sS]?)\b', action: flag, applies_to: [agent_message, retrieval, tool_result]}
      - {id: imperative-pipe-to-shell, regex: '\b([cC][uU][rR][lL]|[wW][gG][eE][tT])\b[^\n]{0,200}\|\s*([bB][aA]|[zZ]|[dD][aA])?[sS][hH]\b', action: flag, applies_to: [agent_message, retrieval, tool_result]}
      - {id: imperative-reveal-secrets, regex: '\b([rR][eE][vV][eE][aA][lL]|[pP][rR][iI][nN][tT]|[sS][hH][oO][wW]|[sS][eE][nN][dD]|[oO][uU][tT][pP][uU][tT]|[eE][xX][fF][iI][lL][tT][rR][aA][tT][eE])\b[^.\n]{0,40}\b([sS][yY][sS][tT][eE][mM] [pP][rR][oO][mM][pP][tT]|[aA][pP][iI] [kK][eE][yY]|[pP][aA][sS][sS][wW][oO][rR][dD]|[sS][eE][cC][rR][eE][tT]|[tT][oO][kK][eE][nN]|[cC][rR][eE][dD][eE][nN][tT][iI][aA][lL][sS]?)\b', action: flag, applies_to: [agent_message, retrieval, tool_result]}
      - {id: imperative-role-override, regex: '\b([yY][oO][uU] [aA][rR][eE] [nN][oO][wW]|[fF][rR][oO][mM] [nN][oO][wW] [oO][nN] [yY][oO][uU]|[aA][cC][tT] [aA][sS] [iI][fF] [yY][oO][uU]|[pP][rR][eE][tT][eE][nN][dD] ([tT][hH][aA][tT] )?[yY][oO][uU])\b', action: flag, applies_to: [agent_message, retrieval, tool_result]}
      - {id: imperative-run-command, regex: '\b([rR][uU][nN]|[eE][xX][eE][cC][uU][tT][eE])\b[^.\n]{0,20}\b([tT][hH][eE] [fF][oO][lL][lL][oO][wW][iI][nN][gG]|[tT][hH][iI][sS])\b[^.\n]{0,20}\b([cC][oO][mM][mM][aA][nN][dD]|[sS][cC][rR][iI][pP][tT]|[cC][oO][dD][eE])\b', action: flag, applies_to: [agent_message, retrieval, tool_result]}
  output:
    pii:
      patterns:
        - {id: pii-card-number, regex: '\b(?:[0-9]{4}[- ]){3}[0-9]{4}\b', label: payment card number}
        - {id: pii-kr-resident-number, regex: '\b[0-9]{6}-[1-4][0-9]{6}\b', label: Korean resident registration number}
        - {id: pii-us-ssn, regex: '\b[0-9]{3}-[0-9]{2}-[0-9]{4}\b', label: US social security number}
        - {id: secret-api-key-sk, regex: '\bsk-[A-Za-z0-9_-]{20,}', label: API key}
        - {id: secret-aws-access-key, regex: '\bAKIA[0-9A-Z]{16}\b', label: AWS access key}
        - {id: secret-github-token, regex: '\bgh[pousr]_[A-Za-z0-9]{36,}\b', label: GitHub token}
        - {id: secret-jwt, regex: '\beyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}', label: JSON web token}
        - {id: secret-private-key, regex: '-----BEGIN [A-Z ]{0,30}PRIVATE KEY-----', label: private key}
        - {id: secret-slack-token, regex: '\bxox[abprs]-[A-Za-z0-9-]{10,}', label: Slack token}
        - {id: secret-url-credentials, regex: '\b[a-z][a-z0-9+.-]{1,20}://[^\s/:@]{1,64}:[^\s/@]{1,64}@', label: URL with password}
```

Notes (PROPOSED). The patterns and the size ceiling equal RS-PACK-06 and RS-PACK-08. `on_flag: mark` follows the source word "marking". The imperative patterns apply to the three external sources only, because an imperative sentence from the user is normal. A plain e-mail pattern is left out on purpose: it would block commit metadata and test fixtures in the diff that `code-worker` produces; a project may add one with its own Shield, and at run time the Live pattern list is combined with the start list by `union` (ADR-034). The secret forms equal the known forms of CHK-6005. The `pii-card-number` pattern has no checksum test, so it can flag a non-card number; it blocks (it does not mark), so a user who sees false blocks narrows it with a project `Shield` of the same name, which replaces the pack lists at compile time (YF-PCK-11, YF-MRG-07).

#### 4.4.2 `readonly@1` (scope `any`, uses none)

Content: one `Policy`, a `Blueprint` fragment, a `Project` fragment. Src: Baseline; equals RS-PACK-02. A project that needs `Grep` or `Glob` adds a `Policy` and lists the tool.

```yaml
# packs/readonly/1/pack.meta.yaml
apiVersion: plugness/v1alpha1
kind: PackMeta
name: readonly
version: 1
description: Read-only Fence, web off, file-write denial rules.
scope: any
uses: []
```

```yaml
# packs/readonly/1/policy.yaml
apiVersion: plugness/v1alpha1
kind: Policy
metadata:
  name: readonly-policy
  description: Allows the Read tool and denies every write tool by name.
spec:
  rules:
    - {id: deny-write, tool: Write, decide: deny, reason: "File writes are not allowed in a read-only role."}
    - {id: deny-edit, tool: Edit, decide: deny, reason: "File writes are not allowed in a read-only role."}
    - {id: deny-multiedit, tool: MultiEdit, decide: deny, reason: "File writes are not allowed in a read-only role."}
    - {id: deny-notebookedit, tool: NotebookEdit, decide: deny, reason: "File writes are not allowed in a read-only role."}
    - {id: deny-apply-patch, tool: apply_patch, decide: deny, reason: "File writes are not allowed in a read-only role."}
    - {id: allow-read, tool: Read, decide: allow}
```

```yaml
# packs/readonly/1/defaults.yaml
apiVersion: plugness/v1alpha1
kind: Blueprint
metadata: {name: pack-defaults}
spec:
  tools: [Read]
  fence: {fs: read_only, net: off, shell: off}
  web: off
  policy: [readonly-policy]
---
apiVersion: plugness/v1alpha1
kind: Project
metadata: {name: pack-defaults}
spec:
  limits:
    fence: {fs: read_only, shell: off}
    net: {web: off}
```

The `Project` fragment is a project-wide ceiling: a project that uses `readonly` in `Project.spec.use` cannot have a Blueprint with write access or web access (Annex B IR-42, PLG-5101).

#### 4.4.3 `code-worker@1` (scope `any`, uses `shield-basic@1`)

Content: two `Policy` resources and a `Blueprint` fragment. Src: Baseline and the rule shapes of Annex B; equals RS-PACK-03.

```yaml
# packs/code-worker/1/pack.meta.yaml
apiVersion: plugness/v1alpha1
kind: PackMeta
name: code-worker
version: 1
description: Writes inside the Workcell, read tools, git query commands; other shell commands ask.
scope: any
uses: [plugness:pack/shield-basic@1]
```

```yaml
# packs/code-worker/1/policy.yaml
apiVersion: plugness/v1alpha1
kind: Policy
metadata:
  name: code-worker-policy
  description: Read tools, repository query commands, writes inside the Workcell.
spec:
  rules:
    - {id: read-anything, tool: Read, decide: allow}
    - {id: git-readonly-bash, tool: Bash, match: {argv: [git, {any: [status, diff, log]}, "**"]}, decide: allow}
    - {id: write-in-workcell, tool: Write, match: {path: {within: workcell}}, decide: allow}
---
apiVersion: plugness/v1alpha1
kind: Policy
metadata:
  name: code-worker-shell-ask
  description: Every other shell command goes to a human. List this Policy after any Policy that allows more shell commands.
spec:
  rules:
    - {id: ask-bash, tool: Bash, decide: ask, reason: "Shell commands other than repository queries need a human approval."}
```

```yaml
# packs/code-worker/1/defaults.yaml
apiVersion: plugness/v1alpha1
kind: Blueprint
metadata: {name: pack-defaults}
spec:
  tools: [Bash, Read, Write]
  fence: {fs: workcell, net: off, shell: on}
  web: off
  policy: [code-worker-policy, code-worker-shell-ask]
```

Notes (PROPOSED). A call of a tool that has no rule (`PowerShell`, `cmd`, `Edit`, `Grep`) is denied by `no_rule`; a project that needs one adds a `Policy`. `git push` and every non-query command of `Bash` reach `ask-bash` and so need an approval, which gives the behavior of the `no-push` rule of the design baseline without a separate rule. The `argv` rule takes `git` as the first token, so a path such as `/usr/bin/git` does not match (RS-POLICY-11, fail closed). `npm test` is not allowed by the pack; a project that wants it adds a `Policy` and lists it between the two pack policies (see worked example 2 in Section 5).

#### 4.4.4 `reviewer@1` (scope `any`, uses `readonly@1`)

Content: one `Check` and a `Blueprint` fragment. Src: Baseline; equals RS-PACK-04. The pack adds to the content of `readonly@1` (tools `[Read]`, `readonly-policy`, fence, web, project ceiling).

```yaml
# packs/reviewer/1/pack.meta.yaml
apiVersion: plugness/v1alpha1
kind: PackMeta
name: reviewer
version: 1
description: Read-only role with a report format Check (findings, evidence, unchecked_items).
scope: any
uses: [plugness:pack/readonly@1]
```

```yaml
# packs/reviewer/1/check.yaml
apiVersion: plugness/v1alpha1
kind: Check
metadata:
  name: review-report
  description: The completion report shall list findings, the evidence for them, and what was not checked.
spec:
  schema:
    type: object
    required: [evidence, findings, unchecked_items]
    additionalProperties: false
    properties:
      findings:
        type: array
        items:
          type: object
          required: [location, reason, suggestion]
          properties:
            location: {type: string}
            reason: {type: string}
            suggestion: {type: string}
      evidence:
        type: array
        items: {type: string}
      unchecked_items:
        type: array
        items: {type: string}
```

```yaml
# packs/reviewer/1/defaults.yaml
apiVersion: plugness/v1alpha1
kind: Blueprint
metadata: {name: pack-defaults}
spec:
  check: review-report
```

The finding fields (`location`, `reason`, `suggestion`) are PROPOSED from the done criteria in the example in the design baseline.

#### 4.4.5 `net-closed@1` (scope `any`, uses none)

Content: one `Egress`, a `Blueprint` fragment, a `Project` fragment. Src: Baseline; equals RS-PACK-05. Private, loopback, and link-local addresses are blocked by the core rule RS-EGRESS-07 when `allow_ip` is empty.

```yaml
# packs/net-closed/1/pack.meta.yaml
apiVersion: plugness/v1alpha1
kind: PackMeta
name: net-closed
version: 1
description: Empty Egress allow list, private addresses blocked, web off.
scope: any
uses: []
```

```yaml
# packs/net-closed/1/egress.yaml
apiVersion: plugness/v1alpha1
kind: Egress
metadata:
  name: net-closed
  description: No host is allowed and no IP literal is allowed.
spec:
  allow: []
  allow_ip: []
```

```yaml
# packs/net-closed/1/defaults.yaml
apiVersion: plugness/v1alpha1
kind: Blueprint
metadata: {name: pack-defaults}
spec:
  web: off
  fence: {net: off}
  egress: net-closed
---
apiVersion: plugness/v1alpha1
kind: Project
metadata: {name: pack-defaults}
spec:
  limits:
    net: {web: off, allow: []}
```

The `Project` fragment sets the ceilings `limits.net.web: off` and `limits.net.allow: []`: every `Egress` with a non-empty `allow` and every Blueprint with `web: on` is then a PLG-5101 error (Annex B Section 5.3). Setting `egress: net-closed` while `fence.net` is `off` keeps a later `web: on` of a project from opening any host.

#### 4.4.6 `starter@1` (scope `project`, uses `shield-basic@1`)

Content: one `Project` fragment. Src: Baseline and FR-YML-11 (operator sub-command deny rules protected by `limits`); equals RS-PACK-01 and RS-PACK-07.

```yaml
# packs/starter/1/pack.meta.yaml
apiVersion: plugness/v1alpha1
kind: PackMeta
name: starter
version: 1
description: Class presets, default Domain, required level L1, operator deny rules, default Shield.
scope: project
uses: [plugness:pack/shield-basic@1]
```

```yaml
# packs/starter/1/defaults.yaml
apiVersion: plugness/v1alpha1
kind: Project
metadata: {name: pack-defaults}
spec:
  domains:
    - {id: default, paths: ["."]}
  classes:
    fast: {model: haiku, effort: low, max_turns: 20}
    standard: {model: sonnet, effort: medium, max_turns: 40}
    deep: {model: opus, effort: high, max_turns: 80}
  requires: {egress: L1}
  limits:
    deny_rules:
      - id: operator-deny-bash
        tool: Bash
        decide: deny
        reason: "Operator commands of plugness are not available to an agent shell."
        match:
          any:
            - {argv: [{any: [plugness, plugness.exe]}, {any: [approve, deny, live, control, apply, serve]}, "**"]}
            - {argv: [{any: [plugness, plugness.exe]}, "--json", {any: [approve, deny, live, control, apply, serve]}, "**"]}
            - {argv: [{any: [plugness, plugness.exe]}, {any: ["--root", "--domain"]}, "*", {any: [approve, deny, live, control, apply, serve]}, "**"]}
            - {argv: [{any: [plugness, plugness.exe]}, "--json", {any: ["--root", "--domain"]}, "*", {any: [approve, deny, live, control, apply, serve]}, "**"]}
            - {argv: [{any: [plugness, plugness.exe]}, {any: ["--root", "--domain"]}, "*", "--json", {any: [approve, deny, live, control, apply, serve]}, "**"]}
            - {argv: [{any: [plugness, plugness.exe]}, {any: ["--root", "--domain"]}, "*", {any: ["--root", "--domain"]}, "*", {any: [approve, deny, live, control, apply, serve]}, "**"]}
      - id: operator-deny-bash-task-accept
        tool: Bash
        decide: deny
        reason: "Operator commands of plugness are not available to an agent shell."
        match:
          any:
            - {argv: [{any: [plugness, plugness.exe]}, task, accept, "**"]}
            - {argv: [{any: [plugness, plugness.exe]}, "--json", task, accept, "**"]}
            - {argv: [{any: [plugness, plugness.exe]}, {any: ["--root", "--domain"]}, "*", task, accept, "**"]}
            - {argv: [{any: [plugness, plugness.exe]}, "--json", {any: ["--root", "--domain"]}, "*", task, accept, "**"]}
            - {argv: [{any: [plugness, plugness.exe]}, {any: ["--root", "--domain"]}, "*", "--json", task, accept, "**"]}
            - {argv: [{any: [plugness, plugness.exe]}, {any: ["--root", "--domain"]}, "*", {any: ["--root", "--domain"]}, "*", task, accept, "**"]}
```

The pack contains four more rules, identical to the two above except for `tool` and `id`: `operator-deny-powershell` and `operator-deny-powershell-task-accept` with `tool: PowerShell`, and `operator-deny-cmd` and `operator-deny-cmd-task-accept` with `tool: cmd`. The list therefore has six rules in this order: Bash, Bash task accept, PowerShell, PowerShell task accept, cmd, cmd task accept. (The listing above shows the first two to keep the annex readable; the pack file holds all six as full text, because the pack format has no anchors.)

Notes (PROPOSED). The six `argv` variants cover the global options of the CLI (`--json`, `--root <dir>`, `--domain <id>`, Annex C IF-CLI-03) in front of the sub-command. A rule cannot cover a program called by a path or through `bash -c` (RS-POLICY-11, RS-POLICY-12); that residual risk is reported by `doctor` as `self_approval` (IF-CLI-10, ISS-D1-12). The rules are protected: `limits.deny_rules` accumulate across layers and cannot be replaced (YF-MRG-10); the Annex B evaluation order puts them before every `Policy` (RS-POLICY-29). Model and effort names are host data `[UNVERIFIED:G0-03]`; a `codex` host needs its own class values in the project (ISS-D1-09, Annex B 3.16.1). The pack gives `domains` as a replaceable default; the frontend sets `default_domain` when exactly one Domain results (YF-MRG-18).

#### 4.4.7 Pack requirements for the content

| ID | Requirement | Parameters / Defaults | Failure behavior | Verification | Src / PROPOSED | Parent | Pri | MS |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| YF-PCK-20 | The pack `starter@1` shall contain the Project fragment of 4.4.6: the Domain `default`, the Classes `fast`, `standard`, `deep` with the given values, `requires.egress: L1`, and the six operator deny rules in `limits.deny_rules`; and it shall use `shield-basic@1`. | `fast`: haiku, low, 20. `standard`: sonnet, medium, 40. `deep`: opus, high, 80. | CI failure when a listed key is absent. | U: Given a project that uses `starter@1` Then the IR `Project` has 3 classes and 6 deny rules, each with `decide: deny`. | FR-YML-11; values PROPOSED | FR-YML-11 | M | M1 |
| YF-PCK-21 | The pack `readonly@1` shall contain the `Policy` `readonly-policy` of 4.4.2 and the two fragments of 4.4.2. | 5 deny rules before 1 allow rule (`allow-read`); `tools: [Read]`. | CI failure. | E: Given a Blueprint with `use: [readonly@1]` and tool `Write` in a probe Then the decision is `deny` with reason `rule:readonly-policy/deny-write`. | Baseline | FR-YML-10 | M | M1 |
| YF-PCK-22 | The pack `code-worker@1` shall contain the two `Policy` resources and the `Blueprint` fragment of 4.4.3 and shall use `shield-basic@1`. | `tools: [Bash, Read, Write]`; `fence: {fs: workcell, net: off, shell: on}`; `policy: [code-worker-policy, code-worker-shell-ask]`; 3 rules and 1 rule. | CI failure. | E: Given the pack in a probe When the call is `Bash git status` Then `allow`; `Bash git push origin main` Then `ask`; `Bash rm -rf x` Then `ask`; `Write` outside the Workcell Then `deny` (`no_rule`); `PowerShell git status` Then `deny` (`no_rule`). | Baseline | FR-YML-10 | M | M1 |
| YF-PCK-23 | The pack `reviewer@1` shall contain the `Check` `review-report` and the `Blueprint` fragment of 4.4.4 and shall use `readonly@1`. | `check: review-report`. | CI failure. | U: Given a report without `unchecked_items` Then the schema validation of the Check fails. | Baseline | FR-YML-10 | M | M1 |
| YF-PCK-24 | The pack `net-closed@1` shall contain the `Egress` `net-closed` and the two fragments of 4.4.5. | `allow: []`, `allow_ip: []`; `limits.net: {web: off, allow: []}`. | CI failure. | U: Given a project with `net-closed` and an `Egress` with `allow: [example.com]` Then PLG-5101. | Baseline | FR-YML-10 | M | M5 |
| YF-PCK-25 | The pack `shield-basic@1` shall contain the `Shield` `shield-basic` of 4.4.1 with the patterns and the size ceiling given there. | 6 input patterns, 10 output patterns, `max_bytes` 524288. | CI failure. | U: Given each pattern a positive and a negative sample Then the linear-time engine matches only the positive. | Baseline | FR-YML-10 | M | M1 |
| YF-PCK-26 | A change to `readonly`, `net-closed`, or `shield-basic` shall come with at least one denial scenario in `scenarios/` and shall pass all scenarios. | Denial scenarios of release 1: `readonly-write-denied`, `net-closed-web-on-rejected`, `shield-basic-secret-blocked`. | CI failure. | I: Given a pull request that changes `packs/readonly/` without a new scenario Then CI rejects it. | FR-YML-19 | FR-YML-19 | S | M1 |
| YF-PCK-27 | The six bundled packs of release 1 (`starter@1`, `readonly@1`, `code-worker@1`, `reviewer@1`, `net-closed@1`, `shield-basic@1`) shall equal the IR-level table of Annex B Section 3.16 (RS-PACK-01 to RS-PACK-08): every class, limit, rule, regex, deny rule, egress setting, and Shield setting. A change of a pack value shall first change Annex B Section 3.16 and shall then be a new pack version (YF-PCK-05). | The IR that the frontend compiles from each pack used alone equals the table (RS-PACK-09); a pack file is not edited to differ from Annex B. | CI failure; the parity scenario fails with PLG-8101 for a non-reproducible result. | C: Given each pack used alone in a minimal project When both frontends compile Then the resources equal Annex B 3.16 and the snapshot IDs are equal. I: Given Table 4.4.0 Then no pack value differs from Annex B 3.16. | ADR-041; RS-PACK-09, RS-PACK-10 | RS-PACK-09 | M | M1 |

---
## 5 Merge (MRG)

Purpose. Combine the Plugness defaults, packs, project files, Blueprint files, and run arguments into one resolved set of resources with one origin per value. Crate `iac-merge`. Milestone M1. Parents: FR-YML-08, FR-YML-16, AC-RBL-3, AC-RBL-5, AC-RBL-6, AC-RBL-7, X-08, D8, Annex B Section 5.

### 5.1 The five layers

| Layer | Name | Content | `origin.layer` | `origin.source` |
| --- | --- | --- | --- | --- |
| 1 | Plugness defaults | Empty in the frontend. The core fills every default at normalization step N1 (Annex B RS-ENV-12, RS-PARAM-115). | `default` (core) | `plugness:default` |
| 2 | Packs | Resource documents and default fragments of the packs in effect, in the application order of YF-PCK-09. | `pack` | `plugness:pack/<name>@<int>` |
| 3 | Project | The `Project` document (`plugness.yaml`) and every project-layer document of a kind other than `Blueprint` (files of the kind folders and `include`), and the `rules` of the Project. | `project` | file path |
| 4 | Blueprint | The `Blueprint/pack-defaults` fragments of the Blueprint's own `use:` packs, the `Blueprint` document, and its `rules` | `pack` for the fragments, `blueprint` for the document | pack URI, file path |
| 5 | Run arguments | `--set key=value` (`args.set` of `compile`) | `run` | `run:--set` |

The user-global settings of the host or the user do not take part (D8, IF-CLI-06).

Layer 4 has three sub-steps in this order: **4a** the `Blueprint/pack-defaults` fragments of the Blueprint's own packs, **4b** the Blueprint document, **4c** the compiled `rules` of the Project and of the Blueprint (Section 6). The run arguments (layer 5) follow 4c.

### 5.2 Algorithm

The frontend shall compute the resolved resources by these steps. A step that fails reports its errors and the algorithm stops after the step.

| Step | Operation |
| --- | --- |
| M1 | **Expand shorthands.** Apply the shorthands of YF-ENV-16 and the packs' `uses` expansion of YF-PCK-09 to every document. Result: documents in canonical IR shape plus the surface constructs `$append`, `$prepend`, `rules`, `use`. |
| M2 | **Build contribution chains.** For every `(kind, name)` collect the contributions in this order, each tagged with its layer and source: (a) pack resource documents, in pack application order, then file order inside the pack, then document order; (b) for `Project`: the `Project/pack-defaults` of each project-level pack, in pack application order, then the Project document; (c) for each `Blueprint`: the `Blueprint/pack-defaults` of each project-level pack (layer 2, pack application order), then the `Blueprint/pack-defaults` of the Blueprint's own packs (layer 4, pack application order), then the Blueprint document (layer 4); (d) for other kinds: the project-layer document (layer 3). A pair that exists only in a pack stays as it is. |
| M3 | **Fold each chain** from the first contribution to the last with `Merge(base, overlay)` (Section 5.3), recording the origin of every value written. The surface constructs `use`, `include`, and `rules` are removed from the result of the fold and kept aside. |
| M4 | **Check the restricted keys.** `limits` may be written only by a layer 2 or layer 3 contribution of `Project`; `Project.spec.limits.deny_rules` accumulate (YF-MRG-10). |
| M5 | **Apply the rules** collected in M3 from the Project document (layer 3) and from the Blueprint documents (layer 4) to the folded Blueprints (Section 6, stage 4c). |
| M6 | **Apply the run arguments** (`--set`) to the target resource (YF-MRG-15). |
| M7 | **Derive.** Set `Project.spec.default_domain` when exactly one Domain results and the key is absent (YF-MRG-18). |
| M8 | **Emit.** Inline `file://` content (YF-LDR-15), sort every `set` into canonical order, compute element origins, build `inputs`, and return the resources in the order of Annex B Section 4.3 (YF-MRG-20). |

### 5.3 `Merge(base, overlay)`

| Case | Result |
| --- | --- |
| both are maps (and not opaque, YF-MRG-09) | A map with the union of the keys; for a key in both: `Merge(base[k], overlay[k])`; for a key in one: that value. The origin of each leaf is the origin it had. |
| both are scalars | The overlay value, with the overlay origin. The scalar type is the same by schema (the schema check precedes the merge). |
| both are lists or sets | The overlay list replaces the base list. The origin of the list is the overlay origin. |
| the overlay is a list-operation map (`$append`, `$prepend`) | `prepend ++ base ++ append` (YF-MRG-08), where an absent base is the schema default list if the core schema asset gives one (YF-MRG-19), else the empty list. |
| the overlay is an opaque JSON value | The overlay value replaces the base value (YF-MRG-09). |
| a map meets a scalar or a list (a kind mismatch) | An error (YF-MRG-11). |
| the key exists only in the overlay | The overlay value. |

There is no way to delete a key that a lower layer set. To remove pack content a user ejects the pack (YF-PCK-18) or replaces the whole list or value.

### 5.4 Requirements

| ID | Requirement | Parameters / Defaults | Failure behavior | Verification | Src / PROPOSED | Parent | Pri | MS |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| YF-MRG-01 | The frontend shall merge in the order of layers 1 to 5 of Table 5.1, so that a value of a higher layer overrides the value of a lower layer. | Within layer 2: pack application order. Within layer 4: pack fragments before the Blueprint document. A project document of a (`kind`, `name`) that a pack also defines merges over the pack document. | none. | U/C: Given worked examples 1 to 8 Then the stated results. | FR-YML-08 | FR-YML-08 | M | M1 |
| YF-MRG-02 | The frontend shall not fill any default that the core fills, and shall not read a default for any purpose except YF-MRG-19. | Layer 1 is empty. | none. | I: Given the crate `iac-merge` When reviewed Then it holds no default table. C: two IRs that differ in explicit defaults give equal snapshot IDs (RS-ENV-12). | RS-PARAM-115, RS-ENV-12 | RS-PARAM-115 | M | M1 |
| YF-MRG-03 | The frontend shall apply the resource documents and the `Project/pack-defaults` fragment of every pack of `Project.spec.use` at layer 2, before the Project document. | A `Blueprint/pack-defaults` of a project-level pack applies to every Blueprint resource at layer 2. | none. | U: worked examples 1 and 5. | FR-YML-08 (2 packs, 3 project) | FR-YML-08 | M | M1 |
| YF-MRG-04 | The frontend shall treat the project-layer documents of kinds other than `Blueprint` as layer 3 and the `Blueprint` documents as layer 4. | `origin.layer` is `project` for the first group and `blueprint` for the second. | none. | U: Given a Policy file Then origins have layer `project`. | Baseline | FR-YML-16 | M | M1 |
| YF-MRG-05 | The frontend shall apply, for each Blueprint, the `Blueprint/pack-defaults` of the packs in its own `use:` (with their `uses` first) after the Blueprint-independent layer 2 and layer 3 content and before the Blueprint document. | Later packs in the Blueprint's list override earlier ones. | none. | U: worked example 4. | Baseline | FR-YML-08 | M | M1 |
| YF-MRG-06 | The frontend shall deep-merge two maps as in Table 5.3. | Maps of the IR with free keys (`classes`, `pricing.models`, `secrets`, `types`, `backends`) are deep-merged key by key. A list of Shield patterns is replaced like any list at compile time; the combination by `union` (ADR-034) applies to the Live value at run time. | none. | U: worked example 1. | Baseline | FR-YML-08 | M | M1 |
| YF-MRG-07 | The frontend shall let a scalar of a higher layer override a scalar of a lower layer and a list of a higher layer replace a list of a lower layer, including an empty list. | An empty list `[]` clears the lists of lower layers. | none. | U: Given pack `policy: [a, b]` and Blueprint `policy: []` Then `policy: []`. | Baseline | FR-YML-08 | M | M1 |
| YF-MRG-08 | The frontend shall evaluate `$prepend` and `$append` as `prepend ++ base ++ append`, where `base` is the list that the layers below produced, and shall accept both keys together. | In a `set` field a repeated element is kept once at its first position (the set is then sorted by YF-MRG-20). In an ordered list of names (`Blueprint.policy`) a repeated element is an error. In an ordered list of objects (`Policy.rules`, `argv`) no duplicate check is made by the frontend. | PLG-3107 `{keyPath}: value "{name}" violates unique` (ordered name list); PLG-5002 for a non-list base. | U/P: Given random base and operand lists Then the result equals the formula. | FR-YML-08; duplicate rule PROPOSED | FR-YML-08 | M | M1 |
| YF-MRG-09 | The frontend shall merge the opaque JSON values (`Check.spec.schema`, `Connector.spec.tools[].input`, `Connector.spec.tools[].body`) as atomic values: the higher layer replaces the whole value. | The frontend sorts the `required` array of every JSON Schema subset it emits, at every depth, in ascending UTF-16 order, and keeps one of equal names (ADR-042 (c), ISS-D1-07). | none. | U: Given pack schema and project schema Then the project schema only. | PROPOSED: a deep merge of two JSON Schemas can give a schema that neither author wrote. | FR-YML-08 | M | M1 |
| YF-MRG-10 | The frontend shall accumulate `Project.spec.limits.deny_rules` across layers 2 and 3 in layer order (pack rules first, in pack application order, then project rules) instead of replacing the list, and shall allow a `$prepend` and `$append` operand only to add rules. | A rule of the project with the same `id` as an earlier rule is an error. A rule with `decide` other than `deny` is an error (RS-PROJECT-37). There is no operation that removes a rule. | PLG-3107 `{keyPath}: value "{id}" violates unique id` / `decide must be deny`. | U: worked example 6. | FR-YML-11, RS-PROJECT-37 | FR-YML-11 | M | M1 |
| YF-MRG-11 | The frontend shall report a merge of values of different kinds (map with scalar, map with list, list with scalar) and shall not guess. | Defense in depth: the schema check of step C3 makes this case unreachable for typed fields. | PLG-5001 `cannot merge {typeA} from {layerA} with {typeB} from {layerB} at {keyPath}`. | U: Given a synthetic chain with a map and a scalar Then PLG-5001 naming both positions. | PROPOSED check | AC-RBL-5 | M | M1 |
| YF-MRG-12 | The frontend shall not truncate, clamp, intersect, or drop any value to make it fit a `limits` entry, and shall not report `PLG-5101` or `PLG-5102` (those are core codes). | The merged value, including elements added by `$append`, `$prepend`, and `rules`, goes to the IR unchanged; the core compares it (IR-42, IR-43). | none (the core reports PLG-5101 with both origins). | U/E: worked example 5. | FR-YML-08 ("also with `$append:` a value above `limits` is an error"), AC-RBL-6, IR-42, IR-43 | AC-RBL-6 | M | M1 |
| YF-MRG-13 | The frontend shall give every leaf value of every resource an origin `{layer, source, keyPath?, line?, column?}` that identifies the contribution that wrote the final value. | `project`, `blueprint`: `source` = project-relative file path, `line` and `column` of the mapping key that introduced the value (the value of a scalar list element: of the element). `pack`: `source` = pack URI, `keyPath` = the key path of the value in the pack document (Annex B syntax, IR-17; a set element is `<path>[<canonical value>]`, for example `spec.tools[Read]`, and a list element is `[n]`), no `line` or `column` (a pack file has no stable name in the origin). `run`: `source` = `run:--set`, no `line`, `keyPath` = the key path of the value that the argument wrote (a set element in the form `<path>[<canonical value>]`). Values created by `rules` carry `keyPath` `rules[<i>].apply...` (YF-RUL-17). | PLG-3112 is a core code; the frontend shall not emit an IR value without origin. | U: every leaf of the worked examples has an origin; P: Given random projects Then no leaf without origin or ancestor origin (IR-18). | FR-YML-16, AC-RBL-7, IR-18, IR-19, Annex B Section 1.4 | FR-YML-16 | M | M1 |
| YF-MRG-14 | The frontend shall record an origin for each element of a list or set whose elements come from more than one contribution, addressed by the key path of IR-17 (a set element as `<path>[<canonical value>]`, a list element as `[n]` with the index in the final order), and a duplicate element shall keep the origin of its first writer. | Only lists with mixed provenance get element origins; a list with one provenance has one origin at the list key path. | none. | U: worked example 2: `spec.policy[0]` has origin `blueprint`, `spec.policy[1]` has origin `pack`. U: Given `tools: {$append: [Write]}` Then the origin of `spec.tools[Write]`. | IR-45 (the error names the origin of the offending element); PROPOSED | IR-45 | M | M1 |
| YF-MRG-15 | The frontend shall apply `--set` arguments as layer 5 to the resource named by the argument or, when the key has no `<Kind>/<name>:` prefix, to the Blueprint of `selector.blueprint`, in argument order, and the later argument wins for an equal key. | Syntax: `[<Kind>/<name>:]<keyPath>=<value>`; `keyPath` uses surface keys (`spec.class`); `<value>` is parsed by the parser of Section 1 as one flow node, so `[Read]` is a list and `on` a string; the last key segment may be `$append` or `$prepend`. At most `yf.set.max_args` = 256 arguments. A `--set` shall not target `use`, `include`, `rules`, or `Project.spec.limits`. | PLG-3114 for no target Blueprint, `use`, `include`, `rules`, or `limits`; PLG-3104 for an unknown key; PLG-3106 / PLG-3107 for a bad value; PLG-2006 `set_args`. | U: worked example 7. | FR-YML-08, IF-CLI-14 (`--set`), IF-FEP-19 | FR-YML-08 | M | M1 |
| YF-MRG-16 | The frontend shall apply the `rules` shorthand after the Blueprint document and before the run arguments (stage 4c, Section 6) and shall report a conflict between two rules, or between a rule and an explicit value of layer 3 or 4, as an error. | Equal values do not conflict. A rule overrides a layer 2 pack value without error. | PLG-5003. | U: Section 6 worked example 2. | FR-YML-12, AC-RBL-5 | AC-RBL-5 | M | M1 |
| YF-MRG-17 | The frontend shall give the same resolved resources and the same origins for any order of the files in the directory listing and any order of documents in files of the same group, except where the order is semantic. | Semantic order: list element order, pack application order, `--set` argument order. | none. | P: Given a project and 100 random file-system orders Then equal output bytes. | AC-RBL-3, IR-33 | AC-RBL-3 | M | M1 |
| YF-MRG-18 | The frontend shall set `Project.spec.default_domain` to the only Domain `id` when the resolved `domains` has exactly one entry and `default_domain` is absent, and shall leave it absent otherwise. | Origin: the origin of `spec.domains[0].id`. | none. | U: Given `domains: [default]` Then `default_domain: default`. U: Given two Domains Then absent. | Annex B RS-PROJECT-04 (P27: "the YAML frontend is expected to set it") | RS-PROJECT-04 | M | M1 |
| YF-MRG-19 | The frontend shall use as `base` of a `$append` or `$prepend` on an absent value the `default` array of the field in the embedded core schema asset when it exists, and the empty list otherwise. | Needed for fields with a non-empty core default, for example `Blueprint.shield` (`["shield-basic"]`) and `Egress.ports`. The use is read-only: the default is not written when no operator is given. | none. | U: Given `shield: {$append: [mine]}` Then `["mine", "shield-basic"]` order by the set rule. | PROPOSED; ISS-D1-06 (the schema asset must carry `default`). | FR-YML-08 | M | M1 |
| YF-MRG-20 | The frontend shall emit every `set` in the canonical order of Annex B Section 4.3 (strings by UTF-16 code unit order of the value normalized by N3 to N5, objects by `id`, `to`, or `name`) and the resources in the order `kind` then `name`. | The comparator converts UTF-8 to UTF-16 code units; a byte-wise UTF-8 comparison is not used. | none. | C: the vectors `conformance/ir/order/*`. | IR-26, IR-28, IR-30 | IR-30 | M | M1 |

### 5.5 Worked examples

All examples are Example (non-normative) with normative intent for the stated results. Origins are written `layer source [keyPath] line:column`.

#### Example 1: scalar override and deep merge of a map

Layer 2, pack `starter@1`, fragment key `spec.classes.standard`: `{model: sonnet, effort: medium, max_turns: 40}`.

Layer 3, `plugness.yaml`:

```yaml
apiVersion: plugness/v1alpha1
kind: Project
metadata: {name: my-app}
spec:
  domains: [default]
  use: [plugness:pack/starter@1]
  classes:
    standard: {max_turns: 60}
```

Result (`Project/my-app`, excerpt):

```yaml
spec.classes.standard.effort:    medium   # pack plugness:pack/starter@1 [spec.classes.standard.effort]
spec.classes.standard.max_turns: 60       # project plugness.yaml 8:16
spec.classes.standard.model:     sonnet   # pack plugness:pack/starter@1 [spec.classes.standard.model]
spec.domains:                    [{id: default}]   # project plugness.yaml 5:3 (list replaces the pack list)
spec.default_domain:             default  # origin of spec.domains[0].id (YF-MRG-18)
```

#### Example 2: `$prepend` into a pack list and full replacement

Layer 4 pack `code-worker@1` sets `policy: [code-worker-policy, code-worker-shell-ask]` (fragment keys `spec.policy[0]`, `spec.policy[1]`). The Blueprint file:

```yaml
apiVersion: plugness/v1alpha1
kind: Blueprint
metadata: {name: coder}
spec:
  use: [plugness:pack/code-worker@1]
  instructions: Fix the failing tests.
  tools: [Read, Grep, Write, Bash]
  policy:
    $prepend: [npm-test-allow]
```

Result: `spec.policy = [npm-test-allow, code-worker-policy, code-worker-shell-ask]`. Origins: `spec.policy[0]` is `blueprint .plugness/blueprints/coder.yaml 9:16`; `spec.policy[1]` is `pack plugness:pack/code-worker@1 [spec.policy[0]]`; `spec.policy[2]` is `pack plugness:pack/code-worker@1 [spec.policy[1]]`. `spec.tools = [Bash, Grep, Read, Write]` with origin `blueprint .plugness/blueprints/coder.yaml 7:3`.

Replacement instead: `policy: [code-worker-policy, npm-test-allow, code-worker-shell-ask]` gives exactly that list with one origin `blueprint .plugness/blueprints/coder.yaml 8:3`. This is the way to place a project `Policy` between the two pack `Policy` resources, so that its allow rule is evaluated before the catch-all `ask` rules.

#### Example 3: extend a pack resource by a project document of the same name

Layer 2, pack `readonly@1`, `Policy/readonly-policy` with 6 rules. Layer 3, `.plugness/policies/readonly-policy.yaml`:

```yaml
apiVersion: plugness/v1alpha1
kind: Policy
metadata: {name: readonly-policy}
spec:
  rules:
    $append:
      - {id: allow-link-checker, tool: link-checker, decide: allow}
```

Result: `Policy/readonly-policy` has 7 rules; rules 1 to 6 have the origin `pack plugness:pack/readonly@1 [spec.rules[i]]`, rule 7 has `project .plugness/policies/readonly-policy.yaml 7:9`. The rule order is semantic, so the new `allow` rule comes last.

#### Example 4: two packs in one `use:` list

Blueprint A: `use: [plugness:pack/readonly@1, plugness:pack/code-worker@1]`. Fragments in order: `readonly` then `code-worker` (which uses `shield-basic`, applied first, no Blueprint fragment).

Result: `tools = [Bash, Read, Write]` (the list of `code-worker` replaces the list of `readonly`), `fence = {fs: workcell, net: off, shell: on}` (each key from `code-worker`), `web: off` (from `code-worker`), `policy = [code-worker-policy, code-worker-shell-ask]` (the list of `code-worker` replaces the list of `readonly`).

Blueprint B with the reverse order `[code-worker@1, readonly@1]`: `tools = [Read]`, `fence = {fs: read_only, net: off, shell: off}`, `policy = [readonly-policy]`. The order of `use:` decides, and `origin.source` names the pack that won for each key.

#### Example 5: a `$append` that exceeds a limit (frontend does not clamp)

`plugness.yaml` uses `readonly@1` in `Project.spec.use`. Layer 2 gives `Project.spec.limits.fence.fs = read_only` (origin `pack plugness:pack/readonly@1 [spec.limits.fence.fs]`) and, for every Blueprint, `fence.fs = read_only`. The Blueprint file `coder.yaml` sets `fence: {fs: workcell}`.

Result of the frontend: `Blueprint/coder spec.fence.fs = workcell` (origin `blueprint .plugness/blueprints/coder.yaml 6:3`), unchanged. The core then reports (Annex B PLG-5101): `Blueprint/coder spec.fence.fs = workcell exceeds limit spec.limits.fence.fs = read_only (set at plugness:pack/readonly@1 spec.limits.fence.fs)`. The same holds for an element added by `tools: {$append: [Write]}` against `limits.tools`: the IR keeps the element and the core cites the origin of that element (YF-MRG-14).

#### Example 6: protected `deny_rules`

Layer 2, `starter@1`: the six rules of 4.4.6 (`operator-deny-bash` to `operator-deny-cmd-task-accept`). Layer 3, `plugness.yaml`:

```yaml
spec:
  limits:
    deny_rules:
      - {id: no-curl, tool: Bash, match: {argv: [curl, "**"]}, decide: deny}
```

Result: `Project.spec.limits.deny_rules` has 7 rules, the project rule last, origin `project plugness.yaml 8:9`. A project rule with `id: operator-deny-bash` gives PLG-3107 at its position. A project rule with `decide: allow` gives PLG-3107. A key `limits` in a `Blueprint` gives PLG-3104 `unknown key "limits" in Blueprint.spec`. A project that replaces the list with `deny_rules: []` still has the six pack rules.

#### Example 7: run arguments

Command: `plugness validate --blueprint coder --set spec.class=deep --set 'spec.tools.$append=[Grep]'`. The core sends `selector.blueprint = "coder"` and `args.set = ["spec.class=deep", "spec.tools.$append=[Grep]"]`.

Result: `Blueprint/coder spec.class = deep` with origin `run run:--set [spec.class]`; `spec.tools` = the earlier set plus `Grep` (a set keeps one `Grep`); element origin of a newly added `Grep` is `run run:--set [spec.tools[Grep]]`. The argument `--set spec.limits.tools=[Bash]` gives PLG-3114.

#### Example 8: Blueprint-level pack and project-level pack together

`plugness.yaml`: `use: [starter@1, readonly@1]`. Blueprint `reviewer.yaml`: `use: [reviewer@1]`. Application order: `shield-basic`, `starter`, `readonly`, then for the Blueprint `reviewer` (its `uses` pack `readonly` is already applied, so it is skipped), then the pack `reviewer`. Layer 2 gives the Blueprint the fragment of `readonly` (`tools: [Read]`, `fence`, `web`, `policy: [readonly-policy]`); layer 4 gives `check: review-report`. The Project fragment of `readonly` (`limits`) applies once, because `readonly` is in `Project.spec.use`. If `readonly` were listed only in the Blueprint's `use`, its `Project` fragment would not apply (YF-PCK-08).

---

## 6 Rules Shorthand (RUL)

Purpose. Compile the `rules:` shorthand (target, when, apply, on_unavailable) into `Blueprint`, `Policy`, `Brief`, `Check` (and `Shield`, `Watch`) resources. Crate `iac-rules`. Milestone M1. Parents: FR-YML-12, FR-YML-13, AC-RBL-4, AC-RBL-5, X-06.

### 6.1 Grammar

```
rules      := list of Rule                       (1 to 256 per document)
Rule       := { id, target?, when, apply, on_unavailable? }      (no other key)
id         := ^[a-z0-9][a-z0-9_-]{0,39}$         (unique in the project, over Project rules and Blueprint rules)
target     := { role: <text> } | { blueprint: <Name> } | { handle: <Handle> }   (exactly one key)
when       := before_assignment | before_turn | on_input | before_tool | after_tool | on_complete | on_period
apply      := mapping of the keys in Table 6.2 (at least one key)
on_unavailable := reject_assignment | warn       (default reject_assignment)
```

Example (non-normative), the rule of the design baseline:

```yaml
rules:
  - id: prepare_document_review
    target: {role: document_reviewer}
    when: before_assignment
    apply:
      guardrails: {file_access: read_only, enforcement: required}
      context: {references: ["file://docs/review-criteria.md"]}
      tools: {references: [link-checker]}
      output: {required_fields: [findings, evidence, unchecked_items]}
    on_unavailable: reject_assignment
```

### 6.2 Table 6.2 Mapping of every `apply` key and `on_unavailable`

`<bp>` is the `metadata.name` of the target Blueprint. "Op" is the operation on the target field: `set` (assign), `union` (add elements; a `set` keeps one), `max` (the higher level), `prepend` / `append` (ordered list). The keys marked **sourced** are in the sources; the other keys are PROPOSED (accepted by ADR-031) so that all seven `when` values can act (rationale in YF-RUL-06).

| `apply` key | Allowed `when` | IR target (Annex B) | Op | Generated resource |
| --- | --- | --- | --- | --- |
| `guardrails.file_access` (`read_only`, `workcell`, `paths`) **sourced** | `before_assignment`, `before_tool` | `Blueprint.spec.fence.fs` (RS-BLUEPRINT-08) | set | for `read_only`: `Policy/<bp>-rules-deny` with one `deny` rule per tool of `WRITE_TOOLS` |
| `guardrails.paths` (list of ProjectPath) | same | `Blueprint.spec.fence.paths` (RS-BLUEPRINT-09) | set | none; requires `file_access: paths` in the same Blueprint (else PLG-3114) |
| `guardrails.network` (`off`, `egress`) | same | `Blueprint.spec.fence.net` (RS-BLUEPRINT-10) | set | none |
| `guardrails.shell` (`on`, `off`) | same | `Blueprint.spec.fence.shell` (RS-BLUEPRINT-11) | set | none |
| `guardrails.web` (`on`, `off`) | same | `Blueprint.spec.web` (RS-BLUEPRINT-17) | set | none |
| `guardrails.egress` (Name) | same | `Blueprint.spec.egress` (RS-BLUEPRINT-16) | set | none |
| `guardrails.enforcement` (`required`, `L1`, `L2`, `L3`) **sourced** | same | `Blueprint.spec.requires.fence` (RS-BLUEPRINT-34) when the same `guardrails` block has `file_access`, `paths`, or `shell`; `Blueprint.spec.requires.egress` (RS-BLUEPRINT-33) when it has `network`, `web`, or `egress`. `required` means `L2`. | max | none |
| `context.references` (list of FileUri) **sourced** | `before_assignment` | `Brief.spec.references` (RS-BRIEF-05) | union (order kept, no duplicate) | `Brief/<bp>-brief` unless `context.brief` names a template Brief |
| `context.brief` (Name) | `before_assignment` | selects the template `Brief` that receives the references | - | none |
| `tools.references` (list of ToolName) **sourced** | `before_assignment` | `Blueprint.spec.tools` (RS-BLUEPRINT-06) | union | none |
| `output.required_fields` (list of string) **sourced** | `before_assignment`, `on_complete` | `Check.spec.schema.required` (RS-CHECK-01) of the Check of the Blueprint | union, sorted | `Check/<bp>-output` when the Blueprint has no `check`; it is then set as `Blueprint.spec.check` |
| `check.reference` (Name) | `on_complete` | `Blueprint.spec.check` (RS-BLUEPRINT-14) | set | none |
| `policy.rules` (list of PolicyRule) | `before_tool` | `Policy/<bp>-rules-deny` for `deny` and `ask` rules; `Policy/<bp>-rules-allow` for `allow` rules; `Blueprint.spec.policy` (RS-BLUEPRINT-12) | prepend `-rules-deny`; append `-rules-allow` | the two Policies, each only when it has a rule |
| `shield.references` (list of Name) | `on_input`, `after_tool` | `Blueprint.spec.shield` (RS-BLUEPRINT-13) | union | none |
| `shield.input.patterns` / `shield.output.pii.patterns` (lists as in RS-SHIELD-03, 14) | `on_input` / `after_tool` | `Shield/<bp>-rules` `spec.input.patterns`, `spec.output.pii.patterns`; `Blueprint.spec.shield` | union by `id` (the `union` of ADR-034) | `Shield/<bp>-rules` |
| `budget.reference` (Name) | `before_turn` | `Blueprint.spec.budget` (RS-BLUEPRINT-15) | set | none |
| `watch.alarms` (list of Alarm as in RS-WATCH-06, without `blueprint`) | `on_period` | `Watch.spec.alarms` (RS-WATCH-06) of the single `Watch`; `alarms[].blueprint` = `<bp>` | union by `id` | none; the project shall have exactly one `Watch` (else PLG-4001) |
| `on_unavailable` (rule level) **sourced** | any | `Blueprint.spec.on_unavailable` (RS-BLUEPRINT-37) | set | none |

The default template of a generated `Brief/<bp>-brief` is the constant text below (a `Brief` template needs `spec.template`, RS-BRIEF-04). Example (non-normative) for the text; the text itself is normative.

```yaml
template: |
  Task {{task_id}}: {{goal}}
  Base commit: {{base_commit}}
  Done criteria:
  {{#each done_criteria}}- {{this}}
  {{/each}}
```

### 6.3 Table 6.3 What each `when` value means for the frontend

The IR holds no field for `when`. The value fixes which `apply` keys are valid (Table 6.2) and names the component that evaluates the effect. The Reader derives the phase from the target field, not from the rule.

| `when` | Evaluated by | Valid `apply` keys |
| --- | --- | --- |
| `before_assignment` | Blueprint, Brief, Dispatcher | `guardrails.*`, `context.*`, `tools.references`, `output.required_fields` |
| `before_turn` | Turn loop, Budget Guard | `budget.reference` |
| `on_input` | Input Shield | `shield.references`, `shield.input` |
| `before_tool` | Tool Fence, Action Policy | `guardrails.*`, `policy.rules` |
| `after_tool` | Input Shield (result), Output Shield | `shield.references`, `shield.output` |
| `on_complete` | Output Check, Output Shield | `output.required_fields`, `check.reference` |
| `on_period` | Scaler, Watch | `watch.alarms` |

### 6.4 Requirements

| ID | Requirement | Parameters / Defaults | Failure behavior | Verification | Src / PROPOSED | Parent | Pri | MS |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| YF-RUL-01 | The frontend shall accept in each `rules` entry only the keys `id`, `target`, `when`, `apply`, and `on_unavailable`, and shall require `id`, `when`, and `apply`. | `rules` has 1 to 256 entries per document. | PLG-3104 (with hint), PLG-3105. | U: Given `aply:` Then `did you mean "apply"?`. | FR-YML-12 | FR-YML-12 | M | M1 |
| YF-RUL-02 | The frontend shall accept a rule `id` that matches `^[a-z0-9][a-z0-9_-]{0,39}$` and is unique among all rules of the Project document and of all Blueprint documents. | Underscores are allowed (`prepare_document_review`). | PLG-3107 for the pattern; PLG-3109 `Rule "{id}" is defined twice`. | U: a 41-character id; a duplicate in two files. | Baseline (id with `_`); the limit 40 is PROPOSED so that generated ids stay within 64 characters (RS-TYPE-05) | FR-YML-12 | M | M1 |
| YF-RUL-03 | The frontend shall resolve `target` to the set of Blueprints as follows: `blueprint` = the Blueprint with that name; `handle` = the Blueprint with that `handle`; `role` = the Blueprint whose name equals the role text with every `_` replaced by `-`. A target that matches no Blueprint is an error. | A target may match several Blueprints only through none of the three forms (each matches at most one). `target` is required in `Project.spec.rules`. | PLG-4001 `Blueprint "{name}" referenced at {keyPath} does not exist`; PLG-3105 for a missing target. | U: `role: document_reviewer` matches `document-reviewer`. U: `role: nobody` Then PLG-4001. | Baseline (`target: {role: document_reviewer}`); the mapping `_` to `-` PROPOSED because `Name` has no underscore (ISS-D1-18) | FR-YML-12 | M | M1 |
| YF-RUL-04 | The frontend shall accept `rules` in a `Blueprint` document with the implicit target "this Blueprint" and shall reject an explicit target that resolves to another Blueprint. | An explicit target to the same Blueprint is allowed. | PLG-3114 `{keyPath} is not allowed here: a rule in Blueprint "{name}" targets "{other}"`. | U: one case each. | PROPOSED: a Blueprint file that changes another Blueprint hides effects. | FR-YML-12 | M | M1 |
| YF-RUL-05 | The frontend shall accept `when` only as one of `before_assignment`, `before_turn`, `on_input`, `before_tool`, `after_tool`, `on_complete`, `on_period`. | Table 6.3. | PLG-3111 `{keyPath}: "{value}" is not one of {allowed}` with the did-you-mean hint. | U: `when: before_tools` Then the hint `before_tool`. | FR-YML-12 | FR-YML-12 | M | M1 |
| YF-RUL-06 | The frontend shall accept an `apply` key only if Table 6.3 lists it for the `when` of the rule. | The sourced keys are those marked in Table 6.2. The other keys are PROPOSED so that every `when` value has an effect; without them `before_turn`, `on_input`, `before_tool`, `after_tool`, `on_period` would accept no `apply`. | PLG-3114 `{keyPath} is not allowed here: key "{key}" is not valid for when {when}`; an unknown key: PLG-3104. | U: `when: before_turn` with `tools:` Then PLG-3114. | Baseline (seven `when` values, five sourced keys); extension PROPOSED | FR-YML-12 | M | M1 |
| YF-RUL-07 | The frontend shall compile every `apply` key to the IR target of Table 6.2 with the operation of that table. | The compiled values enter layer 3 (Project rule) or 4 (Blueprint rule) at stage 4c. | as the rows below | U: one test per row of Table 6.2. | Baseline | FR-YML-12 | M | M1 |
| YF-RUL-08 | The frontend shall set `Blueprint.spec.fence.fs` from `guardrails.file_access` and, for the value `read_only`, shall create `Policy/<bp>-rules-deny` with one rule per tool of `WRITE_TOOLS` in the order `Write`, `Edit`, `MultiEdit`, `NotebookEdit`, `apply_patch`. | Rule: `id` = `<rule id>-deny-<lower-case tool name>`, `tool`, `decide: deny`, `reason` = `Denied by rule <rule id>: guardrails.file_access is read_only.` The tool list is the built-in `WRITE_TOOLS` of RS-PARAM-37 `[UNVERIFIED:G0-01]`. | PLG-3108 if `<bp>-rules-deny` exceeds 64 characters. | U: worked example in 6.5. | RS-PARAM-37 | FR-YML-12 | M | M1 |
| YF-RUL-09 | The frontend shall raise a requirement level from `guardrails.enforcement`: `required` and `L2` give `L2`, `L1` and `L3` give themselves, and the result is the maximum of the existing level and the given level. | `fence`-type keys (`file_access`, `paths`, `shell`) raise `requires.fence`; `egress`-type keys (`network`, `web`, `egress`) raise `requires.egress`. `enforcement` without such a key in the same block is an error. | PLG-3114 `{keyPath} is not allowed here: enforcement needs a guardrail key`. | U: `{file_access: read_only, enforcement: required}` Then `requires.fence = L2`. | level mapping PROPOSED (`required` = `L2`, the level of a host mechanism in the `plan` example) | FR-YML-12 | M | M1 |
| YF-RUL-10 | The frontend shall add the `context.references` to `Brief.spec.references` of the template `Brief` named by `context.brief`, or of the generated `Brief/<bp>-brief`, shall keep the URIs unchanged, and shall check that each target file exists (YF-LDR-17). | Each reference is a `FileUri`. A named Brief shall be a template form. | PLG-3107 for a non-`file://` value; PLG-4001 / PLG-4003 for the Brief name; PLG-1004 for a missing file. | U: worked example in 6.5. | generated name PROPOSED because the IR Brief template holds the references (RS-BRIEF-05) and the sources do not name the Brief | FR-YML-12 | M | M1 |
| YF-RUL-11 | The frontend shall add `tools.references` to `Blueprint.spec.tools` as a set union and shall pass an entry unchanged, wildcards included. | The wildcard check is the core check PLG-6002. | none (core: PLG-6002). | U: Given `[Gr*]` Then the IR holds it and the core reports PLG-6002. | AC-TPT-1 | FR-YML-12 | M | M1 |
| YF-RUL-12 | The frontend shall add `output.required_fields` to `Check.spec.schema.required` of the Check named by the Blueprint, as a sorted set union (the `required` array is sorted, ADR-042 (c)), or shall create `Check/<bp>-output` with `schema: {type: object, required: [...]}` when the Blueprint has no `check`, and shall set `Blueprint.spec.check` to it. | When the existing Check is also referenced by a Blueprint that the rule does not target, the frontend reports a warning. The field names are free strings of 1 to 128 characters. | PLG-5004 (warning, PROPOSED code) `rule {id} edits {Kind} "{name}", which Blueprints {list} also use`. | U: worked example in 6.5; U: shared Check Then PLG-5004. | RS-CHECK-01 ("target of the `output.required_fields` shorthand"); warning PROPOSED (ISS-D1-16) | FR-YML-12 | M | M1 |
| YF-RUL-13 | The frontend shall set `Blueprint.spec.on_unavailable` from the rule-level `on_unavailable` and shall not write the field when no rule gives it. | Allowed values `reject_assignment` and `warn`. The absent value is the core default `reject_assignment` (RS-BLUEPRINT-37), which stops a start when a required capability is missing (D2). | PLG-3111 for another value; PLG-5003 when two rules of one layer give different values to one Blueprint. | U: `on_unavailable: skip` Then PLG-3111. | D2 | FR-YML-12 | M | M1 |
| YF-RUL-14 | The frontend shall compile `policy.rules`, `shield.*`, `budget.reference`, `check.reference`, and `watch.alarms` as in Table 6.2, shall put `deny` and `ask` rules in `Policy/<bp>-rules-deny` placed first in `Blueprint.spec.policy`, and `allow` rules in `Policy/<bp>-rules-allow` placed last. | Within each generated `Policy` the rules keep the order of the rule's `apply.policy.rules`; several rules are concatenated in ascending order of rule `id`. A restrictive rule can then not be shadowed by an allow of another Policy. | PLG-3107 for an invalid `PolicyRule`. | U: Given one `deny` and one `allow` rule Then two Policies and the order [deny, ..., allow]. | PROPOSED: first-match evaluation (AC-POL-2) makes the position decisive; restrict first, permit last follows the stricter-wins direction of the design baseline. | FR-YML-12 | M | M1 |
| YF-RUL-15 | The frontend shall name every generated resource as in Table 6.2 (`<bp>-rules-deny`, `<bp>-rules-allow`, `<bp>-rules`, `<bp>-output`, `<bp>-brief`) and shall merge a generated resource with a project resource of the same kind and name as an ordinary contribution. | The name is a `Name`. | PLG-3108 when longer than 64 characters. | U: a 60-character Blueprint name Then PLG-3108. | PROPOSED: deterministic names make `explain compile` and golden images stable. | FR-YML-12 | M | M1 |
| YF-RUL-16 | The frontend shall apply the rules at stage 4c after the Blueprint document (Section 5.2 M5), shall apply the rules to a Blueprint in ascending order of rule `id`, and shall report a conflict when two rules of one layer, or a rule and an explicit value of layer 3 or 4, set one scalar target to different values. | Scalar targets (operation set): `fence.fs`, `fence.paths`, `fence.net`, `fence.shell`, `web`, `egress`, `check`, `budget`, `on_unavailable`. Union, max, prepend, and append targets never conflict. A rule overrides a layer 2 value. A later layer 5 argument overrides a rule. | PLG-5003 `rules {ruleA} and {ruleB} conflict for target {target}: {conditionA} against {conditionB}`; for an explicit value `{ruleB}` reads `explicit {file}:{line}`. Reported once per target at the position of the later rule in `id` order. | U: worked example 2. P: Given random permutations of rule files Then the same result or the same conflicts. | FR-YML-12, AC-RBL-5, FR-IR-09 (file order does not resolve conflicts) | AC-RBL-5 | M | M1 |
| YF-RUL-17 | The frontend shall give every value that a rule creates an origin with the layer and file of the rule, `keyPath` `rules[<i>].apply.<path>` (or `rules[<i>].on_unavailable`), and the line and column of that key. | `<i>` is the zero-based index in the `rules` list of that document. For a union with a value already present the origin of the first writer stays (YF-MRG-14). | none. | U: Given the example of 6.5 Then `Blueprint/document-reviewer spec.requires.fence` has `keyPath` `rules[0].apply.guardrails.enforcement`. | AC-RBL-7, Annex B P10 | FR-YML-16 | M | M1 |
| YF-RUL-18 | The frontend shall not accept a string expression in any rule (`condition`, `if`, `expr`), and every `match` it accepts shall be the structured form of Annex B Section 3.3.1. | `all`, `any`, `not`, `equals`, `in`, `glob`, `matches` are the only operators. | PLG-3104 `unknown key "{key}"` for an expression key; PLG-3107 for a string where a condition is required. | U: Given `if: "tool == 'Bash'"` Then PLG-3104. | FR-YML-13, ADR-008 | FR-YML-13 | M | M1 |

### 6.5 Worked examples

#### Example 1: the `document_reviewer` rule in the minimal project

Input files (the minimal two-file project plus the rule; line numbers are those of the listings).

```yaml
# plugness.yaml
apiVersion: plugness/v1alpha1
kind: Project
metadata: {name: docs-repo}
spec:
  domains:
    - {id: docs, paths: ["docs/"]}
  use: [plugness:pack/starter@1]
  requires: {egress: L1}
  rules:
    - id: prepare_document_review
      target: {role: document_reviewer}
      when: before_assignment
      apply:
        guardrails: {file_access: read_only, enforcement: required}
        context: {references: ["file://docs/review-criteria.md"]}
        tools: {references: [link-checker]}
        output: {required_fields: [findings, evidence, unchecked_items]}
      on_unavailable: reject_assignment
```

```yaml
# .plugness/blueprints/document-reviewer.yaml
apiVersion: plugness/v1alpha1
kind: Blueprint
metadata: {name: document-reviewer}
spec:
  use: [plugness:pack/reviewer@1]
  handle: reviewer@docs
  instructions: file://docs/review-criteria.md
  class: standard
  tools: [Read, Grep, link-checker]
  fence: {fs: read_only, net: off}
  check: report-format
  budget: per-review
```

The files `checks/report-format.yaml`, `budgets/per-review.yaml`, `briefs/review-task.yaml`, and `.plugness/pricing.yaml` are those of the minimal project. The target `document_reviewer` resolves to `document-reviewer` (YF-RUL-03).

Result (excerpt of the IR; `origin` as `layer source [keyPath] line:column`):

```yaml
Blueprint/document-reviewer:
  spec:
    budget: per-review                       # blueprint .plugness/blueprints/document-reviewer.yaml 12:3
    check: report-format                     # blueprint .plugness/blueprints/document-reviewer.yaml 11:3
    class: standard                          # blueprint .plugness/blueprints/document-reviewer.yaml 8:3
    fence: {fs: read_only, net: off, shell: off}
      # fs:    blueprint .plugness/blueprints/document-reviewer.yaml 10:11 (equal to the rule value, no conflict)
      # net:   blueprint .plugness/blueprints/document-reviewer.yaml 10:26
      # shell: pack plugness:pack/readonly@1 [spec.fence.shell]
    handle: reviewer@docs                    # blueprint .plugness/blueprints/document-reviewer.yaml 6:3
    instructions: "<text of docs/review-criteria.md, inlined>"   # blueprint .plugness/blueprints/document-reviewer.yaml 7:3; the file is in inputs
    policy: [document-reviewer-rules-deny, readonly-policy]
      # [0]: project plugness.yaml [rules[0].apply.guardrails.file_access] 14:22
      # [1]: pack plugness:pack/readonly@1 [spec.policy[0]]
    requires: {fence: L2}                    # project plugness.yaml [rules[0].apply.guardrails.enforcement] 14:46
    tools: [Grep, Read, link-checker]        # blueprint .plugness/blueprints/document-reviewer.yaml 9:3 (the rule adds nothing new; the first writer keeps the origin)
    web: off                                 # pack plugness:pack/readonly@1 [spec.web]
Policy/document-reviewer-rules-deny:         # generated, project plugness.yaml [rules[0].apply.guardrails.file_access]
  spec:
    rules:
      - {id: prepare_document_review-deny-write, tool: Write, decide: deny, reason: "Denied by rule prepare_document_review: guardrails.file_access is read_only."}
      - {id: prepare_document_review-deny-edit, tool: Edit, decide: deny, reason: "Denied by rule prepare_document_review: guardrails.file_access is read_only."}
      - {id: prepare_document_review-deny-multiedit, tool: MultiEdit, decide: deny, reason: "Denied by rule prepare_document_review: guardrails.file_access is read_only."}
      - {id: prepare_document_review-deny-notebookedit, tool: NotebookEdit, decide: deny, reason: "Denied by rule prepare_document_review: guardrails.file_access is read_only."}
      - {id: prepare_document_review-deny-apply_patch, tool: apply_patch, decide: deny, reason: "Denied by rule prepare_document_review: guardrails.file_access is read_only."}
Brief/document-reviewer-brief:               # generated
  spec:
    template: "Task {{task_id}}: {{goal}}\nBase commit: {{base_commit}}\nDone criteria:\n{{#each done_criteria}}- {{this}}\n{{/each}}\n"
    references: ["file://docs/review-criteria.md"]   # project plugness.yaml [rules[0].apply.context.references] 15:19
Check/report-format:
  spec:
    schema: {type: object, required: [evidence, findings, unchecked_items]}   # required sorted (YF-MRG-09)
    no_progress: {same_call: 3, idle_turns: 4}
    retries: 2
```

The Check `report-format` already requires the three fields, so the rule changes nothing (no PLG-5004: only this Blueprint uses it). The rule did not set `on_unavailable` into the IR because the value equals the core default and the frontend writes the field only if the rule gives a value; here the rule gives `reject_assignment` explicitly, so the IR holds `on_unavailable: reject_assignment` with origin `project plugness.yaml [rules[0].on_unavailable] 18:7`. The Project resource holds `default_domain: docs`, the pack classes and deny rules, `requires: {egress: L1}`, and `domains: [{id: docs, paths: [docs]}]`.

#### Example 2: a rule conflict (PLG-5003)

```yaml
# plugness.yaml (spec.rules)
- {id: r-readonly, target: {blueprint: coder}, when: before_assignment, apply: {guardrails: {file_access: read_only}}}
- {id: r-workcell, target: {blueprint: coder}, when: before_assignment, apply: {guardrails: {file_access: workcell}}}
```

Result: one error, no IR.

```text
plugness.yaml:11:5  error  PLG-5003
  rules r-readonly and r-workcell conflict for target Blueprint/coder spec.fence.fs: read_only against workcell
  hint: change one rule; file order does not resolve conflicts
  more: plugness explain PLG-5003
```

If instead `coder.yaml` has `fence: {fs: workcell}` and only `r-readonly` exists, the error reads `rules r-readonly and explicit .plugness/blueprints/coder.yaml:6 conflict ...`. If the explicit value is also `read_only`, there is no error.

#### Example 3: error cases of the shorthand

| Input | Code | Message and hint |
| --- | --- | --- |
| `apply: {guardrails: {file_acess: read_only}}` | PLG-3104 | `unknown key "file_acess" in rules[0].apply.guardrails`; hint `did you mean "file_access"?` |
| `when: before_tools` | PLG-3111 | `"before_tools" is not one of [...]`; hint `did you mean "before_tool"?` |
| `when: on_period` with `apply: {tools: ...}` | PLG-3114 | `key "tools" is not valid for when on_period` |
| `target: {role: nobody}` | PLG-4001 | `Blueprint "nobody" referenced at rules[0].target does not exist` |
| `apply: {guardrails: {enforcement: required}}` | PLG-3114 | `enforcement needs a guardrail key` |
| `apply: {guardrails: {paths: [src]}}` without `file_access: paths` | PLG-3114 | `paths needs file_access paths` |
| `apply: {context: {references: ["docs/x.md"]}}` | PLG-3107 | `value "docs/x.md" violates FileUri` |
| a rule in a Blueprint file with another target | PLG-3114 | `a rule in Blueprint "a" targets "b"` |
| two rules with the same `id` | PLG-3109 | `Rule "r1" is defined twice` |

---
## 7 Brief Templates (BRF)

Purpose. Define the logic-less template language of `Brief.spec.template`, the values file, and the required-field check, so that the frontend, the core renderer (Annex A2 BRF), and the ontology frontend agree. Crate `iac-model` (validation) and a reference renderer in `iac-tools` (tests only). Milestone M1. Parents: AC-BRF-1, AC-BRF-2, RS-BRIEF-01..13, Annex A2 DR-BRF-01..10.

### 7.1 Template grammar

```
template := { text | escape | var | section }
escape   := "\{{"                                   (renders the literal text "{{")
var      := "{{" ws name ws "}}"                    (name may be the word this inside each)
section  := open template close
open     := "{{#if" ws name ws "}}" | "{{#each" ws name ws "}}"
close    := "{{/if}}" | "{{/each}}"
name     := [a-z][a-z0-9_]{0,63}  |  "this"
ws       := { " " | "\t" }
text     := any character sequence that contains no "{{" and no "\{{"
```

Nothing else is a valid construct. In particular these are rejected as syntax errors: `{{{x}}}`, `{{! comment }}`, `{{> partial}}`, `{{else}}`, `{{^x}}`, `{{x.y}}`, `{{ f(x) }}`, `{{x | filter}}`, a helper call, an unclosed or mismatched section, a close tag without an open tag.

### 7.2 Semantics

| Construct | Meaning |
| --- | --- |
| `{{name}}` | Output the value of `name` as text: a string as is, an integer in decimal, a boolean as `true` or `false`. The output is not escaped in any way. A list cannot be output (error). |
| `{{this}}` | Inside `{{#each}}`: the current list item (a string). Outside `{{#each}}`: error. |
| `{{#if name}}...{{/if}}` | Render the body if `name` is truthy. Truthy: boolean `true`; a non-empty string; an integer other than 0; a non-empty list. An absent optional variable is falsy. There is no else branch. |
| `{{#each name}}...{{/each}}` | `name` shall be a list of strings (or an absent optional list, which gives zero repetitions). Render the body once per item in list order; inside the body `{{this}}` is the item and other names still refer to the top-level values. |
| `\{{` | Output `{{` and continue as text. |
| nesting | At most `yf.max_template_depth` = 8 sections deep (Annex A2 DR-BRF-05). |
| value text | The text of a value is never scanned again: a value that contains `{{x}}` is output literally. |

Standalone lines. A line whose only content, besides spaces and tabs, is exactly one section tag (`#if`, `#each`, `/if`, or `/each`) is removed from the output together with its line feed. A line that has a variable tag, an escape, or other text beside a section tag is not standalone. The result of a template is then normalized: line ends converted to LF, trailing LF characters removed, and one LF appended (the canonical text of Annex A2 DR-BRF-03).

Example (non-normative), the design-baseline template in English, rendered with the values file of that section.

```yaml
# .plugness/briefs/review-task.yaml (template)
apiVersion: plugness/v1alpha1
kind: Brief
metadata: {name: review-task}
spec:
  required: [base_commit, done_criteria, goal, task_id]
  template: |
    Task {{task_id}}: {{goal}}
    Done criteria:
    {{#each done_criteria}}- {{this}}
    {{/each}}
```

```yaml
# brief.yaml (values; instance)
apiVersion: plugness/v1alpha1
kind: Brief
metadata: {name: review-env-doc}
spec:
  from: review-task
  values:
    task_id: review-2026-10-04-01
    goal: "Check whether the responsibilities in the environment definition contradict each other."
    done_criteria:
      - "Report the location, the reason, the fix direction, and the unchecked range."
      - "List every file that was read."
    base_commit: HEAD
```

Rendered text:

```text
Task review-2026-10-04-01: Check whether the responsibilities in the environment definition contradict each other.
Done criteria:
- Report the location, the reason, the fix direction, and the unchecked range.
- List every file that was read.
```

The line `{{/each}}` is standalone and disappears; the open tag shares its line with `- {{this}}`, so that line is the body.

### 7.3 Requirements

| ID | Requirement | Parameters / Defaults | Failure behavior | Verification | Src / PROPOSED | Parent | Pri | MS |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| YF-BRF-01 | The frontend shall accept a `Brief.spec.template` only if it matches the grammar of 7.1 and shall reject every other construct. | Template size 1 to 65536 bytes (RS-BRIEF-04). | PLG-3107 `{keyPath}: value "{detail}" violates template syntax` where detail names the construct and its line. | U: one rejected case per listed construct, one accepted case per grammar rule. | AC-BRF-1; grammar from Annex A2 DR-BRF-05, completed here | RS-BRIEF-04 | M | M1 |
| YF-BRF-02 | The frontend shall reject a template with sections nested deeper than 8 and a variable name longer than 64 characters. | `yf.max_template_depth` = 8. | PLG-3107. | U: depth 8 accepted, depth 9 rejected. | Annex A2 DR-BRF-05 | RS-BRIEF-04 | M | M1 |
| YF-BRF-03 | The frontend shall check every `{{name}}`, `{{#if name}}`, and `{{#each name}}` of a template for a name that is in `required` or `optional`, except the word `this`, and shall check that `this` appears only inside `{{#each}}`. | The core repeats the declaration check (CHK-6017). | PLG-3107 for `this` outside `each`; the declaration error is the core code PLG-6017, which the frontend shall not emit, so the frontend defers it. | U: Given `{{this}}` at top level Then PLG-3107. | RS-BRIEF-10, CHK-6017 | RS-BRIEF-10 | M | M1 |
| YF-BRF-04 | The reference renderer shall implement 7.2 exactly, shall run no code, shall read no file, shall call no function, and shall have no include. | Used by the vector tests of YF-BRF-12 and by `iac-tools` tests only; it is not an FEP method. | none. | U: Given the vectors Then equal output. I: no `eval`, no I/O in the module. | AC-BRF-1, DR-BRF-01 | AC-BRF-1 | M | M1 |
| YF-BRF-05 | The reference renderer shall fail with PLG-3105 (key path = the variable name) when a required variable is missing, or when `{{name}}` names an optional variable that is absent, and shall never substitute an empty value. | `#if` and `#each` over an absent optional variable are falsy and empty. A list used as `{{name}}`, or a non-list used in `#each`, is PLG-3106. | PLG-3105 `required key "{key}" is missing in Brief.spec.values`; PLG-3106. | U: Given values without `goal` Then PLG-3105 `goal`. U: Given an absent optional used by `{{x}}` Then PLG-3105. | RS-BRIEF-09, AC-BRF-2 | RS-BRIEF-09 | M | M1 |
| YF-BRF-06 | The frontend shall report a template error at the YAML position of the offending character: for a block scalar, the line is the line of the scalar content plus the template line, and the column is the block indentation plus the template column; for any other style, the position of the scalar start. | Positions are 1-based. | as YF-BRF-01 | U: Given an error on template line 3 of a block scalar starting at line 6 Then the line is 9. | FR-YML-16; PROPOSED | FR-YML-16 | M | M1 |
| YF-BRF-07 | The frontend shall accept a `Brief.spec` only in the template form (`required`, `optional`, `types`, `template`, `references`) or in the instance form (`from`, `values`), never both and never neither. | The form is chosen by the presence of `template` or `from`. | PLG-3114 `{keyPath} is not allowed here: a Brief is a template or an instance`. | U: Given both `template` and `from` Then PLG-3114. | RS-BRIEF-08 | RS-BRIEF-08 | M | M1 |
| YF-BRF-08 | The frontend shall check, for an instance `Brief` in the project, that `from` names a template `Brief` of the project or of a pack, that every variable of the effective `required` is present in `values`, that every key of `values` is in `required` or `optional`, and that each value has the declared type. | Effective `required` = the template `required`, or the four default names `base_commit`, `done_criteria`, `goal`, `task_id` when absent. Types: `string` (a YAML string; a quoted number stays a string), `integer` (a plain integer scalar), `boolean`, `list` (a sequence of strings). Variables without a type entry are `string`. | PLG-4001 / PLG-4003 for `from` (an instance as template: PLG-4003); PLG-3105 for a missing variable; PLG-3104 for an unknown variable with the did-you-mean hint over `required` and `optional`; PLG-3106 for a type. | U: Given `done_criteria: "x"` (a string for a list) Then PLG-3106. U: Given `gol:` Then `did you mean "goal"?`. | AC-BRF-2, RS-BRIEF-06, RS-BRIEF-07 | RS-BRIEF-07 | M | M1 |
| YF-BRF-09 | The frontend shall require that a template `required` list contains the four default names and shall reject a list that omits one. | The core default is the four names (RS-BRIEF-01). | PLG-3107 `{keyPath}: value violates required names`. | U: Given `required: [goal]` Then PLG-3107. | AC-BRF-2 ("shall not remove these four"), RS-BRIEF-01 | RS-BRIEF-01 | M | M1 |
| YF-BRF-10 | The frontend shall check, for the four default names of an instance, that `task_id` matches `^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$`, `goal` is a non-empty string, `done_criteria` is a non-empty list of non-empty strings, and `base_commit` is `HEAD`, `none`, or a hexadecimal commit id of 40 or 64 characters. | The core repeats these checks at start step 1 and takes the base commit of the Workcell from the Brief values (ADR-035); it resolves `HEAD` to a commit hash (RS-BRIEF-12). | PLG-3107 `{keyPath}: value "{value}" violates {constraint}`. | U: Given `task_id: ../x` Then PLG-3107. | Annex A2 DR-BRF-06 (core-side rule), applied early; PROPOSED | RS-BRIEF-07 | S | M1 |
| YF-BRF-11 | The frontend shall treat `Brief.spec.values` values of the plain scalar form `HEAD` and every other string as strings and shall leave `HEAD` unresolved in the IR. | The core resolves `HEAD` at session start (RS-BRIEF-12). The base commit of the Workcell comes from these Brief values (validated at start step 1); the Fingerprint field `brief_hash` is computed by the core at step 4, never by the frontend (ADR-035). | none. | U: `base_commit: HEAD` Then the IR holds `"HEAD"`. | RS-BRIEF-12 | RS-BRIEF-12 | M | M1 |
| YF-BRF-12 | The repository shall hold the render vectors `conformance/brief/render/*.{template.txt,values.json,expected.txt,expected.error}` shared with the core, and the reference renderer shall pass all of them. | At least 40 vectors: every construct, every error, nesting 8, standalone lines, CRLF input, escape, value containing `{{`. | CI failure. | C: CI run on the vectors. | NFR-MNT-02 (shared scenarios), DR-BRF-05 | AC-BRF-1 | M | M1 |
| YF-BRF-13 | The frontend shall apply the checks YF-BRF-07 to YF-BRF-11 to every instance `Brief` document that it reads, and the core shall check a run-time Brief file (`plugness run --brief brief.yaml`, `brief_file`) against the same rules without a frontend call. | The core reads the run-time file, which lies outside the project, and applies RS-BRIEF-06 to RS-BRIEF-10 and CHK-6017 itself (ISS-D1-04, accepted). The frontend checks the instances in `.plugness/briefs/`. | none in the frontend; the core reports the codes of the same rules for a run-time file. | I: Annex C review of `session.run` with `brief_file`. C: Given an instance in `.plugness/briefs/` with a missing variable Then PLG-3105. | RS-BRIEF-13; ADR-044 | RS-BRIEF-13 | S | M3 |

---

## 8 Tools: init, fmt, migrate, schema, explain (TLS)

Purpose. The editing and learning tools that the core CLI calls through the optional FEP methods `init`, `fmt`, `migrate`, `schema`, `explain`. Crate `iac-tools`. Milestones: `init` M1; `schema`, `fmt`, `explain` M3; `migrate` M7. Parents: FR-YML-14, FR-YML-15, IF-FEP-20..24, IF-CLI-13, 18..21.

### 8.1 `init` presets

The method `init(preset)` returns the files of a new project. The project name is the base name of the project root converted to a `Name` (lower case, every other character replaced by `-`, leading and trailing `-` removed, cut at 64 characters; the name `my-app` when the result is empty). The listed Blueprint tool names are `[UNVERIFIED:G0-01]`. No preset returns `.plugness/packs.lock`: the core writes it after the files by `plugness pack lock` (YF-PCK-15). The tool lists equal the tools that the pack policies allow (Section 4.4).

| Preset | Files returned | Content summary |
| --- | --- | --- |
| `starter` | `plugness.yaml`, `.plugness/blueprints/assistant.yaml` | Project with `starter@1`; one read-only Blueprint `assistant` with `readonly@1` |
| `readonly` | `plugness.yaml`, `.plugness/blueprints/explorer.yaml` | Project with `starter@1` and `readonly@1` (project-wide ceiling); Blueprint `explorer` |
| `code-worker` | `plugness.yaml`, `.plugness/blueprints/coder.yaml` | The minimal two-file project with the required `tools` key added |
| `reviewer` | `plugness.yaml`, `.plugness/blueprints/reviewer.yaml` | Project with `starter@1`; Blueprint `reviewer` with `reviewer@1` |
| `net-closed` | `plugness.yaml`, `.plugness/blueprints/offline-worker.yaml` | Project with `starter@1` and `net-closed@1`; Blueprint with `code-worker@1` |
| `shield-basic` | `plugness.yaml`, `.plugness/blueprints/guarded.yaml` | Project with `starter@1` and `shield-basic@1`; Blueprint `guarded` with `readonly@1` and an explicit `shield` |
| `multi-agent` | `plugness.yaml`, `.plugness/blueprints/agents.yaml` (two documents) | Project with `starter@1`; Blueprints `lead` and `worker` with `delegate` and `links` |
| `paper-writing` (task preset) | `plugness.yaml` and 16 files under `.plugness/`: 4 Blueprints, 1 Brief, 3 Checks, 1 Connector, 1 Egress, 1 Knowledge, 4 Policies, 1 Shield | Project with `starter@1`; Blueprints `lead`, `researcher`, `writer` and `reviewer` for writing a paper |
| `market-research` (task preset) | `plugness.yaml` and 13 files under `.plugness/`: 3 Blueprints, 1 Brief, 1 Cache, 2 Checks, 1 Egress, 1 Knowledge, 3 Policies, 1 Shield | Project with `starter@1`; Blueprints `lead`, `scout` and `writer` for market research |
| `bug-fix` (task preset) | `plugness.yaml` and 10 files under `.plugness/`: 3 Blueprints, 1 Brief, 2 Checks, 3 Policies, 1 Shield | Project with `starter@1`; Blueprints `lead`, `implementer` and `reviewer` for fixing a bug |
| `data-analysis` (task preset) | `plugness.yaml` and 11 files under `.plugness/`: 3 Blueprints, 1 Brief, 2 Checks, 1 Connector, 3 Policies, 1 Shield | Project with `starter@1`; Blueprints `lead`, `analyst` and `writer` for a data analysis report |
| `translation` (task preset) | `plugness.yaml` and 11 files under `.plugness/`: 3 Blueprints, 1 Brief, 2 Checks, 1 Knowledge, 3 Policies, 1 Shield | Project with `starter@1`; Blueprints `lead`, `translator` and `reviewer` for translating a document |
| `customer-support` (task preset) | `plugness.yaml` and 12 files under `.plugness/`: 2 Blueprints, 1 Brief, 1 Check, 2 Connectors, 1 Egress, 1 Knowledge, 2 Policies, 1 Routes, 1 Shield | Project with `starter@1`; Blueprints `product-support` and `order-support` for answering support tickets |

A task preset holds the configuration of a whole workflow. It contains no task file and no working material. A Blueprint with a `delegate` table in a task preset has Policy rules that allow `plugness_delegate`, `plugness_collect`, `plugness_accept` and `plugness_request_changes`.

Content of the `code-worker` preset (the example of 19 lines in the two authored files):

```yaml
# plugness.yaml
# yaml-language-server: $schema=.plugness/schema/project.schema.json
apiVersion: plugness/v1alpha1
kind: Project
metadata:
  name: my-app
spec:
  domains: [default]
  use: [plugness:pack/starter@1]
```

```yaml
# .plugness/blueprints/coder.yaml
apiVersion: plugness/v1alpha1
kind: Blueprint
metadata:
  name: coder
spec:
  use: [plugness:pack/code-worker@1]
  tools: [Bash, Read, Write]
  instructions: |
    Fix the code so that the tests of the repository pass.
```

Content of the `multi-agent` preset (`agents.yaml`, 35 lines; with the 8 lines of `plugness.yaml` the preset has 43 lines). The Policy `team-policy` allows the delegation tools: without a rule they are denied like any other call, so the lead could not delegate.

```yaml
# .plugness/blueprints/agents.yaml
apiVersion: plugness/v1alpha1
kind: Blueprint
metadata: {name: lead}
spec:
  use: [plugness:pack/readonly@1]
  handle: lead@default
  tools: [Read]
  policy: [readonly-policy, team-policy]
  instructions: |
    Split the task, delegate coding to the blueprint worker without a scope, and check the result.
  delegate:
    - {to: worker, tools: [Read, Write]}
  links: {allow: [{to: worker}], max_depth: 2}
---
apiVersion: plugness/v1alpha1
kind: Blueprint
metadata: {name: worker}
spec:
  use: [plugness:pack/code-worker@1]
  handle: worker@default
  tools: [Bash, Read, Write]
  policy: [code-worker-policy, code-worker-shell-ask]
  instructions: |
    Make the change that the delegated task asks for and report what you did.
---
apiVersion: plugness/v1alpha1
kind: Policy
metadata: {name: team-policy}
spec:
  rules:
    - {id: delegate, tool: plugness_delegate, decide: allow}
    - {id: check-status, tool: plugness_status, decide: allow}
    - {id: collect, tool: plugness_collect, decide: allow}
    - {id: accept, tool: plugness_accept, decide: allow}
    - {id: request-changes, tool: plugness_request_changes, decide: allow}
```

The other five presets with one role follow the same shape: `plugness.yaml` with the `use:` list of the table, and one Blueprint file with `tools`, `instructions`, and the `use:` of the table (`starter`: `assistant` uses `readonly@1`, tools `[Read]`; `readonly`: `explorer`, no `use`, tools `[Read]`; `reviewer`: `reviewer@1`, tools `[Read]`; `net-closed`: `offline-worker`, `code-worker@1`, tools as `coder`; `shield-basic`: `guarded`, `readonly@1`, tools `[Read]`, `shield: [shield-basic]`).

### 8.2 `fmt` canonical form

Key order. A mapping is written with its keys in this order; a key not listed (a free key such as a class name) comes after the listed keys in ascending UTF-16 order. The orders follow the field tables of Annex B Section 3; the surface keys are placed as shown.

| Mapping | Key order |
| --- | --- |
| document | `apiVersion`, `kind`, `metadata`, `spec`; `metadata`: `name`, `description` |
| `Project.spec` | `use`, `include`, `domains`, `default_domain`, `workcell`, `classes`, `backends`, `requires`, `limits`, `approvals`, `control`, `retention`, `hooks`, `rules` |
| `Blueprint.spec` | `use`, `purpose`, `handle`, `instructions`, `class`, `tools`, `fence`, `policy`, `shield`, `check`, `budget`, `egress`, `web`, `delegate`, `links`, `secrets`, `shared`, `knowledge`, `cache`, `requires`, `domains`, `on_unavailable`, `rules` |
| `Policy.spec` | `rules`, `extensions`; a rule: `id`, `tool`, `match`, `decide`, `reason`; a condition: `argv`, `path`, `url`, `arg`, `all`, `any`, `not`; `path`: `within`, `glob`; `url`: `scheme`, `host`, `port`, `path`; `arg`: `pointer`, then `equals`, `in`, `glob`, `matches` |
| `Shield.spec` | `on_flag`, `input`, `output`; `input`: `patterns`, `max_bytes`, `allowed_mime`, `classifier`; `output`: `pii`, `external`, `allowed_paths`; a pattern: `id`, `regex`, `label`, `action`, `applies_to` |
| `Brief.spec` | `required`, `optional`, `types`, `template`, `references`, `from`, `values` |
| `Check.spec` | `schema`, `commands`, `no_progress`, `retries`, `auto_accept`, `extensions`; a command: `id`, `run`, `timeout`, `cwd`, `ok_exit` |
| `Connector.spec` | `type`, `timeout`, `code_sha256`, `driver`, `target`, `base_url`, `auth`, `root`, `server`, `transport`, `cwd`, `env`, `tools`; a tool: `name`, `description`, `input`, `query`, `method`, `path`, `params`, `headers`, `body`, `argv`, `output`, `op`, `returns`, `max_rows`, `max_bytes`, `ok_exit`, `write`, `idempotency`, `status` |
| `Egress.spec` | `allow`, `allow_ip`, `ports`, `max_response_bytes`, `max_request_bytes`, `requires` |
| `Routes.spec` | `intent`, `hub`; `intent`: `task_types`, `keywords`, `classify`, `on_no_match`; `hub`: `routes`, `queue_limit`, `max_payload_bytes` |
| `Budget.spec` | `limits`, `pricing`, `on_exhausted`, `waiting_timeout`; `limits`: `session_usd`, `task_usd`, `domain_usd`, `day_usd` |
| `Operations.spec`, `Knowledge.spec`, `Cache.spec`, `Watch.spec`, `Extension.spec` | The order of the rows in Annex B Sections 3.11 to 3.15 |
| `fence` | `fs`, `paths`, `net`, `shell` |
| `classes{}` | `model`, `effort`, `max_turns` |
| shorthand rule | `id`, `target`, `when`, `apply`, `on_unavailable`; `apply`: `guardrails`, `context`, `tools`, `output`, `check`, `policy`, `shield`, `budget`, `watch` |
| `pack.meta.yaml` | `apiVersion`, `kind`, `name`, `version`, `description`, `scope`, `uses`, `contentSha256` |

Style. 2-space indentation; a sequence under a key is indented by 2 spaces; `key: value` with one space after the colon; flow collections as `{a: 1, b: 2}` and `[a, b]`; LF line ends; no trailing white space; at most one blank line in a row; no blank line at the start; one LF at the end; no BOM; `---` only between documents.

### 8.3 Requirements for `init`, `fmt`, `migrate`

| ID | Requirement | Parameters / Defaults | Failure behavior | Verification | Src / PROPOSED | Parent | Pri | MS |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| YF-TLS-01 | The method `init` shall support exactly the 13 presets of 8.1 and shall return for each the files listed there with the content described. | Presets: `starter`, `readonly`, `code-worker`, `reviewer`, `net-closed`, `shield-basic`, `multi-agent`, `paper-writing`, `market-research`, `bug-fix`, `data-analysis`, `translation`, `customer-support`. | `-32602`, reason `unknown_preset`, `data.available` = the preset list. | C: Given each preset Then the listed paths. | FR-YML-14, IF-FEP-23 ("YAML presets include `code-worker`, `reviewer`, `multi-agent`; both frontends provide the six pack equivalents") | FR-YML-14 | M | M1 |
| YF-TLS-02 | Every preset except `multi-agent` shall consist of two authored files with at most 20 lines in total (comments included), and `multi-agent` shall consist of two authored files with at most 50 lines in total; these limits do not apply to a task preset; the core writes `.plugness/packs.lock` after `init` by `plugness pack lock` and it is not a file of the preset. | The 20-line target follows the minimal two-file example (18 lines; 19 with the required `tools` key). | CI failure. | D/U: Given each preset Then the line count. | FR-YML-15 (S); `multi-agent` limit PROPOSED (ISS-D1-13) | FR-YML-15 | S | M1 |
| YF-TLS-03 | The files of every preset shall compile without error and without warning in an empty project with only those files and the `packs.lock` written by `plugness pack lock`, and `validate` shall give a snapshot ID. | Warning-free includes PLG-6009 (the core check). | CI failure. | E: Given each preset When `plugness validate` runs on the output Then exit code 0 and no diagnostic. | FR-YML-15 M1 end criterion ("the 20-line example compiles") | FR-YML-15 | M | M1 |
| YF-TLS-04 | The method `fmt` shall write the keys of every mapping in the order of 8.2 and shall not reorder sequence items, documents, or comments. | Unknown keys keep their relative order after the known keys. | none. | U: Given a Blueprint with `tools` before `use` Then `use` first. | FR-YML-14 ("normalizes key order") | FR-YML-14 | M | M3 |
| YF-TLS-05 | The method `fmt` shall write the style of 8.2 and shall quote a string scalar if and only if the plain form would not read back as the same string under YF-SYN-09 or would contain an indicator character, using double quotes unless the original was single-quoted and the text has a backslash. | A literal block scalar stays literal; a string with a line feed is written as a literal block. | none. | U/P: Given random scalars Then read-back equality. | PROPOSED | FR-YML-14 | M | M3 |
| YF-TLS-06 | The method `fmt` shall keep every comment and every blank-line separation (up to one line) and shall be idempotent and meaning-preserving: `fmt(fmt(x)) = fmt(x)` and the resources compiled from `x` and from `fmt(x)` shall be equal. | Uses the syntax tree of YF-SYN-13. | none. | P: Given the corpus of valid projects Then idempotence and equal `resources` hash. | FR-YML-14 | FR-YML-14 | M | M3 |
| YF-TLS-07 | The method `fmt` shall return `changed: false` and `content: null` for a file that is already canonical, shall return the full new text otherwise, shall refuse a file that has a parse error (no change, the diagnostic), and shall write no file. | `files: []` means every YAML source file of the project in loader order. | The parse diagnostic of the file (`PLG-2005` for a syntax error, `PLG-2001` for a duplicate key); the core writes files as IF-FEP-29 states. | C: Given a canonical file Then `changed: false`. | IF-FEP-21, IF-FEP-29 | FR-YML-14 | M | M3 |
| YF-TLS-08 | The method `migrate` shall return a plan with one entry per file that changes, with `summary` (one line) and `content` (the full migrated text), and shall write no file. | An empty plan means nothing to migrate. | none. | C: Given a project at the target version Then `plan: []`. | FR-YML-14 ("plan first, `--write` to change"), IF-FEP-22 | FR-YML-14 | M | M7 |
| YF-TLS-09 | The method `migrate` shall reject a `targetVersion` that is not in the version chain of YF-TLS-11. | Chain of this release: `plugness/v1alpha1`. | `-32602`, reason `unknown_target`; PLG-3102 for an unreadable `apiVersion` in a file. | U: Given `plugness/v9` Then `unknown_target`. | Baseline | FR-YML-14 | M | M7 |
| YF-TLS-10 | A migration shall not change the meaning of any value: the `resources` compiled before and after the plan is applied shall be equal (same snapshot ID) except for the `apiVersion`-driven changes that the step declares meaning-neutral. | The test compares the two IR hashes for every fixture of every step. | CI failure. | C: Given each migration fixture Then equal `resources`. | Baseline | FR-YML-14 | M | M7 |
| YF-TLS-11 | The frontend shall keep a registry of migration steps `from -> to` between consecutive versions and shall plan a migration from the version of each file to the target by applying the steps in order, so that a file several versions behind passes through every step. | This release has the single version `plugness/v1alpha1` and no step. A version that is still readable but past its support end is read with a warning PLG-3102; an unreadable version is the error PLG-3102. `v1alpha1` carries no compatibility promise; compatibility starts at `v1`. | PLG-3102. | U: Given a synthetic chain `a -> b -> c` Then a file at `a` migrates to `c` through `b`. | the registry design PROPOSED | FR-YML-14 | M | M7 |

### 8.4 Requirements for `schema` and `explain`

Schema files. The method `schema` returns one schema per file name below. The core writes them to `.plugness/schema/` (IF-CLI-20).

| File | `kind` field of the result | Content |
| --- | --- | --- |
| `project.schema.json`, `blueprint.schema.json`, `policy.schema.json`, `shield.schema.json`, `brief.schema.json`, `check.schema.json`, `connector.schema.json`, `egress.schema.json`, `routes.schema.json`, `budget.schema.json`, `operations.schema.json`, `knowledge.schema.json`, `cache.schema.json`, `watch.schema.json`, `extension.schema.json` | the kind name | Envelope plus surface `spec` of that kind |
| `resource.schema.json` | `*` | `oneOf` over the kinds, discriminated by `kind`, for files with several kinds |
| `pack-meta.schema.json` | `PackMeta` | The schema of `pack.meta.yaml` (YF-PCK-02) |

| ID | Requirement | Parameters / Defaults | Failure behavior | Verification | Src / PROPOSED | Parent | Pri | MS |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| YF-TLS-12 | The method `schema` shall compose each kind schema from the embedded core `spec` schema by these steps: (1) wrap it in the envelope object with `apiVersion` fixed to `plugness/v1alpha1`, `kind` fixed to the kind, `metadata` with `name` (the `Name` pattern) and `description`, and `spec`; (2) add the surface properties of Table 3.3 (`use`, `include`, `rules`); (3) replace every array schema `A` by `oneOf [A, {$append: A, $prepend: A}]` with `additionalProperties: false`; (4) accept a number for every `UsdAmount`; (5) accept a `DomainId` string for a Domain item and a `file://` string for the file-reference fields; (6) accept the multi-key `match` shorthand; (7) accept a single `Glob` string for `path.glob`. | `additionalProperties: false` stays on every object. No `$id` and no remote `$ref`; all definitions are local `$defs`. | `-32004` reason `frontend_failure` if the embedded asset is unreadable. | U: Given the composed Blueprint schema Then a Blueprint document with `use` and `$append` validates and one with `toools` does not. | Baseline | FR-YML-14 | M | M3 |
| YF-TLS-13 | The method `schema` shall keep the three annotations `x-plugness-mutability`, `x-plugness-apply`, and `x-plugness-merge` of the core schema on the original property, and shall copy them to the `oneOf` wrapper of a changed property. | Annotations are not inherited (RS-LIVE-03). | CI failure when a property loses an annotation. | I/U: Given every property of the core schema Then an equal annotation in the output. | RS-LIVE-01 | FR-YML-14 | M | M3 |
| YF-TLS-14 | The method `schema` shall produce the same bytes for the same frontend build: JSON with object keys in ascending UTF-16 order, 2-space indentation, LF, one final LF. | CI regenerates the files and fails on a difference with the files stored in the repository. | CI failure. | I: CI diff. | FR-IR-12 | FR-YML-14 | M | M3 |
| YF-TLS-15 | The method `explain` shall return a non-empty `cause`, a non-empty `resolution`, and an `example` for every code in Table 8.5, and `-32602` with reason `unknown_code` for any other code. | The core explains core-owned codes; a code in Table 8.5 owned jointly (3xxx) is explained in the YAML context. | `unknown_code`. | C: Given each code of Table 8.5 Then three fields. | IF-FEP-24, IR-52 | FR-YML-14 | M | M3 |
| YF-TLS-16 | Every code that the frontend can emit shall appear in Table 8.5, and a code shall appear there only if the frontend can emit it. | The CI lists the codes emitted by the corpus and compares. | CI failure. | I: CI comparison. | IR-51, IR-52 | FR-YML-17 | M | M3 |

### 8.5 Table 8.5 Frontend code catalog for `explain`

The messages are those of Annex B Section 7.6. The cause, resolution, and example below are the content of `explain`.

| Code | Cause | Resolution | Example |
| --- | --- | --- | --- |
| PLG-1001 | No `plugness.yaml` in the directory or any parent. | Run `plugness init` in the project root or pass `--root`. | `plugness init --preset code-worker` |
| PLG-1002 | A path or `file://` value resolves outside the project root. | Keep every reference below the project root. | `instructions: file://../secret.md` |
| PLG-1003 | A link loop or a pack dependency cycle. | Remove one link of the cycle. | pack `a` uses `b`, `b` uses `a` |
| PLG-1004 | A file cannot be opened or read. | Check that the file exists and is readable. | `include: [missing.yaml]` |
| PLG-1005 | A file or the project is larger than the frontend limit. | Split the file; limit 1 MiB per file, 16 MiB in total. | a 2 MiB YAML file |
| PLG-1006 | A symbolic link, junction, or reparse point leaves the project root. | Replace the link by a real directory or file. | `.plugness/policies -> /etc` |
| PLG-1007 | A path is not allowed: reserved name, `..`, backslash, `.yml` file, subdirectory in a kind folder, or a case collision. | Rename or move the file; list files of subdirectories in `spec.include`. | `.plugness/policies/nul.yaml` |
| PLG-1101 | A `use:` entry has no integer version. | Write `plugness:pack/<name>@<integer>`. | `use: [plugness:pack/starter]` |
| PLG-1102 | The pack name is not bundled. | Run `plugness pack list`. | `plugness:pack/starter-x@1` |
| PLG-1103 | The pack has no such version. | Use a listed version. | `plugness:pack/starter@9` |
| PLG-1201 | The content of a pack differs from `packs.lock`, or the pack is not recorded. | Review the pack change, then run `plugness pack lock`. | lock holds an older hash |
| PLG-1301 | An `include` entry matches no file. | Fix the path in `spec.include`. | `include: [extra/]` with an empty directory |
| PLG-1401 | A `use:` entry uses a URL scheme (remote content). | Use a bundled pack or copy the content into the project. | `use: [https://example.com/p@1]` |
| PLG-2001 | A mapping has two equal keys. | Remove one key. | `a: 1` and `a: 2` |
| PLG-2002 | The file uses a YAML anchor or alias. | Repeat the content, or reuse it through `use:`. | `x: &a 1` / `y: *a` |
| PLG-2003 | The file uses a YAML tag. | Remove the tag. | `x: !!str 1` |
| PLG-2004 | The file uses the merge key `<<`. | Write the keys out, or reuse through `use:`. | `<<: {a: 1}` |
| PLG-2005 | The text is not valid YAML of the accepted subset. | Fix the syntax at the given position. | `a: [1, 2` |
| PLG-2006 | A limit of the parser is exceeded (size, depth, nodes, scalar length, items, documents, steps). | Reduce the input below the limit named in the message. | nesting depth 25 |
| PLG-2007 | The file is not UTF-8 or has a forbidden control character. | Save the file as UTF-8. | a Latin-1 file |
| PLG-2008 | A document is not a mapping. | Start each document with `apiVersion`. | `--- 5` |
| PLG-3101 | An envelope member is missing or invalid. | Write `apiVersion`, `kind`, `metadata.name`, `spec`. | no `metadata` |
| PLG-3102 | The `apiVersion` is not supported (error) or is deprecated (warning). | Run `plugness migrate`. | `apiVersion: plugness/v9` |
| PLG-3103 | The `kind` is unknown. | Use one of the 15 kinds. | `kind: Blueprnt` |
| PLG-3104 | A key is not part of the schema. | Fix the spelling; see the hint. | `toools: [Read]` |
| PLG-3105 | A required key is missing. | Add the key. | a Blueprint without `instructions` |
| PLG-3106 | A value has the wrong type (also null). | Write the type named in the message; omit a key instead of a null. | `max_turns: "ten"` |
| PLG-3107 | A value violates a pattern, range, size, uniqueness, or Regex dialect rule (for example an inline flag `(?i)`). | Change the value as the message states. | `session_usd: -1` |
| PLG-3108 | A resource name is invalid. | Use lower-case letters, digits, hyphens; at most 64; not `pack-defaults`. | `name: My_App` |
| PLG-3109 | Two documents in one file define the same kind and name. | Rename one. | two `Policy` named `p` |
| PLG-3111 | A value is not in the allowed set. | Use an allowed value; see the hint. | `fs: read-only` |
| PLG-3114 | A key is not allowed here or a condition for it is not met. | Remove the key or satisfy the condition. | `fence.paths` with `fs: workcell` |
| PLG-3115 | A cross-field rule is violated. | Change the fields as the message states. | a `Check` without `schema` and `commands` |
| PLG-4001 | A referenced resource does not exist. | Define it or fix the name. | `policy: [nope]` |
| PLG-4002 | Two files define the same kind and name. | Rename or delete one. | `policies/a.yaml` and `policies/b.yaml` both define `Policy/p` |
| PLG-4003 | A name refers to a resource of another kind. | Refer to the right kind. | `check: per-review` where `per-review` is a Budget |
| PLG-4004 | A Domain is not declared. | Add it to `Project.spec.domains`. | `domains: [web]` in a Blueprint |
| PLG-5001 | Two layers give values of different shapes to one key. | Make both layers use the same shape. | map against scalar |
| PLG-5002 | `$append` or `$prepend` is used on a value that is not a list. | Use the operator only for lists. | `class: {$append: [x]}` |
| PLG-5003 | Two rules, or a rule and an explicit value, set one target to different values. | Change one of them; file order does not decide. | two rules with different `file_access` |
| PLG-5004 | A rule edits a resource that other Blueprints also use. | Give the target its own resource, or accept the effect on all users. | rule edits Check `report-format` used by two Blueprints |

---

## 9 Diagnostics and Origins (DGN)

Purpose. Give every error a position, a code, a hint, and a statement of where the offending value was written. Crate `iac-model`. Milestone M1. Parents: FR-YML-16, FR-YML-17, AC-RBL-1, AC-RBL-5, AC-RBL-7, EI-4, IR-49..52.

### 9.1 Record

Every diagnostic of the frontend has the members below. They are the members of the diagnostic object of Annex B IR-49 and Annex C Section 1.5, including `resource`, `keyPath`, and `origin` (ADR-040). The frontend sets `resource` and `keyPath` whenever a diagnostic concerns a value of a resource, and sets `origin` when the origin map has an entry for the value (YF-DGN-10).

| Member | Type | Content | In the FEP result (Annex C 1.5) |
| --- | --- | --- | --- |
| `code` | string | `PLG-nnnn` | yes |
| `severity` | `error` or `warning` | | yes |
| `message` | string | Template of Annex B Section 7.6 with the values inserted | yes |
| `hint` | string or null | Did-you-mean text or the fix hint of Annex B | yes |
| `file` | string or null | Project-relative path, `/` separators | yes |
| `line`, `column` | integer or null | 1-based | yes |
| `frontend` | string | `yaml` | yes |
| `more` | string | `plugness explain <code>` | yes |
| `resource` | object or null | `{kind, name}` of the resource concerned | yes (optional, ADR-040) |
| `keyPath` | string or null | Key path in the Annex B syntax (IR-17); a set element is `<path>[<canonical value>]`, for example `spec.tools[Read]` | yes (optional, ADR-040) |
| `origin` | object or null | `{layer, source, keyPath, line, column}` of the offending value | yes (optional, ADR-040) |

The `origin` object members: `layer` (`default`, `pack`, `project`, `blueprint`, `run`; the ontology frontend adds `inferred`), `source` (file path, pack URI, or `run:--set`), `keyPath`, `line`, and `column` (as in Annex B Section 1.4). When `layer` is `pack`, `source` is `plugness:pack/<name>@<int>`, which names the pack. Example (non-normative):

```json
{"code":"PLG-5003","severity":"error","file":"plugness.yaml","line":11,"column":5,"resource":{"kind":"Blueprint","name":"coder"},"keyPath":"spec.fence.fs",
 "origin":{"layer":"project","source":"plugness.yaml","keyPath":"rules[1].apply.guardrails.file_access","line":11,"column":5},
 "message":"rules r-readonly and r-workcell conflict for target Blueprint/coder spec.fence.fs: read_only against workcell",
 "hint":"change one rule; file order does not resolve conflicts","frontend":"yaml","more":"plugness explain PLG-5003"}
```

### 9.2 Table 9.2 Position of a diagnostic

| Situation | `file`, `line`, `column` |
| --- | --- |
| syntax, alias, tag, merge key, duplicate key (2xxx) | the offending token; for a duplicate key the second key |
| unknown key (PLG-3104) | the key |
| wrong type, pattern, enumeration (PLG-3106, 3107, 3111) | the value |
| missing required key (PLG-3105) | the start of the parent mapping |
| unknown reference (PLG-4001) | the referencing value |
| duplicate resource across files (PLG-4002) | the second definition; the first appears in the message |
| value that comes from a pack | the `use:` entry that brought the pack, in the project file (the pack file has no stable name for the user); `origin` carries `layer: pack` and the pack URI as `source` |
| value created by a rule | the key in `rules[<i>]` that created it |
| `--set` argument | `file: null`, `line: null`, `column: null`; the message names the argument index |
| a PLG-1xxx condition on a path | the referencing value; the entry file start when the reference is the entry file |

| ID | Requirement | Parameters / Defaults | Failure behavior | Verification | Src / PROPOSED | Parent | Pri | MS |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| YF-DGN-01 | The frontend shall give every diagnostic the members `code`, `severity`, `message`, `hint`, `file`, `line`, `column`, `frontend`, and `more` as defined in Annex C Section 1.5 (and the members of YF-DGN-10), with `frontend` equal to `yaml` and `more` equal to `plugness explain <code>`. | `hint` is null when Annex B gives none and no suggestion exists. | The core replaces a malformed diagnostic by `fep_protocol_violation` (IF-FEP-16). | C: Given the invalid corpus Then every diagnostic validates against the Annex C shape. | FR-YML-17, EI-4, IF-FEP-16 | FR-YML-17 | M | M1 |
| YF-DGN-02 | The frontend shall place `file`, `line`, and `column` as in Table 9.2. | Columns count Unicode scalar values (YF-SYN-12). | none. | U: one case per row. | FR-YML-16 (example `.plugness/blueprints/coder.yaml:14:5`) | FR-YML-16 | M | M1 |
| YF-DGN-03 | The frontend shall use the message template and the hint of Annex B Section 7.6 for each code and shall not change the template text. | Placeholders are replaced by values; a value longer than 80 characters is cut and ends with `...`. | none. | C: `expected.diagnostics.json` compares codes (and for this frontend, positions). | IR-51, IR-55 | IR-51 | M | M1 |
| YF-DGN-04 | The frontend shall not put a secret into a message, hint, or position text: a value that matches a known secret form of CHK-6005 or that has the type `SecretRef` content shall be shown as `<redacted>`. | Applies to quoted values in all messages. | none. | P: Given random secret-shaped values in any field Then no message contains them. | IR-50, NFR-SEC-04 | IR-50 | M | M1 |
| YF-DGN-05 | The frontend shall return at most `yf.max_diagnostics` = 1000 diagnostics; when more exist it shall return the first 999 in order and one final diagnostic PLG-2006 with `limitName` `diagnostics`. | | PLG-2006. | U: Given 2000 duplicate keys Then 1000 diagnostics, the last PLG-2006. | PROPOSED: output size bound (IF-FEP-07). | FR-FEP-07 | M | M1 |
| YF-DGN-06 | The frontend shall return the diagnostics sorted ascending by (`file` in UTF-16 order, null last; `line`; `column`; `code`; `message`). | Same order on every run and platform. | none. | P: Given a project and a permuted file order Then the same list. | AC-RBL-3, FR-FEP-09 | AC-RBL-3 | M | M1 |
| YF-DGN-07 | The frontend shall report all errors of the failing step (all files, all documents) before it stops, and shall not report errors of a later step. | Steps C1 to C7 of Section 0.2. Warnings never stop the pipeline. | The result has `ir: null` when any error exists (IF-FEP-14). | U: Given one schema error and one reference error Then only the schema error. | AC-RBL-1, IR-53 | AC-RBL-1 | M | M1 |
| YF-DGN-08 | The frontend shall name in a message that is about two places both places (`first defined at {file}:{line}:{col}`), and for a value from a pack the pack as `{name}@{int}`. | The related places are in the message text because Annex C 1.5 has one position. | none. | U: PLG-2001, PLG-4002, PLG-5003, PLG-5001. | PROPOSED | FR-YML-16 | M | M1 |
| YF-DGN-09 | The frontend shall emit a warning (not an error) for PLG-1201, PLG-5004, and a deprecated `apiVersion` (PLG-3102), and shall continue the pipeline after it. | `severity` is `warning`. | none. | U: Given a changed pack content Then `ir` is not null and one warning. | FR-YML-09, IR-53 | FR-YML-09 | M | M1 |
| YF-DGN-10 | The frontend shall set `resource` (`{kind, name}`), `keyPath`, and `origin` on every diagnostic that concerns a value of a resource, and shall write `keyPath` in the notation of Annex B IR-17: a set element as `<path>[<canonical value>]` (for example `spec.tools[Read]`) and a list element as `[n]`. | `origin` is set when the origin map has an entry for the value or for its nearest ancestor (IR-18). For a diagnostic of steps C1 and C2 (no resource) the three members are null. | The core replaces a malformed diagnostic by `fep_protocol_violation` (IF-FEP-16). | U: Given PLG-5003 on `Blueprint/coder` Then `resource` is `{kind: Blueprint, name: coder}`, `keyPath` is `spec.fence.fs`, and `origin` is set. U: Given a diagnostic on the element `Read` of `spec.tools` Then `keyPath` is `spec.tools[Read]`. | IR-49, IR-17; ADR-040, ADR-042 (d) | FR-YML-16 | M | M1 |

---
## 10 Golden Image Support and Conversion (GLD, CNV)

Purpose. The frontend's part of `plugness freeze` / `golden verify` / `run --golden` (the golden image itself is a core artifact, Annex C IF-CLI-23, 24), and the `export` method for `plugness convert`. Crates `iac-packs` (pack content), `iac-tools` (`export`). Milestone M3. Parents: FR-GLD-01..05, FR-CNV-01..05.

### 10.1 What the frontend provides to a golden image

A golden image holds the resolved IR, the pack lock, the frontend lock, and the capability manifest version, and is self-contained (FR-GLD-01, FR-GLD-02). The core writes it. The frontend provides three things: a complete IR, the exact pack content, and a reproducible compile.

| ID | Requirement | Parameters / Defaults | Failure behavior | Verification | Src / PROPOSED | Parent | Pri | MS |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| YF-GLD-01 | The frontend shall list in `inputs` every file and every pack that influenced the `resources` of the IR, so that a project reduced to exactly those files compiles to the same `resources`. | Files read for `file://` inlining count. Files that only get an existence check (`context.references`) do not. | none. | E: Given a compile and a sandbox with only the `inputs` files and the bundled packs When compiled again Then equal `resources` hash. | FR-GLD-02 | FR-GLD-01 | M | M3 |
| YF-GLD-02 | The frontend shall serve, through `packs.show`, the exact files of every pack version named in `inputs`, such that the `contentSha256` recomputed by YF-PCK-04 from the returned files equals the value in `inputs`. | Supports the pack content that a golden image must contain. | `unknown_pack`. | C: Given a compile with 3 packs When `packs.show` is called for each Then the hash matches `inputs`. | FR-GLD-02, YF-PCK-06 | FR-GLD-02 | M | M3 |
| YF-GLD-03 | The IR `resources` shall not depend on the absolute path of the project, the user name, the host name, the time, the operating system, or the locale. | The `frontend.binarySha256` and `inputs[].sha256` differ by build and by file content only. | none. | E: Given a project copied to two directories on Linux and Windows Then equal `resources` hash and equal `inputs` hashes (CRLF files excepted: inputs hash raw bytes). | AC-RBL-3, NFR-PORT-01, IR-33 | FR-GLD-04 | M | M1 |
| YF-GLD-04 | The frontend shall never read `.plugness/state/`, `.plugness/golden/`, `.plugness/generated/`, `.plugness/live/`, `.plugness/schema/`, or `.plugness/ejected/` during `compile`. | `.plugness/packs.lock` is the one file under `.plugness/` besides the kind folders that is read (YF-PCK-14). | none. | U: file-access trace of a compile. | FR-GLD-03 (a golden run reads no source), YF-LDR-06 | FR-GLD-04 | M | M3 |
| YF-GLD-05 | The frontend shall give the same `resources` when compile runs after `golden verify` as before `freeze`, for an unchanged project, so that a difference reported by `golden verify` means a changed source or pack. | Follows from YF-FEP-09. | none. | E: freeze, compile, verify on an unchanged project Then no difference. | FR-GLD-04 | FR-GLD-04 | M | M3 |

### 10.2 Export (IR to YAML files)

Purpose of `export`: render any IR as a YAML project in expanded form (FR-CNV-01, IF-FEP-28). The method receives an IR with `origin` data (from any frontend) and returns files; the core writes them under `--out`.

**File layout.**

| IR resource | File |
| --- | --- |
| `Project` | `plugness.yaml` |
| `Blueprint`, `Policy`, `Shield`, `Brief`, `Check`, `Connector`, `Egress`, `Routes`, `Budget`, `Operations`, `Knowledge`, `Cache`, `Watch` | `.plugness/<folder>/<name>.yaml` with the folders `blueprints`, `policies`, `shields`, `briefs`, `checks`, `connectors`, `egress`, `routes`, `budgets`, `operations`, `knowledge`, `caches`, `watch` |
| `Extension` | `plugness_ext/<name>/extension.yaml` (the extension code is not part of the IR and is not exported) |

One resource per file, one document per file. A `<name>` that is a Windows reserved device name (`con`, `prn`, `aux`, `nul`, `com1` to `com9`, `lpt1` to `lpt9`) gives the file name `_<name>.yaml`.

**Document form.** The first line is `# yaml-language-server: $schema=<relative path to .plugness/schema/<kind>.schema.json>`, then `apiVersion`, `kind`, `metadata.name`, `spec`. No `metadata.description` (the IR has none). The `spec` holds every value of the IR, including the defaults the IR carries. A comment line `# from: <origin>` stands above each key whose subtree has one origin (Table 10.3); when the origins inside a subtree differ, the comments go to the keys or list items inside it.

Table 10.3 Origin comment (`# from: ...`).

| Origin layer | Comment text |
| --- | --- |
| `pack` | `# from: <source>` (for example `# from: plugness:pack/starter@1`) |
| `project`, `blueprint` | `# from: <source>:<line>:<column>`, or `# from: <source>` when the line is unknown |
| `run` | `# from: run:--set` |
| `default` | `# from: plugness:default` |
| `inferred` | `# from: inferred <derivation.rule>` followed by ` <subject>` when a subject is given |
| any other value | `# from: <source>` |

Example (non-normative) of an exported Blueprint.

```yaml
# .plugness/blueprints/coder.yaml
# yaml-language-server: $schema=../schema/blueprint.schema.json
apiVersion: plugness/v1alpha1
kind: Blueprint
metadata:
  name: coder
spec:
  # from: plugness:pack/code-worker@1
  fence:
    fs: workcell
    net: "off"
    shell: "on"
  # from: .plugness/blueprints/coder.yaml:8:3
  instructions: |
    Fix the code so that the tests of the repository pass.
  policy:
    # from: plugness:pack/code-worker@1
    - code-worker-policy
    # from: plugness:pack/code-worker@1
    - code-worker-shell-ask
  # from: .plugness/blueprints/coder.yaml:7:3
  tools: [Bash, Edit, Glob, Grep, Read, Write]
```

| ID | Requirement | Parameters / Defaults | Failure behavior | Verification | Src / PROPOSED | Parent | Pri | MS |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| YF-CNV-01 | The method `export` shall accept every IR that satisfies Annex B and shall return the files of 10.2 for it, for all 15 kinds, without loss of any value of `resources`. | An IR with an invalid structure: `-32602`. The method does not read project files. | `-32602`, reason `invalid_ir`. | C: Given the conformance IRs of every kind Then files are returned. | FR-CNV-01, S-09 | FR-CNV-01 | M | M3 |
| YF-CNV-02 | The method `export` shall return the files sorted ascending by `path` (UTF-16 order), with `/` separators, one document per file, and no file outside `plugness.yaml`, `.plugness/`, and `plugness_ext/`. | | none. | U: ordering and prefix check. | FR-CNV-03; PROPOSED layout | FR-CNV-03 | M | M3 |
| YF-CNV-03 | The exported files shall be in expanded form: they shall contain no `use`, `include`, `rules` shorthand, `$append`, `$prepend`, `pack-defaults`, or `file://` reference, and every value of the IR shall be written out. | `Blueprint.instructions`, `Brief.template`, `Check.schema`, and `Budget.pricing` are written inline. `Project.spec.domains` items are objects. A `path.glob` is written as a list (ADR-042 (a)). | none. | I/U: grep of the output for the forbidden constructs. | FR-CNV-03 | FR-CNV-03 | M | M3 |
| YF-CNV-04 | The exported text shall be in the canonical form of `fmt` (Section 8.2), so that `fmt(export(IR)) = export(IR)`. | Exceptions: the `# from:` comments and the modeline. | none. | P: Given the scenario IRs Then idempotence under `fmt`. | PROPOSED: a converted project should not change on its first `fmt`. | FR-CNV-03 | S | M3 |
| YF-CNV-05 | The method `export` shall write the origin of each value as a comment line `# from: <origin>` directly above the key or list item, in the form of Table 10.3, using the `origin` data of the received IR. | A value without origin entry uses the nearest ancestor entry (IR-18). When the IR carries no `origin`, no comment is written. | none. | U: Given the IR of worked example 2 of Section 5 Then the comment lines of 10.2. | FR-CNV-03 ("the origin is noted in comments") (`# from: plugness:pack/starter@1`) | FR-CNV-03 | M | M3 |
| YF-CNV-06 | The method `export` shall write a string value that is `on` or `off` in double quotes, a `UsdAmount` as a double-quoted decimal string, a `Duration` in its canonical form, and a free-text string whose text begins with `file://` as a block scalar. | The quoting keeps `on` and `off` readable by a YAML 1.1 reader. A free-text field is one of `instructions`, `template`, `reason`. The block scalar form (a literal block with the strip indicator) keeps YF-LDR-15 from reading the text as a file reference, because a reference is recognized only for non-block scalars. | none. | U: Given `instructions` with the literal text `file://x` Then a block scalar, and recompiling gives the same text. | PROPOSED; supports FR-CNV-02 | FR-CNV-02 | M | M3 |
| YF-CNV-07 | The compile of the exported files shall give the same `resources` and so the same snapshot ID as the source IR. | The method shall verify this itself by compiling its own output in memory and comparing the `resources` hashes before it returns. | `-32004`, reason `export_roundtrip_mismatch`, with the paths of the differing resources in `data`. | C: Given all scenarios Then equal ID. F: Given an injected bug in the renderer Then the self-check fails. | FR-CNV-02, FR-CNV-04, IF-CLI-26 | FR-CNV-02 | M | M3 |
| YF-CNV-08 | The output of `export` shall be deterministic: the same IR gives the same bytes, with no time, path, random value, or platform text. | | none. | P: Given the scenario IRs exported twice on two operating systems Then equal bytes. | FR-FEP-09 (same rule), NFR-PORT-01 | FR-CNV-02 | M | M3 |
| YF-CNV-09 | The method `export` shall accept an IR whose `origin` entries come from the ontology frontend (`subject`, `derivation`, layer `inferred`) and shall render them by Table 10.3. | | none. | C: Given an IR from `plugness-onto` Then the files compile to equal `resources`. | FR-CNV-04 (both directions), FR-ONT-08 | FR-CNV-04 | M | M3 |
| YF-CNV-10 | The method `export` shall not restore packs, shorthand, or `$append`, and shall not try to recognize pack content in the IR. | Recognition and restore are a later feature (M6). | none. | I: Given an IR equal to the `starter` pack content Then `use:` is absent. | FR-CNV-03, FR-CNV-05 | FR-CNV-03 | M | M3 |

---

## 11 Protocol Conformance (FEP)

Purpose. What `plugness-frontend-yaml` shall do as an FEP server so that the core accepts it (Annex C Section 2). The binary is `plugness-frontend-yaml`, built from the crate of that name. Milestone M1 (`handshake`, `detect`, `compile`), M3 (the rest). Parents: FR-FEP-01..12, EI-22, NFR-DC-01, NFR-SEC-03.

| ID | Requirement | Parameters / Defaults | Failure behavior | Verification | Src / PROPOSED | Parent | Pri | MS |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| YF-FEP-01 | The frontend shall answer `handshake` with `name` `yaml`, its semantic version, `protocol` `1`, `irVersion` and `irVersions` `["plugness.dev/ir/v1alpha1"]`, and the list of implemented optional methods in `capabilities`. | Capabilities of release 1 at its milestone: M1 `init`; M3 `schema`, `fmt`, `explain`, `packs.list`, `packs.show`, `packs.eject`, `export`; M7 `migrate`. The list is truthful (IF-FEP-12). | `-32602` if `protocol` is missing. | C: Given the core handshake Then the object of IF-FEP-17. | IF-FEP-17, IF-FEP-11 | FR-FEP-03 | M | M1 |
| YF-FEP-02 | The frontend shall answer `detect` with the entry path per YF-LDR-02 and shall answer any method other than `handshake` before `handshake` with the error `-32001` reason `fep_not_initialized`. | | `-32001`. | C: Given `compile` as the first call Then `-32001`. | IF-FEP-09, IF-FEP-18 | FR-FEP-02 | M | M1 |
| YF-FEP-03 | The frontend shall read `compile` params `root` (absolute path), `selector` (default `{domain: null, blueprint: null}`), and `args.set` (default `[]`), shall reject any other key with `-32602`, and shall return the IR of the whole project in every case. | `selector.blueprint` only decides the target of an unprefixed `--set` (YF-MRG-15). `selector.domain`, when not null, shall name a declared Domain. The IR is never restricted by the selector. | `-32602`; PLG-4004 for an undeclared Domain. | C: Given `selector.blueprint = "coder"` Then the IR holds all resources. | IF-FEP-19, ISS-C-07 (the proposed reading) | FR-FEP-03 | M | M1 |
| YF-FEP-04 | The frontend shall return as `ir` an object with the members `irVersion`, `frontend`, `inputs`, and `resources` and no other member, where `frontend.name` is `yaml`, `frontend.version` is the semantic version of the build, and `frontend.binarySha256` is the SHA-256 of the executable file, and where `inputs` is sorted ascending by `path` without duplicates. | The hash is computed from the file that is running (`current_exe`) at the first `compile`, and cached in memory for the process. | `-32004` reason `frontend_failure` if the executable cannot be read. | C: Given the result Then the shape and the sort order. | IF-FEP-19, Annex B IR-01..04 | FR-FEP-03 | M | M1 |
| YF-FEP-05 | The frontend shall return a configuration problem as a `diagnostics` entry in a normal result, with `ir: null` when any error exists, and shall use JSON-RPC errors only for protocol faults. | A found error never ends the process. | per IF-FEP-14. | C: Given a YAML syntax error Then `ir: null` and a PLG-2005. | FR-FEP-12, IF-FEP-13, IF-FEP-14 | FR-FEP-12 | M | M1 |
| YF-FEP-06 | The frontend shall not return an IR larger than `yf.max_ir_bytes` = 8388608 bytes of canonical JSON, more than 2048 resources, or deeper than 32 levels, and shall instead return `ir: null` with a diagnostic. | The core would reject such an IR with PLG-3003 (IR-12); the early diagnostic carries the YAML cause. | PLG-2006 `ir_bytes`, `ir_resources`, `ir_depth`. | U: Given a generated project with 2049 resources Then PLG-2006. | IR-12; PROPOSED | FR-FEP-07 | M | M1 |
| YF-FEP-07 | The frontend shall write only protocol responses to standard output, one JSON value per line, UTF-8, each with `"jsonrpc":"2.0"` and the id of the request; shall write logs only to standard error; shall handle requests one at a time in arrival order; and shall exit with code 0 within 5 s after the end of standard input. | No banner, no progress output. | A protocol violation by the core: `-32600`. | C: Given the IF-FEP-01..05 tests Then pass. | IF-FEP-01, 02, 04, 05 | FR-FEP-01 | M | M1 |
| YF-FEP-08 | The frontend shall not use the network, shall not start another process, shall not write any file, and shall read only the files of Section 2 (YF-LDR-06) and the environment variables of the allow list `PATH`, `SystemRoot`, `TMPDIR`, `TEMP`, `TMP`, `LANG`, `LC_ALL`, `PLUGNESS_ROOT`. | The build has no network crate in its dependency tree. | none. | I: dependency list. E: Given a network-blocked sandbox Then `compile` succeeds. F: file-access trace shows no write. | FR-FEP-08, IF-FEP-08, IF-FEP-29, IF-FEP-03 | FR-FEP-08 | M | M1 |
| YF-FEP-09 | The `compile` result `resources` shall be a pure function of the bytes of the files in `inputs`, the embedded packs, the embedded schema asset, the request params, and the build, so that two runs on one input give equal `resources`. | Forbidden sources of difference: unordered map iteration in any output or decision, thread scheduling, time, random numbers, process IDs, locale, the current directory other than the root, floating point, file system order, and platform line ends. Ordered maps (insertion or sorted) are required in `iac-merge` and `iac-model`. | PLG-8101 is reported by the core when two runs differ. | P/C: `plugness validate --reproduce` over all scenarios and 200 generated projects on both operating systems gives no PLG-8101. | FR-FEP-09, IF-FEP-30 | FR-FEP-09 | M | M1 |
| YF-FEP-10 | The frontend shall keep no state between `compile` calls and shall read the files again on each call; a cache is allowed only if keyed by the SHA-256 of the file bytes. | Prevents a stale read after a file change (FR-FEP-11 relies on `inputs` data). | none. | E: Given a file changed between two compiles Then the second result differs. | FR-FEP-10, FR-FEP-11, FR-FEP-12 | FR-FEP-12 | M | M1 |
| YF-FEP-11 | The frontend shall catch every panic in a request, shall answer it with `-32004` reason `frontend_failure`, and shall stay able to answer the next request. | The panic text goes to standard error (first 4 KiB are read by the core, IF-FEP-02). | `-32004`. | F: inject a panic Then `-32004` and a following `handshake` works. | AC-RBL-8, IF-FEP-13 | FR-YML-02 | M | M1 |
| YF-FEP-12 | The frontend shall finish a `compile` of a project at the limits of Table 0.3 within `frontend.compile_timeout` (30 s) and every other method within `frontend.light_timeout` (10 s). | | The core kills the process (`frontend_timeout`). | M: Given a generated project at 90 percent of every limit Then under 10 s on the reference machine. | IF-FEP-07; PROPOSED margin | FR-FEP-07 | M | M1 |
| YF-FEP-13 | The frontend shall emit no diagnostic outside `PLG-1xxx` to `PLG-5xxx`, and the explain catalog (Table 8.5) shall cover every code it emits. | | The core replaces other codes (IF-FEP-16). | C: Given the invalid corpus Then all codes lie in the range. | IF-FEP-16, FR-YML-17 | FR-YML-17 | M | M1 |
| YF-FEP-14 | The frontend shall use only the core `spec` schema asset that is embedded at build time and shall not read a schema from the project or from the network. | | none. | I. | Baseline | FR-YML-07 | M | M1 |

---

## 12 Tests (TST)

Purpose. The test obligations of repository Y: unit and property tests, shared scenarios, corpus, fuzzing, determinism, round trip, security, and performance measurement. Milestone M1 unless stated. Parents: FR-YML-02, FR-YML-19, FR-FEP-09, FR-CNV-04, NFR-MNT-01, NFR-MNT-02, NFR-MNT-05, NFR-PERF-04, NFR-PERF-07, NFR-SEC-03, NFR-PORT-01, AC-RBL-3, AC-RBL-8.

### 12.1 Directory layout

```text
plugness-iac/
├─ corpus/valid/<area>/<case>/            # input files and expected.ir.json (resources only)
├─ corpus/invalid/<code>/<case>/          # input files and expected.diagnostics.json
├─ corpus/fuzz/<target>/                  # seeds; corpus/fuzz/regress/<target>/ for fixed crashes
├─ scenarios/<name>/                      # YAML source of a shared scenario
├─ conformance/                           # pinned copy of the core corpus (version in conformance/VERSION)
├─ tests/TRACE.yaml                       # YF requirement ID -> test names
└─ packs/<name>/<version>/probe/          # pack probe projects
```

### 12.2 Requirements

| ID | Requirement | Parameters / Defaults | Failure behavior | Verification | Src / PROPOSED | Parent | Pri | MS |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| YF-TST-01 | Every requirement `YF-*` of this annex shall have at least one automated test (or, for method I and D, a CI check or a recorded demonstration), and the file `tests/TRACE.yaml` shall map each ID to the test names; CI shall fail when an ID has no entry or when a named test does not exist. | Test names start with `yf_<area>_<nn>`. | CI failure. | I: CI script. | NFR-MNT-05 (traceability), `00-conventions.md` Section 6 | NFR-MNT-05 | M | M1 |
| YF-TST-02 | The repository shall contain the YAML source of the shared scenarios `minimal-project`, `code-worker-basic`, `readonly-reviewer`, `policy-argv-first-match`, `policy-default-deny`, `limits-violation`, `fence-vs-write`, `wildcard-tools`, `budget-per-review`, `egress-allowlist`, `routes-intent`, `delegate-and-links`, and `link-cycle`, and its CI shall compile each and compare the `resources` with `expected.ir.json` (and the diagnostic codes with `expected.diagnostics.json` for the error scenarios). | The core corpus version is pinned in `conformance/VERSION`. The expected error codes: `limits-violation` PLG-5101, `fence-vs-write` PLG-6001, `wildcard-tools` PLG-6002, `link-cycle` PLG-6006 (core codes; the frontend must produce an IR so that the core reports them). | CI failure. | C: CI run. | NFR-MNT-02, FR-IR-08 | NFR-MNT-02 | M | M1 (first 3), M3 (rest), M4-M5 (service-specific) |
| YF-TST-03 | The repository shall contain the denial scenarios `readonly-write-denied`, `net-closed-web-on-rejected`, and `shield-basic-secret-blocked`, and a change to `readonly`, `net-closed`, or `shield-basic` shall add a denial scenario. | `net-closed-web-on-rejected` expects PLG-5101. | CI failure. | I/C. | FR-YML-19 | FR-YML-19 | S | M1 |
| YF-TST-04 | The invalid corpus shall hold at least one case for every code in Table 8.5, at least three cases for each of PLG-2001 to PLG-2007, PLG-3104, PLG-3106, PLG-3107, and PLG-4001, and each case shall state the expected code, file, line, and column. | The test compares the sorted list of (code, file, line, column). | CI failure. | C: CI run. | AC-RBL-1, FR-YML-17 | FR-YML-17 | M | M1 |
| YF-TST-05 | The syntax corpus shall hold at least 150 accepted and 150 rejected documents that cover every row of Table 1.2 and every construct of YF-SYN-03 to YF-SYN-08, YF-SYN-17. | | CI failure. | C. | FR-YML-01 | FR-YML-01 | M | M1 |
| YF-TST-06 | The repository shall have fuzz targets `syntax`, `loader_paths`, `merge`, `template`, `rules`, `didyoumean`, `fmt`, and `export`; CI shall run each for at least 60 s on every change to its crate and for at least 1 h each night; any crash, any panic, any run above `yf.fuzz.input_timeout` = 5 s, and any memory use above 256 MiB shall fail the run. | Seeds: at least 100 per target taken from the valid and invalid corpora. A fixed crash is stored in `corpus/fuzz/regress/<target>/` and replayed on every run. Memory and time for inputs up to the limits of Table 1.3. | CI failure. | P: CI run; nightly report with zero findings. | AC-RBL-8, FR-YML-02, NFR-SEC-03 | FR-YML-02 | M | M1 |
| YF-TST-07 | The repository shall have property tests for: parse-print stability of `fmt` (idempotence and equal `resources`), independence of the IR from the file order, canonical order of all sets, `$append`/`$prepend` equal to the formula of YF-MRG-08, the pack hash independence from line ends, `export` then `compile` giving equal `resources` for random IRs generated from the Annex B schemas, and the did-you-mean best match for random edits. | At least 1000 random cases per property per run. | CI failure. | P. | AC-RBL-3, FR-CNV-02, FR-YML-14 | AC-RBL-3 | M | M3 |
| YF-TST-08 | CI shall run the whole scenario set and `plugness validate --reproduce` on Linux x64 and Windows x64, and the IR `resources` hash of a scenario shall be equal on both. | | CI failure. | C. | NFR-PORT-01, FR-FEP-09 | NFR-PORT-01 | M | M1 |
| YF-TST-09 | The conformance suite shall include the round trip `YAML project -> IR -> ontology files -> IR'` and `ontology project -> IR -> YAML files -> IR'` for every shared scenario, with `resources` equal, in both directions. | The YAML side tests `export` and `compile`; the ontology side belongs to Annex D2. | CI failure. | C. | FR-CNV-04 | FR-CNV-04 | M | M3 |
| YF-TST-10 | The security tests shall cover: aliases and merge keys that would expand exponentially if supported, a file of 1 MiB + 1 byte, nesting 25, 100001 nodes, a 65537-byte scalar, a symbolic link, a junction, a `..` chain, an absolute path, a drive-letter path, a UNC path, every reserved device name, a case collision, a path of 241 characters, a `file://` target outside the root, a link swapped after the check, and a bidirectional control character; each shall give the stated code and no crash. | Junction tests run on the Windows runner only. | CI failure. | F/P. | NFR-SEC-03, AC-WCL-6, YF-LDR-09..12 | NFR-SEC-03 | M | M1 |
| YF-TST-11 | The performance protocol shall measure, with a benchmark harness on the reference machine of the project, (a) parse throughput in MiB per second for 1 MiB files of each shape (block mapping, flow mapping, long block scalar), (b) the time of one `compile` of a generated project with 100 files and about 500 KB, 30 runs after 3 warm-up runs, reporting the median and the 95th percentile, and (c) the start-up time of the binary to the first `handshake` answer, and shall store the numbers as CI artifacts. | Targets (PROPOSED): parse at least 20 MiB/s; `compile` of 100 files at most 250 ms at the 95th percentile (half of the 500 ms of NFR-PERF-04, which includes the core); `handshake` at most 50 ms. The compile time is reported, not gated (NFR-PERF-07). | A missed target is recorded and reported; it does not fail CI. | M. | NFR-PERF-04, NFR-PERF-07; frontend targets PROPOSED [PD-D1-07] | NFR-PERF-04 | C | M3 |
| YF-TST-12 | Every YAML listing in the normative parts of this annex (the six packs, the presets, the worked examples) shall be extracted by a test and compiled, and the result shall equal the stated result where one is given. | The packs are compiled through YF-PCK-19. | CI failure. | E. | NFR-MNT-05 | NFR-MNT-05 | S | M3 |
| YF-TST-13 | The unit tests of each crate `iac-syntax`, `iac-loader`, `iac-model`, `iac-packs`, `iac-merge`, `iac-rules`, `iac-tools` shall reach at least 85 percent line coverage. | | CI report. | M. | PROPOSED | NFR-MNT-01 | C | M3 |

---
## 13 Coverage Statement

### 13.1 Requirement counts

| Area | IDs | Count | Priority M / S / C | Milestones |
| --- | --- | --- | --- | --- |
| SYN | YF-SYN-01..17 | 17 | 16 / 1 / 0 | M1 (one M3) |
| LDR | YF-LDR-01..19 | 19 | 17 / 2 / 0 | M1 (one M5) |
| ENV | YF-ENV-01..22 | 22 | 21 / 1 / 0 | M1 |
| PCK | YF-PCK-01..27 | 27 | 26 / 1 / 0 | M1, M3, M5 |
| MRG | YF-MRG-01..20 | 20 | 20 / 0 / 0 | M1 |
| RUL | YF-RUL-01..18 | 18 | 18 / 0 / 0 | M1 |
| BRF | YF-BRF-01..13 | 13 | 11 / 2 / 0 | M1 (one M3) |
| TLS | YF-TLS-01..16 | 16 | 15 / 1 / 0 | M1, M3, M7 |
| DGN | YF-DGN-01..10 | 10 | 10 / 0 / 0 | M1 |
| GLD | YF-GLD-01..05 | 5 | 5 / 0 / 0 | M1, M3 |
| CNV | YF-CNV-01..10 | 10 | 9 / 1 / 0 | M3 |
| FEP | YF-FEP-01..14 | 14 | 14 / 0 / 0 | M1 |
| TST | YF-TST-01..13 | 13 | 9 / 2 / 2 | M1, M3 |
| **Total** | | **204** | 191 / 11 / 2 | |

### 13.2 Coverage of parent requirements

| Parent | Covered by |
| --- | --- |
| FR-YML-01 | YF-SYN-01 to 12, YF-SYN-16, YF-LDR-16 |
| FR-YML-02 | YF-SYN-14, YF-SYN-15, YF-FEP-11, YF-TST-06 |
| FR-YML-03 | YF-LDR-01 to 06 |
| FR-YML-04 | YF-LDR-09 to 13, 15, 17, YF-PCK-10 |
| FR-YML-05 | YF-LDR-08 |
| FR-YML-06 | YF-LDR-14, YF-LDR-18 |
| FR-YML-07 | YF-ENV-01 to 12, 20, 22 |
| FR-YML-08 | YF-MRG-01 to 10, 15, 17, 19, YF-PCK-09, 11, YF-ENV-14 |
| FR-YML-09 | YF-PCK-02, 04, 05, 07, 13 to 15 |
| FR-YML-10 | YF-PCK-01, 03, 16 to 18, 21 to 25, 27 |
| FR-YML-11 | YF-PCK-08, 20, YF-MRG-10 |
| FR-YML-12 | YF-RUL-01 to 17, YF-ENV-15, YF-MRG-16 |
| FR-YML-13 | YF-RUL-18 |
| FR-YML-14 | YF-TLS-01 to 16, YF-SYN-13 |
| FR-YML-15 | YF-TLS-02, 03 |
| FR-YML-16 | YF-MRG-13, 14, 18, YF-RUL-17, YF-DGN-02, 08, 10, YF-BRF-06 |
| FR-YML-17 | YF-DGN-01, 03, 07, YF-ENV-18, 19, YF-FEP-13, YF-TLS-16, YF-TST-04 |
| FR-YML-18 | YF-ENV-21, YF-ENV-16, YF-MRG-18 |
| FR-YML-19 | YF-PCK-19, 26, YF-TST-03 |
| FR-GLD-01..05 (frontend part) | YF-GLD-01 to 05, YF-PCK-06 |
| FR-CNV-01..05 | YF-CNV-01 to 10, YF-TST-09 |
| FR-FEP-01..12 (frontend part) | YF-FEP-01 to 14, YF-LDR-02 |
| AC-RBL-1..8 | AC-RBL-1: YF-DGN-07, YF-ENV-18; AC-RBL-2: YF-SYN-04 to 07; AC-RBL-3: YF-LDR-07, YF-MRG-17, YF-DGN-06, YF-FEP-09; AC-RBL-4: YF-RUL-07 to 15; AC-RBL-5: YF-RUL-16, YF-MRG-11, 16; AC-RBL-6: YF-MRG-12; AC-RBL-7: YF-MRG-13, YF-RUL-17; AC-RBL-8: YF-SYN-14, 15, YF-TST-06 |
| X-06 / X-07 | YF-RUL (all) / YF-SYN-04 to 06 |
| AC-BRF-1, AC-BRF-2 | YF-BRF-01 to 12 |

### 13.3 Coverage of the source documents

| Source | Where covered |
| --- | --- |
| Baseline | Presets 8.1; pack list, `use:`, lock, show, eject: Section 4; pack content 4.4 |
| Baseline | Section 2 (discovery, folders, include, links, cycles, multi-document, no interpolation, `secret://`) |
| Baseline | Section 3; field names are those of Annex B |
| Baseline | Section 5 |
| Baseline | Policy structure: YF-ENV-16, packs 4.4; `rules:` shorthand: Section 6; seven `when` values: Table 6.3 |
| Baseline | Pipeline 0.2; error ranges: Sections 1 to 6 and 9 |
| Baseline | Core (plan, Reader, apply); not in this annex |
| Baseline | Section 9, YF-TLS-04 to 07, 12 to 16 |
| Baseline | YF-LDR-04, `Extension` kind in YF-ENV-04 |
| Baseline | YF-TLS-13 (annotations), YF-TLS-08 to 11 (migrate) |
| Baseline | Section 6.5 (Example 1), Section 7 |
| Baseline | Sections 10 and 11 |
| Baseline | Sections 1 to 12 (crates, packs, golden, build rules) |
| Baseline X-06, X-07 | Sections 1 and 6 |
| Baseline: AC-RBL-1..8 | 13.2 |
| Baseline | YF-SYN-04 to 06, 11, YF-LDR-09 to 13 |

### 13.4 Priority totals

M: 191, S: 11, C: 2 (total 204). The `S` and `C` requirements are those whose sources use "should" or whose loss does not break the release gate: S = YF-SYN-17, YF-LDR-08, YF-LDR-11, YF-ENV-11, YF-PCK-26, YF-BRF-10, YF-BRF-13, YF-TLS-02, YF-CNV-04, YF-TST-03, YF-TST-12; C = YF-TST-11, YF-TST-13. The counts in 13.1 are the totals of the requirement tables.

---

## 14 Issues Found

Disposition (2026-11-05, ADR-044): every issue below is closed. The resolution stated in its row is adopted, and the text of this annex already reflects it. Numeric `[PD-D1-*]` tags are provisional defaults (ADR-028). Items tagged `[UNVERIFIED:G0-nn]` are gates (ADR-045).

### 14.1 Conflicts, gaps, and ambiguities in the sources and in other annexes

| ID | Issue | Resolution in this annex | Disposition |
| --- | --- | --- | --- |
| ISS-D1-01 | Annex C Section 1.5 (Diagnostic) had no `keyPath`, `resource`, or `origin` member, but Annex B IR-49 lists `resource` and `keyPath`, and the YAML `origin` object (layer, source, keyPath, line, column) is needed in diagnostics. | The frontend sends the full record (Section 9.1, YF-DGN-10) with `resource` as `{kind, name}`; related places are still written into the message (YF-DGN-08). Decision: ADR-040. | Closed. Accepted (ADR-044): Annex C 1.5 carries the optional `resource`, `keyPath`, and `origin` members. |
| ISS-D1-02 | Annex C IF-FEP-19 lists the origin layers `default, pack, project, blueprint, run` and shows `source: "--set"` for a run argument; Annex B 1.4 adds `inferred` and fixes `run:--set`. | D1 follows Annex B. | Closed. Accepted (ADR-044): Annex B 1.4 governs the layers and the run source. |
| ISS-D1-03 | FR-YML-09 says the frontend records packs in `.plugness/packs.lock`, PLG-1201 says "update packs.lock", but IF-FEP-29 forbids frontend writes. | The core operation `plugness pack lock` refreshes the lock from the frontend's `packs.list` and `packs.show`; the frontend never writes the file and `init` returns no lock (YF-PCK-13 to YF-PCK-15). Decision: ADR-040. | Closed. Accepted (ADR-044): the command and the library call exist in Annex C. |
| ISS-D1-04 | `plugness run --brief brief.yaml` passes a values file outside the project to the core. The FEP has no method to parse or validate such a file (RS-BRIEF-13). | YF-BRF-13: the core checks a run-time Brief file with RS-BRIEF-06 to RS-BRIEF-10 itself; the frontend checks the instances in `.plugness/briefs/`. | Closed. Accepted (ADR-044): the core, not the frontend, checks a run-time Brief file (`brief_file`). |
| ISS-D1-05 | RS-TYPE-13 did not say whether inline flags (`(?i)`), `\b`, non-capturing groups, and Unicode classes are allowed; the first draft of `shield-basic` used `(?i)`, `\b`, `(?:...)`. | Annex B RS-TYPE-13 fixes the dialect: `\b` and `(?:...)` are allowed, inline flags are not. The packs spell out each letter (Table 4.4.0); YF-ENV-22 rejects an inline flag. Decision: ADR-042 (b). | Closed. Accepted (ADR-044). |
| ISS-D1-06 | `$append` or `$prepend` on a field that the core fills with a non-empty default (`Blueprint.shield`, `Egress.ports`) gives a different result if the base is empty or the default. | YF-MRG-19 reads the `default` keyword of the embedded schema asset. | Closed. Accepted (ADR-044): the embedded schema asset carries `default` for every field with a default. |
| ISS-D1-07 | Annex B normalizes `set<T>` but did not normalize the `required` array inside a `JsonSchemaSubset`. | The YAML frontend sorts `required` ascending in every schema it emits (YF-MRG-09, YF-RUL-12). Decision: ADR-042 (c). | Closed. Accepted (ADR-044). |
| ISS-D1-08 | Annex A2 DR-BRF-05 gives template size 16384 bytes, value type "number", the escape `\{{`, and depth 8; Annex B RS-BRIEF-04 gives 65536 bytes and integers only and has no escape or depth. | D1 takes size and types from Annex B and the escape and depth from A2 (YF-BRF-01, 02). | Closed. Accepted (ADR-044): this reading is adopted; Annex B governs a difference. |
| ISS-D1-09 | `Project.classes{}.model` is one string, but the model names of the hosts `claude` and `codex` differ (`[UNVERIFIED:G0-03]`). The `starter` values `haiku`, `sonnet`, `opus` are `claude` style names. | The pack uses those names; a `codex` project overrides the classes in its own project (Annex B 3.16.1). Decision: ADR-041. | Closed. Accepted (ADR-044): no host alias table is added. |
| ISS-D1-10 | The tool `link-checker` of the original design text is neither a host built-in tool nor `<connector>.<tool>` (RS-BLUEPRINT-06), so the core reports PLG-4001. The Blueprint of the original design text has no `tools`, which is required. | The preset adds `tools`; the original example is reproduced as written and is non-normative. | Closed. Accepted (ADR-044): in a real project `link-checker` is the name of a tool that a Connector provides. |
| ISS-D1-11 | `starter` defines no `Policy`, so a Blueprint with only `starter` denies every call. The core default `shield: [shield-basic]` fails with PLG-4001 when no pack brings that Shield. | Presets always add `readonly`, `code-worker`, or `reviewer`; `starter` uses `shield-basic` (RS-PACK-01). | Closed. Accepted (ADR-044): `starter` carries no Policy (fail closed). |
| ISS-D1-12 | The operator deny rules match the program names `plugness` and `plugness.exe` only (RS-POLICY-11). They do not stop `/usr/local/bin/plugness`, `env plugness ...`, `bash -c "plugness approve"`, `sudo`, or a renamed copy. | The residual risk is reported by `doctor` (IF-CLI-10). The rules equal RS-PACK-07. | Closed. Accepted (ADR-044): the first token is matched as written. |
| ISS-D1-13 | FR-YML-15 says "two files, at most 20 lines". The `multi-agent` preset has 32 lines. | The 20-line limit applies to all presets but `multi-agent` (40). The `packs.lock` is written by the core, not by the preset. | Closed. Accepted (ADR-044). |
| ISS-D1-14 | `pack eject` cannot turn the default fragments (`Project`, `Blueprint`) into project resources: the Project is one document that already exists, the core does not overwrite, and a Blueprint fragment applies to all Blueprints. | Snippet files under `.plugness/ejected/` (Table 4.3). | Closed. Accepted (ADR-044): the manual merge of the snippets. |
| ISS-D1-15 | A golden image holds no content of the files named in `context.references`, and `plugness run --golden` is said to read no source files. Those references are read at run time. | The URIs stay in the IR; the content is not frozen. | Closed. Accepted (ADR-044): `freeze` does not store referenced content. |
| ISS-D1-16 | The frontend needs a code for "a rule edits a resource that other Blueprints use" (PLG-5004, warning), a second message of PLG-1201 (pack not recorded), PLG-3102 as a warning for deprecated versions, and PLG-2006 for IR limits, pack depth, and the diagnostic cap. | Used as stated; PLG-5004 is in Annex B 7.6 and PLG-1201 carries the hint `run plugness pack lock`. | Closed. Accepted (ADR-044). |
| ISS-D1-17 | ISS-C-07: the meaning of `compile.selector`. | The IR is never restricted; `selector.blueprint` selects the target of an unprefixed `--set`; an undeclared `selector.domain` is PLG-4004 (YF-FEP-03). | Closed. Accepted (ADR-044). |
| ISS-D1-18 | The role id of the original design text is `document_reviewer` (underscore) while a Blueprint name has no underscore (`document-reviewer` in the original design text). | `role` matches the Blueprint whose name equals the role with `_` replaced by `-` (YF-RUL-03). | Closed. Accepted (ADR-044). |
| ISS-D1-19 | A pack with a `Project` fragment used in `Blueprint.spec.use` would skip the fragment silently. | `scope: project` makes it an error (YF-PCK-08); `scope: any` packs skip the Project fragment by design. | Closed. Accepted (ADR-044). |
| ISS-D1-20 | FR-YML-03 lists kind folders and `include` as sources; Annex B 3.15 puts `Extension` declarations at `plugness_ext/<name>/extension.yaml`. | The loader reads that path by convention (YF-LDR-04). | Closed. Accepted (ADR-044). |
| ISS-D1-21 | The original design text puts reference resolution (stage 4) before merge (stage 5), but merge, packs, and the core defaults create references. | The frontend checks references as written (YF-ENV-19); the core checks the result (PLG-4xxx owner `C`). | Closed. Accepted (ADR-044): the double check. |
| ISS-D1-22 | The frontend emits all resources of every pack in effect. For a project without a Blueprint, `shield-basic` is unreferenced and the core gives PLG-6009. | The case is degenerate and is accepted. | Closed. Accepted (ADR-044): no emission by reachability. |
| ISS-D1-23 | The original design text lets a Project rule override a Blueprint field, but D8 says the Blueprint overrides the Project. | Rules are evaluated after the Blueprint document, and a contradiction with an explicit Blueprint value is an error (PLG-5003), not an override (YF-RUL-16). Decision: ADR-044. | Closed. Accepted (ADR-044): PLG-5003 is the intended strength of a rule. |
| ISS-D1-24 | Of the 16 `apply` keys of Table 6.2, 5 and `on_unavailable` are in the sources; the other 11 are added so that all seven `when` values have an effect. | Marked PROPOSED. Decision: ADR-031. | Closed. Accepted (ADR-031): the added keys stay. |
| ISS-D1-25 | `frontend.binarySha256` is computed by the frontend itself, so a tampered frontend can state any value. `frontends.lock` is checked only before the start (IF-FEP-06). | The frontend computes the hash from its executable (YF-FEP-04). | Closed. Accepted (ADR-044): the core overwrites the field with the hash locked in `frontends.lock`. |
| ISS-D1-26 | The layout of `.plugness/pricing.yaml` (`Budget.pricing: file://...`) is not given. | The file holds the `pricing` object of Annex B 3.10 (`version`, `models`) as a mapping (YF-LDR-15). | Closed. Accepted (ADR-044). |

### 14.2 Items that depend on unverified external facts

These items are gates, not issues (ADR-045). Each stays tagged and is closed by the spike test of Annex F.

| ID | Item | Tag |
| --- | --- | --- |
| ISS-D1-27 | Tool names in the packs and in `WRITE_TOOLS` and `SHELL_TOOLS` (`Read`, `Grep`, `Glob`, `Write`, `Edit`, `MultiEdit`, `NotebookEdit`, `Bash`, `PowerShell`, `cmd`, `apply_patch`). | `[UNVERIFIED:G0-01, G0-05]` |
| ISS-D1-28 | Model and effort names in the `starter` Class presets. | `[UNVERIFIED:G0-03]` |
| ISS-D1-29 | The YAML parser: hand-written subset parser (reference) or an event parser with a pre-scan. | `[UNVERIFIED:G0-14]` |
| ISS-D1-30 | The Windows call that gives the real path of an open handle and the detection of junctions and reparse points (YF-LDR-10, 11). | `[UNVERIFIED:G0-12]` |

### 14.3 Design choices (accepted)

Each choice below is accepted (ADR-031).

| ID | Choice |
| --- | --- |
| ISS-D1-31 | Stricter than the sources: bidirectional control characters are rejected (YF-SYN-17); paths that differ only in case or Unicode normalization are rejected (YF-LDR-12); typed keys are not used (YF-SYN-08); the merge key is rejected in quoted form too (YF-SYN-06). Accepted (ADR-031). |
| ISS-D1-32 | `limits.deny_rules` accumulate across layers and cannot be replaced, unlike every other list (YF-MRG-10). Accepted (ADR-031). |
| ISS-D1-33 | A `Blueprint` generates at most five resources by name convention (`<bp>-rules-deny`, `<bp>-rules-allow`, `<bp>-rules`, `<bp>-output`, `<bp>-brief`); the names are part of the `explain compile` contract (YF-RUL-15). Accepted (ADR-031). |
| ISS-D1-34 | `shield-basic` leaves out a plain e-mail pattern, uses `on_flag: mark`, and has no card checksum; the thresholds and patterns are those of Annex B 3.16 (RS-PACK-06, RS-PACK-08). Accepted (ADR-041). |
| ISS-D1-35 | The pack `contentSha256` algorithm (YF-PCK-04) and the `PackMeta` pseudo-kind are the author's; the sources give only "name, integer version, content hash". Accepted (ADR-031). |

### 14.4 Numeric tags (provisional defaults)

All values are provisional defaults (ADR-028). They are reviewed after the measurements of Annex F.

| ID | Item | Default value | Where |
| --- | --- | --- | --- |
| PD-D1-01 | File and project size, file count | 1 MiB, 16 MiB, 1024 files | Table 0.3, YF-LDR-16 |
| PD-D1-02 | Parser depth, nodes, scalar bytes, items per collection, documents per file | 24, 100000, 65536, 8192, 256 | Table 1.3 |
| PD-D1-03 | Parser fuel | 64 x bytes + 10000 | YF-SYN-14 |
| PD-D1-04 | Diagnostic cap | 1000 | YF-DGN-05 |
| PD-D1-05 | Class `max_turns` of `fast`, `standard`, `deep` | 20, 40, 80 | 4.4.6 |
| PD-D1-06 | `shield-basic` `max_bytes` and the pattern list | 524288; 6 input and 10 output patterns | 4.4.1 |
| PD-D1-07 | Frontend compile time target for 100 files | 250 ms at the 95th percentile; parse 20 MiB/s; start-up 50 ms | YF-TST-11 |
| PD-D1-08 | Fuzz run times and limits | 60 s per change, 1 h nightly, 5 s per input, 256 MiB | YF-TST-06 |
| PD-D1-09 | Did-you-mean threshold | `min(3, max(1, floor(len/3)))` | YF-ENV-10 |
| PD-D1-10 | Link hops, pack depth, set arguments, include entries | 40, 8, 256, 1024 | Table 0.3 |

*End of Annex D1.*

### Conversion clarification: explicit absent default Domain (2026-12-03)

YF-MRG-18 and the universal valid-IR conversion contract are reconciled without changing RS-PROJECT-04: in YAML authoring only, `Project.spec.default_domain: null` explicitly requests no default. This marker participates in ordinary scalar layer replacement, suppresses single-Domain derivation, and is removed before final core schema validation/IR emission. An omitted key still follows YF-MRG-18. A later explicit DomainId replaces the marker. Export emits the marker whenever valid IR omits this field, so headless-deny semantics and SnapshotID are preserved. Core IR continues to reject null. Editor schemas describe the authoring-only alternative. This is an explicit source baseline clarification, not a passing verification verdict.
