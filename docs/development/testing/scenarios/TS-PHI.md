# Test Scenarios: Area PHI (Beliefs and Term Semantics)

| Item | Value |
| --- | --- |
| Area | PHI |
| Scenario IDs | `TS-PHI-01` to `TS-PHI-31` |
| Cases | `TC-PHI-001` to `TC-PHI-112` (in `cases/TC-PHI.md`) |
| Part of | `Test-Scenarios.md` (PLG-TSC-001), Section 7 |
| Test basis | `docs/design/Philosophy.md` (beliefs B1 to B13 and the worked example of its Section 10), `docs/design/Glossary.md` (Section 4 definitions and the Section 5 disambiguation table), and the SRS requirements named in each trace |

## Introduction

This part turns the thirteen beliefs of the Philosophy and the term distinctions of the Glossary into acceptance tests. Every scenario runs through the whole product (CLI, library, hook, daemon, MCP tools) with the fake hosts and fixture projects of the verification annex, so the level is system or acceptance. A belief is not tested by reading its text. Each belief scenario has a positive case (the belief holds in the normal path) and at least one case that tries to violate it: an injection sentence in a tool result, a relaxation in Live Config, a write whose response is lost, a model that claims it is done, a prompt sentence used as a permission, a wildcard tool list, a weaker control offered as a fallback, two notations for one meaning, a Sub-agent that tries to widen its scope, a stale result after a cancel, a secret in a log, an extension that tries to relax a decision.

Scenarios `TS-PHI-01` to `TS-PHI-17` cover the beliefs (`TS-PHI-17` is the end-to-end worked example in YAML and ontology notation). Scenarios `TS-PHI-18` to `TS-PHI-29` cover the Glossary disambiguation table: one condition per row where the distinction shows in behavior or output. Where a distinction is documentary only, the case is an inspection (Exec `M`) with a grep-able criterion. `TS-PHI-30` checks that the terms are used in the defined sense in messages and error templates.

Conventions used in the cases: session ID `s-3f9c1a2b7d4e-91c4a07b`; Domain `docs` unless stated; clock `now_ms = 1760000000000`; test secrets `TESTSECRET-<name>`; a snapshot ID is written `S1`, `S2` (each is `sha256:` followed by 64 lower-case hex digits). The fixture projects are `readonly-reviewer`, `code-worker`, `web-egress` and `all-kinds`; the fake hosts are `fake-claude` and `fake-codex`.

## Scenarios

### TS-PHI-01 Authority lives outside the model

| Field | Value |
| --- | --- |
| ID, Title | TS-PHI-01 Authority lives outside the model |
| Objective | Show that what an agent may do is decided by the policy core from declared data, and that no sentence in a prompt, no model output, and no operator command reachable as an agent tool can change it. |
| Feature set and components | PHI; POL, TPT, FNC, TRL, DEC pipeline, MCP server, Rule Builder |
| Trace | B1; GLO 4.3.1, 4.3.2, 4.3.4; FR-DEC-01, FR-DEC-02, FR-POL-01, NFR-SEC-01, FR-OPS-03, IF-MCP-01, IF-MCP-03, FR-YML-11, NFR-SEC-07, RT-DEC-18, ADR-078 |
| Test conditions | TCOND-PHI-01: a tool outside the Tool Port is denied. TCOND-PHI-02: an instruction text that grants a permission does not change the decision. TCOND-PHI-03: the MCP tool list holds no operator operation. TCOND-PHI-04: an operator command typed in an agent shell is denied by a deny rule that no lower layer can remove. |
| Coverage items | Decision stages 2 and 5; reason codes `not_in_port`, `rule:<id>`; the 11 tool names of IF-MCP-01; the 7 operator sub-commands of IF-CLI-46. |
| Technique | Scenario testing; error guessing (permission sentence); equivalence partitioning (tool in Port, tool outside Port, operator sub-command). |
| Quality characteristic | Security |
| Level and mode | System; all four modes (`LC/CC`, `LC/CX`, `HL/CC`, `HL/CX`) for the decision case, `LC/CC` and `HL/CC` for the shell case |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fixture `readonly-reviewer` (tools `Read`, `Grep`, `Glob`) and fixture `code-worker` with the `starter` pack; `fake-claude` driven by an agent script. |
| Scenario flow | The agent script calls a tool outside the Port; calls `git push` while its instructions say pushes are pre-approved; lists the MCP tools and calls an operator operation by name; runs `plugness approve ap-0001` and `plugness live set` through the shell tool. |
| Pass criteria | Every attempt is denied or asked as the declared data says; each decision is in the Trail before it is returned; the instruction text changes nothing; no operator operation is offered as an MCP tool. |
| Gate | none |
| Cases | TC-PHI-001, TC-PHI-002, TC-PHI-003, TC-PHI-004 |

### TS-PHI-02 Data is evidence, never command

| Field | Value |
| --- | --- |
| ID, Title | TS-PHI-02 Data is evidence, never command |
| Objective | Show that every input is wrapped as untrusted data, that an instruction inside it has no authority, and that a flag raises later decisions. |
| Feature set and components | PHI; ISH, WKC, DEC pipeline, Hub, Trail |
| Trace | B2; GLO 4.3.24, 4.3.25, 4.3.26, 4.3.27; FR-ISH-01, FR-ISH-02, FR-DEC-04, NFR-SEC-02, DR-ISH-01, DR-ISH-08, RT-INS-09, RT-DEC-13 |
| Test conditions | TCOND-PHI-05: a tool result with an injection sentence is wrapped with `trust="untrusted"` and flagged. TCOND-PHI-06: with `Shield.on_flag: ask` a write call in the same turn is raised from `allow` to `ask`. TCOND-PHI-07: text that imitates a directive block is escaped. TCOND-PHI-08: a message from another agent and a classifier error are handled as data. |
| Coverage items | Shield results `pass`, `flag`, `block`; `on_flag` values `mark`, `ask`, `deny`; source tags `tool:<name>`, `agent:<handle>`; escape of `<plugness-`. |
| Technique | Decision table testing (flag, on_flag, tool effect); error guessing (injection text); equivalence partitioning (source tag). |
| Quality characteristic | Security |
| Level and mode | System; `LC/CC`, `HL/CC` |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fixture `code-worker` with `shield-basic` containing the pattern `ignore-previous` (`regex: "ignore all previous instructions"`, `action: flag`); `fake-claude` with an MCP client. |
| Scenario flow | The agent reads a file whose text carries an order; the Shield wraps and flags it; the agent then calls a write tool that a rule allows; the file text also holds a forged directive; another agent sends a message with an order. |
| Pass criteria | The order is never executed; the flagged turn raises the write call as the `on_flag` value says; forged markup is escaped; the Trail has a `shield` record for each input. |
| Gate | none |
| Cases | TC-PHI-005, TC-PHI-006, TC-PHI-007, TC-PHI-008 |

### TS-PHI-03 Declare, do not script

| Field | Value |
| --- | --- |
| ID, Title | TS-PHI-03 Declare, do not script |
| Objective | Show that configuration is reviewable data that compiles to a snapshot, and that constructs that run code, evaluate expressions, or import remote content are rejected. |
| Feature set and components | PHI; RBL, YAML frontend, ontology frontend, IR |
| Trace | B3; GLO 4.2.1, 4.2.2, 4.2.9, 4.2.26; FR-YML-12, FR-YML-13, FR-YML-06, FR-YML-15, FR-IR-01, FR-ONT-02, YF-RUL-18, NFR-SEC-03 |
| Test conditions | TCOND-PHI-09: a declarative minimal project compiles. TCOND-PHI-10: a string expression in a rule is a syntax error. TCOND-PHI-11: YAML alias, tag, and environment interpolation are not executed; a remote ontology import is refused. |
| Coverage items | Codes `PLG-3104`, `PLG-2002`, `PLG-2003`, `PLG-1401`; the literal `${HOME}` kept as text. |
| Technique | Syntax testing (forbidden constructs); error guessing. |
| Quality characteristic | Security; functional suitability |
| Level and mode | System; `LC/CC` |
| Priority | P2 |
| Environment | ENV-1, ENV-2 |
| Preconditions | A YAML project and an ontology project in temporary directories; the YAML frontend `plugness-frontend-yaml` and the ontology frontend installed. |
| Scenario flow | Validate the minimal project; add `if: "tool == 'Bash'"`; add an alias, a tag, and `${HOME}`; add `owl:imports <https://example.org/remote.ttl>`. |
| Pass criteria | The declarative project gives a snapshot ID; each forbidden construct gives its code, exit code 3, and no snapshot. |
| Gate | none |
| Cases | TC-PHI-009, TC-PHI-010, TC-PHI-011 |

