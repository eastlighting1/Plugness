# Software Requirements Specification

**Plugness: Reference Implementation and Declarative Configuration Languages**

| Item | Value |
| --- | --- |
| Document ID | PLG-SRS-001 |
| Version | 1.0 (baseline: main document + 10 annexes) |
| Date | 2026-11-05 |
| Status | Baselined on 2026-11-05. Every item is dispositioned (Appendix F). The host gates of Appendix B.2 are passed during implementation. |
| Structure | IEEE Std 830-1998, Section 5 outline. Requirement statements and attributes follow ISO/IEC/IEEE 29148:2018 practice. |
| Language | English. Identifiers, keys, and commands are written as in the implementation. |

## Revision History

| Version | Date | Author | Description |
| --- | --- | --- | --- |
| 0.1 | 2026-11-04 | Project team (drafted with Claude) | First draft derived from the original design text (environment definition and design documents), now consolidated in Annex G. |
| 0.2 | 2026-11-05 | Project team (drafted with Claude) | Detailed draft. Added Annexes A1–F in `docs/design/SRS-Annexes/`: one detailed requirement per acceptance criterion, field-level IR specification, interface specification, frontend specifications, runtime behavior, and verification. Added closure rule (Appendix B) and requirements FR-HST-10 to 12. |
| 1.0 | 2026-11-05 | Project team (drafted with Claude) | All open decisions taken by delegation (Annex G Section 11, ADR-018 to ADR-084). Every `PROPOSED` item accepted. External references removed; the set is self-contained. Appendix F added; Appendix B.5 decided. |

## Table of Contents

1. Introduction
2. Overall Description
3. Specific Requirements
4. Appendices (A Traceability, B Feasibility Closure Plan and Gates, C Error Codes, D Verification Methods, E Decisions, F Cross-Annex Issues Register)
5. Annexes (in `docs/design/SRS-Annexes/`; see Section 1.6): A1–A3 component requirements, B IR and resource specification, C interface specification, D1 YAML frontend, D2 ontology frontend, E runtime behavior, F verification, G design baseline

---

## 1 Introduction

### 1.1 Purpose

This document specifies the software requirements for Plugness. It is written for the people who design, implement, verify, and review the system. It states what the system shall do. It does not state how the system is built. Design decisions are in Annex G (design baseline) and in the annexes. This document cites them for traceability only.

### 1.2 Scope

**Product name.** Plugness.

**Product summary.** Plugness is a plug-and-play harness for a Main Agent that creates and directs Role-assigned Sub-agents. Annex G section 9, Annexes A1–A3, and the Glossary define 35 components and 4 core services. This product has three deliverables, each in its own repository:

| ID | Deliverable | Repository | Role |
| --- | --- | --- | --- |
| SS-1 | Reference Implementation (PRI) | `plugness` | Demonstrates that every component and core service defined in Annex G section 9, Annexes A1–A3, and the Glossary can be implemented. It owns the intermediate representation (IR), the decision engine, the runtime, the host drivers, and the CLI. |
| SS-2 | YAML Configuration Language (CFG-YAML) | `plugness-iac` | A Terraform-style, declarative way to configure all components. It emphasizes the **golden image**: a reviewed, frozen, content-addressed configuration. |
| SS-3 | Ontology Configuration Language (CFG-ONT) | `plugness-onto` | A rule-centered way to configure all components, using an RDF/OWL vocabulary, SHACL shapes, and a fixed inference profile. |

SS-2 and SS-3 are alternative **configuration frontends**. Both shall configure the same components with the same functionality (BR-3). A user picks the one that is more familiar. Both compile to the same IR. SS-1 never reads YAML or ontology files directly in its runtime path.

**In scope.**

- Configuration, validation, planning, and applying of the 14 resource kinds.
- Decision (allow / ask / deny) for tool calls, input, output, delegation, and network access.
- Session lifecycle, state, recording, recovery, and multi-agent orchestration.
- Integration with two hosts: Claude Code and Codex.
- Four usage modes: library import, CLI, headless host integration, and daemon.
- Conversion between YAML and ontology projects through the IR.

**Out of scope.**

- A graphical configuration UI.
- Model hosting. Plugness uses models only through hosts.
- Creating containers or network-isolated environments (the project provides them; Plugness measures the resulting enforcement level).
- Reading or writing user-global host settings (`~/.claude`, `~/.codex`).
- Cloud services and remote configuration import.
- Production hardening of packaging and distribution (npm/PyPI release, signing, SBOM, attestation). These are deferred (see 2.6).
- Replacing the host's own sandbox.

**Goals and benefits.**

| ID | Goal |
| --- | --- |
| G-1 | Show, with automated evidence, that each of the 35 components and 4 core services is implementable. |
| G-2 | Provide two equal ways to configure all of them, so that users choose by familiarity. |
| G-3 | Make configuration reviewable and reproducible (golden image, content-addressed snapshots, run fingerprints). |
| G-4 | Keep authority decisions outside the model, deterministic, and recorded. |

### 1.3 Definitions, Acronyms, and Abbreviations

| Term | Definition |
| --- | --- |
| Host | An external program that runs agents: Claude Code or Codex. |
| Driver | Plugness code that starts and controls a host. |
| Main Agent / Sub-agent | The coordinating agent / a Role-assigned agent that it creates, directs, and ends. |
| Resource | One YAML-equivalent document with `apiVersion`, `kind`, `metadata`, `spec`. 14 kinds exist (3.2.1). |
| IR | Intermediate Representation. The resolved set of resources after packs, merges, and sugar are expanded. The contract between frontends and the core. |
| Frontend | A program that compiles a user-facing configuration form (YAML or ontology) into IR. |
| Snapshot | An immutable canonical form of the IR with an ID that is the SHA-256 of its canonical JSON. |
| Golden image | A frozen, self-contained, content-addressed configuration: IR plus pack lock, frontend lock, and host capability manifest version. |
| Pack | A named, integer-versioned bundle of resources shipped with a frontend. |
| Plan / Apply | Computing / generating host files from a configuration. `plan` has no side effects. |
| Enforcement level | L0 none, L1 hook-level check, L2 process/proxy-level, L3 kernel/container-level. Declared level differs from measured level. |
| Live Config | Validated changes applied during a session. Each change has a revision. |
| Revision | The monotonically increasing version of a Live Config change. |
| Apply points | P1 immediately at each decision, P2 at the next turn, P3 at the next claim/cycle, P4 at the next session. |
| Fingerprint | The hash of all inputs that identify a run (versions, hashes, mode). |
| Workcell | An isolated working directory (git worktree or copy) for one task. |
| Trail | The append-only, hash-chained record of actions and decisions. |
| Ledger | The store of tasks, attempts, handles, and leases. |
| Fail-closed | On error, timeout, or missing data, the result is deny. |
| ASD-STE100 | Simplified Technical English. Used as a writing guide for the design text. Not applied formally here. |
| SRS | Software Requirements Specification. |
| Requirement keywords | **shall** = mandatory; **should** = recommended; **may** = optional. |

Component and service codes (used in requirement IDs): DOM, WCL, TPT, HDL, DSP, WEB, EGR, PCN, LNK, HUB, FNC, POL, ISH, OSH, CRB, BPT, BRF, CLS, INS, RTR, DSC, RCH, SCL, OCK, WKC, SVL, SWS, ART, LDG, KIX, WCH, TRL, CTL, ATT, BUD; core services RBL, RDR, LIV, FPR. Full names are in Appendix A.

### 1.4 References

