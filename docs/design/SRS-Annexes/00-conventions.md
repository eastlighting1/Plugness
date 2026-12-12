# SRS Annex Conventions (PLG-SRS-001, normative for all annexes)

This file defines how every annex of the Plugness SRS is written. Authors of annexes shall follow it. The main document is `Implement/docs/design/SRS.md`. Read it first (Sections 1–3 and Appendices A–E).

## 1 Document Set and Precedence

| File | Annex | Content |
| --- | --- | --- |
| `docs/design/SRS.md` | Main | IEEE 830 outline. Feature-level requirements `FR-*`, `NFR-*`, `EI-*`. |
| `A1-components-space-boundary.md` | A1 | Detailed requirements for DOM, WCL, TPT, HDL, DSP, WEB, EGR, PCN, LNK, HUB, FNC, POL, ISH, OSH, CRB. |
| `A2-components-execution-information.md` | A2 | Detailed requirements for BPT, BRF, CLS, INS, RTR, DSC, RCH, SCL, OCK, WKC, SVL, SWS, ART, LDG, KIX. |
| `A3-components-observation-core.md` | A3 | Detailed requirements for WCH, TRL, CTL, ATT, BUD and core services RBL, RDR, LIV, FPR. |
| `B-ir-and-resource-specification.md` | B | IR, envelope, 14 resource kinds + Extension at field level, canonicalization, semantic checks, error catalog, parameter catalog. |
| `C-interface-specification.md` | C | Frontend protocol, daemon IPC, CLI reference, MCP tools, library API, host mapping, extension and backend interfaces. |
| `D1-yaml-frontend-specification.md` | D1 | YAML frontend at implementation-requirement level, including pack contents. |
| `D2-ontology-frontend-specification.md` | D2 | Ontology frontend: vocabulary, shapes, inference, ordering, grounding. |
| `E-runtime-behavior-specification.md` | E | Lifecycle, decision algorithm, live config, turn loop, ledger, delegation, recovery, trail, fingerprint, computations, data dictionary. |
| `F-verification-specification.md` | F | Scenario catalog, conformance vectors, fault injection, performance protocol, evaluation, requirement-to-test traceability. |
| `G-design-baseline.md` | G | Design baseline: user requirements R1–R10, principles P-01..P-10, rules D1..D11, separation principles S-01..S-09, amendments X-01..X-09, additional considerations A-01..A-15, ADR-001..ADR-017, component groups, legacy identifiers. Read-only reference for all other annexes. |

**Precedence.** A detailed requirement (DR, RS, IF, YF, OF, RT, VT) refines exactly one parent requirement of the main document or of another annex. A parent is satisfied only if all requirements that trace to it are satisfied. If a detailed requirement conflicts with its parent, the author shall not resolve it silently. The author records the conflict in the final section "Issues Found" of the annex.

## 2 Language and Naming

- English. Keep identifiers, keys, commands, file names, and error codes exactly as in Annex G and the main document.
- Cite design content only by internal IDs (Annex G items such as `R3`, `P-04`, `D5`, `S-02`, `ADR-007`; IDs of other annexes; `AC-<CODE>-<n>` legacy keys). Do not name or link any file, folder, or section outside `Implement/`. Write all text in English.
- Use the terms in Section 1.3 of `docs/design/SRS.md`. Component codes: DOM, WCL, TPT, HDL, DSP, WEB, EGR, PCN, LNK, HUB, FNC, POL, ISH, OSH, CRB, BPT, BRF, CLS, INS, RTR, DSC, RCH, SCL, OCK, WKC, SVL, SWS, ART, LDG, KIX, WCH, TRL, CTL, ATT, BUD; core services RBL, RDR, LIV, FPR.
- Repositories: P = `plugness` (reference implementation), Y = `plugness-iac` (YAML), O = `plugness-onto` (ontology).

## 3 Requirement IDs

| Prefix | Used in | Form | Meaning |
| --- | --- | --- | --- |
| `DR-<CODE>-<nn>` | A1–A3 | `DR-DOM-01` | Detailed requirement. For each acceptance criterion `AC-<CODE>-<n>` in Annex G section 10 (legacy keys) there shall be exactly one DR with `nn` = `n` padded to two digits (`AC-DOM-1` → `DR-DOM-01`). Requirements that the author adds beyond the ACs continue at the next free number and are tagged `PROPOSED`. |
| `RS-<KIND>-<nn>` | B | `RS-BLUEPRINT-03` | Resource specification requirement (field-level or kind-level). |
| `IR-<nn>` | B | `IR-07` | IR-level requirement. |
| `CHK-<nnnn>` | B | `CHK-6001` | Semantic or capability check. `nnnn` is the numeric part of the error code `PLG-nnnn`. |
| `IF-<AREA>-<nn>` | C | `IF-FEP-04` | Interface requirement. AREA: FEP frontend protocol, IPC daemon, CLI, MCP, LIB library API, HOST host mapping, EXT extension, BKD backend, PRX proxy. |
| `YF-<AREA>-<nn>` | D1 | `YF-MRG-02` | YAML frontend requirement. |
| `OF-<AREA>-<nn>` | D2 | `OF-INF-03` | Ontology frontend requirement. |
| `RT-<AREA>-<nn>` | E | `RT-DEC-05` | Runtime behavior requirement. AREA: SES, DEC, LIV, TRN, LDG, DLG, REC, TRL, FPR, CMP, INS, DAT. |
| `VT-<AREA>-<nn>` / `SC-<name>` | F | `VT-FLT-04`, `SC-code-worker-basic` | Verification requirement / conformance scenario. |

IDs are unique across the whole document set. Never reuse or renumber an ID after it appears in another file. Within an annex, numbering is contiguous.