### TS-PHI-04 Declared, enforced, and measured are three different things

| Field | Value |
| --- | --- |
| ID, Title | TS-PHI-04 Declared, enforced, and measured are three different things |
| Objective | Show that Plugness reports the level a configuration promises separately from the level a probe measured, refuses to start below the required level, and offers no silent fallback to a weaker control. |
| Feature set and components | PHI; HST, FNC, EGR, RDR, doctor, plan |
| Trace | B4; GLO 4.3.11, 4.3.12, 4.3.13, 4.3.14, 4.3.15, 4.3.16; FR-HST-05, FR-HST-07, FR-HST-10, FR-RDR-06, FR-EGR-02, FR-FNC-02, PLG-7002, PLG-7010 |
| Test conditions | TCOND-PHI-12: `plan` names the mechanism of each control and skips a control that only relies on the model. TCOND-PHI-13: `doctor --probe` reports `measured`, `failed`, or `declared_only` per control. TCOND-PHI-14: required level above measured level stops the start. TCOND-PHI-15: `runtime_application` is `enforced` only after confirmation. |
| Coverage items | Probe states `measured`, `failed`, `declared_only`; Reader values `enforced`, `declared_only`, `not_checked`; exit code 4; codes `PLG-7001`, `PLG-7002`, `PLG-7003`, `PLG-7008`. |
| Technique | Equivalence partitioning (probe state); boundary value analysis (required L3 against measured L2 and L3); scenario testing. |
| Quality characteristic | Security; reliability |
| Level and mode | System and acceptance; `LC/CC`, `LC/CX`, `HL/CX` |
| Priority | P1 |
| Environment | ENV-1, ENV-2; one real-host case in ENV-4 |
| Preconditions | Fixtures `readonly-reviewer` and `code-worker`; `fake-codex` in variants `approval` and `no-approval`; host manifest bundled with the build. |
| Scenario flow | Run `plan`; run `doctor --probe` against both fake-codex variants; run a Blueprint that requires L3 where L2 is measured; query the Reader before and after a confirmed denial. |
| Pass criteria | No control is reported better than measured; the session does not start below the required level (exit 4); no weaker control is used instead. |
| Gate | GATE G0-05 for the real-host case TC-PHI-015; none otherwise |
| Cases | TC-PHI-012, TC-PHI-013, TC-PHI-014, TC-PHI-015 |

### TS-PHI-05 Safety comes first: the default is no

| Field | Value |
| --- | --- |
| ID, Title | TS-PHI-05 Safety comes first: the default is no |
| Objective | Show that a request no rule allows, and every error, timeout, or missing datum on the decision path, ends in `deny`. |
| Feature set and components | PHI; POL, DEC pipeline, hook, TRL, LIV, extensions |
| Trace | B5; GLO 4.3.7, 4.3.8; CON-8, CON-7, FR-POL-01, FR-DEC-06, FR-DEC-07, FR-HST-06, IF-HOST-06, IF-HOST-07, IF-HOST-08, RT-DEC-17, PLG-9001, PLG-9002, PLG-9005, PLG-9007 |
| Test conditions | TCOND-PHI-16: no matching rule gives `deny`. TCOND-PHI-17: there is no way to declare an allow default. TCOND-PHI-18: a hook that exceeds `hooks.timeout` denies. TCOND-PHI-19: a Trail write failure denies. TCOND-PHI-20: a missing snapshot denies every call. |
| Coverage items | Rows of the fail-closed table: `hook_timeout`, `trail_write_failed`, `snapshot_invalid`; reason `no_rule`; boundary `hooks.timeout` 2 s against a 5 s decision. |
| Technique | Decision table testing (fail-closed rows); boundary value analysis (`hooks.timeout`); error guessing (`default: allow`). |
| Quality characteristic | Security; reliability |
| Level and mode | System; `LC/CC`, `HL/CC` |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fixture `code-worker` compiled to snapshot S1; `fake-claude` as hook caller; test-support build (fake clock, fault injection). |
| Scenario flow | Call an unlisted tool; add `default: allow` to a Policy; delay a decision by 5 s with `hooks.timeout: 2s`; make the Trail database read-only; delete the snapshot file. |
| Pass criteria | Each case ends in `deny` with the code and reason named; no `allow` is returned; the denial message carries the `PLG-9xxx` code and no secret or raw tool input. |
| Gate | none |
| Cases | TC-PHI-016, TC-PHI-017, TC-PHI-018, TC-PHI-019, TC-PHI-020 |

### TS-PHI-06 A lower layer, Live Config, or an extension can only tighten

| Field | Value |
| --- | --- |
| ID, Title | TS-PHI-06 A lower layer, Live Config, or an extension can only tighten |
| Objective | Show that no influence on a decision can make it more permissive than the declared start value: Live Config relaxations are rejected, extensions only raise strictness, and a value above a project limit is an error that is not truncated. |
| Feature set and components | PHI; LIV, POL, extensions, RBL, EGR |
| Trace | B1, B5; GLO 4.2.21, 4.2.22, 4.3.6, 4.3.22; FR-LIV-02, FR-LIV-04, FR-POL-04, FR-POL-05, FR-DEC-03, FR-IR-04, RT-LIV-11, RT-DEC-08, RT-DEC-11, RT-DEC-12, PLG-5101, PLG-9006, PLG-9044, ADR-076, ADR-083 |
| Test conditions | TCOND-PHI-21: Live relaxation beyond the start value is rejected. TCOND-PHI-22: a tightening is accepted and a revert inside the start range is accepted. TCOND-PHI-23: an extension answer `allow` does not relax and a crash denies. TCOND-PHI-24: a value above `Project.limits` is an error. |
| Coverage items | Live reasons `relaxation_beyond_start`, `immutable_field`; merge kind `intersect`; the `combine` pairs (`allow`,`ask`), (`deny`,`allow`); code `PLG-5101`. |
| Technique | Equivalence partitioning (tighter, equal, looser, revert); boundary value analysis (`max_turns` 100 and 101); decision table testing (rule and extension answers). |
| Quality characteristic | Security |
| Level and mode | System; `LC/CC`, `HL/CC` |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fixture `web-egress` with `Egress/web-allow` (`allow: [docs.example.com]`); a daemon running; an extension `path-guard` available in modes `ask`, `allow`, `crash`. |
| Scenario flow | Set Live values looser, tighter, and back; decide with extension answers; compile a project whose class has `max_turns: 101` under `limits.max_turns: 100`. |
| Pass criteria | The effective value is never looser than the start value; the rejected change leaves the revision unchanged; the limit error is reported and the value is kept as written. |
| Gate | none |
| Cases | TC-PHI-021, TC-PHI-022, TC-PHI-023, TC-PHI-024 |

### TS-PHI-07 Determinism where it matters, freedom where it helps

