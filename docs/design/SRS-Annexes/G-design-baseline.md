# Annex G: Design Baseline

| Item | Value |
| --- | --- |
| Document ID | PLG-SRS-001 Annex G |
| Version | 1.0 |
| Date | 2026-11-05 |
| Parent | `docs/design/SRS.md`, Section 1.6 |

## 1 Purpose

The SRS and its annexes rest on a set of user requirements, design principles, security design rules, separation principles, amendments, and architecture decisions. This annex states each of them in full so that the SRS set is **self-contained**. Every other file in the set cites these items by ID (for example `D2`, `P-06`, `ADR-007`, `S-03`) and does not cite any document outside the `Implement/` folder.

These items are the baseline. A requirement that departs from the baseline shall say so and shall be recorded as an issue.

## 2 User Requirements (R1–R10)

| ID | User requirement |
| --- | --- |
| R1 | Plugness shall be provided as a library for npm and for PyPI. (Packaging is deferred in this release; see `docs/design/SRS.md` NFR-OTH-05.) |
| R2 | The implementation language of the internals is chosen for the need. The chosen core language is Rust (ADR-001). |
| R3 | All 35 components and 4 core services shall be implemented, at least at the level that the original definition requires. |
| R4 | The system shall support three usage modes: library import, CLI, and headless host integration. More modes may be added if needed. A daemon mode was added. |
| R5 | The services shall be configured declaratively, as infrastructure as code. Originally the configuration form was YAML through a rule builder. In the three-repository design, the configuration forms are YAML and ontology, both compiling to the IR. |
| R6 | The system shall be plug-and-play. |
| R7 | Required complexity is allowed. Use shall not be complex. |
| R8 | The design shall follow the harness-engineering principles stated in this annex (Section 3 and 4): separation of instruction, evidence, and authority; external state; completion by evidence; idempotency. Standing instructions (such as generated instruction-file blocks) are static and hold no run state. |
| R9 | The design documents shall be written in a controlled technical style (short sentences, one idea per paragraph, one meaning per term). |
| R10 | (added with the three-repository design) Different configuration forms with the same meaning shall give the same IR. |

## 3 Design Principles (P-01–P-10)

| ID | Principle | Consequence |
| --- | --- | --- |
| P-01 | Declaration is data. The core makes decisions. | Configuration files do not run code. A decision is a pure function (D1). |
| P-02 | There is one core. There are many surfaces. | Library, CLI, headless, and daemon modes call the same core. |
| P-03 | Safe by default. Easy to start. | The default decision is deny (D2). Bundled packs give a safe allow list. |
| P-04 | Show the enforcement level honestly. | The declared level and the measured level are separate (D11). If the measured level is below the required level, the session does not start. |
| P-05 | Show complexity step by step. | A user starts with about five concepts. Defaults fill the rest. |
| P-06 | Check every input. Enforce authority outside the model. | Rule 1 and Rule 2 below. |
| P-07 | State is kept outside. Instructions and state are not mixed. | State lives in the Ledger, the Trail, and the Session Volume. Instruction files hold no state. |
| P-08 | Completion is judged by evidence. | A completion report is not acceptance. An Output Check result and an artifact version are the basis of acceptance. |
| P-09 | Every run can be reproduced. | Run Fingerprint, snapshots, and revisions allow a decision to be replayed. |
| P-10 | Complexity is justified by measurement. | A new feature is added together with a way to verify it. Agent count or feature count is not a maturity measure. |

**Precedence.** If principles conflict, P-06 has priority, then P-04, then P-01. Safety principles come before convenience principles.

## 4 Security Design Rules

### 4.1 Why agents differ from ordinary server software

- **Execution logic.** Ordinary code is deterministic. A model is probabilistic.
- **Data and command.** In ordinary software, data does not act as a command. In an agent, data may act as a command (prompt injection).
- **Authority enforcement.** In ordinary software, the operating environment enforces authority outside the program. For an agent, Plugness enforces authority outside the model.

### 4.2 Rules

| ID | Rule |
| --- | --- |
| Rule 1 | Input checks apply to all input: user requests, tool results, retrieval results, and messages from other agents. |
| Rule 2 | Authority is enforced outside the model. A prohibiting sentence in a prompt is not an authority control. |

**Thesis.** The model proposes. The Plugness policy core decides. The thesis is made concrete by D1–D11.

### 4.3 Design rules D1–D11

| ID | Rule |
| --- | --- |
| D1 | Policy is defined as a data file of the project. A decision is made by a pure function of the policy core. |
| D2 | The default is deny. A request that no rule covers is denied. A checker error is denied. |
| D3 | Model output is limited by a schema. If validation fails, the output goes to a fixed replacement path. |
| D4 | State changes are managed by state machines. State machines are defined in the Plugness core. A project does not change them. |
| D5 | Numeric limits are fixed values in configuration files. |
| D6 | Record first, then execute. The audit record is append-only. |
| D7 | Every session has a Run Fingerprint. Its items are: Plugness version, SDK or driver version, host binary version (`claude`, `codex`), Blueprint hash, merged configuration hash, extension code hash, and the Live Config revision at start. (Annex E extends the list.) |
| D8 | The merge order is fixed: Plugness defaults, packs (in the order of `use:`), the project file, the Blueprint (its packs first), then run arguments. A later value overrides an earlier one. A value that exceeds the project's `limits` is not overridden. It is a configuration error. The merge result is stored as the start snapshot. User-global settings (`~/.claude`, `~/.codex`) are not read. |
| D9 | Project extension code follows a contract. It is loaded in the declared order. Each call has a timeout. A timeout or exception is a denial. An extension can make a decision stricter only. The final decision is the stricter of the rule decision and the extension decisions. The strictness order is deny, ask, allow. |
| D10 | External infrastructure sits behind a Backend interface. A Backend is a replaceable interface through which Plugness uses external infrastructure. The default implementation is local. A project replaces it by an adapter. |
| D11 | For a control that Plugness cannot enforce itself, the enforcement level is measured. A Blueprint declares a required level. If the measured level is lower than the required level, Plugness does not start the session. A session started by the host (headless mode) cannot be prevented by Plugness. In that case the hook denies every call. |

### 4.4 Change grades and apply points

Every setting has one change grade. Annex B applies them field by field.

