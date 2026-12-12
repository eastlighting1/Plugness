# Test Scenarios: Area CFG (Configuration Model, IR, Snapshot, Checks, Reader, Plan and Apply)

This part holds the test scenarios of area CFG. Its cases are in `cases/TC-CFG.md`. The standards, levels, environments, priorities, scenario fields, techniques and rules are those of `Test-Scenarios.md`, Sections 1 to 6.

**Feature set.** The configuration model and the Rule Builder pipeline: the IR document and its schema validation, names and common types, normalization and defaults, origin data and the sidecar, canonical JSON and the snapshot ID, pinning and the atomic swap, the limits check, the semantic checks PLG-6001 to PLG-6028, the capability check and `plan`, `apply` and `drift`, the static instruction blocks, the Reader with its six operations, and the command-line rules for these operations.

**Requirement families.** `FR-IR-01` to `FR-IR-16`, `FR-RDR-01` to `FR-RDR-11`, `FR-HST-01`, `FR-HST-02`, `EI-1` to `EI-6`, `FR-OPS-08`, `NFR-DC-04` to `NFR-DC-06`; the detailed requirements `DR-RBL-01` to `DR-RBL-21` and `DR-RDR-01` to `DR-RDR-22`; the annex requirements `IR-*`, `RS-*`, `CHK-6001` to `CHK-8003` and the error codes of the catalog; the interface requirements `IF-CLI-*` and `IF-HOST-46` to `IF-HOST-55` where they bind these operations.

**Annexes used.** The IR and resource specification (field tables, canonicalization, merge and limits, Live annotations, checks, error catalog, parameter catalog), the observation and core component annex (Rule Builder and Reader), the interface specification (command-line interface, diagnostics, generated file contracts, `applied.json`), the runtime annex (snapshot files, instruction block), and the verification annex (fixtures, fake hosts, fake frontend, conformance sets, scenario names `SC-*`).

**Notes.** Where the annexes use two forms for one fact (the begin marker of the instruction block, the members of the plan result, the layout of `applied.json`), the cases follow the interface annex for the file contracts and the IR annex for the plan members, and check only the members that both name.

### TS-CFG-01 IR document and spec schema validation