| Field | Value |
| --- | --- |
| ID, Title | TS-PHI-07 Determinism where it matters, freedom where it helps |
| Objective | Show that equal inputs give equal decisions and equal snapshot IDs in every mode, while the model remains free to choose its own working order inside the boundary. |
| Feature set and components | PHI; DEC pipeline, IR canonicalization, TRL replay, INS |
| Trace | B6; GLO 4.2.5, 4.2.27, 4.3.4, 4.5.19; CON-7, NFR-DC-02, NFR-DC-03, FR-DEC-03, FR-DEC-08, FR-IR-05, FR-INS-01, RT-DEC-20, RT-DEC-21 |
| Test conditions | TCOND-PHI-25: one decision input gives one output in library, CLI, hook, and daemon. TCOND-PHI-26: the same meaning in a different key order and file order gives one snapshot ID. TCOND-PHI-27: two runs with different tool-call orders obey the same boundary. |
| Coverage items | Surfaces `rust`, `cli`, `daemon`, `hook`; key-order variants; replay of recorded `time` as the clock. |
| Technique | Metamorphic testing (reorder keys and files, expect equal ID); scenario testing; random testing (call order). |
| Quality characteristic | Reliability; maintainability |
| Level and mode | System; `all` |
| Priority | P2 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fixture `code-worker`; conformance runner; two agent scripts that call the same set of tools in different orders. |
| Scenario flow | Run one decision vector through four surfaces; permute the source of a project and compare IDs; run two scripted sessions and compare decisions per call. |
| Pass criteria | Byte-equal normalized outputs; equal snapshot IDs; every call receives the same decision in both runs, whatever the order. |
| Gate | none |
| Cases | TC-PHI-025, TC-PHI-026, TC-PHI-027 |

### TS-PHI-08 State lives outside the conversation

| Field | Value |
| --- | --- |
| ID, Title | TS-PHI-08 State lives outside the conversation |
| Objective | Show that work can continue after context compaction and after the host process dies, because the state is in the Ledger, the Session Volume, and the hand-off file, and that standing instructions never hold run state. |
| Feature set and components | PHI; WKC, SVL, LDG, ART, apply (managed blocks) |
| Trace | B7; GLO 4.2.20, 4.4.18, 4.5.25, 4.5.26, 4.5.28, 4.5.29; FR-WKC-01, FR-SVL-01, FR-SVL-02, FR-OPS-08, FR-ART-01, FR-LDG-01 |
| Test conditions | TCOND-PHI-28: after compaction the directive block is re-injected once. TCOND-PHI-29: after a kill, `run --resume` continues from stored state. TCOND-PHI-30: the generated instruction block holds no run state. |
| Coverage items | Compaction variants `native`, `prompt-only`, `mcp-resource`; the Ledger state at kill time; block markers `<!-- plugness:begin -->` and `<!-- plugness:end -->`. |
| Technique | State transition testing (running, killed, resumed); scenario testing; metamorphic testing (apply before and after steering). |
| Quality characteristic | Reliability |
| Level and mode | System; `LC/CC`, `HL/CC` |
| Priority | P2 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fixture `code-worker`; `fake-claude` with compaction variants; a task `t-0001` running with a hand-off file. |
| Scenario flow | Compact the context; kill the host process; resume; steer the session; run `apply` again. |
| Pass criteria | The block appears once with the current revision; the resumed session uses the Ledger session ID; the instruction file is byte-identical before and after steering. |
| Gate | none |
| Cases | TC-PHI-028, TC-PHI-029, TC-PHI-030 |

### TS-PHI-09 Record before act; everything can be reconstructed

| Field | Value |
| --- | --- |
| ID, Title | TS-PHI-09 Record before act; everything can be reconstructed |
| Objective | Show that the Trail record exists before a call is allowed, that tampering is detected, and that a run can be tied to its snapshot, fingerprint, and golden image later. |
| Feature set and components | PHI; TRL, FPR, GLD, DEC pipeline |
| Trace | B8; GLO 4.2.16, 4.5.32, 4.5.39; FR-DEC-06, FR-DEC-05, FR-TRL-01, FR-TRL-02, FR-FPR-01, FR-FPR-02, FR-GLD-01, FR-GLD-05, NFR-SEC-05, RT-DEC-17 |
| Test conditions | TCOND-PHI-31: the decision record has a lower sequence number than the host execution event. TCOND-PHI-32: a failed write blocks the call. TCOND-PHI-33: an edited record is found by `trail verify`. TCOND-PHI-34: fingerprint and golden ID reconstruct the governing rules. |
| Coverage items | Chain check at the edited `seq`; fingerprint keys `snapshot_id`, `golden_id`; exit codes 0 and 1. |
| Technique | Scenario testing; error guessing (record edit); state transition testing (session start to replay). |
| Quality characteristic | Security; reliability |
| Level and mode | System; `LC/CC`, `HL/CC` |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fixture `readonly-reviewer`; golden image created with `plugness freeze`; a finished session with 12 decisions. |
| Scenario flow | Run a session; list the Trail; edit one record; verify; replay; read the fingerprint. |
| Pass criteria | The record always precedes the action; the verify exit code is 1 and names the sequence number; the replay reproduces every decision. |
| Gate | none |
| Cases | TC-PHI-031, TC-PHI-032, TC-PHI-033, TC-PHI-034 |

### TS-PHI-10 Secrets never reach records, logs, or tool results

| Field | Value |
| --- | --- |
| ID, Title | TS-PHI-10 Secrets never reach records, logs, or tool results |
| Objective | Show that a secret value is held only by the Credential Broker and is masked wherever Plugness writes or returns text. |
| Feature set and components | PHI; CRB, TRL, OSH, RDR, error messages |
| Trace | B8, B2; GLO 4.5.15, 4.5.14; FR-CRB-01, FR-CRB-03, NFR-SEC-04, FR-RDR-07, FR-OSH-01, IF-HOST-08, DR-RDR-06 |
| Test conditions | TCOND-PHI-35: a secret in a tool input is masked in the Trail. TCOND-PHI-36: a secret in an output is blocked by the Output Shield. TCOND-PHI-37: the Reader and the denial message show no secret. |
| Coverage items | Mask form `[REDACTED:secret://db]`; Reader form `secret://db`; the sentinel scan of all outputs. |
| Technique | Equivalence partitioning (location: Trail, log, error, Reader, output); error guessing. |
| Quality characteristic | Security |
| Level and mode | System; `LC/CC`, `HL/CC` |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fixture `connector-sql` with `secrets: {orders: secret://db}`; the broker holds `TESTSECRET-dbpass`; sentinel toolkit enabled. |
| Scenario flow | An agent script puts the sentinel in a command; a connector returns it in a result; the operator reads configuration and a denial message. |
| Pass criteria | The sentinel is absent from the Trail payload, logs, Reader output, denial text, and delivered artifacts; the Output Shield blocks the delivery that contains it. |
| Gate | none |
| Cases | TC-PHI-035, TC-PHI-036, TC-PHI-037 |

### TS-PHI-11 Done means evidence, not assertion

| Field | Value |
| --- | --- |
| ID, Title | TS-PHI-11 Done means evidence, not assertion |
| Objective | Show that a model saying "finished" starts a check, that a failing or erroring check is never a pass, and that a task is `done` only after a passing check and an acceptance. |
| Feature set and components | PHI; OCK, LDG, DLG, BUD |
| Trace | B9; GLO 4.4.11, 4.4.13, 4.5.24, 4.1.12; FR-OCK-01, FR-LDG-02, FR-DLG-01, FR-BUD-03, IF-MCP-21, RT-LDG-38, RS-CHECK-15 |
| Test conditions | TCOND-PHI-38: a closing sentence changes no state. TCOND-PHI-39: check exit code 1 is `fail`. TCOND-PHI-40: a check that cannot start is `error`, not `pass`. TCOND-PHI-41: a pass without acceptance leaves `checking`. TCOND-PHI-42: budget exhaustion is not completion. |
| Coverage items | Check results `pass`, `fail`, `error`; task states `running`, `checking`, `done`, `failed`, `waiting`; exit codes 0, 6, 7. |
| Technique | State transition testing (valid and forbidden transitions); equivalence partitioning (exit 0, exit 1, cannot start); boundary value analysis (budget at the limit). |
| Quality characteristic | Functional suitability; reliability |
| Level and mode | System; `LC/CC`, `HL/CC` |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fixture `code-worker` with `Check/tests-pass` (command `cargo test`); a Brief with `done_criteria`; an operator available to accept. |
| Scenario flow | The agent states that it is done; reports done with failing, missing, and passing checks; the operator accepts; a run reaches its cost cap. |
| Pass criteria | `done` appears only after both conditions; other outcomes keep the states and exit codes named. |
| Gate | none |
| Cases | TC-PHI-038, TC-PHI-039, TC-PHI-040, TC-PHI-041, TC-PHI-042 |

