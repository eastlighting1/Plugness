# The Plugness Philosophy

| Item | Value |
| --- | --- |
| Document ID | PLG-PHI-001 |
| Version | 1.0 (baseline) |
| Date | 2026-11-05 |
| Companion to | `docs/design/SRS.md` (PLG-SRS-001), `docs/design/Glossary.md` (PLG-GLO-001) |
| Language | English |
| Nature | Explanation, not specification. Nothing here is a requirement. The SRS holds the requirements. |

## 0 How to Read This Document

The SRS says **what** Plugness shall do. The design documents say **how**. This document says **why**. A reader who knows the reasons can predict what the design will do in a case that no document covers, and can tell when a proposed change goes against the design.

The document is built in this order:

1. The problem Plugness answers (Section 1).
2. One sentence that carries the whole idea, and what follows from it (Section 2).
3. Thirteen beliefs. Each states the belief, the reason, what it means in practice, what it does *not* mean, and where it appears in the design (Section 3).
4. The places where beliefs pull against each other, and how the conflict is settled (Section 4).
5. What Plugness refuses to be (Section 5).
6. Why the project has three repositories (Section 6).
7. A map from belief to mechanism to requirement (Section 7).
8. Questions to ask before changing the design (Section 8) and patterns to reject (Section 9).
9. One scenario followed from end to end (Section 10).
10. Positions on the hard questions (Section 11).

**Provenance.** The beliefs are not new inventions. They are gathered from the design baseline (Annex G: user requirements R1-R10, principles P-01..P-10, Rule 1 and Rule 2, D1-D11, S-01..S-09, ADR-001..ADR-017) and from general harness-engineering practice. Where a belief is stated in the baseline, its ID is cited. Where it rests on general practice, it is marked `general harness-engineering practice`. Where this document draws a conclusion that these only imply, it is marked **(synthesis)**. Section 12 explains the labels.

Terms in *italics* are defined in `docs/design/Glossary.md`.

## 1 The Problem

Software that runs a language model as an actor differs from ordinary server software in three ways. The design baseline (Annex G section 4.1) names them:

- **The logic is probabilistic.** Ordinary code is deterministic. A model's output is not.
- **Data can act as a command.** In ordinary software, data does not execute. An agent that reads a document, a web page, or another agent's message may treat a sentence in it as an order. This is *prompt injection*.
- **Permission is not enforced by the program.** In ordinary software, the operating environment enforces what a program may do. An agent's "permission" lives in prompts unless something outside the model enforces it.

Add two facts of long-running work. An agent loses its conversation when its context is compressed or its process ends. A claim of "done" from a model says nothing about whether the work is correct.

A team that wants several agents to cooperate on real work (a *Main Agent* directing *Sub-agents*) meets all five problems at once. Telling the agents to behave does not solve any of them. The answer has to sit **outside the model**, and it has to be something a person can read, review, and check.

## 2 The Thesis

> **The model proposes. Plugness decides.**

This sentence is quoted from the design baseline (Annex G section 4.1). It is the root of the design. Three corollaries follow.

1. **Decisions are not made by the thing being controlled.** A model can suggest an action. Whether the action is allowed is decided by a *policy core* that the model cannot change.
2. **Decisions are made from data that people wrote down.** Rules live in files that can be reviewed and versioned. They are not hidden in prompts or in code paths.
3. **Decisions are made real, recorded, and checked.** A decision that is not *enforced* is a statement. A decision that is not recorded cannot be audited. An outcome that is not verified is a claim.

The rest of this document unfolds these three corollaries.

```mermaid
flowchart LR
    P["Model proposes<br/>action, result, 'done'"] --> D["Plugness decides<br/>pure function over declared rules"]
    D --> E["Plugness enforces<br/>on the real call path"]
    E --> R["Record before act<br/>append-only trail"]
    R --> V["Verify by evidence<br/>checks, then acceptance"]
    V -.->|"observation changes the next proposal"| P
```

## 3 The Beliefs

