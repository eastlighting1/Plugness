# Plugness Work Breakdown Structure

| Item | Value |
| --- | --- |
| Document ID | PLG-WBS-001 |
| Version | 1.0 |
| Date | 2026-11-05 |
| Document type | Work Breakdown Structure with WBS dictionary |
| Basis | `docs/design/SRS.md` (PLG-SRS-001) and `docs/design/SRS-Annexes/`, `docs/development/testing/Test-Scenarios.md`, `docs/development/testing/Test-Cases.md`, `docs/design/Philosophy.md`, `docs/design/Glossary.md` |
| Language | English |

Implementation checkpoint (2026-12-02): M7 implementation and scoped verification now cover the Section 6 completion window: 1.1, 1.2, 2.1, 2.4, 6.2, 6.4, 6.5, 7.2.13, 7.2.14, 7.4.3, 7.5, 7.6, 8.2, 8.3, 8.4 and 9.1–9.4. Delivered artifacts include the dual-frontend demo, exact coverage inventory/reviews, measured local performance, evaluation tooling, reference/operator documentation, verified source/binary packaging and fail-closed release gates. This is not formal completion of every package: internal composite-verification debt and prerequisite-bound host/model/nightly judgments remain explicit. See [current WBS status](../../tracking/WBS-STATUS.md) and [M7 acceptance ledger](../../tracking/M7-ACCEPTANCE.md). Next work is closure of the named release gates, not an invented M8 milestone.

## 1 Introduction

### 1.1 Purpose

This document breaks the Plugness program into deliverable-oriented work packages. It gives each element a code, a description of its scope, its deliverables, its acceptance criteria, the requirements it implements, its predecessors, its responsible roles, its milestone, and a size indicator. It is the basis for the project plan, the schedule, the staffing, and the cost estimate. It contains none of them, because the SRS set holds no staffing or calendar data (SRS Appendix B.5, decision DQ-7).

### 1.2 Scope

The WBS covers the whole product defined in the SRS: three repositories (the reference implementation, the YAML frontend, the ontology frontend), the shared contracts between them, the integration work, verification and validation (the test documents), documentation, and release readiness for the reference release. It also covers the project management work that this product needs.

Not in the WBS (deferred scope, SRS Section 2.6 and NFR-OTH-05): npm and PyPI publishing, signing, SBOM, and attestation; platforms other than Windows x64 and Linux x64; external backend adapters beyond the defaults; pack recognition in conversion; pack parameters; mixed-notation projects. The deferred scope register (9.4) records them.

### 1.3 Standards followed

| Standard | Use in this document |
| --- | --- |
| PMI Practice Standard for Work Breakdown Structures | Deliverable-oriented hierarchy; the 100 % rule; mutual exclusivity of elements; work packages as the lowest level; the WBS dictionary; numbering by level. |
| PMI A Guide to the Project Management Body of Knowledge (WBS and WBS dictionary) | Content of dictionary entries: code, description, deliverables, acceptance criteria, responsible parties, dependencies, and estimates. |
| ISO 21502, Project, programme and portfolio management, Guidance on project management | Work breakdown and responsibility assignment as part of planning. |
| IEEE 1058, Software project management plans | The WBS and responsibility content of a software project management plan. |
| ISO/IEC/IEEE 12207, Software life cycle processes | The split between implementation, verification and validation, documentation, and release. |
| ISO/IEC/IEEE 29148 and ISO/IEC/IEEE 29119 | Requirement and test traceability (Section 9). |

The document follows the structure and content rules of these standards. It was not assessed by a third party, and no formal conformance is claimed. The standards were not consulted clause by clause; no clause numbers are cited.

### 1.4 Reading guide

Section 2 states the rules of the WBS. Section 3 shows the structure. Section 4 is the dictionary (the main part). Section 5 lists the component work packages. Sections 6 to 8 give milestones, dependencies, and responsibilities. Section 9 proves the 100 % rule. Section 10 states assumptions, risks, and change control.

## 2 Principles and Conventions

### 2.1 Structure rules

| Rule | Meaning in this WBS |
| --- | --- |
| Deliverable orientation | Elements name things that are produced (a module, a document, a test suite, a report), not activities. Project management and spikes are the only process elements. |
| 100 % rule | The elements of a level add up to the whole scope of their parent. Every requirement of the SRS set is claimed by at least one element (Section 9.1 shows the check). |
| Mutual exclusivity | A requirement is implemented in one work package. Where two elements touch the same requirement family, the dictionary says which one owns it. Section 9.2 lists the families that have more than one claimant. |
| Levels | Level 1 is a major deliverable group. Levels 2 to 4 decompose it. A leaf is a work package. An element with children is a summary element; it has no own work. |
| Numbering | Dotted decimal: `3.6.2.1` is the first child of `3.6.2`. Codes are never reused. |
| Work package | The lowest element. It has one lead role, one milestone window, and acceptance criteria that can be checked by the test documents. Planning splits a work package into tasks and estimates them. |

### 2.2 Boundaries

| Boundary | Rule |
| --- | --- |
| Repositories | Work in `plugness` is in WBS 3. Work in `plugness-iac` is in WBS 4. Work in `plugness-onto` is in WBS 5. Work that spans them is in WBS 6. Work that is not in a repository (plans, reports) is marked X. |
| Contracts | The specification of the IR, the frontend protocol, the scenario corpus, and the pack table belongs to WBS 2. The code that implements them belongs to WBS 3, 4, 5. |
| Unit tests | Unit and property tests of a module belong to the work package that implements it. System, integration, end-to-end, fault, performance, and real-host tests belong to WBS 7. |
| Component configuration | The core implements a component (WBS 3.6). The fields that configure it are accepted by the IR engine (3.2.1), written by the YAML frontend (WBS 4), and written by the ontology frontend (WBS 5). Their equal meaning is checked in 6.2. |
| Documentation | Reference text that is generated from specifications (error catalog, schemas) is built in WBS 8.2. Comments in code belong to the module. |

### 2.3 Size indicator

The size indicator is a planning aid, not an estimate of effort. For an implementation element it is the number of distinct requirement IDs that the element claims, including those of its descendants. For a test-implementation element (7.2.n) it is the number of test cases of the area. The classes are in the table.

| Class | Requirements claimed | Test cases (7.2.n) |
| --- | --- | --- |
| XS | 1 to 10 | up to 50 |
| S | 11 to 25 | 51 to 100 |
| M | 26 to 60 | 101 to 150 |
| L | 61 to 120 | 151 to 200 |
| XL | more than 120 | more than 200 |

The numbers come from the SRS set and the test documents on the date of this document. Effort in person-days is set by the team when it is known.

### 2.4 Roles

Roles are types of work, not named people. The SRS set gives no staffing data. A person may hold several roles.

| Code | Role | Typical content |
| --- | --- | --- |
| PM | Project manager | plan, schedule, risk, gates, change control, release |
| ARC | Architect | contracts, decisions, baseline, integration design |
| COR | Core engineer | Rust core, runtime, interfaces, components |
| FRN | Frontend engineer | YAML and ontology frontends |
| HST | Host integration engineer | host adapters, launcher, manifests, spikes |
| TST | Test engineer | test infrastructure, test code, test reports |
| DOC | Technical writer | docs/guides and references |
| SEC | Security reviewer | security review, safety packs, audits |

In the dictionary, "lead / support" gives the role that is accountable and the role that works with it.

### 2.5 Milestones

The milestones M0 to M7 are those of SRS Section 2.6: M0 Contract, M1 YAML frontend, M1b Ontology frontend, M2 Single session, M3 Integration, M4 Expansion A, M5 Expansion B, M6 Ontology depth, M7 Coverage. A work package has a milestone window (first to last milestone). No calendar dates are given.

## 3 WBS Overview

### 3.1 Structure diagram (levels 0 to 2)

```mermaid
flowchart LR
    R["0 Plugness program"]
    R --> N1["1 Program management"]
    R --> N2["2 Baseline and shared contracts"]
    R --> N3["3 Reference implementation (SS-1, plugness)"]
    R --> N4["4 YAML frontend (SS-2, plugness-iac)"]
    R --> N5["5 Ontology frontend (SS-3, plugness-onto)"]
    R --> N6["6 Cross-repository integration"]
    R --> N7["7 Verification and validation"]
    R --> N8["8 Documentation"]
    R --> N9["9 Release readiness"]
    N1 --> N1_1["1.1 Planning, schedule, and risk management"]
    N1 --> N1_2["1.2 Governance, decision log, and change control"]
    N1 --> N1_3["1.3 Gate management"]
    N1 --> N1_4["1.4 Environments, accounts, and tooling"]
    N2 --> N2_1["2.1 Requirements baseline upkeep"]
    N2 --> N2_2["2.2 IR contract"]
    N2 --> N2_3["2.3 Frontend protocol contract"]
    N2 --> N2_4["2.4 Conformance scenario corpus"]
    N2 --> N2_5["2.5 Pack content table"]
    N2 --> N2_6["2.6 Version and compatibility policy"]
    N3 --> N3_1["3.1 Workspace and foundations"]
    N3 --> N3_2["3.2 IR and snapshot engine"]
    N3 --> N3_3["3.3 Frontend client"]
    N3 --> N3_4["3.4 Decision pipeline"]
    N3 --> N3_5["3.5 Persistence layer"]
    N3 --> N3_6["3.6 Components and core services"]
    N3 --> N3_7["3.7 Session runtime"]
    N3 --> N3_8["3.8 Host integration"]
    N3 --> N3_9["3.9 Interfaces and extension points"]
    N4 --> N4_1["4.1 Strict YAML syntax"]
    N4 --> N4_2["4.2 Loader"]
    N4 --> N4_3["4.3 Envelope and surface schema"]
    N4 --> N4_4["4.4 Packs and presets"]
    N4 --> N4_5["4.5 Merge engine"]
    N4 --> N4_6["4.6 Rules shorthand compiler"]
    N4 --> N4_7["4.7 Brief templates"]
    N4 --> N4_8["4.8 Tools: init, fmt, migrate, schema, explain"]
    N4 --> N4_9["4.9 Diagnostics and origins"]
    N4 --> N4_10["4.10 Golden image support and export"]
    N4 --> N4_11["4.11 Protocol server and conformance"]
    N5 --> N5_1["5.1 Vocabulary"]
    N5 --> N5_2["5.2 Shapes"]
    N5 --> N5_3["5.3 Input syntax and imports"]
    N5 --> N5_4["5.4 Inference"]
    N5 --> N5_5["5.5 Ordering and grounding"]
    N5 --> N5_6["5.6 Projection to IR"]
    N5 --> N5_7["5.7 Invariants and queries"]
    N5 --> N5_8["5.8 Profiles and presets"]
    N5 --> N5_9["5.9 Determinism, export, and parity"]
    N5 --> N5_10["5.10 Diagnostics and protocol server"]
    N6 --> N6_1["6.1 Frontend bundling and lock"]
    N6 --> N6_2["6.2 Parity and round-trip jobs"]
    N6 --> N6_3["6.3 Conversion and golden image end to end"]
    N6 --> N6_4["6.4 Cross-repository CI and compatibility matrix"]
    N6 --> N6_5["6.5 Demonstration"]
    N7 --> N7_1["7.1 Test infrastructure"]
    N7 --> N7_2["7.2 Test implementation by area"]
    N7 --> N7_3["7.3 Gate spikes"]
    N7 --> N7_4["7.4 Special test types"]
    N7 --> N7_5["7.5 Behavioral evaluation"]
    N7 --> N7_6["7.6 Test management and reporting"]
    N8 --> N8_1["8.1 User docs/guides"]
    N8 --> N8_2["8.2 Reference documentation"]
    N8 --> N8_3["8.3 Examples and presets documentation"]
    N8 --> N8_4["8.4 Operator guide"]
    N9 --> N9_1["9.1 Build and source distribution"]
    N9 --> N9_2["9.2 License and dependency audit"]
    N9 --> N9_3["9.3 Release gate review"]
    N9 --> N9_4["9.4 Deferred scope register and handover"]
```

### 3.2 Outline (all levels)