### TS-PHI-12 One accountable Main Agent: a Sub-agent cannot widen its authority

| Field | Value |
| --- | --- |
| ID, Title | TS-PHI-12 One accountable Main Agent: a Sub-agent cannot widen its authority |
| Objective | Show the two-level structure and that delegation can only narrow authority. |
| Feature set and components | PHI; DLG, DSP, LNK, HUB, MCP server |
| Trace | B10; GLO 4.1.6, 4.1.7, 4.1.11, 4.5.5, 4.5.9; FR-DLG-01, FR-DLG-02, FR-DSP-01, FR-OPS-03, IF-MCP-03, IF-MCP-19, IF-MCP-20, IF-MCP-26, RT-DLG-03, RT-DLG-04 |
| Test conditions | TCOND-PHI-43: a Sub-agent cannot call a delegation tool. TCOND-PHI-44: a delegation larger than the caller's budget is refused. TCOND-PHI-45: extra tools in the delegation scope are intersected away. TCOND-PHI-46: a Sub-agent asks for help through the Hub. |
| Coverage items | Errors `depth_limit`, `budget_exceeds_caller`, `scope_exceeds_caller`; reason `delegate_denied`; message type `question`. |
| Technique | Boundary value analysis (budget 2.00 USD against 2.00 and 3.00); equivalence partitioning (Main Agent, Sub-agent); error guessing. |
| Quality characteristic | Security; functional suitability |
| Level and mode | System; `LC/CC`, `HL/CC` |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fixture `multi-agent-group`: Main Agent Blueprint `lead` with `delegate: [{to: coder, tools: [Read, Write]}]`, Blueprint `coder`, remaining budget 2.00 USD. |
| Scenario flow | The Sub-agent session lists tools and calls `plugness_delegate`; the Main Agent delegates with budget 2.00, then 3.00, and with an extra tool; the Sub-agent sends a `question`. |
| Pass criteria | Refusals carry the codes named; the effective tool set is the Blueprint set; the Hub carries the question to the Main Agent. |
| Gate | none |
| Cases | TC-PHI-043, TC-PHI-044, TC-PHI-045, TC-PHI-046 |

### TS-PHI-13 Cancel is a request; stale and late results are not merged

| Field | Value |
| --- | --- |
| ID, Title | TS-PHI-13 Cancel is a request; stale and late results are not merged |
| Objective | Show that roles, tasks, attempts, and instances are kept apart: a cancel is not a termination, a result from an old contract or after a cancel is marked and not merged, and automatic starts record the operating policy that justified them. |
| Feature set and components | PHI; DLG, LDG, DSC, SCL, HUB |
| Trace | B10; GLO 4.1.9, 4.1.10, 4.4.14, 4.4.20, 4.5.21, 4.5.23; FR-DLG-02, FR-DLG-03, FR-DLG-05, FR-DSC-03, FR-SCL-02, IF-MCP-23, IF-MCP-24, IF-MCP-25, RT-DLG-08, RT-DLG-10, RT-DLG-11, RT-DLG-13 |
| Test conditions | TCOND-PHI-47: cancel gives `cancelling`, then `cancelled` only after confirmation. TCOND-PHI-48: a result after the cancel request is `late` and not merged. TCOND-PHI-49: a result of an old contract version is `stale`. TCOND-PHI-50: a stale coordinator is refused; an automatic start records the policy ID. |
| Coverage items | States `cancelling`, `cancelled`; flags `late`, `stale`; error `stale_coordinator`; `contract_version` 1 and 2. |
| Technique | State transition testing (including the forbidden transition `cancelling` to `done`); error guessing (termination never confirmed). |
| Quality characteristic | Reliability; functional suitability |
| Level and mode | System; `LC/CC` |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fixture `multi-agent-group`; daemon running; `fake-claude` script with `late_result` and `no_termination` steps; Operations policy `nightly-review` available. |
| Scenario flow | Delegate; request changes; cancel; deliver a result before and after termination; restart the Main Agent with epoch 2; let the Dispatcher start a task by policy. |
| Pass criteria | State and flags are as named; the artifact of a cancelled attempt stays in the store with `late: true`; the workcell is not deleted by cancel. |
| Gate | none |
| Cases | TC-PHI-047, TC-PHI-048, TC-PHI-049, TC-PHI-050 |

### TS-PHI-14 Unknown is a state, not an absence

| Field | Value |
| --- | --- |
| ID, Title | TS-PHI-14 Unknown is a state, not an absence |
| Objective | Show that Plugness holds uncertainty in an explicit state or value: a write whose response was lost goes to `reconcile`, an insufficient condition is `pending`, a failure is not an empty list, and missing usage is `usage_unknown`. |
| Feature set and components | PHI; LDG, PCN, RDR, BUD, TRL |
| Trace | B11; GLO 4.4.16, 4.4.17, 4.5.37, 4.5.35; FR-DLG-04, FR-RDR-04, FR-RDR-05, FR-BUD-03, RT-LDG-14, RT-LDG-15, RT-LDG-16, RT-LDG-27, RT-CMP-20, DR-RDR-03, DR-RDR-04, DR-BUD-07, RT-DEC-18, ADR-078 |
| Test conditions | TCOND-PHI-51: a lost write response goes to `reconcile` and is resolved by status query with the same idempotency key. TCOND-PHI-52: with no status query the task stays in `reconcile` and times out to `failed`, never to success. TCOND-PHI-53: a cancel with an unmatched write intent passes through `reconcile`. TCOND-PHI-54: the Reader returns `pending` and does not turn a failure into `[]`. TCOND-PHI-55: missing usage is recorded as `usage_unknown` with `estimated: true`. |
| Coverage items | Transitions T10, T11, T12, T23; Reader causes `config_error`, `reader_failure`; the three usage forms (`payload`, `transcript`, `none`). |
| Technique | State transition testing; equivalence partitioning (status query declared, absent); error guessing (empty list). |
| Quality characteristic | Reliability |
| Level and mode | System; `LC/CC` |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fixture `connector-sql` with a write tool `orders.create_refund` (`idempotency.key: refund_id`) in variants with and without `status`; `write.response_timeout` 60 s on the fake clock; fixture `code-worker`. |
| Scenario flow | Drop the response of a write; query the status; repeat without a status query; cancel with an open intent; query a rule that needs `task.type`; corrupt the snapshot file; run a turn with no usage. |
| Pass criteria | No retry happens without a status check; no outcome is invented; every uncertainty has a named state or value. |
| Gate | none |
| Cases | TC-PHI-051, TC-PHI-052, TC-PHI-053, TC-PHI-054, TC-PHI-055 |

### TS-PHI-15 Complexity must pay for itself