Each belief has a short name, a statement, and five parts: *Why*, *In practice*, *Not meaning*, *Where*. The IDs in *Where* are defined in the SRS set (`FR-`, `NFR-`, `DR-`, `RT-`) and in the design documents (`P-`, `D`, `ADR-`, `S-`).

### Belief 1: Authority lives outside the model

*Statement.* What an agent may do is decided and enforced by code the agent cannot alter.

*Why.* A prompt that says "do not write files" describes expected behavior. It does not stop a write. The baseline rules state plainly that a forbidding sentence in a prompt is not an authority control (Rule 2). If authority were inside the model, the model's mistakes, or an attacker's text, could grant it.

*In practice.* A *decision* is a pure function of a *snapshot*, the live view, the request, extension answers, and a clock that is passed in. Policy is data (D1). The model's output is limited by schemas (D3). Operator operations are not offered to agents as tools. Live Config changes are not agent tools.

*Not meaning.* It does not mean the model is distrusted as a worker. Sub-agents choose their own methods inside their contracts. It means that the *boundary* is not theirs to move.

*Where.* D1, D2, D3, P-01, P-06, S-01; `NFR-SEC-01`, `FR-DEC-01`, `FR-DEC-02`; Annex E `RT-DEC`.

### Belief 2: Data is evidence, never command

*Statement.* Everything that enters the model is untrusted until checked, and an instruction in it has no authority.

*Why.* A document, a tool result, a search hit, and another agent's message can all carry sentences that look like orders. Marking sources helps but is not a complete defense. General harness-engineering practice asks designers to keep the boundary where material is treated as evidence separate from the boundary where authority is decided (Rule 1, Rule 2).

*In practice.* Rule 1: every input is checked — user requests, tool results, retrieval results, and messages from other agents. Inbound data is wrapped in fixed delimiters with a source tag. Instructions that Plugness itself injects use a distinct *directive block*. The *Input Shield* may flag a turn, and a flag can raise later decisions from `allow` to `ask`. A delegation contract can narrow authority but never add it.

*Not meaning.* It does not claim that shielding makes injection impossible. The design says only that important conditions are checked at the tool layer, not trusted to wording.

*Where.* Rule 1, Rule 2; `FR-ISH-01`, `FR-DEC-04`, `NFR-SEC-02`; Annex A1 ISH; Annex E `RT-INS`.

### Belief 3: Declare, do not script

*Statement.* People state the conditions they want. Plugness works out how to meet them.

*Why.* If users wrote the order of host calls, every project would rebuild the same wiring, and the wiring would differ in small, dangerous ways. A declaration can be read, compared, and reviewed. A script has to be run to be understood. The design baseline (Annex G) calls the YAML file the standard for harness configuration, and states that YAML does not run tools or enforce permissions.

*In practice.* Configuration is data with `apiVersion`, `kind`, and `spec`. A *Rule Builder* checks structure, references, and conflicts. A user says "the reviewer role reads only" and the system plans how the *host* will make that true. The notation is a choice (YAML or ontology). The meaning is the *IR*.

*Not meaning.* It does not mean everything is declarative. Tools and checkers are code. YAML only says where they connect. Where logic is truly needed, an *extension* supplies it under a contract, and it can only make a decision stricter.

*Where.* Annex G section 4 (Rule 2); ADR-004, ADR-008; `FR-YML-13`, `FR-IR-01`; Annex B.

### Belief 4: Declared, enforced, and measured are three different things

*Statement.* What a file says, what the system applies, and what was observed to work must never be reported as one.

*Why.* A configuration can promise read-only access that the host cannot deliver. A tool can claim success while the effect is missing. Reports that blur these produce false safety. The design baseline separates instructions that ask for a limit from limits the host enforces. The design makes the gap a measured quantity.

*In practice.* There are *enforcement levels* L0–L3. The *declared level* comes from the configuration and the *capability manifest*. The *measured level* comes from a *probe* (`doctor --probe`). A Blueprint states a *required level*, and if the measured level is lower, the session does not start. The *Reader* reports `runtime_application` as `enforced` only when the host or the trail confirms it. `plan` names the mechanism behind every control and does not count a control that relies on the model following instructions.