| Code | Name | Repo | Milestone | Size | Lead |
| --- | --- | --- | --- | --- | --- |
| 1 | **Program management** | X | M0-M7 | XS (1 req.) | PM |
| 1.1 |  Planning, schedule, and risk management | X | M0-M7 | - | PM |
| 1.2 |  Governance, decision log, and change control | X | M0-M7 | XS (1 req.) | PM |
| 1.3 |  Gate management | X | M0-M5 | - | PM |
| 1.4 |  Environments, accounts, and tooling | X | M0 | - | PM |
| 2 | **Baseline and shared contracts** | X | M0 | S (24 req.) | ARC |
| 2.1 |  Requirements baseline upkeep | X | M0-M7 | XS (1 req.) | ARC |
| 2.2 |  IR contract | X | M0 | XS (1 req.) | ARC |
| 2.3 |  Frontend protocol contract | X | M0 | - | ARC |
| 2.4 |  Conformance scenario corpus | X | M0-M7 | XS (10 req.) | TST |
| 2.5 |  Pack content table | X | M1 | S (11 req.) | ARC |
| 2.6 |  Version and compatibility policy | X | M0 | XS (1 req.) | ARC |
| 3 | **Reference implementation (SS-1, plugness)** | P | M0-M7 | XL (1811 req.) | COR |
| 3.1 |  Workspace and foundations | P | M0 | S (18 req.) | COR |
| 3.2 |  IR and snapshot engine | P | M0 | XL (652 req.) | COR |
| 3.2.1 |   IR types, schema validation, and limits | P | M0 | XL (406 req.) | COR |
| 3.2.2 |   Canonicalization and snapshot | P | M0 | L (87 req.) | COR |
| 3.2.3 |   Semantic, capability, and pinning checks | P | M0 | M (41 req.) | COR |
| 3.2.4 |   Parameter catalog and defaults | P | M0 | L (118 req.) | COR |
| 3.3 |  Frontend client | P | M0 | M (47 req.) | COR |
| 3.4 |  Decision pipeline | P | M2 | M (30 req.) | COR |
| 3.5 |  Persistence layer | P | M2 | M (43 req.) | COR |
| 3.5.1 |   SQLite store and data dictionary | P | M2 | S (19 req.) | COR |
| 3.5.2 |   Backend interfaces and default adapters | P | M2 | S (24 req.) | COR |
| 3.6 |  Components and core services | P | M0-M5 | XL (696 req.) | COR |
| 3.6.1 |   Space and relations | P | M1-M5 | XL (157 req.) | COR |
| 3.6.1.1 |    Agent Domain (DOM) | PYO | M1-M1b | S (15 req.) | COR |
| 3.6.1.2 |    Workcell (WCL) | PYO | M2 | S (15 req.) | COR |
| 3.6.1.3 |    Tool Port (TPT) | PYO | M2 | S (13 req.) | COR |
| 3.6.1.4 |    Agent Handle (HDL) | PYO | M4 | XS (10 req.) | COR |
| 3.6.1.5 |    Dispatch Table (DSP) | PYO | M4 | S (11 req.) | COR |
| 3.6.1.6 |    Web Gate (WEB) | PYO | M5 | XS (9 req.) | COR |
| 3.6.1.7 |    Egress Proxy (EGR) | PYO | M5 | M (40 req.) | COR |
| 3.6.1.8 |    Private Connector (PCN) | PYO | M5 | S (17 req.) | COR |
| 3.6.1.9 |    Agent Link (LNK) | PYO | M4 | XS (10 req.) | COR |
| 3.6.1.10 |    Agent Hub (HUB) | PYO | M4 | S (17 req.) | COR |
| 3.6.2 |   Boundary and authority | P | M2-M5 | L (72 req.) | COR |
| 3.6.2.1 |    Tool Fence (FNC) | PYO | M2 | XS (10 req.) | COR |
| 3.6.2.2 |    Action Policy (POL) | PYO | M2-M6 | S (24 req.) | COR |
| 3.6.2.3 |    Input Shield (ISH) | PYO | M5 | S (15 req.) | COR |
| 3.6.2.4 |    Output Shield (OSH) | PYO | M5 | S (11 req.) | COR |
| 3.6.2.5 |    Credential Broker (CRB) | PYO | M5 | S (12 req.) | COR |
| 3.6.3 |   Request and execution | P | M1-M4 | XL (142 req.) | COR |
| 3.6.3.1 |    Agent Blueprint (BPT) | PYO | M1-M1b | S (16 req.) | COR |
| 3.6.3.2 |    Boot Brief (BRF) | PYO | M1-M1b | S (13 req.) | COR |
| 3.6.3.3 |    Agent Class (CLS) | PYO | M1-M1b | XS (8 req.) | COR |
| 3.6.3.4 |    Agent Instance (INS) | P | M2 | S (25 req.) | COR |
| 3.6.3.5 |    Intent Router (RTR) | PYO | M4 | XS (9 req.) | COR |
| 3.6.3.6 |    Work Dispatcher (DSC) | PYO | M4 | M (37 req.) | COR |
| 3.6.3.7 |    Result Cache (RCH) | PYO | M4 | XS (10 req.) | COR |
| 3.6.3.8 |    Agent Scaler (SCL) | PYO | M4 | S (11 req.) | COR |
| 3.6.3.9 |    Output Check (OCK) | PYO | M2 | S (13 req.) | COR |
| 3.6.4 |   Information and memory | P | M2-M5 | L (99 req.) | COR |
| 3.6.4.1 |    Working Context (WKC) | P | M2 | XS (8 req.) | COR |
| 3.6.4.2 |    Session Volume (SVL) | PYO | M2 | XS (9 req.) | COR |
| 3.6.4.3 |    Shared Workspace (SWS) | PYO | M4 | XS (6 req.) | COR |
| 3.6.4.4 |    Artifact Store (ART) | PYO | M2 | XS (10 req.) | COR |
| 3.6.4.5 |    Task Ledger (LDG) | PYO | M2 | M (55 req.) | COR |
| 3.6.4.6 |    Knowledge Index (KIX) | PYO | M5 | S (11 req.) | COR |
| 3.6.5 |   Observation and intervention | P | M2-M5 | L (101 req.) | COR |
| 3.6.5.1 |    Agent Watch (WCH) | PYO | M5 | S (13 req.) | COR |
| 3.6.5.2 |    Action Trail (TRL) | P | M2 | M (35 req.) | COR |
| 3.6.5.3 |    Agent Control (CTL) | PYO | M4 | S (17 req.) | COR |
| 3.6.5.4 |    Human Attach (ATT) | PYO | M4 | S (18 req.) | COR |
| 3.6.5.5 |    Budget Guard (BUD) | PYO | M4 | S (18 req.) | COR |
| 3.6.6 |   Core services | P | M0-M4 | XL (125 req.) | COR |
| 3.6.6.1 |    Rule Builder (RBL) | PYO | M0-M3 | S (21 req.) | COR |
| 3.6.6.2 |    Reader (RDR) | P | M0-M3 | M (33 req.) | COR |
| 3.6.6.3 |    Live Config (LIV) | PYO | M4 | M (51 req.) | COR |
| 3.6.6.4 |    Run Fingerprint (FPR) | P | M0-M3 | S (20 req.) | COR |
| 3.7 |  Session runtime | P | M2-M4 | L (89 req.) | COR |
| 3.7.1 |   Session start, attach, and end | P | M2 | M (28 req.) | COR |
| 3.7.2 |   Turn loop and steering | P | M2-M4 | S (17 req.) | COR |
| 3.7.3 |   Delegation lifecycle | P | M4 | S (25 req.) | COR |
| 3.7.4 |   Recovery and idempotency | P | M2-M4 | S (19 req.) | COR |
| 3.8 |  Host integration | P | M2-M3 | L (84 req.) | HST |
| 3.8.1 |   Claude hook adapter | P | M2 | - | HST |
| 3.8.2 |   Codex App Server client | P | M2 | - | HST |
| 3.8.3 |   Launcher and unmanaged-session detection | P | M3 | - | HST |
| 3.8.4 |   Plan, apply, drift, and instruction blocks | P | M3 | XS (1 req.) | HST |
| 3.8.5 |   Capability manifests, doctor, and probes | P | M3 | - | HST |
| 3.9 |  Interfaces and extension points | P | M2-M4 | XL (155 req.) | COR |
| 3.9.1 |   Daemon and IPC | P | M4 | M (30 req.) | COR |
| 3.9.2 |   Command-line interface | P | M0-M4 | M (47 req.) | COR |
| 3.9.3 |   MCP server | P | M4 | M (28 req.) | COR |
| 3.9.4 |   Library API and minimal bindings | P | M4 | S (14 req.) | COR |
| 3.9.5 |   Extension runtime and backend tests | P | M4 | S (15 req.) | COR |
| 3.9.6 |   API facade and operation parity | P | M0 | XS (5 req.) | COR |
| 4 | **YAML frontend (SS-2, plugness-iac)** | Y | M1-M7 | XL (223 req.) | FRN |
| 4.1 |  Strict YAML syntax | Y | M1 | S (17 req.) | FRN |
| 4.2 |  Loader | Y | M1 | S (19 req.) | FRN |
| 4.3 |  Envelope and surface schema | Y | M1 | S (22 req.) | FRN |
| 4.4 |  Packs and presets | Y | M1 | M (27 req.) | FRN |
| 4.5 |  Merge engine | Y | M1 | S (20 req.) | FRN |
| 4.6 |  Rules shorthand compiler | Y | M1 | S (18 req.) | FRN |
| 4.7 |  Brief templates | Y | M1 | S (13 req.) | FRN |
| 4.8 |  Tools: init, fmt, migrate, schema, explain | Y | M3 | S (16 req.) | FRN |
| 4.9 |  Diagnostics and origins | Y | M1 | XS (10 req.) | FRN |
| 4.10 |  Golden image support and export | Y | M3 | S (15 req.) | FRN |
| 4.11 |  Protocol server and conformance | Y | M1 | M (27 req.) | FRN |
| 5 | **Ontology frontend (SS-3, plugness-onto)** | O | M1b-M7 | XL (221 req.) | FRN |
| 5.1 |  Vocabulary | O | M1b | S (16 req.) | FRN |
| 5.2 |  Shapes | O | M1b | S (12 req.) | FRN |
| 5.3 |  Input syntax and imports | O | M1b | M (27 req.) | FRN |
| 5.4 |  Inference | O | M6 | S (16 req.) | FRN |
| 5.5 |  Ordering and grounding | O | M6 | S (22 req.) | FRN |
| 5.6 |  Projection to IR | O | M1b | S (16 req.) | FRN |
| 5.7 |  Invariants and queries | O | M6 | S (18 req.) | FRN |
| 5.8 |  Profiles and presets | O | M1b | S (11 req.) | FRN |
| 5.9 |  Determinism, export, and parity | O | M3 | M (29 req.) | FRN |
| 5.10 |  Diagnostics and protocol server | O | M1b | M (39 req.) | FRN |
| 6 | **Cross-repository integration** | PYO | M3-M7 | S (23 req.) | ARC |
| 6.1 |  Frontend bundling and lock | PYO | M3 | - | COR |
| 6.2 |  Parity and round-trip jobs | PYO | M3-M7 | S (15 req.) | TST |
| 6.3 |  Conversion and golden image end to end | PYO | M3 | XS (8 req.) | COR |
| 6.4 |  Cross-repository CI and compatibility matrix | PYO | M3-M7 | - | TST |
| 6.5 |  Demonstration | PYO | M7 | - | ARC |
| 7 | **Verification and validation** | X | M0-M7 | XL (197 req.) | TST |
| 7.1 |  Test infrastructure | X | M0-M2 | L (70 req.) | TST |
| 7.1.1 |   Fake hosts | X | M2 | M (26 req.) | TST |
| 7.1.2 |   Fake frontend and fixtures | X | M0 | - | TST |
| 7.1.3 |   Conformance vectors and runners | X | M0 | S (23 req.) | TST |
| 7.1.4 |   CI pipelines and environments | X | M0 | S (21 req.) | TST |
| 7.2 |  Test implementation by area | X | M1-M7 | XL (1968 cases) | TST |
| 7.2.1 |   Tests: area CFG | X | M0-M3 | L (166 cases) | TST |
| 7.2.2 |   Tests: area SCH | X | M1-M3 | M (113 cases) | TST |
| 7.2.3 |   Tests: area PRM | X | M1-M5 | S (95 cases) | TST |
| 7.2.4 |   Tests: area YML | X | M1-M3 | L (199 cases) | TST |
| 7.2.5 |   Tests: area ONT | X | M1b-M6 | XL (230 cases) | TST |
| 7.2.6 |   Tests: area INT | X | M2-M4 | XL (230 cases) | TST |
| 7.2.7 |   Tests: area BND | X | M2-M5 | M (102 cases) | TST |
| 7.2.8 |   Tests: area SPC | X | M2-M5 | M (104 cases) | TST |
| 7.2.9 |   Tests: area EXE | X | M2-M4 | M (109 cases) | TST |
| 7.2.10 |   Tests: area INF | X | M2-M4 | XL (215 cases) | TST |
| 7.2.11 |   Tests: area OBS | X | M2-M5 | M (109 cases) | TST |
| 7.2.12 |   Tests: area HST | X | M2-M3 | M (103 cases) | TST |
| 7.2.13 |   Tests: area NFR | X | M2-M7 | S (81 cases) | TST |
| 7.2.14 |   Tests: area PHI | X | M7 | M (112 cases) | TST |
| 7.3 |  Gate spikes | X | M0-M5 | S (22 req.) | HST |
| 7.3.1 |   Claude Code spikes (G0-01 to G0-04, G0-09) | X | M0-M2 | - | HST |
| 7.3.2 |   Codex spikes (G0-05 to G0-07) | X | M0-M2 | - | HST |
| 7.3.3 |   Measurement spikes (G0-08, G0-13) | X | M2-M3 | - | HST |
| 7.3.4 |   Platform and build spikes (G0-10, G0-12, G0-18, G0-19) | X | M0-M2 | - | HST |
| 7.3.5 |   Frontend library spikes (G0-14 to G0-17) | X | M0-M1b | - | HST |
| 7.3.6 |   MCP gateway spike (G0-11) | X | M4-M5 | - | HST |
| 7.4 |  Special test types | X | M2-M7 | L (87 req.) | TST |
| 7.4.1 |   Fault injection | X | M2-M5 | M (49 req.) | TST |
| 7.4.2 |   Fuzzing | X | M1-M6 | XS (10 req.) | TST |
| 7.4.3 |   Performance measurement | X | M2-M7 | S (20 req.) | TST |
| 7.4.4 |   Probe truthfulness tests | X | M3 | XS (8 req.) | TST |
| 7.5 |  Behavioral evaluation | X | M7 | XS (8 req.) | TST |
| 7.6 |  Test management and reporting | X | M0-M7 | XS (5 req.) | TST |
| 8 | **Documentation** | X | M3-M7 | XS (5 req.) | DOC |
| 8.1 |  User docs/guides | X | M3 | XS (4 req.) | DOC |
| 8.2 |  Reference documentation | X | M3-M7 | - | DOC |
| 8.3 |  Examples and presets documentation | X | M3-M7 | - | DOC |
| 8.4 |  Operator guide | X | M5-M7 | - | DOC |
| 9 | **Release readiness** | X | M7 | XS (5 req.) | PM |
| 9.1 |  Build and source distribution | X | M7 | XS (1 req.) | COR |
| 9.2 |  License and dependency audit | X | M7 | XS (4 req.) | SEC |
| 9.3 |  Release gate review | X | M7 | - | PM |
| 9.4 |  Deferred scope register and handover | X | M7 | - | PM |