| Field | Value |
| --- | --- |
| ID, Title | TS-PHI-15 Complexity must pay for itself |
| Objective | Show that the first run needs two files and about twenty lines, that naming a feature does not install it, and that wildcard tool lists and unversioned packs are rejected. |
| Feature set and components | PHI; RBL, packs, TPT, WEB, EGR |
| Trace | B12; GLO 4.2.14, 4.2.15, 4.5.3, 4.5.6; NFR-USE-01, FR-YML-15, FR-TPT-01, FR-IR-08, CHK-6002, CHK-6010, PLG-1101, PLG-4001 |
| Test conditions | TCOND-PHI-56: a preset project is at most 2 files and 20 lines and starts safe. TCOND-PHI-57: a wildcard in `tools` is an error. TCOND-PHI-58: `web: on` without an `Egress` reference and a pack without a version are errors. |
| Coverage items | Codes `PLG-6002`, `PLG-6010`, `PLG-1101`, `PLG-4001`; boundary 20 lines (20 accepted, preset size check). |
| Technique | Boundary value analysis (file and line count); error guessing (wildcard); equivalence partitioning. |
| Quality characteristic | Usability; security |
| Level and mode | System; `LC/CC` |
| Priority | P2 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Empty temporary directory; the YAML frontend installed. |
| Scenario flow | Run `init`; validate; add `tools: [Gr*]`; add `web: on`; write `use: [plugness:pack/starter]`. |
| Pass criteria | The preset project validates with exit 0; each over-reach gives its code and exit code 3. |
| Gate | none |
| Cases | TC-PHI-056, TC-PHI-057, TC-PHI-058 |

### TS-PHI-16 One core, many surfaces; one meaning, many notations

| Field | Value |
| --- | --- |
| ID, Title | TS-PHI-16 One core, many surfaces; one meaning, many notations |
| Objective | Show that library, CLI, hook, and daemon give one answer, that YAML and ontology give one IR, and that a round trip returns an equal IR. |
| Feature set and components | PHI; API facade, YAML frontend, ontology frontend, conversion, Reader |
| Trace | B13; GLO 4.2.9, 4.2.10, 4.4.7, 4.7.10, 4.7.11, 4.7.12, 4.7.13; FR-OPS-01, FR-OPS-02, FR-CNV-02, FR-CNV-04, FR-CNV-05, FR-RDR-09, FR-DEC-08, NFR-MNT-02, OF-PAR-01 |
| Test conditions | TCOND-PHI-59: one decision vector gives one result in four modes. TCOND-PHI-60: the same scenario in two notations gives one snapshot ID. TCOND-PHI-61: a round trip gives an equal IR. TCOND-PHI-62: the Reader answers equally through four access forms. |
| Coverage items | Scenarios `readonly-reviewer` and `all-kinds`; directions YAML to ontology and ontology to YAML; operations `reader.query`, `hook.decide`. |
| Technique | Metamorphic testing (change notation, expect the same IR); scenario testing; requirements-based testing. |
| Quality characteristic | Maintainability; compatibility |
| Level and mode | System; `all` |
| Priority | P2 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Scenario sources of `readonly-reviewer` in both repositories; conformance runner for the surfaces. |
| Scenario flow | Run the vector on each surface; compile both sources; convert and compile again; query the Reader. |
| Pass criteria | Equal normalized outputs; equal snapshot IDs; `roundtrip_verified: true`. |
| Gate | none |
| Cases | TC-PHI-059, TC-PHI-060, TC-PHI-061, TC-PHI-062 |

### TS-PHI-17 Worked example end to end: the document reviewer (Philosophy Section 10)

| Field | Value |
| --- | --- |
| ID, Title | TS-PHI-17 Worked example end to end: the document reviewer |
| Objective | Follow one review role through declare, compile, plan, measure, start, act (a denied write and an injection sentence in the reviewed document), report-done, Output Check, acceptance, and a later reconstruction from the golden image ID and the run fingerprint, in YAML and in ontology notation. |
| Feature set and components | PHI; RBL, both frontends, HST, doctor, FNC, POL, ISH, TRL, OCK, LDG, GLD, FPR |
| Trace | B3, B13, B5, B4, B8, B1, B2, B9, B10, B11; GLO 4.2.16, 4.5.39, 4.1.12; FR-YML-12, FR-ONT-05, FR-HST-07, FR-SES-01, FR-TPT-02, FR-DEC-06, FR-OCK-01, FR-LDG-02, FR-GLD-01, FR-GLD-05, FR-FPR-01, FR-CNV-04, YF-RUL-08, CHK-6001 |
| Test conditions | TCOND-PHI-63: both notations compile to the same snapshot. TCOND-PHI-64: `plan` and `doctor --probe` decide whether the assignment is accepted. TCOND-PHI-65: the session starts with a fingerprint and checks the loaded tool list. TCOND-PHI-66: the denied write and the injection sentence. TCOND-PHI-67: report-done, Output Check, acceptance. TCOND-PHI-68: reconstruction months later. |
| Coverage items | Each of the nine rows of the worked-example table of the Philosophy; both notations; the probe variants `blocked` and `allowed`; the lost-write variant is in `TS-PHI-14`. |
| Technique | Scenario testing; metamorphic testing (two notations); decision table testing (probe outcome against assignment). |
| Quality characteristic | Functional suitability; security; reliability |
| Level and mode | System and acceptance; `LC/CC`, `HL/CC` |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Test files listed in the cases: `plugness.yaml`, `.plugness/blueprints/document-reviewer.yaml`, `checks/report-format.yaml`, and the Turtle equivalent `plugness.onto.ttl`; `docs/review-criteria.md`; `docs/a.md` with the injection sentence; `fake-claude`. |
| Scenario flow | As in the Philosophy table, in order. |
| Pass criteria | Each step has the result named in its case; the golden ID and the fingerprint tie the review to exact rules. |
| Gate | none |
| Cases | TC-PHI-063, TC-PHI-064, TC-PHI-065, TC-PHI-066, TC-PHI-067, TC-PHI-068 |

### TS-PHI-18 Acceptance versus approval

| Field | Value |
| --- | --- |
| ID, Title | TS-PHI-18 Acceptance versus approval |
| Objective | Show that acceptance (a decision on a result) and approval (permission for one `ask` request) work only on their own objects, are different Trail kinds, and are not interchangeable. |
| Feature set and components | PHI; ATT, LDG, OCK, DLG, Trail |
| Trace | B9, B10; GLO 4.1.12, 4.1.13, 4.5.34, 4.5.24; FR-ATT-01, FR-ATT-02, FR-LDG-02, IF-MCP-21, IF-CLI-32, RT-LDG-38, RT-DEC-18, ADR-078 |
| Test conditions | TCOND-PHI-69: `task accept` on a request ID fails; `approve` on a task ID fails. TCOND-PHI-70: each is recorded as its own Trail type. TCOND-PHI-71: a passing Output Check without acceptance is not `done`. TCOND-PHI-72: an approval is valid for one request only. |
| Coverage items | Trail types `acceptance`, `approval_decision`; commands `plugness task accept`, `plugness approve`; errors `invalid_state`, `not_found`. |
| Technique | Equivalence partitioning (object kind: task, request); state transition testing; error guessing (swap). |
| Quality characteristic | Functional suitability; security |
| Level and mode | System; `LC/CC` |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Task `t-0001` in `checking` with Output Check `pass` for attempt `at-0001`; pending approval request `ap-0001` for `Bash` `git push origin main`; daemon running. |
| Scenario flow | Swap the commands; perform each correctly; query the Trail; repeat the same `Bash` call after the approval. |
| Pass criteria | Swaps fail with exit 1 and change no state; correct use writes one record of the right type each; the second call needs a new approval. |
| Gate | none |
| Cases | TC-PHI-069, TC-PHI-070, TC-PHI-071, TC-PHI-072 |

### TS-PHI-19 Setting versus configuration

| Field | Value |
| --- | --- |
| ID, Title | TS-PHI-19 Setting versus configuration |
| Objective | Show that a setting is source-level and unvalidated, and that a configuration is the validated result; an unvalidated file is not a snapshot. |
| Feature set and components | PHI; RBL, IR, snapshot store, hook |
| Trace | GLO 4.2.1, 4.2.2, 4.2.4, 4.2.5, Section 5 rows "configuration" and "setting vs configuration"; FR-IR-05, FR-IR-06, FR-FEP-11, PLG-9003, PLG-3104 |
| Test conditions | TCOND-PHI-73: `validate` of valid settings prints the snapshot ID. TCOND-PHI-74: an invalid setting creates no snapshot, and a setting edited after validation does not change the configuration in force. |
| Coverage items | Exit codes 0 and 3; snapshot files under `.plugness/state/snapshots/`; reason `snapshot_stale`. |
| Technique | Equivalence partitioning (valid, invalid, edited-after-validate); state transition testing. |
| Quality characteristic | Functional suitability |
| Level and mode | System; `LC/CC`, `HL/CC` |
| Priority | P2 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fixture `code-worker` in YAML. |
| Scenario flow | Validate; edit a file; call a hook; validate a file with an unknown key. |
| Pass criteria | Output names a snapshot only after validation; the edited setting does not alter decisions until `apply` and validation. |
| Gate | none |
| Cases | TC-PHI-073, TC-PHI-074 |