| Grade | Meaning |
| --- | --- |
| immutable | Cannot change during a session. A new session is needed. |
| tighten | Can change only in the stricter direction. A relaxation applies from the next session. |
| free | Can change in both directions. Only values unrelated to security boundaries have this grade. |
| approval | An increase needs an approval record from Human Attach. |

| Apply point | Meaning |
| --- | --- |
| P1 | Next decision: the next tool decision, proxy request, or check. It applies inside a turn. |
| P2 | Next turn: after the current turn ends and before the next input is sent. |
| P3 | Next cycle: when a layer outside the session (dispatcher, scaler) next runs. |
| P4 | Next session. All immutable items apply at P4. |

Combination rules for tighten-only fields: sets use start ∩ live; upper limits use min(start, live); lower limits use max(start, live); decision rules evaluate start and live policy and use the stricter result.

## 5 Separation Principles (S-01–S-09)

These principles split Plugness into three repositories: `plugness` (reference implementation), `plugness-iac` (YAML), `plugness-onto` (ontology).

| ID | Principle |
| --- | --- |
| S-01 | Decision and execution are done only by the reference implementation. A frontend does not decide. |
| S-02 | Three contracts connect the repositories: the IR, the frontend protocol, and the conformance scenarios. There is no other coupling. |
| S-03 | The runtime paths (hook, session, daemon) do not call a frontend. A frontend runs only at `validate`, `plan`, `apply`, `freeze`, and `run` start. |
| S-04 | The meaning of `spec` (fields, change grade, apply point, merge rule) is defined by the core. A frontend defines surface syntax and composition. |
| S-05 | All frontends give the same IR for the same scenario (parity test). |
| S-06 | Safe defaults are in the core. Without a frontend or a pack, the default decision is deny. |
| S-07 | The reference implementation is a demonstration. Completion means each of the 35 components and 4 core services has evidence that it works. Depth is limited to demonstration level. |
| S-08 | Every setting of every service shall have a representation in both the YAML fields and the ontology vocabulary. |
| S-09 | The two configuration forms have the same function. A feature found in only one form shall be an authoring convenience that does not widen what can be configured. The user chooses the familiar form. |

## 6 Amendments (X-01–X-09)

These amendments were made to the original definition when the implementation was designed. They are part of the baseline.

| ID | Original statement | Amendment |
| --- | --- | --- |
| X-01 | The Reader is initially a common module in Python. | The Reader and the Rule Builder logic are in the Rust core so that the npm and PyPI packages share them. |
| X-02 | The Codex adapter uses the SDK `thread.run()`. | The Codex adapter uses the App Server protocol by default. The SDK is optional. The App Server forwards command approval requests as server requests, which allows a decision before an internal tool runs. `[UNVERIFIED:G0-05]` |
| X-03 | In a Python implementation, Codex must be called as a CLI subprocess in JSON output mode. | Not applied. A Python SDK can control the App Server by JSON-RPC. |
| X-04 | The Plugness process runs the SDK inside itself. | In headless mode, the host owns the process. "Do not start the session" (D11) becomes "deny every call". |
| X-05 | The Ledger states are `queued → claimed → running → checking → done \| failed`. | Add `waiting`, `reconcile`, `cancelling`, `cancelled` (ADR-006). |
| X-06 | Rules are described as `rules` (target, when, apply). Later parts are centered on Blueprints. | `rules` is a shorthand. The rule builder compiles it into Blueprint, Policy, and Check resources. |
| X-07 | YAML aliases are limited in depth if supported. | Aliases, tags, and merge keys are rejected. Reuse is by `use:` (ADR-009). |
| X-08 | The project setting is the default and the Blueprint overrides it. | Add `Project.spec.limits`. A lower layer that exceeds `limits` is an error. |
| X-09 | The implementation stages have no Reader, Rule Builder, or packaging. | Add stage 0 (foundation) and stage 5 (stabilization). |

## 7 Additional Considerations (A-01–A-15)

| ID | Item | Reason |
| --- | --- | --- |
| A-01 | Windows and Linux support (no macOS) | The user's development environment is Windows. File rename, locking, and process models differ. |
| A-02 | Security and supply chain of Plugness itself | A security tool is itself a target. |
| A-03 | Host version change | Host features change independently. Use capability manifests and measurement. |
| A-04 | Schema versions and migration | The YAML is infrastructure code. A schema change breaks user files. |
| A-05 | Error diagnostic experience | Without a UI, error messages are the only guidance. |
| A-06 | Editor support | JSON Schemas give completion and instant validation. |
| A-07 | Latency budget | Headless mode runs a hook for every tool call. |
| A-08 | Idempotency and reconciliation of write tools | Retrying an external write with no response creates duplicates. |
| A-09 | Delegation tools for the Main Agent | The Main Agent needs a surface to create and end Sub-agents. |
| A-10 | Static instruction generation | Generate managed blocks in instruction files with no state and within size limits. |
| A-11 | Telemetry policy | Default: nothing leaves the machine. OpenTelemetry export is opt-in. |
| A-12 | Offline operation | The core works without a network. Nothing is downloaded at install time. |
| A-13 | Privacy and retention | Trail, Ledger, and Session Volume hold personal data. Retention and deletion are needed. |
| A-14 | Monorepo and multiple Domains | One project may have several Domains. |
| A-15 | Name availability | Package names were not confirmed to be available. |

## 8 Architecture Decisions (ADR)

Status "confirmed" means the project owner approved the decision. Status "proposed" meant that it came with the three-repository design and was pending. All such decisions were confirmed on 2026-11-05 (ADR-032).