Repo: P `plugness`, Y `plugness-iac`, O `plugness-onto`, PYO all three, X process or cross-cutting.

## 4 WBS Dictionary

Each table row is one WBS element. Summary elements have no own work; their entry states what their children add up to. The component work packages (3.6.x.y) are in Section 5 and are not repeated here.

### 4.1 Program management

Scope: Planning, governance, gate management, and the working environment for the three repositories. Acceptance of the whole: The plan is baselined; every work package has an owner role; status reports exist for each milestone.

| Code | Name and scope | Deliverables | Acceptance criteria | Requirements claimed | Predecessors | Lead / support | Milestone, repo, size |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 1.1 | **Planning, schedule, and risk management**. Resource-loaded schedule from M0 to M7, risk register (host gates, staffing, library fitness), status reporting. | Project plan; schedule; risk register; status reports per milestone. | The plan names a lead role and a milestone for every work package of this WBS; risks cover every gate of the verification annex. | - | - | PM / ARC | M0-M7, X, - |
| 1.2 | **Governance, decision log, and change control**. Maintains the decision log (design baseline ADRs), the Change Request procedure, and the owner review of the decisions that were taken by delegation. | Decision log; CR procedure; owner review record of ADR-018 onward and of the accepted PROPOSED items; register of cross-annex issues. | Each decision taken by delegation has an owner review record (kept or reversed); every CR is closed. | `NFR-DC-04` (1) | - | PM / ARC | M0-M7, X, XS (1 req.) |
| 1.3 | **Gate management**. Schedules the host and library gates (G0-01 to G0-19), keeps the result register, raises a Change Request when all closure plans of a gate fail. | Gate schedule bound to milestones; gate results register; CRs. | Each gate has a recorded result or a CR before the milestone that depends on it starts. | - | 1.1 | PM / HST | M0-M5, X, - |
| 1.4 | **Environments, accounts, and tooling**. Creates the three repositories, the license files, CI runners for Windows x64 and Linux x64, the access to real hosts (credentials), and the measurement rig. | Three repositories with license files; CI runners; host accounts; measurement rig description. | Repositories build on both platforms; license is MIT OR Apache-2.0; ENV-1 to ENV-5 are available. | - | - | PM / TST | M0, X, - |

### 4.2 Baseline and shared contracts

Scope: The artifacts that bind the three repositories: the requirements baseline and the contracts (IR, frontend protocol, scenarios, packs, versions). Acceptance of the whole: All contracts are versioned and published to the other repositories.

| Code | Name and scope | Deliverables | Acceptance criteria | Requirements claimed | Predecessors | Lead / support | Milestone, repo, size |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 2.1 | **Requirements baseline upkeep**. Maintains the SRS set, the Glossary, the Philosophy, and the traceability from requirements to work packages and tests. | Updated SRS set; traceability tables. | Every change to a requirement is reflected in the traceability tables of this WBS and of the test documents. | `NFR-OTH-02` (1) | - | ARC / DOC | M0-M7, X, XS (1 req.) |
| 2.2 | **IR contract**. Freezes the IR specification (version v1alpha1), its canonicalization and snapshot rules, and the proposal procedure for later changes. | IR specification version; RFC procedure; irVersion policy. | The IR specification is reviewed; the frontends and the core build against the same version. | `NFR-DC-06` (1) | 2.1 | ARC / COR | M0, X, XS (1 req.) |
| 2.3 | **Frontend protocol contract**. Freezes the frontend protocol (methods, parameters, error codes, versions, capability flags). | Protocol specification version; protocol schema. | Both frontends and the core client implement the same protocol version. | - | 2.2 | ARC / FRN | M0, X, - |
| 2.4 | **Conformance scenario corpus**. Defines the scenarios (meaning independent of notation) with expected IR and expected diagnostics; publishes the corpus as a versioned release asset to the frontends. | Scenario catalog with expected IR files; corpus release asset. | Each scenario has an intent, an expected IR or diagnostics file, and a version; the corpus grows with each milestone. | `VT-SCN` (10) | 2.2 | TST / ARC | M0-M7, X, XS (10 req.) |
| 2.5 | **Pack content table**. Owns the neutral IR-level table of the six packs; a pack change starts here. | Pack table (RS-PACK) with reconciled differences. | The YAML packs and the ontology profiles are equal to this table; the safety packs have denial scenarios. | `RS-PACK` (11) | 2.2 | ARC / SEC | M1, X, S (11 req.) |
| 2.6 | **Version and compatibility policy**. Defines the version axes, the release order (core, then frontends, then core with frontend lock), and the compatibility matrix content. | Compatibility matrix definition; release-order procedure. | The nightly cross-repository job can read the matrix and the release order is documented. | `NFR-DC-07` (1) | 2.2, 2.3 | ARC / PM | M0, X, XS (1 req.) |

### 4.3 Reference implementation (SS-1, plugness)

Scope: The Rust workspace that implements the IR engine, the decision core, the 35 components, the 4 core services, the runtime, the host integration, and the interfaces. Acceptance of the whole: Every component and core service passes its end-to-end test with both configuration frontends (Annex F, ET and SC).

| Code | Name and scope | Deliverables | Acceptance criteria | Requirements claimed | Predecessors | Lead / support | Milestone, repo, size |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 3.1 | **Workspace and foundations**. Workspace layout and dependency rules (pure crates versus I/O crates), common types and identifiers, canonical JSON and hashing, diagnostics format, error-code registry, cross-platform file and process helpers. | Workspace; foundation modules with unit tests; dependency rule check in CI. | Pure modules have no I/O dependency; hash vectors give equal results on both platforms. | `NFR-DC-01` (1), `NFR-DC-02` (1), `NFR-DC-03` (1), `NFR-DC-05` (1), `NFR-PORT` (4), `CON-` (10) | 1.4, 2.2 | COR / ARC | M0, P, S (18 req.) |
| 3.2 | **IR and snapshot engine** (summary). IR types and validation, canonicalization, snapshot store, semantic, capability, and pinning checks, parameter catalog and defaults. Children split the work by concern. | IR crate, generated JSON Schemas, snapshot files, check catalog, diagnostics. | The IR conformance vectors pass; the Rule Builder stages 6 to 8 give the specified codes. | - | 3.1 | COR / ARC | M0, P, XL (652 req.) |
| 3.2.1 | **IR types, schema validation, and limits**. Types and JSON Schemas of the 14 resource kinds and Extension (field tables of Annex B), unknown-key rejection, limits check, schema generation with a drift check in CI. | Resource types; generated schemas; limits checker. | Every field row of Annex B is accepted, defaulted, or rejected as specified (area SCH). | `FR-IR` (16), `RS-ENV` (15), `RS-PROJECT` (54), `RS-BLUEPRINT` (42), `RS-POLICY` (30), `RS-SHIELD` (24), `RS-BRIEF` (13), `RS-CHECK` (16), `RS-CONNECTOR` (53), `RS-EGRESS` (11), `RS-ROUTES` (25), `RS-BUDGET` (19), `RS-OPERATIONS` (22), `RS-KNOWLEDGE` (18), `RS-CACHE` (8), `RS-WATCH` (16), `RS-EXTENSION` (13), `RS-LIVE` (11) | 3.1 | COR / ARC | M0, P, XL (406 req.) |
| 3.2.2 | **Canonicalization and snapshot**. Value types, canonical JSON, snapshot ID, origin sidecar, atomic swap of the active snapshot, diagnostics object. | Canonicalizer; snapshot writer and reader; origin sidecar. | Equal meaning gives equal snapshot IDs on both platforms; a partial snapshot is never visible. | `IR-` (63), `RS-TYPE` (24) | 3.2.1 | COR / ARC | M0, P, L (87 req.) |
| 3.2.3 | **Semantic, capability, and pinning checks**. Checks CHK-6001 and following, capability check against host manifests, pinning stage, error catalog and explain texts. | Check implementations; error catalog; explain data. | Each check has a positive and a negative test; all error codes of the catalog are emitted somewhere. | `CHK-` (41) | 3.2.2 | COR / SEC | M0, P, M (41 req.) |
| 3.2.4 | **Parameter catalog and defaults**. Loads and applies the defaults, limits, and ranges of the parameter catalog; makes provisional defaults configurable. | Parameter registry; default application; range checks. | Every parameter shows its default and boundaries as specified (area PRM). | `RS-PARAM` (118) | 3.2.1 | COR / ARC | M0, P, L (118 req.) |
| 3.3 | **Frontend client**. Frontend discovery, process launch with environment allow-list and limits, protocol client, hash lock verification, reproducibility check, stale-source detection for hooks. | Frontend client; fake frontend for tests; lock verification. | The fake frontend and both real frontends are driven through every protocol method; hash mismatch and timeout are rejected. | `FR-FEP` (12), `IF-FEP` (35) | 2.3, 3.2 | COR / FRN | M0, P, M (47 req.) |
| 3.4 | **Decision pipeline**. The pure decision function with stages 0 to 7, strictness combination, Shield-flag escalation, extension answer handling, decision record, record-before-execute, error matrix. | Decision module; conformance vectors; decision record writer. | The decision vectors pass in all modes; any error or timeout ends in deny (area BND). | `FR-DEC` (8), `RT-DEC` (22) | 3.2, 3.5.1 | COR / SEC | M2, P, M (30 req.) |
| 3.5 | **Persistence layer** (summary). SQLite store with required Domain argument, migrations, and default backend adapters. | Store module; backend interfaces; default adapters. | Storage APIs cannot be called without a Domain; adapters pass the backend suites. | - | 3.1 | COR / ARC | M2, P, M (43 req.) |
| 3.5.1 | **SQLite store and data dictionary**. Tables and files of the data dictionary, WAL mode, transactions, record schema versions, migrations, retention and deletion that keeps the Trail chain verifiable. | Store crate; schema migrations; retention tool. | All tables exist with the specified columns; retention deletes without breaking verification. | `RT-DAT` (15), `NFR-DATA` (4) | 3.1 | COR / ARC | M2, P, S (19 req.) |
| 3.5.2 | **Backend interfaces and default adapters**. The twelve backend interfaces and their default local implementations. | Interface definitions; default adapters. | Each default adapter passes its conformance tests. | `IF-BKD` (24) | 3.5.1 | COR / TST | M2, P, S (24 req.) |
| 3.6 | **Components and core services** (summary). The 35 components and 4 core services in five component groups and one service group. The configuration surface of each component is delivered by the frontends (WBS 4 and 5) and verified for equal meaning in WBS 6.2. | One implementation per component and service. | See the acceptance rule of Section 5. | - | 3.2, 3.4, 3.5 | COR / ARC | M0-M5, P, XL (696 req.) |
| 3.6.1 | **Space and relations** (summary). Domain, workcell, tool port, handle, delegation table, web gate, egress proxy, private connector, link, hub. | Ten component implementations. | Component work packages complete. | - | 3.4 | COR / ARC | M1-M5, P, XL (157 req.) |
| 3.6.2 | **Boundary and authority** (summary). Tool fence, action policy, input shield, output shield, credential broker. | Five component implementations. | Component work packages complete. | - | 3.4 | COR / SEC | M2-M5, P, L (72 req.) |
| 3.6.3 | **Request and execution** (summary). Blueprint, brief, class, instance, router, dispatcher, cache, scaler, output check. | Nine component implementations. | Component work packages complete. | - | 3.5 | COR / ARC | M1-M4, P, XL (142 req.) |
| 3.6.4 | **Information and memory** (summary). Working context, session volume, shared workspace, artifact store, task ledger, knowledge index. | Six component implementations. | Component work packages complete. | - | 3.5 | COR / ARC | M2-M5, P, L (99 req.) |
| 3.6.5 | **Observation and intervention** (summary). Watch, trail, control, human attach, budget guard. | Five component implementations. | Component work packages complete. | - | 3.5 | COR / ARC | M2-M5, P, L (101 req.) |
| 3.6.6 | **Core services** (summary). Rule builder (core part), reader, live config, run fingerprint. | Four service implementations. | Service work packages complete. | - | 3.2 | COR / ARC | M0-M4, P, XL (125 req.) |
| 3.7 | **Session runtime** (summary). Session lifecycle, turn loop, delegation lifecycle, recovery and idempotency. | Runtime module. | Children complete. | - | 3.4, 3.5, 3.6.4 | COR / HST | M2-M4, P, L (89 req.) |
| 3.7.1 | **Session start, attach, and end**. The fifteen start steps with failure handling and cleanup in reverse order, headless attach variant, end sequence, Workcell kept until the task is terminal. | Start and end orchestration. | Each start step has success and failure cases (area EXE). | `FR-SES` (4), `RT-SES` (24) | 3.4, 3.6.4 | COR / HST | M2, P, M (28 req.) |
| 3.7.2 | **Turn loop and steering**. Turn loop steps, progress gate, max-turn counting, steering, pause and resume, class change. | Turn loop. | The loop applies Live changes at the specified points P1 and P2. | `RT-TRN` (17) | 3.7.1 | COR / ARC | M2-M4, P, S (17 req.) |
| 3.7.3 | **Delegation lifecycle**. Delegate, collect, accept, request changes, cancel; stale-result handling; cancel versus termination confirmation. | Delegation operations behind the MCP tools and CLI. | Stale results are never merged; cancel is confirmed only after termination (area EXE). | `FR-DLG` (5), `RT-DLG` (20) | 3.7.1, 3.6.6 | COR / ARC | M4, P, S (25 req.) |
| 3.7.4 | **Recovery and idempotency**. Recovery matrix for host crash, lease expiry, daemon restart, locks, corrupt files, lost write responses; coordinator ownership; reconcile. | Recovery logic. | Each failure of the recovery matrix ends in the specified state (area INF, fault injection). | `RT-REC` (15), `NFR-REL` (4) | 3.7.1, 3.6.4 | COR / TST | M2-M4, P, S (19 req.) |
| 3.8 | **Host integration** (summary). Claude hook adapter, Codex App Server client, launcher, generated host files, capability manifests, doctor and probes, unmanaged-session detection, and the mechanisms of the closure plans. | Host drivers; launcher; manifests; doctor. | Children complete; the host gates have passed or have a CR. | `FR-HST` (12), `IF-HOST` (55), `EI-10` (1), `EI-11` (1), `EI-12` (1), `NFR-AVL` (3), `NFR-SEC` (10) | 3.7.1, 1.3 | HST / COR | M2-M3, P, L (84 req.) |
| 3.8.1 | **Claude hook adapter**. The hook command contract, event mapping, fail-closed behavior, daemon or direct call, stale-snapshot denial. | Hook binary; event handlers. | The fake Claude caller drives every event; timeouts and errors deny (area HST). | - | 3.7.1, 3.4 | HST / COR | M2, P, - |
| 3.8.2 | **Codex App Server client**. Protocol client; answers to approval requests through the decision pipeline; recording after execution; input check before turns; turn interrupt. | App Server client. | The fake Codex server drives every message; closure plan B (MCP-only) is available. | - | 3.7.1, 3.4 | HST / COR | M2, P, - |
| 3.8.3 | **Launcher and unmanaged-session detection**. The generated launcher shim; sessions started through it get the same guarantees; detection of sessions without an attach record. | Launcher; detection in doctor and Trail audit. | FR-HST-11 and FR-HST-12 cases pass. | - | 3.8.1, 3.8.2 | HST / SEC | M3, P, - |
| 3.8.4 | **Plan, apply, drift, and instruction blocks**. Plan output, apply with backup and managed markers, idempotence, drift check, static instruction block generation. | plan, apply, drift commands. | Apply is idempotent; nothing is written outside the project. | `FR-OPS-08` (1) | 3.2.3, 3.8.1 | HST / COR | M3, P, XS (1 req.) |
| 3.8.5 | **Capability manifests, doctor, and probes**. Versioned host manifests, declared versus measured level, probe design per control, failing-control gate. | Manifests; doctor and probe. | A Blueprint that requires a failing control does not run. | - | 3.8.1, 3.8.2, 7.3.3 | HST / SEC | M3, P, - |
| 3.9 | **Interfaces and extension points** (summary). Daemon and IPC, CLI, MCP server, library API and bindings, extension runtime, API facade. | Daemon; CLI; MCP server; bindings. | Children complete; identical results over all modes. | `EI-1` (9), `EI-2` (6), `EI-3` (1), `EI-4` (1), `EI-5` (1), `EI-6` (1), `EI-13` (1), `EI-14` (1), `EI-15` (1), `EI-16` (1), `EI-17` (1), `EI-2` (6) | 3.7.1 | COR / HST | M2-M4, P, XL (155 req.) |
| 3.9.1 | **Daemon and IPC**. Local socket or named pipe, framing, handshake, roles, operator token, agent token, methods, events. | Daemon. | Every method of the common operation list is served; role checks hold. | `IF-IPC` (27), `EI-20` (1), `EI-21` (1), `EI-24` (1) | 3.7.1, 3.5.1 | COR / SEC | M4, P, M (30 req.) |
| 3.9.2 | **Command-line interface**. All commands with options, JSON output, exit codes. | plugness executable. | Each command matches its specification; exit codes are distinct by class. | `IF-CLI` (47) | 3.9.6 | COR / DOC | M0-M4, P, M (47 req.) |
| 3.9.3 | **MCP server**. The eleven agent-facing tools with schemas, exposure rule, caller context. | MCP server. | Only agent-facing tools are exposed; schemas are enforced. | `IF-MCP` (28) | 3.9.6, 3.7.3 | COR / HST | M4, P, M (28 req.) |
| 3.9.4 | **Library API and minimal bindings**. TypeScript and Python wrappers over the API facade; no decision logic in bindings. | Node and Python bindings (minimal). | Library results equal CLI results for the same input. | `IF-LIB` (14) | 3.9.6 | COR / TST | M4, P, S (14 req.) |
| 3.9.5 | **Extension runtime and backend tests**. Extension loading with hash pinning, call contract, timeouts, stricter-only combination; the backend test command. | Extension runtime; backend test command. | An extension can only tighten a decision; adapters failing the suite are not loaded. | `IF-EXT` (13), `FR-OPS-06` (1), `FR-OPS-07` (1) | 3.4, 3.5.2 | COR / SEC | M4, P, S (15 req.) |
| 3.9.6 | **API facade and operation parity**. The single API facade with the common operation list; identical output over all modes. | API facade; operation list. | Conformance vectors give equal results over library, CLI, hook, and daemon. | `FR-OPS-01` (1), `FR-OPS-02` (1), `FR-OPS-03` (1), `FR-OPS-04` (1), `FR-OPS-05` (1) | 3.2, 3.3 | COR / ARC | M0, P, XS (5 req.) |