## 4 Writing Rules

1. One requirement states one obligation, with one `shall`. Use `should` and `may` only for priority `S` and `C`.
2. Every requirement is testable. State the observable result. Give numbers (limits, defaults, timeouts, counts). If the baseline gives no number, propose a value and tag it `[PD-nn]` (provisional default, ADR-028). An annex may put its own ID in the tag, for example `PD-A2-nn`, so that it does not collide with the numbers of other annexes. List the value in the annex's parameter table. Do not use "appropriate", "etc.", "as needed", "similar", or "..." in a requirement.
3. State behavior on failure: the decision (`deny`, `ask`), the reason code, or the error code `PLG-nnnn`. Fail-closed is the default (CON-8).
4. State parameters and defaults in a column, not only in prose. Use the same names as Annex G and the main document (for example `hooks.timeout: 2s`).
5. Cite sources, and cite only internal ones. In the "Src" or "Source" column write an `AC-<CODE>-<n>` legacy key, an Annex G item (`R3`, `P-04`, `D5`, `S-02`, `X-04`, `A-10`, `ADR-007`, or "Annex G section 4.3"), or an ID of another annex or of the main document (`FR-`, `NFR-`, `RT-`, `IF-`). Never cite a file, folder, or section outside `Implement/`. If no precise internal target exists, write `Baseline` (Annex G, the design baseline). If the annex author adds anything beyond the baseline, tag it `PROPOSED` and give a one-sentence rationale. Do not present a proposal as an established decision.
6. External products (Claude Code, Codex, git, SQLite, libraries): state only what Annex G or the main document states. Tag such facts `[UNVERIFIED:G0-nn]` using the IDs in `docs/design/SRS.md` Appendix B.2. Do not invent flags, event names, or payload fields of external products. When an interface must be designed, describe the Plugness side and write the host side as a requirement on the adapter.
7. Examples (JSON, YAML, Turtle, shell) are labeled "Example (non-normative)". The tables and `shall` sentences are normative.
8. Use Markdown. Use tables for requirement lists. Use fenced blocks for code. Use heading numbers (`1`, `1.1`).

## 5 Closure Rule (from `docs/design/SRS.md` Appendix B.1)

Every requirement is mandatory for the release. A limit in a host does not reduce a requirement. When a host lacks a native mechanism, the requirement is met by a Plugness-supplied mechanism. In the "Mode applicability" column, name the mechanism. Never write "partial", "not supported", or "◐/○". If you cannot see how a requirement is met in a mode, write the best candidate mechanism, tag it `[UNVERIFIED:G0-nn]`, and list the open point in "Issues Found". Do not weaken the requirement.

Mode codes for the "Mode applicability" column:

| Code | Mode |
| --- | --- |
| `LC/CC` | Library or CLI, host = Claude Code |
| `LC/CX` | Library or CLI, host = Codex |
| `HL/CC` | Headless, host = Claude Code |
| `HL/CX` | Headless, host = Codex (through the Plugness launcher, FR-HST-11) |

Mechanism names: `native` (host feature), `hook`, `approval` (Codex approval request path), `mcp-only` (built-in tools replaced by Plugness MCP tools), `launcher` (Plugness shim or `plugness run`), `proxy` (Plugness local proxy), `wrapper` (Plugness wrapper process), `core` (pure Plugness code, mode independent). When one mechanism applies to all four modes, write `all: <mechanism>`.

## 6 Milestones, Priorities, Verification

- Milestones: M0 Contract, M1 YAML frontend, M1b Ontology frontend, M2 Single session, M3 Integration, M4 Expansion A, M5 Expansion B, M6 Ontology depth, M7 Coverage. See `docs/design/SRS.md` Section 2.6.
- Priority: `M` must, `S` should, `C` could. Component requirements derived from ACs are `M` unless the source marks them otherwise. Mark an AC-derived requirement `S` only with a stated reason.
- Verification methods: U unit, P property-based, C conformance vector, F fault injection, E end-to-end with fake host, R real host, M measurement, I inspection, D demonstration.
- A verification cell shall give: method code, then a one-line procedure `Given … When … Then …` with the pass criterion.

## 7 Table Layouts

### 7.1 Component annexes (A1–A3)

Per component, use this structure:

```
### <n> <Component name> (<CODE>)
Purpose (one sentence). Milestone. Repositories (P/Y/O). Configuration location (YAML kind and field).
Parent requirements: FR-... list.

| ID | Requirement | Parameters / Defaults | Failure behavior | Verification | Mode applicability | Parent | Pri | MS |
```

After the table, add two short sub-sections when applicable: "Configuration surface" (the fields that configure this component, with change grade `immutable|tighten|free|approval` and apply point `P1–P4`, per the DR rows and Annex G section 4.4) and "Interactions" (other components it calls or is called by).

### 7.2 Other annexes

Use the table layout that fits the content. Every table has an ID column (where requirements exist), a normative statement column, a source/proposal column, and a verification column.

## 8 Completeness Rules

- No omission. Every AC of the assigned components is a DR. Every field, command, method, message, state, transition, and constant that the baseline and the main document mention appears in the annex.
- No silent invention. Anything beyond the baseline is `PROPOSED` with a rationale.
- No duplication of unrelated annexes. Link instead: `see Annex B §4.2`.
- End each annex with two sections: "Coverage Statement" (counts: ACs or items covered / total, by component) and "Issues Found" (conflicts, unknowns, and `UNVERIFIED` items; provisional defaults `PD` are listed in the parameter table, each with an ID `ISS-<annex>-<nn>`).
- Do not edit any file other than your own annex. Do not edit `docs/design/SRS.md`.