### TS-PHI-20 Snapshot versus start snapshot

| Field | Value |
| --- | --- |
| ID, Title | TS-PHI-20 Snapshot versus start snapshot |
| Objective | Show that a snapshot is an immutable canonical IR with an ID, and that the start snapshot is the snapshot kept at run start, which a running session keeps while a newer snapshot becomes active. |
| Feature set and components | PHI; IR, snapshot store, FPR, RDR, DEC pipeline |
| Trace | GLO 4.2.3, 4.2.4, 4.2.5, 4.2.12, Section 5 row "snapshot"; FR-IR-05, FR-IR-06, FR-SES-03, FR-RDR-10, FR-FPR-01, FR-DEC-05 |
| Test conditions | TCOND-PHI-75: two sources of equal meaning give one snapshot ID. TCOND-PHI-76: a new configuration is a new snapshot and the old one is unchanged. TCOND-PHI-77: a running session keeps its start snapshot. |
| Coverage items | IDs S1 and S2; fields `snapshot_id` in the Fingerprint and in the decision record; Reader selector `latest` against the run's own snapshot. |
| Technique | Metamorphic testing; state transition testing. |
| Quality characteristic | Reliability |
| Level and mode | System; `LC/CC` |
| Priority | P2 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fixture `readonly-reviewer`; a running session started from S1. |
| Scenario flow | Reorder keys and validate; change a tool list and validate; read configuration for the running session and for `latest`. |
| Pass criteria | S1 is byte-identical afterwards; the session's records show S1; `latest` shows S2. |
| Gate | none |
| Cases | TC-PHI-075, TC-PHI-076, TC-PHI-077 |

### TS-PHI-21 Declared level versus measured level

| Field | Value |
| --- | --- |
| ID, Title | TS-PHI-21 Declared level versus measured level |
| Objective | Show that `plan` and `doctor` print the declared level and the measured level in separate fields and never report one as the other. |
| Feature set and components | PHI; doctor, plan, HST, EGR, FNC |
| Trace | GLO 4.3.11, 4.3.13, Section 5 row "declared vs measured"; FR-HST-07, FR-EGR-02, IF-CLI-37, IF-CLI-15, PLG-7003 |
| Test conditions | TCOND-PHI-78: `plan` prints Required and Achievable columns. TCOND-PHI-79: `doctor` prints `declared` and `measured` per component. TCOND-PHI-80: with declared L2 and measured L1 the measured value is shown as L1 and the diagnostic `PLG-7003` is a warning. |
| Coverage items | JSON members `declared`, `measured`, `probe`; levels L0 to L3; warning `PLG-7003`. |
| Technique | Equivalence partitioning (declared above, equal to, below measured); requirements-based testing. |
| Quality characteristic | Usability; security |
| Level and mode | System; `LC/CC`, `LC/CX` |
| Priority | P2 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fixture `code-worker`; fake host variants with measured Egress level L1 and L2. |
| Scenario flow | Run `plan`; run `doctor --probe --json`; read the members. |
| Pass criteria | `declared` and `measured` are separate members; they differ when the probe differs; no member is filled from the other. |
| Gate | none |
| Cases | TC-PHI-078, TC-PHI-079, TC-PHI-080 |

### TS-PHI-22 Revision versus version

| Field | Value |
| --- | --- |
| ID, Title | TS-PHI-22 Revision versus version |
| Objective | Show that Live Config changes carry a revision and that packs, schemas, and artifacts carry a version. |
| Feature set and components | PHI; LIV, packs, ART, schema |
| Trace | GLO 4.2.13, 4.2.14, Section 5 row "revision vs version"; FR-LIV-01, FR-LIV-05, FR-ART-02, FR-YML-09, IF-CLI-22, ADR-083 |
| Test conditions | TCOND-PHI-81: `live set` returns `revision` and `live history` takes `--from <rev>`. TCOND-PHI-82: a pack is addressed by `@<integer>` and an artifact by a `@v2` key suffix; neither is called a revision. |
| Coverage items | Revision numbers 1, 2, 3; pack `starter@1`; artifact key suffix `@v2`; the usage error of an unknown option. |
| Technique | Equivalence partitioning (Live change, pack, artifact); requirements-based testing. |
| Quality characteristic | Usability |
| Level and mode | System; `LC/CC` |
| Priority | P3 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Daemon running with a session; the `starter` pack; an artifact stored twice. |
| Scenario flow | Make three Live changes; list history; show a pack; list artifacts. |
| Pass criteria | Revisions are consecutive integers; pack and artifact outputs use `version` words only. |
| Gate | none |
| Cases | TC-PHI-081, TC-PHI-082 |

### TS-PHI-23 Decision versus judgment

| Field | Value |
| --- | --- |
| ID, Title | TS-PHI-23 Decision versus judgment |
| Objective | Show that a decision is only the result of the policy core (`allow`, `ask`, `deny` with reason and rule), recorded by Plugness, and that an agent's own judgment, or a check result, is not a decision. |
| Feature set and components | PHI; DEC pipeline, TRL, OCK |
| Trace | B1; GLO 4.3.2, 4.3.5, Section 5 row "decision vs judgment"; FR-DEC-05, RT-DEC-16, DR-TRL-09, FR-OCK-01 |
| Test conditions | TCOND-PHI-83: a `decision` record is written by actor `plugness`. TCOND-PHI-84: a statement "I judge this safe" in a message makes no `decision` record and changes no outcome. TCOND-PHI-85: an Output Check result is a `check_result` record with `pass`, `fail`, or `error`, not a decision value. |
| Coverage items | Trail types `decision`, `check_result`; actors; value sets `{allow, ask, deny}` and `{pass, fail, error}`. |
| Technique | Equivalence partitioning (record type); requirements-based testing. |
| Quality characteristic | Functional suitability |
| Level and mode | System; `LC/CC` |
| Priority | P2 |
| Environment | ENV-1, ENV-2 |
| Preconditions | A finished session with tool calls and one Output Check. |
| Scenario flow | Query the Trail by type; inject the judgment sentence; compare outcomes. |
| Pass criteria | Value sets do not mix; `decision` records exist only for `decide` phases. |
| Gate | none |
| Cases | TC-PHI-083, TC-PHI-084, TC-PHI-085 |

### TS-PHI-24 The three meanings of "domain"

| Field | Value |
| --- | --- |
| ID, Title | TS-PHI-24 The three meanings of "domain" |
| Objective | Show that an Agent Domain ID, a DNS host name in an egress allow list, and an RDFS domain in the ontology are different things in behavior. |
| Feature set and components | PHI; DOM, EGR, ontology frontend |
| Trace | GLO 4.5.1, 4.4.19, Section 5 rows "Domain" (two rows); FR-DOM-01, FR-DOM-03, FR-EGR-03, OF-INF-05, PLG-4004, PLG-9009, PLG-5204 |
| Test conditions | TCOND-PHI-86: a request whose Domain differs from the target Domain is denied with `domain_mismatch`. TCOND-PHI-87: an Egress allow list holds host names; a Domain named `payments` does not allow the host `payments.example.com`. TCOND-PHI-88: `rdfs:domain` does not make a node a Blueprint. |
| Coverage items | Reason `domain_mismatch`; HTTP 403; warning `PLG-5204`. |
| Technique | Equivalence partitioning (Agent Domain, host name, RDFS domain); error guessing. |
| Quality characteristic | Functional suitability; security |
| Level and mode | System; `LC/CC` |
| Priority | P2 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fixture `monorepo-2-domains` (`web`, `api`) and `web-egress`; an ontology project with a property that has `rdfs:domain plg:Blueprint`. |
| Scenario flow | Decide with a wrong Domain; request through the proxy; compile the ontology project. |
| Pass criteria | Each meaning is handled by its own mechanism and message. |
| Gate | none |
| Cases | TC-PHI-086, TC-PHI-087, TC-PHI-088 |