### 4.4 YAML frontend (SS-2, plugness-iac)

Scope: The strict YAML loader, packs, merge, shorthand compiler, tools, diagnostics, golden image export, and the protocol server. Acceptance of the whole: The scenarios compile to the expected IR (area YML).

| Code | Name and scope | Deliverables | Acceptance criteria | Requirements claimed | Predecessors | Lead / support | Milestone, repo, size |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 4.1 | **Strict YAML syntax**. A YAML-subset parser with positions; rejects aliases, tags, merge keys, duplicate keys; size, depth, node limits. | Parser; fuzz corpus. | Every YF requirement of this area is verified (area YML); scenarios compile to the expected IR. | `YF-SYN` (17) | 3.3 | FRN / TST | M1, Y, S (17 req.) |
| 4.2 | **Loader**. Entry discovery, kind folders, includes, path containment, cycles, multi-document files. | Loader. | Every YF requirement of this area is verified (area YML); scenarios compile to the expected IR. | `YF-LDR` (19) | 4.1 | FRN / TST | M1, Y, S (19 req.) |
| 4.3 | **Envelope and surface schema**. Envelope validation, surface keywords, did-you-mean hints. | Surface schema; hint engine. | Every YF requirement of this area is verified (area YML); scenarios compile to the expected IR. | `YF-ENV` (22) | 4.2, 3.2.1 | FRN / TST | M1, Y, S (22 req.) |
| 4.4 | **Packs and presets**. The six packs equal to the Annex B pack table, lock file support, show and eject, init presets. | Packs; presets. | Every YF requirement of this area is verified (area YML); scenarios compile to the expected IR. | `YF-PCK` (27) | 4.3, 2.5 | FRN / TST | M1, Y, M (27 req.) |
| 4.5 | **Merge engine**. Five-layer merge, append and prepend, limits interaction, origin recording. | Merge engine. | Every YF requirement of this area is verified (area YML); scenarios compile to the expected IR. | `YF-MRG` (20) | 4.3 | FRN / TST | M1, Y, S (20 req.) |
| 4.6 | **Rules shorthand compiler**. Compiles the rules shorthand into Blueprint, Policy, Check resources. | Compiler. | Every YF requirement of this area is verified (area YML); scenarios compile to the expected IR. | `YF-RUL` (18) | 4.5 | FRN / TST | M1, Y, S (18 req.) |
| 4.7 | **Brief templates**. Logic-less template engine, values files, required-field check. | Template engine. | Every YF requirement of this area is verified (area YML); scenarios compile to the expected IR. | `YF-BRF` (13) | 4.3 | FRN / TST | M1, Y, S (13 req.) |
| 4.8 | **Tools: init, fmt, migrate, schema, explain**. Developer tools of the frontend. | Tools. | Every YF requirement of this area is verified (area YML); scenarios compile to the expected IR. | `YF-TLS` (16) | 4.4, 4.5 | FRN / TST | M3, Y, S (16 req.) |
| 4.9 | **Diagnostics and origins**. Positioned diagnostics and the origin object. | Diagnostics. | Every YF requirement of this area is verified (area YML); scenarios compile to the expected IR. | `YF-DGN` (10) | 4.2 | FRN / TST | M1, Y, XS (10 req.) |
| 4.10 | **Golden image support and export**. Frontend part of freeze; export of IR to expanded YAML; recompilation identity. | Export. | Every YF requirement of this area is verified (area YML); scenarios compile to the expected IR. | `YF-GLD` (5), `YF-CNV` (10) | 4.5, 3.3 | FRN / TST | M3, Y, S (15 req.) |
| 4.11 | **Protocol server and conformance**. The frontend protocol server; determinism check; corpus and fuzz obligations. | Protocol server; tests. | Every YF requirement of this area is verified (area YML); scenarios compile to the expected IR. | `YF-FEP` (14), `YF-TST` (13) | 4.1, 2.3 | FRN / TST | M1, Y, M (27 req.) |

### 4.5 Ontology frontend (SS-3, plugness-onto)

Scope: The Turtle reader, vocabulary, shapes, fixed inference, ordering, grounding, projection, invariants, queries, profiles, export, and the protocol server. Acceptance of the whole: The scenarios compile to the expected IR; parity and round trip hold (area ONT).

| Code | Name and scope | Deliverables | Acceptance criteria | Requirements claimed | Predecessors | Lead / support | Milestone, repo, size |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 5.1 | **Vocabulary**. The plg: vocabulary with a term for every Annex B field. | Vocabulary modules. | Every OF requirement of this area is verified (area ONT). | `OF-VOC` (16) | 2.2 | FRN / TST | M1b, O, S (16 req.) |
| 5.2 | **Shapes**. Structural SHACL shapes per class and their error codes. | Shapes. | Every OF requirement of this area is verified (area ONT). | `OF-SHP` (12) | 5.1 | FRN / TST | M1b, O, S (12 req.) |
| 5.3 | **Input syntax and imports**. Turtle reader, limits, local catalog, remote-import rejection, IRI and blank-node rules. | Reader; catalog. | Every OF requirement of this area is verified (area ONT). | `OF-SYN` (13), `OF-IMP` (14) | 3.3 | FRN / TST | M1b, O, M (27 req.) |
| 5.4 | **Inference**. The fixed inference rules, termination, unsupported-construct handling, derivation traces. | Inference engine. | Every OF requirement of this area is verified (area ONT). | `OF-INF` (16) | 5.2 | FRN / TST | M6, O, S (16 req.) |
| 5.5 | **Ordering and grounding**. Deterministic policy order, class-level rule grounding. | Ordering; grounding. | Every OF requirement of this area is verified (area ONT). | `OF-ORD` (10), `OF-GRD` (12) | 5.4 | FRN / TST | M6, O, S (22 req.) |
| 5.6 | **Projection to IR**. Projects the graph to the 14 resource kinds. | Projector. | Every OF requirement of this area is verified (area ONT). | `OF-PRJ` (16) | 5.2, 3.2.1 | FRN / TST | M1b, O, S (16 req.) |
| 5.7 | **Invariants and queries**. User invariants as SHACL, the shipped invariants, read-only SPARQL queries. | Invariant library; query tool. | Every OF requirement of this area is verified (area ONT). | `OF-INV` (7), `OF-QRY` (11) | 5.6 | FRN / TST | M6, O, S (18 req.) |
| 5.8 | **Profiles and presets**. The six profiles equal to the pack table, init presets. | Profiles. | Every OF requirement of this area is verified (area ONT). | `OF-PRF` (11) | 5.6, 2.5 | FRN / TST | M1b, O, S (11 req.) |
| 5.9 | **Determinism, export, and parity**. Canonical output order, export to Turtle, parity obligations. | Export; parity hooks. | Every OF requirement of this area is verified (area ONT). | `OF-DET` (8), `OF-CNV` (12), `OF-PAR` (9) | 5.6 | FRN / TST | M3, O, M (29 req.) |
| 5.10 | **Diagnostics and protocol server**. Diagnostics with subject IRIs, the protocol server, test obligations. | Protocol server; diagnostics. | Every OF requirement of this area is verified (area ONT). | `OF-DGN` (9), `OF-FEP` (14), `OF-TST` (16) | 5.3, 2.3 | FRN / TST | M1b, O, M (39 req.) |