| Field | Value |
| --- | --- |
| ID | TS-CFG-01 |
| Title | IR document and spec schema validation |
| Objective | Shows that the core validates every IR document against the spec schemas whichever frontend produced it, with the right code for each kind of violation, and collects all schema errors before it stops. |
| Feature set and components | CFG; RBL (stage 3'), plugness-ir |
| Trace | FR-IR-01, FR-IR-02, FR-IR-03, FR-IR-04, FR-IR-10, FR-IR-13, EI-2, DR-RBL-01, DR-RBL-09, DR-RBL-11, IR-01, IR-02, IR-03, IR-04, IR-05, IR-06, IR-07, IR-08, IR-09, IR-10, IR-11, IR-12, IR-14, IR-15, IR-25, IR-53, RS-BLUEPRINT-01, RS-BLUEPRINT-08, RS-BLUEPRINT-09, RS-BUDGET-01, RS-ENV-05, RS-ENV-13, RS-ENV-15, RS-PARAM-02, RS-PARAM-107, RS-PROJECT-05, RS-PROJECT-11, PLG-3001, PLG-3002, PLG-3003, PLG-3004, PLG-3005, PLG-3104, PLG-3105, PLG-3106, PLG-3107, PLG-3111, PLG-3113, PLG-3114, PLG-3115 |
| Test conditions | TCOND-CFG-01: The irVersion is checked first and alone.<br>TCOND-CFG-02: Top-level members are closed.<br>TCOND-CFG-03: Unknown spec keys, null, fractions and out-of-range integers have their own codes.<br>TCOND-CFG-04: Exactly one Project is required.<br>TCOND-CFG-05: Size and depth limits hold on both sides.<br>TCOND-CFG-06: All errors of the stage are reported together. |
| Coverage items | Partitions: supported, pattern-valid unsupported and invalid irVersion; null, integer, fraction, exponent. Boundaries: 2^53-1 and 2^53, max_turns 0, 1, 10000, 10001, bytes 8388608 and 8388609, resources 2048 and 2049, depth 32 and 33. Codes PLG-3001 to 3005, 3104 to 3107, 3111, 3113 to 3115. |
| Technique | Equivalence partitioning; boundary value analysis; error guessing |
| Quality characteristic | Functional suitability; security |
| Level and mode | Unit and integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Empty project directory; IR-BASE and the variants named in the cases; the fake frontend. |
| Scenario flow | Validate IR-BASE; then validate each faulty variant and compare the exit code, the diagnostics and the state directory. |
| Pass criteria | Each faulty variant exits 3 with the stated code(s) and writes no snapshot; each valid or boundary-valid variant exits 0. |
| Gate | none |
| Cases | TC-CFG-001 to TC-CFG-011 |

### TS-CFG-02 Names, common types, defaults and normalization

| Field | Value |
| --- | --- |
| ID | TS-CFG-02 |
| Title | Names, common types, defaults and normalization |
| Objective | Shows that names, common types and defaults are validated and normalized deterministically, and that references resolve to the right kind. |
| Feature set and components | CFG; RBL (normalization N1 to N5, stage 3') |
| Trace | FR-IR-03, IR-19, IR-27, IR-28, IR-29, IR-30, IR-31, IR-34, RS-BLUEPRINT-12, RS-BLUEPRINT-38, RS-ENV-06, RS-ENV-07, RS-ENV-08, RS-ENV-09, RS-ENV-12, RS-PARAM-06, RS-PARAM-07, RS-PARAM-11, RS-PARAM-12, RS-PARAM-13, RS-PARAM-14, RS-PARAM-15, RS-PARAM-16, RS-PARAM-17, RS-PARAM-18, RS-PARAM-19, RS-PARAM-20, RS-PARAM-22, RS-PARAM-24, RS-PARAM-25, RS-PARAM-30, RS-PARAM-31, RS-PARAM-33, RS-PARAM-34, RS-PARAM-35, RS-PARAM-50, RS-PARAM-108, RS-PARAM-113, RS-PARAM-115, RS-PROJECT-49, RS-TYPE-01, RS-TYPE-03, RS-TYPE-06, RS-TYPE-07, RS-TYPE-08, RS-TYPE-09, RS-TYPE-11, RS-TYPE-13, RS-TYPE-20, RS-TYPE-22, PLG-3107, PLG-3108, PLG-3109, PLG-3110, PLG-4001, PLG-4003, PLG-4004, PLG-4005 |
| Test conditions | TCOND-CFG-07: Names obey the pattern, length and leading-hyphen rule.<br>TCOND-CFG-08: Duplicate (kind, name) is an error; equal names of different kinds are not.<br>TCOND-CFG-09: Durations, money and paths are validated and rewritten to one canonical form.<br>TCOND-CFG-10: Sets are sorted and duplicates are errors, also after normalization.<br>TCOND-CFG-11: The core, and only the core, fills defaults.<br>TCOND-CFG-12: Free text is kept byte for byte and normalization is idempotent.<br>TCOND-CFG-13: Reference errors use the codes for absent name, wrong kind, undeclared Domain and unmapped secret. |
| Coverage items | Boundaries: name 1, 64, 65 characters; duration 1 ms, 3650 d, 3651 d; money 6 and 7 fractional digits; path 240 and 241 characters; handle and secret name 64 and 65 characters; regex repetition 1000 and 1001, length 1024 and 1025. Codes PLG-3107 to 3110, 4001, 4003, 4004, 4005. |
| Technique | Boundary value analysis; equivalence partitioning; syntax testing; metamorphic testing |
| Quality characteristic | Functional suitability; portability |
| Level and mode | Unit and integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | IR-BASE and variants. |
| Scenario flow | Validate each variant, then read the normalized snapshot file where a rewrite is expected. |
| Pass criteria | Valid values pass and appear in canonical form in the snapshot; invalid values give the stated code at the stated key path. |
| Gate | none |
| Cases | TC-CFG-012 to TC-CFG-022 |

### TS-CFG-03 Origin data and sidecar

| Field | Value |
| --- | --- |
| ID | TS-CFG-03 |
| Title | Origin data and sidecar |
| Objective | Shows that every resolved value has an origin, that key paths follow one syntax, and that the origin sidecar is written, complete and replaced atomically without affecting the snapshot ID. |
| Feature set and components | CFG; RBL (origin, sidecar) |
| Trace | FR-IR-05, FR-IR-06, FR-IR-10, FR-IR-11, DR-RBL-07, IR-05, IR-15, IR-16, IR-17, IR-18, IR-19, IR-20, IR-21, IR-22, IR-33, RS-PARAM-10, RS-PARAM-111, PLG-3002, PLG-3112 |
| Test conditions | TCOND-CFG-14: A leaf without origin is rejected; an ancestor entry covers its leaves.<br>TCOND-CFG-15: Key path forms for list index, set element, quoted element and escaped map key.<br>TCOND-CFG-16: Direct IR input and filled defaults receive origins.<br>TCOND-CFG-17: The sidecar has fixed name, members and canonical form.<br>TCOND-CFG-18: The sidecar is outside the ID and is replaced atomically. |
| Coverage items | Partitions: no entry, entry at key, entry at ancestor; path forms of Section 1.5; kill points in the sidecar write. Code PLG-3112. |
| Technique | Equivalence partitioning; syntax testing; fault injection |
| Quality characteristic | Functional suitability; reliability |
| Level and mode | Unit and integration; all |
| Priority | P2 |
| Environment | ENV-1, ENV-2 |
| Preconditions | IR-BASE with and without origin members; the fake frontend project with two inputs and a pack entry. |
| Scenario flow | Validate the IR variants and inspect the sidecar; inject a kill during the sidecar write. |
| Pass criteria | PLG-3112 where the origin is missing; the sidecar file has exactly the stated members; after a kill the sidecar is the old or the new file in full. |
| Gate | none |
| Cases | TC-CFG-023 to TC-CFG-027 |

### TS-CFG-04 Canonical JSON and snapshot ID

| Field | Value |
| --- | --- |
| ID | TS-CFG-04 |
| Title | Canonical JSON and snapshot ID |
| Objective | Shows that the snapshot ID is the SHA-256 of the RFC 8785 form of the resources, that equal meaning gives equal IDs regardless of order, operating system and frontend, and that any included change gives another ID. |
| Feature set and components | CFG; RBL (canonical form, pinning step 2), plugness-ir |
| Trace | FR-IR-05, DR-RBL-03, DR-RBL-12, IR-13, IR-23, IR-24, IR-25, IR-26, IR-30, IR-32, IR-33, IR-34, IR-39, RS-BLUEPRINT-40, RS-ENV-12, RS-PARAM-08, RS-PARAM-09, RS-PARAM-10, RS-TYPE-06, RS-TYPE-07, PLG-8001, B6, B13, GLO 4.2.5, GLO 4.2.27 |
| Test conditions | TCOND-CFG-19: The canonical form follows RFC 8785 for key order, escapes and integers.<br>TCOND-CFG-20: Malformed Unicode and non-integers cannot be hashed.<br>TCOND-CFG-21: Meaning-preserving rewrites keep the ID.<br>TCOND-CFG-22: Excluded data does not change the ID.<br>TCOND-CFG-23: Included data and list order change the ID; set order does not.<br>TCOND-CFG-24: File order and operating system do not change the ID.<br>TCOND-CFG-25: The Blueprint hash follows its closure. |
| Coverage items | Metamorphic relations: key order, set order, explicit defaults, duration and money spelling, origin, frontend, inputs, path, clock; 200 permutations on 2 platforms; published vectors. Code PLG-8001. |
| Technique | Metamorphic testing; syntax testing; combinatorial testing |
| Quality characteristic | Functional suitability; portability; reliability |
| Level and mode | Unit and system; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | IR-BASE; the fixtures all-kinds and the conformance set snapshot-id. |
| Scenario flow | Compute IDs for the original and for each rewrite; compare; run the published vectors on both platforms. |
| Pass criteria | Equal-meaning variants give one ID on both platforms; changed included data gives a different ID; all published vectors match. |
| Gate | none |
| Cases | TC-CFG-028 to TC-CFG-035 |

### TS-CFG-05 Pinning, snapshot file, immutability and atomic swap

| Field | Value |
| --- | --- |
| ID | TS-CFG-05 |
| Title | Pinning, snapshot file, immutability and atomic swap |
| Objective | Shows that pinning performs its six steps in order, that a failure at any step leaves the previous snapshot active, that snapshots are immutable, and that readers never see a partial snapshot. |
| Feature set and components | CFG; RBL (stage 8), frontend protocol checks |
| Trace | FR-IR-05, FR-IR-06, DR-RBL-03, DR-RBL-12, DR-RBL-16, IR-20, IR-35, IR-36, IR-37, IR-54, RS-PARAM-111, CHK-8001, CHK-8002, CHK-8003, RT-DAT-11, RT-SES-02, PLG-3001, PLG-8003, PLG-8004, PLG-8005, PLG-8101, PLG-8102, PLG-8103, PLG-9002, B7, B8 |
| Test conditions | TCOND-CFG-26: The snapshot file has the stated content and name and is verified when read.<br>TCOND-CFG-27: A failure at step 4, 5 or 6 leaves the old reference.<br>TCOND-CFG-28: Swaps and kills never expose a partial snapshot.<br>TCOND-CFG-29: A new configuration is a new file; old files are never changed.<br>TCOND-CFG-30: A frontend with a wrong hash or protocol is refused.<br>TCOND-CFG-31: The reproduce check detects a nondeterministic compile. |
| Coverage items | States: S1 active, S2 active, S1 active again; forbidden: in-place change. Faults at pinning steps 4, 5, 6; kill points; frontend modes hash-mismatch, wrong-protocol, wrong-ir-version, nondeterministic. Codes PLG-8003, 8004, 8005, 8101, 8102, 8103, 9002. |
| Technique | State transition testing; fault injection; error guessing |
| Quality characteristic | Reliability; security |
| Level and mode | Integration and system; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | A pinned snapshot S0; IR2; the fake frontend with fake-mode.json; fake-claude in role hook-caller. |
| Scenario flow | Pin, then inject one fault per step and check the active reference; run readers during swaps; tamper with the file and send a hook call. |
| Pass criteria | After every fault the active snapshot is unchanged and verifies; no reader sees a partial file; a tampered file denies every call with PLG-9002. |
| Gate | none |
| Cases | TC-CFG-036 to TC-CFG-044 |

### TS-CFG-06 Limits check (stage 5')

| Field | Value |
| --- | --- |
| ID | TS-CFG-06 |
| Title | Limits check (stage 5') |
| Objective | Shows that a resolved value above a Project limit is an error that is never truncated, for every limit key of the table, on both sides of each boundary, and that all violations are reported together. |
| Feature set and components | CFG; RBL (stage 5') |
| Trace | FR-IR-04, DR-RBL-06, IR-14, IR-42, IR-43, IR-44, IR-45, IR-46, IR-47, IR-49, IR-53, RS-BLUEPRINT-33, RS-BLUEPRINT-41, RS-BLUEPRINT-42, RS-EGRESS-04, RS-EGRESS-06, RS-LIVE-08, RS-PROJECT-22, RS-PROJECT-23, RS-PROJECT-24, RS-PROJECT-25, RS-PROJECT-26, RS-PROJECT-27, RS-PROJECT-28, RS-PROJECT-29, RS-PROJECT-30, RS-PROJECT-31, RS-PROJECT-32, RS-PROJECT-35, RS-PROJECT-36, RS-PROJECT-50, RS-TYPE-11, PLG-5101, PLG-5102, B5, ADR-051 |
| Test conditions | TCOND-CFG-32: Set limits: subset test.<br>TCOND-CFG-33: Ordered and on/off limits.<br>TCOND-CFG-34: Numeric upper bounds and floors.<br>TCOND-CFG-35: Budget comparison in micro-USD and the missing-bound rule.<br>TCOND-CFG-36: Host pattern coverage.<br>TCOND-CFG-37: All resources are checked; all violations are reported; the value is never changed. |
| Coverage items | Boundaries: limit and limit plus one for each key; 9.999999, 10, 10.000001; read_only < workcell < paths; L1 < L2 < L3. Codes PLG-5101, PLG-5102. |
| Technique | Boundary value analysis; equivalence partitioning; scenario testing |
| Quality characteristic | Security; functional suitability |
| Level and mode | Unit and integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | IR-BASE with a Project.limits block per case; scenario SC-limits-violation as IR fixture. |
| Scenario flow | Validate the value at the limit and one step beyond it for every key. |
| Pass criteria | At the limit exit 0; beyond it exit 3 with PLG-5101 or PLG-5102 naming resource, key path, value and limit; no snapshot; no later stage runs. |
| Gate | none |
| Cases | TC-CFG-045 to TC-CFG-052 |

### TS-CFG-07 Semantic checks PLG-6001 to PLG-6010

| Field | Value |
| --- | --- |
| ID | TS-CFG-07 |
| Title | Semantic checks PLG-6001 to PLG-6010 |
| Objective | Shows that each of the ten sourced semantic checks fires on its condition and only on it, with the stated severity, message, hint and key path. |
| Feature set and components | CFG; RBL (stage 6) |
| Trace | FR-IR-08, IR-50, RS-BLUEPRINT-16, RS-BLUEPRINT-33, RS-BLUEPRINT-34, RS-BLUEPRINT-35, RS-BLUEPRINT-39, RS-PARAM-36, RS-PARAM-37, RS-PARAM-109, RS-PROJECT-15, RS-TYPE-04, CHK-6001, CHK-6002, CHK-6003, CHK-6004, CHK-6005, CHK-6006, CHK-6007, CHK-6008, CHK-6009, CHK-6010, PLG-6001, PLG-6002, PLG-6003, PLG-6004, PLG-6005, PLG-6006, PLG-6007, PLG-6008, PLG-6009, PLG-6010, B2 |
| Test conditions | TCOND-CFG-38: 6001 read-only fence with write tool.<br>TCOND-CFG-39: 6002 wildcard characters at all listed positions.<br>TCOND-CFG-40: 6003 shadowed rule by each coverage rule; no warning when not covered.<br>TCOND-CFG-41: 6004 allow-all argv.<br>TCOND-CFG-42: 6005 known forms and high-entropy values; the value is never shown.<br>TCOND-CFG-43: 6006 link cycles.<br>TCOND-CFG-44: 6007 free SQL, URL, command and path arguments.<br>TCOND-CFG-45: 6008 lowered requirement.<br>TCOND-CFG-46: 6009 unused resources and exempt kinds.<br>TCOND-CFG-47: 6010 web or egress networking without Egress. |
| Coverage items | One positive and one negative partition per check; decision-procedure rules 1 to 7 of CHK-6003; sql conditions (a) to (e); entropy boundaries 19/20 and 256/257 characters and three of four character classes. Codes PLG-6001 to 6010. |
| Technique | Decision table testing; equivalence partitioning; boundary value analysis; state transition testing |
| Quality characteristic | Security; functional suitability |
| Level and mode | Unit; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | IR-BASE with the changes named in each case. |
| Scenario flow | Validate the positive variant and the negative variant of each check. |
| Pass criteria | Errors exit 3 and write no snapshot; warnings exit 0 and a snapshot is written; no output contains a secret value. |
| Gate | none |
| Cases | TC-CFG-053 to TC-CFG-065 |

### TS-CFG-08 Semantic checks PLG-6011 to PLG-6026

| Field | Value |
| --- | --- |
| ID | TS-CFG-08 |
| Title | Semantic checks PLG-6011 to PLG-6026 |
| Objective | Shows that the added semantic checks fire on their conditions only, so that defects the schema cannot express are found. |
| Feature set and components | CFG; RBL (stage 6) |
| Trace | DR-RBL-14, RS-BLUEPRINT-03, RS-BLUEPRINT-09, RS-BLUEPRINT-11, RS-BLUEPRINT-20, RS-BLUEPRINT-39, RS-BRIEF-10, RS-BUDGET-08, RS-CONNECTOR-10, RS-EGRESS-01, RS-ENV-11, RS-EXTENSION-08, RS-OPERATIONS-19, RS-PARAM-36, RS-POLICY-27, RS-PROJECT-03, CHK-6011, CHK-6012, CHK-6013, CHK-6014, CHK-6015, CHK-6016, CHK-6017, CHK-6018, CHK-6019, CHK-6020, CHK-6021, CHK-6022, CHK-6023, CHK-6024, CHK-6025, PLG-6011, PLG-6012, PLG-6013, PLG-6014, PLG-6015, PLG-6016, PLG-6017, PLG-6018, PLG-6019, PLG-6020, PLG-6021, PLG-6022, PLG-6023, PLG-6024, PLG-6025, PLG-6026, PLG-6027, PLG-6028, ADR-050, ADR-062, ADR-067, ADR-071 |
| Test conditions | TCOND-CFG-48: Domain overlap and default Domain.<br>TCOND-CFG-49: Shell and delegation tool consistency.<br>TCOND-CFG-50: Matcher without input.<br>TCOND-CFG-51: Write tools, extension pins, handles, delegation subsets.<br>TCOND-CFG-52: Prices, Brief variables, IP in allow, lease and heartbeat, singletons.<br>TCOND-CFG-53: Cache read-only, index and classifier adapters, fence paths that leave the project. |
| Coverage items | Boundaries: lease 179 s and 180 s with heartbeat 1 m; sibling prefix paths src/a and src/ab. One positive and one negative partition per check. Codes PLG-6011 to 6028 (6029 is owned by the observation area). |
| Technique | Equivalence partitioning; boundary value analysis |
| Quality characteristic | Functional suitability |
| Level and mode | Unit; all |
| Priority | P2 |
| Environment | ENV-1, ENV-2 |
| Preconditions | IR-BASE with the changes named in each case; fixtures all-kinds and connector-sql. |
| Scenario flow | Validate the positive and the negative variant of each check. |
| Pass criteria | The error checks exit 3, the warning checks exit 0 with the stated code, the negative variants give no diagnostic of that code. |
| Gate | none |
| Cases | TC-CFG-066 to TC-CFG-076 |

### TS-CFG-09 Capability check and plan

| Field | Value |
| --- | --- |
| ID | TS-CFG-09 |
| Title | Capability check and plan |
| Objective | Shows that the capability check and the plan compare required and achievable levels per component with the host manifest, report every shortfall with its code and exit code, and have no side effect. |
| Feature set and components | CFG; RBL (stage 7), host manifest |
| Trace | FR-HST-01, FR-HST-05, FR-IR-14, EI-2, DR-RBL-15, RS-PARAM-11, RS-PARAM-36, RS-PARAM-37, RS-PARAM-105, RS-PROJECT-18, RS-PROJECT-19, RS-PROJECT-20, RS-PROJECT-51, CHK-7001, CHK-7002, CHK-7003, CHK-7004, CHK-7005, CHK-7006, CHK-7007, CHK-7008, CHK-7009, CHK-7010, CHK-7011, CHK-7012, CHK-7013, IF-CLI-15, PLG-4006, PLG-7001, PLG-7002, PLG-7003, PLG-7004, PLG-7005, PLG-7006, PLG-7007, PLG-7008, PLG-7009, PLG-7010, PLG-9008, B4, GLO 4.2.17, GLO 5, ADR-069, ADR-073 |
| Test conditions | TCOND-CFG-54: Required level is the maximum of the Project, Blueprint and Egress values.<br>TCOND-CFG-55: A measured level below the required one refuses the start.<br>TCOND-CFG-56: Host version ranges: manifest range warns, Project range errors.<br>TCOND-CFG-57: Missing manifest, hook timeout, missing tool, Codex proposal, instruction size.<br>TCOND-CFG-58: A control with no passing mechanism fails and advice-only mechanisms do not count.<br>TCOND-CFG-59: The plan has the documented structure and writes no file. |
| Coverage items | Boundaries: required equal to and one above achievable; hook timeout 5 s and 5001 ms; host version inclusive bounds 2.1.0 and 2.5.0; instruction size at 75 percent. Plans A and B of the hook gate. Codes PLG-7001 to 7010, 4006, 9008. |
| Technique | Decision table testing; boundary value analysis; requirements-based testing |
| Quality characteristic | Security; reliability; compatibility |
| Level and mode | Integration and system; LC/CC, LC/CX |
| Priority | P1 |
| Environment | ENV-1, ENV-2 (fake manifests MAN-A and MAN-X) |
| Preconditions | IR-BASE; the fake host version script; fixture manifests. |
| Scenario flow | Run plan with manifests and measured levels that make each condition true and false; compare the exit code, the diagnostics and the file system before and after. |
| Pass criteria | Shortfalls exit 4 with the stated PLG-7xxx; warnings exit 0; plan changes no file; the JSON and text forms have the documented members. |
| Gate | GATE G0-01 (plan A and plan B of the hook timeout, tool names), GATE G0-06 (instruction size limit) |
| Cases | TC-CFG-077 to TC-CFG-088 |

### TS-CFG-10 Apply: backup, managed parts, idempotence, nothing outside the project

| Field | Value |
| --- | --- |
| ID | TS-CFG-10 |
| Title | Apply: backup, managed parts, idempotence, nothing outside the project |
| Objective | Shows that apply writes only managed parts of project files after backup and confirmation, records hashes, is idempotent, writes nothing outside the project, and reports a partial state after a failure. |
| Feature set and components | CFG; apply (host integration files) |
| Trace | FR-HST-01, FR-HST-02, NFR-PORT-01, EI-3, CON-5, RS-PARAM-111, RS-PARAM-117, IF-CLI-06, IF-CLI-08, IF-CLI-12, IF-CLI-16, IF-CLI-17, IF-HOST-46, IF-HOST-47, IF-HOST-48, IF-HOST-49, IF-HOST-53, IF-HOST-54, RT-DAT-12, PLG-7001, B1, B6, B7, B8, ADR-070 |
| Test conditions | TCOND-CFG-60: Backup layout and backup.json.<br>TCOND-CFG-61: Only managed parts change; user bytes stay.<br>TCOND-CFG-62: A second apply changes nothing.<br>TCOND-CFG-63: Confirmation rules and dry run.<br>TCOND-CFG-64: A failure in the middle leaves usable backups.<br>TCOND-CFG-65: Nothing is written outside the project, also through links.<br>TCOND-CFG-66: An unmet plan blocks apply.<br>TCOND-CFG-67: applied.json shape and hash rule.<br>TCOND-CFG-68: A second host adds to the record.<br>TCOND-CFG-69: Output equality across platforms. |
| Coverage items | States of apply: planned, confirmed, backed up, written, recorded; failure after the first write. Partitions: TTY or not, --yes, --dry-run, answer y or n; hosts claude and codex. Exit codes 0, 1, 2, 4. |
| Technique | Requirements-based testing; metamorphic testing; fault injection; equivalence partitioning |
| Quality characteristic | Security; reliability; portability |
| Level and mode | System; LC/CC, LC/CX |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | IR-BASE pinned; MAN-A and MAN-X; a project with user text in CLAUDE.md and AGENTS.md and a user hook entry; a fake home with canary files. |
| Scenario flow | Apply; compare managed and unmanaged bytes; apply again; inject failures; check the file system outside the project. |
| Pass criteria | User bytes are unchanged; the second apply is byte-identical and makes no backup; no write outside the project; a failure reports each file state and keeps usable backups. |
| Gate | GATE G0-06 (Codex generated config keys, case TC-CFG-097 only) |
| Cases | TC-CFG-089 to TC-CFG-098 |

### TS-CFG-11 Drift

| Field | Value |
| --- | --- |
| ID | TS-CFG-11 |
| Title | Drift |
| Objective | Shows that drift compares the recorded hashes with the files and the current snapshot and reports ok, modified, missing and stale_snapshot with exit code 10, ignoring changes outside managed parts. |
| Feature set and components | CFG; drift |
| Trace | FR-HST-02, IF-CLI-17, IF-HOST-50, IF-HOST-55, RT-INS-05 |
| Test conditions | TCOND-CFG-70: Clean state.<br>TCOND-CFG-71: Modified managed hook or block.<br>TCOND-CFG-72: Unmanaged edits are not drift.<br>TCOND-CFG-73: Missing file or managed part.<br>TCOND-CFG-74: Stale snapshot line. |
| Coverage items | States ok, modified, missing, stale_snapshot; transitions from applied; forbidden: an unmanaged edit changing the state. Exit codes 0 and 10. |
| Technique | State transition testing; equivalence partitioning |
| Quality characteristic | Reliability; security |
| Level and mode | System; LC/CC, LC/CX |
| Priority | P2 |
| Environment | ENV-1, ENV-2 |
| Preconditions | State after a clean apply. |
| Scenario flow | Change one thing, run drift, restore. |
| Pass criteria | The state of each file and the exit code are as stated. |
| Gate | none |
| Cases | TC-CFG-099 to TC-CFG-102 |

### TS-CFG-12 Static instruction blocks (AGENTS.md and CLAUDE.md)

| Field | Value |
| --- | --- |
| ID | TS-CFG-12 |
| Title | Static instruction blocks (AGENTS.md and CLAUDE.md) |
| Objective | Shows that the generated static instruction blocks follow the marker, content, snapshot-line and size rules and hold no run state. |
| Feature set and components | CFG; instruction block generator (CLAUDE.md, AGENTS.md) |
| Trace | FR-OPS-08, RS-PARAM-105, RS-PARAM-112, CHK-7009, IF-HOST-49, IF-HOST-50, IF-HOST-51, IF-HOST-52, RT-INS-01, RT-INS-02, RT-INS-03, RT-INS-04, RT-INS-06, RT-INS-07, PLG-7009, B4, B7, ADR-068 |
| Test conditions | TCOND-CFG-75: Exact marker lines; one block per file.<br>TCOND-CFG-76: No time, session ID or task state; the snapshot ID on one line.<br>TCOND-CFG-77: At most 40 lines and 4096 bytes.<br>TCOND-CFG-78: Enforced and advice are separated; project-wide guidance only.<br>TCOND-CFG-79: The combined path stays under the host limit; warning at 75 percent. |
| Coverage items | Boundaries: 40 and 41 lines, 4096 and 4097 bytes, 24576 and 24577 bytes of a 32768-byte limit. Marker forms (a) to (d). |
| Technique | Syntax testing; boundary value analysis; metamorphic testing |
| Quality characteristic | Functional suitability; usability |
| Level and mode | Unit and system; all |
| Priority | P2 |
| Environment | ENV-1, ENV-2; ENV-4 for the Codex size check |
| Preconditions | Generated CLAUDE.md and AGENTS.md; test blocks built by the harness. |
| Scenario flow | Parse and generate blocks under different runtime states; run the size checks. |
| Pass criteria | Blocks are byte-equal across states; limits hold on both sides; the content items are present. |
| Gate | GATE G0-06 (host instruction size limit, case TC-CFG-107) |
| Cases | TC-CFG-103 to TC-CFG-107 |

### TS-CFG-13 Rule Builder pipeline: stages, ownership, conflicts, merge order, parser limits, stale sources

| Field | Value |
| --- | --- |
| ID | TS-CFG-13 |
| Title | Rule Builder pipeline: stages, ownership, conflicts, merge order, parser limits, stale sources |
| Objective | Shows that the eight-stage pipeline gives each stage its code range and exit code, that stage ownership is kept for every frontend, and that conflicts, merge order, parser limits and stale sources behave as specified. |
| Feature set and components | RBL (all stages), YAML frontend as black box |
| Trace | FR-IR-06, FR-IR-09, FR-IR-10, FR-IR-14, NFR-DC-05, NFR-SEC-03, CON-5, DR-RBL-01, DR-RBL-02, DR-RBL-04, DR-RBL-05, DR-RBL-08, DR-RBL-09, DR-RBL-10, DR-RBL-13, DR-RBL-15, DR-RBL-17, DR-RBL-18, DR-RBL-19, DR-RBL-20, DR-RBL-21, IR-14, IR-38, IR-48, IR-53, CHK-7001, CHK-7011, PLG-1003, PLG-2001, PLG-2002, PLG-2003, PLG-2004, PLG-2006, PLG-3104, PLG-4001, PLG-5003, PLG-5101, PLG-6001, PLG-6002, PLG-6003, PLG-6009, PLG-7001, PLG-8003, PLG-9003, B1, B2, B3, B6, B8, B13 |
| Test conditions | TCOND-CFG-80: Each stage fails in its own range; stages 1 and 2 stop at the first error, 3 to 5 collect all.<br>TCOND-CFG-81: validate does not run stage 7; plan does and writes nothing.<br>TCOND-CFG-82: Warnings do not stop; errors do.<br>TCOND-CFG-83: The YAML loader reads data only and obeys the resource limits.<br>TCOND-CFG-84: The rules shorthand compiles to the documented resources.<br>TCOND-CFG-85: Conflicts are reported identically in both file orders.<br>TCOND-CFG-86: The merge order is fixed and user-global files are not read.<br>TCOND-CFG-87: The readers survive fuzzing.<br>TCOND-CFG-88: Changed sources deny at the hook without running the pipeline. |
| Coverage items | Stages 1 to 8 with one fault each; limits file size, depth, nodes, documents, files at the limit and one beyond; merge layers default, pack, project, Blueprint, run. Codes PLG-1003, 2001 to 2004, 2006, 3104, 4001, 5003, 5101, 6001, 7001, 8003, 9003. |
| Technique | Equivalence partitioning; boundary value analysis; scenario testing; metamorphic testing; random testing |
| Quality characteristic | Functional suitability; security; reliability |
| Level and mode | Integration and system; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | The YAML frontend and the fake frontend installed; the scenario corpus; fake-claude and fake-codex. |
| Scenario flow | Run one fault per stage; run the frontend corpus; swap file orders; change sources after apply and send hook calls. |
| Pass criteria | Every diagnostic lies in the range of its stage with the right exit code; results do not depend on file order; stale sources are denied with PLG-9003 and the frontend log shows zero calls. |
| Gate | none |
| Cases | TC-CFG-108 to TC-CFG-118 |

### TS-CFG-14 Reader: six operations, request envelope, errors and paging

| Field | Value |
| --- | --- |
| ID | TS-CFG-14 |
| Title | Reader: six operations, request envelope, errors and paging |
| Objective | Shows that the Reader answers its six operations with the documented inputs, outputs, statuses and error causes, never turns a failure into an empty list, and limits what a caller sees. |
| Feature set and components | RDR (Reader), RBL |
| Trace | FR-RDR-01, FR-RDR-03, FR-RDR-04, FR-RDR-06, FR-RDR-07, EI-4, DR-RBL-19, DR-RDR-01, DR-RDR-03, DR-RDR-10, DR-RDR-11, DR-RDR-12, DR-RDR-13, DR-RDR-16, DR-RDR-19, DR-RDR-20, DR-RDR-21, DR-RDR-22, PLG-9053, PLG-9054, PLG-9055, PLG-9056, B1, B11 |
| Test conditions | TCOND-CFG-89: Each operation returns its output fields.<br>TCOND-CFG-90: Missing or unknown request fields are config_error.<br>TCOND-CFG-91: Provenance returns the merge path and ontology data unchanged.<br>TCOND-CFG-92: Lists are paged with a cursor bound to the snapshot.<br>TCOND-CFG-93: The four causes map to the four failure classes.<br>TCOND-CFG-94: Caller rights limit the visible set.<br>TCOND-CFG-95: Every response validates against the schema. |
| Coverage items | Operations role, effective_config, provenance, run_config, diagnostics, list; statuses ok, partial, error; causes absent, config_error, access_denied, reader_failure; page boundaries 50, 50, 20. Codes PLG-9053 to 9056. |
| Technique | Equivalence partitioning; boundary value analysis; fault injection; decision table testing |
| Quality characteristic | Functional suitability; reliability; security |
| Level and mode | Unit and integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fixture snapshot R-SNAP (and R-SNAP-O); a fake Trail with an attempt. |
| Scenario flow | Call each operation with valid and faulty input and compare the response with the schema and the stated fields. |
| Pass criteria | Each response has the documented fields; each fault gives its cause, code and CLI exit code and no list member. |
| Gate | none |
| Cases | TC-CFG-119 to TC-CFG-127 |

### TS-CFG-15 Reader: pending, runtime application, secrets, no side effects, parity, consistency

| Field | Value |
| --- | --- |
| ID | TS-CFG-15 |
| Title | Reader: pending, runtime application, secrets, no side effects, parity, consistency |
| Objective | Shows the honesty rules of the Reader: pending instead of guessing, enforced only with confirmation, masked secrets, no side effects, equal answers on four surfaces, and a stable view of the snapshot. |
| Feature set and components | RDR (Reader), RBL, Trail and probe data |
| Trace | FR-HST-10, FR-IR-06, FR-OPS-02, FR-RDR-02, FR-RDR-05, FR-RDR-06, FR-RDR-07, FR-RDR-08, FR-RDR-09, FR-RDR-10, FR-RDR-11, NFR-PERF-05, NFR-SEC-04, DR-RDR-02, DR-RDR-04, DR-RDR-05, DR-RDR-06, DR-RDR-07, DR-RDR-08, DR-RDR-09, DR-RDR-14, DR-RDR-15, DR-RDR-17, DR-RDR-18, IR-50, RS-PARAM-110, IF-MCP-14, PLG-9054, PLG-9056, B1, B2, B4, B11, GLO 5 |
| Test conditions | TCOND-CFG-96: Insufficient conditions give pending with the missing keys.<br>TCOND-CFG-97: runtime_application is enforced only with evidence; conflicting evidence is declared_only.<br>TCOND-CFG-98: Secrets appear as references or masks.<br>TCOND-CFG-99: A query spawns no process and opens no socket.<br>TCOND-CFG-100: Library, CLI, MCP and daemon give equal responses.<br>TCOND-CFG-101: The Reader and the pipeline share one evaluator.<br>TCOND-CFG-102: A started run keeps its snapshot; latest retries three times.<br>TCOND-CFG-103: Candidate lists are cached per snapshot; evaluation is not.<br>TCOND-CFG-104: Latency is measured before any claim. |
| Coverage items | evaluation values matched, not_matched, pending; runtime_application values not_checked, declared_only, unsupported, enforced; retry bound 3; 100 and 200 request vectors. Codes PLG-9054, 9056. |
| Technique | Decision table testing; metamorphic testing; fault injection; state transition testing |
| Quality characteristic | Security; reliability; performance efficiency |
| Level and mode | Integration and system; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2; ENV-5 for the measurement case |
| Preconditions | R-SNAP; a sentinel secret known to the broker; harnesses for process spawn and sockets; fake host and Trail. |
| Scenario flow | Query under each condition, scan outputs, compare the four surfaces, change sources during reads. |
| Pass criteria | No guessed applicability; no plaintext secret; zero spawn and socket attempts; byte-equal responses on four surfaces; reader_failure after exactly 3 re-reads. |
| Gate | GATE G0-08 (probe evidence, case TC-CFG-130) |
| Cases | TC-CFG-128 to TC-CFG-138 |

### TS-CFG-16 Command-line interface, diagnostics, schemas, versions and design constraints

| Field | Value |
| --- | --- |
| ID | TS-CFG-16 |
| Title | Command-line interface, diagnostics, schemas, versions and design constraints |
| Objective | Shows that the command-line interface follows the interface rules of the requirements (one program, JSON output, exit codes, diagnostic format, explain, schema export, no graphical interface) and that the design constraints on IR change, versions and error codes hold. |
| Feature set and components | CFG; CLI (configuration commands), schema generator |
| Trace | FR-IR-07, FR-IR-12, FR-IR-15, FR-IR-16, FR-OPS-02, NFR-DC-04, NFR-DC-05, NFR-DC-06, EI-1, EI-2, EI-3, EI-4, EI-5, EI-6, CON-3, CON-5, DR-RBL-10, IR-49, IR-50, IR-51, IR-52, IR-55, RS-ENV-14, RS-ENV-15, RS-LIVE-01, RS-LIVE-02, RS-LIVE-03, RS-LIVE-04, RS-LIVE-05, RS-LIVE-07, RS-LIVE-11, RS-PARAM-01, RS-PARAM-02, RS-PARAM-03, IF-CLI-01, IF-CLI-02, IF-CLI-03, IF-CLI-04, IF-CLI-05, IF-CLI-06, IF-CLI-07, IF-CLI-11, IF-CLI-14, IF-CLI-15, IF-CLI-16, IF-CLI-17, IF-CLI-18, IF-CLI-25, IF-CLI-27, PLG-6001 |
| Test conditions | TCOND-CFG-105: One program with the stated sub-commands.<br>TCOND-CFG-106: --json prints one envelope with the library fields.<br>TCOND-CFG-107: Exit codes by failure class; no unassigned code.<br>TCOND-CFG-108: Diagnostic text and JSON format.<br>TCOND-CFG-109: explain for every code.<br>TCOND-CFG-110: Schemas are exported, annotated and checked against the generated ones.<br>TCOND-CFG-111: Live annotations and the immutable default.<br>TCOND-CFG-112: Root search and environment rules.<br>TCOND-CFG-113: ir.query and config.diff.<br>TCOND-CFG-114: No GUI.<br>TCOND-CFG-115: IR changes by written proposal; versions; error code ranges. |
| Coverage items | Exit codes 0, 2, 3, 4, 10; 15 schema files; annotation combinations; root search cases (a) to (e). Codes PLG-3104, 6001, 9045. |
| Technique | Requirements-based testing; equivalence partitioning; syntax testing; decision table testing; inspection |
| Quality characteristic | Usability; maintainability; compatibility |
| Level and mode | System and acceptance; all |
| Priority | P2 |
| Environment | ENV-1, ENV-2 |
| Preconditions | An installed plugness; IR-BASE; a YAML project with an error at a known line. |
| Scenario flow | Run each command with valid and faulty input and compare exit codes and outputs; inspect repository artifacts. |
| Pass criteria | Exit codes and output formats are as stated; every catalog code has an explain text; stored and generated schemas are equal. |
| Gate | none |
| Cases | TC-CFG-139 to TC-CFG-151 |

### TS-CFG-17 Run Fingerprint hash input

| Field | Value |
| --- | --- |
| ID | TS-CFG-17 |
| Title | Run Fingerprint hash input |
| Objective | Show that the Fingerprint hash is the SHA-256 of the RFC 8785 form of the item object, that the object holds no wall-clock time, process ID, or session ID, and that `brief_hash` follows its formula at session start step 4. |
| Feature set and components | CFG; Run Fingerprint (FPR), Runner (INS), Rule Builder (RBL) |
| Trace | IR-40, IR-41, IR-56, FR-FPR-02, DR-FPR-02, DR-FPR-03, RS-PARAM-116, RT-SES-06, PLG-9060, B6 |
| Test conditions | TCOND-CFG-116 Hash of the canonical object; absent items omitted; order irrelevant.<br>TCOND-CFG-117 No time, process ID, or session ID in the object.<br>TCOND-CFG-118 `brief_hash` formula, resolved `base_commit`, absent without Brief, `PLG-9060`. |
| Coverage items | Added item, changed item, reversed key order; two clocks and two session IDs; equal and changed Brief values and template; no Brief; unreadable template. |
| Technique | Metamorphic testing; fault injection |
| Quality characteristic | Reproducibility; functional correctness |
| Level and mode | Unit and integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | The pure function `fingerprint_hash`; fake host; IR-BASE applied; an independent RFC 8785 implementation in the harness. |
| Scenario flow | Compute hashes of constructed objects and of stored Fingerprints, and compare them with the reference computed by the harness. |
| Pass criteria | Hashes equal the reference; equal inputs give equal hashes; changed inputs give different hashes; no run-specific value is present. |
| Gate | none |
| Cases | TC-CFG-152 to TC-CFG-154 |

### TS-CFG-18 Reconciled field names, defaults and conditional fields

| Field | Value |
| --- | --- |
| ID | TS-CFG-18 |
| Title | Reconciled field names, defaults and conditional fields |
| Objective | Show that the Watch alarm fields and checks, the conditional notification and OTLP fields, the defaults of Egress, Operations, Shield and Watch, and the superseded names follow the decisions recorded in Annex G. |
| Feature set and components | CFG; Rule Builder (RBL), Watch (WCH), Operations (DSC, SCL), Shield (ISH, OSH), Egress (EGR) |
| Trace | PLG-4007, PLG-6029, PLG-3104, PLG-3107, PLG-3110, PLG-3111, PLG-3114, RS-WATCH-02, RS-WATCH-06, RS-WATCH-08, RS-WATCH-11, RS-PROJECT-40, RS-ENV-12, RS-ENV-13, RS-ENV-15, RS-EGRESS-03, RS-EGRESS-04, RS-OPERATIONS-02, RS-OPERATIONS-10, RS-SHIELD-08, RS-SHIELD-19, ADR-051, ADR-058, ADR-059, ADR-062, ADR-065 |
| Test conditions | TCOND-CFG-119 Metric catalog check (PLG-4007).<br>TCOND-CFG-120 Window versus the 60 s cycle (PLG-6029).<br>TCOND-CFG-121 Alarm members and operators.<br>TCOND-CFG-122 Conditional `notify_target` and OTLP endpoint (PLG-3114).<br>TCOND-CFG-123 Defaults filled by the core.<br>TCOND-CFG-124 Superseded names and range bounds. |
| Coverage items | Eight catalog metrics and two foreign names; windows 59 s, 60 s, absent; four operators and three removed ones; five removed alarm members; notify values stdout, file, webhook with and without target; ten superseded keys; range bounds 0, 1, 1024, 1025. |
| Technique | Equivalence partitioning; boundary value analysis; decision table testing; error guessing |
| Quality characteristic | Functional correctness; maintainability |
| Level and mode | Unit and integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | IR-BASE; the IR frontend (`--frontend ir`) so that core stages are reached directly. |
| Scenario flow | Validate generated IR variants and compare exit codes, codes, and snapshots with the expected values. |
| Pass criteria | Each variant gives the stated code and exit code; defaults appear in the snapshot with the stated values; no superseded name is accepted. |
| Gate | none |
| Cases | TC-CFG-155 to TC-CFG-160 |

### TS-CFG-19 Generic constraint codes, new Project fields and Live rejection reasons

| Field | Value |
| --- | --- |
| ID | TS-CFG-19 |
| Title | Generic constraint codes, new Project fields and Live rejection reasons |
| Objective | Show that the core reports each kind of generic constraint violation of Annex B Section 7.7 with its one code at its one key path, that the fields and defaults fixed by the second reconciliation (`grant_ttl`, `stop_grace`, `waiting_timeout`, `Cache.ttl`, the OTLP names) are in force, and that a Live change uses the one key form and one of three rejection reasons. |
| Feature set and components | CFG; Rule Builder (RBL), Live Config (LIV), Budget (BUD), Cache (RCH), Watch (WCH) |
| Trace | IR-57, IR-58, IR-59, IR-60, IR-62, RS-POLICY-02, RS-CHECK-03, RS-BLUEPRINT-19, RS-TYPE-12, RS-PROJECT-38, RS-PROJECT-53, RS-PROJECT-54, RS-BUDGET-15, RS-CACHE-02, RS-LIVE-09, RS-LIVE-02, PLG-3107, PLG-3110, PLG-3115, ADR-075, ADR-076, ADR-078, ADR-079, ADR-082, ADR-083, ADR-085 |
| Test conditions | TCOND-CFG-125 Repeated unique id.<br>TCOND-CFG-126 Repeated set element and self reference.<br>TCOND-CFG-127 Glob grammar.<br>TCOND-CFG-128 Cross-field rules.<br>TCOND-CFG-129 Defaults and grades of the reconciled fields.<br>TCOND-CFG-130 Live key form and rejection reasons. |
| Coverage items | Four lists of unique ids; set duplicates in `delegate`, `domains`; ten glob forms; four cross-field rules with two boundary values; eight defaults and five grades; thirteen Live keys against three reasons. |
| Technique | Equivalence partitioning; boundary value analysis; decision table testing |
| Quality characteristic | Functional correctness; maintainability |
| Level and mode | Unit and integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | IR-BASE; the IR frontend (`--frontend ir`); the live-config test API. |
| Scenario flow | Validate generated IR variants and compare codes, key paths, snapshot values and Live results with the expected values. |
| Pass criteria | Each variant gives the stated code at the stated key path; defaults and grades match; each refused Live change carries the stated reason. |
| Gate | none |
| Cases | TC-CFG-161 to TC-CFG-166 |

## Coverage summary

| Requirement family | Scenario IDs |
| --- | --- |
| CHK-6001 to CHK-6025 (semantic checks) | TS-CFG-07, TS-CFG-08 |
| CHK-7001 to CHK-7013 (capability check and plan) | TS-CFG-09, TS-CFG-12, TS-CFG-13 |
| CHK-8001 to CHK-8003 (pinning and frontend checks) | TS-CFG-05 |
| CON (constraints cited) | TS-CFG-10, TS-CFG-13, TS-CFG-16 |
| DR-RBL (Rule Builder) | TS-CFG-01, TS-CFG-03, TS-CFG-04, TS-CFG-05, TS-CFG-06, TS-CFG-08, TS-CFG-09, TS-CFG-13, TS-CFG-14, TS-CFG-16 |
| DR-RDR (Reader component) | TS-CFG-14, TS-CFG-15 |
| EI-1 to EI-6 (external interfaces) | TS-CFG-01, TS-CFG-09, TS-CFG-10, TS-CFG-14, TS-CFG-16 |
| FR-HST-01, FR-HST-02 (plan, apply, drift) | TS-CFG-09, TS-CFG-10, TS-CFG-11 |
| FR-IR (IR model, snapshot, limits, checks) | TS-CFG-01, TS-CFG-02, TS-CFG-03, TS-CFG-04, TS-CFG-05, TS-CFG-06, TS-CFG-07, TS-CFG-09, TS-CFG-13, TS-CFG-15, TS-CFG-16 |
| FR-OPS-08 (static instruction blocks) | TS-CFG-12 |
| FR-RDR (Reader) | TS-CFG-14, TS-CFG-15 |
| IF-* other | TS-CFG-15 |
| IF-CLI (command-line rules) | TS-CFG-09, TS-CFG-10, TS-CFG-11, TS-CFG-16 |
| IF-HOST-46 to IF-HOST-55 (generated file contracts) | TS-CFG-10, TS-CFG-11, TS-CFG-12 |
| IR-* (IR document, origin, canonical form, diagnostics) | TS-CFG-01, TS-CFG-02, TS-CFG-03, TS-CFG-04, TS-CFG-05, TS-CFG-06, TS-CFG-07, TS-CFG-13, TS-CFG-15, TS-CFG-16 |
| NFR-DC-04 to NFR-DC-06 (IR change, error codes, versions) | TS-CFG-13, TS-CFG-16 |
| PLG error codes raised by the core | TS-CFG-01, TS-CFG-02, TS-CFG-03, TS-CFG-04, TS-CFG-05, TS-CFG-06, TS-CFG-07, TS-CFG-08, TS-CFG-09, TS-CFG-10, TS-CFG-12, TS-CFG-13, TS-CFG-14, TS-CFG-15, TS-CFG-16 |
| RS-<KIND> (field rows of the resource kinds, as far as the cases reach them) | TS-CFG-01, TS-CFG-02, TS-CFG-04, TS-CFG-06, TS-CFG-07, TS-CFG-08, TS-CFG-09, TS-CFG-16 |
| RS-ENV, RS-TYPE, RS-PARAM (envelope, types, parameters) | TS-CFG-01, TS-CFG-02, TS-CFG-03, TS-CFG-04, TS-CFG-05, TS-CFG-06, TS-CFG-07, TS-CFG-08, TS-CFG-09, TS-CFG-10, TS-CFG-12, TS-CFG-15, TS-CFG-16 |
| RT-* (runtime requirements cited) | TS-CFG-05, TS-CFG-10, TS-CFG-11, TS-CFG-12 |
| IR-40, IR-41, IR-56 (Fingerprint hash input) | TS-CFG-17 |
| PLG-4007, PLG-6029, PLG-3114 (alarms, conditional fields) and the superseded-name checks | TS-CFG-18 |
| ADR-049 to ADR-085 (reconciliation decisions, as far as the configuration model reaches them) | TS-CFG-06, TS-CFG-08, TS-CFG-09, TS-CFG-10, TS-CFG-12, TS-CFG-16, TS-CFG-17, TS-CFG-18, TS-CFG-19 |
| IR-57 to IR-63 (generic constraint codes) | TS-CFG-01, TS-CFG-02, TS-CFG-18, TS-CFG-19 |