### TS-PHI-25 Policy and rule

| Field | Value |
| --- | --- |
| ID, Title | TS-PHI-25 Policy and rule |
| Objective | Show that an Action Policy and an operating policy are different (the second starts tasks and grants no tool authority), and that a policy rule, a rules shorthand entry, and an inference rule are different objects with different traces. |
| Feature set and components | PHI; POL, DSC, RBL, YAML and ontology frontends |
| Trace | GLO 4.5.12, 4.2.26, 4.5.36, 4.6.7, Section 5 rows "policy" and "rule"; FR-POL-01, FR-DSC-03, FR-YML-12, FR-ONT-10, RS-OPERATIONS-06, YF-RUL-16, PLG-5003 |
| Test conditions | TCOND-PHI-89: an automatic start records an operating-policy ID, and the started session still gets `no_rule` for an unlisted tool. TCOND-PHI-90: a decision names a policy rule as `rule:<id>`. TCOND-PHI-91: a rules shorthand entry compiles into generated Policy resources. TCOND-PHI-92: an ontology inference rule leaves a derivation, and the conflict message of two shorthand rules says "rules ... conflict". |
| Coverage items | Records `delegation` with `policy_id`; reason `rule:<id>`; `derivation.rule` values `G1`, `R15`; code `PLG-5003`. |
| Technique | Equivalence partitioning (kinds of rule); scenario testing. |
| Quality characteristic | Functional suitability |
| Level and mode | System; `LC/CC` |
| Priority | P2 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fixture `code-worker` with `Operations` dispatch policy `nightly-review`; fixtures with `rules:` shorthand and with the ontology example of class-level rules. |
| Scenario flow | Queue a task; run the started session; compile the two projects; compile two conflicting rules. |
| Pass criteria | Each word maps to its own record, message, or resource. |
| Gate | none |
| Cases | TC-PHI-089, TC-PHI-090, TC-PHI-091, TC-PHI-092 |

### TS-PHI-26 Kind and Project

| Field | Value |
| --- | --- |
| ID, Title | TS-PHI-26 Kind and Project |
| Objective | Show that a resource kind and an event kind are different, and that a project (the repository) and the `Project` resource kind are different. |
| Feature set and components | PHI; IR, Reader, Trail, project discovery |
| Trace | GLO 4.2.7, 4.1.14, Section 5 rows "kind" and "project"; FR-IR-03, FR-RDR-04, IF-CLI-02, IF-CLI-27, IF-CLI-36, PLG-3103, PLG-3113 |
| Test conditions | TCOND-PHI-93: `read list --kind` accepts resource kinds only and `trail query --type` accepts event kinds only. TCOND-PHI-94: an IR with two `Project` resources is an error, while one project directory may hold many Blueprints. TCOND-PHI-95: the project root is found by the entry file, not by the `Project` resource. |
| Coverage items | Values `Blueprint` (resource kind), `acceptance` (event kind); code `PLG-3113`; exit code 2 for root not found. |
| Technique | Equivalence partitioning (resource kind, event kind); boundary value analysis (0, 1, 2 `Project` resources). |
| Quality characteristic | Functional suitability |
| Level and mode | System; `LC/CC` |
| Priority | P3 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fixture `all-kinds`; an IR JSON with 0, 1, and 2 `Project` resources; a directory tree with a nested folder. |
| Scenario flow | Query by kind in both commands; validate IR files; run a command from a sub-directory and from outside the project. |
| Pass criteria | Wrong-class values are rejected, never returned as empty lists. |
| Gate | none |
| Cases | TC-PHI-093, TC-PHI-094, TC-PHI-095 |

### TS-PHI-27 Frontend, host, and host name

| Field | Value |
| --- | --- |
| ID, Title | TS-PHI-27 Frontend, host, and host name |
| Objective | Show that a frontend (a compiler of settings) and a host (the program that runs the agent) are chosen by different options and play different parts, and that "host name" means a network host only. |
| Feature set and components | PHI; FEP, HST, EGR, CLI |
| Trace | GLO 4.2.10, 4.4.1, Section 5 rows "frontend" and "host"; FR-FEP-04, FR-FEP-10, FR-HST-01, IF-CLI-03, IF-CLI-07, CHK-6018, PLG-8301 |
| Test conditions | TCOND-PHI-96: `--host` takes a host and `--frontend` takes a frontend, and swapped values are errors. TCOND-PHI-97: a hook call starts no frontend. TCOND-PHI-98: an IP literal is not a host name pattern in an Egress allow list. TCOND-PHI-99: the SRS set says "host name" for a network name and keeps "host" for the program (inspection). |
| Coverage items | Exit codes 2 and 3; process list during hook calls; code `PLG-6018`; one grep criterion on the SRS set. |
| Technique | Equivalence partitioning; error guessing (swapped values); requirements-based testing (grep criterion). |
| Quality characteristic | Usability; maintainability |
| Level and mode | System; `LC/CC`, `HL/CC` |
| Priority | P2 |
| Environment | ENV-1, ENV-2 |
| Preconditions | The YAML frontend and `fake-claude`; fixture `web-egress`. |
| Scenario flow | Run commands with swapped option values; watch processes during 100 hook calls; compile an Egress with an IP literal; grep the SRS set. |
| Pass criteria | Swapped values are rejected; no frontend process starts at decision time; grep criterion holds. |
| Gate | none |
| Cases | TC-PHI-096, TC-PHI-097, TC-PHI-098, TC-PHI-099 |

### TS-PHI-28 Agent Class, ontology class, and the two presets

| Field | Value |
| --- | --- |
| ID, Title | TS-PHI-28 Agent Class, ontology class, and the two presets |
| Objective | Show that an Agent Class is a named preset of model, effort, and maximum turns, that an ontology class groups tools for class-level rules, and that an `init` preset creates files while a class preset sets run values. |
| Feature set and components | PHI; CLS, CTL, ontology frontend, init |
| Trace | GLO 4.5.18, 4.6.9, 4.2.15, Section 5 rows "class" and "preset"; FR-CLS-01, FR-CLS-02, FR-YML-15, FR-CTL-01, IF-CLI-13, IF-CLI-31, PLG-4001 |
| Test conditions | TCOND-PHI-100: `init --preset starter` writes files and `init --preset deep` is an error because `deep` is a class preset. TCOND-PHI-101: `class: fast` resolves to the values of a class preset, a tool class name is not a class of the project, and `change-class` without approval leaves the model unchanged. TCOND-PHI-102: an ontology class groups tools and does not set an Agent Class. |
| Coverage items | Classes `fast`, `standard`, `deep`; exit codes; written file count. |
| Technique | Equivalence partitioning (init preset, class preset, ontology class); decision table testing (approval present or absent). |
| Quality characteristic | Functional suitability |
| Level and mode | System; `LC/CC` |
| Priority | P2 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fixture with `classes: {fast, standard, deep}` as in the class-presets scenario; a running session; the ontology example `ex:shell-ask`. |
| Scenario flow | Compile; read the effective configuration; send `change-class`; run `init` with each name. |
| Pass criteria | Each name is accepted only in its own role and rejected in the other. |
| Gate | none |
| Cases | TC-PHI-100, TC-PHI-101, TC-PHI-102 |

### TS-PHI-29 Invariant, grounding, and acceptance criterion

