# Test Scenarios: Area SCH (Field-Level Schema Conformance of the Resource Kinds)

This part holds the test scenarios of area SCH. Its cases are in `cases/TC-SCH.md`. The standards, levels, environments, priorities, scenario fields, techniques and rules are those of `Test-Scenarios.md`, Sections 1 to 6.

**Feature set.** The field-level conformance of the IR and resource model: the resource envelope, the common value types, and every field row of the fifteen resource kinds (Project, Blueprint, Policy, Shield, Brief, Check, Connector, Egress, Routes, Budget, Operations, Knowledge, Cache, Watch, Extension). For each field the scenarios check the type, the default, the allowed set, the range, the pattern, the cardinality, the conditions, the unknown-key rule, the code of every violation, and the Live Config behavior that the change grade of the field requires.

**Requirement families.** `RS-ENV`, `RS-TYPE`, `RS-PROJECT`, `RS-BLUEPRINT`, `RS-POLICY`, `RS-SHIELD`, `RS-BRIEF`, `RS-CHECK`, `RS-CONNECTOR`, `RS-EGRESS`, `RS-ROUTES`, `RS-BUDGET`, `RS-OPERATIONS`, `RS-KNOWLEDGE`, `RS-CACHE`, `RS-WATCH`, `RS-EXTENSION`, and the Live rules `RS-LIVE-02` to `RS-LIVE-11` where a field row depends on them; the IR rules `IR-05`, `IR-09`, `IR-10` and `IR-57` to `IR-63`; the checks `CHK-6001` to `CHK-6025` that complete a field constraint; the error codes `PLG-3001` to `PLG-3115`, `PLG-4001` to `PLG-4005`, `PLG-5101`, `PLG-6xxx` and `PLG-9044`, `PLG-9045`, `PLG-9046`.

**Annexes used.** The IR and resource specification (Sections 1 to 3, 4, 6 and 7), and the verification annex (fixtures, fake hosts, fake frontend).

**Notes.** (1) The annex gives one code per class of violation (Section 3 verification note): PLG-3105 missing required key, PLG-3106 wrong type, PLG-3107 range, pattern or cardinality, PLG-3111 value outside an enumeration, PLG-3114 violated condition. The scenarios apply them to every field. (2) The generic constraint rules of Annex B Section 7.7 (IR-57 to IR-63) give the codes: a duplicate value in a field that a list declares `unique`, a `delegate[].to` that names the declaring Blueprint, and a Glob with a bracket, brace or backslash (balanced or not) are PLG-3107; a duplicate element of a set (including two `delegate` entries with one `to` and two Domains with one `id`) is PLG-3110 at the set element, for example `spec.delegate[coder]`; a rule that relates several fields (threshold order, at least one of, cross-domain route, retention) is PLG-3115 at the parent object of the fields. (3) A violated condition of a conditional field is PLG-3114 whether the field is present and forbidden (the key path is the field) or absent and required (the key path is the parent object) (RS-ENV-13, IR-61). (4) A refused `live set` carries the reason `immutable_field` (immutable or unannotated field, PLG-9044), `schema_invalid` (unknown kind, name or key path, or a wrong type) or `relaxation_beyond_start` (PLG-9045); the Live key is `<Kind>/<name>:<keyPath>`. (5) Cases do not test the pack contents, the parameter catalog, or the runtime behavior of the components; they test what the core accepts, rejects, defaults and annotates.

### TS-SCH-01 Resource envelope and cross-kind rules

