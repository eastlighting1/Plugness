# Plugness Test Scenarios

| Item | Value |
| --- | --- |
| Document ID | PLG-TSC-001 |
| Version | 1.0 |
| Date | 2026-11-05 |
| Companion to | `Test-Cases.md` (PLG-TCS-001) |
| Test basis | `docs/design/SRS.md` (PLG-SRS-001) with its annexes, `docs/design/Philosophy.md` (PLG-PHI-001), `docs/design/Glossary.md` (PLG-GLO-001) |
| Document type | Test Design Specification (scenario level) |
| Language | English |

## 1 Introduction

### 1.1 Purpose

This document defines the **test scenarios** for Plugness. A test scenario states what is tested, why, with which technique, and under which conditions, without giving the detailed steps. The detailed steps, inputs, and expected results are in `Test-Cases.md`. Every scenario here is covered by at least one test case there.

### 1.2 Scope

The scenarios cover the whole product defined in the SRS: the reference implementation (`plugness`), the YAML frontend (`plugness-iac`), and the ontology frontend (`plugness-onto`); the 35 components and 4 core services; the four usage modes; both hosts; and the non-functional requirements. They also cover the beliefs of `docs/design/Philosophy.md` and the term semantics of `docs/design/Glossary.md` as acceptance criteria.

Out of scope: tests of the hosts themselves (Claude Code, Codex), of git, SQLite, or of third-party libraries. They are used as environments and are not under test.

### 1.3 Standards followed

| Standard | Use in this document |
| --- | --- |
| ISO/IEC/IEEE 29119-3, Test documentation | Content outline of the Test Design Specification (features to be tested, test conditions, coverage items, techniques, priorities, pass criteria) and of the Test Case Specification (in `Test-Cases.md`). |
| ISO/IEC/IEEE 29119-2, Test processes | Test design and implementation process; risk-based prioritization; entry and exit criteria. |
| ISO/IEC/IEEE 29119-4, Test techniques | Names of the test design techniques in Section 5.4. |
| IEEE 829-2008 | Names of the document elements where 29119-3 and IEEE 829 agree (test case identifier, pass/fail criteria). |
| ISO/IEC 25010 | Names of the quality characteristics in Section 5.3. |
| ISO/IEC/IEEE 29148:2018 | Requirement verification and traceability. |

The documents follow the outlines of these standards. They were not checked by an assessor and no formal conformance is claimed. The standards were not consulted clause by clause; no clause numbers are cited.

### 1.4 References

Internal documents only. Section numbers are given where needed.

| Key | Document |
| --- | --- |
| SRS | `Implement/docs/design/SRS.md` and its Appendices A–F |
| ANX | `Implement/docs/design/SRS-Annexes/` (A1, A2, A3, B, C, D1, D2, E, F, G) |
| PHI | `Implement/docs/design/Philosophy.md` (beliefs 1–13) |
| GLO | `Implement/docs/design/Glossary.md` |
| TCS | `Implement/docs/development/testing/Test-Cases.md` |

## 2 Test Basis

| Source | What is taken from it |
| --- | --- |
| SRS main document | Feature requirements `FR-*`, non-functional requirements `NFR-*`, external interfaces `EI-*`, constraints `CON-*`, assumptions `AS-*`. |
| SRS annexes | Detailed requirements `DR-*`, `RS-*`, `IR-*`, `CHK-*`, `IF-*`, `YF-*`, `OF-*`, `RT-*`; error codes `PLG-nnnn`; the pack table; the verification annex (`VT-*`, `SC-*`, `ET-*`) as source of fixtures and test data. |
| Annex G | Principles, rules D1–D11, decisions ADR-001 to ADR-047 (used as test oracles for design intent). |
| Philosophy | The thirteen beliefs: each is an acceptance criterion (area PHI). |
| Glossary | Term semantics and the disambiguation table: each defined distinction is a test condition (area PHI). |

**Oracle rule.** The expected result of a test is taken from a requirement or a defined term, never from the behavior of an implementation. Where a requirement depends on an external host fact (`[UNVERIFIED:G0-nn]`), the test carries the tag `GATE G0-nn` and is runnable only after that gate has passed (SRS Appendix B.1, rule 7).

## 3 Test Approach

### 3.1 Test levels

| Level | Meaning here | Typical scenarios |
| --- | --- | --- |
| Unit | One pure function or one module, no I/O (for example `decide`, canonical JSON, the YAML parser). | decision vectors, parser limits |
| Integration | Several modules with a fake host, a fake frontend, SQLite, and the file system. | session start, ledger, hooks, daemon |
| System | The whole product through its CLI, library, or hook, with fake hosts. | end-to-end flows, parity, recovery |
| Acceptance | Real hosts, or the belief-level scenarios of area PHI. | real-host nightly runs, belief scenarios |

### 3.2 Test environments

| ID | Environment |
| --- | --- |
| ENV-1 | Linux x64, fake Claude host, fake Codex App Server, fake frontend, SQLite, git. |
| ENV-2 | Windows x64 (PowerShell), the same fakes. |
| ENV-3 | Real Claude Code host (nightly, credentials needed). Used only for tests with `GATE` tags and for R-type verification. |
| ENV-4 | Real Codex host (nightly, credentials needed). |
| ENV-5 | Measurement rig: a quiet machine with recorded hardware, for performance tests. |

A test without an environment tag runs in ENV-1 and ENV-2.

### 3.3 Risk-based priority

| Priority | Meaning | Examples |
| --- | --- | --- |
| P1 | A failure lets an action through that should be denied, loses or corrupts data, breaks the audit record, or breaks determinism. | decisions, fail-closed paths, Trail, Ledger, canonical hashing, secrets |
| P2 | A failure breaks a main function but is safe. | configuration build, orchestration, host files |
| P3 | A failure degrades convenience, diagnostics, or documentation. | formatting, messages, optional tools |

P1 scenarios run on every change. P2 scenarios run daily. P3 scenarios run before a release.

### 3.4 Entry and exit criteria

| Item | Criterion |
| --- | --- |
| Entry (a scenario may start) | The requirement it traces to exists in the SRS; the environment is available; for a `GATE` tag, the gate has passed. |
| Exit (a scenario is complete) | All its test cases are executed; no P1 case fails; all P2 failures have an incident; every expected result is checked against the oracle rule. |
| Suite exit (release gate) | Coverage matrices of Section 8 show no uncovered item; zero failing P1; every gate passed or covered by a Change Request. |

### 3.5 Defect classification

Severity 1: authority breach, data loss, broken Trail, or non-reproducible snapshot. Severity 2: a main function wrong but safe. Severity 3: minor. A Severity 1 defect blocks the release.

## 4 Features to Be Tested (Feature Sets)

A feature set is a group of requirements that are tested together. Each has an area code. The area code is used in scenario IDs (`TS-<AREA>-<nn>`) and case IDs (`TC-<AREA>-<nnn>`).

| Area | Feature set | Main requirements |
| --- | --- | --- |
| CFG | Configuration model, IR, snapshot, checks, Reader, plan and apply | `FR-IR`, `FR-RDR`, `FR-HST-01`, `FR-HST-02`, `DR-RBL`, `DR-RDR`, `RS-*`, `CHK-*`, `EI-1` to `EI-6` |
| SCH | Field-level schema conformance of every resource kind (types, defaults, constraints, change grades) | `RS-ENV`, `RS-TYPE`, and the `RS-<KIND>` field rows of Annex B Section 3 |
| PRM | Parameter catalog: defaults, limits, and boundaries | `RS-PARAM-*` of Annex B |
| YML | YAML frontend, golden image, conversion (YAML side) | `FR-YML`, `FR-GLD`, `FR-CNV`, `YF-*` |
| ONT | Ontology frontend and parity with YAML | `FR-ONT`, `FR-CNV-04`, `FR-CNV-05`, `OF-*` |
| INT | Frontend protocol, daemon, CLI, MCP tools, library, usage-mode parity | `FR-FEP`, `FR-OPS`, `EI-10` to `EI-24`, `IF-*` |
| BND | Decision pipeline, policy, fence, shields, credential broker | `FR-DEC`, `FR-POL`, `FR-FNC`, `FR-ISH`, `FR-OSH`, `FR-CRB`, and the matching `DR-*` |
| SPC | Domain, workcell, tool port, handle, delegation table, web gate, egress, connectors, links, hub | `FR-DOM`, `FR-WCL`, `FR-TPT`, `FR-HDL`, `FR-DSP`, `FR-WEB`, `FR-EGR`, `FR-PCN`, `FR-LNK`, `FR-HUB`, and the matching `DR-*` |
| EXE | Session lifecycle, blueprint, brief, class, instance, routing, dispatch, cache, scaling, output check, delegation | `FR-SES`, `FR-BPT`, `FR-BRF`, `FR-CLS`, `FR-INS`, `FR-RTR`, `FR-DSC`, `FR-RCH`, `FR-SCL`, `FR-OCK`, `FR-DLG`, and the matching `DR-*` |
| INF | Working context, session volume, shared workspace, artifact store, ledger, knowledge index, recovery | `FR-WKC`, `FR-SVL`, `FR-SWS`, `FR-ART`, `FR-LDG`, `FR-KIX`, and the matching `DR-*` |
| OBS | Watch, trail, control, human attach, budget, live config, fingerprint | `FR-WCH`, `FR-TRL`, `FR-CTL`, `FR-ATT`, `FR-BUD`, `FR-LIV`, `FR-FPR`, and the matching `DR-*` |
| HST | Host integration, headless mode, launcher, enforcement levels, probe, closure rule, security | `FR-HST-03` to `FR-HST-12`, `EI-10`, `EI-11`, `NFR-SEC`, `NFR-AVL`, Appendix B |
| NFR | Performance, reliability, portability, usability, data, design constraints, maintainability, other | `NFR-PERF`, `NFR-REL`, `NFR-PORT`, `NFR-USE`, `NFR-DATA`, `NFR-DC`, `NFR-MNT`, `NFR-OTH`, `CON-*` |
| PHI | Belief scenarios (Philosophy 1–13) and term-semantics tests (Glossary) | Philosophy beliefs, Glossary Section 5 |