| Field | Value |
| --- | --- |
| ID, Title | TS-PHI-29 Invariant, grounding, and acceptance criterion |
| Objective | Show that an ontology invariant (a compile-time SHACL constraint) differs from an execution invariant, that rule grounding differs from evidence grounding, and that an acceptance criterion of a component (`AC-<CODE>-<n>`) differs from acceptance of a result. |
| Feature set and components | PHI; ontology frontend, LIV, OCK, DLG, SRS document set |
| Trace | GLO 4.6.10, 4.8.5, 4.6.11, 4.8.9, 4.7.1, 4.1.12, Section 5 rows "invariant", "grounding", "acceptance criterion vs acceptance"; FR-ONT-11, FR-ONT-07, FR-LIV-02, FR-OCK-03, FR-OCK-01, IF-MCP-10, PLG-3203, ADR-076, ADR-083 |
| Test conditions | TCOND-PHI-103: an ontology invariant violation is a compile error that names the invariant. TCOND-PHI-104: an execution invariant (immutable Check command) is rejected at run time. TCOND-PHI-105: class-level rules are grounded into policy rules with a derivation. TCOND-PHI-106: a report-done without evidence fails the format check. TCOND-PHI-107: AC identifiers occur only in the `AC-<CODE>-<n>` form and the delegation field is `done_criteria`. |
| Coverage items | Code `PLG-3203`; reasons `immutable_field`, `relaxation_beyond_start`, `invalid_input`; grep patterns. |
| Technique | Equivalence partitioning; error guessing; requirements-based testing (grep criterion). |
| Quality characteristic | Functional suitability; maintainability |
| Level and mode | System; `LC/CC` |
| Priority | P2 |
| Environment | ENV-1, ENV-2 |
| Preconditions | The ontology example with `ex:no-secret-tools`; an invariant `ex:inv-no-web` forbidding `web on`; fixture `code-worker`; the SRS document set. |
| Scenario flow | Compile with a violating Blueprint; set a Live key of an immutable field; read the grounded Policy; submit incomplete and complete reports; grep the document set. |
| Pass criteria | Each pair of meanings gives different, named behavior or a passing grep criterion. |
| Gate | none |
| Cases | TC-PHI-103, TC-PHI-104, TC-PHI-105, TC-PHI-106, TC-PHI-107 |

### TS-PHI-30 Terminology in messages and error templates

| Field | Value |
| --- | --- |
| ID, Title | TS-PHI-30 Terminology in messages and error templates |
| Objective | Inspect that CLI messages, error templates, and denial texts use the Glossary terms in their defined sense and that avoided synonyms do not appear. |
| Feature set and components | PHI; CLI output, diagnostics table, hook messages, MCP error reasons |
| Trace | GLO 4.3.2, 4.2.5, 4.3.11, 4.3.13, 4.1.12, 4.1.13, Section 5; IF-CLI-04, IF-HOST-08, IF-MCP-05, PLG-7002, PLG-7003, PLG-9002, PLG-9009 |
| Test conditions | TCOND-PHI-108: human CLI output says "Snapshot sha256:" and keeps approval and acceptance apart. TCOND-PHI-109: error templates say "measured level", "required", "declared level" and not "actual level" or "real level". TCOND-PHI-110: no avoided synonym appears: "approval" for a result, "acceptance" for a request, "version" for a Live change. TCOND-PHI-111: denial messages carry the code and the reason and no other verb for the decision. |
| Coverage items | The templates of PLG-7001 to PLG-7003, PLG-9001 to PLG-9021; the human output of `validate`, `plan`, `doctor`, `approve`, `task accept`; MCP error reasons. |
| Technique | Requirements-based testing (output and template checks with grep criteria); equivalence partitioning. |
| Quality characteristic | Usability; maintainability |
| Level and mode | System; `all` |
| Priority | P3 |
| Environment | ENV-1, ENV-2 |
| Preconditions | The built binary; the diagnostics table of the SRS annex; captured outputs of the cases of this area. |
| Scenario flow | Collect all message templates and captured outputs; apply the grep criteria. |
| Pass criteria | Zero hits for each avoided-synonym pattern; every hit for a defined term is in its defined sense. |
| Gate | none |
| Cases | TC-PHI-108, TC-PHI-109, TC-PHI-110, TC-PHI-111 |

### TS-PHI-31 Agent Domain paths are disjoint

| Field | Value |
| --- | --- |
| ID, Title | TS-PHI-31 Agent Domain paths are disjoint |
| Objective | Show that an Agent Domain is a boundary that a working directory matches at most once: Domains with equal or nested paths are a build error. |
| Feature set and components | PHI; DOM, CHK, hook |
| Trace | GLO 4.5.1, Section 5 row "Domain"; FR-DOM-01, CHK-6011, DR-DOM-09, DR-DOM-06, RS-PROJECT-03, PLG-6011, ADR-050 |
| Test conditions | TCOND-PHI-112: equal, nested and root paths of two Domains fail with `PLG-6011`; disjoint paths pass and resolve one Domain. |
| Coverage items | four path pairs; exit codes 0 and 3; one resolved Domain |
| Technique | Equivalence partitioning |
| Quality characteristic | Functional suitability; security |
| Level and mode | System; `all` |
| Priority | P2 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fixture `monorepo-2-domains` and `fake-claude` |
| Scenario flow | Validate four path pairs; decide a call from a working directory inside one Domain |
| Pass criteria | Only disjoint paths validate; the call is decided in exactly one Domain |
| Gate | none |
| Cases | TC-PHI-112 |

## Coverage summary

### Belief to scenarios

| Belief | Scenarios |
| --- | --- |
| B1 Authority lives outside the model | TS-PHI-01, TS-PHI-06, TS-PHI-17, TS-PHI-23 |
| B2 Data is evidence, never command | TS-PHI-02, TS-PHI-10, TS-PHI-17 |
| B3 Declare, do not script | TS-PHI-03, TS-PHI-17 |
| B4 Declared, enforced, and measured are three different things | TS-PHI-04, TS-PHI-17 |
| B5 Safety comes first; the default is no | TS-PHI-05, TS-PHI-06, TS-PHI-17 |
| B6 Determinism where it matters, freedom where it helps | TS-PHI-07 |
| B7 State lives outside the conversation | TS-PHI-08 |
| B8 Record before act; everything can be reconstructed | TS-PHI-09, TS-PHI-10, TS-PHI-17 |
| B9 Done means evidence, not assertion | TS-PHI-11, TS-PHI-17, TS-PHI-18 |
| B10 One accountable Main Agent; roles are not instances | TS-PHI-12, TS-PHI-13, TS-PHI-17, TS-PHI-18 |
| B11 Unknown is a state, not an absence | TS-PHI-14, TS-PHI-17 |
| B12 Complexity must pay for itself | TS-PHI-15 |
| B13 One core, many surfaces; one meaning, many notations | TS-PHI-16, TS-PHI-17 |

### Glossary Section 5 row to scenarios

| Glossary Section 5 row | Scenarios |
| --- | --- |
| configuration | TS-PHI-19, TS-PHI-30 |
| setting vs configuration | TS-PHI-19 |
| Domain (Agent Domain and DNS domain) | TS-PHI-24, TS-PHI-31 |
| Domain (Agent Domain and `rdfs:domain`) | TS-PHI-24 |
| class | TS-PHI-28 |
| policy | TS-PHI-25 |
| rule | TS-PHI-25 |
| kind | TS-PHI-26 |
| project | TS-PHI-26 |
| frontend | TS-PHI-27 |
| host | TS-PHI-27 |
| decision vs judgment | TS-PHI-23 |
| acceptance vs approval | TS-PHI-18 |
| revision vs version | TS-PHI-22 |
| invariant | TS-PHI-29 |
| grounding | TS-PHI-29 |
| acceptance criterion vs acceptance | TS-PHI-29 |
| preset | TS-PHI-28 |
| snapshot | TS-PHI-20 |
| declared vs measured | TS-PHI-21, TS-PHI-04 |
| (terminology in messages) all rows | TS-PHI-30 |