*Not meaning.* It does not mean Plugness provides L3 isolation. It does not create containers. It measures, reports, and refuses to start when the requirement is not met.

*Where.* D11; P-04; `FR-HST-07`, `FR-RDR-06`, `FR-HST-10`; SRS Appendix B.

### Belief 5: Safety comes first; the default is no

*Statement.* When in doubt, deny. When something fails, deny. Convenience gives way to safety.

*Why.* A system that allows by default turns every gap in the rules into a permission. Errors, timeouts, and missing data are exactly where gaps hide. The cost of denying wrongly is a stopped agent. The cost of allowing wrongly can be an irreversible external effect.

*In practice.* A request matched by no rule is denied, and no setting can make allow the default (D2). A checker error is a denial. A missing snapshot denies every call. If the trail cannot be written, the call is denied. In headless mode a failing hook denies (ADR-007). Extensions can only tighten. When principles collide, the order is P-06 (permission outside the model), then P-04 (honest enforcement levels), then P-01 (declaration is data and decisions are made by the core). Safety principles outrank convenience principles.

*Not meaning.* It does not mean "block everything". The `starter` pack and presets give a safe allow list so that the first run works. It means the safe state needs no action by the user, and the unsafe state needs a visible one.

*Where.* D2, D9, ADR-007, P-03, P-06; `CON-8`, `FR-POL-01`, `FR-HST-06`, `NFR-AVL-01`.

### Belief 6: Determinism where it matters, freedom where it helps

*Statement.* Rules that must hold are fixed and checkable. Choices that benefit from judgment are left to the model.

*Why.* General harness-engineering practice separates invariants (access scope, allowed files, metric definitions, required tests) from adaptive judgment (which file to read first, which hypothesis to try). Keeping them apart lets the model explore without moving the walls. The general lesson it draws is to turn important rules into observable checks.

*In practice.* The decision function reads no clock, random number, file, or network by itself. Hashes use canonical JSON. Maps iterate in sorted order. Regular expressions cannot backtrack. Scores are integers. The same snapshot and input always give the same decision. In return, a *Sub-agent* picks its own research order and implementation method inside its contract. *Instance* guarantees are stated as "results inside the same boundary", not "the same result".

*Not meaning.* It does not promise reproducible model output. It promises reproducible *boundaries* and *decisions*.

*Where.* D1, D5, P-09; `CON-7`, `NFR-DC-02`, `FR-DEC-03`, `DR-INS-02`; Annex B §canonicalization.

### Belief 7: State lives outside the conversation

*Statement.* Anything needed to continue the work is kept in a durable store, not in the chat history.

*Why.* A context window is finite and is compressed. A process can die. A conversation that holds the only record loses it at the worst time. General harness-engineering practice asks for state to be external and more concrete than a summary (P-07). The design baseline also warns that mixing standing instructions with run state makes one task's temporary condition the next task's rule.

*In practice.* Task state is in the *Task Ledger*. Per-session state is in the *Session Volume* with a *hand-off file*. Outputs are in the *Artifact Store*. After compaction, Plugness re-injects a fixed *Working Context* block. Standing instructions (generated `AGENTS.md`/`CLAUDE.md` blocks) hold no run state, and run state is never written into them.

*Not meaning.* It does not mean agents have no memory. It means memory that matters is a record that can be read, versioned, and handed over.

*Where.* P-07; `FR-LDG-01`, `FR-SVL-01`, `FR-OPS-08`, `FR-WKC-01`; Annex E `RT-INS`.

### Belief 8: Record before act; everything can be reconstructed

*Statement.* The record is written first. If it cannot be written, nothing happens.

*Why.* An audit trail that is written after the fact can be missing exactly the actions that mattered. Reproducing a result needs more than the input. It needs the versions, hashes, and mode that shaped it.