## 5 Conventions

### 5.1 Identifiers

| ID | Form | Example |
| --- | --- | --- |
| Scenario | `TS-<AREA>-<nn>` | `TS-BND-03` |
| Test case | `TC-<AREA>-<nnn>` | `TC-BND-017` |
| Test condition | `TCOND-<AREA>-<nn>` (local to a scenario part) | `TCOND-BND-07` |

IDs are unique over the whole set and never reused. A scenario has one or more cases. A case belongs to exactly one scenario.

### 5.2 Scenario fields (Test Design Specification elements)

Each scenario in an area part has these fields. They are written as one table row, with a short paragraph below for anything that does not fit.

| Field | Meaning |
| --- | --- |
| ID, Title | Identifier and a short title. |
| Objective | What the scenario shows. One or two sentences. |
| Feature set and components | The area, and the component or service codes. |
| Trace | Requirement IDs (`FR-`, `NFR-`, `EI-`, `DR-`, `RS-`, `IF-`, `YF-`, `OF-`, `RT-`, `CHK-`), the belief numbers of the Philosophy (`B1`–`B13`), and Glossary entries when a term semantics is tested. |
| Test conditions | The conditions to show, one per line `TCOND-…`. |
| Coverage items | What is counted as covered: partitions, boundary values, states and transitions, rules, decision-table columns, error codes. |
| Technique | One or more technique names from Section 5.4. |
| Quality characteristic | From Section 5.3. |
| Level and mode | Test level, and the usage modes (`LC/CC`, `LC/CX`, `HL/CC`, `HL/CX`; `all`). |
| Priority | P1, P2, P3 (Section 3.3). |
| Environment | `ENV-n` list; default ENV-1, ENV-2. |
| Preconditions | State that must hold before the scenario starts; fixtures and data (Annex F fixtures `SC-*` may be named). |
| Scenario flow | The high-level sequence of the scenario. |
| Pass criteria | What must be true for the scenario to pass. |
| Gate | `GATE G0-nn` if it depends on an unverified host fact; otherwise `none`. |
| Cases | The IDs of the test cases that implement it. |

### 5.3 Quality characteristics (ISO/IEC 25010 names)

Functional suitability, performance efficiency, compatibility, usability, reliability, security, maintainability, portability.

### 5.4 Test design techniques (ISO/IEC/IEEE 29119-4 names)

Specification-based: requirements-based testing, equivalence partitioning, classification tree method, boundary value analysis, syntax testing, combinatorial testing (pair-wise, each-choice, base-choice), decision table testing, cause-effect graphing, state transition testing, scenario testing, random testing, metamorphic testing. Structure-based: statement, branch, and decision testing, applied to the pure modules (parser, decision function). Experience-based: error guessing.

A scenario names the techniques it uses and the coverage items they produce, for example "boundary value analysis: `hooks.timeout` at 1999 ms, 2000 ms, 2001 ms".

### 5.5 Verification method codes

The codes of SRS Appendix D (U, P, C, F, E, R, M, I, D) are kept in `Test-Cases.md` so that a case shows how the SRS expects it to be verified.

## 6 Rules for Good Scenarios

1. A scenario tests **one idea**. Several ideas are several scenarios.
2. Each requirement of a feature set appears in the trace of at least one scenario, and each case of that scenario verifies it (checked in Section 8).
3. Every P1 requirement has a **negative** scenario or case: the input that must be denied, rejected, or stopped.
4. Every boundary named in a requirement (limit, timeout, count) has boundary cases on both sides.
5. Every state machine has a case for each transition and for at least one forbidden transition.
6. A requirement tagged `[UNVERIFIED:G0-nn]` is tested twice where the closure plan has alternatives: once per plan, each tagged with its gate.
7. A scenario that relies on a Glossary distinction (for example acceptance versus approval) says so in the trace.

## 7 Scenario Catalog

The catalog is the set of area parts. Each part is a file in `Implement/docs/development/testing/scenarios/`. The table below is generated from the parts.

| Area | Scenarios | Cases | P1 | P2 | P3 | Part |
| --- | --- | --- | --- | --- | --- | --- |
| CFG | 19 | 166 | 112 | 44 | 10 | `scenarios/TS-CFG.md`, `cases/TC-CFG.md` |
| SCH | 11 | 113 | 90 | 22 | 1 | `scenarios/TS-SCH.md`, `cases/TC-SCH.md` |
| PRM | 26 | 95 | 57 | 35 | 3 | `scenarios/TS-PRM.md`, `cases/TC-PRM.md` |
| YML | 25 | 199 | 137 | 53 | 9 | `scenarios/TS-YML.md`, `cases/TC-YML.md` |
| ONT | 29 | 230 | 127 | 91 | 12 | `scenarios/TS-ONT.md`, `cases/TC-ONT.md` |
| INT | 29 | 230 | 148 | 70 | 12 | `scenarios/TS-INT.md`, `cases/TC-INT.md` |
| BND | 20 | 102 | 94 | 8 | 0 | `scenarios/TS-BND.md`, `cases/TC-BND.md` |
| SPC | 20 | 104 | 93 | 10 | 1 | `scenarios/TS-SPC.md`, `cases/TC-SPC.md` |
| EXE | 20 | 109 | 85 | 22 | 2 | `scenarios/TS-EXE.md`, `cases/TC-EXE.md` |
| INF | 19 | 215 | 136 | 70 | 9 | `scenarios/TS-INF.md`, `cases/TC-INF.md` |
| OBS | 21 | 109 | 64 | 39 | 6 | `scenarios/TS-OBS.md`, `cases/TC-OBS.md` |
| HST | 19 | 103 | 77 | 24 | 2 | `scenarios/TS-HST.md`, `cases/TC-HST.md` |
| NFR | 17 | 81 | 49 | 21 | 11 | `scenarios/TS-NFR.md`, `cases/TC-NFR.md` |
| PHI | 31 | 112 | 58 | 43 | 11 | `scenarios/TS-PHI.md`, `cases/TC-PHI.md` |
| **Total** | **306** | **1968** | **1327** | **552** | **89** | |

### 7.1 All scenarios