### 4.6 Cross-repository integration

Scope: Everything that works only when the three repositories are together. Acceptance of the whole: Children complete.

| Code | Name and scope | Deliverables | Acceptance criteria | Requirements claimed | Predecessors | Lead / support | Milestone, repo, size |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 6.1 | **Frontend bundling and lock**. Builds the frontend lock, bundles both frontends into the demonstration build, verifies hashes, and follows the release order. | Frontend lock; demonstration build. | A clean checkout builds the demonstration build with both frontends. | - | 3.3, 4.11, 5.10 | COR / FRN | M3, PYO, - |
| 6.2 | **Parity and round-trip jobs**. CI jobs that compile every scenario with both frontends and compare with the expected IR; round trip in both directions. | Parity and round-trip CI jobs. | Every scenario gives equal IR; each round trip returns an equal IR. | `VT-PAR` (13), `FR-CNV-04` (1), `FR-CNV-05` (1) | 2.4, 4.11, 5.10 | TST / FRN | M3-M7, PYO, S (15 req.) |
| 6.3 | **Conversion and golden image end to end**. freeze, golden run, golden verify, diff, convert through the core with either frontend. | Golden image operations; convert command. | A frozen image runs without sources; a converted project recompiles to the same snapshot ID. | `FR-GLD` (5), `FR-CNV-01` (1), `FR-CNV-02` (1), `FR-CNV-03` (1) | 4.10, 5.9, 3.9.2 | COR / FRN | M3, PYO, XS (8 req.) |
| 6.4 | **Cross-repository CI and compatibility matrix**. The nightly job over the latest and pinned combinations; local development linking. | Nightly job; matrix file; dev-link tool. | The matrix is current and unsupported combinations are reported by doctor. | - | 2.6, 6.1 | TST / PM | M3-M7, PYO, - |
| 6.5 | **Demonstration**. The document-review story in both notations: declare, compile, plan, measure, run, check, accept, reconstruct. | Demonstration script and recorded result. | The story runs end to end with the fake hosts and, where gates have passed, with real hosts. | - | 6.2, 6.3, 3.8 | ARC / DOC | M7, PYO, - |

### 4.7 Verification and validation

Scope: Test infrastructure, test implementation for 14 areas, gate spikes, special test types, evaluation, and test management. Acceptance of the whole: The release gate of Section 9 holds.

| Code | Name and scope | Deliverables | Acceptance criteria | Requirements claimed | Predecessors | Lead / support | Milestone, repo, size |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 7.1 | **Test infrastructure** (summary). Fake hosts, fake frontend, fixtures, conformance runners, CI pipelines, environments. | Test harness. | Children complete. | - | 1.4 | TST / COR | M0-M2, X, L (70 req.) |
| 7.1.1 | **Fake hosts**. Fake Claude hook caller and fake Codex App Server with transcript-fidelity checks. | Two fake hosts. | Hosts implement the protocol subsets of the verification annex. | `VT-ENV` (26) | 1.4 | TST / HST | M2, X, M (26 req.) |
| 7.1.2 | **Fake frontend and fixtures**. Fake frontend and the project fixtures used by scenarios and cases. | Fake frontend; fixture projects. | Fixtures load in ENV-1 and ENV-2. | - | 2.3 | TST / FRN | M0, X, - |
| 7.1.3 | **Conformance vectors and runners**. Vector formats and runners for Rust, Node, Python, CLI, daemon. | Vector sets; runners. | The same vectors pass in all runners. | `VT-CNF` (23) | 3.1 | TST / COR | M0, X, S (23 req.) |
| 7.1.4 | **CI pipelines and environments**. Pipelines on Windows x64 and Linux x64, nightly real-host jobs, the performance rig. | CI definitions. | P1 tests run on every change; nightly jobs run. | `VT-CI` (9), `VT-STR` (12) | 1.4 | TST / PM | M0, X, S (21 req.) |
| 7.2 | **Test implementation by area** (summary). Automates the test cases of the test documents, one work package per area. | Automated suites. | All cases of the area are automated or marked manual or real-host in the case document. | `NFR-MNT` (5) | 7.1 | TST / COR | M1-M7, X, XL (1968 cases) |
| 7.2.1 | **Tests: area CFG**. Implements the scenarios and cases of area CFG (see the test documents). | Suite for area CFG. | Every case of area CFG is implemented; P1 cases pass. | - | 7.1 | TST / COR | M0-M3, X, L (166 cases) |
| 7.2.2 | **Tests: area SCH**. Implements the scenarios and cases of area SCH (see the test documents). | Suite for area SCH. | Every case of area SCH is implemented; P1 cases pass. | - | 7.1 | TST / COR | M1-M3, X, M (113 cases) |
| 7.2.3 | **Tests: area PRM**. Implements the scenarios and cases of area PRM (see the test documents). | Suite for area PRM. | Every case of area PRM is implemented; P1 cases pass. | - | 7.1 | TST / COR | M1-M5, X, S (95 cases) |
| 7.2.4 | **Tests: area YML**. Implements the scenarios and cases of area YML (see the test documents). | Suite for area YML. | Every case of area YML is implemented; P1 cases pass. | - | 7.1 | TST / COR | M1-M3, X, L (199 cases) |
| 7.2.5 | **Tests: area ONT**. Implements the scenarios and cases of area ONT (see the test documents). | Suite for area ONT. | Every case of area ONT is implemented; P1 cases pass. | - | 7.1 | TST / COR | M1b-M6, X, XL (230 cases) |
| 7.2.6 | **Tests: area INT**. Implements the scenarios and cases of area INT (see the test documents). | Suite for area INT. | Every case of area INT is implemented; P1 cases pass. | - | 7.1 | TST / COR | M2-M4, X, XL (230 cases) |
| 7.2.7 | **Tests: area BND**. Implements the scenarios and cases of area BND (see the test documents). | Suite for area BND. | Every case of area BND is implemented; P1 cases pass. | - | 7.1 | TST / COR | M2-M5, X, M (102 cases) |
| 7.2.8 | **Tests: area SPC**. Implements the scenarios and cases of area SPC (see the test documents). | Suite for area SPC. | Every case of area SPC is implemented; P1 cases pass. | - | 7.1 | TST / COR | M2-M5, X, M (104 cases) |
| 7.2.9 | **Tests: area EXE**. Implements the scenarios and cases of area EXE (see the test documents). | Suite for area EXE. | Every case of area EXE is implemented; P1 cases pass. | - | 7.1 | TST / COR | M2-M4, X, M (109 cases) |
| 7.2.10 | **Tests: area INF**. Implements the scenarios and cases of area INF (see the test documents). | Suite for area INF. | Every case of area INF is implemented; P1 cases pass. | - | 7.1 | TST / COR | M2-M4, X, XL (215 cases) |
| 7.2.11 | **Tests: area OBS**. Implements the scenarios and cases of area OBS (see the test documents). | Suite for area OBS. | Every case of area OBS is implemented; P1 cases pass. | - | 7.1 | TST / COR | M2-M5, X, M (109 cases) |
| 7.2.12 | **Tests: area HST**. Implements the scenarios and cases of area HST (see the test documents). | Suite for area HST. | Every case of area HST is implemented; P1 cases pass. | - | 7.1 | TST / COR | M2-M3, X, M (103 cases) |
| 7.2.13 | **Tests: area NFR**. Implements the scenarios and cases of area NFR (see the test documents). | Suite for area NFR. | Every case of area NFR is implemented; P1 cases pass. | - | 7.1 | TST / COR | M2-M7, X, S (81 cases) |
| 7.2.14 | **Tests: area PHI**. Implements the scenarios and cases of area PHI (see the test documents). | Suite for area PHI. | Every case of area PHI is implemented; P1 cases pass. | - | 7.1 | TST / COR | M7, X, M (112 cases) |
| 7.3 | **Gate spikes** (summary). The time-boxed experiments that settle the gates; each writes a result and records the first closure plan that meets its exit criterion. | Gate report; updated manifests. | Each gate has a result or a CR. | `VT-G0` (22) | 1.3 | HST / TST | M0-M5, X, S (22 req.) |
| 7.3.1 | **Claude Code spikes (G0-01 to G0-04, G0-09)**. Runs the spike procedure for the listed gates and records the results. | Spike results. | Results recorded in the gate report. | - | 1.3, 7.1.1 | HST / TST | M0-M2, X, - |
| 7.3.2 | **Codex spikes (G0-05 to G0-07)**. Runs the spike procedure for the listed gates and records the results. | Spike results. | Results recorded in the gate report. | - | 1.3, 7.1.1 | HST / TST | M0-M2, X, - |
| 7.3.3 | **Measurement spikes (G0-08, G0-13)**. Runs the spike procedure for the listed gates and records the results. | Spike results. | Results recorded in the gate report. | - | 1.3, 7.1.1 | HST / TST | M2-M3, X, - |
| 7.3.4 | **Platform and build spikes (G0-10, G0-12, G0-18, G0-19)**. Runs the spike procedure for the listed gates and records the results. | Spike results. | Results recorded in the gate report. | - | 1.3, 7.1.1 | HST / TST | M0-M2, X, - |
| 7.3.5 | **Frontend library spikes (G0-14 to G0-17)**. Runs the spike procedure for the listed gates and records the results. | Spike results. | Results recorded in the gate report. | - | 1.3, 7.1.1 | HST / TST | M0-M1b, X, - |
| 7.3.6 | **MCP gateway spike (G0-11)**. Runs the spike procedure for the listed gates and records the results. | Spike results. | Results recorded in the gate report. | - | 1.3, 7.1.1 | HST / TST | M4-M5, X, - |
| 7.4 | **Special test types** (summary). Fault injection, fuzzing, performance, and probe truthfulness. | Special suites. | Children complete. | - | 7.1 | TST / SEC | M2-M7, X, L (87 req.) |
| 7.4.1 | **Fault injection**. The fault catalog with injection points and expected behavior. | Fault harness; fault suite. | All catalog faults pass; the set is complete for each failure row. | `VT-FLT` (49) | 7.1.1, 3.7.4 | TST / COR | M2-M5, X, M (49 req.) |
| 7.4.2 | **Fuzzing**. Fuzz targets for parsers, readers, and matchers with corpora. | Fuzz harnesses. | No panic or hang on the corpora. | `VT-FUZ` (10) | 7.1.4 | TST / SEC | M1-M6, X, XS (10 req.) |
| 7.4.3 | **Performance measurement**. The measurement protocol for the latency and validation targets; reports measured values. | Benchmarks; measurement reports. | Each target is measured and reported; a miss is reported with the value. | `VT-PRF` (13), `NFR-PERF` (7) | 1.4, 7.1.4 | TST / COR | M2-M7, X, S (20 req.) |
| 7.4.4 | **Probe truthfulness tests**. Tests that doctor probes report measured, failed, and declared-only correctly. | Probe tests. | Probe outcomes match the actual enforcement. | `VT-PRB` (8) | 3.8.5 | TST / HST | M3, X, XS (8 req.) |
| 7.5 | **Behavioral evaluation**. Evaluation tasks with cause breakdown (instruction not loaded, tool absent, policy denial, model error). | Evaluation tasks and results. | Results record task, model, and condition. | `VT-EVL` (8) | 6.5 | TST / ARC | M7, X, XS (8 req.) |
| 7.6 | **Test management and reporting**. Execution cycles, incident handling, traceability upkeep, test completion report. | Execution logs; incident reports; completion report. | The completion report states coverage and open incidents. | `VT-TRC` (5) | 7.2 | TST / PM | M0-M7, X, XS (5 req.) |

### 4.8 Documentation

Scope: User-facing documentation of the three repositories. Acceptance of the whole: A new user reaches a running level-0 project from the guide.

| Code | Name and scope | Deliverables | Acceptance criteria | Requirements claimed | Predecessors | Lead / support | Milestone, repo, size |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 8.1 | **User guides**. Guides for the YAML and ontology notations, levels 0 to 3. | Two guides. | The two-file start works as written. | `NFR-USE` (3), `FR-YML-15` (1) | 6.3 | DOC / FRN | M3, X, XS (4 req.) |
| 8.2 | **Reference documentation**. CLI reference, schema reference, error catalog and explain texts. | Generated references. | Every command and code is documented. | - | 3.9.2, 3.2.3 | DOC / COR | M3-M7, X, - |
| 8.3 | **Examples and presets documentation**. Examples per level and per preset. | Example projects. | Examples compile with both frontends. | - | 4.4, 5.8 | DOC / FRN | M3-M7, X, - |
| 8.4 | **Operator guide**. doctor, probes, gates, closure plans, residual risks, recovery. | Operator guide. | An operator can read the enforcement report and act on failing controls. | - | 3.8.5, 1.3 | DOC / HST | M5-M7, X, - |

### 4.9 Release readiness

Scope: Builds, audits, and the release gate for the reference release. Acceptance of the whole: Release gate review passes.