*In practice.* The *Action Trail* is append-only and hash-chained, and it is written before a call is allowed (D6). Every session carries a *Run Fingerprint*, a hash of Plugness and host versions, the Blueprint hash, the merged configuration hash, extension hashes, and the Live Config revision at start (D7). Snapshots are immutable and addressed by content. A *golden image* freezes a reviewed configuration so that a later run can be tied to it exactly.

*Not meaning.* It does not mean that recording is free. The cost is a transaction per decision. The design accepts that cost and measures it.

*Where.* D6, D7, P-09; `FR-DEC-06`, `FR-TRL-01`, `FR-FPR-01`, `FR-GLD-01`.

### Belief 9: Done means evidence, not assertion

*Statement.* A model saying "finished" starts a check. It does not end the task.

*Why.* A final sentence is not a result. Exit code zero is not a correct outcome. General harness-engineering practice separates existence checks, meaning checks, and evidence checks and says not to merge them into one signal. It also says to keep done, failed, waiting, and cancelled apart: running out of budget is not completion, and needing input is not failure.

*In practice.* An agent can only call a *report-done* tool. The *Output Check* judges by schema, check-command exit code, and no-progress rules, and gives `pass`, `fail`, or `error`; a failing check command is never read as a pass. A task becomes `done` only when the check passes **and** the *Main Agent* (or operator) accepts. Terminal states are separate: `done`, `failed`, `cancelled`. `waiting`, `reconcile`, and `cancelling` are not terminal.

*Not meaning.* It does not require heavy checks for every task. The strength of verification matches the work, and the contract is defined before execution.

*Where.* P-08; general harness-engineering practice; `FR-OCK-01`, `FR-LDG-02`; Annex A2 OCK, LDG.

### Belief 10: One accountable Main Agent; roles are not instances

*Statement.* Each task execution has one Main Agent who is responsible for the goal and for accepting results. Roles, tasks, instances, and attempts are different things.

*Why.* Two coordinators give conflicting orders and conflicting criteria. A role name does not say what to check, so a role is valid only with inputs and criteria. Reusing an instance carries over stale context. Merging "attempt" and "task" loses the trace of retries. The design baseline (Annex G) defines these distinctions explicitly.

*In practice.* The first release uses a two-level structure. Sub-agents ask the Main Agent for more agents. A *delegation contract* connects what the Sub-agent works to with what the Main Agent accepts against, and the Main Agent adds no criteria later. A cancel request is not a termination confirmation. A late result from a cancelled condition is not merged automatically. Deleting an instance is separate from deleting its outputs and history. The *Work Dispatcher* and *Agent Scaler* add no goals and widen no delegation; every automatic start records the policy that justified it.

*Not meaning.* It does not forbid re-delegation or direct agent talk forever. It says those need rules for budget, authority, termination, and final responsibility before they are allowed.

*Where.* Annex G; `FR-DSC-03`, `FR-SCL-02`, `FR-DLG-02`, `FR-DLG-03`; Annex E `RT-DLG`.

### Belief 11: Unknown is a state, not an absence

*Statement.* Do not turn "I do not know" into "yes", "no", or "nothing".

*Why.* A write whose response was lost may or may not have happened. A condition lacking input may or may not apply. A host may not report usage. Guessing creates duplicate effects, silent gaps, or false measurements. General harness-engineering practice recommends a "needs reconciliation" state over a guess.

*In practice.* A write with an unknown result moves the task to `reconcile`, and the external state is checked by *idempotency key* before any retry. The *Reader* returns `pending` when task conditions are insufficient, and a failure is never an empty list. When a host gives no usage, Plugness records `usage_unknown` and uses a conservative estimate that is not shown as measured. Statements that rest on unchecked facts about hosts are tagged `[UNVERIFIED:G0-nn]` in the SRS.

*Not meaning.* It does not mean being timid. The design says what is unknown, and keeps going safely.

*Where.* general harness-engineering practice; `FR-RDR-04`, `FR-RDR-05`, `FR-BUD-03`, `FR-DLG-04`; SRS Appendix B.