| ID | Title | Priority | Technique | Cases |
| --- | --- | --- | --- | --- |
| TS-CFG-01 | IR document and spec schema validation | P1 | Equivalence partitioning; boundary value analysis; error guessing | 11 |
| TS-CFG-02 | Names, common types, defaults and normalization | P1 | Boundary value analysis; equivalence partitioning; syntax testing; metamorphic testing | 11 |
| TS-CFG-03 | Origin data and sidecar | P2 | Equivalence partitioning; syntax testing; fault injection | 5 |
| TS-CFG-04 | Canonical JSON and snapshot ID | P1 | Metamorphic testing; syntax testing; combinatorial testing | 8 |
| TS-CFG-05 | Pinning, snapshot file, immutability and atomic swap | P1 | State transition testing; fault injection; error guessing | 9 |
| TS-CFG-06 | Limits check (stage 5') | P1 | Boundary value analysis; equivalence partitioning; scenario testing | 8 |
| TS-CFG-07 | Semantic checks PLG-6001 to PLG-6010 | P1 | Decision table testing; equivalence partitioning; boundary value analysis; state transitio | 13 |
| TS-CFG-08 | Semantic checks PLG-6011 to PLG-6026 | P2 | Equivalence partitioning; boundary value analysis | 11 |
| TS-CFG-09 | Capability check and plan | P1 | Decision table testing; boundary value analysis; requirements-based testing | 12 |
| TS-CFG-10 | Apply: backup, managed parts, idempotence, nothing outside the project | P1 | Requirements-based testing; metamorphic testing; fault injection; equivalence partitioning | 10 |
| TS-CFG-11 | Drift | P2 | State transition testing; equivalence partitioning | 4 |
| TS-CFG-12 | Static instruction blocks (AGENTS.md and CLAUDE.md) | P2 | Syntax testing; boundary value analysis; metamorphic testing | 5 |
| TS-CFG-13 | Rule Builder pipeline: stages, ownership, conflicts, merge order, parser limits, stale sources | P1 | Equivalence partitioning; boundary value analysis; scenario testing; metamorphic testing;  | 11 |
| TS-CFG-14 | Reader: six operations, request envelope, errors and paging | P1 | Equivalence partitioning; boundary value analysis; fault injection; decision table testing | 9 |
| TS-CFG-15 | Reader: pending, runtime application, secrets, no side effects, parity, consistency | P1 | Decision table testing; metamorphic testing; fault injection; state transition testing | 11 |
| TS-CFG-16 | Command-line interface, diagnostics, schemas, versions and design constraints | P2 | Requirements-based testing; equivalence partitioning; syntax testing; decision table testi | 13 |
| TS-CFG-17 | Run Fingerprint hash input | P1 | Metamorphic testing; fault injection | 3 |
| TS-CFG-18 | Reconciled field names, defaults and conditional fields | P1 | Equivalence partitioning; boundary value analysis; decision table testing; error guessing | 6 |
| TS-CFG-19 | Generic constraint codes, new Project fields and Live rejection reasons | P1 | Equivalence partitioning; boundary value analysis; decision table testing | 6 |
| TS-SCH-01 | Resource envelope and cross-kind rules | P1 | Equivalence partitioning; boundary value analysis; decision table testing; error guessing | 9 |
| TS-SCH-02 | Common value types | P1 | Boundary value analysis; equivalence partitioning; syntax testing; metamorphic testing | 15 |
| TS-SCH-03 | Project resource | P1 | Boundary value analysis; equivalence partitioning; decision table testing; state transitio | 17 |
| TS-SCH-04 | Blueprint resource | P1 | Boundary value analysis; equivalence partitioning; decision table testing; state transitio | 15 |
| TS-SCH-05 | Policy resource and match grammar | P1 | Boundary value analysis; syntax testing; decision table testing; state transition testing | 8 |
| TS-SCH-06 | Shield resource | P1 | Boundary value analysis; equivalence partitioning; state transition testing; metamorphic t | 6 |
| TS-SCH-07 | Brief and Check resources | P2 | Boundary value analysis; decision table testing; syntax testing; state transition testing | 8 |
| TS-SCH-08 | Connector resource | P1 | Boundary value analysis; decision table testing; syntax testing; state transition testing | 12 |
| TS-SCH-09 | Egress and Routes resources | P1 | Boundary value analysis; equivalence partitioning; error guessing; state transition testin | 8 |
| TS-SCH-10 | Budget, Operations and Knowledge resources | P1 | Boundary value analysis; equivalence partitioning; state transition testing; decision tabl | 9 |
| TS-SCH-11 | Cache, Watch and Extension resources | P1 | Boundary value analysis; equivalence partitioning; decision table testing; metamorphic tes | 6 |
| TS-PRM-01 | Envelope, protocol, and hash constants | P1 | Boundary value analysis; equivalence partitioning; requirements-based testing | 4 |
| TS-PRM-02 | Names, handles, and path limits | P2 | Boundary value analysis; syntax testing | 3 |
| TS-PRM-03 | Parser, IR, condition, regular expression, and secret-scan limits | P1 | Boundary value analysis; error guessing; metamorphic testing (linear time) | 4 |
| TS-PRM-04 | Hook timeout and observation fail-open | P1 | Boundary value analysis; decision table testing (fail_open x event class); state transitio | 4 |
| TS-PRM-05 | Approval timeout and notifier channel | P1 | Boundary value analysis; state transition testing (pending, approved, expired); equivalenc | 5 |
| TS-PRM-06 | Retention, payload mode, and Trail record types | P1 | Boundary value analysis; equivalence partitioning; state transition testing | 5 |
| TS-PRM-07 | Workcell, enforcement level, and control defaults | P2 | Equivalence partitioning; decision table testing; boundary value analysis (level order) | 5 |
| TS-PRM-08 | Bundled packs, class presets, shell and write tool sets | P2 | Requirements-based testing; equivalence partitioning; combinatorial testing (each-choice) | 4 |
| TS-PRM-09 | Blueprint defaults and limits | P2 | Boundary value analysis; equivalence partitioning; state transition testing | 4 |
| TS-PRM-10 | Decision defaults: default deny and strictness order | P1 | Decision table testing; equivalence partitioning | 2 |
| TS-PRM-11 | Check parameters: no-progress, retries, command timeout, exit codes | P1 | Boundary value analysis; state transition testing; equivalence partitioning | 5 |
| TS-PRM-12 | Brief variables and template size | P2 | Boundary value analysis; equivalence partitioning | 2 |
| TS-PRM-13 | Shield parameters: flag action, size, MIME, paths, thresholds, wrapping | P1 | Boundary value analysis; equivalence partitioning; decision table testing | 5 |
| TS-PRM-14 | Connector parameters: timeout, result limits, types, tool count | P1 | Boundary value analysis; equivalence partitioning | 4 |
| TS-PRM-15 | Egress proxy limits: ports, sizes, blocked addresses, status, TLS | P1 | Boundary value analysis; equivalence partitioning; error guessing | 4 |
| TS-PRM-16 | Hub limits and message format | P2 | Boundary value analysis; equivalence partitioning | 2 |
| TS-PRM-17 | Router priority and no-match action | P2 | Equivalence partitioning; decision table testing | 2 |
| TS-PRM-18 | Budget units, money arithmetic, exhaustion, and waiting timeout | P1 | Boundary value analysis; equivalence partitioning; state transition testing | 5 |
| TS-PRM-19 | Dispatcher: concurrency, lease, heartbeat, and Ledger states | P1 | Boundary value analysis; equivalence partitioning; state transition testing | 4 |
| TS-PRM-20 | Scaler: target count, cycle, idle timeout, retries, backoff | P2 | Boundary value analysis; equivalence partitioning; metamorphic testing (replay) | 4 |
| TS-PRM-21 | Knowledge chunking, search, and file size | P2 | Boundary value analysis; equivalence partitioning | 3 |
| TS-PRM-22 | Cache lifetime, size, and key | P2 | Boundary value analysis; metamorphic testing (equal keys for equal normalized input) | 3 |
| TS-PRM-23 | Watch export and alarm defaults, metric groups | P3 | Equivalence partitioning; boundary value analysis | 2 |
| TS-PRM-24 | Extension mode, timeout, and start-up timeout | P2 | Boundary value analysis; equivalence partitioning | 3 |
| TS-PRM-25 | Backends, state layout, generated blocks, and fingerprint input | P2 | Equivalence partitioning; boundary value analysis; requirements-based testing | 4 |
| TS-PRM-26 | Bounded retries and single definition of defaults | P1 | Boundary value analysis; inspection | 3 |
| TS-YML-01 | Forbidden YAML constructs are rejected | P1 | Equivalence partitioning; boundary value analysis; syntax testing; error guessing | 8 |
| TS-YML-02 | Accepted syntax, scalar typing, encoding, and positions | P1 | Equivalence partitioning; boundary value analysis; syntax testing | 8 |
| TS-YML-03 | Syntax and size limits at and beyond the boundary | P1 | Boundary value analysis | 5 |
| TS-YML-04 | Parser robustness and parser-gate closure plans | P1 | Random testing; error guessing; metamorphic testing | 6 |
| TS-YML-05 | Loader discovery, file set, and reading order | P1 | Equivalence partitioning; decision table testing; metamorphic testing | 7 |
| TS-YML-06 | Path containment: traversal, links, junctions, reserved names | P1 | Equivalence partitioning; boundary value analysis; error guessing; random testing | 10 |
| TS-YML-07 | No interpolation, secret references, and file references | P1 | Equivalence partitioning; boundary value analysis | 6 |
| TS-YML-08 | Envelope, kinds, names, unknown keys, and hints | P1 | Equivalence partitioning; boundary value analysis; decision table testing; syntax testing | 10 |
| TS-YML-09 | Surface shorthands, regex dialect, domains, and opaque values | P2 | Equivalence partitioning; boundary value analysis; syntax testing | 7 |
| TS-YML-10 | Pack references, scope, and application order | P1 | Equivalence partitioning; boundary value analysis; decision table testing | 5 |
| TS-YML-11 | Pack integrity, lock file, and pack methods | P1 | Equivalence partitioning; boundary value analysis; metamorphic testing; state transition t | 8 |
| TS-YML-12 | Bundled packs equal the neutral pack table | P1 | Requirements-based testing; equivalence partitioning; decision table testing | 9 |
| TS-YML-13 | Five-layer merge, origins, and canonical order | P1 | Requirements-based testing; decision table testing; metamorphic testing; state transition  | 11 |
| TS-YML-14 | List operators, protected deny rules, limits, and run arguments | P1 | Equivalence partitioning; boundary value analysis; random testing; decision table testing | 9 |
| TS-YML-15 | Rules shorthand compiles every `when` value | P1 | Requirements-based testing; decision table testing; equivalence partitioning; boundary val | 11 |
| TS-YML-16 | Rule conflicts and layer strength | P1 | Decision table testing; metamorphic testing; state transition testing | 4 |
| TS-YML-17 | Brief templates and instances | P1 | Syntax testing; boundary value analysis; equivalence partitioning; decision table testing | 8 |
| TS-YML-18 | Tools: init presets, fmt, and migrate | P2 | Equivalence partitioning; boundary value analysis; metamorphic testing; scenario testing | 9 |
| TS-YML-19 | Schema export and explain | P2 | Requirements-based testing; equivalence partitioning; metamorphic testing | 5 |
| TS-YML-20 | Diagnostics: record, position, order, and origin | P1 | Requirements-based testing; equivalence partitioning; decision table testing; metamorphic  | 8 |
| TS-YML-21 | Golden image: freeze, verify, run, and diff | P1 | Scenario testing; state transition testing; equivalence partitioning; metamorphic testing | 9 |
| TS-YML-22 | Export to YAML files and conversion | P1 | Requirements-based testing; equivalence partitioning; metamorphic testing; fault injection | 10 |
| TS-YML-23 | Frontend protocol, purity, and determinism | P1 | Scenario testing; requirements-based testing; fault injection; metamorphic testing; random | 10 |
| TS-YML-24 | Test obligations of the YAML frontend repository | P2 | Requirements-based testing; scenario testing; random testing | 8 |
| TS-YML-25 | Reconciled field names, conditional fields, constraint codes and frontend failures | P1 | Decision table testing; error guessing; fault injection | 8 |
| TS-ONT-01 | Entry file, layout, Turtle syntax, and encoding | P1 | Requirements-based testing; syntax testing; boundary value analysis; equivalence partition | 8 |
| TS-ONT-02 | Input limits at their boundaries | P1 | Boundary value analysis | 6 |
| TS-ONT-03 | Path safety, no network, no side effects | P1 | Error guessing; fault injection; boundary value analysis; inspection | 7 |
| TS-ONT-04 | Imports, local catalog, and JSON-LD | P1 | Error guessing; syntax testing; boundary value analysis; metamorphic testing | 8 |
| TS-ONT-05 | Resource identity, blank nodes, and literals | P1 | Equivalence partitioning; decision table testing; boundary value analysis | 10 |
| TS-ONT-06 | Vocabulary modules, term rules, and completeness | P2 | Requirements-based testing; equivalence partitioning; decision table testing; combinatoria | 12 |
| TS-ONT-07 | Shape violations and their codes | P1 | Decision table testing; boundary value analysis; equivalence partitioning | 14 |
| TS-ONT-08 | Reference resolution | P1 | Equivalence partitioning | 3 |
| TS-ONT-09 | Packs, layers, merge modes, and the run layer | P1 | Decision table testing; requirements-based testing; metamorphic testing | 9 |
| TS-ONT-10 | Fixed inference rules R1 to R23b, positive and near-miss | P1 | Decision testing; equivalence partitioning; inspection | 11 |
| TS-ONT-11 | Fixed point, bounds, conflicts, and confluence | P1 | Decision testing; boundary value analysis; fault injection; random testing | 7 |
| TS-ONT-12 | Unsupported constructs by position | P1 | Error guessing; equivalence partitioning; combinatorial testing (each-choice) | 5 |
| TS-ONT-13 | Origin entries, derivations, and explain | P1 | Requirements-based testing; decision table testing | 5 |
| TS-ONT-14 | Policy rule ordering | P1 | Requirements-based testing; boundary value analysis; decision table testing; mutation test | 11 |
| TS-ONT-15 | Class-level rule grounding | P1 | Scenario testing; boundary value analysis; metamorphic testing | 11 |
| TS-ONT-16 | Projection and parity: Project, Blueprint, Policy, Brief, Check | P1 | Metamorphic testing (two notations); equivalence partitioning; boundary value analysis | 9 |
| TS-ONT-17 | Projection and parity: Shield, Connector, Egress, Routes, Budget, Operations, Knowledge, Cache, Watch, Extension | P2 | Metamorphic testing (two notations) | 6 |
| TS-ONT-18 | Shared scenarios and error-code parity | P1 | Scenario testing; random testing; equivalence partitioning | 3 |
| TS-ONT-19 | User invariants: the 13 shipped ones and project invariants | P1 | Decision table testing; boundary value analysis; equivalence partitioning | 9 |
| TS-ONT-20 | SPARQL query command | P1 | Equivalence partitioning; boundary value analysis; combinatorial testing (each-choice); me | 10 |
| TS-ONT-21 | The twelve named audit queries | P2 | Requirements-based testing; metamorphic testing | 6 |
| TS-ONT-22 | The six profiles equal the pack table | P1 | Requirements-based testing; metamorphic testing; inspection | 11 |
| TS-ONT-23 | Init presets and pack methods | P2 | Combinatorial testing (each-choice); metamorphic testing; boundary value analysis | 6 |
| TS-ONT-24 | Determinism | P1 | Random testing; metamorphic testing; fault injection | 8 |
| TS-ONT-25 | Diagnostics | P1 | Requirements-based testing; boundary value analysis; random testing | 7 |
| TS-ONT-26 | Export and round trip | P1 | Requirements-based testing; metamorphic testing; scenario testing; inspection | 11 |
| TS-ONT-27 | Frontend protocol conformance | P1 | Requirements-based testing; equivalence partitioning; measurement | 6 |
| TS-ONT-28 | Test-suite obligations | P2 | Inspection; random testing; requirements-based testing | 7 |
| TS-ONT-29 | Reconciled terms, conditional fields and constraint codes | P1 | Decision table testing | 4 |
| TS-INT-01 | Frontend process framing and handshake | P1 | Requirements-based testing; equivalence partitioning; boundary value analysis; error guess | 8 |
| TS-INT-02 | Frontend selection, detect, and the IR pass-through | P1 | Equivalence partitioning; metamorphic testing; error guessing. | 6 |
| TS-INT-03 | Frontend pinning by hash | P1 | Requirements-based testing; boundary value analysis; equivalence partitioning. | 4 |
| TS-INT-04 | Frontend execution limits and isolation | P1 | Boundary value analysis; requirements-based testing; inspection. | 5 |
| TS-INT-05 | Compile contract and fail-closed handling of frontend faults | P1 | Requirements-based testing; equivalence partitioning; fault injection; metamorphic testing | 6 |
| TS-INT-06 | Reproducible compile and the runtime path | P1 | Requirements-based testing; boundary value analysis; process monitoring. | 5 |
| TS-INT-07 | Optional frontend methods A: schema, fmt, migrate, init, explain | P2 | Requirements-based testing; decision table testing; equivalence partitioning. | 5 |
| TS-INT-08 | Optional frontend methods B: packs, export and convert, query | P2 | Equivalence partitioning; boundary value analysis; metamorphic testing. | 4 |
| TS-INT-09 | Daemon endpoint, framing, handshake, and authentication | P1 | Requirements-based testing; boundary value analysis; equivalence partitioning; inspection. | 12 |
| TS-INT-10 | Daemon errors, cancellation, fallback, and hosted services | P1 | Requirements-based testing; equivalence partitioning; fault injection; metamorphic testing | 6 |
| TS-INT-11 | Operation catalog: every method of the common operation list | P1 | Requirements-based testing; boundary value analysis; decision table testing. | 9 |
| TS-INT-12 | Events and streams | P2 | State transition testing; equivalence partitioning; boundary value analysis; random testin | 5 |
| TS-INT-13 | CLI global rules and exit codes | P1 | Requirements-based testing; decision table testing; equivalence partitioning; random testi | 12 |
| TS-INT-14 | CLI command reference: configuration and query commands | P1 | Requirements-based testing; equivalence partitioning; state transition testing. | 6 |
| TS-INT-15 | CLI command reference: session, daemon, operator, ledger, and development commands | P1 | Requirements-based testing; equivalence partitioning; state transition testing. | 13 |
| TS-INT-16 | MCP server: tool set, exposure rule, caller context, errors | P1 | Decision table testing; requirements-based testing; combinatorial testing (each-choice); e | 7 |
| TS-INT-17 | MCP delegation tools | P1 | Boundary value analysis; decision table testing; state transition testing; metamorphic tes | 12 |
| TS-INT-18 | MCP tools: read, status, hub, knowledge, notes | P1 | Boundary value analysis; equivalence partitioning; error guessing. | 6 |
| TS-INT-19 | Library API (TypeScript and Python) | P2 | Equivalence partitioning; boundary value analysis; metamorphic testing; inspection. | 10 |
| TS-INT-20 | Identical results across library, CLI, daemon, and hook | P1 | Metamorphic testing; requirements-based testing; equivalence partitioning. | 6 |
| TS-INT-21 | Hook command contract and the fail-closed table | P1 | Decision table testing; boundary value analysis; fault injection; scenario testing. | 13 |
| TS-INT-22 | Claude Code integration: event handling and generated files | P1 | Decision table testing; state transition testing; metamorphic testing; boundary value anal | 8 |
| TS-INT-23 | Codex integration: App Server client and generated configuration | P1 | State transition testing; decision table testing; fault injection; equivalence partitionin | 12 |
| TS-INT-24 | Launcher and shim | P1 | Requirements-based testing; equivalence partitioning; metamorphic testing. | 6 |
| TS-INT-25 | Extension contract | P1 | Decision table testing; boundary value analysis; equivalence partitioning; fault injection | 11 |
| TS-INT-26 | Backend interfaces and conformance suites | P1 | Requirements-based testing; boundary value analysis; fault injection; random testing. | 11 |
| TS-INT-27 | Egress Proxy and connector gateway interfaces | P1 | Boundary value analysis; equivalence partitioning; state transition testing; random testin | 14 |
| TS-INT-28 | Infrastructure interfaces: git, SQLite, OpenTelemetry | P2 | Equivalence partitioning; requirements-based testing. | 3 |
| TS-INT-29 | Reconciled interface decisions | P1 | Equivalence partitioning; fault injection; decision table testing; state transition testin | 5 |
| TS-BND-01 | Decision stages 0 to 7 run in order and stop at the first deny | P1 | Decision table testing; boundary value analysis; equivalence partitioning | 6 |
| TS-BND-02 | Default deny, first-match rule order, and rule schema | P1 | Equivalence partitioning; boundary value analysis; syntax testing; decision table testing | 6 |
| TS-BND-03 | Strictness combination and start versus Live Policy | P1 | Decision table testing; metamorphic testing; state transition testing | 4 |
| TS-BND-04 | Extension answers can only tighten and fail closed | P1 | Decision table testing; boundary value analysis; state transition testing; error guessing | 4 |
| TS-BND-05 | Shield flag raises write and execute calls at stage 7 | P1 | Decision table testing; equivalence partitioning | 3 |
| TS-BND-06 | POSIX shell parsing: supported syntax matches, unsupported syntax never allows | P1 | Equivalence partitioning; syntax testing; boundary value analysis; decision table testing; | 6 |
| TS-BND-07 | PowerShell and cmd parsing | P1 | Equivalence partitioning; error guessing; metamorphic testing (plan A versus plan B) | 4 |
| TS-BND-08 | Match keys: path, url, arg, regex, and three-valued logic | P1 | Boundary value analysis; equivalence partitioning; decision table testing (three-valued lo | 7 |
| TS-BND-09 | Fail-closed error matrix of the decision pipeline and the hook | P1 | Decision table testing; boundary value analysis; error guessing (fault injection) | 7 |
| TS-BND-10 | Record before execute | P1 | Requirements-based testing; equivalence partitioning; state transition testing; error gues | 5 |
| TS-BND-11 | Determinism, parity of surfaces, and the default-deny sweep | P1 | Structure-based inspection; metamorphic testing; random testing; requirements-based testin | 3 |
| TS-BND-12 | Tool Fence at start, immutability, and measured level | P1 | Equivalence partitioning; state transition testing (with a forbidden transition); boundary | 6 |
| TS-BND-13 | Argument-level control on Codex | P1 | Scenario testing; decision table testing | 4 |
| TS-BND-14 | Input Shield: wrapping, the four input kinds, and marking of host results | P1 | Equivalence partitioning; syntax testing; error guessing; scenario testing | 6 |
| TS-BND-15 | Input Shield: rule checks, classifier, Codex turn gate, and tightening | P1 | Boundary value analysis; equivalence partitioning; decision table testing; error guessing | 6 |
| TS-BND-16 | Output Shield: scanning and delivery | P1 | Boundary value analysis; equivalence partitioning; decision table testing; state transitio | 7 |
| TS-BND-17 | Credential Broker: isolation, mapping, rotation, masking | P1 | Scenario testing with a canary; equivalence partitioning; state transition testing; random | 7 |
| TS-BND-18 | Rule 1 and Rule 2 end to end: data cannot change authority | P1 | Metamorphic testing; error guessing; boundary value analysis | 4 |
| TS-BND-19 | Defaults, names and single reason strings fixed by the reconciliation | P1 | Boundary value analysis; equivalence partitioning; negative testing | 4 |
| TS-BND-20 | Constraint violation codes of the generic types and Live rejection reasons | P1 | Equivalence partitioning; decision table testing; error guessing | 3 |
| TS-SPC-01 | Domain required, declared, well-formed, and non-overlapping | P1 | Equivalence partitioning; boundary value analysis; requirements-based testing | 5 |
| TS-SPC-02 | Domain isolation in decision, records, and storage | P1 | Decision table testing; random testing; error guessing; state transition testing | 5 |
| TS-SPC-03 | Headless Domain resolution | P1 | Decision table testing; equivalence partitioning | 3 |
| TS-SPC-04 | Workcell creation: path, mode, permissions, and reuse | P2 | Equivalence partitioning; state transition testing | 4 |
| TS-SPC-05 | Workcell cleanup order and failure | P1 | Scenario testing; fault injection; state transition testing | 3 |
| TS-SPC-06 | Workcell path validation and immutability | P1 | Error guessing; boundary value analysis; random testing | 5 |
| TS-SPC-07 | Tool Port declaration and start-time comparison | P1 | Equivalence partitioning; boundary value analysis; decision table testing | 6 |
| TS-SPC-08 | Tool Port at run time and the Codex configuration directory | P1 | Equivalence partitioning; state transition testing; scenario testing | 6 |
| TS-SPC-09 | Handle: format, mapping, and single active session | P1 | Boundary value analysis; random testing; state transition testing | 7 |
| TS-SPC-10 | Dispatch table and delegation limits | P1 | Equivalence partitioning; boundary value analysis; state transition testing | 9 |
| TS-SPC-11 | Web Gate | P1 | Decision table testing; state transition testing; scenario testing | 6 |
| TS-SPC-12 | Egress proxy: per-session address, allow list, and tunnels | P1 | Equivalence partitioning; boundary value analysis; requirements-based testing | 6 |
| TS-SPC-13 | Egress network safety, enforcement levels, and proxy failure | P1 | Boundary value analysis; error guessing; fault injection | 6 |
| TS-SPC-14 | Connector call safety: schema, fixed query, returned fields | P1 | Equivalence partitioning; boundary value analysis; random testing; error guessing | 4 |
| TS-SPC-15 | Connector types, MCP gateway, code hash, and tightening | P1 | Equivalence partitioning; scenario testing per closure plan; metamorphic testing | 5 |
| TS-SPC-16 | Connector writes, timeouts, secrets, and call records | P1 | State transition testing; boundary value analysis; fault injection | 6 |
| TS-SPC-17 | Agent Link: direction, chain, schema, Domain, tightening, cycles | P1 | Equivalence partitioning; boundary value analysis; random testing | 6 |
| TS-SPC-18 | Agent Hub: queue, schema, routing, delivery, and backpressure | P1 | Equivalence partitioning; boundary value analysis; fault injection; state transition testi | 8 |
| TS-SPC-19 | Reconciled Domain path rule and Egress denial reasons | P1 | Boundary value analysis; decision table testing | 2 |
| TS-SPC-20 | Dispatch Table well-formedness: self reference and repeated entries | P1 | Equivalence partitioning; boundary value analysis | 2 |
| TS-EXE-01 | Session start: success path, step order, and cleanup rule | P1 | Scenario testing; state transition testing; decision table testing; error guessing | 5 |
| TS-EXE-02 | Session start: failures before the claim (steps 1 to 4) | P1 | Error guessing; equivalence partitioning; boundary value analysis | 7 |
| TS-EXE-03 | Session start: failures in steps 5 to 12 and reverse-order cleanup | P1 | Fault injection (error guessing); boundary value analysis; equivalence partitioning; state | 8 |
| TS-EXE-04 | Headless attach by the first hook call | P1 | Scenario testing; decision table testing; random testing (race); error guessing | 5 |
| TS-EXE-05 | Blueprint merge, hash identity, validation, and session record | P1 | Combinatorial testing; metamorphic testing; equivalence partitioning; boundary value analy | 7 |
| TS-EXE-06 | Host settings isolation and generated host files | P1 | Requirements-based testing; error guessing; metamorphic testing | 4 |
| TS-EXE-07 | Boot Brief: rendering, validation, immutability, and steering | P1 | Boundary value analysis; syntax testing; requirements-based testing; error guessing | 7 |
| TS-EXE-08 | Agent Class presets and maximum turns | P1 | Boundary value analysis; decision table testing; state transition testing; scenario testin | 7 |
| TS-EXE-09 | Agent Instance: boundary guarantee, run state, host exit, exit codes | P1 | Metamorphic testing; equivalence partitioning; error guessing; requirements-based testing | 7 |
| TS-EXE-10 | Intent Router: priorities, enum-only classification, review queue | P2 | Decision table testing; equivalence partitioning; error guessing; random testing; boundary | 7 |
| TS-EXE-11 | Work Dispatcher: atomic claim, lease, concurrency, policy | P1 | Random testing (concurrency); boundary value analysis; metamorphic testing; fault injectio | 7 |
| TS-EXE-12 | Result Cache: key, read-only rule, hit, storage, TTL, purge, prompt order | P2 | Metamorphic testing; equivalence partitioning; boundary value analysis; scenario testing | 6 |
| TS-EXE-13 | Agent Scaler: target, idle stop, termination request, retries | P2 | Boundary value analysis; decision table testing; state transition testing; metamorphic tes | 5 |
| TS-EXE-14 | Output Check: verdict from schema and command, error handling, evidence | P1 | Equivalence partitioning; boundary value analysis; decision table testing; error guessing | 5 |
| TS-EXE-15 | Output Check: retry limit, no-progress detection, tighten-only changes | P1 | Boundary value analysis; state transition testing; decision table testing | 4 |
| TS-EXE-16 | Delegation lifecycle: delegate, collect, accept, request changes, contract versions | P1 | Scenario testing; decision table testing; boundary value analysis; state transition testin | 5 |
| TS-EXE-17 | Cancel, termination, late results, reconcile, and coordinator epoch | P1 | State transition testing; fault injection; boundary value analysis | 4 |
| TS-EXE-18 | Dispatch and Scale defaults, concurrency slots, and the retry rule | P1 | Boundary value analysis; equivalence partitioning; decision table testing | 4 |
| TS-EXE-19 | Approval timeout, grant lifetime, stop grace, and cache lifetime defaults | P2 | Equivalence partitioning; boundary value analysis; state transition testing | 3 |
| TS-EXE-20 | Static prompt sections and manifest values of a Class | P2 | Equivalence partitioning; boundary value analysis | 2 |
| TS-INF-01 | Working Context re-injection and directive blocks | P2 | Scenario testing; boundary value analysis; syntax testing; fault injection (error guessing | 15 |
| TS-INF-02 | Session Volume: resume, step commits, hand-off file | P1 | Requirements-based testing; equivalence partitioning; boundary value analysis; error guess | 12 |
| TS-INF-03 | Shared Workspace: read-only area, own sub-directory, append-only notes | P1 | Equivalence partitioning; boundary value analysis; error guessing; fault injection | 15 |
| TS-INF-04 | Artifact Store: key rule, immutability, versions, checksum, upload by Plugness only | P1 | Requirements-based testing; boundary value analysis; equivalence partitioning; fault injec | 14 |
| TS-INF-05 | Ledger transitions on the main path (T01 to T09) | P1 | State transition testing; decision table testing; boundary value analysis; equivalence par | 19 |
| TS-INF-06 | Ledger failure and requeue transitions (T13, T19, T20, T21) | P1 | State transition testing; equivalence partitioning; boundary value analysis; decision tabl | 7 |
| TS-INF-07 | Ledger cancel path (T14 to T18, T22 to T25) | P1 | State transition testing; boundary value analysis; equivalence partitioning | 11 |
| TS-INF-08 | Ledger forbidden transitions and rejection rules | P1 | State transition testing; decision table testing; random testing; error guessing | 13 |
| TS-INF-09 | Ledger atomicity, compare-and-set, epoch fence, and leases | P1 | Fault injection (error guessing); random testing; decision table testing; boundary value a | 12 |
| TS-INF-10 | Acceptance, evidence, and read-only Ledger tools | P1 | Requirements-based testing; decision table testing; equivalence partitioning; metamorphic  | 9 |
| TS-INF-11 | Knowledge Index: pinned version, search results, and Input Shield | P2 | Scenario testing; boundary value analysis; equivalence partitioning; error guessing | 13 |
| TS-INF-12 | Knowledge Index: build, chunking, atomic publish, and configuration | P1 | Metamorphic testing; boundary value analysis; fault injection; decision table testing | 10 |
| TS-INF-13 | Recovery matrix: crash, lease, daemon restart, lock, corrupt Live file, Trail failure | P1 | Scenario testing; fault injection (error guessing); boundary value analysis; equivalence p | 17 |
| TS-INF-14 | External writes: idempotency key and reconcile (T10, T11, T12) | P1 | State transition testing; boundary value analysis; fault injection; equivalence partitioni | 9 |
| TS-INF-15 | Data dictionary: tables, columns, constraints, WAL, files | P1 | Requirements-based testing; equivalence partitioning; decision table testing; error guessi | 16 |
| TS-INF-16 | Retention defaults and deletion that keeps the Trail verifiable | P2 | Boundary value analysis; metamorphic testing; equivalence partitioning; fault injection | 8 |
| TS-INF-17 | Instruction blocks, data blocks, and validation results | P2 | Boundary value analysis; metamorphic testing; equivalence partitioning; decision table tes | 11 |
| TS-INF-18 | Second commit failure and the immutable index pin | P1 | Boundary value analysis; fault injection; decision table testing | 2 |
| TS-INF-19 | Waiting deadlines and the Live records | P1 | Equivalence partitioning; requirements-based testing; negative testing | 2 |
| TS-OBS-01 | Agent Watch: fixed metrics, labels, alarms | P2 | requirements-based testing; equivalence partitioning; boundary value analysis; state trans | 7 |
| TS-OBS-02 | Agent Watch: opt-in export, buffer, operation, sink | P1 for the default-off case (TC-OBS-008), P2 for the others | equivalence partitioning; boundary value analysis; metamorphic testing; error guessing | 7 |
| TS-OBS-03 | Action Trail: append-only, record schema, chain per Domain, masking | P1 | error guessing; equivalence partitioning; random testing; boundary value analysis | 4 |
| TS-OBS-04 | Action Trail: chain verification, query, replay | P1 (verify), P2 and P3 (replay, query) | requirements-based testing; error guessing; boundary value analysis; metamorphic testing | 5 |
| TS-OBS-05 | Action Trail: record before act, write failure denies | P1 | state transition testing; error guessing; boundary value analysis; scenario testing | 7 |
| TS-OBS-06 | Action Trail: payload modes, retention, TrailStore | P2 | equivalence partitioning; boundary value analysis; fault injection | 3 |
| TS-OBS-07 | Agent Control: commands, issuer, order, operator token | P1 | equivalence partitioning; decision table testing; state transition testing; metamorphic te | 4 |
| TS-OBS-08 | Agent Control: stop, stopping, confirmation | P1 | state transition testing; boundary value analysis; error guessing | 6 |
| TS-OBS-09 | Agent Control: pause, steer, change-class, state table | P2 | state transition testing; boundary value analysis; equivalence partitioning | 5 |
| TS-OBS-10 | Human Attach: requests, decisions, timeout, states | P1 | equivalence partitioning; boundary value analysis; state transition testing; random testin | 5 |
| TS-OBS-11 | Human Attach: authority, notifier, cancellation, grant, residual risk | P1 (P2 for notifier and doctor) | decision table testing; equivalence partitioning; boundary value analysis; state transitio | 5 |
| TS-OBS-12 | Budget Guard: cost, limits, scopes, exhaustion | P1 for cost, limits, scopes, exhaustion; P2 for claim gate, delegation, resource errors | boundary value analysis; decision table testing; random testing; state transition testing; | 10 |
| TS-OBS-13 | Budget Guard: unknown usage and the host usage forms | P1 for TC-OBS-069; P2 for the usage forms | boundary value analysis; metamorphic testing; equivalence partitioning | 4 |
| TS-OBS-14 | Live Config: storage, revisions, validation, approval grade | P1 | equivalence partitioning; boundary value analysis; random testing; decision table testing; | 5 |
| TS-OBS-15 | Live Config: effective value computation | P1 | equivalence partitioning; random testing; metamorphic testing | 3 |
| TS-OBS-16 | Live Config: atomic write, lock, recovery, Windows | P1 | state transition testing (fault at each step); boundary value analysis; metamorphic testin | 4 |
| TS-OBS-17 | Live Config: read protocol, corruption, config_change, apply points, access | P1 (TC-OBS-085, 086, 089), P2 (the others) | random testing; equivalence partitioning; state transition testing; error guessing; metamo | 6 |
| TS-OBS-18 | Run Fingerprint | P1 (fields, hash, first call), P2 (range, diff) | equivalence partitioning; metamorphic testing; boundary value analysis; scenario testing | 8 |
| TS-OBS-19 | Stopped tasks in the Ledger and exit codes of operator commands | P1 (Ledger), P2 (exit codes) | state transition testing; decision table testing | 2 |
| TS-OBS-20 | Project parameters of Agent Control and Human Attach: stop grace and grant lifetime | P1 | boundary value analysis; equivalence partitioning; decision table testing | 4 |
| TS-OBS-21 | Names, defaults and records fixed by decisions ADR-074 to ADR-084 | P1 (deadlines, key form), P2 (OTLP names, resume) | equivalence partitioning; boundary value analysis; syntax testing; error guessing | 5 |
| TS-HST-01 | Hook command contract: input, output, order, and parity | P1 | Requirements-based testing; equivalence partitioning; boundary value analysis; error guess | 6 |
| TS-HST-02 | Hook timeout and watchdog | P1 | Boundary value analysis; requirements-based testing | 3 |
| TS-HST-03 | Fail-closed on snapshot and Live Config faults | P1 | Equivalence partitioning; error guessing; decision table testing (fault x outcome) | 3 |
| TS-HST-04 | Fail-closed on daemon path, core path, domain, and observation events | P1 | Decision table testing; requirements-based testing; error guessing | 3 |
| TS-HST-05 | Claude event mapping against the fake Claude caller | P1 | Scenario testing; combinatorial testing (each-choice over PreToolUse stages); state transi | 6 |
| TS-HST-06 | Session attach, unmanaged sessions, and enforcement at attach | P1 | State transition testing; requirements-based testing; equivalence partitioning | 5 |
| TS-HST-07 | Codex App Server client: protocol, state, version, and errors | P1 | Requirements-based testing; equivalence partitioning; state transition testing; error gues | 4 |
| TS-HST-08 | Codex approvals, turn checks, and stop | P1 | Requirements-based testing; decision table testing; state transition testing; error guessi | 7 |
| TS-HST-09 | Launcher and shim | P1 | Requirements-based testing; equivalence partitioning; metamorphic testing (shim vs run) | 5 |
| TS-HST-10 | Plan, apply, backup, drift, and the instruction block per host | P2 | Requirements-based testing; equivalence partitioning; state transition testing (drift stat | 8 |
| TS-HST-11 | Capability manifest and plan checks (PLG-7xxx) | P2 | Boundary value analysis; equivalence partitioning; requirements-based testing | 4 |
| TS-HST-12 | doctor, probe, and enforcement levels | P1 | Requirements-based testing; equivalence partitioning; boundary value analysis (required vs | 5 |
| TS-HST-13 | Self-approval defense and operator authority | P1 | Requirements-based testing; equivalence partitioning; decision table testing (role x token | 5 |
| TS-HST-14 | Daemon transport: access, framing, and version | P1 | Boundary value analysis; equivalence partitioning; requirements-based testing | 3 |
| TS-HST-15 | Content security: malicious input, secrets, tamper, SSRF, and egress of data | P1 | Error guessing; equivalence partitioning; boundary value analysis; metamorphic testing (of | 6 |
| TS-HST-16 | Availability and assumption fallbacks | P2 | Requirements-based testing; equivalence partitioning; error guessing | 2 |
| TS-HST-17 | Gates: closure plans A, B, and C of the host checks | P1 | Scenario testing on a real host; requirements-based testing of the exit criterion | 23 |
| TS-HST-18 | Closure rule: no silent downgrade, gate record, and assumption failure | P1 | Requirements-based testing; error guessing | 2 |
| TS-HST-19 | Resolved decisions at the hook and plan boundary | P1 (TC-HST-101, TC-HST-103), P2 (TC-HST-102) | Equivalence partitioning; metamorphic testing | 3 |
| TS-NFR-01 | Decision-path latency targets | P2 | Requirements-based testing; decision table testing (p95 above or below 50 ms) | 4 |
| TS-NFR-02 | Other performance targets and the measurement protocol | P2 (the transaction count case is P1) | Requirements-based testing; boundary value analysis; error guessing | 6 |
| TS-NFR-03 | Crash consistency and atomic configuration | P1 | Fault injection (error guessing); random testing; state transition testing | 7 |
| TS-NFR-04 | Idempotent external writes and reconcile | P1 | Fault injection; equivalence partitioning; decision table testing | 3 |
| TS-NFR-05 | Failure recovery | P1 | Fault injection; boundary value analysis; state transition testing | 6 |
| TS-NFR-06 | Cross-platform runtime | P1 | Equivalence partitioning; metamorphic testing; fault injection (reader without share-delet | 5 |
| TS-NFR-07 | Windows paths, shells, and a new platform | P1 | Equivalence partitioning; boundary value analysis; decision table testing; error guessing; | 6 |
| TS-NFR-08 | Determinism | P1 | Metamorphic testing; random testing (seed `0x504C47`); boundary value analysis; syntax tes | 7 |
| TS-NFR-09 | Conformance vectors across modes | P1 | Requirements-based testing; error guessing; conformance testing across modes | 4 |
| TS-NFR-10 | Design constraints by inspection and demonstration | P2 (the crate rule is P1) | Inspection with negative probes; demonstration | 5 |
| TS-NFR-11 | Safe by default, offline, and local | P1 | Equivalence partitioning; scenario testing; error guessing | 5 |
| TS-NFR-12 | Complexity budget and error actionability | P2 (the secret masking case is P1) | Combinatorial testing (each-choice); scenario testing; requirements-based testing | 5 |
| TS-NFR-13 | Data model, WAL, and versions | P1 | Equivalence partitioning; boundary value analysis; inspection by test; concurrency test | 5 |
| TS-NFR-14 | Retention and privacy | P1 | Boundary value analysis; equivalence partitioning; fault injection | 4 |
| TS-NFR-15 | Maintainability and testability | P1 (traceability and parity cases), P2 (fakes), P3 (evaluation) | Requirements-based testing; conformance testing; metamorphic testing (seed and order); err | 4 |
| TS-NFR-16 | Telemetry, documentation, packaging, and assumptions | P1 (telemetry), P2 (assumption AS-2), P3 (documentation, packaging) | Decision table testing; inspection; equivalence partitioning | 4 |
| TS-NFR-17 | Retry schedule and boundary of the retry limit | P2 | Boundary value analysis; decision table testing | 1 |
| TS-PHI-01 | Authority lives outside the model | P1 | Scenario testing; error guessing (permission sentence); equivalence partitioning (tool in  | 4 |
| TS-PHI-02 | Data is evidence, never command | P1 | Decision table testing (flag, on_flag, tool effect); error guessing (injection text); equi | 4 |
| TS-PHI-03 | Declare, do not script | P2 | Syntax testing (forbidden constructs); error guessing. | 3 |
| TS-PHI-04 | Declared, enforced, and measured are three different things | P1 | Equivalence partitioning (probe state); boundary value analysis (required L3 against measu | 4 |
| TS-PHI-05 | Safety comes first: the default is no | P1 | Decision table testing (fail-closed rows); boundary value analysis (`hooks.timeout`); erro | 5 |
| TS-PHI-06 | A lower layer, Live Config, or an extension can only tighten | P1 | Equivalence partitioning (tighter, equal, looser, revert); boundary value analysis (`max_t | 4 |
| TS-PHI-07 | Determinism where it matters, freedom where it helps | P2 | Metamorphic testing (reorder keys and files, expect equal ID); scenario testing; random te | 3 |
| TS-PHI-08 | State lives outside the conversation | P2 | State transition testing (running, killed, resumed); scenario testing; metamorphic testing | 3 |
| TS-PHI-09 | Record before act; everything can be reconstructed | P1 | Scenario testing; error guessing (record edit); state transition testing (session start to | 4 |
| TS-PHI-10 | Secrets never reach records, logs, or tool results | P1 | Equivalence partitioning (location: Trail, log, error, Reader, output); error guessing. | 3 |
| TS-PHI-11 | Done means evidence, not assertion | P1 | State transition testing (valid and forbidden transitions); equivalence partitioning (exit | 5 |
| TS-PHI-12 | One accountable Main Agent: a Sub-agent cannot widen its authority | P1 | Boundary value analysis (budget 2.00 USD against 2.00 and 3.00); equivalence partitioning  | 4 |
| TS-PHI-13 | Cancel is a request; stale and late results are not merged | P1 | State transition testing (including the forbidden transition `cancelling` to `done`); erro | 4 |
| TS-PHI-14 | Unknown is a state, not an absence | P1 | State transition testing; equivalence partitioning (status query declared, absent); error  | 5 |
| TS-PHI-15 | Complexity must pay for itself | P2 | Boundary value analysis (file and line count); error guessing (wildcard); equivalence part | 3 |
| TS-PHI-16 | One core, many surfaces; one meaning, many notations | P2 | Metamorphic testing (change notation, expect the same IR); scenario testing; requirements- | 4 |
| TS-PHI-17 | Worked example end to end: the document reviewer (Philosophy Section 10) | P1 | Scenario testing; metamorphic testing (two notations); decision table testing (probe outco | 6 |
| TS-PHI-18 | Acceptance versus approval | P1 | Equivalence partitioning (object kind: task, request); state transition testing; error gue | 4 |
| TS-PHI-19 | Setting versus configuration | P2 | Equivalence partitioning (valid, invalid, edited-after-validate); state transition testing | 2 |
| TS-PHI-20 | Snapshot versus start snapshot | P2 | Metamorphic testing; state transition testing. | 3 |
| TS-PHI-21 | Declared level versus measured level | P2 | Equivalence partitioning (declared above, equal to, below measured); requirements-based te | 3 |
| TS-PHI-22 | Revision versus version | P3 | Equivalence partitioning (Live change, pack, artifact); requirements-based testing. | 2 |
| TS-PHI-23 | Decision versus judgment | P2 | Equivalence partitioning (record type); requirements-based testing. | 3 |
| TS-PHI-24 | The three meanings of "domain" | P2 | Equivalence partitioning (Agent Domain, host name, RDFS domain); error guessing. | 3 |
| TS-PHI-25 | Policy and rule | P2 | Equivalence partitioning (kinds of rule); scenario testing. | 4 |
| TS-PHI-26 | Kind and Project | P3 | Equivalence partitioning (resource kind, event kind); boundary value analysis (0, 1, 2 `Pr | 3 |
| TS-PHI-27 | Frontend, host, and host name | P2 | Equivalence partitioning; error guessing (swapped values); requirements-based testing (gre | 4 |
| TS-PHI-28 | Agent Class, ontology class, and the two presets | P2 | Equivalence partitioning (init preset, class preset, ontology class); decision table testi | 3 |
| TS-PHI-29 | Invariant, grounding, and acceptance criterion | P2 | Equivalence partitioning; error guessing; requirements-based testing (grep criterion). | 5 |
| TS-PHI-30 | Terminology in messages and error templates | P3 | Requirements-based testing (output and template checks with grep criteria); equivalence pa | 4 |
| TS-PHI-31 | Agent Domain paths are disjoint | P2 | Equivalence partitioning | 1 |


## 8 Coverage

The matrices are generated from the traces of the scenario parts and the case parts.

### 8.1 Requirements

| Family | Items | Covered by at least one case | Not covered |
| --- | --- | --- | --- |
| Feature requirements (`FR`) | 230 | 230 | 0 |
| Non-functional requirements (`NFR`) | 52 | 52 | 0 |
| External interfaces (`EI`) | 19 | 19 | 0 |
| Constraints (`CON`) | 10 | 10 | 0 |
| Detailed requirements (components) (`DR`) | 423 | 423 | 0 |
| Semantic and capability checks (`CHK`) | 41 | 41 | 0 |
| Error codes (`PLG`) | 221 | 221 | 0 |
| Interface requirements (`IF`) | 265 | 265 | 0 |
| YAML frontend requirements (`YF`) | 204 | 204 | 0 |
| Ontology frontend requirements (`OF`) | 206 | 206 | 0 |
| Resource specification requirements (`RS`) | 543 | 543 | 0 |
| Runtime requirements (`RT`) | 243 | 243 | 0 |
| Philosophy beliefs (`BELIEF`) | 13 | 13 | 0 |

Every item of every family above is covered by at least one test case.

### 8.2 Beliefs of the Philosophy

| Belief | Scenarios (area PHI and others) | Cases |
| --- | --- | --- |
| B1 | TS-CFG-10, TS-CFG-13, TS-CFG-14, TS-CFG-15, TS-INT-03, TS-INT-06, TS-INT-09, TS-INT-13 +49 | 79 |
| B2 | TS-CFG-07, TS-CFG-13, TS-CFG-15, TS-INT-12, TS-INT-16, TS-INT-18, TS-INT-21, TS-INT-22 +16 | 38 |
| B3 | TS-CFG-13, TS-YML-01, TS-YML-07, TS-YML-11, TS-YML-15, TS-YML-17, TS-EXE-05, TS-PHI-03 +1 | 13 |
| B4 | TS-CFG-09, TS-CFG-12, TS-CFG-15, TS-INT-15, TS-INT-21, TS-INT-23, TS-INT-24, TS-INT-25 +17 | 49 |
| B5 | TS-CFG-06, TS-YML-04, TS-YML-06, TS-YML-10, TS-YML-12, TS-YML-14, TS-INT-01, TS-INT-02 +67 | 119 |
| B6 | TS-CFG-04, TS-CFG-10, TS-CFG-13, TS-CFG-17, TS-YML-05, TS-YML-13, TS-YML-21, TS-YML-22 +22 | 40 |
| B7 | TS-CFG-05, TS-CFG-10, TS-CFG-12, TS-INT-18, TS-INT-23, TS-SPC-09, TS-SPC-18, TS-EXE-05 +9 | 28 |
| B8 | TS-CFG-05, TS-CFG-10, TS-CFG-13, TS-YML-21, TS-INT-06, TS-INT-12, TS-INT-16, TS-INT-17 +40 | 63 |
| B9 | TS-INT-13, TS-INT-17, TS-INT-22, TS-INT-23, TS-INT-27, TS-EXE-01, TS-EXE-09, TS-EXE-12 +15 | 35 |
| B10 | TS-INT-17, TS-INT-18, TS-SPC-20, TS-EXE-05, TS-EXE-16, TS-EXE-17, TS-HST-13, TS-PHI-11 +5 | 24 |
| B11 | TS-CFG-14, TS-CFG-15, TS-BND-06, TS-BND-07, TS-BND-08, TS-BND-09, TS-BND-14, TS-SPC-09 +18 | 36 |
| B12 | TS-INT-13, TS-INT-24, TS-PHI-03, TS-PHI-15 | 6 |
| B13 | TS-CFG-04, TS-CFG-13, TS-YML-12, TS-YML-22, TS-ONT-14, TS-ONT-18, TS-ONT-22, TS-ONT-26 +13 | 27 |


## 9 Assumptions, Dependencies, and Risks

| ID | Item |
| --- | --- |
| TA-1 | The fake hosts implement the protocol subset of Annex F Section 2.2. Their fidelity is checked against recorded transcripts (Annex F, ENV requirements). |
| TA-2 | Real-host tests are nightly and may be absent in a given run. The suite exit criterion then requires the gate status of the affected requirements to be reported as not passed. |
| TA-3 | Performance targets are targets (SRS Section 3.3). A miss is reported with the measured value. |
| TA-4 | The test cases are specifications. No implementation exists when they are written. Expected results come from the oracle rule (Section 2). |
| TR-1 | Risk: a requirement with a wrong oracle gives a wrong test. Mitigation: each case names its requirement IDs, so a requirement change finds its tests. |
| TR-2 | Risk: hosts change. Mitigation: gates and capability manifests (SRS Appendix B). |