| Code | Name and scope | Deliverables | Acceptance criteria | Requirements claimed | Predecessors | Lead / support | Milestone, repo, size |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 9.1 | **Build and source distribution**. Source builds and CLI executable for Windows x64 and Linux x64; reproducible build notes. | Executables; build notes. | Clean builds on both platforms; packaging stays deferred. | `NFR-OTH-05` (1) | 6.1 | COR / PM | M7, X, XS (1 req.) |
| 9.2 | **License and dependency audit**. License allow-list check and dependency audit in CI. | Audit reports. | No disallowed license; audit findings closed or accepted. | `NFR-OTH-01` (1), `NFR-SEC-10` (1), `NFR-OTH-03` (1), `NFR-OTH-04` (1) | 9.1 | SEC / COR | M7, X, XS (4 req.) |
| 9.3 | **Release gate review**. Reviews the release gate list of the verification annex. | Gate review record. | Zero failing P1; coverage matrices complete; gates passed or covered by a CR. | - | 7.6, 9.2 | PM / ARC | M7, X, - |
| 9.4 | **Deferred scope register and handover**. Records deferred scope (packaging, more platforms, external adapters, pack recognition, pack parameters, mixed projects) and hands the code over. | Deferred scope register; handover. | Each deferred item has a reason and a condition for return. | - | 9.3 | PM / ARC | M7, X, - |

## 5 Component Work Packages (WBS 3.6)

Each work package implements one component or core service of the SRS in the reference implementation. The rule below applies to all of them.

**Acceptance rule.** A component work package is accepted when (1) every detailed requirement `DR-<CODE>-nn` of the component is verified; (2) the component test `ET-<CODE>` of the verification annex passes; (3) the cases of the test documents that trace the component pass (the case count is given in the table); (4) the scenarios that configure the component through the YAML frontend and through the ontology frontend compile to the expected IR and run (WBS 6.2); and (5) no gate that the component depends on is open without a Change Request.

### 5.1 3.6.1 Space and relations

| Code | Component | Definition (Glossary) | Requirements claimed | Verified by (cases) | Predecessors | Lead / support | Milestone, repos, size |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 3.6.1.1 | Agent Domain (DOM) | a boundary, identified by a Domain ID, within which the resources of a session (workcell, records, keys, messages) live, and which every request must match. | `DR-DOM` (10), `FR-DOM` (5) | ET-DOM; 20 cases | 3.2.1 | COR / ARC | M1/M1b, PYO, S (15 req.) |
| 3.6.1.2 | Workcell (WCL) | an isolated working directory, a git worktree or a copy, for one task at `{workcell_root}/{domain}/{task_id}`. | `DR-WCL` (10), `FR-WCL` (5) | ET-WCL; 19 cases | 3.6.4.4 | COR / HST | M2, PYO, S (15 req.) |
| 3.6.1.3 | Tool Port (TPT) | the explicit and fixed list of tools connected to an Agent for a session. | `DR-TPT` (8), `FR-TPT` (5) | ET-TPT; 21 cases | 3.6.1.1 | COR / HST | M2, PYO, S (13 req.) |
| 3.6.1.4 | Agent Handle (HDL) | a stable address of the form `name@domain` that the ledger maps to the current active session of an Agent. | `DR-HDL` (8), `FR-HDL` (2) | ET-HDL; 7 cases | 3.6.4.5 | COR / ARC | M4, PYO, XS (10 req.) |
| 3.6.1.5 | Dispatch Table (DSP) | a fixed table that states which Sub-agents a Blueprint may delegate to and which tools each may use. | `DR-DSP` (9), `FR-DSP` (2) | ET-DSP; 15 cases | 3.6.3.1, 3.6.1.9 | COR / ARC | M4, PYO, S (11 req.) |
| 3.6.1.6 | Web Gate (WEB) | the switch that allows or forbids web access for a Blueprint, off by default, and on only with an *Egress Proxy*. | `DR-WEB` (7), `FR-WEB` (2) | ET-WEB; 11 cases | 3.6.1.7, 3.6.2.3 | COR / ARC | M5, PYO, XS (9 req.) |
| 3.6.1.7 | Egress Proxy (EGR) | a local proxy, started per session, that allows or refuses outbound network requests by an allow list. | `DR-EGR` (12), `FR-EGR` (6), `IF-PRX` (22) | ET-EGR; 33 cases | 3.4, 3.6.5.2 | COR / SEC | M5, PYO, M (40 req.) |
| 3.6.1.8 | Private Connector (PCN) | a narrow tool, bound to one internal service, that runs only fixed queries with bound parameters and allow-listed result fields. | `DR-PCN` (12), `FR-PCN` (5) | ET-PCN; 17 cases | 3.6.2.5, 3.6.2.3, 3.6.5.2 | COR / SEC | M5, PYO, S (17 req.) |
| 3.6.1.9 | Agent Link (LNK) | a directed permission for one Agent to call another, with a depth limit and no cycles. | `DR-LNK` (8), `FR-LNK` (2) | ET-LNK; 8 cases | 3.6.1.4 | COR / ARC | M4, PYO, XS (10 req.) |
| 3.6.1.10 | Agent Hub (HUB) | a message-routing service that delivers messages between Agents by a routing table and a queue, without using a model. | `DR-HUB` (12), `FR-HUB` (5) | ET-HUB; 11 cases | 3.6.4.5, 3.5.2 | COR / ARC | M4, PYO, S (17 req.) |

### 5.2 3.6.2 Boundary and authority

| Code | Component | Definition (Glossary) | Requirements claimed | Verified by (cases) | Predecessors | Lead / support | Milestone, repos, size |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 3.6.2.1 | Tool Fence (FNC) | the boundary of file, network, and shell reach that is applied through host options when a session starts. | `DR-FNC` (8), `FR-FNC` (2) | ET-FNC; 12 cases | 3.6.1.3 | COR / SEC | M2, PYO, XS (10 req.) |
| 3.6.2.2 | Action Policy (POL) | an ordered list of rules, each with a tool, an argument pattern, and a decision, in which the first match applies and no match means `deny`. | `DR-POL` (16), `FR-POL` (8) | ET-POL; 54 cases | 3.4 | COR / SEC | M2, M6, PYO, S (24 req.) |
| 3.6.2.3 | Input Shield (ISH) | a checker that wraps every inbound data item with a source tag and inspects it by rules and a score threshold before it reaches the model. | `DR-ISH` (11), `FR-ISH` (4) | ET-ISH; 29 cases | 3.6.2.2 | COR / SEC | M5, PYO, S (15 req.) |
| 3.6.2.4 | Output Shield (OSH) | a checker that inspects outputs and diffs for secrets, personal data, and paths outside the allowed change paths, and blocks delivery on any violation. | `DR-OSH` (9), `FR-OSH` (2) | ET-OSH; 12 cases | 3.6.2.5 | COR / SEC | M5, PYO, S (11 req.) |
| 3.6.2.5 | Credential Broker (CRB) | the only holder of secret values, which gives them to connector processes and never to an Agent session. | `DR-CRB` (9), `FR-CRB` (3) | ET-CRB; 14 cases | 3.5.2 | COR / SEC | M5, PYO, S (12 req.) |

### 5.3 3.6.3 Request and execution

| Code | Component | Definition (Glossary) | Requirements claimed | Verified by (cases) | Predecessors | Lead / support | Milestone, repos, size |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 3.6.3.1 | Agent Blueprint (BPT) | the definition of an Agent's role, instructions, class, tools, fence, and references, whose hash is the identity of the session. | `DR-BPT` (12), `FR-BPT` (4) | ET-BPT; 17 cases | 3.2.1 | COR / ARC | M1/M1b, PYO, S (16 req.) |
| 3.6.3.2 | Boot Brief (BRF) | the start information of a session, rendered from a fixed template and values, validated for required fields, and unchangeable afterwards. | `DR-BRF` (10), `FR-BRF` (3) | ET-BRF; 12 cases | 3.6.3.1 | COR / ARC | M1/M1b, PYO, S (13 req.) |
| 3.6.3.3 | Agent Class (CLS) | a named preset of model, reasoning effort, and maximum turns. | `DR-CLS` (6), `FR-CLS` (2) | ET-CLS; 16 cases | 3.6.3.1 | COR / ARC | M1/M1b, PYO, XS (8 req.) |
| 3.6.3.4 | Agent Instance (INS) | a running *session* that the runner started from a *Blueprint* and a *Brief*. | `DR-INS` (8), `FR-INS` (2), `RT-INS` (15) | ET-INS; 17 cases | 3.6.3.1, 3.6.3.2, 3.6.3.3, 3.6.1.2 | COR / HST | M2, P, S (25 req.) |
| 3.6.3.5 | Intent Router (RTR) | a selector that chooses a Blueprint for a request by `task_type`, then keyword rules, then enum-limited model classification. | `DR-RTR` (8), `FR-RTR` (1) | ET-RTR; 7 cases | 3.6.3.1 | COR / ARC | M4, PYO, XS (9 req.) |
| 3.6.3.6 | Work Dispatcher (DSC) | a service that gives queued tasks to free execution slots by atomic claims and leases, without looking at request content. | `DR-DSC` (8), `FR-DSC` (3), `RT-CMP` (26) | ET-DSC; 15 cases | 3.6.4.5 | COR / ARC | M4, PYO, M (37 req.) |
| 3.6.3.7 | Result Cache (RCH) | a cache of results of read-only tasks, keyed by a hash of Blueprint hash, normalized input, data version, and Plugness version. | `DR-RCH` (8), `FR-RCH` (2) | ET-RCH; 11 cases | 3.6.3.1 | COR / ARC | M4, PYO, XS (10 req.) |
| 3.6.3.8 | Agent Scaler (SCL) | a service that sets the target number of active sessions from queue length, and stops idle or over-retried sessions. | `DR-SCL` (9), `FR-SCL` (2) | ET-SCL; 12 cases | 3.6.3.6 | COR / ARC | M4, PYO, S (11 req.) |
| 3.6.3.9 | Output Check (OCK) | the verification of a completion report by schema, check command exit code, and no-progress rules, producing `pass`, `fail`, or `error`. | `DR-OCK` (10), `FR-OCK` (3) | ET-OCK; 20 cases | 3.6.4.4, 3.6.4.5 | COR / ARC | M2, PYO, S (13 req.) |

### 5.4 3.6.4 Information and memory

| Code | Component | Definition (Glossary) | Requirements claimed | Verified by (cases) | Predecessors | Lead / support | Milestone, repos, size |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 3.6.4.1 | Working Context (WKC) | the fixed block of Brief, ledger task summary, and active steering that Plugness re-injects after compaction. | `DR-WKC` (7), `FR-WKC` (1) | ET-WKC; 24 cases | 3.6.3.2, 3.6.4.5 | COR / ARC | M2, P, XS (8 req.) |
| 3.6.4.2 | Session Volume (SVL) | the per-session persistent state (host session files, workcell commits, hand-off file) that makes resume possible. | `DR-SVL` (7), `FR-SVL` (2) | ET-SVL; 21 cases | 3.6.4.5, 3.6.1.2 | COR / ARC | M2, PYO, XS (9 req.) |
| 3.6.4.3 | Shared Workspace (SWS) | an area that is read-only for all Agents except their own sub-directory, with append-only shared notes. | `DR-SWS` (5), `FR-SWS` (1) | ET-SWS; 16 cases | 3.6.1.2 | COR / ARC | M4, PYO, XS (6 req.) |
| 3.6.4.4 | Artifact Store (ART) | a store of immutable, checksummed outputs keyed `{domain}/{task_id}/{name}`, written only by Plugness in the delivery step. | `DR-ART` (8), `FR-ART` (2) | ET-ART; 20 cases | 3.5.2 | COR / ARC | M2, PYO, XS (10 req.) |
| 3.6.4.5 | Task Ledger (LDG) | the store of tasks, attempts, handles, and leases governed by a state machine whose transitions only Plugness code performs. | `DR-LDG` (10), `FR-LDG` (3), `RT-LDG` (42) | ET-LDG; 103 cases | 3.5.1 | COR / ARC | M2, PYO, M (55 req.) |
| 3.6.4.6 | Knowledge Index (KIX) | a searchable index of declared sources, with its version fixed for each session and each chunk linked to its source location. | `DR-KIX` (9), `FR-KIX` (2) | ET-KIX; 27 cases | 3.5.2, 3.6.2.3 | COR / ARC | M5, PYO, S (11 req.) |

### 5.5 3.6.5 Observation and intervention

| Code | Component | Definition (Glossary) | Requirements claimed | Verified by (cases) | Predecessors | Lead / support | Milestone, repos, size |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 3.6.5.1 | Agent Watch (WCH) | the metrics and alarm service with fixed metric names and threshold alarms, exporting to OpenTelemetry only if enabled. | `DR-WCH` (11), `FR-WCH` (2) | ET-WCH; 17 cases | 3.6.5.2 | COR / ARC | M5, PYO, S (13 req.) |
| 3.6.5.2 | Action Trail (TRL) | the append-only, hash-chained record of actions and decisions, written before the action is allowed. | `DR-TRL` (17), `FR-TRL` (2), `RT-TRL` (16) | ET-TRL; 41 cases | 3.5.2 | COR / ARC | M2, P, M (35 req.) |
| 3.6.5.3 | Agent Control (CTL) | the set of operator commands `stop`, `pause`, `resume`, `steer`, and `change-class`, recorded before they are applied. | `DR-CTL` (15), `FR-CTL` (2) | ET-CTL; 34 cases | 3.6.6.3, 3.6.4.5, 3.6.5.2 | COR / SEC | M4, PYO, S (17 req.) |
| 3.6.5.4 | Human Attach (ATT) | the path through which a human gives or refuses *approval* for an `ask` decision, with a timeout that means refusal. | `DR-ATT` (15), `FR-ATT` (3) | ET-ATT; 27 cases | 3.6.2.2, 3.6.5.2 | COR / SEC | M4, PYO, S (18 req.) |
| 3.6.5.5 | Budget Guard (BUD) | the service that computes cumulative cost from usage and a price table and stops the next turn at a limit. | `DR-BUD` (15), `FR-BUD` (3) | ET-BUD; 30 cases | 3.6.4.5, 3.6.5.2 | COR / ARC | M4, PYO, S (18 req.) |