| ID | Decision | Status |
| --- | --- | --- |
| ADR-001 | The core is implemented in Rust. The npm package wraps it with napi-rs and the PyPI package wraps it with PyO3. A fallback is bundled executables called over JSON-RPC. | confirmed |
| ADR-002 | Claude Code integration uses hooks as the default path. The SDK is an optional path. | confirmed |
| ADR-003 | Codex integration uses the App Server protocol as the default path. | confirmed |
| ADR-004 | Configuration is a YAML resource with `apiVersion`, `kind`, `spec`. Bundled packs simplify the start. | confirmed |
| ADR-005 | `apply` generates host files, with managed markers, backup, and drift check. | confirmed |
| ADR-006 | Add four Ledger states: `waiting`, `reconcile`, `cancelling`, `cancelled`. | confirmed |
| ADR-007 | In headless mode, security-event hooks fail closed. | confirmed |
| ADR-008 | Conditions are structured YAML only. No expression language in v1. | confirmed |
| ADR-009 | YAML aliases, tags, and merge keys are rejected. | confirmed |
| ADR-010 | Live Config is stored in files. | confirmed |
| ADR-011 | Frontends are separated from the core by a protocol. The IR is the contract. | confirmed (ADR-032) |
| ADR-012 | A hook never compiles configuration. If sources changed after the snapshot, security-event hooks deny and tell the user to run `plugness apply`. | confirmed (ADR-032) |
| ADR-013 | A project uses exactly one frontend. | confirmed (ADR-032) |
| ADR-014 | Ontology inference uses a fixed rule profile (a subset of OWL 2 RL level). No DL reasoner. | confirmed (ADR-032) |
| ADR-015 | In the ontology frontend, policy rule order is: explicit priority, then decision strictness, then target specificity, then rule IRI. | confirmed (ADR-032) |
| ADR-016 | The core does not trust frontend output and validates the IR again. | confirmed (ADR-032) |
| ADR-017 | Frontends are connected through IR-based, meaning-preserving conversion (`export`). No direct converters and no round-trip editing. | confirmed (ADR-032) |

## 9 Component Groups

The 35 components are in five groups. The groups are used in the SRS to organize requirements.

| Group | Components |
| --- | --- |
| Space and relations | DOM, WCL, TPT, HDL, DSP, WEB, EGR, PCN, LNK, HUB |
| Boundary and authority | FNC, POL, ISH, OSH, CRB |
| Request and execution | BPT, BRF, CLS, INS, RTR, DSC, RCH, SCL, OCK |
| Information and memory | WKC, SVL, SWS, ART, LDG, KIX |
| Observation and intervention | WCH, TRL, CTL, ATT, BUD |

Core services (not components): RBL, RDR, LIV, FPR.

## 10 Legacy Identifiers

- **Acceptance-criterion keys.** Each component annex row `DR-<CODE>-<nn>` has the stable legacy key `AC-<CODE>-<n>` (the same number without padding). For example, `DR-DOM-01` is `AC-DOM-1`. The key is only a name. All content is in the DR row. Rows added by the annex authors have no legacy key and are tagged `PROPOSED`.
- **G0 checks.** The G0-nn checks are defined in `docs/design/SRS.md` Appendix B.2.
- **Verification method codes.** See `docs/design/SRS.md` Appendix D.

## 11 Decisions Taken by Delegation (2026-11-05)

The project owner delegated the open owner decisions of the SRS set to the document author and asked for a judgment on their appropriateness. The author took the decisions below on the stated reasons. They bind the SRS set from this date. Where an annex still says that an item needs owner approval or owner confirmation, and the item is named below, this section governs. They are **provisional in one sense**: the owner may reverse any of them. A reversal is recorded as a new row that supersedes the old one (Section 12). The tag `PROPOSED` on the IDs named in the "Affects" column is lifted by these decisions.