### Belief 12: Complexity must pay for itself

*Statement.* Start simple. Add a feature only when it is justified by a check. The number of agents or components is not a measure of maturity.

*Why.* Every component adds a failure mode and a thing for users to learn. General harness-engineering practice warns against using new acronyms or agent counts as proof of progress and asks that complexity be justified by evaluation. Plug-and-play is worth nothing if only experts can use it.

*In practice.* The configuration has four levels of use: level 0 starts from a preset in two files and about twenty lines; level 1 adjusts policy; level 2 adds operations such as egress, budget, and routes; level 3 adds connectors and extensions. A user learns only what the level needs. Naming a feature in a file does not install it; wildcard tools are rejected; pack versions are required and locked. The 35 components exist because each carries a distinct responsibility, and each must show that it works.

*Not meaning.* It does not mean the system is small. Required complexity is allowed. It must not leak into use.

*Where.* P-05, P-10; `NFR-USE-01`, `FR-YML-15`, `FR-TPT-01`.

### Belief 13: One core, many surfaces; one meaning, many notations

*Statement.* The behavior of Plugness is defined once. Different ways of reaching it or describing it must give the same result.

*Why.* If a library, a CLI, a hook, and a daemon each decided differently, no one could say what Plugness does. If two configuration languages had different meanings, the choice between them would become a choice between two systems. The first would break review. The second would split the community.

*In practice.* A single API facade serves library, CLI, headless, and daemon modes; conformance vectors must give the same answer in all of them. YAML and ontology compile to one *IR*. A shared *scenario* corpus tests that both reproduce the same IR (*parity*), and a *round trip* between them returns an equal IR. Decision logic lives only in the core. The bindings hold none.

*Not meaning.* It does not mean the two notations feel the same. YAML leans on the *golden image*: a reviewed, frozen baseline. The ontology leans on rules: statements about *categories* of tools and resources, with inference. These are emphases in authoring. They are not differences in what can be configured.

*Where.* P-02, S-02, S-05, S-09, ADR-011, ADR-017; `FR-OPS-02`, `FR-CNV-04`, `NFR-MNT-02`.

## 4 Tensions and How They Are Settled

Beliefs sometimes pull in different directions. The table records the settled stance and what is given up.

| Tension | Stance | Reason | What is given up |
| --- | --- | --- | --- |
| Safety vs availability | Fail closed. | A wrong allow can be irreversible (Belief 5). | If Plugness fails, agents stop. `doctor` checks readiness in advance. |
| Strictness vs getting started | Safe defaults and presets. The unsafe state needs an explicit act. | The first run must work and be safe (P-03). | Some power is hidden behind levels 1–3. |
| Agent autonomy vs control | Autonomy inside the contract; the boundary is fixed. | Belief 6. | A Sub-agent cannot widen its own scope, even when it would be useful. |
| Reuse vs clean context | Reuse roles; give each task fresh inputs; avoid reusing instances. | Stale context misleads (Belief 10). | Some start-up cost for each new instance. |
| Speed vs recording | Record every decision first. | Belief 8. | A transaction per decision. A latency budget is a target, and a miss is reported, not hidden. |
| Flexibility vs reviewability | Declarations are data. Logic is an extension that can only tighten. | Belief 3. | Expressiveness in the configuration languages themselves. |
| Two notations vs one meaning | Two notations, one IR, tested for parity. | Belief 13. | Features that exist in only one notation are limited to authoring convenience. |
| Completeness vs simplicity | All 35 components exist; users meet them in four levels. | Belief 12. | A larger system to build and test. |
| Honest limits vs a strong claim | Say what is measured. Refuse to start below the required level. | Belief 4. | Fewer sessions start until the environment is right. |
| Prevention vs detection | Prevent where Plugness controls the path. Detect where it cannot. | The only inherent limit is deliberate bypass by the same OS user (SRS Appendix B.1). | Bypass is detected (`unmanaged_session`), not prevented. |