| Field | Value |
| --- | --- |
| ID | TS-SCH-01 |
| Title | Resource envelope and cross-kind rules |
| Objective | Shows that the envelope members, the kind set, names, descriptions, unknown-key handling, conditional fields and singleton kinds are enforced with the right codes, and that the generated schemas carry the annotations. |
| Feature set and components | SCH; RBL (stage 3'), plugness-ir, frontend `yaml` |
| Trace | IR-05, IR-10, RS-BLUEPRINT-01, RS-BLUEPRINT-09, RS-CONNECTOR-19, RS-ENV-01, RS-ENV-02, RS-ENV-03, RS-ENV-04, RS-ENV-05, RS-ENV-06, RS-ENV-09, RS-ENV-10, RS-ENV-11, RS-ENV-13, RS-ENV-14, RS-ENV-15, RS-LIVE-01, RS-LIVE-03, RS-LIVE-04, RS-PROJECT-05, RS-PROJECT-40, PLG-3101, PLG-3102, PLG-3103, PLG-3104, PLG-3106, PLG-3107, PLG-3108, PLG-3113, PLG-3114, PLG-6022 |
| Test conditions | TCOND-SCH-01: apiVersion, kind, metadata.name, metadata.description and spec follow the envelope table.<br>TCOND-SCH-02: Unknown keys are errors at every object node.<br>TCOND-SCH-03: A violated condition is PLG-3114.<br>TCOND-SCH-04: Singleton rules and independent name spaces hold.<br>TCOND-SCH-05: The generated schemas carry the three annotations on every property. |
| Coverage items | Partitions: 15 kinds and wrong kinds; name lengths 1, 64, 65; description lengths 0, 1, 512, 513; unknown key per kind (15) and per nested node (5); condition true and false; singleton counts 1 and 2. Codes PLG-3101 to 3104, 3106 to 3108, 3113, 3114, 6022. |
| Technique | Equivalence partitioning; boundary value analysis; decision table testing; error guessing |
| Quality characteristic | Functional suitability; maintainability |
| Level and mode | Unit and integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fixtures SCH-BASE, MIN-15 and the YAML project of the local fixtures; empty state directory. |
| Scenario flow | Compile or validate each variant; compare the exit code, the diagnostics and the snapshot; for the schema case, walk the exported files. |
| Pass criteria | Each faulty variant exits 3 with the stated code and writes no snapshot; each valid variant exits 0; the exported schemas pass the walk. |
| Gate | none |
| Cases | TC-SCH-001 to TC-SCH-009 |

### TS-SCH-02 Common value types

| Field | Value |
| --- | --- |
| ID | TS-SCH-02 |
| Title | Common value types |
| Objective | Shows that every common type of the resource model accepts its allowed forms with the canonical rewriting, rejects the forms outside its pattern, range or dialect on both sides of every boundary, and that collection types behave as lists, sets and maps. |
| Feature set and components | SCH; RBL (stage 3', normalization N2 to N5), plugness-ir |
| Trace | IR-26, RS-BLUEPRINT-11, RS-BLUEPRINT-17, RS-BLUEPRINT-33, RS-CACHE-01, RS-EXTENSION-08, RS-KNOWLEDGE-12, RS-PROJECT-15, RS-SHIELD-09, RS-TYPE-01, RS-TYPE-02, RS-TYPE-04, RS-TYPE-05, RS-TYPE-06, RS-TYPE-07, RS-TYPE-08, RS-TYPE-10, RS-TYPE-11, RS-TYPE-12, RS-TYPE-13, RS-TYPE-14, RS-TYPE-15, RS-TYPE-16, RS-TYPE-17, RS-TYPE-18, RS-TYPE-19, RS-TYPE-20, RS-TYPE-21, RS-TYPE-22, RS-TYPE-23, RS-TYPE-24, PLG-3004, PLG-3106, PLG-3107, PLG-3110, PLG-3111, PLG-6002, PLG-6008 |
| Test conditions | TCOND-SCH-01: Name-like types have exact length boundaries.<br>TCOND-SCH-02: Duration and money values are canonical after normalization.<br>TCOND-SCH-03: Regex and JsonSchemaSubset accept only their dialect.<br>TCOND-SCH-04: Secret, path-like and URL types reject unsafe forms.<br>TCOND-SCH-05: Lists keep order, sets are sorted and unique, maps are objects.<br>TCOND-SCH-06: on and off are strings. |
| Coverage items | Boundaries: names 1, 64, 65; tool names 128, 129; Duration 1 ms, 3650 d, +1 ms; money 6 and 7 digits; secret name 64 and 65; host label 63 and 64, host 253 and 254; Glob 512 and 513; repetition 1000 and 1001; depth 16 and 17; schema 65536 and 65537 bytes; Permille 0, 1000, -1, 1001; hex 63, 64, 65. Codes PLG-3004, 3106, 3107, 3110, 3111, 6002, 6008. |
| Technique | Boundary value analysis; equivalence partitioning; syntax testing; metamorphic testing |
| Quality characteristic | Functional suitability; security |
| Level and mode | Unit; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fixtures SCH-BASE and MIN-15; empty state directory; each case names its carrier field. |
| Scenario flow | Validate each value in its carrier; compare the exit code, the diagnostic code and key path, and the snapshot value. |
| Pass criteria | Each accepted value exits 0 and is stored in the canonical form; each rejected value exits 3 with the stated code and key path and writes no snapshot. |
| Gate | none |
| Cases | TC-SCH-010 to TC-SCH-024 |

### TS-SCH-03 Project resource

| Field | Value |
| --- | --- |
| ID | TS-SCH-03 |
| Title | Project resource |
| Objective | Shows that every field of the Project resource has its type, default, range and constraint enforced, that the ceilings of `limits` are enforced on the resolved values, and that the change grade of every Live-relevant field is respected. |
| Feature set and components | SCH; DOM, WCL, CLS, CRB, LDG, ART, HUB, ATT, CTL, SVL, TRL, FPR, RBL |
| Trace | RS-BLUEPRINT-41, RS-BLUEPRINT-42, RS-ENV-13, RS-LIVE-02, RS-LIVE-06, RS-LIVE-09, RS-LIVE-11, RS-POLICY-29, RS-PROJECT-01, RS-PROJECT-02, RS-PROJECT-03, RS-PROJECT-04, RS-PROJECT-06, RS-PROJECT-07, RS-PROJECT-08, RS-PROJECT-09, RS-PROJECT-10, RS-PROJECT-11, RS-PROJECT-12, RS-PROJECT-13, RS-PROJECT-14, RS-PROJECT-15, RS-PROJECT-16, RS-PROJECT-17, RS-PROJECT-18, RS-PROJECT-19, RS-PROJECT-20, RS-PROJECT-21, RS-PROJECT-22, RS-PROJECT-23, RS-PROJECT-24, RS-PROJECT-25, RS-PROJECT-26, RS-PROJECT-27, RS-PROJECT-28, RS-PROJECT-29, RS-PROJECT-30, RS-PROJECT-31, RS-PROJECT-32, RS-PROJECT-33, RS-PROJECT-34, RS-PROJECT-35, RS-PROJECT-36, RS-PROJECT-37, RS-PROJECT-38, RS-PROJECT-39, RS-PROJECT-40, RS-PROJECT-41, RS-PROJECT-42, RS-PROJECT-43, RS-PROJECT-44, RS-PROJECT-45, RS-PROJECT-46, RS-PROJECT-47, RS-PROJECT-48, RS-PROJECT-50, RS-PROJECT-52, RS-PROJECT-53, RS-PROJECT-54, RS-TYPE-22, PLG-3005, PLG-3104, PLG-3105, PLG-3106, PLG-3107, PLG-3110, PLG-3111, PLG-3114, PLG-3115, PLG-4001, PLG-4003, PLG-4004, PLG-5101, PLG-6005, PLG-6011, PLG-9044, PLG-9045, PLG-9046 |
| Test conditions | TCOND-SCH-01: Cardinality and uniqueness of Domains, classes and options hold on both sides.<br>TCOND-SCH-02: Defaults are filled with origin `plugness:default` and explicit defaults give the same value.<br>TCOND-SCH-03: Enumerations reject values outside the set with PLG-3111.<br>TCOND-SCH-04: Every limit rejects a resolved value above it with PLG-5101.<br>TCOND-SCH-05: Approval, tighten and free fields accept or refuse Live changes as graded; immutable fields refuse every change. |
| Coverage items | Fields: all rows RS-PROJECT-01 to RS-PROJECT-48, RS-PROJECT-53 (`control.stop_grace`, immutable, P4) and RS-PROJECT-54 (`approvals.grant_ttl`, free, P1); checks RS-PROJECT-50 and RS-PROJECT-52. Default, Duration range 1 ms to 3650 d and one step beyond for the two new fields. Boundaries: Domains 0/1/256/257; model 128/129; effort 32/33; options 32/33; limits at the value and one beyond. Codes PLG-3105 to 3107, 3110, 3111, 3114, 3115, 4001, 4003, 4004, 5101, 6005, 6011, 9044, 9045, 9046. |
| Technique | Boundary value analysis; equivalence partitioning; decision table testing; state transition testing |
| Quality characteristic | Functional suitability; security |
| Level and mode | Unit and integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fixture SCH-BASE; MIN-15 for the add-on resources; for Live cases a pinned snapshot and a session S1 of the fake host. |
| Scenario flow | Validate each variant and compare code and key path; read the snapshot values for defaults and normalization; run the Live commands and compare the answer and the revision count. |
| Pass criteria | Each rejected variant gives the stated code at the stated key path with exit 3; each accepted variant exits 0 with the stated snapshot value; each Live command is accepted or refused as stated. |
| Gate | none |
| Cases | TC-SCH-025 to TC-SCH-038, TC-SCH-111 to TC-SCH-113 |

### TS-SCH-04 Blueprint resource

| Field | Value |
| --- | --- |
| ID | TS-SCH-04 |
| Title | Blueprint resource |
| Objective | Shows that every field of the Blueprint resource is validated with its default, enumeration, range, condition and reference rule, that the semantic checks that complete a field constraint report the right code, and that Live Config respects the change grade of each field. |
| Feature set and components | SCH; BPT, TPT, HDL, DSP, WEB, FNC, LNK, CRB, SWS, INS, KIX, RCH, BUD, OCK, POL, ISH, OSH, CLS |
| Trace | RS-BLUEPRINT-02, RS-BLUEPRINT-03, RS-BLUEPRINT-04, RS-BLUEPRINT-05, RS-BLUEPRINT-06, RS-BLUEPRINT-07, RS-BLUEPRINT-08, RS-BLUEPRINT-09, RS-BLUEPRINT-10, RS-BLUEPRINT-11, RS-BLUEPRINT-12, RS-BLUEPRINT-13, RS-BLUEPRINT-14, RS-BLUEPRINT-15, RS-BLUEPRINT-16, RS-BLUEPRINT-17, RS-BLUEPRINT-18, RS-BLUEPRINT-19, RS-BLUEPRINT-20, RS-BLUEPRINT-21, RS-BLUEPRINT-22, RS-BLUEPRINT-23, RS-BLUEPRINT-24, RS-BLUEPRINT-25, RS-BLUEPRINT-26, RS-BLUEPRINT-27, RS-BLUEPRINT-28, RS-BLUEPRINT-29, RS-BLUEPRINT-30, RS-BLUEPRINT-31, RS-BLUEPRINT-32, RS-BLUEPRINT-33, RS-BLUEPRINT-34, RS-BLUEPRINT-35, RS-BLUEPRINT-36, RS-BLUEPRINT-37, RS-BLUEPRINT-38, RS-BLUEPRINT-39, RS-CACHE-06, RS-CONNECTOR-51, RS-ENV-13, RS-LIVE-02, RS-LIVE-05, RS-LIVE-06, RS-LIVE-07, RS-LIVE-08, RS-LIVE-09, RS-LIVE-11, RS-TYPE-03, RS-TYPE-04, RS-TYPE-08, RS-TYPE-17, PLG-3104, PLG-3105, PLG-3106, PLG-3107, PLG-3110, PLG-3111, PLG-3114, PLG-4001, PLG-4003, PLG-4004, PLG-4005, PLG-6001, PLG-6002, PLG-6006, PLG-6008, PLG-6010, PLG-6012, PLG-6015, PLG-6020, PLG-6023, PLG-9045, PLG-9046 |
| Test conditions | TCOND-SCH-01: Required, optional and conditional fields give PLG-3105 and PLG-3114.<br>TCOND-SCH-02: Defaults and deep defaults are filled in the snapshot.<br>TCOND-SCH-03: References resolve to the expected kind (PLG-4001, PLG-4003, PLG-4004).<br>TCOND-SCH-04: Fence, tool and link checks (PLG-6001, 6002, 6006, 6012, 6015, 6020, 6023) complete the field rules.<br>TCOND-SCH-05: Tighten and approval fields accept only the changes of their grade. |
| Coverage items | Fields: all rows RS-BLUEPRINT-01 to RS-BLUEPRINT-37; RS-BLUEPRINT-38, 39, 41 and 42 as checks. Boundaries: purpose 512/513; instructions 65536/65537 bytes; tools 256/257; max_depth 0, 1, 16, 17. Codes PLG-3104 to 3111, 3114, 4001, 4003 to 4005, 6001, 6002, 6006, 6008, 6010, 6012, 6015, 6020, 6023, 9045, 9046. |
| Technique | Boundary value analysis; equivalence partitioning; decision table testing; state transition testing |
| Quality characteristic | Functional suitability; security |
| Level and mode | Unit and integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fixtures SCH-BASE and MIN-15; add-on resources named in each case; for Live cases a pinned snapshot and a session S1 of the fake host. |
| Scenario flow | Validate each variant and compare code and key path; read the snapshot for defaults; run the Live commands in the stated order. |
| Pass criteria | Each rejected variant gives the stated code at the stated key path with exit 3; each accepted variant exits 0 with the stated snapshot value; Live changes are accepted or refused as stated. |
| Gate | none |
| Cases | TC-SCH-039 to TC-SCH-053 |

### TS-SCH-05 Policy resource and match grammar

| Field | Value |
| --- | --- |
| ID | TS-SCH-05 |
| Title | Policy resource and match grammar |
| Objective | Shows that the Policy rule list and the Condition grammar accept only the forms of the schema with the right codes, that conditions are evaluated with fail-closed three-valued logic, and that Live Config can only add stricter rules. |
| Feature set and components | SCH; POL (also ATT through ask), RBL |
| Trace | RS-LIVE-02, RS-POLICY-01, RS-POLICY-02, RS-POLICY-03, RS-POLICY-04, RS-POLICY-05, RS-POLICY-06, RS-POLICY-07, RS-POLICY-08, RS-POLICY-09, RS-POLICY-10, RS-POLICY-11, RS-POLICY-12, RS-POLICY-13, RS-POLICY-14, RS-POLICY-15, RS-POLICY-16, RS-POLICY-17, RS-POLICY-18, RS-POLICY-19, RS-POLICY-20, RS-POLICY-21, RS-POLICY-22, RS-POLICY-23, RS-POLICY-24, RS-POLICY-25, RS-POLICY-26, RS-POLICY-27, RS-POLICY-28, RS-POLICY-29, RS-POLICY-30, RS-PROJECT-37, RS-TYPE-11, RS-TYPE-12, RS-TYPE-13, PLG-3104, PLG-3105, PLG-3106, PLG-3107, PLG-3111, PLG-4001, PLG-4003, PLG-6002, PLG-6013 |
| Test conditions | TCOND-SCH-01: The rule list, its keys and its decisions follow the table.<br>TCOND-SCH-02: A condition has exactly one key and obeys the size limits.<br>TCOND-SCH-03: argv, path, url and arg operands follow their forms.<br>TCOND-SCH-04: An unknown condition never matches.<br>TCOND-SCH-05: Live changes can only be stricter. |
| Coverage items | Boundaries: rules 1024/1025; reason 512/513; list elements 0, 1, 64, 65; depth 8/9; nodes 256/257; in-set 256/257. Condition forms: 7 keys, 4 token forms, 2 path forms. Codes PLG-3105 to 3107, 3111, 4001, 4003, 6002, 6013, 9045. |
| Technique | Boundary value analysis; syntax testing; decision table testing; state transition testing |
| Quality characteristic | Functional suitability; security |
| Level and mode | Unit; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fixtures SCH-BASE and MIN-15; for the evaluation cases the decision function as a unit; for the Live cases a pinned snapshot and a session S1. |
| Scenario flow | Validate each variant for the schema cases; call the decision function for the evaluation cases; run the Live commands. |
| Pass criteria | Each invalid form is rejected with the stated code and key path; each valid form is stored unchanged; each decision, reason and rule name is as stated. |
| Gate | none |
| Cases | TC-SCH-054 to TC-SCH-061 |

### TS-SCH-06 Shield resource

| Field | Value |
| --- | --- |
| ID | TS-SCH-06 |
| Title | Shield resource |
| Objective | Shows that the Shield fields are validated with their defaults, ranges, enumerations and cross-field rule, that Live Config only tightens them, and that the fixed behaviors have no switch. |
| Feature set and components | SCH; ISH, OSH, POL |
| Trace | RS-LIVE-05, RS-LIVE-07, RS-LIVE-11, RS-SHIELD-01, RS-SHIELD-02, RS-SHIELD-03, RS-SHIELD-04, RS-SHIELD-05, RS-SHIELD-06, RS-SHIELD-07, RS-SHIELD-08, RS-SHIELD-09, RS-SHIELD-10, RS-SHIELD-11, RS-SHIELD-12, RS-SHIELD-13, RS-SHIELD-14, RS-SHIELD-15, RS-SHIELD-16, RS-SHIELD-17, RS-SHIELD-18, RS-SHIELD-19, RS-SHIELD-20, RS-SHIELD-21, RS-SHIELD-22, RS-SHIELD-23, RS-SHIELD-24, RS-TYPE-16, RS-TYPE-18, PLG-3104, PLG-3105, PLG-3106, PLG-3107, PLG-3110, PLG-3111, PLG-3115, PLG-6025, PLG-9045 |
| Test conditions | TCOND-SCH-01: Defaults of input, output, labels and applies_to are filled.<br>TCOND-SCH-02: Ranges and enumerations are enforced on both sides.<br>TCOND-SCH-03: The block threshold is at least the flag threshold.<br>TCOND-SCH-04: Live changes follow union, minimum, intersection and strictest.<br>TCOND-SCH-05: The built-in scanner and the wrapping have no configuration field. |
| Coverage items | Boundaries: patterns 256/257; max_bytes 0, 1, 134217728, 134217729; label 64/65; thresholds equal and one below. Codes PLG-3104 to 3107, 3110, 3111, 3115, 6025, 9045. |
| Technique | Boundary value analysis; equivalence partitioning; state transition testing; metamorphic testing |
| Quality characteristic | Security; functional suitability |
| Level and mode | Unit and integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fixture SCH-BASE; add-on resources named in each case; for the Live case a pinned snapshot and a session S1. |
| Scenario flow | Validate each variant; run the Live commands in order; call the Shield units for the runtime cases. |
| Pass criteria | Each rejected variant gives the stated code at the stated key path; each Live change is accepted or refused as stated; the combined Shield equals the stated value for both orders. |
| Gate | none |
| Cases | TC-SCH-062 to TC-SCH-067 |

### TS-SCH-07 Brief and Check resources

| Field | Value |
| --- | --- |
| ID | TS-SCH-07 |
| Title | Brief and Check resources |
| Objective | Shows that the template and instance forms of Brief and the fields of Check are validated with their defaults, ranges and exclusivity rules, that rendering fails closed, and that Check limits can only be lowered at run time. |
| Feature set and components | SCH; BRF, WKC, OCK, LDG |
| Trace | RS-BRIEF-01, RS-BRIEF-02, RS-BRIEF-03, RS-BRIEF-04, RS-BRIEF-05, RS-BRIEF-06, RS-BRIEF-07, RS-BRIEF-08, RS-BRIEF-09, RS-BRIEF-10, RS-BRIEF-11, RS-BRIEF-12, RS-BRIEF-13, RS-CHECK-01, RS-CHECK-02, RS-CHECK-03, RS-CHECK-04, RS-CHECK-05, RS-CHECK-06, RS-CHECK-07, RS-CHECK-08, RS-CHECK-09, RS-CHECK-10, RS-CHECK-11, RS-CHECK-12, RS-CHECK-13, RS-CHECK-14, RS-CHECK-15, RS-CHECK-16, RS-LIVE-05, RS-LIVE-07, RS-LIVE-11, RS-TYPE-10, PLG-3104, PLG-3105, PLG-3106, PLG-3107, PLG-3111, PLG-3114, PLG-3115, PLG-4001, PLG-4003, PLG-6017, PLG-9045 |
| Test conditions | TCOND-SCH-01: A Brief is exactly one of template and instance.<br>TCOND-SCH-02: Template syntax is logic-less and every variable is declared.<br>TCOND-SCH-03: Values have the declared types.<br>TCOND-SCH-04: Check commands, ranges and exit codes follow the table on both sides of every boundary.<br>TCOND-SCH-05: Check limits can only be lowered in Live Config. |
| Coverage items | Boundaries: variables 64/65; template 65536/65537 bytes; commands 16/17; argv 64/65; same_call 1, 2, 1000, 1001; idle_turns 0, 1, 1000, 1001; retries -1, 0, 100, 101; exit codes 255/256. Codes PLG-3104 to 3107, 3111, 3114, 3115, 4001, 4003, 6017, 9045. |
| Technique | Boundary value analysis; decision table testing; syntax testing; state transition testing |
| Quality characteristic | Functional suitability; reliability |
| Level and mode | Unit and integration; all |
| Priority | P2 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fixture MIN-15; add-on resources named in each case; for runtime cases a git project, the fake host and a fake workcell. |
| Scenario flow | Validate each variant; render and run where stated; run the Live commands. |
| Pass criteria | Each rejected variant gives the stated code at the stated key path; rendering and Check outcomes are as stated; Live changes are accepted or refused as stated. |
| Gate | none |
| Cases | TC-SCH-068 to TC-SCH-075 |

### TS-SCH-08 Connector resource

| Field | Value |
| --- | --- |
| ID | TS-SCH-08 |
| Title | Connector resource |
| Objective | Shows that every Connector field is accepted only for its connector type with its constraints, that free SQL, URL, command and path arguments are rejected, and that the run-time rules of the framework hold. |
| Feature set and components | SCH; PCN, CRB, ISH, TRL |
| Trace | CHK-6007, RS-CONNECTOR-01, RS-CONNECTOR-02, RS-CONNECTOR-03, RS-CONNECTOR-04, RS-CONNECTOR-05, RS-CONNECTOR-06, RS-CONNECTOR-07, RS-CONNECTOR-08, RS-CONNECTOR-09, RS-CONNECTOR-10, RS-CONNECTOR-11, RS-CONNECTOR-12, RS-CONNECTOR-13, RS-CONNECTOR-14, RS-CONNECTOR-15, RS-CONNECTOR-16, RS-CONNECTOR-17, RS-CONNECTOR-18, RS-CONNECTOR-19, RS-CONNECTOR-20, RS-CONNECTOR-21, RS-CONNECTOR-22, RS-CONNECTOR-23, RS-CONNECTOR-24, RS-CONNECTOR-25, RS-CONNECTOR-26, RS-CONNECTOR-27, RS-CONNECTOR-28, RS-CONNECTOR-29, RS-CONNECTOR-30, RS-CONNECTOR-31, RS-CONNECTOR-32, RS-CONNECTOR-33, RS-CONNECTOR-34, RS-CONNECTOR-35, RS-CONNECTOR-36, RS-CONNECTOR-37, RS-CONNECTOR-38, RS-CONNECTOR-39, RS-CONNECTOR-40, RS-CONNECTOR-41, RS-CONNECTOR-42, RS-CONNECTOR-43, RS-CONNECTOR-44, RS-CONNECTOR-45, RS-CONNECTOR-46, RS-CONNECTOR-47, RS-CONNECTOR-48, RS-CONNECTOR-49, RS-CONNECTOR-50, RS-CONNECTOR-51, RS-CONNECTOR-52, RS-CONNECTOR-53, RS-ENV-13, RS-LIVE-05, RS-LIVE-07, RS-LIVE-11, RS-TYPE-15, RS-TYPE-19, RS-TYPE-20, PLG-3105, PLG-3106, PLG-3107, PLG-3110, PLG-3111, PLG-3114, PLG-3115, PLG-4001, PLG-4003, PLG-4005, PLG-6007, PLG-6014, PLG-9013, PLG-9045 |
| Test conditions | TCOND-SCH-01: Type-specific fields are rejected on other types (PLG-3114).<br>TCOND-SCH-02: Placeholders name input properties and never form a free argument (PLG-3107, PLG-6007).<br>TCOND-SCH-03: Authentication and secret forms follow the table.<br>TCOND-SCH-04: Result size and row ceilings never cut silently.<br>TCOND-SCH-05: Returns and ceilings only tighten in Live Config. |
| Coverage items | Boundaries: tools 0, 1, 64, 65; returns 0, 1, 128, 129; max_bytes 0, 1, 134217728, 134217729; max_rows 0, 1, 100000, 100001; argv 0, 1, 64, 65. Types: 5 connector types. CHK-6007 clauses a to e. Codes PLG-3105 to 3107, 3110, 3111, 3114, 3115, 4001, 4003, 4005, 6007, 6014, 9013, 9045. |
| Technique | Boundary value analysis; decision table testing; syntax testing; state transition testing |
| Quality characteristic | Security; functional suitability |
| Level and mode | Unit and integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fixture MIN-15; connectors named in each case; fake database, fake HTTP server and fake MCP server for the run-time cases. |
| Scenario flow | Validate each variant; call the framework through the fake host for the run-time cases; run the Live commands. |
| Pass criteria | Each rejected variant gives the stated code at the stated key path; run-time results are as stated; Live changes are accepted or refused as stated. |
| Gate | none |
| Cases | TC-SCH-076 to TC-SCH-087 |

### TS-SCH-09 Egress and Routes resources

| Field | Value |
| --- | --- |
| ID | TS-SCH-09 |
| Title | Egress and Routes resources |
| Objective | Shows that the Egress and Routes fields are validated with their defaults, ranges and conditions, that IP literals in the allow list get their own code, and that Live Config can only shrink Egress values while Routes values are free. |
| Feature set and components | SCH; EGR, WEB, RTR, HUB, CLS |
| Trace | CHK-6018, RS-EGRESS-01, RS-EGRESS-02, RS-EGRESS-03, RS-EGRESS-04, RS-EGRESS-05, RS-EGRESS-06, RS-EGRESS-07, RS-EGRESS-08, RS-EGRESS-09, RS-EGRESS-10, RS-EGRESS-11, RS-LIVE-05, RS-LIVE-06, RS-LIVE-11, RS-ROUTES-01, RS-ROUTES-02, RS-ROUTES-03, RS-ROUTES-04, RS-ROUTES-05, RS-ROUTES-06, RS-ROUTES-07, RS-ROUTES-08, RS-ROUTES-09, RS-ROUTES-10, RS-ROUTES-11, RS-ROUTES-12, RS-ROUTES-13, RS-ROUTES-14, RS-ROUTES-15, RS-ROUTES-16, RS-ROUTES-17, RS-ROUTES-18, RS-ROUTES-19, RS-ROUTES-20, RS-ROUTES-21, RS-ROUTES-22, RS-ROUTES-23, RS-ROUTES-24, RS-ROUTES-25, RS-TYPE-03, RS-TYPE-11, RS-TYPE-14, RS-TYPE-17, PLG-3104, PLG-3105, PLG-3106, PLG-3107, PLG-3110, PLG-3111, PLG-3114, PLG-3115, PLG-4001, PLG-4003, PLG-6018, PLG-7002, PLG-9045 |
| Test conditions | TCOND-SCH-01: Host patterns and IP literals are separated (PLG-3107 against PLG-6018).<br>TCOND-SCH-02: Ports, sizes and levels follow their ranges on both sides.<br>TCOND-SCH-03: Egress Live changes only shrink; Routes Live changes are free.<br>TCOND-SCH-04: The proxy rules for private addresses and TLS hold.<br>TCOND-SCH-05: Router priorities and hub delivery follow the table. |
| Coverage items | Boundaries: allow 0, 1, 1024, 1025; ports 0, 1, 65535, 65536; sizes 0, 1, 2147483647, 2147483648; keywords 512/513; routes 1024/1025; queue_limit 0, 1, 1000000, 1000001; payload 0, 1, 16777216, 16777217. Codes PLG-3105 to 3107, 3110, 3111, 3114, 3115, 4001, 4003, 6018, 7002, 9045. |
| Technique | Boundary value analysis; equivalence partitioning; error guessing; state transition testing |
| Quality characteristic | Security; functional suitability |
| Level and mode | Unit and integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fixture MIN-15; fake proxy, fake resolver, fake model and fake Hub for the run-time cases; a pinned snapshot and a session S1 for the Live cases. |
| Scenario flow | Validate each variant; run the Live commands; drive the fake proxy and the fake Hub for the run-time cases. |
| Pass criteria | Each rejected variant gives the stated code at the stated key path; each Live command is accepted or refused as stated; run-time results are as stated. |
| Gate | none |
| Cases | TC-SCH-088 to TC-SCH-095 |

### TS-SCH-10 Budget, Operations and Knowledge resources

| Field | Value |
| --- | --- |
| ID | TS-SCH-10 |
| Title | Budget, Operations and Knowledge resources |
| Objective | Shows that the Budget, Operations and Knowledge fields are validated with their defaults, ranges and cross-field rules, that Budget limits follow the approval grade, and that cost arithmetic, dispatch rules and index rules hold. |
| Feature set and components | SCH; BUD, FPR, DSC, SCL, KIX |
| Trace | CHK-6016, CHK-6019, CHK-6024, RS-BUDGET-01, RS-BUDGET-02, RS-BUDGET-03, RS-BUDGET-04, RS-BUDGET-05, RS-BUDGET-06, RS-BUDGET-07, RS-BUDGET-08, RS-BUDGET-09, RS-BUDGET-10, RS-BUDGET-11, RS-BUDGET-12, RS-BUDGET-13, RS-BUDGET-14, RS-BUDGET-15, RS-BUDGET-16, RS-BUDGET-17, RS-BUDGET-18, RS-BUDGET-19, RS-KNOWLEDGE-01, RS-KNOWLEDGE-02, RS-KNOWLEDGE-03, RS-KNOWLEDGE-04, RS-KNOWLEDGE-05, RS-KNOWLEDGE-06, RS-KNOWLEDGE-07, RS-KNOWLEDGE-08, RS-KNOWLEDGE-09, RS-KNOWLEDGE-10, RS-KNOWLEDGE-11, RS-KNOWLEDGE-12, RS-KNOWLEDGE-13, RS-KNOWLEDGE-14, RS-KNOWLEDGE-15, RS-KNOWLEDGE-16, RS-KNOWLEDGE-17, RS-KNOWLEDGE-18, RS-LIVE-06, RS-LIVE-09, RS-LIVE-10, RS-LIVE-11, RS-OPERATIONS-01, RS-OPERATIONS-02, RS-OPERATIONS-03, RS-OPERATIONS-04, RS-OPERATIONS-05, RS-OPERATIONS-06, RS-OPERATIONS-07, RS-OPERATIONS-08, RS-OPERATIONS-09, RS-OPERATIONS-10, RS-OPERATIONS-11, RS-OPERATIONS-12, RS-OPERATIONS-13, RS-OPERATIONS-14, RS-OPERATIONS-15, RS-OPERATIONS-16, RS-OPERATIONS-17, RS-OPERATIONS-18, RS-OPERATIONS-19, RS-OPERATIONS-20, RS-OPERATIONS-21, RS-OPERATIONS-22, RS-TYPE-07, PLG-1002, PLG-3104, PLG-3105, PLG-3107, PLG-3110, PLG-3111, PLG-3115, PLG-4001, PLG-4003, PLG-6016, PLG-6019, PLG-6024, PLG-9046 |
| Test conditions | TCOND-SCH-01: Every range is accepted at its edge and rejected one step beyond.<br>TCOND-SCH-02: Defaults are filled; derived defaults equal their source field.<br>TCOND-SCH-03: Lease is at least three heartbeats; overlap is less than the chunk size; search mode matches the backend.<br>TCOND-SCH-04: Approval, free and immutable grades are respected.<br>TCOND-SCH-05: Cost is integer micro-USD, rounded up. |
| Coverage items | Boundaries: pricing models 0, 1, 256, 257; version 64/65; every Operations range; every Knowledge range; lease 179s and 180s; tokens 1, 1000000, 1000001. Codes PLG-1002, 3104 to 3107, 3110, 3111, 3115, 4001, 4003, 6016, 6019, 6024, 9046. |
| Technique | Boundary value analysis; equivalence partitioning; state transition testing; decision table testing |
| Quality characteristic | Functional suitability; reliability |
| Level and mode | Unit and integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fixture MIN-15; add-on resources named in each case; fake host and fake clock for run-time cases; a pinned snapshot and a session S1 for Live cases. |
| Scenario flow | Validate each variant; run the Live commands; compute costs and counts with the units for the run-time cases. |
| Pass criteria | Each rejected variant gives the stated code at the stated key path; Live changes are accepted or refused as stated; computed values equal the stated values. |
| Gate | none |
| Cases | TC-SCH-096 to TC-SCH-104 |

### TS-SCH-11 Cache, Watch and Extension resources

| Field | Value |
| --- | --- |
| ID | TS-SCH-11 |
| Title | Cache, Watch and Extension resources |
| Objective | Shows that the Cache, Watch and Extension fields are validated with their defaults, ranges, enumerations and conditions, that free fields change in Live Config and fixed ones do not, and that extension answers fail closed. |
| Feature set and components | SCH; RCH, WCH, POL, PCN, OCK, OSH, ISH, RTR |
| Trace | CHK-6021, RS-CACHE-01, RS-CACHE-02, RS-CACHE-03, RS-CACHE-04, RS-CACHE-05, RS-CACHE-06, RS-CACHE-07, RS-CACHE-08, RS-EXTENSION-01, RS-EXTENSION-02, RS-EXTENSION-03, RS-EXTENSION-04, RS-EXTENSION-05, RS-EXTENSION-06, RS-EXTENSION-07, RS-EXTENSION-08, RS-EXTENSION-09, RS-EXTENSION-10, RS-EXTENSION-11, RS-EXTENSION-12, RS-EXTENSION-13, RS-LIVE-06, RS-TYPE-15, RS-TYPE-17, RS-TYPE-19, RS-WATCH-01, RS-WATCH-02, RS-WATCH-03, RS-WATCH-04, RS-WATCH-05, RS-WATCH-06, RS-WATCH-07, RS-WATCH-08, RS-WATCH-09, RS-WATCH-10, RS-WATCH-11, RS-WATCH-12, RS-WATCH-13, RS-WATCH-14, RS-WATCH-15, RS-WATCH-16, PLG-3004, PLG-3105, PLG-3106, PLG-3107, PLG-3110, PLG-3111, PLG-3114, PLG-4001, PLG-4004, PLG-6021 |
| Test conditions | TCOND-SCH-01: Every range is accepted at its edge and rejected one step beyond.<br>TCOND-SCH-02: Defaults are filled; the endpoint is required when export is enabled.<br>TCOND-SCH-03: Metric and operator enumerations match the catalog.<br>TCOND-SCH-04: Free and immutable grades are respected.<br>TCOND-SCH-05: An extension can only make a decision stricter and fails closed. |
| Coverage items | Boundaries: task types 0, 1, 64, 65; max_entries 0, 1, 10000000, 10000001; alarms 0, 1, 256, 257; run elements 0, 1, 64, 65, element length 1024/1025. Eight catalog metrics, four operators, six extension types. Codes PLG-3004, 3105 to 3107, 3110, 3111, 3114, 4001, 4004, 6021. |
| Technique | Boundary value analysis; equivalence partitioning; decision table testing; metamorphic testing |
| Quality characteristic | Functional suitability; security |
| Level and mode | Unit and integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fixture MIN-15; add-on resources named in each case; fake host, fake extension processes and a network capture for the run-time cases. |
| Scenario flow | Validate each variant; run the Live commands; drive the extension and Cache units for the run-time cases. |
| Pass criteria | Each rejected variant gives the stated code at the stated key path; Live changes are accepted or refused as stated; run-time results are as stated. |
| Gate | none |
| Cases | TC-SCH-105 to TC-SCH-110 |

## Coverage summary

The table lists, for each requirement family, the scenarios whose cases trace a requirement of the family, and the number of distinct requirement IDs traced.

| RS family | Scenarios | Distinct IDs traced |
| --- | --- | --- |
| RS-ENV | TS-SCH-01, TS-SCH-03, TS-SCH-04, TS-SCH-08 | 12 |
| RS-TYPE | TS-SCH-02, TS-SCH-03, TS-SCH-04, TS-SCH-05, TS-SCH-06, TS-SCH-07, TS-SCH-08, TS-SCH-09, TS-SCH-10, TS-SCH-11 | 23 |
| RS-PROJECT | TS-SCH-01, TS-SCH-02, TS-SCH-03, TS-SCH-05 | 52 |
| RS-BLUEPRINT | TS-SCH-01, TS-SCH-02, TS-SCH-03, TS-SCH-04 | 41 |
| RS-POLICY | TS-SCH-03, TS-SCH-05 | 30 |
| RS-SHIELD | TS-SCH-02, TS-SCH-06 | 24 |
| RS-BRIEF | TS-SCH-07 | 13 |
| RS-CHECK | TS-SCH-07 | 16 |
| RS-CONNECTOR | TS-SCH-01, TS-SCH-04, TS-SCH-08 | 53 |
| RS-EGRESS | TS-SCH-09 | 11 |
| RS-ROUTES | TS-SCH-09 | 25 |
| RS-BUDGET | TS-SCH-10 | 19 |
| RS-OPERATIONS | TS-SCH-10 | 22 |
| RS-KNOWLEDGE | TS-SCH-02, TS-SCH-10 | 18 |
| RS-CACHE | TS-SCH-02, TS-SCH-04, TS-SCH-11 | 8 |
| RS-WATCH | TS-SCH-11 | 16 |
| RS-EXTENSION | TS-SCH-02, TS-SCH-11 | 13 |
| RS-LIVE | TS-SCH-01, TS-SCH-03, TS-SCH-04, TS-SCH-05, TS-SCH-06, TS-SCH-07, TS-SCH-08, TS-SCH-09, TS-SCH-10, TS-SCH-11 | 11 |