### 5.6 3.6.6 Core services

| Code | Component | Definition (Glossary) | Requirements claimed | Verified by (cases) | Predecessors | Lead / support | Milestone, repos, size |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 3.6.6.1 | Rule Builder (RBL) | the process that turns declared *settings* into a validated *configuration* in eight stages. | `DR-RBL` (21), `FR-RBL` (0) | ET-RBL; 38 cases | 3.2.3 | COR / ARC | M0-M3, PYO, S (21 req.) |
| 3.6.6.2 | Reader (RDR) | the structured query service through which Agents and operators read configuration, returning explicit status, snapshot ID, completeness, and whether a rule is enforced. | `DR-RDR` (22), `FR-RDR` (11), `FR-RDR` (11) | ET-RDR; 36 cases | 3.2.2 | COR / ARC | M0-M3, P, M (33 req.) |
| 3.6.6.3 | Live Config (LIV) | the store of validated in-session changes, each with a *revision*, read by every decision. | `DR-LIV` (22), `FR-LIV` (5), `RT-LIV` (24) | ET-LIV; 36 cases | 3.5.2, 3.2.1 | COR / ARC | M4, PYO, M (51 req.) |
| 3.6.6.4 | Run Fingerprint (FPR) | a SHA-256 hash of the canonical record of everything that determined a run: versions, hashes, mode, and measured level. | `DR-FPR` (11), `FR-FPR` (2), `RT-FPR` (7) | ET-FPR; 22 cases | 3.2.2 | COR / ARC | M0-M3, P, S (20 req.) |

Note for the core services: the Rule Builder (RBL) is split between the core (stages 6 to 8, this work package) and the frontends (stages 1 to 5, WBS 4 and 5). The Reader (RDR), Live Config (LIV), and Run Fingerprint (FPR) are entirely in the core.

## 6 Milestone Mapping

A work package is listed under the first milestone of its window (it starts) and under the last (it completes). Summary elements are left out.

| Milestone | Content (SRS 2.6) | Work packages that start | Work packages that complete |
| --- | --- | --- | --- |
| M0 | IR, snapshot, frontend protocol, fake frontend, first scenarios | 1.1, 1.2, 1.3, 1.4, 2.1, 2.2, 2.3, 2.4, 2.6, 3.1, 3.2.1, 3.2.2, 3.2.3, 3.2.4, 3.3, 3.6.6.1, 3.6.6.2, 3.6.6.4, 3.9.2, 3.9.6, 7.1.2, 7.1.3, 7.1.4, 7.2.1, 7.3.1, 7.3.2, 7.3.4, 7.3.5, 7.6 | 1.4, 2.2, 2.3, 2.6, 3.1, 3.2.1, 3.2.2, 3.2.3, 3.2.4, 3.3, 3.9.6, 7.1.2, 7.1.3, 7.1.4 |
| M1 | YAML frontend v0 | 2.5, 3.6.1.1, 3.6.3.1, 3.6.3.2, 3.6.3.3, 4.1, 4.2, 4.3, 4.4, 4.5, 4.6, 4.7, 4.9, 4.11, 7.2.2, 7.2.3, 7.2.4, 7.4.2 | 2.5, 4.1, 4.2, 4.3, 4.4, 4.5, 4.6, 4.7, 4.9, 4.11 |
| M1b | Ontology frontend v0 | 5.1, 5.2, 5.3, 5.6, 5.8, 5.10, 7.2.5 | 3.6.1.1, 3.6.3.1, 3.6.3.2, 3.6.3.3, 5.1, 5.2, 5.3, 5.6, 5.8, 5.10, 7.3.5 |
| M2 | Single session: workcell, tool port, fence, policy, instance, output check, working context, session volume, artifact store, ledger, trail | 3.4, 3.5.1, 3.5.2, 3.6.1.2, 3.6.1.3, 3.6.2.1, 3.6.2.2, 3.6.3.4, 3.6.3.9, 3.6.4.1, 3.6.4.2, 3.6.4.4, 3.6.4.5, 3.6.5.2, 3.7.1, 3.7.2, 3.7.4, 3.8.1, 3.8.2, 7.1.1, 7.2.6, 7.2.7, 7.2.8, 7.2.9, 7.2.10, 7.2.11, 7.2.12, 7.2.13, 7.3.3, 7.4.1, 7.4.3 | 3.4, 3.5.1, 3.5.2, 3.6.1.2, 3.6.1.3, 3.6.2.1, 3.6.3.4, 3.6.3.9, 3.6.4.1, 3.6.4.2, 3.6.4.4, 3.6.4.5, 3.6.5.2, 3.7.1, 3.8.1, 3.8.2, 7.1.1, 7.3.1, 7.3.2, 7.3.4 |
| M3 | Plan, apply, doctor, freeze, convert, golden image, parity in CI | 3.8.3, 3.8.4, 3.8.5, 4.8, 4.10, 5.9, 6.1, 6.2, 6.3, 6.4, 7.4.4, 8.1, 8.2, 8.3 | 3.6.6.1, 3.6.6.2, 3.6.6.4, 3.8.3, 3.8.4, 3.8.5, 4.8, 4.10, 5.9, 6.1, 6.3, 7.2.1, 7.2.2, 7.2.4, 7.2.12, 7.3.3, 7.4.4, 8.1 |
| M4 | Control, attach, live config, multi-agent group, budget | 3.6.1.4, 3.6.1.5, 3.6.1.9, 3.6.1.10, 3.6.3.5, 3.6.3.6, 3.6.3.7, 3.6.3.8, 3.6.4.3, 3.6.5.3, 3.6.5.4, 3.6.5.5, 3.6.6.3, 3.7.3, 3.9.1, 3.9.3, 3.9.4, 3.9.5, 7.3.6 | 3.6.1.4, 3.6.1.5, 3.6.1.9, 3.6.1.10, 3.6.3.5, 3.6.3.6, 3.6.3.7, 3.6.3.8, 3.6.4.3, 3.6.5.3, 3.6.5.4, 3.6.5.5, 3.6.6.3, 3.7.2, 3.7.3, 3.7.4, 3.9.1, 3.9.2, 3.9.3, 3.9.4, 3.9.5, 7.2.6, 7.2.9, 7.2.10 |
| M5 | Web gate, egress, connectors, shields, credential broker, knowledge, watch | 3.6.1.6, 3.6.1.7, 3.6.1.8, 3.6.2.3, 3.6.2.4, 3.6.2.5, 3.6.4.6, 3.6.5.1, 8.4 | 1.3, 3.6.1.6, 3.6.1.7, 3.6.1.8, 3.6.2.3, 3.6.2.4, 3.6.2.5, 3.6.4.6, 3.6.5.1, 7.2.3, 7.2.7, 7.2.8, 7.2.11, 7.3.6, 7.4.1 |
| M6 | Inference, grounding, user invariants, SPARQL audit queries | 5.4, 5.5, 5.7 | 3.6.2.2, 5.4, 5.5, 5.7, 7.2.5, 7.4.2 |
| M7 | Coverage table complete; demonstration | 6.5, 7.2.14, 7.5, 9.1, 9.2, 9.3, 9.4 | 1.1, 1.2, 2.1, 2.4, 6.2, 6.4, 6.5, 7.2.13, 7.2.14, 7.4.3, 7.5, 7.6, 8.2, 8.3, 8.4, 9.1, 9.2, 9.3, 9.4 |

## 7 Dependencies and Critical Path

Every predecessor in the dictionary is a finish-to-start link between work packages. Summary elements inherit the links of their children. The script that built this document checked that every predecessor exists and that the links have no cycle.

### 7.1 Main chains

1. **Contract chain:** 2.1 → 2.2 → 2.3 → 3.2.1 → 3.2.2 → 3.2.3 → 3.3 → 6.1. The IR and the protocol are frozen first; the core and both frontends build against them.
2. **Decision chain:** 3.2 → 3.4 → 3.6.2 (policy, shields) → 3.8.1, 3.8.2 (host adapters). Nothing that acts on a host is built before the decision pipeline.
3. **State chain:** 3.5.1 → 3.5.2 → 3.6.4 (ledger, artifact store) → 3.7 (session runtime) → 3.9 (daemon, CLI, MCP).
4. **Frontend chain:** 3.3 → 4.1 … 4.11 and 5.1 … 5.10 → 6.2 (parity) → 6.3 (conversion, golden image) → 6.5 (demonstration).
5. **Gate chain:** 1.3 → 7.3.x (spikes) → 3.8.x (host work) and 3.8.5 (doctor, probes). The gates for the first session (G0-01 to G0-03, G0-05, G0-06, G0-08, G0-12 to G0-14, G0-17, G0-19) are passed before the single-session work (M2) that depends on them.
6. **Release chain:** 7.6 and 9.2 → 9.3 (release gate review) → 9.4.

The critical path runs through the contract chain, the decision chain, the state chain, the session runtime, and the host integration into the integration work (WBS 6). The frontends (WBS 4 and 5) run in parallel with the core after M0.

### 7.2 Parallel work

| Window | Work that can run in parallel |
| --- | --- |
| After M0 | WBS 4 (YAML), WBS 5 (ontology), 3.4 to 3.5 (core), 7.1 (test infrastructure), 7.3.x (spikes) |
| M2 | The component groups 3.6.2, 3.6.3, 3.6.4, 3.6.5 (after their predecessors), and 3.8.1 with 3.8.2 |
| M4 and M5 | The groups of expansion A (control, attach, live config, multi-agent, budget) and expansion B (web, egress, connectors, shields, broker, knowledge, watch) are independent of each other except through the ledger and trail |
| M6 | WBS 5.4, 5.5, 5.7 (inference, grounding, invariants and queries) with the documentation work |

## 8 Responsibilities

### 8.1 Lead and support roles by level 1 element

| WBS | PM | ARC | COR | FRN | HST | TST | DOC | SEC |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 1 Program management | L4 | S2 | - | - | S1 | S1 | - | - |
| 2 Baseline and shared contracts | S1 | L5 S1 | S1 | S1 | - | L1 | S1 | S1 |
| 3 Reference implementation (SS-1, plugness) | - | S35 | L58 S3 | S1 | L5 S5 | S3 | S1 | S15 |
| 4 YAML frontend (SS-2, plugness-iac) | - | - | - | L11 | - | S11 | - | - |
| 5 Ontology frontend (SS-3, plugness-onto) | - | - | - | L10 | - | S10 | - | - |
| 6 Cross-repository integration | S1 | L1 | L2 | S3 | - | L2 | S1 | - |
| 7 Verification and validation | S2 | S1 | S17 | S1 | L6 S2 | L24 S6 | - | S1 |
| 8 Documentation | - | - | S1 | S2 | S1 | - | L4 | - |
| 9 Release readiness | L2 S1 | S2 | L1 S1 | - | - | - | - | L1 |

L is the number of work packages that the role leads. S is the number it supports. The counts show where the effort of each role is, not the amount of effort.

### 8.2 Decisions and approvals

| Decision or approval | Role that decides | Where recorded |
| --- | --- | --- |
| Change of a requirement or of a contract | Architect, with the project owner | Annex G Section 11 and Section 12; SRS Appendix F |
| Change Request when all closure plans of a gate fail | Project manager, with the project owner | Gate register (1.3) |
| Safety-relevant default or limit | Security reviewer, with the architect | Annex B parameter catalog |
| Acceptance of a work package | Lead role, confirmed by the test engineer | Test completion report (7.6) |
| Release | Project manager | Release gate review (9.3) |

## 9 Traceability and the 100 % Rule

### 9.1 Requirement families to WBS elements

Every requirement ID of the SRS set and of the verification annex is claimed by at least one element. The table groups the IDs by family and lists the elements that claim the family. The count is the number of distinct IDs in the family.