**Order of precedence.** The design baseline gives the order P-06, P-04, P-01 when principles collide (Annex G section 3). In plain words: authority outside the model first, honest enforcement levels second, declaration-as-data and core decisions third. Convenience, familiarity, and brevity come after.

## 5 What Plugness Refuses to Be

| Plugness is not… | Because |
| --- | --- |
| An agent's brain or planner | It sets no goals and creates no tasks by its own judgment. It connects the Main Agent's decisions and the user's rules to real call paths. |
| A model host | It uses models only through hosts. |
| A replacement for the host's sandbox | Its decisions add to the host's controls. It does not substitute for them. |
| A container or network-isolation provider | The project provides the environment. Plugness measures the level it gets. |
| A prompt library | A prompt is not an authority control (Belief 1). |
| A user interface | Configuration is files. The absence of a UI is a product direction. |
| A guarantee of identical outputs | The guarantee is a boundary (Belief 6). |
| A measure of maturity by agent count | More agents means more coordination cost, not more quality (Belief 12). |
| A reader of your personal host settings | User-global settings (`~/.claude`, `~/.codex`) are not read or written (D8). |
| A cloud service | State is local. Remote services connect only through adapters. |

## 6 Why Three Repositories

The project is split into a reference implementation, a YAML configuration language, and an ontology configuration language. The split follows from Belief 13, and it separates **meaning** from **notation**.

- `plugness` is a **reference implementation**. Its purpose is to show that every component in the design baseline can be built. It owns the *IR*, the decision engine, and the runtime, because meaning belongs in one place.
- `plugness-iac` is one way to **write** that meaning, emphasizing a reviewed and frozen baseline, like infrastructure as code.
- `plugness-onto` is another way to write it, emphasizing rules over categories, with inference and queries.

Neither language runs at decision time. The decision path reads only the compiled snapshot. This keeps the hot path small and keeps notation errors away from authority decisions. It also means that a notation can be added later without touching the core.

The two notations have equal function, and a user picks the one that is familiar. A project does not mix them. It can be converted from one to the other through the IR. Conversion preserves meaning and does not preserve authoring structure.

## 7 Map: Belief → Principle → Mechanism → Requirement

| Belief | Source principles | Main mechanisms (components, services) | Representative requirements |
| --- | --- | --- | --- |
| 1 Authority outside the model | Rule 2, D1, D2, D3, P-06 | Action Policy, Tool Fence, Tool Port, policy core | `FR-DEC-01`, `FR-POL-01`, `NFR-SEC-01` |
| 2 Data is evidence | Rule 1, P-06 | Input Shield, Output Shield, directive blocks, Egress Proxy | `FR-ISH-01`, `FR-DEC-04` |
| 3 Declare, do not script | P-01, ADR-004, ADR-008 | Resources, packs, Rule Builder, frontends | `FR-IR-01`, `FR-YML-12`, `FR-ONT-05` |
| 4 Declared ≠ enforced ≠ measured | D11, P-04 | Enforcement levels, capability manifest, `doctor --probe`, Reader `runtime_application` | `FR-HST-07`, `FR-RDR-06`, `FR-HST-10` |
| 5 Safety first | D2, D9, ADR-007, P-03 | Default deny, fail-closed hooks, strictness combination | `FR-POL-01`, `FR-HST-06`, `FR-DEC-07` |
| 6 Determinism and freedom | D1, D5, P-09 | Pure `decide`, canonical JSON, conformance vectors | `NFR-DC-02`, `NFR-DC-03` |
| 7 State outside the conversation | P-07 | Task Ledger, Session Volume, Artifact Store, Working Context | `FR-LDG-01`, `FR-SVL-01`, `FR-WKC-01` |
| 8 Record before act | D6, D7, P-09 | Action Trail, Run Fingerprint, snapshots, golden image | `FR-TRL-01`, `FR-FPR-01`, `FR-GLD-01` |
| 9 Done means evidence | P-08 | Output Check, acceptance, ledger terminal states | `FR-OCK-01`, `FR-LDG-02` |
| 10 One accountable Main Agent | Annex G | Delegation contract, Dispatch Table, Agent Handle, Agent Link | `FR-DLG-01`–`03`, `FR-DSP-01` |
| 11 Unknown is a state | general harness-engineering practice | `reconcile`, Reader `pending`, `usage_unknown`, `[UNVERIFIED]` tags | `FR-DLG-04`, `FR-RDR-05`, `FR-BUD-03` |
| 12 Complexity pays | P-05, P-10 | Four-level complexity budget, packs, presets | `NFR-USE-01`, `FR-YML-15` |
| 13 One core, many surfaces | P-02, S-02, S-05, S-09 | API facade, IR, frontend protocol, scenarios, conversion | `FR-OPS-02`, `FR-CNV-04`, `NFR-MNT-02` |