| ID | Decision | Reason | Affects | Resolves |
| --- | --- | --- | --- | --- |
| ADR-018 | The seven added Ledger transitions are accepted: `claimed → failed`, `waiting → failed`, `running → queued`, `cancelling → queued`, `cancelling → reconcile`, `reconcile → cancelled`, `cancelling → failed`. The Output Check result `error` ends in `checking → failed` with reason `check_error` after a bounded re-run and a Human Attach request. | Other accepted rules (retry after host loss, failure in a start step, cancel with an unknown write) cannot work without them. An undefined transition is forbidden by D4, so the table has to grow. | RT-LDG-23 to RT-LDG-28, RT-LDG-42, DR-OCK-08, DR-LDG-07, `docs/design/SRS.md` 3.4.3 | CI-02, CI-10 |
| ADR-019 | `Project.spec.control` has two fields: `allow` (the commands) and `issuers` (the principals that may issue them). | One field was used for both meanings. The check on who issues a command needs a list of principals, and the default list held command names. | `spec.control.issuers`, RS-PARAM-25 | CI-04 |
| ADR-020 | `Blueprint.spec.egress` names the `Egress` resource and is required when `web` is `on` or when `fence.net` is `egress`. | The check CHK-6010 cannot be made without a link from a Blueprint to an Egress resource. | `spec.egress` in Annex B | CI-05 |
| ADR-021 | The Egress Proxy is hosted by the daemon when one runs, and otherwise by a session-scoped wrapper process. | A single session must work without a daemon, and each session needs its own proxy. | DR-EGR-01 | CI-07 |
| ADR-022 | For a Blueprint with a read-only fence, the no-progress rule uses "no new distinct call" instead of "diff unchanged". | A read-only Workcell never changes, so the diff rule would stop a reviewer that works correctly. | DR-OCK-09 | CI-10 |
| ADR-023 | An agent tool, `plugness_note_append`, makes shared notes append-only. `plugness_link` carries Agent Link calls and `plugness_control` carries the Control commands of a Main Agent. The build adds the Plugness tools that a session is granted to its effective tool list, and `plan` shows them. The Blueprint author does not list them. | No host offers append-only paths, so only a Plugness operation can guarantee append-only notes (closure rule). Without the addition, the Tool Port comparison would fail for a correct session. | FR-OPS-03, IF-MCP-01, IF-MCP-28, DR-SWS-02 | CI-11 |
| ADR-024 | The Workcell is kept until the task reaches a terminal state, then cleaned. | `done` needs a later acceptance and `request_changes` needs the Workcell. | FR-SES-01 step 15, Annex E start step 15 | CI-15 |
| ADR-025 | Live Config keeps its write order (file first, then the Trail record). A missing record is back-filled and marked `backfilled`. Extensions are called through the two-call protocol (`needs_extensions`). | Live validation admits only a tightening or an increase that carries an approval record. A change that takes effect a moment before its record therefore cannot allow anything new. The two-call protocol keeps the decision function pure while extensions do I/O. | RT-REC-08, RT-DEC-14 | CI-16 |
| ADR-026 | The `agent` role on the daemon needs a per-session capability token, issued at session start and stored in the Session Volume. | Without it, an agent with a shell could name another session (for example the Main Agent's) and call `task.accept`. | IF-IPC-11 | CI-18 |
| ADR-027 | The ontology frontend keeps its deterministic order (priority, strictness, specificity, IRI) and emits the warning PLG-5207 when two rules with different decisions, equal priority, and overlapping targets were ordered by strictness alone. | The strictness-first order never lets a conflict allow something. The warning keeps the conflict visible, which the principle "do not hide conflicts" asks for. Conflicts between a read-only fence and a write requirement are found by CHK-6001 on the IR for both frontends. | OF-ORD-10, PLG-5207 | CI-24 |
| ADR-028 | Every open numeric parameter (`PD-A2-*`, `PD-B*`, `PD-C*`, `PD-D1-*`, `PD-E*`) takes its proposed value as the default. The values are recorded in the parameter catalog of Annex B and are reviewed after the measurements of the verification annex. | Implementation needs a value. A measured value replaces a guess, and each value is configurable. | Annex B parameter catalog | CI-30 |
| ADR-029 | For Codex, a session started through the Plugness launcher gets the full guarantees. A deliberate run of the unwrapped host binary is detected (`unmanaged_session`), not prevented. | No integration can prevent the same OS user from running the host binary directly. Detection with a clear report is the strongest honest guarantee. | FR-HST-11, FR-HST-12 | DQ-8 |
| ADR-030 | The legacy keys `AC-<CODE>-<n>` are kept as names of the detailed requirements. | They are defined in Section 10 inside this set, so they are not references to anything outside it. Removing them would break the stable names that the annexes already use. | Annexes A1–A3 | — |
| ADR-031 | Every requirement and field tagged `PROPOSED` in the annexes is accepted. The tag stays as a provenance mark ("written beyond the original baseline"). It no longer means "pending". A defect found later is handled as a normal change (Section 12). | The set must have no pending items. Each tagged item has a stated rationale, and the mechanical checks of 2026-11-05 found no broken ID, table, or reference. The items were not all read line by line by a person, so review during implementation is expected. | All annexes, `docs/design/SRS.md` 1.6 rule 3, Glossary 4.7.4 | all `PROPOSED` |
| ADR-032 | ADR-011 to ADR-017 are confirmed. | They separate the frontends from the core by the IR, which every annex now relies on. | Section 8 | — |
| ADR-033 | The decision order is: stage 0 stop flag, stage 1 Domain check. The Domain requirement says that the Domain check is the first check after the stop flag. | Both stages deny, and a stopped session must stop first. | DR-DOM-03 | CI-06 |
| ADR-034 | `x-plugness-merge` has a fifth value, `union`, for lists to which a lower layer may only add deny patterns (Input Shield patterns, Output Shield rules). | Adding a pattern only tightens, so a union is safe. | Annex B, Annex E (RT-LIV), A1 | CI-09 |
| ADR-035 | The base commit of a Workcell is taken from the Brief values (validated at start step 1). The Fingerprint gets `brief_hash`, the SHA-256 of the canonical JSON of the Brief template hash and the Brief values, computed at step 4. The step order does not change. | Step 6 (Workcell) runs before step 7 (render). Values exist before rendering, so no reorder and no renumbering is needed. | FR-FPR-01, FR-SES-01, RT-SES, RT-FPR, DR-FPR, DR-WCL | CI-12 |
| ADR-036 | A relaxation beyond the start value is rejected, except an increase of an `approval`-grade field that carries a valid approval record. | This is the meaning of the approval grade. | DR-LIV, RT-LIV | CI-13 |
| ADR-037 | Budget exhaustion sets the state `waiting` with reason `budget_exhausted`. | One spelling for one condition. | DR-BUD-06, RT-LDG, RT-CMP | CI-14 |
| ADR-038 | Host identifiers in commands and files are `claude` and `codex`. The managed-block markers are `<!-- plugness:begin -->` and `<!-- plugness:end -->`. | One form for each, used by the CLI, the hook, and the generated files. | Annexes C, D1, A1–A3, E, F, `docs/design/SRS.md` | CI-17 |
| ADR-039 | The exit-code mapping of Annex C (including `PLG-8xxx`, `trail verify`, `golden verify`) is adopted. | Scripts and CI need defined exit codes. | Annex C | CI-19 |
| ADR-040 | Annex C is extended with: the optional frontend method `query`; the diagnostic members `keyPath`, `resource`, `origin`; the core operation `plugness pack lock` that refreshes `packs.lock` (a frontend never writes files); and the test-support operations (`conformance.call`, library `hook.decide`, a bless command). | Other annexes already rely on them. | Annex C, Annex B IR-49, D1, D2, F | CI-20 |
| ADR-041 | Annex B owns the neutral table of pack contents at IR level. D1 (YAML) and D2 (Turtle) are derived from it and shall be equal to it. | Unequal packs would fail the parity tests. | Annex B, D1, D2 | CI-21 |
| ADR-042 | (a) `path.glob` is always a list of strings in the IR. (b) The `Regex` dialect is linear time, without back-references, look-around, or inline flags. (c) The `required` array of a JSON Schema subset is a sorted set. (d) The key path of a set element is `<path>[<canonical value>]`, for example `spec.tools[Read]`. (e) Snapshot-ID vectors use integers only. | Each removes a way for two frontends to give two IRs for one meaning. | Annex B, D1, D2, F | CI-22, CI-23 |
| ADR-043 | Components without configuration (INS, WKC, TRL, RDR, FPR) are covered by the scenario `SC-runtime-baseline`. NFR-MNT-05 is amended accordingly. | They have nothing to compile in two notations. | `docs/design/SRS.md`, Annex F | CI-27 |
| ADR-044 | Every issue in the "Issues Found" sections of the annexes is dispositioned: the proposed resolution of the issue is adopted, and the annex text reflects it. Open numeric tags `[PD-*]` are the provisional defaults of ADR-028. | The set shall hold no pending issue. | All annexes | all `ISS-*` |
| ADR-045 | The checks of host behavior (G0-01 to G0-19) are **gates**, not issues. A gate is bound to a milestone and has a closure plan (`docs/design/SRS.md` Appendix B.2) and a spike test (Annex F, VT-G0). The set cannot settle a gate by judgment, because it needs a real host. A gate that fails all plans raises a Change Request. | An honest state: the requirement stands, and the way to prove it is planned. | Appendix B, Annex F | CI-29 |
| ADR-046 | Source and pointer cells in the Glossary and Philosophy that name an annex are accepted at annex or section level. They were checked mechanically for section pointers. | The pointers resolve. | Glossary, Philosophy | CI-32 |
| ADR-047 | The open decisions DQ-1 to DQ-9 of Appendix B.5 are decided as written in that appendix. | Each has a decision and a reason there. | `docs/design/SRS.md` Appendix B.5 | DQ-1 to DQ-9 |
| ADR-048 | A model that is missing from the price table is costed at the highest price in the table and marked `estimated: true`. The estimate is never shown as measured. | A budget is a cost ceiling, not an authority control. The highest price never underestimates, so the ceiling holds without stopping work for a missing table row. It matches the rule for unknown usage. | DR-BUD-01, RT-CMP-14 | CI-33 |
| ADR-049 | A refused proxy request carries one reason string in the header `X-Plugness-Reason`, in the JSON body, and in the Trail `egress` record. The strings are those of IF-PRX-09: `not_in_allow_list`, `blocked_address`, `web_off`, `size_limit`, `live_unreadable`, `trail_write_failed`, `bad_target`. The hook check of the Web Gate at L1 uses `not_in_allow_list` too. The body is the JSON of IF-PRX-09, not empty. | Annex C owns strings returned over an interface (precedence rule 2). One cause has one string, so the tests need no mapping. | DR-EGR-04, DR-EGR-05, DR-EGR-06, DR-EGR-09, DR-WEB-07, IF-PRX-09, IF-PRX-11 | CI-34 |
| ADR-050 | Domain `paths` shall not be equal and shall not be nested. Two such Domains give `PLG-6011` at validate. A working directory therefore matches at most one Domain. | Annex B owns constraints (rule 1). The strict reading also removes an ambiguous match (AC-RBL-5). | DR-DOM-09, DR-DOM-06, CHK-6011, RS-PROJECT-03 | CI-35 |
| ADR-051 | The Egress field is `max_response_bytes` (default 10485760). `max_bytes` remains the name of the connector tool result limit and of the Input Shield size limit. | Annex B owns field names (rule 1). | DR-EGR-09, RS-EGRESS-04, IF-PRX-05, IF-PRX-10 | CI-36 |
| ADR-052 | A rejected transition returns the error `transition_rejected` (`PLG-9058`) with `from`, `to`, `cause`; it changes no row. It is recorded in the Trail as a `state_transition` record with `rejected: true` only for the causes `stale_coordinator`, `lease_lost`, `acceptance_invalid`, and `brief_modified`. Other rejections are returned and not recorded. | Annex E owns records (rule 3). Recording every random rejected pair would flood the chain; the four causes are the security-relevant ones. `illegal_transition` is no longer used. | DR-LDG-06, DR-LDG-07, DR-BRF-04, RT-LDG-29, VT-CNF-23 | CI-37 |
| ADR-053 | The second failure of the end-of-step Workcell commit for the same task is transition T13 `running -> failed` with reason `setup_failed`. `setup_failed` is added to the T13 reasons. The Workcell is kept. | The failed state needs a reason from a closed list. `setup_failed` is already in the list of failed reasons, and the broken Workcell git is a Workcell fault. The first failure stays `uncommitted`. | DR-SVL-02, DR-LDG-07, RT-LDG-17 | CI-38 |
| ADR-054 | A `knowledge.search` call in the context of a session (role `agent`, or an operator call that names a `session`) that carries an `index_version` other than the pinned one is rejected with `PLG-9023` (`immutable_start_value`). No search runs and no Trail change is made. The MCP tool has no version argument. | The pin is a start value (RT-SES-19). The only call that can name another version is `knowledge.search`, so the rejection is observable there and the code stays reachable. | DR-KIX-01, RT-SES-19, IF-IPC knowledge.search, PLG-9023 | CI-39 |
| ADR-055 | A rejected `live set` (immutable field, unknown field, relaxation beyond the start value) and a refused `control` command (issuer not allowed, `change-class` needs approval) exit with 3. An unknown command or a usage error exits with 2. A session that is not found or has ended exits with 1. | Annex C owns exit codes (rule 2). | DR-CTL-07, DR-LIV-03, IF-CLI-30, IF-CLI-31 | CI-40 |
| ADR-056 | The causes are `gap`, `prev_mismatch`, `hash_mismatch`, `payload_mismatch`, `head_mismatch`. A changed payload byte gives `payload_mismatch` at that `seq`. The result member for the first bad record is `first_mismatch_seq`, and `cause` is added to the per-Domain result of `trail.verify`. | Annex E owns the algorithm (rule 3). The hash covers `payload_digest`, not the payload, so a payload change is found by the digest check, not by the record hash. | DR-TRL-04, RT-TRL-11, IF-IPC trail.verify | CI-41 |
| ADR-057 | A Control command that is not valid after `stop` (`resume`, `pause`, `change-class`) is refused with `CONTROL_BAD_STATE` (`PLG-9040`) and the reason `already_stopping` (state `stopping`) or `already_stopped` (state `stopped`). A write of `control.stop` = false is refused with `LIVE_RELAXATION_REJECTED` (`PLG-9045`, reason `relaxation_beyond_start`). Tool decisions stay `deny` with reason `stopped`. A ledger event that would wake a stopped task is `transition_rejected` with cause `stopped`. | Annex B and C own the symbols and codes (rules 1 and 2). Each layer keeps one name: the command, the Live write, the decision, and the ledger. | DR-CTL-11, DR-CTL-12, DR-CTL-14, RT-LIV-23, RT-LDG-09, PLG-9040 | CI-42 |
| ADR-058 | `approvals.notify_target` is a conditional field: required when `notify` is `file` or `webhook`, forbidden when `stdout`. A violation gives `PLG-3114`. A missing OTLP `endpoint` with export enabled is also `PLG-3114`. The `file` notifier appends to the path in `notify_target`. | Annex B owns constraints and the check codes (rule 1). | DR-ATT-14, DR-WCH-03, RS-PROJECT-40, RS-WATCH-02 | CI-43 |
| ADR-059 | An alarm has exactly the fields of Annex B: `id`, `metric`, `op` (`gt`, `gte`, `lt`, `lte`), `threshold`, `window` (default `5m`), `domain`, `blueprint`. A3 fields `aggregate`, `severity`, `where`, `for`, `notify`, `ge`, `le`, `eq` are removed. The alarm evaluation cycle is the release constant 60 s, not a `Watch` field. `PLG-4007` and `PLG-6029` use these names. | Annex B owns field names (rule 1). D1 and D2 already follow Annex B, so parity needs no change. | DR-WCH-02, DR-WCH-06, DR-WCH-07, PLG-4007, PLG-6029 | CI-44 |
| ADR-060 | The input is normalized by: Unicode NFC, line ends to LF, outer white space removed, object keys sorted. White space inside a string is not changed and inner runs are not collapsed. | Safety trade-off. Collapsing could join two different requests and return the result of another request. Not collapsing only lowers the hit rate. The stricter reading is chosen (rule 6). | DR-RCH-05, RT-CMP-22, RS-PARAM-96 | CI-45 |
| ADR-061 | A keyword matches when it is a substring of the request text after NFC normalization and simple case folding. There is no word boundary rule. | Annex B owns the constraint (rule 1). A whole-word rule would never match in languages written without spaces. A wrong match only selects a Blueprint inside the Project and is recorded, so no authority is widened. | DR-RTR-02, RS-ROUTES-05 | CI-46 |
| ADR-062 | Defaults and names are those of Annex B: `dispatch.lease` 10m, `dispatch.heartbeat` 1m (lease at least 3 x heartbeat), `dispatch.max_concurrent` 4, `scale.max` 4 (1 to 1024), `scale.k` 1, `scale.interval` 30s, `scale.idle_timeout` 10m, `scale.retries.max` 3, `retries.backoff_base` 5s, `retries.backoff_cap` 5m, `retries.jitter_permille` 100. The retry rule is that of Annex E: a task fails with `retries_exhausted` when `attempt_count >= retries.max` at a requeue point, so `retries.max` is the maximum number of attempts. The delay is `min(backoff_cap, backoff_base * 2^(n-1))` with n from 1, and the jitter is `delay * jitter_permille / 1000`. The sweep interval (10 s) is a release constant, not a field. | Annex B owns names and defaults (rule 1). Annex E owns the boundary (rule 3). | DR-DSC-02, DR-DSC-04, DR-DSC-08, DR-INS-07, DR-SCL-01 to DR-SCL-07, RT-SES-07, RT-LDG-36, RT-LDG-37, RT-CMP-02, RT-CMP-06, RT-CMP-08, RT-CMP-09, RT-CMP-11, RT-CMP-12, RT-REC-03, RT-REC-04, VT-FLT-06, RS-PARAM-80 to RS-PARAM-89 | CI-47 |
| ADR-063 | A lease is expired when `lease_expires <= clock`, and valid when `lease_expires > clock`. | Annex E owns boundaries (rule 3). At equality the lease has run out, which is also the stricter reading. | DR-DSC-03, RT-LDG-06, RT-LDG-07, RT-REC-04 | CI-48 |
| ADR-064 | A slot is occupied by a task in `claimed`, `running`, `waiting`, `checking`, `reconcile`, or `cancelling`. A claim is refused when the occupied slots of the Domain are at or above `dispatch.max_concurrent`. | Safety trade-off. Every one of these states holds a lease or a live host, so the wider count keeps the real load under the limit (rule 6). A delegation tree needs the limit to exceed its size; the default is 4. | DR-DSC-06, RT-LDG-05, RT-CMP-03, RS-OPERATIONS-02 | CI-49 |
| ADR-065 | (a) `Shield.output.allowed_paths` defaults to `["**"]`; the Fence and the Policy still bind the writes, and a project narrows the list explicitly. (b) The Input Shield fields are `regex`, `max_bytes` (default 1048576), `allowed_mime`, and `classifier.flag_threshold` and `classifier.block_threshold`. (c) The mask is `[REDACTED:secret://<name>]` for a broker-held value, `[REDACTED:<pattern-id>]` for a scanner match, and `[REDACTED]` for another masked value. | Names and defaults follow Annex B (rule 1) and the mask follows the Trail algorithm of Annex E (rule 3). Safety trade-off: an empty `allowed_paths` default would make the default Shield reject every diff of every write Blueprint, so the permissive default stays and the stricter list is a project choice. | DR-OSH-03, DR-ISH-02, DR-ISH-03, DR-ISH-05, DR-CRB-05, DR-TRL-15, DR-RDR-06, RT-TRL-09, RS-SHIELD-08, RS-SHIELD-19 | CI-50 |
| ADR-066 | The reason is `no_rule` when no rule matches, and `rule:<id>` when a rule without `argv` matches. There is no reason `parse_unsupported`. The Trail record names the unsupported construct in `construct`. | Annex E owns the closed list of decision reasons (rule 3). | DR-POL-04, RT-DEC-10 | CI-51 |
| ADR-067 | The field is `Extension.spec.code_sha256`. A different computed hash prevents loading (IF-EXT-11). | Annex B owns field names (rule 1). | IF-EXT-11, RS-EXTENSION-08, CHK-6021 | CI-52 |
| ADR-068 | The marker lines are exactly `<!-- plugness:begin -->` and `<!-- plugness:end -->`. The snapshot ID is carried on one text line inside the block, `plugness-snapshot: sha256:<64 hex>`. No revision or hash is placed on a marker line. | ADR-038 fixed the markers. Annex C owns generated file formats (rule 2). | RT-INS-02, RT-INS-03, IF-HOST-49, IF-HOST-50, FR-OPS-08 | CI-53 |
| ADR-069 | One object: `snapshot_id`, `ir_version`, `resolver_version`, `host` (`name`, `version`, `version_range`, `manifest_version`), `blueprint`, `components` (`component`, `required`, `achievable`, `measured`, `mechanism`, `status`, `note`), `files` (`path`, `action`, `managed`, `summary`, `sha256`), `plugness_tools`, `suggestions` (`kind`, `rules`, `tools`, `text`), `proposals`, `diagnostics`, `result` (`status`, `errors`, `warnings`). `config.plan` returns the same object. | One shape for the CLI form and the IPC form removes the mapping between them. Annex B owns the field names (rule 1). | CHK-7012, IF-CLI plan, config.plan, DR-POL-06, IF-MCP-04 | CI-54 |
| ADR-070 | The layout is that of Annex C Section 7.5.4: `schema`, `snapshot_id`, `hosts.<h>.manifest_version`, `hosts.<h>.files[]` with `path`, `kind`, `managed_sha256`, `entries`, `block_lines`. The file has no time and no backup path. | Annex C owns generated file formats (rule 2). A time stamp would break the byte-equal second `apply` (IF-HOST-47). | IF-HOST-54, IF-HOST-55, RT-DAT-12 | CI-55 |
| ADR-071 | (a) An IPv4 or IPv6 literal (any form, bracketed or not) in `Egress.allow` gives `PLG-6018`; this check runs on the entry text before the `HostPattern` type check, so `PLG-3107` is not reported for it. (b) A `fence.paths` element that fails the `ProjectPath` type (absolute, drive letter, `..`) gives `PLG-3107` first at the schema stage; a valid relative path that leaves the root after resolution of symbolic links and junctions gives `PLG-6026` at the semantic stage. (c) An allow entry has no port; the ports are `Egress.ports` (default 80 and 443). | Annex B owns the types and checks (rule 1). A fixed order gives one code per input. The IPv6 colon would otherwise be read as a port separator. | CHK-6018, PLG-6026, DR-EGR-06, DR-EGR-07, DR-EGR-08, DR-FNC-06, IF-PRX-04 | CI-56 |
| ADR-072 | A failure inside a frontend (caught panic, unreadable executable or embedded asset) is `-32004` with `data.reason` `frontend_failure`. A failed export self-check is `-32004` with `data.reason` `export_roundtrip_mismatch`. `-32603` stays the standard internal error of the protocol layer. | Annex C owns protocol error codes (rule 2). | IF-FEP-13, YF-FEP-04, YF-FEP-11, YF-CNV-07 | CI-57 |
| ADR-073 | The decision reason for a measured level below the required level is `enforcement_below_required` (`PLG-9008`) in every annex. `level_below_required` is not used. | Annex B and C own the reason strings (rules 1 and 2). | RT-SES, RT-DEC, DR-EGR-03, DR-FNC-05 | CI-58 |
| ADR-074 | A resume that finds no stored session ID ends in `failed` with the reason `resume_failed` (transition T19), and the Trail reason is `no_session_id`. `setup_failed` is not used for it. | Annex E owns the closed list of failed reasons (rule 3). `resume_failed` names the cause. `setup_failed` stays for a failure in start steps 6 to 11. | DR-INS-07, DR-SVL-01, RT-SES-24, RT-LDG-23 | CI-59 |
| ADR-075 | A `Watch` with `export.otlp.enabled: true` and no `endpoint`, and a notifier `file` or `webhook` without `notify_target`, both give `PLG-3114`; an `endpoint` that is not a `Url` gives `PLG-3107`. A3 follows Annex B for the OTLP names and grades: the interval is `Watch.spec.export.otlp.interval` (default `1m`), the transport is `export.otlp.protocol` (`grpc` or `http_protobuf`, default `http_protobuf`), and all `export.otlp` fields are `immutable` at P4. | Annex B owns constraints, names, defaults, and grades (rule 1). ADR-058 already chose `PLG-3114`; A3 DR-WCH-03 had kept `PLG-3105` and the old names `export.interval` (30s) and grade `approval`. Annexes B, C, D1, D2 and F already agree with this decision. | DR-WCH-03, DR-ATT-14, RS-WATCH-02, RS-WATCH-05, RS-PROJECT-40 | CI-60 |
| ADR-076 | `live set` rejects an `immutable` or unannotated field with the reason `immutable_field`; it rejects an unknown kind, name, key path, or a value of the wrong type with the reason `schema_invalid`; it rejects a relaxation with `relaxation_beyond_start`. The reasons `immutable`, `unannotated`, and `unknown_key` are not used. Annex C lists the three reasons for `live.set`. | Annex E owns the closed list of rejection reasons (rule 3). An unannotated field is `immutable` (FR-IR-07), so one reason covers both. | DR-LIV-03, DR-LIV-16, RT-LIV-03, RT-LIV-10, RS-LIVE-02, IF-IPC live.set, IF-CLI-30 | CI-61 |
| ADR-077 | The Budget names are those of Annex B: `limits.session_usd`, `task_usd`, `domain_usd`, `day_usd` (UsdAmount); `pricing.version` (string, 1 to 64 characters); `pricing.models{}.input_per_mtok`, `output_per_mtok`, `cache_read_per_mtok`, `cache_write_per_mtok`, `max_output_tokens`; `waiting_timeout` (Duration, `immutable`, P4). `wait_timeout` and `estimate.max_output_tokens` are not names. When `max_output_tokens` is absent, the estimate uses the release constant 16384. The Fingerprint item `price_table_version` is a string. | Annex B owns field names, types, and grades (rule 1). A3 described a different object layout for limits and prices. | DR-BUD-03, DR-BUD-07, DR-BUD-08, DR-BUD-11, RS-BUDGET-13, RS-BUDGET-15, DR-FPR | CI-62 |
| ADR-078 | `Project.spec.approvals.timeout` defaults to `15m` and `Cache.spec.ttl` defaults to `1h`. The values 10m, 24h, and 3600 as an integer are not defaults. | Annex B owns defaults (rule 1). The A1, A3, and C texts already say 15 minutes. | RT-DEC-18, PD-E04, RT-CMP-25, PD-E17, DR-RCH-04, PD-A2-13 | CI-63 |
| ADR-079 | `waiting_timeout` belongs to `Budget.spec` and is `1h` by default. It sets the deadline of a task in `waiting(budget_exhausted)`. The deadline of a task in `waiting(input)` is `clock + Project.spec.approvals.timeout`, like every other request to a human. There is no `Operations.dispatch.waiting_timeout`. | Annex B owns the field and the default (rule 1). A task without a Budget never waits for a budget, so the field fits the Budget; a question to a human is a Human Attach request and already has a timeout. Safety trade-off (rule 6): the shorter wait fails a stalled task sooner, at the cost of availability for a slow human answer to an input question (24 h before, 15 m now). | RT-LDG-08, RT-LDG-32, RT-CMP-18, PD-E10, DR-BUD-11, PD-A2-19, RS-BUDGET-15 | CI-64 |
| ADR-080 | The cost of a turn is the sum over token kinds of `ceil(tokens * price / 1000000)` in micro-USD (round up per token kind, then add). The estimate for a turn without usage uses the same formula with output tokens = `max_output_tokens` and input tokens = `ceil(input_bytes / 2)`; `bytes_per_token` is 2. | Rounding per kind never gives a lower cost than rounding once (rule 6), so the budget ceiling holds. Annex E owns the algorithm (rule 3), but its single rounding is less safe. The value 2 of A3 is safer than 3 of Annex E for the same reason. | RS-BUDGET-16, DR-BUD-10, RT-CMP-13, RT-CMP-20, PD-E20, VT-CNF-22, Annex E Section 11.3 | CI-65 |
| ADR-081 | The cache key normalizes the input by NFC, line ends to LF, removal of outer white space, and sorted keys. White space inside a string is not changed and inner runs are not collapsed, in Annexes A2, B, E, and F. | Application of ADR-060 to the one sentence in Annex B that still said that runs of white space are collapsed. | RS-CACHE-05, RS-PARAM-96, DR-RCH-05, RT-CMP-22 | CI-66 |
| ADR-082 | Annex B Section 7.7 fixes the code for each kind of violation: a repeated value of a unique field in a `list<T>` is `PLG-3107`; a repeated element of a `set<T>` is `PLG-3110`; a `delegate[].to` equal to the declaring Blueprint is `PLG-3107`; a `Glob` with any bracket, brace, or backslash (balanced or not) is `PLG-3107`; a conditional field present or absent against its condition is `PLG-3114`; a rule over several fields (ordering of thresholds, at least one of) is `PLG-3115`. No new code is registered. D1 no longer lists the ordering rule under `PLG-3107`. | The existing codes fit. One code per violation kind makes the expectation of a test case unique (rule 1). | IR-57 to IR-63, RS-TYPE-12, RS-BLUEPRINT-19, YF-ENV Table 3.4, OF-SHP-01 | CI-67 |
| ADR-083 | A Live key has one form: `<Kind>/<name>:<keyPath>` (for example `Egress/web-allow:spec.allow`), or one of the reserved Agent Control keys `control.stop`, `control.pause`, `control.steer`, `control.class`. The form is used by `live set`, `live get`, `live history`, the `values` and `approvals` maps of the Live file, the `keys` of the history line, and the `keys` of the Trail record `config_change`. It is also the optional prefix of `--set`. The forms `<Kind>/<name>.<path>`, `egress.allow`, and `Blueprint/coder.class` are not used. | Annex B owns the key syntax (rule 1). The CLI of Annex C takes the key as one argument, so the form is usable there without change. | RS-LIVE-09, DR-LIV-16, DR-LIV-20, DR-LIV-07, IF-IPC live.set, IF-CLI-30, Annex E Sections 9.2 and 13.3.1 | CI-68 |
| ADR-084 | Where A3 and Annex E describe the same Live records, Annex E governs (rule 3): one revision counter for the project; the history line has `rev`, `time`, `scope`, `actor`, `op`, `keys`, `approval_id`, `file_sha256`; the Trail record `config_change` has `revision`, `scope`, `keys`, `before_digest`, `after_digest`, `approval_id`, `recovered`; a back-filled record has `recovered: true`; the steering key is `control.steer` (a list). The CLI usage of A3 follows Annex C. `Project.approvals.grant_ttl` and `Project.control.stop_grace` are named only in A3 and are not fields of Annex B. | Annex E owns records and the revision algorithm (rule 3); Annex C owns the CLI (rule 2). | DR-LIV-07, DR-LIV-11, DR-LIV-19, DR-LIV-20, DR-CTL-13, ISS-A3-15 | CI-69 |
| ADR-085 | `Project.spec.control.stop_grace` (10s, immutable, P4) and `Project.spec.approvals.grant_ttl` (10m, free, P1) are fields of Annex B. | Annex A3 uses both with these values and grades; Annex B did not define them. A field a requirement relies on shall be in the field tables. | Annex B RS-PROJECT-53, RS-PROJECT-54; DR-CTL-03, DR-ATT-11 | CI-70 |
| ADR-086 | Every requirement names an exact error code; ranges describe stages only. A range token such as `PLG-9xxx` may appear only in text that describes a stage or a range (Appendix C of the main document, the stage tables of Annex B, rule text of Annex G); never as the failure behavior or the expected error of a requirement. A refused operation takes the code of the catalog whose message fits. Eleven codes are registered in Annex B Section 7.6.10 for conditions that had none: PLG-6030, PLG-7011, PLG-7012, PLG-9066, PLG-9067, PLG-9068, PLG-9069, PLG-9070, PLG-9071, PLG-9072, PLG-9073. Resume of a task in `queued` with no stored session ID is refused with PLG-9066 (exit 3, task unchanged); a task in `claimed` whose host does not know the ID fails with `failed(resume_failed)` through T19. | Annex A2 was written before the Annex B catalog and named errors by range, so a test could not state the expected code. | Annex A2 failure and verification cells; Annex B Section 7.6.10; Annex C IF-FEP-06, IF-FEP-15; Annex D1 YF-TLS-07; Annex D2 OF-QRY-01, OF-CNV-01; Annex F VT-CNF-21; DR-SVL-01 | CI-71 |
| ADR-087 | A hook call with invalid input (not JSON, a missing field, larger than `hook.max_input`) is denied with PLG-9074; an unknown event is denied with PLG-9075. | A bad input cannot be decided, and the default is deny. The requirement was missing; the test design needed it. New codes: PLG-9074, PLG-9075. | IF-HOST-03; Annex B 7.6.10 | CI-72 |

## 12 Maintenance

- A new baseline item gets a new ID. IDs are never reused.
- If the project owner changes a confirmed decision, the old row stays with status "superseded" and a pointer to the new row.