| Family | IDs | Claimed by (WBS) |
| --- | --- | --- |
| `CHK` | 41 | 3.2.3 |
| `CON` | 10 | 3.1 |
| `DR-ART` | 8 | 3.6.4.4 |
| `DR-ATT` | 15 | 3.6.5.4 |
| `DR-BPT` | 12 | 3.6.3.1 |
| `DR-BRF` | 10 | 3.6.3.2 |
| `DR-BUD` | 15 | 3.6.5.5 |
| `DR-CLS` | 6 | 3.6.3.3 |
| `DR-CRB` | 9 | 3.6.2.5 |
| `DR-CTL` | 15 | 3.6.5.3 |
| `DR-DOM` | 10 | 3.6.1.1 |
| `DR-DSC` | 8 | 3.6.3.6 |
| `DR-DSP` | 9 | 3.6.1.5 |
| `DR-EGR` | 12 | 3.6.1.7 |
| `DR-FNC` | 8 | 3.6.2.1 |
| `DR-FPR` | 11 | 3.6.6.4 |
| `DR-HDL` | 8 | 3.6.1.4 |
| `DR-HUB` | 12 | 3.6.1.10 |
| `DR-INS` | 8 | 3.6.3.4 |
| `DR-ISH` | 11 | 3.6.2.3 |
| `DR-KIX` | 9 | 3.6.4.6 |
| `DR-LDG` | 10 | 3.6.4.5 |
| `DR-LIV` | 22 | 3.6.6.3 |
| `DR-LNK` | 8 | 3.6.1.9 |
| `DR-OCK` | 10 | 3.6.3.9 |
| `DR-OSH` | 9 | 3.6.2.4 |
| `DR-PCN` | 12 | 3.6.1.8 |
| `DR-POL` | 16 | 3.6.2.2 |
| `DR-RBL` | 21 | 3.6.6.1 |
| `DR-RCH` | 8 | 3.6.3.7 |
| `DR-RDR` | 22 | 3.6.6.2 |
| `DR-RTR` | 8 | 3.6.3.5 |
| `DR-SCL` | 9 | 3.6.3.8 |
| `DR-SVL` | 7 | 3.6.4.2 |
| `DR-SWS` | 5 | 3.6.4.3 |
| `DR-TPT` | 8 | 3.6.1.3 |
| `DR-TRL` | 17 | 3.6.5.2 |
| `DR-WCH` | 11 | 3.6.5.1 |
| `DR-WCL` | 10 | 3.6.1.2 |
| `DR-WEB` | 7 | 3.6.1.6 |
| `DR-WKC` | 7 | 3.6.4.1 |
| `EI` | 19 | 3.8, 3.9, 3.9.1 |
| `FR-ART` | 2 | 3.6.4.4 |
| `FR-ATT` | 3 | 3.6.5.4 |
| `FR-BPT` | 4 | 3.6.3.1 |
| `FR-BRF` | 3 | 3.6.3.2 |
| `FR-BUD` | 3 | 3.6.5.5 |
| `FR-CLS` | 2 | 3.6.3.3 |
| `FR-CNV` | 5 | 6.2, 6.3 |
| `FR-CRB` | 3 | 3.6.2.5 |
| `FR-CTL` | 2 | 3.6.5.3 |
| `FR-DEC` | 8 | 3.4 |
| `FR-DLG` | 5 | 3.7.3 |
| `FR-DOM` | 5 | 3.6.1.1 |
| `FR-DSC` | 3 | 3.6.3.6 |
| `FR-DSP` | 2 | 3.6.1.5 |
| `FR-EGR` | 6 | 3.6.1.7 |
| `FR-FEP` | 12 | 3.3 |
| `FR-FNC` | 2 | 3.6.2.1 |
| `FR-FPR` | 2 | 3.6.6.4 |
| `FR-GLD` | 5 | 6.3 |
| `FR-HDL` | 2 | 3.6.1.4 |
| `FR-HST` | 12 | 3.8 |
| `FR-HUB` | 5 | 3.6.1.10 |
| `FR-INS` | 2 | 3.6.3.4 |
| `FR-IR` | 16 | 3.2.1 |
| `FR-ISH` | 4 | 3.6.2.3 |
| `FR-KIX` | 2 | 3.6.4.6 |
| `FR-LDG` | 3 | 3.6.4.5 |
| `FR-LIV` | 5 | 3.6.6.3 |
| `FR-LNK` | 2 | 3.6.1.9 |
| `FR-OCK` | 3 | 3.6.3.9 |
| `FR-ONT` | 15 | 5 |
| `FR-OPS` | 8 | 3.8.4, 3.9.5, 3.9.6 |
| `FR-OSH` | 2 | 3.6.2.4 |
| `FR-PCN` | 5 | 3.6.1.8 |
| `FR-POL` | 8 | 3.6.2.2 |
| `FR-RCH` | 2 | 3.6.3.7 |
| `FR-RDR` | 11 | 3.6.6.2 |
| `FR-RTR` | 1 | 3.6.3.5 |
| `FR-SCL` | 2 | 3.6.3.8 |
| `FR-SES` | 4 | 3.7.1 |
| `FR-SVL` | 2 | 3.6.4.2 |
| `FR-SWS` | 1 | 3.6.4.3 |
| `FR-TPT` | 5 | 3.6.1.3 |
| `FR-TRL` | 2 | 3.6.5.2 |
| `FR-WCH` | 2 | 3.6.5.1 |
| `FR-WCL` | 5 | 3.6.1.2 |
| `FR-WEB` | 2 | 3.6.1.6 |
| `FR-WKC` | 1 | 3.6.4.1 |
| `FR-YML` | 19 | 4, 8.1 |
| `IF-BKD` | 24 | 3.5.2 |
| `IF-CLI` | 47 | 3.9.2 |
| `IF-EXT` | 13 | 3.9.5 |
| `IF-FEP` | 35 | 3.3 |
| `IF-HOST` | 55 | 3.8 |
| `IF-IPC` | 27 | 3.9.1 |
| `IF-LIB` | 14 | 3.9.4 |
| `IF-MCP` | 28 | 3.9.3 |
| `IF-PRX` | 22 | 3.6.1.7 |
| `IR` | 63 | 3.2.2 |
| `NFR-AVL` | 3 | 3.8 |
| `NFR-DATA` | 4 | 3.5.1 |
| `NFR-DC` | 7 | 1.2, 2.2, 2.6, 3.1 |
| `NFR-MNT` | 5 | 7.2 |
| `NFR-OTH` | 5 | 2.1, 8, 9.1, 9.2 |
| `NFR-PERF` | 7 | 7.4.3 |
| `NFR-PORT` | 4 | 3.1 |
| `NFR-REL` | 4 | 3.7.4 |
| `NFR-SEC` | 10 | 3.8, 9.2 |
| `NFR-USE` | 3 | 8.1 |
| `OF-CNV` | 12 | 5.9 |
| `OF-DET` | 8 | 5.9 |
| `OF-DGN` | 9 | 5.10 |
| `OF-FEP` | 14 | 5.10 |
| `OF-GRD` | 12 | 5.5 |
| `OF-IMP` | 14 | 5.3 |
| `OF-INF` | 16 | 5.4 |
| `OF-INV` | 7 | 5.7 |
| `OF-ORD` | 10 | 5.5 |
| `OF-PAR` | 9 | 5.9 |
| `OF-PRF` | 11 | 5.8 |
| `OF-PRJ` | 16 | 5.6 |
| `OF-QRY` | 11 | 5.7 |
| `OF-SHP` | 12 | 5.2 |
| `OF-SYN` | 13 | 5.3 |
| `OF-TST` | 16 | 5.10 |
| `OF-VOC` | 16 | 5.1 |
| `RS-BLUEPRINT` | 42 | 3.2.1 |
| `RS-BRIEF` | 13 | 3.2.1 |
| `RS-BUDGET` | 19 | 3.2.1 |
| `RS-CACHE` | 8 | 3.2.1 |
| `RS-CHECK` | 16 | 3.2.1 |
| `RS-CONNECTOR` | 53 | 3.2.1 |
| `RS-EGRESS` | 11 | 3.2.1 |
| `RS-ENV` | 15 | 3.2.1 |
| `RS-EXTENSION` | 13 | 3.2.1 |
| `RS-KNOWLEDGE` | 18 | 3.2.1 |
| `RS-LIVE` | 11 | 3.2.1 |
| `RS-OPERATIONS` | 22 | 3.2.1 |
| `RS-PACK` | 11 | 2.5 |
| `RS-PARAM` | 118 | 3.2.4 |
| `RS-POLICY` | 30 | 3.2.1 |
| `RS-PROJECT` | 54 | 3.2.1 |
| `RS-ROUTES` | 25 | 3.2.1 |
| `RS-SHIELD` | 24 | 3.2.1 |
| `RS-TYPE` | 24 | 3.2.2 |
| `RS-WATCH` | 16 | 3.2.1 |
| `RT-CMP` | 26 | 3.6.3.6 |
| `RT-DAT` | 15 | 3.5.1 |
| `RT-DEC` | 22 | 3.4 |
| `RT-DLG` | 20 | 3.7.3 |
| `RT-FPR` | 7 | 3.6.6.4 |
| `RT-INS` | 15 | 3.6.3.4 |
| `RT-LDG` | 42 | 3.6.4.5 |
| `RT-LIV` | 24 | 3.6.6.3 |
| `RT-REC` | 15 | 3.7.4 |
| `RT-SES` | 24 | 3.7.1 |
| `RT-TRL` | 16 | 3.6.5.2 |
| `RT-TRN` | 17 | 3.7.2 |
| `VT-CI` | 9 | 7.1.4 |
| `VT-CNF` | 23 | 7.1.3 |
| `VT-ENV` | 26 | 7.1.1 |
| `VT-EVL` | 8 | 7.5 |
| `VT-FLT` | 49 | 7.4.1 |
| `VT-FUZ` | 10 | 7.4.2 |
| `VT-G0` | 22 | 7.3 |
| `VT-PAR` | 13 | 6.2 |
| `VT-PRB` | 8 | 7.4.4 |
| `VT-PRF` | 13 | 7.4.3 |
| `VT-SCN` | 10 | 2.4 |
| `VT-STR` | 12 | 7.1.4 |
| `VT-TRC` | 5 | 7.6 |
| `YF-BRF` | 13 | 4.7 |
| `YF-CNV` | 10 | 4.10 |
| `YF-DGN` | 10 | 4.9 |
| `YF-ENV` | 22 | 4.3 |
| `YF-FEP` | 14 | 4.11 |
| `YF-GLD` | 5 | 4.10 |
| `YF-LDR` | 19 | 4.2 |
| `YF-MRG` | 20 | 4.5 |
| `YF-PCK` | 27 | 4.4 |
| `YF-RUL` | 18 | 4.6 |
| `YF-SYN` | 17 | 4.1 |
| `YF-TLS` | 16 | 4.8 |
| `YF-TST` | 13 | 4.11 |

Result of the check: all 2507 requirement IDs are claimed by at least one element.

### 9.2 Families with more than one claimant

A requirement ID claimed by more than one work package at the lowest level would break mutual exclusivity. The check found 0 such IDs.

### 9.3 Test areas to WBS elements

| Test area | Cases | Implemented by | Verifies work in |
| --- | --- | --- | --- |
| CFG | 166 | 7.2.1 | 3.2, 3.8.4, 3.9 |
| SCH | 113 | 7.2.2 | 3.2.1 |
| PRM | 95 | 7.2.3 | 3.2.4 |
| YML | 199 | 7.2.4 | 4, 6.3 |
| ONT | 230 | 7.2.5 | 5, 6.2 |
| INT | 230 | 7.2.6 | 3.3, 3.9 |
| BND | 102 | 7.2.7 | 3.4, 3.6.2 |
| SPC | 104 | 7.2.8 | 3.6.1 |
| EXE | 109 | 7.2.9 | 3.6.3, 3.7 |
| INF | 215 | 7.2.10 | 3.5, 3.6.4, 3.7.4 |
| OBS | 109 | 7.2.11 | 3.6.5, 3.6.6 |
| HST | 103 | 7.2.12 | 3.8 |
| NFR | 81 | 7.2.13 | 3.1, 7.4 |
| PHI | 112 | 7.2.14 | 6.5, 8 |

Total test cases: 1968. Areas without a test-implementation element: none.

### 9.4 Gates to WBS elements

The gates G0-01 to G0-19 (SRS Appendix B.2) are run by the spike elements 7.3.1 to 7.3.6 and scheduled by 1.3. Gates not covered by a spike element: none.

## 10 Assumptions, Constraints, Risks, and Change Control

| ID | Item |
| --- | --- |
| WA-1 | The team size, the skills, and the calendar are not known (SRS Appendix B.5, DQ-7). The WBS has no durations or costs. |
| WA-2 | The Rust core stays the plan (ADR-001). If the in-process bindings fail their spike (7.3.4), the bundled-executable plan applies and the interface work (3.9.4) changes in content, not in scope. |
| WA-3 | Real-host access (ENV-3, ENV-4) is available for the spikes and the nightly tests (1.4). Without it, the gates cannot pass and the dependent work packages stay blocked. |
| WA-4 | The library candidates for YAML, RDF, SHACL, and SPARQL are unverified (gates G0-14 to G0-17). If they fail, 4.1 and 5.2 to 5.3 grow by the in-house implementations named in the closure plans. |
| WR-1 | Risk: host behavior differs from the assumption. Response: the closure plans of Appendix B.2; Change Request if all fail (1.3). |
| WR-2 | Risk: a delegated decision (Annex G Section 11) proves wrong. Response: the owner review (1.2); a reversal is a new decision row. |
| WR-3 | Risk: cases generated for the test documents contain errors. Response: review when the cases are automated (7.2.n); requirement IDs in the Trace column find the cases of a changed requirement. |
| WC-1 | Platforms are Windows x64 and Linux x64 (CON-2). |
| WC-2 | All state is local; no cloud service (CON-6). |

### 10.1 Change control

The WBS is baselined with this document. A change to a work package (scope, deliverable, acceptance, owner role, predecessor, or milestone) is made by the project manager with the architect and is recorded in the decision log (1.2). A change to a requirement follows the procedure of Annex G Section 12 and updates Section 9 by running the same check. A new work package gets a new code; a removed one is marked removed, and its code is not reused.

## Appendix A Checks Performed When This Document Was Built

| Check | Result |
| --- | --- |
| Every predecessor exists | passed |
| No cycle in the predecessor links | passed |
| Every requirement ID is claimed (100 % rule) | passed (2507 IDs) |
| Every test area has a test-implementation element | passed (14 areas) |
| Every gate has a spike element | passed (19 gates) |
| Work packages (leaves) / all elements | 137 / 162 |