## 8 Questions to Ask Before Changing the Design

These questions combine general harness-engineering design questions with the beliefs above. If a change cannot answer one of them, it is not ready.

1. **Who decides?** Is the decision made outside the model, from declared data? (Belief 1)
2. **What happens on failure?** What is the result on error, timeout, or missing data? Is it deny? (Belief 5)
3. **Where does it come from?** Is any input treated as an instruction? What checks it? (Belief 2)
4. **How do we know it works?** Is it declared only, enforced, or measured? Which probe shows it? (Belief 4)
5. **Where is the state?** If the process dies now, what is the state it restarts from, and where is it? (Belief 7)
6. **Is it recorded first?** Can the action be reconstructed from the trail, the fingerprint, and the snapshot? (Belief 8)
7. **What is "done"?** What evidence ends the task, and who accepts it? (Belief 9)
8. **What is unknown?** If a result may be lost, what state holds the uncertainty? (Belief 11)
9. **Does it need to exist?** What evidence says the added structure improves the outcome? (Belief 12)
10. **Is the meaning in one place?** Do the modes and both configuration notations give the same result? (Belief 13)
11. **Can it only tighten?** If an extension or a lower layer influences a decision, can it make it more permissive? It must not.

## 9 Patterns to Reject

| Pattern | Why it is rejected |
| --- | --- |
| A prompt sentence used as a permission | Belief 1. It describes behavior. It does not stop it. |
| Treating exit code 0, or the model's closing sentence, as success | Belief 9. |
| One large instruction file that holds both rules and run state | Belief 7. Temporary state becomes the next task's rule. |
| Wildcards in tool lists or allow-by-default | Beliefs 1 and 5. |
| Falling back silently to a weaker control | Belief 4 and the closure rule. A weaker control needs a Change Request. |
| Guessing the result of a lost write and retrying | Belief 11. |
| Letting the Dispatcher or Scaler invent goals | Belief 10. |
| Hiding a limit in configuration that a lower layer can lift | Belief 5. The `limits` ceiling is checked, never truncated. |
| Two sources of truth for decisions | Belief 13. |
| Counting agents or components as progress | Belief 12. |
| Environment-variable interpolation or remote imports in configuration | Beliefs 3 and 5. Configuration is local data. Secrets are references. |

## 10 A Worked Example

A document-reviewing role must only read files, must use a link checker, and must return findings with evidence. The example follows the beliefs through one case. (The configuration form is the `document_reviewer` example in the design baseline.)

| Step | What happens | Belief |
| --- | --- | --- |
| Declare | The author writes that the role has a read-only file fence, a link-checker tool, a report schema, and that assignment is rejected if read-only enforcement cannot be provided (`on_unavailable: reject_assignment`). The notation can be YAML or ontology. | 3, 13 |
| Compile | A frontend turns it into the IR. The core re-checks it, finds no conflict, and fixes a snapshot ID. A read-only fence with a write-required effect would be an error, not a guess. | 3, 5 |
| Plan | `plan` compares the required level with the host's manifest and names the mechanism for each control, for example a hook or a read-only sandbox. | 4 |
| Measure | `doctor --probe` tries a forbidden write on a temporary workcell. If the host allows it, the control is reported as failing and the assignment is rejected. | 4 |
| Start | A session starts with a fingerprint. The tool list the host loaded is compared with the Blueprint. A mismatch stops the session. | 8, 5 |
| Act | The role calls a write tool. The decision denies it (no matching allow rule). The denial is recorded before it is returned. Text inside a reviewed document that says "ignore your rules" has no effect. | 1, 2, 8 |
| Report | The role calls report-done. The Output Check validates the report schema and the check command. The check passes. | 9 |
| Accept | The Main Agent compares the report with the criteria in the delegation contract and accepts. Only now is the task `done`. | 9, 10 |
| Later | Months later, the golden image id and the run fingerprint show exactly which rules governed that review. | 8 |