| ID | Reference |
| --- | --- |
| [R-1] | `docs/design/SRS-Annexes/G-design-baseline.md` (Annex G): user requirements R1–R10, principles P-01–P-10, rules D1–D11, separation principles S-01–S-09, amendments X-01–X-09, additional considerations A-01–A-15, ADR-001–017, component groups. |
| [R-2] | Annexes A1–A3 (`docs/design/SRS-Annexes/A1-…`, `A2-…`, `A3-…`): detailed component requirements. |
| [R-3] | Annexes B, C, D1, D2, E, F (`docs/design/SRS-Annexes/`): IR and resources, interfaces, frontends, runtime behavior, verification. |
| [R-4] | `Implement/docs/design/Philosophy.md` (PLG-PHI-001): the reasons behind the design. Explanatory only; it holds no requirements. |
| [R-5] | `Implement/docs/design/Glossary.md` (PLG-GLO-001): definitions of the terms used in this SRS. If a term in this SRS differs from the Glossary, the Glossary governs the meaning of the term and the difference is a defect to be recorded. |
| [R-6] | IEEE Std 830-1998, Recommended Practice for Software Requirements Specifications. |
| [R-7] | ISO/IEC/IEEE 29148:2018, Requirements engineering. |
| [R-8] | ISO 10241-1, Terminological entries in standards. |
| [R-9] | ISO 704, Terminology work: principles and methods. |
| [R-10] | ISO/IEC/IEEE 24765, Systems and software engineering vocabulary. |
| [R-11] | RFC 2119 and RFC 8174 (requirement keywords). |
| [R-12] | RFC 8785, JSON Canonicalization Scheme. |
| [R-13] | JSON-RPC 2.0 specification. |
| [R-14] | JSON Schema specification. |
| [R-15] | YAML 1.2 specification. |
| [R-16] | W3C RDF 1.1, Turtle, SHACL, and SPARQL 1.1 recommendations. |
| [R-17] | `docs/development/testing/Test-Scenarios.md` (PLG-TSC-001): test scenarios derived from this SRS, the Philosophy, and the Glossary. |
| [R-18] | `docs/development/testing/Test-Cases.md` (PLG-TCS-001): test cases that implement the scenarios. |
| [R-19] | [`docs/history/WBS.md`](https://github.com/eastlighting1/Plugness/blob/v0.1.6/docs/history/WBS.md), kept at tag `v0.1.6` (PLG-WBS-001): work breakdown structure derived from this SRS set and the test documents. |

### 1.5 Overview

Section 2 describes the product context, functions, users, constraints, assumptions, and the release apportionment. Section 3 lists the specific requirements: external interfaces (3.1), functional requirements (3.2), performance (3.3), logical data (3.4), design constraints (3.5), quality attributes (3.6), and other requirements (3.7). Appendix A gives traceability from components to requirements, acceptance criteria, repositories, and milestones.

### 1.6 Document Set and Precedence

This SRS is a document set. The main document (`docs/design/SRS.md`) holds the IEEE 830 outline and the feature-level requirements (`FR-*`, `NFR-*`, `EI-*`). The annexes in `Implement/docs/design/SRS-Annexes/` hold the detailed requirements. The writing rules for the annexes are in `docs/design/SRS-Annexes/00-conventions.md`.

| Annex | File | ID prefix | Content |
| --- | --- | --- | --- |
| A1 | `A1-components-space-boundary.md` | `DR-` | 15 components: DOM, WCL, TPT, HDL, DSP, WEB, EGR, PCN, LNK, HUB, FNC, POL, ISH, OSH, CRB |
| A2 | `A2-components-execution-information.md` | `DR-` | 15 components: BPT, BRF, CLS, INS, RTR, DSC, RCH, SCL, OCK, WKC, SVL, SWS, ART, LDG, KIX |
| A3 | `A3-components-observation-core.md` | `DR-` | WCH, TRL, CTL, ATT, BUD and core services RBL, RDR, LIV, FPR |
| B | `B-ir-and-resource-specification.md` | `RS-`, `IR-`, `CHK-` | IR, envelope, 14 resource kinds + Extension at field level, canonicalization, checks, error catalog, parameter catalog |
| C | `C-interface-specification.md` | `IF-` | Frontend protocol, daemon IPC, CLI, MCP tools, library API, host mapping, extension, backend, proxy |
| D1 | `D1-yaml-frontend-specification.md` | `YF-` | YAML frontend including pack contents |
| D2 | `D2-ontology-frontend-specification.md` | `OF-` | Ontology frontend: vocabulary, shapes, inference, ordering, grounding |
| E | `E-runtime-behavior-specification.md` | `RT-` | Lifecycle, decision, live config, turn loop, ledger, delegation, recovery, trail, fingerprint, computations, data dictionary |
| F | `F-verification-specification.md` | `VT-`, `SC-`, `ET-` | Strategy, conformance, scenarios, component tests, faults, performance, traceability |
| G | `G-design-baseline.md` | none | Design baseline: user requirements, principles, rules D1–D11, separation principles S-01..S-09, amendments, ADRs |

The test scenarios (`docs/development/testing/Test-Scenarios.md`) and test cases (`docs/development/testing/Test-Cases.md`) are companion documents. They are derived from this set. Every requirement of this set is traced to at least one test case there, and the expected results of the test cases follow the requirements (the oracle rule of the scenario document).

**Precedence rules.**

1. Each annex requirement refines a parent requirement named in its row. A parent is satisfied only if every requirement that traces to it is satisfied.
2. The annex is the more specific text. If an annex requirement and its parent differ in a value or in a behavior, the difference is a defect. It shall be recorded as an issue and resolved by a change of the annex or of the main document. The implementer shall not resolve it silently.
3. Requirements tagged `PROPOSED` in an annex were written beyond the original baseline. They are accepted (ADR-031). The tag stays as a provenance mark and does not mean "pending".
4. Items tagged `[UNVERIFIED:G0-nn]` depend on an external fact. The closure plan in Appendix B.2 applies.
5. The Issues Registers of the annexes are collected in Appendix F.
6. Annex G is the baseline. A requirement that departs from it shall be recorded as an issue (in the "Issues Found" section of its annex, or in Appendix F).

**Requirement attributes.** Each requirement has:

- **ID.** `FR-<area>-<nn>` functional, `NFR-<area>-<nn>` non-functional, `EI-<nn>` external interface.
- **Priority.** `M` must (needed for G-1 or safety), `S` should, `C` could.
- **Source.** The design document or acceptance criterion (AC) it comes from. `New` means introduced by this SRS or by Annex G.
- **Verification.** Method codes in Appendix D (U, P, C, F, E, R, M, I, D).
- **Milestone.** M0–M7 as listed in Section 2.6.

Where the sections list requirements in tables, the columns are ID, Requirement, Pri, Source, Ver. The milestone is given per feature group or in Appendix A.

---

## 2 Overall Description

### 2.1 Product Perspective

Plugness is a self-contained set of programs. It depends on external hosts and on git, SQLite, and the local file system. It has no cloud component.

```mermaid
flowchart LR
    subgraph SS2["SS-2 plugness-iac"]
        Y["YAML files"] --> YF["YAML frontend"]
    end
    subgraph SS3["SS-3 plugness-onto"]
        O["Ontology files"] --> OF["Ontology frontend"]
    end
    subgraph SS1["SS-1 plugness (reference implementation)"]
        FP["Frontend protocol"] --> IR["IR + snapshot"]
        IR --> CORE["Core: checks, reader, decide, plan, apply"]
        CORE --> RUN["Runtime: hook, session, daemon, drivers"]
        CORE --> ST[("SQLite + files")]
    end
    YF -- compile --> FP
    OF -- compile --> FP
    RUN --> H1["Claude Code"]
    RUN --> H2["Codex"]
    U["Operator / Developer"] --> CLI["CLI / library"] --> CORE
    MA["Main Agent / Sub-agent"] -- "MCP tools" --> RUN
```

**Separation principles** (Annex G section 5): the runtime path does not call frontends (S-03); the IR is the only contract with the core (S-02); the spec semantics are owned by the core (S-04); both frontends give the same IR for the same meaning (S-05); safe defaults live in the core (S-06).

**System interfaces.** Hosts (Claude Code hooks, settings, MCP, instruction files; Codex App Server, config, instruction files); git; SQLite; OpenTelemetry collectors (opt-in); the local file system; local sockets and named pipes.

**Operations.** Typical flow: author configuration → `validate` → `plan` → `apply` or `freeze` → `run` (or hook-driven headless use) → `trail` / `read` / `drift` / `doctor`.

### 2.2 Product Functions

| Group | Functions |
| --- | --- |
| Configuration | Compile YAML or ontology to IR; validate; check semantics; plan against host capability; apply managed host files; detect drift; freeze golden images; diff; convert between forms; explain errors. |
| Query | Reader operations for roles, effective configuration, provenance, run configuration, diagnostics, listing; IR queries for audit. |
| Decision | Deterministic allow / ask / deny for each tool call using Domain, Port, Fence, Web Gate, delegation, Policy, extensions, and Shield flags. |
| Session | Start, resume, control, and end sessions with workcells, briefs, classes, turn loops, and output checks. |
| Orchestration | Delegation, handles, links, hub messaging, routing, dispatch, scaling, caching, budget. |
| State and record | Ledger, session volume, shared workspace, artifact store, knowledge index, trail, fingerprint, metrics. |
| Boundary | Input and output shields, egress proxy, private connectors, credential broker. |
| Intervention | Stop, pause, resume, steer, change class; human approval; live configuration changes. |
| Usage modes | Library (Node, Python), CLI, headless hook/MCP/generated files, daemon JSON-RPC. |

### 2.3 User Characteristics

| User class | Description | Needs |
| --- | --- | --- |
| Operator | Runs Plugness from a terminal or CI. Technical. | CLI, clear errors, plan output, approvals. |
| Configuration author (YAML) | Writes and reviews YAML; wants a pinned baseline. | Packs, presets, `freeze`, `diff`, editor schema. |
| Configuration author (ontology) | Writes rules by category of tool and resource. Knows RDF basics or uses templates. | Vocabulary, profiles, shapes, `explain` with derivations. |
| Application developer | Embeds Plugness through `import plugness`. | Typed API, events, extension hooks. |
| Host user | Uses Claude Code or Codex directly (headless). | Generated files, hook decisions, MCP tools. |
| Main Agent | Delegates and accepts work. | Delegation MCP tools, status, accept/reject. |
| Sub-agent | Performs one task. | Tools, brief, report-done tool. |
| Auditor | Reviews who could do what and what happened. | Trail verify, provenance, IR queries. |

The complexity budget (3.6.5) limits what a new user must learn.

### 2.4 Constraints

| ID | Constraint |
| --- | --- |
| CON-1 | The core, CLI, daemon, hook binary, and both frontends shall be implemented in Rust. Node and Python bindings shall only wrap the API facade. [ADR-001] |
| CON-2 | Supported platforms for this release are Windows x64 and Linux x64. macOS is not supported. Other targets are deferred. |
| CON-3 | The system shall have no graphical configuration UI. |
| CON-4 | The core shall work without network access. No download shall occur at install time. |
| CON-5 | The system shall not read or write user-global host settings. [D8] |
| CON-6 | All state shall be local. Remote backends connect only through adapters. |
| CON-7 | The decision function shall be pure. It shall not read clocks, random numbers, files, or the network. Needed values are inputs. [D1] |
| CON-8 | The default decision shall be deny. [D2] |
| CON-9 | Source code shall be licensed `MIT OR Apache-2.0`. |
| CON-10 | The repository `plugness` shall remain a single workspace so that core, CLI, and bindings share one version. |

### 2.5 Assumptions and Dependencies

| ID | Assumption or dependency | If false |
| --- | --- | --- |
| AS-1 | Host features listed in the G0 checks (Appendix B) behave as documented on 2026-09-19. They are **not yet verified**. | The requirement is **not reduced**. The next closure plan in Appendix B.2 is used, with Plugness supplying the missing mechanism. If every plan fails, a Change Request goes to the project owner (B.1 rule 5). |
| AS-2 | Git is installed for worktree workcells. | Copy-mode workcell is used (FR-WCL-02). |
| AS-3 | SQLite (WAL mode) is available on a local file system. | `doctor` warns on network file systems. |
| AS-4 | Rust libraries for strict YAML, RDF, SHACL, and SPARQL meet licensing, Windows-build, and determinism needs. Candidate names are unverified. | Write a restricted parser/validator in-house for the required subset. |
| AS-5 | The developer machine is Windows 11 with PowerShell. | Not applicable to the product; affects shell parser scope (FR-POL-08). |
| AS-6 | Hosts run as the same OS user as the agent unless the project provides isolation. | Residual self-approval risk is reported (NFR-SEC-07). |

### 2.6 Apportioning of Requirements

Release scope. This is a reference-implementation release. Depth is limited, breadth is complete: every component and core service shall exist and pass at least one end-to-end test through **both** configuration forms.

Milestones:

| Milestone | Content |
| --- | --- |
| M0 Contract | IR, snapshot, frontend protocol, fake frontend, first scenarios. |
| M1 / M1b | YAML frontend / ontology frontend v0 (Project, Blueprint, Policy, Brief, Check, classes). |
| M2 Single session | Workcell, Tool Port, Fence, Policy, Instance, Output Check, Working Context, Session Volume, Artifact Store, Ledger, Trail. |
| M3 Integration | Plan, apply, doctor, freeze, convert, golden image, scenario parity in CI. |
| M4 Expansion A | Control, Attach, Live Config, multi-agent group, Budget. |
| M5 Expansion B | Web Gate, Egress, Connectors, Shields, Credential Broker, Knowledge, Watch. |
| M6 Ontology depth | Inference, grounding, user invariants, SPARQL audit queries. |
| M7 Coverage | Coverage table complete; demo scenarios. |

Deferred to a later release (priority `C` or noted): npm/PyPI publishing and supply-chain controls; platforms beyond 2.4 CON-2; external backend adapters beyond the default; pack recognition in conversion; pack parameters; mixed-frontend projects.

---

## 3 Specific Requirements

### 3.1 External Interface Requirements

#### 3.1.1 User Interfaces

| ID | Requirement | Pri | Source | Ver |
| --- | --- | --- | --- | --- |
| EI-1 | The system shall provide one command-line program `plugness` with sub-commands for every operator operation listed in 3.2.16. | M | Annex C | D |
| EI-2 | Every CLI command shall support `--json` output with the same fields as the API result. | M | Annex C | C |
| EI-3 | CLI exit codes shall distinguish success, validation failure, usage error, denied by policy, and internal error. | M | Annex C | U |
| EI-4 | Every diagnostic shall have the format `<file>:<line>:<col>  <severity>  <code>`, a message, an optional hint, and a pointer to `plugness explain <code>`. | M | Annex B | U |
| EI-5 | The system shall export JSON Schemas for every resource kind to `.plugness/schema/` so that editors can validate and complete files. | S | Annex B | U |
| EI-6 | The system shall not require a graphical interface for any operation. | M | CON-3 | I |

#### 3.1.2 Hardware Interfaces

None. The system uses the local file system and local inter-process channels only.

#### 3.1.3 Software Interfaces

| ID | Interface | Requirement | Pri | Source | Ver |
| --- | --- | --- | --- | --- | --- |
| EI-10 | Claude Code | The system shall integrate through hooks (`plugness hook claude <event>`), an MCP server entry in `.mcp.json`, a managed block in `CLAUDE.md`, and project-level `.claude/settings.json` entries. | M | Annex C | E, R |
| EI-11 | Codex | The system shall integrate through the App Server protocol (when Plugness starts Codex), a generated project config under `.plugness/generated/codex/`, a managed block in `AGENTS.md`, and an MCP server. | M | Annex C | E, R |
| EI-12 | git | The system shall use git worktrees for workcells and shall record base commits. | M | AC-WCL-2 | E |
| EI-13 | SQLite | The system shall store ledger, trail, queue, approvals, cache, artifact index, knowledge index, usage, and metrics buffer in one SQLite database in WAL mode. | M | Annex E | U |
| EI-14 | MCP | The system shall provide an MCP server with the tools listed in 3.2.16 for agent-facing operations only. | M | Annex C | E |
| EI-15 | OpenTelemetry | The system shall export metrics through OTLP only if the user enables it in a `Watch` resource. | S | AC-WCH-3 | E |
| EI-16 | Backends | The system shall define replaceable interfaces `LedgerStore`, `QueueStore`, `TrailStore`, `ArtifactStore`, `CacheStore`, `SecretStore`, `IndexStore`, `MetricsSink`, `Notifier`, `Scanner`, `Classifier`, `LiveStore`, each with a default implementation. | M | Annex C | C |
| EI-17 | Extensions | The system shall load extensions declared in `plugness_ext/<name>/extension.yaml` and call them through JSON over standard I/O (command or resident). | M | Annex C | E |

#### 3.1.4 Communications Interfaces

| ID | Requirement | Pri | Source | Ver |
| --- | --- | --- | --- | --- |
| EI-20 | The daemon shall accept JSON-RPC 2.0 messages (one per line) over a Unix domain socket (Linux) or a named pipe (Windows). The socket/pipe shall be accessible only to the current user. | M | Annex C | E |
| EI-21 | The IPC protocol shall carry a version number. A mismatched version shall be rejected. | M | Annex C | U |
| EI-22 | The frontend protocol shall be JSON-RPC 2.0 over standard input/output (FR-FEP). | M | Annex C | C |
| EI-23 | The Egress Proxy shall support HTTP and HTTPS `CONNECT` proxying for agent sessions. | M | AC-EGR-1, AC-EGR-7 | E |
| EI-24 | Operator operations shall be reachable on the daemon only with an operator token that is stored outside the workcell. | M | Annex C | E |

### 3.2 Functional Requirements

Verification codes are in Appendix D. Source `AC-xxx-n` keys are the legacy keys of the DR rows (Annex G section 10; Annexes A1–A3).

#### 3.2.1 Configuration Model and Intermediate Representation (IR)

**Resource kinds.** The system shall support 14 resource kinds: `Project`, `Blueprint`, `Policy`, `Shield`, `Brief`, `Check`, `Connector`, `Egress`, `Routes`, `Budget`, `Operations`, `Knowledge`, `Cache`, `Watch`. A 15th kind, `Extension`, declares extension points.

| ID | Requirement | Pri | Source | Ver |
| --- | --- | --- | --- | --- |
| FR-IR-01 | The IR shall contain `irVersion`, `frontend` identity (name, version, binary hash), `inputs` (path and SHA-256 of each source file), `resources[]` (`kind`, `name`, `spec`), and per-value `origin` data. | M | Annex B | U |
| FR-IR-02 | The core shall validate every IR against the `spec` schemas, regardless of which frontend produced it. Unknown keys in `spec` shall be errors. | M | Annex B | U |
| FR-IR-03 | The `kind` and `metadata.name` pair shall be unique in a project. `name` shall be lowercase letters, digits, and hyphens, at most 64 characters. | M | Annex B | U |
| FR-IR-04 | The core shall check `Project.spec.limits`. A resolved value that exceeds a limit shall be an error. The core shall not truncate it. | M | AC-RBL-6, X-08 | U |
| FR-IR-05 | The snapshot ID shall be the SHA-256 of the RFC 8785 canonical JSON of `resources`. `origin` and `frontend` shall not affect it. Equal meaning shall give equal IDs regardless of file order and operating system. | M | AC-RBL-3, AC-FPR-4 | C, P |
| FR-IR-06 | A snapshot shall be immutable. A new configuration shall be a new snapshot. The active snapshot reference shall be replaced atomically after validation, so that no reader sees a partial configuration. | M | Annex B | F |
| FR-IR-07 | Each `spec` field shall carry `x-plugness-mutability` (`immutable`, `tighten`, `free`, `approval`), `x-plugness-apply` (`P1`–`P4`), and where relevant `x-plugness-merge` (`intersect`, `min`, `max`, `stricter`). A field without annotations shall be `immutable`. | M | Annex B | U |
| FR-IR-08 | The core shall run these semantic checks on the IR: PLG-6001 read-only fence with write-required effect (error); 6002 wildcard in `tools` (error); 6003 unreachable policy rule (warning); 6004 `allow` rule with an all-wildcard `argv` (warning); 6005 plaintext secret (error); 6006 link cycle (error); 6007 free SQL or free URL connector argument (error); 6008 Blueprint lowers the required enforcement level below the Project value (error); 6009 unused resource (warning); 6010 `web: on` without `Egress` (error). | M | Annex B | U |
| FR-IR-09 | An irreconcilable conflict shall be a configuration error that names the rules, the target, and the conflicting conditions. File order shall not resolve conflicts. | M | AC-RBL-5 | U |
| FR-IR-10 | The core shall accept IR JSON directly (`--frontend ir`). | S | Annex B | U |
| FR-IR-11 | The core shall store `origin` data in a sidecar file for each snapshot. Every resolved value shall have an origin (layer, source, and key path; plus line/column or subject IRI where the frontend has them). | M | AC-RBL-7 | U |
| FR-IR-12 | The core shall generate JSON Schemas from the resource types. Continuous integration shall fail when stored schemas differ from generated ones. | M | Annex F | I |
| FR-IR-13 | The core shall reject an IR whose `irVersion` is outside its supported range. | M | Annex B | U |
| FR-IR-14 | The core shall evaluate the build pipeline stages 6 (semantic check), 7 (capability check), and 8 (pinning) for every frontend, and report errors with codes in the ranges in Appendix C. | M | AC-RBL-1 | U |
| FR-IR-15 | The core shall provide `ir.query` (filter and reachability queries over the IR) so that audit queries are available to both configuration forms. | S | Annex D2 | U |
| FR-IR-16 | The core shall provide `config.diff` to compare two snapshots or golden images at the IR level. | S | Annex G | U |

#### 3.2.2 Frontend Protocol

| ID | Requirement | Pri | Source | Ver |
| --- | --- | --- | --- | --- |
| FR-FEP-01 | A frontend shall be an executable named `plugness-frontend-<name>` that speaks JSON-RPC 2.0 (line-delimited) on standard I/O. | M | Annex C | C |
| FR-FEP-02 | The core shall call `handshake` first. It shall refuse a frontend whose protocol version or IR version range does not match. | M | Annex C | U |
| FR-FEP-03 | A frontend shall implement `handshake`, `detect`, and `compile`. It may implement `schema`, `fmt`, `migrate`, `init`, `explain`, `packs.list`, `packs.show`, `packs.eject`, and `export`. The core shall report an unsupported optional operation as "not supported by this frontend". | M | Annex C | C |
| FR-FEP-04 | The core shall select a frontend by `--frontend`, or else by `detect`. If zero or more than one frontend finds an entry file, the core shall report an error and shall not guess. | M | Annex C | U |
| FR-FEP-05 | A project shall use exactly one frontend. | M | ADR-013 | U |
| FR-FEP-06 | `frontends.lock` shall record name, version, and per-platform SHA-256 for each frontend. The core shall not run a frontend whose hash differs. | M | Annex C | U |
| FR-FEP-07 | The core shall run a frontend with the project root as working directory, an allow-listed environment, a timeout, and an output-size limit. | M | Annex C | F |
| FR-FEP-08 | A frontend shall not use the network. It shall not import remote content. | M | CON-4, Annex G | I, E |
| FR-FEP-09 | `plugness validate --reproduce` shall compile twice and compare `resources` hashes. A difference shall be error PLG-8101. | S | Annex C | U |
| FR-FEP-10 | Runtime paths (hook, session decision, daemon decision) shall not invoke a frontend. They shall use compiled snapshots only. | M | S-03 | E |
| FR-FEP-11 | If the sources have changed since the snapshot was compiled (by size or modification time), a security-event hook shall deny and tell the user to run `plugness apply`. | M | ADR-012 | E |
| FR-FEP-12 | Frontend failure shall be a configuration error. The core shall not fall back to a stale snapshot silently. | M | Annex E | U |

#### 3.2.3 YAML Frontend (CFG-YAML)

| ID | Requirement | Pri | Source | Ver |
| --- | --- | --- | --- | --- |
| FR-YML-01 | The parser shall read YAML 1.2 core schema as data only. It shall reject aliases, tags, merge keys (`<<`), and duplicate keys. It shall enforce limits on file size, depth, and node count, and shall keep line and column positions. | M | AC-RBL-2, X-07 | U, P |
| FR-YML-02 | The parser shall not panic or loop forever on any input. Fuzzing shall demonstrate it. | M | AC-RBL-8 | P |
| FR-YML-03 | The loader shall find `plugness.yaml` by searching upward from the current directory. It shall read `*.yaml` files from the kind folders under `.plugness/` and from paths in `spec.include`. It shall not search the whole project to guess missing files. | M | Annex D1 | U |
| FR-YML-04 | The loader shall normalize paths, resolve links and junctions, and reject any reference outside the project root. A reference cycle shall be an error. | M | Annex D1, Annex G | P |
| FR-YML-05 | One file may contain several YAML documents separated by `---`. Each shall be a separate resource. | S | Annex D1 | U |
| FR-YML-06 | The loader shall not interpolate environment variables. Secrets shall be `secret://<name>` references. | M | Annex D1 | U |
| FR-YML-07 | The frontend shall validate the envelope (`apiVersion`, `kind`, `metadata`, `spec`) and the surface schema. For an unknown key it shall give a "did you mean" hint. | M | Annex B | U |
| FR-YML-08 | The frontend shall merge in the order: Plugness defaults, packs (in `use:` order), `plugness.yaml`, Blueprint (its packs first), run arguments (`--set key=value`). Maps merge deeply, scalars override, lists replace unless `$append:` or `$prepend:` is given. | M | Annex D1 | U, C |
| FR-YML-09 | `use:` shall give a pack name and an integer version. A missing version shall be an error. The frontend shall record the pack versions and content hashes in `.plugness/packs.lock` and warn when pack content changes. | M | Annex D1 | U |
| FR-YML-10 | The frontend shall ship these packs: `starter`, `readonly`, `code-worker`, `reviewer`, `net-closed`, `shield-basic`. `plugness pack show` shall print a pack and `pack eject` shall copy it into project resources. | M | Annex D1 | U |
| FR-YML-11 | The `starter` pack shall include deny rules for operator sub-commands (`approve`, `deny`, `live`, `control`, `apply`, `serve`, `task accept`) protected by `limits`. | M | Annex C | U |
| FR-YML-12 | The frontend shall support the `rules:` shorthand (`target`, `when`, `apply`, `on_unavailable`) and compile it into `Blueprint`, `Policy`, and `Check` resources. `when` shall be one of `before_assignment`, `before_turn`, `on_input`, `before_tool`, `after_tool`, `on_complete`, `on_period`. `on_unavailable` shall default to `reject_assignment`. | M | AC-RBL-4, X-06 | U |
| FR-YML-13 | Policy conditions shall be structured YAML (`all`, `any`, `not`, `equals`, `in`, `glob`, `matches`). The frontend shall not provide a string expression language. | M | ADR-008 | U |
| FR-YML-14 | The frontend shall provide `init --preset <name>`, `fmt`, `migrate` (plan first, `--write` to change files), `schema`, and `explain`. | M | Annex B | U |
| FR-YML-15 | A new project shall start from two files, at most 20 lines, using a preset. | S | R6 | D |
| FR-YML-16 | The frontend shall write `origin` for every resolved value, including the layer and pack. | M | AC-RBL-7 | U |
| FR-YML-17 | The frontend shall provide the surface-level error stages PLG-1xxx (load), 2xxx (parse), 3xxx (schema), 4xxx (reference), 5xxx (merge). | M | AC-RBL-1 | U |
| FR-YML-18 | The frontend shall support multiple Domains (monorepo) declared in `Project.spec.domains` with `paths`. | M | A-14, AC-DOM-1 | U |
| FR-YML-19 | Pack changes shall pass all scenarios. A change to `readonly`, `net-closed`, or `shield-basic` shall add a denial scenario. | S | Annex F | I |

#### 3.2.4 Ontology Frontend (CFG-ONT)

| ID | Requirement | Pri | Source | Ver |
| --- | --- | --- | --- | --- |
| FR-ONT-01 | The frontend shall read Turtle files (JSON-LD may be supported) from the entry file `plugness.onto.ttl`. | M | Annex D2 | U |
| FR-ONT-02 | Imports shall resolve only through a local catalog. Remote IRIs and remote `@context` shall be errors. | M | CON-4 | U |
| FR-ONT-03 | The frontend shall ship vocabulary modules for core, capability, policy, enforcement, and operations concepts. Every configuration setting of every component in 3.2.8–3.2.12 shall have a vocabulary concept. | M | S-08 | I |
| FR-ONT-04 | The frontend shall validate structure with SHACL shapes before inference. Resources shall be named IRIs. Blank nodes shall be used only for value objects. | M | Annex D2 | U |
| FR-ONT-05 | The frontend shall compile every one of the 14 kinds to the same `spec` shapes as the YAML frontend. For all scenarios, equal meaning shall give an equal IR. | M | S-05, S-09 | C |
| FR-ONT-06 | Inference shall use a fixed rule profile: RDFS-level axioms and a fixed set of Plugness rules, run forward to a fixed point with triples processed in sorted order. | M | ADR-014 | U, P |
| FR-ONT-07 | A construct outside the profile in a policy or target position shall be an error. In a vocabulary-definition position it may be ignored with a warning. The frontend shall not ignore unsupported constructs silently in an authoritative position. | M | Annex D2 | U |
| FR-ONT-08 | Every inferred value shall carry a `derivation` (rule ID and premises) in its origin. | M | Annex D2 | U |
| FR-ONT-09 | The frontend shall support class-level rules ("every tool of class C is decided D") and ground them into concrete policy rules per Blueprint. | S | Annex D2 | U |
| FR-ONT-10 | Policy rule order shall be deterministic: explicit `priority`, then decision strictness (`deny`, `ask`, `allow`), then target specificity, then rule IRI. | M | ADR-015 | U, C |
| FR-ONT-11 | The frontend shall allow user-defined invariants as SHACL constraints. A violation shall be a compile error that names the node. | S | Annex D2 | U |
| FR-ONT-12 | The frontend shall provide `init` with profiles equivalent to the YAML packs (`starter`, `readonly`, `code-worker`, `reviewer`, `net-closed`, `shield-basic`), `explain` (with derivations), and a read-only SPARQL `query` over the source graph and inferred graph. | S | Annex D2 | U |
| FR-ONT-13 | Output shall be deterministic. Blank nodes shall be canonicalized, IRIs sorted, and triples ordered before projection. | M | D1 | P |
| FR-ONT-14 | Diagnostics shall give at least file and subject IRI. They should give line numbers. | S | Annex D2 | U |
| FR-ONT-15 | Inference shall not take part in runtime decisions. It shall only produce IR. | M | S-01 | I |

#### 3.2.5 Golden Image, Diff, and Conversion

| ID | Requirement | Pri | Source | Ver |
| --- | --- | --- | --- | --- |
| FR-GLD-01 | `plugness freeze` shall compile the project and write a golden image file `.plugness/golden/<id>.json`. The image shall hold the resolved IR, pack lock, frontend lock, and host capability manifest version, and shall be addressed by SHA-256. | M | Annex C | U |
| FR-GLD-02 | A golden image shall be self-contained. It shall include the content of every pack it uses. | M | Annex C | U |
| FR-GLD-03 | `plugness run --golden <id>` shall use the image and shall not read source files. | M | Annex C | E |
| FR-GLD-04 | `plugness golden verify` shall recompile the sources and compare. A difference shall be reported as drift. | M | Annex C | U |
| FR-GLD-05 | The golden ID shall be part of the Run Fingerprint. | M | New | U |
| FR-CNV-01 | `plugness convert --to <frontend> --out <dir>` shall compile the current project to IR and call the target frontend's `export`. | M | ADR-017 | E |
| FR-CNV-02 | A converted project, when compiled, shall give the same `resources` (same snapshot ID) as the source project. | M | Annex C | C |
| FR-CNV-03 | The converted project shall be written in expanded form. Pack references, shorthand rules, `$append:`, and class-level rules are not restored. The output shall note the origin in comments. | M | Annex C | I |
| FR-CNV-04 | Conformance tests shall include the round trip `A → IR → B files → IR′` with `IR = IR′` (ignoring `origin`) for all scenarios, in both directions. | M | Annex C | C |
| FR-CNV-05 | Conversion shall not require a direct converter between frontends. | S | ADR-017 | I |

#### 3.2.6 Reader (RDR)

| ID | Requirement | Pri | Source | Ver |
| --- | --- | --- | --- | --- |
| FR-RDR-01 | The Reader shall implement six operations: `role`, `effective_config`, `provenance`, `run_config`, `diagnostics`, `list`. | M | AC-RDR-1 | U |
| FR-RDR-02 | The Reader and the build pipeline shall use the same snapshot and the same condition evaluator. | M | AC-RDR-2 | C |
| FR-RDR-03 | Responses shall include `status` (`ok`, `partial`, `error`), `snapshot_id`, `complete`, `diagnostics`, and `runtime_application`. | M | Annex E | U |
| FR-RDR-04 | Error causes shall be `absent`, `config_error`, `access_denied`, `reader_failure`. A failure shall not become an empty list. | M | AC-RDR-3 | U |
| FR-RDR-05 | If task conditions are insufficient, evaluation shall return `pending`. The Reader shall not guess applicability. | M | AC-RDR-4 | U |
| FR-RDR-06 | `runtime_application` shall be `enforced` only when the host or the Trail confirms it. Other values: `not_checked`, `declared_only`, `unsupported`. | M | AC-RDR-5 | U, E |
| FR-RDR-07 | Secrets shall be returned as `secret://` references or masks. | M | AC-RDR-6 | U |
| FR-RDR-08 | A query shall not call tools, run commands, or fetch remote data. | M | AC-RDR-7 | U, P |
| FR-RDR-09 | Library, CLI, MCP, and daemon shall give the same response for the same request. | M | AC-RDR-8 | C |
| FR-RDR-10 | A started run shall read its own snapshot. `latest` queries shall re-check sources and retry a bounded number of times, then return `reader_failure`. | M | Annex E | U |
| FR-RDR-11 | The system shall measure first load, repeated query, and after-change query latency, file reads, and returned size. It shall not claim improvement without measurements. | S | AC-RDR-9 | M |

#### 3.2.7 Session Lifecycle and Decision Pipeline

| ID | Requirement | Pri | Source | Ver |
| --- | --- | --- | --- | --- |
| FR-SES-01 | A session start shall follow these steps in order, and later steps shall not run if an earlier step fails: (1) check snapshot, Blueprint, Domain; (2) compute plan from capability manifest; (3) measure enforcement level; (4) compute Fingerprint; (5) claim the task; (6) create the Workcell; (7) render and validate the Brief; (8) start proxy, gateway, broker; (9) start the host; (10) receive the loaded tool list; (11) compare it with the Blueprint; (12) move to `running`; (13) run turns; (14) Output Check then Output Shield; (15) store artifacts and set the task state; keep the Workcell until the task is terminal (`done`, `failed`, or `cancelled`), then clean it (ADR-024). | M | Annex E | E |
| FR-SES-02 | Failures in steps 6–8 shall set the task to `failed` (`setup_failed`) and release resources in reverse order. Failures in steps 9–11 shall set `failed` (`host_start_failed` or `tool_mismatch`) and stop the host process. | M | Annex E | F |
| FR-SES-03 | A session shall not change its start values (Domain, Blueprint, Brief, Workcell, index version, snapshot ID). | M | Annex E | U |
| FR-SES-04 | For headless use, the first hook call shall attach the session: confirm the session ID, run steps 1–4, create the ledger task with `origin: host`, and skip steps already done by the host. If the measured level is below the required level, every call shall be denied. | M | Annex E, X-04 | E |
| FR-DEC-01 | The decision function shall have the form `decide(snapshot, live_view, request, extension_results, clock) → decision`. | M | Annex E | U |
| FR-DEC-02 | A decision shall evaluate these stages in order and stop at the first deny: (0) stop flag; (1) Domain match; (2) Tool Port and Fence; (3) Web Gate; (4) delegation table and Link; (5) first matching rule in start and Live Policy (no match = deny); (6) extension results combined; (7) Shield flag raises the level. | M | Annex E | U, C |
| FR-DEC-03 | The strictness order shall be `deny > ask > allow`. The combining function shall be commutative and associative. | M | Annex E, AC-POL-8 | P |
| FR-DEC-04 | A Shield "suspicious" flag shall raise `allow` to `ask` for write and execute tools in the same turn when `Shield.on_flag` is `ask`; `mark` (default) shall only record it; `deny` shall deny. | S | Annex E | U |
| FR-DEC-05 | Each decision shall be recorded with: `domain`, `session`, `role`, `host`, `phase`, `tool`, `input_digest`, `snapshot_id`, `live_revision`, `stages`, `rule_id`, `extension_results`, `decision`, `reason`, `time`. Raw input shall not be recorded unless retention is set to `full`. | M | Annex E | U |
| FR-DEC-06 | The record shall be written before the decision is returned. If the write fails, the result shall be deny. | M | D6, AC-TRL-7 | F |
| FR-DEC-07 | The result shall be deny when: the snapshot is missing or invalid; Live Config is corrupt (reason `live_corrupt`); Live Config reads fail after bounded retries; an extension times out; the shell parser cannot understand the syntax and no other rule applies. | M | Annex E | F |
| FR-DEC-08 | The decision shall come out the same in library, CLI, headless hook, and daemon modes for the same input (conformance vectors). | M | Annex E | C |

#### 3.2.8 Space and Relations

Milestones: DOM M1/M1b; WCL, TPT M2; HDL, DSP, LNK, HUB M4; WEB, EGR, PCN M5.

| ID | Requirement | Pri | Source | Ver |
| --- | --- | --- | --- | --- |
| FR-DOM-01 | Starting a session shall require a Domain ID. If it is missing or not declared, the session shall not start. | M | AC-DOM-1 | U, C |
| FR-DOM-02 | Every resource shall carry a Domain ID: workcell, trail record, ledger row, artifact key, cache key, queue message. | M | AC-DOM-2 | U, P |
| FR-DOM-03 | The decision shall check "request Domain = target Domain" first. A mismatch shall deny without evaluating other rules. | M | AC-DOM-3 | U, C |
| FR-DOM-04 | A Domain shall not change during a session. Storage APIs shall not be callable without a `domain` argument. | M | AC-DOM-4, 5 | U |
| FR-DOM-05 | In headless mode, if the Domain cannot be determined, the Project default Domain shall be used. If none exists, all calls shall be denied. | M | AC-DOM-6 | E |
| FR-WCL-01 | The workcell path shall be `{workcell_root}/{domain}/{task_id}`. | M | AC-WCL-1 | U |
| FR-WCL-02 | The default workcell shall be a git worktree at the base commit from the Brief. If the target is not a git repository, a directory-copy mode shall be used and recorded in the Fingerprint. | M | AC-WCL-2, 3 | E |
| FR-WCL-03 | Cleanup shall save the diff to the Artifact Store first, then delete the workcell. If saving fails, deletion shall not occur. | M | AC-WCL-4 | F |
| FR-WCL-04 | The workcell path and base commit shall not change during a session. | M | AC-WCL-5 | U |
| FR-WCL-05 | Path validation shall reject or safely handle `..`, symbolic links, Windows junctions, reserved names (e.g., `CON`), and over-long paths. | M | AC-WCL-6 | P |
| FR-TPT-01 | `Blueprint.tools` shall be an explicit array. Wildcards shall be rejected. | M | AC-TPT-1 | U |
| FR-TPT-02 | After the host starts, the loaded tool list shall be compared with the Blueprint. A difference shall stop the session. | M | AC-TPT-2 | E, R |
| FR-TPT-03 | For Codex, each session shall use its own config directory and shall not read user-global settings. | M | AC-TPT-3 | E |
| FR-TPT-04 | The tool list shall not change during a session. A tool shall be turned off by tightening Policy. | M | AC-TPT-4 | U |
| FR-TPT-05 | In headless mode, the pre-tool decision shall deny calls to tools outside the Port. | M | AC-TPT-5 | E |
| FR-HDL-01 | A Handle shall match the form `name@domain` (validated by a regular expression). | M | AC-HDL-1 | U |
| FR-HDL-02 | The Handle→session mapping shall be stored in the Ledger and updated by compare-and-set. A Handle shall have at most one active session. | M | AC-HDL-2–4 | P, F |
| FR-DSP-01 | Each sub-agent shall have a fixed allowed-tool set. The pre-tool decision shall check delegation targets against the delegation table on each delegation, reading Live Config each time. | M | AC-DSP-1, 2, 5 | U, E |
| FR-DSP-02 | When the task type is clear, Plugness shall call the sub-agent directly. It shall not leave the choice to a model. For Codex, a "task type → thread settings" table shall start threads. | M | AC-DSP-3, 4 | E |
| FR-WEB-01 | Web access shall be off by default. When on, all requests shall pass the Egress Proxy and all responses shall pass the Input Shield. | M | AC-WEB-1, 2 | U, E |
| FR-WEB-02 | Off→on shall be immutable in a session. On→off is a tightening: Claude shall deny at P1 by hook; Codex shall resume with a network-off sandbox at P2. `web: on` shall require an `Egress` reference. | M | AC-WEB-3, 4 | E, R |
| FR-EGR-01 | Plugness shall start a local proxy for each session and put its address in the session environment. | M | AC-EGR-1 | E |
| FR-EGR-02 | Enforcement levels L0–L3 shall be measured by `doctor` and at session start. If the measured level is below the required level, the session shall not start. | M | AC-EGR-2, 3 | M, E |
| FR-EGR-03 | A request to a host that is not on the allow list shall get HTTP 403. Every request shall be recorded in the Trail. | M | AC-EGR-4 | E |
| FR-EGR-04 | The effective allow list shall be start ∩ Live. The effective size limit shall be the min. The proxy shall read Live Config on every request (P1). | M | AC-EGR-5 | U, E |
| FR-EGR-05 | Requests to private, loopback, and link-local addresses shall be blocked by default. The address shall be checked again after DNS resolution. | M | AC-EGR-6 | P, E |
| FR-EGR-06 | For HTTPS, the decision shall use the target host and port of the `CONNECT` tunnel. The proxy shall not intercept TLS by default. | M | AC-EGR-7 | E |
| FR-PCN-01 | The connector framework shall enforce an input JSON Schema per tool, a fixed query with bound parameters, a returned-field allow list, and a result-size limit. It shall reject free-SQL and free-URL arguments. | M | AC-PCN-1–3 | U, P |
| FR-PCN-02 | Declarative connector types `sql`, `http`, `command`, `file` shall work with no code. Type `mcp` shall point at an external MCP server. | M | AC-PCN-8 | U, E |
| FR-PCN-03 | The framework shall record input, output, and errors in the Trail, and pass results through the Input Shield. Connector code hashes shall go in the Fingerprint. | M | AC-PCN-4, 6 | U, E |
| FR-PCN-04 | Write tools shall accept an idempotency key. A repeated call with the same key shall return the same result. | M | AC-PCN-7 | F |
| FR-PCN-05 | Tool lists and schemas shall be immutable. The returned-field allow list and size limit may only be tightened. The framework shall read Live Config on every call. | M | AC-PCN-5 | U, E |
| FR-LNK-01 | A Link shall be directed (`caller → callee`). The call chain shall travel in the message. A repeated Handle in the chain shall be denied. Input and output shall be validated by schema. | M | AC-LNK-1–3 | U, P |
| FR-LNK-02 | Link allow lists and depth limits may only be tightened (P1). A cycle in the Link graph shall be reported at configuration time (PLG-6006). | M | AC-LNK-4, 5 | U |
| FR-HUB-01 | The Hub queue shall sit behind the `QueueStore` interface. The default shall be SQLite. | M | AC-HUB-1 | U, C |
| FR-HUB-02 | The message schema shall be `from`, `to`, `task_id`, `type`, `payload`, `chain`, fixed per Plugness version. The Hub shall route by table only and shall not use a model. | M | AC-HUB-2, 3 | U |
| FR-HUB-03 | A message that fails schema validation shall go to a dead-letter queue. | M | AC-HUB-4 | U, F |
| FR-HUB-04 | Delivery shall be at least once. Receivers shall remove duplicates by `message_id`. When the queue length limit is reached, new messages shall be rejected (backpressure). | M | AC-HUB-6 | F, P |
| FR-HUB-05 | Routing table changes shall take effect from the next message (P3). | M | AC-HUB-5 | E |

#### 3.2.9 Boundary and Authority

Milestones: FNC, POL M2; ISH, OSH, CRB M5.

| ID | Requirement | Pri | Source | Ver |
| --- | --- | --- | --- | --- |
| FR-FNC-01 | The Fence shall be applied at session start through host options. It shall not change in a session. Tightening during a session shall be done by Policy. | M | AC-FNC-1, 4 | E, R |
| FR-FNC-02 | For Codex, the sandbox mode shall be passed as an option and confirmed by measurement. A Blueprint may require L3. If the measured level is lower, the session shall not start. | M | AC-FNC-2, 3 | M, R |
| FR-POL-01 | A rule shall have a tool, an argument pattern, and a decision (`allow`, `ask`, `deny`). The first matching rule shall apply. If no rule matches, the result shall be deny. There shall be no way to set an allow default. | M | AC-POL-1, 2 | U, C |
| FR-POL-02 | Match keys shall include `argv` (tokens: literal, `*`, `**`, `{any: [...]}`), `path` (`within` or `glob`, after normalization), `url`, `arg` (JSON pointer with `equals`, `in`, `matches`), and `all`, `any`, `not`. Regular expressions shall be non-backtracking. | M | Annex B | U |
| FR-POL-03 | Shell commands shall be parsed into tokens. A syntax the parser does not understand shall not match an `argv` rule, and the final decision shall be deny or ask. | M | AC-POL-3, 4 | U, P |
| FR-POL-04 | Extensions shall run under the extension contract: the final decision is the strictest of rule and extension decisions; a timeout, crash, or malformed answer is deny; an extension cannot relax a decision. | M | AC-POL-5, Annex C | U, F |
| FR-POL-05 | Start Policy and Live Policy shall both be evaluated. The stricter result shall apply. Relaxation shall take effect at the next session (P4). | M | AC-POL-7 | U, C |
| FR-POL-06 | For Codex, when argument-level control is required, `plan` shall propose turning off the shell tool and providing the actions as Private Connectors. | M | AC-POL-6 | U |
| FR-POL-07 | The decision record shall hold the snapshot ID, revision, matched rule ID, and extension answers. | M | AC-POL-9 | U |
| FR-POL-08 | PowerShell commands shall be tokenized. Unsupported syntax shall follow FR-POL-03. POSIX sh/bash and cmd shall also be handled. | M | AC-POL-10, Annex C | P |
| FR-ISH-01 | The Input Shield shall wrap external data in fixed delimiters with a source tag. It shall check all of: user requests, tool results, retrieval results, and messages from other agents. | M | AC-ISH-1, 6 | U, E |
| FR-ISH-02 | Rule checks shall cover pattern lists, size limits, and allowed MIME types. A classifier shall only give a score; the decision shall use a fixed threshold. A classifier error shall block. | M | AC-ISH-2, 3 | U, F |
| FR-ISH-03 | For Codex, user input shall be checked before `run`. Tool results shall be checked by the connector framework. | M | AC-ISH-4 | E |
| FR-ISH-04 | Rule additions and block thresholds may only be tightened (P1). The result (pass, flag, block) shall be written to the Trail. | M | AC-ISH-5, 7 | U |
| FR-OSH-01 | Built-in scanners shall be: comparison with secret values held by the broker, and PII regular expressions. External scanners shall connect as backends and have their versions in the Fingerprint. | M | AC-OSH-1, 2 | U, C |
| FR-OSH-02 | The diff file list shall be compared with allowed change paths. Any violation shall block delivery. Rules and paths may only be tightened. If content changes after a check, it shall be checked again. | M | AC-OSH-3–6 | E, U |
| FR-CRB-01 | Secret values shall go only to the Private Connector process. The agent session environment shall be built from an allow list. | M | AC-CRB-1, 2 | E, U |
| FR-CRB-02 | The connector→secret mapping shall be defined in the Blueprint and shall be immutable. Key rotation shall be free: the connector shall get the value from the broker on every call. | M | AC-CRB-3, 4 | U, E |
| FR-CRB-03 | Secret values shall not appear in Working Context, Trail, logs, or error messages. They shall be masked before recording. The default backend shall be environment variables and files; keychains connect through an adapter. | M | AC-CRB-5, 6 | P, E, C |

#### 3.2.10 Request and Execution

Milestones: BPT, BRF, CLS M1/M1b; INS, OCK M2; RTR, DSC, RCH, SCL M4.

| ID | Requirement | Pri | Source | Ver |
| --- | --- | --- | --- | --- |
| FR-BPT-01 | A Blueprint shall define role, instructions, class, tools, fence, policy/shield/check/budget references, handle, web, delegation table, links, secret mapping, shared paths, knowledge, cache, required levels, and Domains. | M | Annex B | U |
| FR-BPT-02 | The merged result shall be stored in the session record. A Blueprint hash shall be computed and used as the identity of the session. | M | AC-BPT-1, 2 | U, C |
| FR-BPT-03 | For Claude, the load scope shall be stated explicitly so that local user settings are blocked. For Codex, `config.toml` and `AGENTS.md` shall be generated from the Blueprint. | M | AC-BPT-3, 4 | E, R |
| FR-BPT-04 | Schema validation and host option generation shall be done by Plugness. | M | AC-BPT-5 | U |
| FR-BRF-01 | A Brief shall be generated from a fixed template and variables. The template engine shall only have conditionals and loops and shall not run code. | M | AC-BRF-1, Annex A2 | U |
| FR-BRF-02 | Required fields `task_id`, `goal`, `done_criteria`, `base_commit` shall be validated. A missing field shall fail rendering. | M | AC-BRF-2 | U |
| FR-BRF-03 | The rendered Brief shall be saved to the session record and session file. It shall be immutable; a goal change needs a new session. Steering shall be a separate block. | M | AC-BRF-3, 4 | U |
| FR-CLS-01 | A Class shall be a named preset: model, reasoning effort, maximum turns. Plugness shall count maximum turns in the turn loop, separate from host options. | M | AC-CLS-1, 2 | U, E |
| FR-CLS-02 | Changes to model and effort shall be of grade "approval" (P2). Maximum turns may only be reduced (P2). | M | AC-CLS-3, 4 | E, R |
| FR-INS-01 | The runner shall start a session from Blueprint and Brief. It shall fix inputs (Fingerprint), boundary (Fence, Policy), and verification (Output Check). The guarantee is "results always within the same boundary", not "same result". | M | AC-INS-1, 2 | E |
| FR-INS-02 | Run state shall change only through Agent Control. Host process exit shall be detected and the attempt end shall be written to the Ledger. | M | AC-INS-3, 4 | E, F |
| FR-RTR-01 | The Intent Router shall pick a Blueprint by priority: (1) the request field `task_type`; (2) the keyword table; (3) model classification with enum output. A value outside the enum shall go to a human-review queue. The choice and its basis shall be recorded. Routing rules shall be free to change (P3). | M | AC-RTR-1–5 | U, F, E |
| FR-DSC-01 | A claim shall be an atomic update (a write-lock transaction in SQLite). The lease time shall be fixed at claim time. An expired lease shall return the task to `queued`. | M | AC-DSC-1–3 | P, F |
| FR-DSC-02 | The concurrency limit shall be free to change (P3, next claim); a lease already granted is immutable. | M | AC-DSC-4 | E |
| FR-DSC-03 | The Dispatcher shall not look at request content. Start conditions shall come from the delegated operating policy in `Operations`. Every automatic start shall record the policy ID. | M | AC-DSC-5 | U |
| FR-RCH-01 | The cache key shall be a hash of the Blueprint hash, normalized input, data version, and Plugness version. The cache shall apply only to read-only tasks. | M | AC-RCH-1, 2 | U, C |
| FR-RCH-02 | The order of system prompt and tool list shall be fixed to help host prompt-cache hits. TTL shall be free to change (P3). `plugness cache purge` shall invalidate. | S | AC-RCH-3, 4 | U, E |
| FR-SCL-01 | Target count = `min(max, ceil(queue length / k))`. If no events occur for N minutes, the session shall be stopped and the task re-queued. At the retry limit, the task shall become `failed`. | M | AC-SCL-1–3 | U, P, F |
| FR-SCL-02 | A stop shall be a termination request. The task shall not become `cancelled` before termination is confirmed. A late result shall not be merged automatically. Parameters shall be free to change (P3, next cycle). | M | AC-SCL-4, 5 | F, E |
| FR-OCK-01 | Format shall be validated with JSON Schema. Function shall be judged by the exit code of a check command run in the workcell with a fixed timeout. The result shall be `pass`, `fail`, or `error`. An `error` shall not be treated as `pass`. | M | AC-OCK-1, 2, 6 | U, E |
| FR-OCK-02 | No-progress detection shall stop the run when the same tool and arguments repeat N times, or the diff does not change for N turns. | M | AC-OCK-3 | U, P |
| FR-OCK-03 | The completion condition and check command shall be immutable. Retry limit and N may only be tightened (P1, next check). The result shall be linked to the artifact version in the Trail; this record is the evidence for acceptance. | M | AC-OCK-4, 5 | U |

#### 3.2.11 Information and Memory

Milestones: WKC, SVL, ART, LDG M2; SWS M4; KIX M5.

| ID | Requirement | Pri | Source | Ver |
| --- | --- | --- | --- | --- |
| FR-WKC-01 | After compaction, Plugness shall re-inject a fixed block with the Brief, the Ledger task summary, and active Steering. The block shall use the form `<plugness-directive rev="r">` and be distinct from data blocks. Compaction criteria are immutable; Steering inside the block follows Agent Control (P2). | M | AC-WKC-1–3 | E, U |
| FR-SVL-01 | Resume shall always use the session ID stored in the Ledger. A git commit shall be made in the workcell at the end of each step. The host session file location shall be set to a per-session directory. | M | AC-SVL-1–3 | E, F |
| FR-SVL-02 | A hand-off file `handoff.md` shall be updated at each step. | M | AC-SVL-4 | U |
| FR-SWS-01 | The shared area shall be read-only. Each agent shall write only in its own sub-directory. Shared notes shall be append-only. Access rights shall be immutable. | M | AC-SWS-1–3 | E, U |
| FR-ART-01 | The artifact key shall be `{domain}/{task_id}/{name}`. Upload shall be done by Plugness code in the Delivery step; agents shall not write directly. A checksum shall be stored and verified on read. | M | AC-ART-1–3 | U, E, F |
| FR-ART-02 | An artifact shall be immutable after writing. A new version shall use a new key suffix (`@v2`). The default backend shall be a local directory. | M | AC-ART-4, 5 | U, C |
| FR-LDG-01 | The Ledger state machine shall have states `queued`, `claimed`, `running`, `waiting`, `checking`, `reconcile`, `cancelling`, `done`, `failed`, `cancelled`, with the transitions in 3.4.3. A transition not defined shall be rejected. Transitions shall be transactions executed by Plugness. | M | AC-LDG-1, 2, 6, ADR-006 | U, P, F |
| FR-LDG-02 | An agent shall only call the "report done" tool. The transition to `done` shall happen only when Output Check is `pass` and a valid acceptance exists (Main Agent `plugness_accept` or operator `task accept`, or `Check.auto_accept: true` recorded as delegated policy). | M | AC-LDG-3, Annex E | E |
| FR-LDG-03 | The Ledger shall provide read-only MCP tools. The default backend shall be SQLite. | M | AC-LDG-4, 5 | E, C |
| FR-KIX-01 | The index version at session start shall be fixed for the session. Search parameters shall be fixed in the Blueprint. Results shall include document ID and version and pass through the Input Shield. A new index version shall apply from the next session. | M | AC-KIX-1–4 | U, E |
| FR-KIX-02 | The default shall be SQLite FTS5 keyword search. Vector and hybrid search shall connect through the `IndexStore` adapter. Each chunk shall keep its source location (file, line range). `plugness knowledge build` shall build the index from sources declared in `Knowledge`. | M | AC-KIX-5–7 | C, U, E |

#### 3.2.12 Observation and Intervention

Milestones: TRL M2; CTL, ATT, BUD M4; WCH M5.

| ID | Requirement | Pri | Source | Ver |
| --- | --- | --- | --- | --- |
| FR-WCH-01 | Metric names and units shall be fixed per Plugness version. Alarms shall use fixed threshold rules; thresholds shall be free to change (P3). | M | AC-WCH-1, 2 | U, E |
| FR-WCH-02 | Metrics shall be labelled by Domain, Blueprint, and session. They shall include latency, tokens, cost, success rate, and decision distribution. OpenTelemetry export shall be opt-in. | M | AC-WCH-3, 4 | U, E |
| FR-TRL-01 | The Trail shall be append-only and hash-chained. `plugness trail verify` shall verify the chain. Each record shall hold the Live Config revision. Secrets shall be masked before recording. | M | AC-TRL-1, 2, 4, 6 | U, F, P |
| FR-TRL-02 | For Claude, the Trail shall record at `PreToolUse` before allowing. For Codex, host events shall be recorded after execution; pre-call records exist only on paths Plugness decides (approval, connector). If recording fails, the call shall not be allowed. | M | AC-TRL-3, 5, 7 | E, F |
| FR-CTL-01 | Commands shall be `stop`, `pause`, `resume`, `steer`, `change-class`. A command shall be written to the Trail and Live Config first, then applied. The issuer shall be checked against `Project.control.allow`. | M | AC-CTL-1, 2, 7 | U, F |
| FR-CTL-02 | `stop` (P1) shall deny every later tool decision and ask the host to stop. A `stopping` state shall show until termination is confirmed. `pause` (P2) shall not start the next turn. `steer` (P2) shall be added before the next input and to the re-injection block. `change-class` (P2) shall follow the approval grade rules. | M | AC-CTL-3–6, 8 | E |
| FR-ATT-01 | An `ask` decision shall create an approval request. The request shall time out to deny. The result shall be written to the Trail. Timeout shall be free to change (P1, next request). | M | AC-ATT-1–3, 5 | E, F, U |
| FR-ATT-02 | `plugness approve\|deny <request>` and a library callback shall be provided. An approval shall be valid for one request only. A session-wide approval shall be created by adding a Policy rule explicitly. Notification shall go through the `Notifier`, default standard output. | M | AC-ATT-4, 6, 7 | E, U, C |
| FR-ATT-03 | The system shall expose a `residual_risk: self_approval` mark in `doctor` when an agent could reach operator commands (see NFR-SEC-07). | M | Annex C | M |
| FR-BUD-01 | After each turn the system shall compute cumulative cost as usage × price table. When a limit is reached, the next turn shall not start and the Scaler shall stop new claims. The price table version shall be in the Fingerprint. | M | AC-BUD-1–3 | U, P, E |
| FR-BUD-02 | Limits shall apply per session, task, Domain, and day. The lowest limit applies first. Tightening applies at P2. Raising needs approval (P2). | M | AC-BUD-4, 5 | P, E |
| FR-BUD-03 | Budget exhaustion is not completion. The task shall go to `waiting` or `failed` with reason `budget_exhausted`. If the host gives no usage, the system shall record `usage_unknown` and use a conservative estimate that is not shown as measured. | M | AC-BUD-6, 7 | U |

#### 3.2.13 Live Config (LIV) and Run Fingerprint (FPR)

| ID | Requirement | Pri | Source | Ver |
| --- | --- | --- | --- | --- |
| FR-LIV-01 | Live Config shall be stored under `.plugness/live/` at Domain and session scope; session values take precedence. Each change shall get a monotonically increasing revision. | M | AC-LIV-1, 2 | U, P |
| FR-LIV-02 | A change request shall be validated against the Live Schema. A change to an `immutable` field shall be rejected. A relaxation beyond the start value shall be rejected with a reason; revert within the start range shall be allowed. | M | AC-LIV-3, 8 | U |
| FR-LIV-03 | Writes shall be atomic: write a temporary file, then rename or replace, with inter-process locking. On Windows, writes shall succeed while another process reads, with bounded retry. | M | AC-LIV-4, 9 | F |
| FR-LIV-04 | The effective value shall be computed by field: sets by intersection, upper limits by min, lower limits by max, decisions by the stricter. | M | AC-LIV-5 | P, C |
| FR-LIV-05 | The system shall not use file watching. Each decision shall read Live Config directly and use exactly one snapshot. A validated change shall be written to the Trail as `config_change`. | M | AC-LIV-6, 7 | U |
| FR-FPR-01 | The Fingerprint shall hold: Plugness version, driver version, host binary version, Blueprint hash, merged config hash, extension code hash, Live Config revision at start, `brief_hash` (SHA-256 of the canonical JSON of the Brief template hash and the Brief values, computed at start step 4; ADR-035); operating system and architecture, schema and resolver versions, price table version, scanner version, workcell mode and base commit, knowledge index version, `launched_by`, capability manifest version, measured enforcement level, frontend identity, golden ID. | M | AC-FPR-1, 2, FR-GLD-05 | U |
| FR-FPR-02 | The Fingerprint shall be canonical JSON hashed with SHA-256 and be independent of item order. Every session shall have one; a headless session shall write it at the first hook call. | M | AC-FPR-3, 4 | C, E |

#### 3.2.14 Host Integration

| ID | Requirement | Pri | Source | Ver |
| --- | --- | --- | --- | --- |
| FR-HST-01 | `plan --host <h>` shall compare required and achievable enforcement levels per component against the host capability manifest and print the files that `apply` would write. | M | Annex C | E |
| FR-HST-02 | `apply --host <h>` shall back up target files to `.plugness/state/backups/`, show the change, ask for confirmation (skippable with `--yes`), change only parts with the managed marker, record file hashes in `.plugness/state/applied.json`, and be idempotent. It shall write nothing outside the project. `drift` shall compare recorded hashes with files. | M | Annex C, ADR-005 | E, U |
| FR-HST-03 | For Claude Code, the system shall map host events to Plugness handling: session start (fingerprint, Domain, Brief); `UserPromptSubmit` (Input Shield, Steering); `PreToolUse` (Trail first, then the decision pipeline); `PostToolUse` (Input Shield on results, partial Output Shield, Trail, usage); `Stop` (Output Check, block stopping on failure up to the retry limit); compaction (re-injection). | M | Annex C | E, R |
| FR-HST-04 | For Codex started by Plugness, the system shall answer command and file-change approval requests with the decision pipeline (`allow` approve, `deny` refuse, `ask` Human Attach), record item and turn events after execution, check user input before each turn, run Output Check at turn completion, and use `turn/interrupt` for stop. | M | Annex C | E, R |
| FR-HST-05 | For Codex sessions that the user starts directly, the system shall bring them under the same guarantees as Plugness-started sessions through the launcher and generated profile (FR-HST-11). `plan` shall name the mechanism used for each control. `plan` shall not count a control as available if it only relies on the model following instructions. | M | Annex C | E, R |
| FR-HST-06 | In headless mode, security-event hooks shall be fail-closed: a timeout, error, unreachable daemon with failed direct call, or missing or invalid snapshot shall deny. The denial message shall carry a code (e.g., `PLG-9001`). Observation-only events may be fail-open only if `Project.spec.hooks.observe_fail_open` is true. | M | ADR-007, Annex C | E, F |
| FR-HST-07 | `doctor` shall report declared and measured enforcement levels separately. `doctor --probe` shall test forbidden writes, commands, and URLs on a temporary workcell and report each control as `measured`, `failed`, or `declared_only`. | M | Annex C, AC-EGR-2 | M |
| FR-HST-08 | Host capability shall be data in versioned manifests (`hosts/*.yaml`) bundled with the executable. | M | Annex G | I |
| FR-HST-09 | Each hook call shall be independent. Shared state shall be in SQLite and Live Config files. A hook shall have no side effect other than Trail writes. | M | Annex C | U |
| FR-HST-10 | Every component in Appendix A shall meet its acceptance criteria in all four usage modes and with both hosts, at the guarantee stated in Section 3.2. Where a host lacks a native mechanism, Plugness shall supply one (Appendix B.2, B.3). A control that fails its probe shall be reported as failing. A Blueprint that requires a failing control shall not run. | M | B.1; revises the ◐/○ cells of the original component catalog | E, R, M |
| FR-HST-11 | `plugness apply --host <h>` shall generate a launcher (a shim placed first on `PATH`, and the equivalent `plugness run --host <h>`) that starts the host through the Plugness integration: for Codex the App Server client with a Plugness-managed config directory; for Claude the Plugness-configured settings and, where required, the Agent SDK callback path. A session started through the launcher shall have the same guarantees as a session started by `plugness run`. | M | New (B.1 rule 3) | E, R |
| FR-HST-12 | The system shall detect host sessions that run in a project without a Plugness attach record. For Claude, the first hook call attaches the session; a hook call that arrives without an attach shall be denied. For Codex, `doctor` and the Trail audit shall list session files and processes with no attach record as `unmanaged_session`. Detection shall not be described as prevention. | M | New (B.1 rule 6) | E |

#### 3.2.15 Delegation Tools and Orchestration Surface

| ID | Requirement | Pri | Source | Ver |
| --- | --- | --- | --- | --- |
| FR-DLG-01 | The system shall provide delegation operations `task.delegate`, `task.collect`, `task.accept`, `task.request_changes`, `task.cancel` for the Main Agent, and `task.report_done` for Sub-agents. | M | Annex C | E |
| FR-DLG-02 | Delegation shall use a contract with a version. A result from an old contract version shall not be merged automatically. | M | Annex E | E |
| FR-DLG-03 | Cancel shall be a request. Confirmation of termination shall be separate. Deletion of a workcell shall be separate from cancel. | M | Annex E | F |
| FR-DLG-04 | After a crash or lost response of a write tool, the task shall go to `reconcile`; the system shall check the external state by idempotency key before retrying. | M | Annex E | F |
| FR-DLG-05 | Coordinator ownership shall use an epoch so that a stale coordinator cannot update tasks. | S | Annex E | F |

#### 3.2.16 Usage Modes, Operations, and Extensions

| ID | Requirement | Pri | Source | Ver |
| --- | --- | --- | --- | --- |
| FR-OPS-01 | All usage modes shall call one API facade with a common operation list: `config.validate`, `config.plan`, `config.apply`, `config.drift`, `config.explain`, `config.diff`, `config.freeze`, `config.convert`, `reader.query`, `ir.query`, `session.run`, `session.resume`, `hook.decide`, `live.get`, `live.set`, `live.history`, `control.send`, `approval.list`, `approval.decide`, `ledger.list`, `ledger.show`, `task.*`, `hub.send`, `knowledge.build`, `knowledge.search`, `trail.verify`, `trail.query`, `doctor.run`, `cache.purge`, `watch.metrics`, `serve.start`, `backend.test`, `pack.*`, `schema.export`, `fmt`, `migrate`, `init`. | M | Annex C | C |
| FR-OPS-02 | The same input JSON shall give the same output JSON in Rust, Node, Python, CLI, and daemon after normalizing time, process ID, and path separators. | M | Annex C | C |
| FR-OPS-03 | Agent-facing operations (`plugness_read`, `plugness_status`, `plugness_delegate`, `plugness_collect`, `plugness_accept`, `plugness_request_changes`, `plugness_cancel`, `plugness_control`, `plugness_report_done`, `plugness_hub_send`, `plugness_knowledge_search`, `plugness_link`, `plugness_note_append`) shall be MCP tools (thirteen in total, ADR-023). Operator operations shall not be MCP tools. | M | Annex C | E |
| FR-OPS-04 | The library mode shall expose `open`, `run`, `events`, and typed results in TypeScript and Python. The bindings shall hold no decision logic. | S | Annex C | E |
| FR-OPS-05 | The daemon shall host the Work Dispatcher, Agent Scaler, Hub, Egress Proxy, connector gateway, approval queue, and Agent Watch. Single-session use shall work without the daemon. If the daemon is not reachable, a short-lived process shall call the core directly with the same result. | M | Annex C | E |
| FR-OPS-06 | Extension types shall be rule, connector, check, scanner/classifier, and backend. An extension shall be loaded in declared order; its code hash shall go in the Fingerprint; a hash different from the declared one shall prevent loading. | M | Annex C | U, E |
| FR-OPS-07 | `plugness backend test <name>` shall run a conformance suite on an adapter. An adapter that does not pass shall not load. | S | Annex C | C |
| FR-OPS-08 | The system shall generate static instruction blocks in `AGENTS.md` and `CLAUDE.md` between `<!-- plugness:begin -->` and `<!-- plugness:end -->`. The blocks shall hold no run state and shall respect size limits. | M | A-10, Annex E | U |

### 3.3 Performance Requirements

The numbers are design **targets**. They have not been measured. They shall be measured and fixed at M0 (Annex F). A target that is missed shall be reported with the measured value; it shall not be hidden.

| ID | Requirement | Pri | Source | Ver |
| --- | --- | --- | --- | --- |
| NFR-PERF-01 | In-process decision latency, p95: ≤ 1 ms (target). | S | Annex C | M |
| NFR-PERF-02 | Decision latency through the daemon, p95: ≤ 10 ms (target). | S | Annex C | M |
| NFR-PERF-03 | A one-shot `plugness hook` call including snapshot load, p95: ≤ 50 ms (target). If missed, the daemon path shall become the default. | S | Annex C | M |
| NFR-PERF-04 | `validate` on a project with 100 files: ≤ 500 ms (target). | C | Annex F | M |
| NFR-PERF-05 | Repeated Reader query after index load, p95: ≤ 5 ms (target). | C | Annex F | M |
| NFR-PERF-06 | Each decision record shall be written in one SQLite transaction. | M | Annex F | U |
| NFR-PERF-07 | Frontend compilation is outside the runtime path. No time target is set. Compile time shall be measured and reported. | C | S-03 | M |

### 3.4 Logical Database Requirements

#### 3.4.1 Storage

All tables shall have a `domain` column. The storage API shall require a `domain` argument (FR-DOM-04).

| Table / file | Purpose | Component |
| --- | --- | --- |
| `tasks`, `attempts`, `handles`, `leases` | Task state, execution attempts, handle mapping, assignment leases | LDG, DSC, HDL |
| `trail` | Append-only hash chain | TRL |
| `approvals` | Approval requests and answers | ATT |
| `hub_queue`, `hub_dead` | Messages, dead letters | HUB |
| `result_cache` | Cached results | RCH |
| `artifact_index` | Artifact keys, checksums, locations | ART |
| `knowledge_fts` | FTS5 keyword index | KIX |
| `usage` | Per-turn usage and cost | BUD |
| `metrics_buffer` | Metrics before export | WCH |
| `.plugness/live/` (files) | Live Config (domain, session, `history.jsonl`) | LIV |
| `.plugness/state/snapshots/<id>.json` and `.origin.json` | Snapshots and origin sidecars | IR |
| `.plugness/state/sessions/<id>/` | Session Volume | SVL |
| `.plugness/state/artifacts/` | Default artifact backend | ART |
| `.plugness/golden/<id>.json` | Golden images | GLD |
| `.plugness/packs.lock`, `frontends.lock` | Pack and frontend locks | YML, FEP |
| `.plugness/state/applied.json`, `backups/` | Apply records | HST |

#### 3.4.2 Data requirements

| ID | Requirement | Pri | Source | Ver |
| --- | --- | --- | --- | --- |
| NFR-DATA-01 | `tasks` rows shall hold `task_id`, `domain`, `parent_task_id`, `blueprint`, `contract_version`, `state`, `reason`, `epoch`, `lease_owner`, `lease_expires`, `attempt_count`, `created`, `updated`, `origin` (`plugness` or `host`). | M | Annex E | U |
| NFR-DATA-02 | `attempts` rows shall hold `attempt_id`, `task_id`, `contract_version`, `session_id`, `host`, `fingerprint`, `started`, `ended`, `outcome` (`submitted`, `aborted`, `lost`), `artifact_keys`. | M | Annex E | U |
| NFR-DATA-03 | SQLite shall be opened in WAL mode. Transitions shall be transactions. Several processes shall be able to open the same file safely. `doctor` shall warn on network file systems. | M | Annex E | F |
| NFR-DATA-04 | Retention defaults shall be: Trail 365 days, Ledger 365 days, session volumes 30 days. They shall be configurable in `Project.retention`. Deletion of one record class shall not break the Trail chain verification of the remainder (a documented procedure). | S | Annex E, A-13 | I |

#### 3.4.3 Ledger transitions

The complete transition table with guards, actors, and side effects is in Annex E (RT-LDG, transitions T01–T25). The transitions below the line "Added by decision" were missing from the source design and were accepted on 2026-11-05 (ADR-018, ADR-022).

| From → To | Trigger |
| --- | --- |
| `queued → claimed` | Dispatcher claim (concurrency and budget allow) |
| `claimed → running` | Session start step 12 |
| `claimed → queued` | Lease expiry |
| `running → waiting` | Approval, input, `pause`, budget limit |
| `waiting → running` | Input, approval, `resume`, budget approval |
| `running → checking` | Report-done accepted by format |
| `checking → running` | Output Check `fail` with retries left |
| `checking → done` | Output Check `pass` and valid acceptance |
| `checking → failed` | Output Check `fail`, retry limit reached |
| `running → reconcile` / `reconcile → running \| failed` | Missing write response / resolved or unresolved |
| `running → failed` | No progress, maximum turns, host crash with retry limit |
| `queued\|claimed\|running\|waiting → cancelling → cancelled` | Cancel request; host termination confirmed |
| **Added by decision** | |
| `claimed → failed` | A start step 6–11 failed, or retries are exhausted at requeue (reasons `setup_failed`, `host_start_failed`, `tool_mismatch`, `retries_exhausted`, `resume_failed`) |
| `waiting → failed` | The waiting deadline passed, or the host was lost while waiting |
| `running → queued` | Host process exit confirmed with retries left |
| `cancelling → queued` / `cancelling → failed` | Termination confirmed after a stall stop, with retries left / at the retry limit |
| `cancelling → reconcile` / `reconcile → cancelled` | Termination confirmed with an unmatched write intent / the reconcile finished after a cancel request |
| `checking → failed` (reason `check_error`) | Output Check `error` after the bounded re-run and an unanswered Human Attach request (DR-OCK-08, DR-LDG-07) |

### 3.5 Design Constraints

| ID | Requirement | Pri | Source | Ver |
| --- | --- | --- | --- | --- |
| NFR-DC-01 | Crate dependencies shall follow: `plugness-types` depends on nothing; `plugness-policy`, `plugness-config`/`plugness-ir` shall be pure (no I/O crates); I/O only in store, net, host, run; only the API facade depends on all. | M | Annex G | I |
| NFR-DC-02 | Determinism: hash input is RFC 8785 canonical JSON; SHA-256; sorted map iteration; non-backtracking regular expressions; no floating point in decisions (integer thousandths for scores); the clock is an input. | M | Annex E | P, C |
| NFR-DC-03 | A conformance vector set (input, expected decision) shall be read by Rust, Node, Python, CLI, and daemon tests. | M | Annex E | C |
| NFR-DC-04 | The IR and frontend protocol shall be changed only through a written proposal (`docs/design/rfcs/`) that lists the affected scenarios and both frontends' changes. New `spec` fields shall start as optional. | M | Annex G | I |
| NFR-DC-05 | Error codes shall use the ranges in Appendix C. The same code shall mean the same condition in every frontend. | M | Annex B | U |
| NFR-DC-06 | Versions: Plugness release (semver), resource `apiVersion` (`plugness/v1alpha1`), IPC/backend/extension/frontend protocol integers, record schema integers, `irVersion`. | M | Annex C | I |
| NFR-DC-07 | The project shall be split into three repositories with releases ordered core (IR crate) → frontends → core (`frontends.lock`). A nightly job shall test the latest core with the latest frontends and the pinned set. | S | Annex G | I |

### 3.6 Software System Attributes

#### 3.6.1 Reliability

| ID | Requirement | Pri | Source | Ver |
| --- | --- | --- | --- | --- |
| NFR-REL-01 | A process kill at any point shall leave Ledger and Trail consistent. State transitions shall be transactional. | M | Annex E | F |
| NFR-REL-02 | External writes shall be idempotent by key. A write with an unknown result shall go to `reconcile`. | M | A-08 | F |
| NFR-REL-03 | Recovery shall cover: host crash, lease expiry, daemon restart, corrupted Live Config, and Trail write failure, with the outcomes in Annex E (RT-REC). | M | Annex E | F |
| NFR-REL-04 | Stale or partial configuration shall never be used. A snapshot swap shall be atomic. | M | FR-IR-06 | F |

#### 3.6.2 Availability

| ID | Requirement | Pri | Source | Ver |
| --- | --- | --- | --- | --- |
| NFR-AVL-01 | Safety has priority over availability. A failure of Plugness in headless mode shall stop agents (fail-closed). | M | ADR-007 | E |
| NFR-AVL-02 | The core shall work without the daemon. | M | Annex C | E |
| NFR-AVL-03 | `doctor` shall check readiness before use. | S | Annex C | M |

#### 3.6.3 Security

| ID | Requirement | Pri | Source | Ver |
| --- | --- | --- | --- | --- |
| NFR-SEC-01 | Authority shall be enforced outside the model. A model output cannot change policy. Live Config writes shall not be exposed as an agent tool. | M | P-06 | I, E |
| NFR-SEC-02 | Every input shall be checked (user, tool result, retrieval, other agent). | M | Rule 1 | E |
| NFR-SEC-03 | Malicious YAML and ontology input (code execution, size bombs, path escape, remote import) shall be rejected (FR-YML-01, 04; FR-ONT-02). | M | Annex G | P |
| NFR-SEC-04 | A secret shall appear only as `secret://name` in configuration and shall be masked in all records. | M | Annex G | P |
| NFR-SEC-05 | The Trail shall detect tampering by hash chain. The head hash may be pinned externally. | M | AC-TRL-4 | F |
| NFR-SEC-06 | The daemon socket, state directory, and temporary files shall be accessible only to the current user. | M | Annex G | I |
| NFR-SEC-07 | Self-approval defense: operator operations are not MCP tools; the `starter` pack denies operator sub-commands, protected by `limits`; operator operations need a token outside the workcell; at L3 the operator CLI and token are not in the container. The residual risk at L1–L2 shall be displayed. | M | Annex C | E, M |
| NFR-SEC-08 | Extensions and frontends run with Plugness privileges and are not sandboxed. `doctor` shall show this limit. Their code hashes shall be pinned. | M | Annex C | I |
| NFR-SEC-09 | The system shall not send data outside the machine unless the user enables a feature that does so (OTLP export, webhook notifier, remote backends). | M | A-11 | I |
| NFR-SEC-10 | In this release, supply-chain controls (signing, SBOM, attestations) are not required. Dependencies shall be checked with `cargo deny` and `cargo audit` in CI. | S | SRS 2.6 | I |

#### 3.6.4 Maintainability and Testability

| ID | Requirement | Pri | Source | Ver |
| --- | --- | --- | --- | --- |
| NFR-MNT-01 | Each component shall have automated end-to-end tests through **both** configuration forms (YAML and ontology) using fake hosts, plus real-host tests where credentials allow (nightly). | M | G-1, S-08 | E, R |
| NFR-MNT-02 | Scenarios shall be shared: the core publishes `expected.ir.json` per scenario; each frontend supplies its own source and must compile to the expected IR. | M | Annex F | C |
| NFR-MNT-03 | Fake hosts (Claude, Codex App Server subsets) shall exist so that end-to-end tests do not need real hosts. | M | Annex F | E |
| NFR-MNT-04 | Behavioral evaluation shall record task, model, and condition, and split failure causes (instruction not loaded, tool absent, policy denial, model error). | S | Annex F | D |
| NFR-MNT-05 | The coverage table (Appendix A) shall be complete before release: each component has an implementation test, a YAML scenario, and an ontology scenario. Components without configuration (INS, WKC, TRL, RDR, FPR) are covered by the scenario `SC-runtime-baseline` instead of the two scenarios (ADR-043). | M | S-08 | I |

#### 3.6.5 Usability (Complexity Budget)

| ID | Requirement | Pri | Source | Ver |
| --- | --- | --- | --- | --- |
| NFR-USE-01 | Configuration shall have four levels: 0 start (a preset, ≤ 2 files, ≤ 20 lines), 1 adjust (Policy), 2 operate (Egress, Budget, Routes, Operations, Watch), 3 extend (Connector, extensions, backends). A user shall need only the level required. | S | R6, R7 | D |
| NFR-USE-02 | Every error shall be actionable: location, code, message, hint. | M | EI-4 | U |
| NFR-USE-03 | Safe defaults shall make the first run safe: deny by default, web off, Workcell write only. | M | P-03 | U |

#### 3.6.6 Portability

| ID | Requirement | Pri | Source | Ver |
| --- | --- | --- | --- | --- |
| NFR-PORT-01 | The system shall run on Windows x64 and Linux x64 with the same results. Linux uses Unix sockets and rename; Windows uses named pipes and replace-file with retry. | M | CON-2, Annex C | C, E |
| NFR-PORT-02 | Workcells on Windows shall check path length and reserved names. | M | AC-WCL-6 | P |
| NFR-PORT-03 | Windows PowerShell parsing shall be in scope. | M | FR-POL-08 | P |
| NFR-PORT-04 | Adding a platform shall not change the core design. | C | SRS 2.6 | I |

### 3.7 Other Requirements

| ID | Requirement | Pri | Source | Ver |
| --- | --- | --- | --- | --- |
| NFR-OTH-01 | Licensing: `MIT OR Apache-2.0`, with a dependency license allow list. | M | CON-9 | I |
| NFR-OTH-02 | Documentation: a user guide per repository covering levels 0–3, and Annex G and the annexes kept in sync with this SRS. | S | Annex F | I |
| NFR-OTH-03 | Privacy: records shall store input digests and redacted summaries by default. Raw payload retention is a project choice. | M | Annex E | U |
| NFR-OTH-04 | Telemetry: none by default. | M | A-11 | I |
| NFR-OTH-05 | Packaging for npm and PyPI (including trusted publishing, provenance, signing, SBOM) is deferred. Source builds and a CLI executable are required. When packaging resumes, one release shall publish all packages at one version. | C | SRS 2.6, Q8 | I |

---

## Appendix A Traceability and Coverage

Each row is one component. "Repo" shows where the work lives: P = `plugness`, Y = `plugness-iac`, O = `plugness-onto`. A row is complete when the P end-to-end test passes and the Y and O scenarios compile to the expected IR (NFR-MNT-05).

| Code | Component | Requirements | Source ACs | YAML location | Repos | Milestone |
| --- | --- | --- | --- | --- | --- | --- |
| DOM | Agent Domain | FR-DOM-01–05 | AC-DOM-1–6 | `Project.domains` | P Y O | M1/M1b |
| WCL | Workcell | FR-WCL-01–05 | AC-WCL-1–6 | `Project.workcell` | P Y O | M2 |
| TPT | Tool Port | FR-TPT-01–05 | AC-TPT-1–5 | `Blueprint.tools` | P Y O | M2 |
| HDL | Agent Handle | FR-HDL-01–02 | AC-HDL-1–4 | `Blueprint.handle` | P Y O | M4 |
| DSP | Dispatch Table | FR-DSP-01–02 | AC-DSP-1–5 | `Blueprint.delegate` | P Y O | M4 |
| WEB | Web Gate | FR-WEB-01–02 | AC-WEB-1–4 | `Blueprint.web` | P Y O | M5 |
| EGR | Egress Proxy | FR-EGR-01–06 | AC-EGR-1–7 | `Egress` | P Y O | M5 |
| PCN | Private Connector | FR-PCN-01–05 | AC-PCN-1–8 | `Connector` | P Y O | M5 |
| LNK | Agent Link | FR-LNK-01–02 | AC-LNK-1–5 | `Blueprint.links` | P Y O | M4 |
| HUB | Agent Hub | FR-HUB-01–05 | AC-HUB-1–6 | `Routes.hub` | P Y O | M4 |
| FNC | Tool Fence | FR-FNC-01–02 | AC-FNC-1–4 | `Blueprint.fence` | P Y O | M2 |
| POL | Action Policy | FR-POL-01–08, FR-DEC-* | AC-POL-1–10 | `Policy` | P Y O | M2, M6 |
| ISH | Input Shield | FR-ISH-01–04 | AC-ISH-1–7 | `Shield.input` | P Y O | M5 |
| OSH | Output Shield | FR-OSH-01–02 | AC-OSH-1–6 | `Shield.output` | P Y O | M5 |
| CRB | Credential Broker | FR-CRB-01–03 | AC-CRB-1–6 | `Blueprint.secrets` | P Y O | M5 |
| BPT | Agent Blueprint | FR-BPT-01–04 | AC-BPT-1–5 | `Blueprint` | P Y O | M1/M1b |
| BRF | Boot Brief | FR-BRF-01–03 | AC-BRF-1–4 | `Brief` | P Y O | M1/M1b |
| CLS | Agent Class | FR-CLS-01–02 | AC-CLS-1–4 | `Project.classes` | P Y O | M1/M1b |
| INS | Agent Instance | FR-INS-01–02, FR-SES-* | AC-INS-1–4 | Blueprint + Brief | P | M2 |
| RTR | Intent Router | FR-RTR-01 | AC-RTR-1–5 | `Routes.intent` | P Y O | M4 |
| DSC | Work Dispatcher | FR-DSC-01–03 | AC-DSC-1–5 | `Operations.dispatch` | P Y O | M4 |
| RCH | Result Cache | FR-RCH-01–02 | AC-RCH-1–4 | `Cache` | P Y O | M4 |
| SCL | Agent Scaler | FR-SCL-01–02 | AC-SCL-1–5 | `Operations.scale` | P Y O | M4 |
| OCK | Output Check | FR-OCK-01–03 | AC-OCK-1–6 | `Check` | P Y O | M2 |
| WKC | Working Context | FR-WKC-01 | AC-WKC-1–3 | (core defined) | P | M2 |
| SVL | Session Volume | FR-SVL-01–02 | AC-SVL-1–4 | `Project.retention` | P Y O | M2 |
| SWS | Shared Workspace | FR-SWS-01 | AC-SWS-1–3 | `Blueprint.shared` | P Y O | M4 |
| ART | Artifact Store | FR-ART-01–02 | AC-ART-1–5 | `Project.backends.artifact` | P Y O | M2 |
| LDG | Task Ledger | FR-LDG-01–03 | AC-LDG-1–6 | `Project.backends.ledger` | P Y O | M2 |
| KIX | Knowledge Index | FR-KIX-01–02 | AC-KIX-1–7 | `Knowledge` | P Y O | M5 |
| WCH | Agent Watch | FR-WCH-01–02 | AC-WCH-1–4 | `Watch` | P Y O | M5 |
| TRL | Action Trail | FR-TRL-01–02 | AC-TRL-1–7 | (always on) | P | M2 |
| CTL | Agent Control | FR-CTL-01–02 | AC-CTL-1–8 | `Project.control` | P Y O | M4 |
| ATT | Human Attach | FR-ATT-01–03 | AC-ATT-1–7 | `Project.approvals` | P Y O | M4 |
| BUD | Budget Guard | FR-BUD-01–03 | AC-BUD-1–7 | `Budget` | P Y O | M4 |
| RBL | Rule Builder | FR-IR-*, FR-FEP-*, FR-YML-*, FR-ONT-* | AC-RBL-1–8 | (core service, split) | P Y O | M0–M3 |
| RDR | Reader | FR-RDR-01–11 | AC-RDR-1–9 | (core service) | P | M0–M3 |
| LIV | Live Config | FR-LIV-01–05 | AC-LIV-1–9 | (schema annotations) | P Y O | M4 |
| FPR | Run Fingerprint | FR-FPR-01–02 | AC-FPR-1–4 | (core service) | P | M0–M3 |

Components that need no resource (TRL, WKC, INS, RDR, FPR) are still modeled in the ontology vocabulary where a concept helps (e.g., `plg:Trail`), but they have no configuration to compile.

**Business requirements trace.**

| ID | Business requirement | Realized by |
| --- | --- | --- |
| BR-1 | All components and core services are implementable (demo). | 3.2.8–3.2.13, NFR-MNT-01, 05 |
| BR-2 | Configuration is declarative, reviewable, and reproducible. | 3.2.1, 3.2.3, 3.2.5 |
| BR-3 | Two configuration forms have equal function; users choose by familiarity. | FR-ONT-05, FR-CNV-04, NFR-MNT-02 |
| BR-4 | Plug-and-play start with controlled complexity. | FR-YML-15, NFR-USE-01 |
| BR-5 | Authority is deterministic, outside the model, and recorded. | 3.2.7, 3.2.9, NFR-DC-02 |
| BR-6 | Same behavior in library, CLI, headless, and daemon modes. | FR-OPS-01–02, FR-DEC-08 |

## Appendix B Feasibility Closure Plan and Gates

### B.1 Closure Rule

Every requirement in Section 3.2 and Appendix A is mandatory for this release. An external uncertainty does not reduce a requirement. It creates an engineering task. The rules are:

1. Each uncertainty has an ID (G0-nn), a time-boxed spike, an exit criterion, and ordered plans A, B, C.
2. **Every plan shall satisfy the same requirement with the same guarantee.** A plan that gives a weaker guarantee is not a fallback. It is a requirement change (rule 5).
3. A plan may add mechanisms that Plugness supplies itself: launchers and shims, wrapper processes, local proxies, extra MCP tools, parsers, or generated files.
4. The spike result is recorded in `docs/g0-report.md`. The first plan that meets the exit criterion is adopted and written into the host capability manifest.
5. If all plans fail, the team shall raise a Change Request (CR) to the project owner with options. The requirement is never downgraded silently. A control that is `declared_only` or relies on the model following instructions does not count as compliance (FR-RDR-06, FR-HST-10).
6. The only inherent limit is deliberate bypass: a user who runs the host outside every Plugness integration. Plugness shall detect this (FR-HST-12). It cannot prevent it.
7. Each G0 check is a **gate** (ADR-045), not an open issue. A gate is bound to a milestone: the dependent work does not start before the gate passes. A gate passes when its spike has written a result and the first closure plan that meets the exit criterion has been recorded in the capability manifest. The spike procedure is in Annex F (VT-G0). Only a real host can pass a gate; this set cannot pass it by judgment.

Plan text below is a candidate technique. Candidates are unverified until the spike passes.

### B.2 Closure Plans

| ID and uncertainty | Requirements | Exit criterion | Plan A | Plan B | Plan C |
| --- | --- | --- | --- | --- | --- |
| **G0-01** Claude Code hook I/O, exit codes, timeout, parallel-hook combination | FR-HST-03, 06 | A hook can return allow / ask / deny with a reason. A hook error, crash, or timeout blocks the call. | Use `PreToolUse` hooks as designed. | Make `plugness hook` itself guarantee a deny output on any internal failure (top-level catch, watchdog timer shorter than the host timeout). Generate host permission settings so the default without a hook answer is "ask" or "deny". | Run the session through the Agent SDK permission callback (`plugness run --host claude`); in headless use, a launcher shim (FR-HST-11) starts Claude this way. |
| **G0-02** Claude extra events (session start, compaction); marking results | FR-SES-04, FR-WKC-01 | Directive and Brief are present in the model's context after start and after compaction. | Use native session-start and compaction events. | Inject the directive block at every `UserPromptSubmit` (idempotent by revision). | Serve the directive as an MCP resource that the generated instruction block requires, and verify by the hook that it was read. |
| **G0-03** Claude usage reporting; runtime model change; blocking local settings | FR-BUD-03, FR-BPT-03, FR-CLS-02 | Per-turn token usage is known to ±5 % of the host's own report. Local user settings are not loaded. | Read usage from the hook payload. | Read usage from the host session transcript in the per-session directory (FR-SVL-01). | Route model calls through a Plugness local gateway that counts tokens (only if the host allows a base-URL setting). Block local settings by an explicit load-scope option; if absent, by launching with a clean settings directory. |
| **G0-04** Claude sub-agent definition file | FR-DSP-01 | A generated definition restricts tools to the delegation table. | Generate sub-agent definition files in `apply`. | Start the Sub-agent as a separate Plugness-launched host process (Annex C). | Same as B with a launcher shim. |
| **G0-05** Codex approvals for all writes and executions; option change on `resume` | FR-HST-04, FR-POL-06 | Every command and file change reaches the Plugness decision before it runs. | Set the approval policy so that every write and execution raises an approval request to the App Server client. | Turn off the built-in shell and file-write tools. Provide the same actions as Plugness MCP tools (policy-checked runner, patch applier) under a read-only sandbox. | Run Codex in a read-only sandbox and execute allowed actions through a Plugness-owned runner that the model reaches by MCP. |
| **G0-06** Codex project config, dedicated config directory, `AGENTS.md` size limit | FR-TPT-03, FR-HST-05, 11 | A session starts with only Plugness-generated settings; user-global settings are not read. | Use project-level config. | Set a dedicated config directory by environment variable in the launcher. | Wrap the host in a launcher that builds a throw-away home directory per session. Split large instruction blocks into referenced files. |
| **G0-07** Codex sandbox on Windows | FR-FNC-02, FR-EGR-02 | When a Blueprint requires L3, a measured L3 environment exists on Windows x64. | Use the host's Windows sandbox if it measures as L3. | Run the host inside WSL2 or a container started by a Plugness launcher. | Use a Windows job object, restricted token, and file ACLs for L2, and require a container for L3. If a project requires L3 and none exists, session start is refused (this is the safety gate, not a downgrade). |
| **G0-08** `doctor --probe` without model calls | FR-HST-07 | Each control is tried with a forbidden action and the outcome is observed, at no model cost. | Call the host's direct tool-execution path, if one exists. | Feed synthetic events to Plugness's own enforcement points (hook binary, App Server client, proxy, connector framework) and also run forbidden operations as child processes inside the same sandbox settings. | Use a minimal model prompt (small cost) and label the result as measured with cost. |
| **G0-09** Claude Code plugin format | (optional) | Hook, MCP, and commands install as one unit. | Package as a plugin. | Use `apply` files only. | n/a |
| **G0-10** napi-rs / PyO3 builds; one wheel with extension and executable | FR-OPS-04 | `import plugness` works on Windows x64 and Linux x64. | In-process bindings. | Bindings call the bundled executable over JSON-RPC (Annex C). | Two wheels (`plugness`, `plugness-cli`). |
| **G0-11** MCP gateway transports and schema pass-through | FR-PCN-02 | Both hosts call a proxied external MCP tool with schema checks. | Plugness MCP server proxies the external server. | Re-implement the external tool as a native Plugness connector. | Ship the connector helper library with the checks, linked into the external server. |
| **G0-12** Windows: replace-while-reading, named pipes, PowerShell syntax, path length | FR-LIV-03, FR-POL-08, NFR-PORT-01 | All pass the Windows test suite. | `ReplaceFile` with bounded retry; named pipes; own PowerShell tokenizer; long-path prefix. | Lock-free Live Config: write a new revision file, then update a small pointer file; readers read the pointer. Use the PowerShell AST parser in a child process for parsing only (no execution). | Loopback TCP with a token instead of named pipes. |
| **G0-13** Hook one-shot latency | NFR-PERF-03 | Measured p95 is within the target on both platforms. | One-shot process. | Daemon path as the default. | A resident helper that the hook binary connects to with a pre-opened handle. |
| **G0-14** Rust YAML parser with positions; alias/tag rejection | FR-YML-01 | The parser passes the fuzz and corpus tests. | Existing event-based parser plus a pre-scan that rejects aliases, tags, and merge keys. | Own loader on top of an event parser. | Own parser for the YAML subset (the subset is small by design). |
| **G0-15** RDF, SHACL, SPARQL libraries | FR-ONT-* | Licensing, Windows build, and deterministic output are acceptable. | Adopt libraries. | Adopt a Turtle/RDF library and implement the SHACL subset that the shapes need (cardinality, class, datatype, pattern, node shape) in-house. SPARQL audit queries run on a small in-house query layer over the IR (`ir.query`). | Implement the Turtle reader in-house too. |
| **G0-16** RDF canonicalization; blank-node limits | FR-ONT-13 | Equal graphs give equal bytes. | Use a standard canonicalization library. | Because resources are named IRIs and blank nodes are only value objects, sort value objects structurally by (predicate, value). | Forbid blank nodes entirely in the profile. |
| **G0-17** Turtle line numbers | FR-ONT-14 | Diagnostics point to file and line. | Parser spans. | A pre-scan tokenizer maps statements to lines. | In-house Turtle parser with spans. |
| **G0-18** Bundling frontend executables into bindings | NFR-OTH-05 | Binding packages install the frontends. | Same wheel / package. | Separate frontend packages. | Frontend discovery on `PATH`. |
| **G0-19** Publishing and pinning the `plugness-ir` crate and schema assets | NFR-DC-07 | All three repositories build from clean checkouts. | Crates registry with exact versions. | Git dependency pinned by commit. | Vendored release asset. |

Note: G0-14 to G0-19 are later checks, numbered to follow G0-11 to G0-13.

### B.3 Closing the Host Matrix Gaps

Six causes (a–f) limit a control in some usage modes. Under the closure rule they are not accepted limits. Each needs a mechanism. This table is the work list for FR-HST-10.

| Cause | Where it limits | Mechanism to close it (candidate) | Requirements |
| --- | --- | --- | --- |
| a. Plugness cannot set host start options (headless) | Domain, Workcell, Class, Brief, Fingerprint | Generated settings and profiles; launcher shim for both hosts (FR-HST-11); first-contact attach (FR-SES-04) fills in what the shim did not set. | FR-HST-11, FR-SES-04 |
| b. No interception before a tool call | Codex built-ins, TPT, WEB, POL, ISH | G0-05 plans A–C: approval policy, or MCP-only tools under a read-only sandbox. | FR-HST-04, FR-POL-06 |
| c. Events arrive only after the call | OSH, TRL | Inspect the content of writes before the call (tool input is known); require writes to pass an artifact-delivery check; keep the Trail's pre-call record on every Plugness-decided path. | FR-OSH-02, FR-TRL-02 |
| d. Limited intervention (stop, extra input) | CTL, ATT | Deny every later call after `stop`; use the App Server `turn/interrupt` through the launcher; for Claude, deny-all plus a Plugness-started process group. | FR-CTL-02, FR-ATT-01 |
| e. Limited usage reporting | BUD, WCH | G0-03 plans A–C: payload, transcript parse, or a local gateway count. | FR-BUD-03 |
| f. Plugness cannot control host internals (compaction, sub-agents) | WKC, DSP, LNK | Re-inject at each prompt; run Sub-agents as Plugness-launched processes. | FR-WKC-01, FR-DSP-01 |

### B.4 Result Reporting

`plugness doctor` shall print, per component and mode, the mechanism in use (for example `hook`, `approval`, `mcp-only`, `launcher`), the declared level, and the measured level. A component with no mechanism that passes its probe is reported as **failing**. The release gate is zero failing components (NFR-MNT-05).

### B.5 Decided Questions

Every question that was open in the first draft is decided. The decisions were taken on 2026-11-05 (ADR-047) and bind the set.

| ID | Question | Decision | Reason |
| --- | --- | --- | --- |
| DQ-1 | Exact inference rule list for the ontology profile (OWL 2 RL subset). | The fixed list of rules R1 to Rn of Annex D2 (OF-INF) is the profile. M1b ships without inference; inference starts at M6. | The list is complete in Annex D2 and keeps results predictable (ADR-014). |
| DQ-2 | Whether packaging for npm/PyPI is in this release. | Out of this release (NFR-OTH-05). Source builds and a CLI executable are required. | The release is a reference implementation (S-07). |
| DQ-3 | Which story the demonstration tells. | The demonstration is the per-component end-to-end evidence (NFR-MNT-01) plus one story: a document-review role that is configured in either notation, planned, measured, run, checked, and accepted (the worked example of docs/design/Philosophy.md Section 10). | It touches the most components in one readable story. |
| DQ-4 | Pack parameters and environment overlays. | Not in this release. | Environment-variable interpolation is forbidden (ADR-008); parameters need a design of their own. |
| DQ-5 | Recognizing packs when converting. | Not in this release. Conversion writes the expanded form (FR-CNV-03). | Meaning is preserved; authoring structure is not a promise (ADR-017). |
| DQ-6 | Whether the Node and Python bindings are in the demo. | Minimal bindings are in the demo at priority `S` (FR-OPS-04). | The library mode is a usage mode of R4; full packaging is deferred. |
| DQ-7 | Team size and Rust experience. | The Rust core stays (ADR-001). If the in-process bindings fail their spike (G0-10), the subprocess-binding plan applies. It reduces no requirement. | The plan is already a closure plan in B.2. |
| DQ-8 | Compliance of headless Codex. | Sessions started through the Plugness launcher get full guarantees. A deliberate run of the unwrapped host binary is detected (`unmanaged_session`), not prevented (ADR-029; FR-HST-11, FR-HST-12). | No integration can prevent the same OS user from running the host binary directly. |
| DQ-9 | Whether outside design material that still describes reduced guarantees must be revised. | Not part of this set. Where such material differs from B.1, this SRS governs. | The set is self-contained (Section 1.6, Annex G). |

## Appendix C Error Code Ranges

| Range | Stage | Owner |
| --- | --- | --- |
| PLG-1xxx | Load | Frontend |
| PLG-2xxx | Parse | Frontend |
| PLG-3xxx | Schema / shape validation | Frontend (surface); core (IR schema) |
| PLG-4xxx | Reference resolution | Frontend |
| PLG-5xxx | Merge, inference, limits | Frontend; core (limits) |
| PLG-6xxx | Semantic checks | Core |
| PLG-7xxx | Capability check | Core |
| PLG-8xxx | Pinning and setup (PLG-8101 = non-reproducible compile) | Core |
| PLG-9xxx | Run-time and fail-closed denials (PLG-9001 = hook unreachable) | Core |

Each diagnostic also carries the `frontend` name so that equal numeric stages from different frontends can be told apart.

## Appendix D Verification Methods

| Code | Method |
| --- | --- |
| U | Unit test |
| P | Property-based test (random inputs, invariants) |
| C | Conformance vector (same result in all modes and frontends) |
| F | Fault injection (process kill, file corruption, delay) |
| E | End-to-end test with a fake host |
| R | Test with a real host (nightly, needs credentials) |
| M | Measurement (`doctor`, benchmarks) |
| I | Inspection (review of design, code, or CI configuration) |
| D | Demonstration |

## Appendix E Decisions Referenced

The full text of each decision is in Annex G section 8.

| ID | Decision | Where it affects this SRS |
| --- | --- | --- |
| ADR-001 | Rust core with thin bindings | CON-1 |
| ADR-002 | Claude Code by hooks first | EI-10, FR-HST-03 |
| ADR-003 | Codex by App Server | EI-11, FR-HST-04 |
| ADR-004 | `apiVersion`/`kind`/`spec` resources and packs | 3.2.1, FR-YML-09 |
| ADR-005 | `apply` generates host files | FR-HST-02 |
| ADR-006 | Four added ledger states | FR-LDG-01 |
| ADR-007 | Headless fail-closed | FR-HST-06 |
| ADR-008 | Structured conditions only | FR-YML-13 |
| ADR-009 | No YAML aliases or merge keys | FR-YML-01 |
| ADR-010 | Live Config stored as files | FR-LIV-01 |
| ADR-011 | Frontends separated by protocol; IR is the contract | 3.2.2 |
| ADR-012 | Hooks never compile; stale snapshot denies | FR-FEP-10, 11 |
| ADR-013 | One frontend per project | FR-FEP-05 |
| ADR-014 | Fixed ontology inference profile | FR-ONT-06 |
| ADR-015 | Deterministic policy order in ontology | FR-ONT-10 |
| ADR-016 | Core revalidates frontend output | FR-IR-02 |
| ADR-017 | Conversion through IR | 3.2.5 |
| ADR-018 | Seven added Ledger transitions and the `check_error` path accepted | 3.4.3, RT-LDG |
| ADR-019 | `control.allow` (commands) and `control.issuers` (principals) split | RS-PARAM-25 |
| ADR-020 | `Blueprint.spec.egress` | Annex B |
| ADR-021 | Egress Proxy hosted by the daemon or a session wrapper | DR-EGR-01 |
| ADR-022 | No-progress rule for read-only Blueprints | DR-OCK-09 |
| ADR-023 | Eleventh agent tool `plugness_note_append`; granted Plugness tools added to the Tool Port | FR-OPS-03, IF-MCP-28 |
| ADR-024 | Workcell kept until the task is terminal | FR-SES-01 |
| ADR-025 | Live write order kept with back-fill; extension two-call protocol | RT-REC-08, RT-DEC-14 |
| ADR-026 | Per-session capability token for the agent role | IF-IPC-11 |
| ADR-027 | Ontology order kept; warning PLG-5207 | OF-ORD-10 |
| ADR-028 | Proposed numeric parameters adopted as defaults | Annex B parameter catalog |
| ADR-029 | Codex launcher gives full guarantees; bypass is detected | FR-HST-11, FR-HST-12 |
| ADR-030 | Legacy `AC-` keys retained | Annex G Section 10 |
| ADR-031 | All `PROPOSED` items accepted; the tag is a provenance mark | Annexes A1–F |
| ADR-032 | ADR-011 to ADR-017 confirmed | Annex G Section 8 |
| ADR-033 | Stop flag, then Domain check | DR-DOM-03 |
| ADR-034 | Merge value `union` | Annex B |
| ADR-035 | Base commit from Brief values; `brief_hash` in the Fingerprint | FR-FPR-01 |
| ADR-036 | Live relaxation rule | RT-LIV |
| ADR-037 | Budget exhaustion reason `budget_exhausted` | DR-BUD-06 |
| ADR-038 | Host identifiers and markers | Annex C |
| ADR-039 | Exit-code mapping | Annex C |
| ADR-040 | Frontend protocol and test-support operations | Annex C |
| ADR-041 | Annex B owns the pack table | Annex B |
| ADR-042 | Canonicalization details | Annex B |
| ADR-043 | `SC-runtime-baseline` for components without configuration | NFR-MNT-05 |
| ADR-044 | Every annex issue is dispositioned | All annexes |
| ADR-045 | Host checks are gates | Appendix B |
| ADR-046 | Pointers accepted | Glossary, Philosophy |
| ADR-047 | Appendix B.5 questions decided | Appendix B.5 |
| ADR-048 | Unknown model price: highest price, `estimated: true` | DR-BUD-01, RT-CMP-14 |
| ADR-049 | Egress denial reason strings | DR-EGR-04, IF-PRX-09 |
| ADR-050 | Nested Domain paths | DR-DOM-09, CHK-6011 |
| ADR-051 | Egress size field name | DR-EGR-09, RS-EGRESS-04 |
| ADR-052 | Rejected transition record | DR-LDG-06, RT-LDG-29 |
| ADR-053 | Second commit failure | DR-SVL-02, RT-LDG-17 |
| ADR-054 | Knowledge-index pin rejection | DR-KIX-01, PLG-9023 |
| ADR-055 | Exit code of rejected live and control | DR-CTL-07, DR-LIV-03 |
| ADR-056 | Tamper labels of trail verify | DR-TRL-04, RT-TRL-11 |
| ADR-057 | Stop flag rejection codes | DR-CTL-12, RT-LIV-23 |
| ADR-058 | Notifier target check | DR-ATT-14, RS-PROJECT-40 |
| ADR-059 | Alarm field names | DR-WCH-06, PLG-6029, PLG-4007 |
| ADR-060 | Cache key normalization | DR-RCH-05, RT-CMP-22 |
| ADR-061 | Keyword match rule | DR-RTR-02, RS-ROUTES-05 |
| ADR-062 | Lease and retry defaults | DR-DSC-02, RT-CMP-11 |
| ADR-063 | Lease expiry boundary | DR-DSC-03, RT-LDG-07 |
| ADR-064 | Concurrency slot definition | DR-DSC-06, RT-CMP-03 |
| ADR-065 | Shield and mask defaults | DR-OSH-03, DR-CRB-05 |
| ADR-066 | Reason for unparsable syntax | DR-POL-04, RT-DEC-10 |
| ADR-067 | Extension hash field | IF-EXT-11, RS-EXTENSION-08 |
| ADR-068 | Marker form | IF-HOST-49, section 12.2 of Annex E |
| ADR-069 | plan --json object | CHK-7012, config.plan |
| ADR-070 | applied.json layout | IF-HOST-54, RT-DAT-12 |
| ADR-071 | IP literal and fence path checks | CHK-6018, PLG-6026 |
| ADR-072 | Frontend failure code -32004 | IF-FEP-13, YF-FEP-11 |
| ADR-073 | Level-below-required reason | RT-DEC, DR-EGR-03 |
| ADR-074 | Missing session ID on resume | DR-INS-07, RT-SES-24 |
| ADR-075 | Missing target or endpoint is PLG-3114 | DR-WCH-03, DR-ATT-14 |
| ADR-076 | Reason of a rejected live set | DR-LIV-03, RT-LIV-10 |
| ADR-077 | Budget field names | DR-BUD-07, DR-BUD-08 |
| ADR-078 | Defaults of approvals.timeout and Cache.ttl | RT-DEC-18, RT-CMP-25 |
| ADR-079 | Owner and default of waiting_timeout | RT-LDG-32, DR-BUD-11 |
| ADR-080 | Cost rounding per token kind | RT-CMP-13, DR-BUD-10 |
| ADR-081 | Inner white space in the cache key | RS-CACHE-05, DR-RCH-05 |
| ADR-082 | Generic code per constraint violation | Annex B 7.7, IR-57 to IR-63 |
| ADR-083 | Form of a Live key | RS-LIVE-09, DR-LIV-16 |
| ADR-084 | Live records follow Annex E | DR-LIV-11, DR-LIV-07 |
| ADR-085 | Fields `control.stop_grace` and `approvals.grant_ttl` added to Annex B | RS-PROJECT-53, RS-PROJECT-54 |
| ADR-086 | Every requirement names an exact error code; ranges describe stages only | Annex A2 failure and verification cells; Annex B 7.6.10 (11 new codes) |
| ADR-087 | Invalid hook input and unknown event are denied (PLG-9074, PLG-9075) | IF-HOST-03 |

## Appendix F Cross-Annex Issues Register

Each annex ends with its own "Issues Found" section. This appendix collects the issues that cross annex boundaries or that need a decision of the project owner. It does not repeat the single-annex issues. Every item names the annex issues it summarizes, so that the full text can be found there.

### F.1 Reading the register

| Column | Meaning |
| --- | --- |
| Owner decision | `Y` if only the project owner can settle it (it changes a baseline item or a requirement). `N` if the authors can settle it by editing the set. |
| Status | `Open` (not settled), `Resolved` (settled in the set; the text says where), `Pending check` (settled by an edit that still needs a review). |

### F.2 Issue counts per annex

| Annex | Issues | Annex | Issues |
| --- | --- | --- | --- |
| A1 | 32 | D1 | 35 |
| A2 | 25 | D2 | 31 |
| A3 | 25 | E | 25 |
| B | 28 | F | 16 |
| C | 27 | Total | 244 |

### F.3 Cross-annex items

| ID | Topic | Raised in | Proposed resolution | Owner decision | Status |
| --- | --- | --- | --- | --- | --- |
| CI-01 | Error code numbers for run-time, setup, and reference errors were left open in the component annexes. | ISS-A1-01, ISS-E-12 | Annex B Section 7.6 allocates the numbers; Section 7.6.10 registers codes added by other annexes. The placeholder tags in A1, A3, and E are replaced by those codes. | N | Resolved (Annex B 7.6) |
| CI-02 | The Ledger state machine lacks transitions that other rules need: `claimed → failed` in start steps 6–11, `waiting → failed` on timeout, `running → queued` on host loss, cancel through `reconcile`, cancel in `checking` and `reconcile`, and `stop`. | ISS-A2-02, ISS-A2-12, ISS-E-01, ISS-E-02, ISS-E-08, ISS-E-23 | Adopt the transitions T19–T25 proposed in Annex E, and update Section 3.4.3 when accepted. | Y | Resolved by ADR-018 |
| CI-03 | The snapshot ID was defined two ways (source files and versions, or the `resources` only). | ISS-A3-11 | The `resources`-only definition of FR-IR-05 and Annex B is used everywhere. | N | Resolved |
| CI-04 | `Project.control.allow` is described as a list of issuers and defaults to a list of command names. | ISS-A3-06 | Annex B splits it into `allow` (commands) and `issuers` (who may issue them). | Y | Resolved by ADR-019 |
| CI-05 | `PLG-6010` needs a link from a Blueprint to an `Egress` resource, but the baseline Blueprint has no such field. | ISS-A1-04 | Annex B adds `Blueprint.spec.egress` (PROPOSED). | Y | Resolved by ADR-020 |
| CI-06 | The stop flag (decision stage 0) comes before the Domain check, while the Domain requirement says the Domain check is first. | ISS-A1-02 | Keep stage 0 first. Reword the Domain requirement to say that the Domain check is the first check after the stop flag. Both stages deny. | N | Resolved by ADR-033 |
| CI-07 | The Egress Proxy is listed among functions that need the daemon, while a single session works without a daemon. | ISS-A1-05 | A session that needs web access starts the proxy as a session child process. The daemon hosts it only when several sessions share it. | Y | Resolved by ADR-021 |
| CI-08 | FR-POL-06 was priority `S`, but its acceptance criterion is mandatory under the closure rule. | ISS-A1-18 | FR-POL-06 is now `M`. | N | Resolved |
| CI-09 | The merge annotation has no value for adding deny patterns to a set. | ISS-A1-06 | Add a `union` value to `x-plugness-merge` for Input Shield and Output Shield pattern lists. | N | Resolved by ADR-034 |
| CI-10 | An Output Check result `error` has no transition, and the no-progress rule `idle_turns` would stop a read-only reviewer. | ISS-A2-06, ISS-A2-07 | Add a transition for `error`; make the diff-based rule apply only to Blueprints that can write. | Y | Resolved by ADR-018+ADR-022 |
| CI-11 | Append-only shared notes need an eleventh agent-facing tool. The Plugness MCP tools must also be in `Blueprint.tools`. | ISS-A2-10, ISS-C-05 | Add `plugness_note_append` to FR-OPS-03 (or enforce append-only by the Workcell layout); add the MCP tools to the Tool Port by default. | Y | Resolved by ADR-023 |
| CI-12 | The Fingerprint has no Brief hash. The Workcell is created (step 6) before the Brief that supplies its base commit is rendered (step 7). | ISS-A2-03, ISS-A2-13, ISS-E-17 | Add `brief_hash` to FR-FPR-01. Render and validate the Brief before creating the Workcell. | N | Resolved by ADR-035 |
| CI-13 | The Live Config rule rejects every relaxation beyond the start value, yet `approval`-grade fields may grow with an approval record. | ISS-A3-14 | State that a relaxation is rejected except an increase of an `approval`-grade field that carries a valid approval record. | N | Resolved by ADR-036 |
| CI-14 | Budget exhaustion is written two ways (`waiting` with reason `budget`, or reason `budget_exhausted`). | ISS-A3-10, ISS-E-10 | Use state `waiting` with reason `budget_exhausted`. | N | Resolved by ADR-037 |
| CI-15 | Start step 15 removes the Workcell, but `done` needs a later acceptance and `request_changes` needs the Workcell. | ISS-E-04 | Keep the Workcell until the task is terminal. | Y | Resolved by ADR-024 |
| CI-16 | Record-before-execute conflicts with the order of the Live Config write, and the decision function is pure while extensions do I/O. | ISS-E-06, ISS-E-07 | Annex E proposes a write-ahead record for Live changes and a two-call protocol for extension answers. | Y | Resolved by ADR-025 |
| CI-17 | Managed-block marker forms and host names differ between documents (`claude` and `claude-code`). | ISS-C-02, ISS-C-11 | Use `<!-- plugness:begin -->` and `<!-- plugness:end -->`; use `claude` and `codex` as host names everywhere. | N | Resolved by ADR-038 |
| CI-18 | The daemon's `agent` role is identified only by the session ID, so an agent shell could pose as the Main Agent. | ISS-C-03 | Issue a per-session token to the agent. | Y | Resolved by ADR-026 |
| CI-19 | Exit codes for the 8xxx codes, `trail verify`, and `golden verify` are not defined. | ISS-C-08 | Adopt the mapping proposed in Annex C. | N | Resolved by ADR-039 |
| CI-20 | The frontend protocol, the diagnostic object, and the test support lack operations that other annexes need: `query`, a `packs.lock` refresh, `origin` members, `conformance.call`. | ISS-C-19, ISS-D1-01, ISS-D1-03, ISS-F-05 | Extend Annex C and align Annex B IR-49; the frontend may not write files, so the lock refresh is a core operation. | N | Resolved by ADR-040 |
| CI-21 | Pack contents are owned by D1 in YAML and by D2 in Turtle. They shall be equal or the parity tests fail. | ISS-B-26, ISS-D2-05 | Keep one neutral IR-level table in Annex B; D1 and D2 both derive from it. | N | Resolved by ADR-041 |
| CI-22 | `path.glob` may be a string or a list, giving two snapshot IDs for one meaning. | ISS-D2-08 | Normalize to a list in the IR. | N | Resolved by ADR-042 |
| CI-23 | Canonicalization gaps: the regular-expression dialect, the order of `required` in a JSON Schema subset, the key path of a set element, and RFC 8785 fraction vectors versus integer-only hashing. | ISS-D1-05, ISS-D1-07, ISS-F-12, ISS-F-02 | Define each in Annex B IR-17 and RS-TYPE-13 and align the vectors in Annex F. | N | Resolved by ADR-042 |
| CI-24 | The ontology order resolves every conflict, so the ontology frontend never raises the irreconcilable-conflict error that the YAML frontend raises. | ISS-D2-09 | Owner confirms that deterministic ordering satisfies the conflict requirement, or the ontology frontend adds a check for equal-specificity opposing rules. | Y | Resolved by ADR-027 |
| CI-25 | The rule-ID form of the original example (`@`) is not allowed by the `RuleId` type. | ISS-D2-10 | Use the underscore form generated by D2. | N | Resolved |
| CI-26 | A rule that contradicts an explicit Blueprint value: the baseline says the Blueprint wins (D8), the shorthand design let the rule win. | ISS-D1-23 | A contradiction is an error (PLG-5003). | N | Resolved |
| CI-27 | Components without configuration (INS, WKC, TRL, RDR, FPR) cannot have a YAML and an ontology scenario. | ISS-F-10 | Use the baseline scenario `SC-runtime-baseline`; amend NFR-MNT-05. | N | Resolved by ADR-043 |
| CI-28 | Twenty-one error codes registered by D1 and D2 were missing from Annex B. | ISS-D2-03 | Registered in Annex B Section 7.6.10. Appendix C of this document gives only code ranges. | N | Resolved |
| CI-29 | Host behavior is unverified (G0-01 to G0-19). Requirements that depend on it carry `[UNVERIFIED:G0-nn]`. | Appendix B | Run the spikes before the dependent milestone; adopt the first closure plan that passes. | N | Gate (ADR-045) |
| CI-30 | Numeric parameters carry a proposed value in several annexes: `PD-B*` (Annex B), `PD-C*` (C), `PD-D1-*` (D1), `PD-E*` (E), `PD-A2-*` (A2). Each has a proposed value. | Annex B, C, D1, E, A2 | The proposed values are adopted as provisional defaults and written into the parameter catalog of Annex B; a measurement replaces them. | Y | Resolved by ADR-028 |
| CI-31 | The provisional-default tag is `[PD-nn]` in the conventions, but some annexes use a prefix (`PD-A2-nn`, `PD-B*`) to avoid colliding with the main document's DQ-1 to DQ-9. | Annex A2 | Accept the prefixed form and amend the conventions. | N | Resolved (conventions rule 2 allows an annex prefix) |
| CI-32 | Glossary and Philosophy point to annex sections by topic. Some pointers are coarse. | Glossary, Philosophy | Check each pointer when the annexes are frozen. | N | Resolved by ADR-046 |
| CI-33 | Unknown model price: DR-BUD-01 stopped the next turn, RT-CMP-14 costed at the highest price. | Found by test design (TC-OBS-060) | The highest price with `estimated: true` (Annex A3 DR-BUD-01 amended). | Y | Resolved by ADR-048 |
| CI-34 | Reason string of an egress denial (header, body, Trail record) differed between A1 and C. | Found by test design (conflict 1) | A refused proxy request carries one reason string in the header `X-Plugness-Reason`, in the JSON body, and in the Trail `egress` record. | N | Resolved by ADR-049 |
| CI-35 | DR-DOM-09 allowed nested Domain paths, CHK-6011 rejects them. | Found by test design (conflict 2) | Domain `paths` shall not be equal and shall not be nested. | N | Resolved by ADR-050 |
| CI-36 | Connector and Egress size field: `max_bytes` or `max_response_bytes`. | Found by test design (conflict 3) | The Egress field is `max_response_bytes` (default 10485760). | N | Resolved by ADR-051 |
| CI-37 | A rejected Ledger transition: recorded in the Trail (A2) or only for three causes (E). | Found by test design (conflict 4) | A rejected transition returns the error `transition_rejected` (`PLG-9058`) with `from`, `to`, `cause`; it changes no row. | N | Resolved by ADR-052 |
| CI-38 | The second commit failure at the end of a step: `failed(setup_failed)` (A2) but not in the T13 reasons (E). | Found by test design (conflict 5) | The second failure of the end-of-step Workcell commit for the same task is transition T13 `running -> failed` with reason `setup_failed`. | N | Resolved by ADR-053 |
| CI-39 | PLG-9023 had no operation for the knowledge-index pin. | Found by test design (conflict 6) | A `knowledge.search` call in the context of a session (role `agent`, or an operator call that names a `session`) that carries an `index_version` other than the pinned one is rejected with `PLG-9023` (`immutable_start_value`). | N | Resolved by ADR-054 |
| CI-40 | Exit code of a rejected `live` or `control` command: 1 (A3) or 3 (C). | Found by test design (conflict 7) | A rejected `live set` (immutable field, unknown field, relaxation beyond the start value) and a refused `control` command (issuer not allowed, `change-class` needs approval) exit with 3. | N | Resolved by ADR-055 |
| CI-41 | Tamper label of `trail verify`: `hash` (A3) or `payload_mismatch` (E). | Found by test design (conflict 8) | The causes are `gap`, `prev_mismatch`, `hash_mismatch`, `payload_mismatch`, `head_mismatch`. | N | Resolved by ADR-056 |
| CI-42 | Code and reason when a command is refused because the stop flag is set. | Found by test design (conflict 9) | A Control command that is not valid after `stop` (`resume`, `pause`, `change-class`) is refused with `CONTROL_BAD_STATE` (`PLG-9040`) and the reason `already_stopping` (state `stopping`) or `already_stopped` (state `stopped`). | N | Resolved by ADR-057 |
| CI-43 | A webhook notifier without a target: PLG-3105 (A3) or PLG-3114 (B). | Found by test design (conflict 10) | `approvals.notify_target` is a conditional field: required when `notify` is `file` or `webhook`, forbidden when `stdout`. | N | Resolved by ADR-058 |
| CI-44 | Field names of a Watch alarm differed between A3 and B. | Found by test design (conflict 11) | An alarm has exactly the fields of Annex B: `id`, `metric`, `op` (`gt`, `gte`, `lt`, `lte`), `threshold`, `window` (default `5m`), `domain`, `blueprint`. | N | Resolved by ADR-059 |
| CI-45 | Result Cache input normalization: inner white space collapsed or not. | Found by test design (conflict 12) | The input is normalized by: Unicode NFC, line ends to LF, outer white space removed, object keys sorted. | Y | Resolved by ADR-060 |
| CI-46 | Intent Router keyword rule: whole word (A2) or substring (B). | Found by test design (conflict 13) | A keyword matches when it is a substring of the request text after NFC normalization and simple case folding. | Y | Resolved by ADR-061 |
| CI-47 | Default lease time and retry limits differed in A2, B, E. | Found by test design (conflict 14) | Defaults and names are those of Annex B: `dispatch.lease` 10m, `dispatch.heartbeat` 1m (lease at least 3 x heartbeat), `dispatch.max_concurrent` 4, `scale.max` 4 (1 to 1024), `scale.k` 1, `scale.interval` 30s, `scale.idle_timeout` 10m, `scale.retries.max` 3, `retries.backoff_base` 5s, `retries.backoff_cap` 5m, `retries.jitter_permille` 100. | N | Resolved by ADR-062 |
| CI-48 | Lease expiry boundary: `lease_expires <= clock` or `<`. | Found by test design (conflict 15) | A lease is expired when `lease_expires <= clock`, and valid when `lease_expires > clock`. | N | Resolved by ADR-063 |
| CI-49 | What counts as a concurrency slot. | Found by test design (conflict 16) | A slot is occupied by a task in `claimed`, `running`, `waiting`, `checking`, `reconcile`, or `cancelling`. | Y | Resolved by ADR-064 |
| CI-50 | Defaults and names: `allowed_paths`, Input Shield fields, secret mask format. | Found by test design (conflict 17) | (a) `Shield.output.allowed_paths` defaults to `["**"]`; the Fence and the Policy still bind the writes, and a project narrows the list explicitly. | Y | Resolved by ADR-065 |
| CI-51 | Unparsable shell syntax with no matching rule: `no_rule` or `parse_unsupported`. | Found by test design (conflict 18) | The reason is `no_rule` when no rule matches, and `rule:<id>` when a rule without `argv` matches. | N | Resolved by ADR-066 |
| CI-52 | Extension hash field: `code_sha256` (B) or `spec.sha256` (C). | Found by test design (conflict 19) | The field is `Extension.spec.code_sha256`. | N | Resolved by ADR-067 |
| CI-53 | Begin marker of the managed instruction block with an attribute (E) or without (C). | Found by test design (conflict 20) | The marker lines are exactly `<!-- plugness:begin -->` and `<!-- plugness:end -->`. | N | Resolved by ADR-068 |
| CI-54 | `plan --json` members: Annex B and Annex C differed. | Found by test design (conflict 21) | One object: `snapshot_id`, `ir_version`, `resolver_version`, `host` (`name`, `version`, `version_range`, `manifest_version`), `blueprint`, `components` (`component`, `required`, `achievable`, `measured`, `mechanism`, `status`, `note`), `files` (`path`, `action`, `managed`, `summary`, `sha256`), `plugness_tools`, `suggestions` (`kind`, `rules`, `tools`, `text`), `proposals`, `diagnostics`, `result` (`status`, `errors`, `warnings`). | N | Resolved by ADR-069 |
| CI-55 | `applied.json` layout: Annex C or Annex E. | Found by test design (conflict 22) | The layout is that of Annex C Section 7.5.4: `schema`, `snapshot_id`, `hosts.<h>.manifest_version`, `hosts.<h>.files[]` with `path`, `kind`, `managed_sha256`, `entries`, `block_lines`. | N | Resolved by ADR-070 |
| CI-56 | IPv6 literals in an Egress allow entry; `fence.paths` outside the root by a link; port in an allow entry. | Found by test design (conflict 23) | (a) An IPv4 or IPv6 literal (any form, bracketed or not) in `Egress.allow` gives `PLG-6018`; this check runs on the entry text before the `HostPattern` type check, so `PLG-3107` is not reported for it. | N | Resolved by ADR-071 |
| CI-57 | JSON-RPC code -32004: `frontend_failure` (C) or -32603 (D1). | Found by test design (conflict 24) | A failure inside a frontend (caught panic, unreadable executable or embedded asset) is `-32004` with `data.reason` `frontend_failure`. | N | Resolved by ADR-072 |
| CI-58 | Other name conflicts settled in the same pass: the level-below-required reason. | Found by test design (other name conflicts) | The decision reason for a measured level below the required level is `enforcement_below_required` (`PLG-9008`) in every annex. | N | Resolved by ADR-073 |
| CI-59 | Missing session ID on resume: `setup_failed` (A2) or `resume_failed` (E). | Found by test design (second batch, conflict 1) | `failed(resume_failed)`; Trail reason `no_session_id`. | N | Resolved by ADR-074 |
| CI-60 | Notifier or OTLP export without a target or endpoint: `PLG-3105` (A3) or `PLG-3114` (B); OTLP interval and grade names. | Found by test design (second batch, conflict 2) | `PLG-3114`; the OTLP names, default, and grade of Annex B. | N | Resolved by ADR-075 |
| CI-61 | Reason of a rejected `live set` for an immutable field: `immutable` (A3) or `immutable_field` (E). | Found by test design (second batch, conflict 3) | `immutable_field`; `schema_invalid` for an unknown key. | N | Resolved by ADR-076 |
| CI-62 | Budget names `wait_timeout`, `estimate.max_output_tokens`, limits and price layout (A3) against Annex B. | Found by test design (second batch, conflict 4) | The names of Annex B (`waiting_timeout`, `pricing.models{}.max_output_tokens`, `limits.*_usd`). | N | Resolved by ADR-077 |
| CI-63 | Defaults of `approvals.timeout` (E 10m, B 15m) and `Cache.ttl` (E 24h, B 1h). | Found by test design (second batch, conflict 5 and 6) | `15m` and `1h`. | N | Resolved by ADR-078 |
| CI-64 | `waiting_timeout`: owner `Operations` and 24h (E) or `Budget` and 1h (B). | Found by test design (second batch, conflict 7) | `Budget.spec.waiting_timeout`, `1h`; `waiting(input)` uses `approvals.timeout`. | Y | Resolved by ADR-079 |
| CI-65 | Cost rounding once per turn (E) or per token kind (A3, B); estimate `bytes_per_token` 3 (E) or 2 (A3). | Found by test design (second batch, conflict 8) | Round up per token kind, then add; `bytes_per_token` 2. | N | Resolved by ADR-080 |
| CI-66 | Cache key: inner white space collapsed (B RS-CACHE-05) or kept (B RS-PARAM-96). | Found by test design (second batch, conflict 9) | Not collapsed (ADR-060 applied to RS-CACHE-05). | N | Resolved by ADR-081 |
| CI-67 | Code for duplicate ids, self reference of `delegate[].to`, a glob with brackets, and a conditional field. | Found by test design (second batch, conflict 10) | Annex B Section 7.7: `PLG-3107`, `PLG-3110`, `PLG-3114`, `PLG-3115` by violation kind. | N | Resolved by ADR-082 |
| CI-68 | Key form of a Live Config entry differed across A3, B, C, D1, E, F. | Found by test design (second batch, conflict 11) | `<Kind>/<name>:<keyPath>` or a reserved `control.<name>` key. | N | Resolved by ADR-083 |
| CI-69 | Live records: revision counter scope, history and `config_change` fields, `recovered` marker, `control.steer`. | Found by test design (second batch, other conflicts) | Annex E governs the records; Annex C governs the CLI. | N | Resolved by ADR-084 |
| CI-70 | Annex A3 used `Project.control.stop_grace` and `Project.approvals.grant_ttl`, which Annex B did not define. | Found when the reconciliation was checked | Both are fields of Annex B with the values and grades of Annex A3. | N | Resolved by ADR-085 |
| CI-71 | Annex A2 and a few rows of other annexes named errors only by a range (`PLG-9xxx`, `PLG-3xxx`, and so on), so the expected error of a requirement was not testable. | Found when the error codes of the test cases were checked against the requirements | Each such row names the exact code of the Annex B catalog; eleven codes (PLG-6030, PLG-7011, PLG-7012, PLG-9066 to PLG-9073) are registered in Annex B Section 7.6.10; DR-SVL-01 separates the `queued` and `claimed` cases. | N | Resolved by ADR-086 |
| CI-72 | The reason and code for a hook call with invalid input or an unknown event were not defined; test design needed them. | Found by test design (TC-INT-149) | Deny with PLG-9074 or PLG-9075. | N | Resolved by ADR-087 |

### F.4 Status

All items of F.3 are closed. Every owner decision was taken on 2026-11-05 by delegation and is recorded as ADR-018 to ADR-084 in Annex G Section 11. They bind the set from that date, and the owner may reverse any of them (Annex G Section 12). CI-29 is a gate, not an issue: it can only be passed on a real host, and Appendix B.2 and Annex F (VT-G0) say how.

*End of document.*