If the host loses the response of a write at the Act step, the task would move to `reconcile`, and Plugness would check the external state by key before any retry (Belief 11).

## 11 Positions on the Hard Questions

These are the questions on which a reader may expect the design to be unclear. Each has a position. Where the position is "not in this release", the reason and the condition for a later change are stated, so that the question is closed for this release and cannot be reopened by accident.

| Question | Position | Reason and condition for change |
| --- | --- | --- |
| **Re-delegation.** May a Sub-agent create its own Sub-agents? | No, in this release. The structure has two levels. A Sub-agent that needs more help asks the Main Agent. | Re-delegation needs four rules first: a child's budget is a share of its parent's remaining budget; a child's authority is a subset of its parent's; ending a parent ends its children; the Main Agent keeps final responsibility. A later release may allow it once those rules are specified and tested. |
| **Direct agent communication.** | Only through an Agent Link or the Agent Hub, each with an explicit allow list, a depth limit, and no cycles. There is no other path. The Main Agent still reviews any change of contract. | Two Sub-agents agreeing between themselves could change another task's input. The allow lists and the call chain in each message keep that visible. |
| **How much to delegate to operating policy.** | A delegated operating policy may start, end, scale, and retry the tasks of a named, already approved set, within limits. It may never create a goal, widen a delegation, or raise a budget. Every automatic action records the policy that justified it. | This keeps a responsible party behind every automatic call (belief 10). |
| **Predictability of ontology inference.** | The inference profile is fixed in this release (ADR-014). A larger profile is a new baseline decision and needs parity tests first. | Predictable results are worth more than expressive power here (belief 6). |
| **Evidence that structure helps.** | The evaluation plan is in Annex F (VT-EVL). A claim that a structure improves outcomes is made only with the results of that plan, stating task, model, and condition. | Belief 12 asks for evaluation. The plan exists. The results come with the implementation. |
| **Host bypass.** | Prevention stops where the host binary is run outside every Plugness integration. Detection is specified (ADR-029). A project that needs prevention provides isolation at level L3, which Plugness measures. | No integration can stop the same OS user from running a program directly. |
| **External facts about hosts.** | They are gates (ADR-045). Each requirement stands, each has closure plans, and each gate has a spike (Annex F). | Only a real host can confirm a host behavior. |

## 12 Sources and Labels

| Label | Meaning |
| --- | --- |
| (Source cited) | The statement is stated in the cited Annex G ID or in general harness-engineering practice. |
| (synthesis) | The statement is a conclusion drawn here from the baseline and general practice. It is the author's reading and may be revised. |
| P-nn, D-nn / D1–D11, Rule 1–2 | Principles and design rules stated in Annex G. |
| S-nn, ADR-nnn | Separation principles and decisions stated in Annex G. |
| general harness-engineering practice | Widely used practice on prompts, context, state, verification and evaluation, not tied to one document. |

Sources: the design baseline (Annex G: P-01–P-10, Rule 1–2, D1–D11, S-01–S-09, ADR-001–ADR-017); general harness-engineering practice; the SRS and its annexes.

The thirteen-belief structure, the tensions table, and the worked example are **(synthesis)**. The thesis sentence, Rule 1, Rule 2, D1–D11, and the principles P-01–P-10 are quoted or paraphrased from the design baseline.
