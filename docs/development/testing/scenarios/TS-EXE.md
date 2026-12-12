# Test Scenarios: EXE, Request and Execution

| Item | Value |
| --- | --- |
| Document part | `TS-EXE` (area EXE of `Test-Scenarios.md`) |
| Cases | `cases/TC-EXE.md` (TC-EXE-001 to TC-EXE-109) |
| Feature set | Session lifecycle, Blueprint, Boot Brief, Class, Instance, Intent Router, Work Dispatcher, Result Cache, Agent Scaler, Output Check, delegation |
| Requirement families | `FR-SES`, `FR-BPT`, `FR-BRF`, `FR-CLS`, `FR-INS`, `FR-RTR`, `FR-DSC`, `FR-RCH`, `FR-SCL`, `FR-OCK`, `FR-DLG`; the matching `DR-` rows of BPT, BRF, CLS, INS, RTR, DSC, RCH, SCL, OCK; `RT-SES`, `RT-TRN`, `RT-DLG`, `RT-CMP`; ADR-024, ADR-035 |
| Annexes used | A2 (components BPT to OCK), B (Blueprint, Brief, Check, Routes, Operations, Cache fields; semantic checks; error catalog), C (task tools, `run`, `task`, `cache purge`, exit codes), E (session start, turn loop, ledger transitions, delegation, calculation rules), F (fixtures, fake hosts, fake clock, failpoints) |
| Standards | ISO/IEC/IEEE 29119-3 (test design specification outline), ISO/IEC/IEEE 29119-4 (technique names), ISO/IEC 25010 (quality characteristic names) |

## 1 Introduction

This part holds the 20 scenarios of the feature set EXE. The fields follow `Test-Scenarios.md` Section 5.2. The Trace row of each scenario is the union of the traces of its cases. Where two annexes give different default numbers (for example the lease length or the retry limit), the cases set the numbers explicitly, so no scenario depends on a default. Real-host runs are tagged with the gate of the unverified host fact they depend on.

## 2 Scenarios

### TS-EXE-01 Session start: success path, step order, and cleanup rule

| Field | Value |
| --- | --- |
| ID | TS-EXE-01 |
| Title | Session start: success path, step order, and cleanup rule |
| Objective | Shows that a session start runs steps 1 to 12 once each in order, that steps 13 to 15 check, shield, store, and set the task state, and that the Workcell is kept until the task is terminal. |
| Feature set and components | EXE: INS (Runner), OCK, BPT, BRF; core services Ledger, Trail, Artifact Store |
| Trace | FR-SES-01, DR-INS-01, RT-SES-01, RT-LDG-05, RT-LDG-06, IF-CLI-28, ADR-035, RT-SES-16, RT-LDG-10, FR-OCK-01, B9, ADR-024, RT-SES-18, FR-DLG-03, IF-CLI-34, RT-LDG-11, RT-LDG-13, RT-SES-17, PLG-9063, PLG-8402 |
| Test conditions | TCOND-EXE-01: Steps 1 to 12 run in ascending order and each only after the previous one succeeded<br>TCOND-EXE-02: Output Check runs before Output Shield, and a Shield violation counts as a failed check<br>TCOND-EXE-03: The Workcell is kept in `checking` and `waiting` and removed after the diff is stored in a terminal state<br>TCOND-EXE-04: A storage failure at step 15 keeps the Workcell and reports `cleanup_failed` |
| Coverage items | 15 start steps (steps 1-12 order, steps 13-15)<br>Task states queued, claimed, running, checking, waiting, done<br>Decision table: shield violation x retries left (2 columns)<br>Error codes PLG-9063, PLG-8402 |
| Technique | Scenario testing; state transition testing; decision table testing; error guessing |
| Quality characteristic | Functional suitability; reliability |
| Level and mode | Integration and system; all (LC/CC, LC/CX, HL/CC, HL/CX) |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Project fixture CF-1 compiled; fake-claude with scripted sessions; fake clock; Ledger and Trail empty. |
| Scenario flow | Start a session and observe steps 1 to 12; let the fake host report done; observe Output Check, Output Shield, and artifact storage; observe the Workcell while `checking` and `waiting`; accept the task and observe cleanup; inject storage faults at step 15. |
| Pass criteria | Every expected result of the cases holds; the call log shows the steps in order; no Workcell is removed before the task is terminal and the diff is stored; no P1 case fails. |
| Gate | none |
| Cases | TC-EXE-001 to TC-EXE-005 |

### TS-EXE-02 Session start: failures before the claim (steps 1 to 4)

| Field | Value |
| --- | --- |
| ID | TS-EXE-02 |
| Title | Session start: failures before the claim (steps 1 to 4) |
| Objective | Shows that a failure in steps 1 to 4 creates no task (steps 1 to 3) or leaves the task queued (step 4), with the right error code and no cleanup needed. |
| Feature set and components | EXE: INS, BPT, BRF; core services Rule Builder (snapshot), Fingerprint, Ledger |
| Trace | RT-SES-02, FR-SES-01, PLG-9002, B5, DR-BPT-08, PLG-4004, PLG-4001, PLG-9003, ADR-035, DR-BRF-06, FR-BRF-02, PLG-8401, RT-SES-03, PLG-7001, B4, RT-SES-04, DR-BPT-09, PLG-7002, RT-SES-05, PLG-9064, RT-SES-06, PLG-9060, PLG-9009 |
| Test conditions | TCOND-EXE-05: Snapshot digest, Domain, Blueprint, Blueprint Domain list, and base_commit are checked at step 1 and create no task on failure<br>TCOND-EXE-06: A missing control mechanism fails step 2 with PLG-7001<br>TCOND-EXE-07: A measured level below the effective required level refuses the start; an equal level passes<br>TCOND-EXE-08: The task row is created once at the end of step 3<br>TCOND-EXE-09: A Fingerprint failure leaves the task queued |
| Coverage items | Error codes PLG-9002, PLG-4004, PLG-4001, PLG-9003, PLG-8401, PLG-7001, PLG-7002, PLG-9064, PLG-9060<br>Boundary: measured level L1 and L2 against required L2<br>Partitions of base_commit: git HEAD, non-git HEAD, none |
| Technique | Error guessing; equivalence partitioning; boundary value analysis |
| Quality characteristic | Reliability; security |
| Level and mode | Integration; LC/CC, LC/CX (plugness run) |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | CF-1, CF-2; a corruptible copy of the snapshot; Blueprint variants (`docs-writer`, `strict`, `strict2`); fake host with settable probe result. |
| Scenario flow | Start sessions with one deliberate defect each; read the exit code, the error code, the `tasks` table, and the Workcell root. |
| Pass criteria | Each defect gives the stated code and exit code, `tasks` has no new row for failures in steps 1 to 3, and the task stays `queued` for step 4. |
| Gate | none |
| Cases | TC-EXE-006 to TC-EXE-012 |

### TS-EXE-03 Session start: failures in steps 5 to 12 and reverse-order cleanup

| Field | Value |
| --- | --- |
| ID | TS-EXE-03 |
| Title | Session start: failures in steps 5 to 12 and reverse-order cleanup |
| Objective | Shows the failure behavior of steps 5 to 12: claim loss, setup failures, host start failures, tool mismatch, and lease loss, with the task state, reason, and cleanup in reverse order. |
| Feature set and components | EXE: INS, DSC, BRF; core services Workcell, Egress Proxy, gateway, Credential Broker, host driver, Ledger |
| Trace | FR-SES-01, RT-SES-07, PLG-9061, GLO 4.4.15, FR-SES-02, RT-SES-08, RT-LDG-23, PLG-8401, RT-SES-09, DR-BRF-02, PLG-8407, RT-SES-10, PLG-8405, RT-SES-11, PLG-8404, RT-SES-12, RT-SES-13, DR-INS-01, PLG-8403, B4, RT-SES-14, RT-LDG-06, RT-LDG-29, PLG-9062 |
| Test conditions | TCOND-EXE-10: The claim succeeds for exactly one runner and the loser gets PLG-9061<br>TCOND-EXE-11: Failures in steps 6 to 8 give `failed(setup_failed)` and release resources in reverse order<br>TCOND-EXE-12: Failures in steps 9 to 11 give `failed(host_start_failed)` or `failed(tool_mismatch)` and stop the host process<br>TCOND-EXE-13: Step 12 requires an unexpired lease |
| Coverage items | Reasons setup_failed, host_start_failed, tool_mismatch<br>Error codes PLG-9061, PLG-8401, PLG-8407, PLG-8405, PLG-8404, PLG-8403, PLG-9062<br>Boundaries: tool list at 9 s and none at 10 s; lease expiry at T0+119999 and T0+120001<br>Tool list partitions: equal, reordered, extra, missing, case |
| Technique | Fault injection (error guessing); boundary value analysis; equivalence partitioning; state transition testing |
| Quality characteristic | Reliability |
| Level and mode | Integration; LC/CC (steps use the Runner) |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | CF-1, CF-2, CF-4; failpoints `FP-SES-STEP-6`, `FP-SES-STEP-7`; Blueprint `fetcher` with Egress `docs-only`; fake host variants for start failure, tool list timing, and tool list content. |
| Scenario flow | Inject one failure per step 5 to 12; read the task state and reason, the Trail, the service stop log, the process list, and the directories. |
| Pass criteria | For every step the task ends in the stated state with the stated reason, resources are released in reverse order of creation, no host process remains, and the stated error code is reported. |
| Gate | none |
| Cases | TC-EXE-013 to TC-EXE-020 |

### TS-EXE-04 Headless attach by the first hook call

| Field | Value |
| --- | --- |
| ID | TS-EXE-04 |
| Title | Headless attach by the first hook call |
| Objective | Shows that the first hook call of a user-started session attaches it with origin host, skips the steps the host did, denies every call when the level is too low, and is idempotent under a race. |
| Feature set and components | EXE: INS, BPT; HST hook entry; core services Ledger, Fingerprint |
| Trace | FR-SES-04, RT-SES-20, RT-SES-21, DR-INS-01, GLO 4.4.10, DR-BPT-09, PLG-9008, B4, B5, RT-SES-23, PLG-9002, PLG-9021, RT-SES-22, VT-ENV-04, DR-BPT-08, RT-SES-13, PLG-9009, PLG-9016 |
| Test conditions | TCOND-EXE-14: The first call creates a running host-origin task and an attempt in one transaction, with `workcell: none`<br>TCOND-EXE-15: A measured level below the required level denies every call<br>TCOND-EXE-16: A failed attach denies the call<br>TCOND-EXE-17: Eight parallel first calls create one task and one attempt<br>TCOND-EXE-18: A Domain mismatch and a tool outside the Tool Port are denied in headless mode |
| Coverage items | Reasons enforcement_below_required, snapshot_invalid, domain_undetermined, domain_mismatch, not_in_port<br>Error codes PLG-9008, PLG-9002, PLG-9021, PLG-9009, PLG-9016<br>Race with N = 8 |
| Technique | Scenario testing; decision table testing; random testing (race); error guessing |
| Quality characteristic | Security; reliability |
| Level and mode | Integration; HL/CC (and HL/CX where the launcher attaches) |
| Priority | P1 |
| Environment | ENV-1, ENV-2; ENV-3 for the nightly real-host run |
| Preconditions | CF-1; fake-claude in role `hook-caller` with payload map; probe fixture with settable level; corruptible snapshot. |
| Scenario flow | Send a first hook call; read the task, attempt, and Fingerprint; repeat with a low level, a corrupt snapshot, no default Domain, 8 parallel calls, a wrong Domain, and a tool outside the port. |
| Pass criteria | Each call gets the stated decision and reason; exactly one task and one attempt exist per host session; no Workcell is created. |
| Gate | none for the fake-host cases; the same cases run in ENV-3 carry GATE G0-01 and GATE G0-02 |
| Cases | TC-EXE-021 to TC-EXE-025 |

### TS-EXE-05 Blueprint merge, hash identity, validation, and session record

| Field | Value |
| --- | --- |
| ID | TS-EXE-05 |
| Title | Blueprint merge, hash identity, validation, and session record |
| Objective | Shows that the merged Blueprint follows the five-layer order, that its hash is a stable identity across frontends and operating systems, that validation is done by Plugness, and that the session record cannot change after step 12. |
| Feature set and components | EXE: BPT; core services Rule Builder, Fingerprint, Trail |
| Trace | FR-BPT-01, FR-BPT-02, DR-BPT-01, FR-SES-01, B3, DR-BPT-02, IR-39, RS-BLUEPRINT-40, B6, B10, B13, DR-BPT-07, DR-CLS-05, PLG-4001, DR-BPT-12, B8, FR-BPT-04, DR-BPT-05, DR-BPT-06, CHK-6002, PLG-6002, DR-BPT-09, CHK-6008, PLG-6008, DR-CLS-01, FR-SES-03, DR-BPT-10, RT-SES-19, PLG-9023, B7, RS-LIVE-09, ADR-083, PLG-9067, PLG-3104, PLG-3105, PLG-7011 |
| Test conditions | TCOND-EXE-19: The highest of five layers wins and user-global values never enter<br>TCOND-EXE-20: The hash is equal for equal meaning and different after one changed byte<br>TCOND-EXE-21: The hash covers referenced resources and the Class, not unreferenced ones<br>TCOND-EXE-22: The hash is stored in the session record, the Trail, and the Fingerprint, and a tampered record blocks the resume<br>TCOND-EXE-23: Validation rejects unknown keys, missing fields, and wildcard tools; defaults are applied; host options are pure<br>TCOND-EXE-24: The effective required level is the higher of Project and Blueprint<br>TCOND-EXE-25: Start values cannot change after step 12 |
| Coverage items | Five merge layers plus the user-global exclusion<br>Hash scope partitions (changed Policy, unreferenced Watch, Class model, missing reference)<br>Error codes PLG-6002, PLG-6008, PLG-3xxx, PLG-4001, PLG-9023<br>Boundary: requires L1 below L2 (error), L3 above L2 (valid) |
| Technique | Combinatorial testing; metamorphic testing; equivalence partitioning; boundary value analysis; error guessing |
| Quality characteristic | Functional suitability; portability; security |
| Level and mode | Unit and integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 (hash equality across both) |
| Preconditions | CF-1; the same Blueprint as YAML and ontology sources; fake user-global settings file; Project `requires` values. |
| Scenario flow | Compile with layered values; compare hashes across variants; change single resources; start and resume a session; validate faulty Blueprints; try to change start values. |
| Pass criteria | Resolved values and hashes are as stated; no user-global value appears; start values are unchanged after rejected updates. |
| Gate | none |
| Cases | TC-EXE-026 to TC-EXE-032 |

### TS-EXE-06 Host settings isolation and generated host files

| Field | Value |
| --- | --- |
| ID | TS-EXE-06 |
| Title | Host settings isolation and generated host files |
| Objective | Shows that user-local and user-global host settings do not take effect in a session, for each closure plan, and that the Codex files are generated from the Blueprint. |
| Feature set and components | EXE: BPT; HST driver; launcher; core generator |
| Trace | FR-BPT-03, DR-BPT-03, FR-SES-01, B1, B4, B5, FR-BPT-04, DR-BPT-04, DR-BPT-11, PLG-7002, PLG-9008 |
| Test conditions | TCOND-EXE-26: Claude with an explicit load scope ignores a user-local allow-all rule (plan A)<br>TCOND-EXE-27: Claude without the option starts with a clean settings directory (plan C)<br>TCOND-EXE-28: A leaking host stops the start or denies every call<br>TCOND-EXE-29: Codex files are byte-stable, the managed block is static, instructions are injected at start |
| Coverage items | Closure plans A and C of the Claude settings gate<br>Codex dedicated config directory with a canary<br>Managed block bounds: 40 lines, 4096 bytes |
| Technique | Requirements-based testing; error guessing; metamorphic testing |
| Quality characteristic | Security; portability |
| Level and mode | Integration; LC/CC, HL/CC, LC/CX, HL/CX |
| Priority | P1 |
| Environment | ENV-1, ENV-2; ENV-3 and ENV-4 nightly |
| Preconditions | CF-1, CF-3; fake HOME with canary settings; fake manifests with and without a load-scope option; fake-codex. |
| Scenario flow | Start sessions with canary user settings under each plan; call a shell command outside the Policy; run the leaking variant; generate Codex files twice and compare. |
| Pass criteria | The canary rule never takes effect, the deny is recorded without a user-local rule source, the leaking variant is refused or denied, and the Codex files satisfy the stated bounds. |
| Gate | GATE G0-03 (cases 033 to 035: plan A and plan C tested separately); GATE G0-05 and GATE G0-06 (case 036) |
| Cases | TC-EXE-033 to TC-EXE-036 |

### TS-EXE-07 Boot Brief: rendering, validation, immutability, and steering

| Field | Value |
| --- | --- |
| ID | TS-EXE-07 |
| Title | Boot Brief: rendering, validation, immutability, and steering |
| Objective | Shows that the Brief is rendered from a code-free template, validated, stored with its hash, immutable after step 12, and that steering is a separate block. |
| Feature set and components | EXE: BRF; core services Session Volume, Fingerprint, Working Context |
| Trace | FR-BRF-01, FR-BRF-03, DR-BRF-01, DR-BRF-03, ADR-035, IR-56, B6, B7, FR-BRF-02, DR-BRF-02, RS-BRIEF-09, PLG-3105, DR-BRF-06, DR-BRF-05, CHK-6017, PLG-6017, RS-BRIEF-10, B2, DR-BRF-07, PLG-8407, DR-BRF-04, DR-BRF-09, RT-SES-19, RT-TRN-14, PLG-9023, B8, PLG-3107 |
| Test conditions | TCOND-EXE-30: The rendering is byte-stable and stored read-only with its SHA-256<br>TCOND-EXE-31: The four required fields cannot be removed and each is validated<br>TCOND-EXE-32: task_id and base_commit follow their format with boundaries<br>TCOND-EXE-33: The template grammar rejects code, unknown constructs, and depth above 8<br>TCOND-EXE-34: The size limit holds at 8192 bytes<br>TCOND-EXE-35: Steering does not change the Brief; tampering blocks the resume |
| Coverage items | Required fields x absent/empty (7 variants)<br>Boundaries: task_id 64/65 characters; nesting depth 8/9; size 8192/8193<br>Error codes PLG-3105, PLG-6017, PLG-8407, PLG-9023 |
| Technique | Boundary value analysis; syntax testing; requirements-based testing; error guessing |
| Quality characteristic | Functional suitability; security; reliability |
| Level and mode | Unit and integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | `SC-brief-template`; CF-1, CF-2; fake host that records inputs. |
| Scenario flow | Render and store a Brief; vary required fields, formats, templates, and size; steer a running session; tamper with the stored Brief and resume. |
| Pass criteria | Valid inputs render to the golden text; every invalid input fails with the stated message and writes no `brief.md`; the stored Brief and its hash never change. |
| Gate | none |
| Cases | TC-EXE-037 to TC-EXE-043 |

### TS-EXE-08 Agent Class presets and maximum turns

| Field | Value |
| --- | --- |
| ID | TS-EXE-08 |
| Title | Agent Class presets and maximum turns |
| Objective | Shows that a Class has three members, that Plugness counts turns itself and stops at the maximum, that gates are ordered, and that maximum turns and model changes follow their change grades. |
| Feature set and components | EXE: CLS, INS (Turn loop); core services Live Config, Human Attach |
| Trace | FR-CLS-01, DR-CLS-01, DR-CLS-02, RT-TRN-01, RT-TRN-07, RT-LDG-17, RT-TRN-02, RT-TRN-16, RT-SES-15, B6, RT-TRN-03, RT-TRN-04, RT-TRN-05, RT-TRN-10, RT-TRN-12, RT-TRN-15, B5, FR-CLS-02, DR-CLS-04, RT-TRN-08, B1, DR-CLS-03, DR-CLS-05, RT-TRN-11, RT-TRN-13, PLG-9046, GLO 4.1.13, DR-CLS-06, ADR-076, ADR-078, ADR-083, PLG-3105, PLG-3107, PLG-4001, PLG-5101, PLG-7011 |
| Test conditions | TCOND-EXE-36: A Class has exactly model, effort, max_turns and invalid values are rejected<br>TCOND-EXE-37: The Nth turn runs and the N+1th is stopped<br>TCOND-EXE-38: Gates are evaluated in a fixed order<br>TCOND-EXE-39: Maximum turns can only be lowered<br>TCOND-EXE-40: Model and effort changes need an approval; a host without option change gets a new thread |
| Coverage items | Boundaries: max_turns 0, 1, 100, 101; turns_started N-1 and N; Live 12, 10, 8, 2 against start 10<br>Gate vectors V1 to V8<br>State transitions: pending, approved, timed out<br>Error codes PLG-5101, PLG-4001, PLG-9046 |
| Technique | Boundary value analysis; decision table testing; state transition testing; scenario testing |
| Quality characteristic | Functional suitability; reliability |
| Level and mode | Unit and integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | `SC-class-presets`; fake host that counts inputs; fake clock; approval queue. |
| Scenario flow | Validate classes; run `plan_turn` vectors; run a loop with a 12-turn script; change Live values; request a class change and approve or let it expire. |
| Pass criteria | The host receives exactly 10 inputs for `max_turns` 10; gates give the stated reason and transition; a raise is rejected; a change without approval does not apply. |
| Gate | GATE G0-03 and GATE G0-05 (cases 049, 050) |
| Cases | TC-EXE-044 to TC-EXE-050 |

### TS-EXE-09 Agent Instance: boundary guarantee, run state, host exit, exit codes

| Field | Value |
| --- | --- |
| ID | TS-EXE-09 |
| Title | Agent Instance: boundary guarantee, run state, host exit, exit codes |
| Objective | Shows that the Instance guarantees the same boundary (not the same result), that run state changes only through Agent Control, that a host exit is detected, and that exit codes follow the failure class. |
| Feature set and components | EXE: INS, OCK (null check); core services Agent Control, Ledger |
| Trace | FR-INS-01, DR-INS-02, B6, B4, FR-INS-02, DR-INS-03, RT-LDG-04, RT-TRN-05, RT-TRN-06, B1, DR-INS-04, RT-LDG-25, RT-LDG-31, RT-SES-15, B8, DR-INS-06, DR-INS-08, IF-CLI-28, DR-INS-05, IF-MCP-09, B9, B11, RT-SES-24, DR-INS-07, RT-LDG-23, ADR-074, PLG-9044 |
| Test conditions | TCOND-EXE-41: Fingerprint, Fence, Policy reference, and Check are fixed before the first Turn<br>TCOND-EXE-42: Two runs differ in result but not in boundary<br>TCOND-EXE-43: Run state changes only through Control commands<br>TCOND-EXE-44: A host exit sets the outcome lost, aborted, or submitted once<br>TCOND-EXE-45: The attempts row has the stated columns<br>TCOND-EXE-46: Exit codes follow the mapping<br>TCOND-EXE-47: A missing check binds the null check; resume uses the stored host session ID |
| Coverage items | Outcomes lost, aborted, submitted<br>Exit codes 0, 3, 4, 5, 6, 7<br>Resume partitions: ID stored, ID missing |
| Technique | Metamorphic testing; equivalence partitioning; error guessing; requirements-based testing |
| Quality characteristic | Functional suitability; reliability; usability |
| Level and mode | Integration and system; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | CF-1, CF-2, CF-5; two fake model scripts; host process killable by the harness. |
| Scenario flow | Run twice with different seeds; try other paths to change run state; kill the host in each way; start with a failing attempts insert; run each exit class; run without a check; resume. |
| Pass criteria | Boundaries hold in both runs while results differ; forbidden state changes are rejected; outcomes and exit codes are as stated. |
| Gate | none |
| Cases | TC-EXE-051 to TC-EXE-057 |

### TS-EXE-10 Intent Router: priorities, enum-only classification, review queue

| Field | Value |
| --- | --- |
| ID | TS-EXE-10 |
| Title | Intent Router: priorities, enum-only classification, review queue |
| Objective | Shows the three routing priorities, that classification output is limited to an enum, that out-of-enum output goes to a human-review queue, and that every result is recorded. |
| Feature set and components | EXE: RTR; core services Human Attach (queue), Trail |
| Trace | FR-RTR-01, DR-RTR-01, RS-ROUTES-21, B6, DR-RTR-02, DR-RTR-03, B1, B2, B5, DR-RTR-04, B8, DR-RTR-05, DR-RTR-08, DR-RTR-06, DR-RTR-07, GLO 4.1.13, ADR-083, PLG-9005, PLG-9009 |
| Test conditions | TCOND-EXE-48: A mapped task_type decides first and skips the rest<br>TCOND-EXE-49: The first matching keyword rule decides<br>TCOND-EXE-50: Classifier output outside the enum, malformed, or timed out starts no task<br>TCOND-EXE-51: Every result is recorded with its basis; a Trail failure returns no Blueprint<br>TCOND-EXE-52: Priorities 1 and 2 are deterministic and rule changes apply to the next request<br>TCOND-EXE-53: An ineligible Blueprint is an error without fall-through<br>TCOND-EXE-54: The review queue is resolved by the operator or expires at 15 minutes |
| Coverage items | Priority partitions 1, 2, 3, none<br>Classifier outputs: valid, hostile, malformed, timeout, out-of-list<br>Boundary: review timeout at 14 m 59 s and 15 m 01 s |
| Technique | Decision table testing; equivalence partitioning; error guessing; random testing; boundary value analysis |
| Quality characteristic | Functional suitability; security |
| Level and mode | Integration; all (daemon or process) |
| Priority | P2 |
| Environment | ENV-1, ENV-2 |
| Preconditions | `SC-routes-intent`; classifier stub with outputs and a call counter; approval queue; fake clock. |
| Scenario flow | Route requests across the priorities; feed hostile classifier outputs; change the table; resolve or expire review entries. |
| Pass criteria | The chosen Blueprint and basis match the stated priority; no task starts for out-of-enum output; the Trail has the stated records. |
| Gate | none |
| Cases | TC-EXE-058 to TC-EXE-064 |

### TS-EXE-11 Work Dispatcher: atomic claim, lease, concurrency, policy

| Field | Value |
| --- | --- |
| ID | TS-EXE-11 |
| Title | Work Dispatcher: atomic claim, lease, concurrency, policy |
| Objective | Shows that a claim is atomic with exactly one winner, that the lease is fixed at claim time and expiry returns the task to queued, that the concurrency limit applies at the next claim, and that the Dispatcher never reads request content. |
| Feature set and components | EXE: DSC; core services Ledger (SQLite), Budget Guard, Trail |
| Trace | FR-DSC-01, DR-DSC-01, RT-CMP-01, RT-LDG-05, RT-SES-07, RT-LDG-03, GLO 4.4.15, FR-DSC-02, DR-DSC-02, RT-CMP-02, RT-LDG-36, DR-DSC-03, RT-LDG-07, RT-LDG-37, RT-CMP-11, DR-DSC-04, DR-DSC-06, RT-CMP-03, RT-CMP-05, RT-CMP-19, DR-DSC-07, DR-DSC-08, FR-DSC-03, DR-DSC-05, RT-CMP-04, RS-OPERATIONS-20, B5, CHK-6019, PLG-6019, CHK-6022, PLG-6022, RS-OPERATIONS-19, ADR-076, ADR-083, PLG-3107 |
| Test conditions | TCOND-EXE-55: Concurrent claimers give exactly one winner and a kill leaves the task queued<br>TCOND-EXE-56: A lease granted keeps its duration after a configuration change<br>TCOND-EXE-57: Expiry returns claimed tasks to queued and treats running tasks as lost<br>TCOND-EXE-58: The concurrency limit is read at each claim; budget and order rules hold<br>TCOND-EXE-59: Claim records and heartbeat failures behave as stated<br>TCOND-EXE-60: Automatic starts record the policy ID and no content field is read<br>TCOND-EXE-61: The lease is at least three times the heartbeat |
| Coverage items | Race with N = 20 on one task and N = 8 on 100 tasks<br>Boundaries: expiry at T0+119999 and T0+120001; lease 179 s and 180 s; limits 1, 2, 3 against 2 running<br>Error codes PLG-6019, PLG-6022, PLG-3xxx |
| Technique | Random testing (concurrency); boundary value analysis; metamorphic testing; fault injection; decision table testing |
| Quality characteristic | Reliability; security; functional suitability |
| Level and mode | Integration; all (daemon or process) |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | SQLite Ledger; CF-5; fake clock; access counter on request-content fields (test-support build). |
| Scenario flow | Race claimers; change the lease and heartbeat; advance the clock past expiry; vary the limit and budget; run policies; validate Operations variants. |
| Pass criteria | Exactly one claim wins each task; lease values follow the stored duration; claims are refused under the stated conditions; the content counter stays 0. |
| Gate | none |
| Cases | TC-EXE-065 to TC-EXE-071 |

### TS-EXE-12 Result Cache: key, read-only rule, hit, storage, TTL, purge, prompt order

| Field | Value |
| --- | --- |
| ID | TS-EXE-12 |
| Title | Result Cache: key, read-only rule, hit, storage, TTL, purge, prompt order |
| Objective | Shows that the cache key is a SHA-256 over four inputs with defined normalization, that only read-only tasks are cached, that a hit answers before the claim, and that TTL, purge, and the fixed prompt order work as stated. |
| Feature set and components | EXE: RCH; core services Artifact Store, Trail, CacheStore |
| Trace | FR-RCH-01, DR-RCH-01, DR-RCH-05, DR-RCH-06, RT-CMP-22, RS-CACHE-05, B6, DR-RCH-02, RT-CMP-23, CHK-6020, PLG-6020, RS-BLUEPRINT-39, B5, DR-RCH-07, RT-CMP-24, RS-CACHE-08, DR-RCH-08, B9, FR-RCH-02, DR-RCH-04, RT-CMP-25, IF-CLI-38, DR-RCH-03, RT-CMP-26, RS-PARAM-96, RS-CACHE-02, ADR-076, ADR-078, ADR-081, ADR-083 |
| Test conditions | TCOND-EXE-62: The key equals the reference over four values and ignores only the normalized differences<br>TCOND-EXE-63: Writers, shell tools, and unknown tool classes bypass the cache<br>TCOND-EXE-64: A hit creates no task and no session and writes cache_hit<br>TCOND-EXE-65: Only accepted results are stored and corrupt artifacts give a miss<br>TCOND-EXE-66: TTL expiry, TTL change, and purge work at the next lookup<br>TCOND-EXE-67: The tool list is sorted and the prompt prefix is stable |
| Coverage items | Key inputs: 4 values each changed once; equal-variant set<br>Tool classes: read, write, execute, unknown<br>Boundary: TTL 3600 s at 3599 s and 3601 s<br>Error code PLG-6020 |
| Technique | Metamorphic testing; equivalence partitioning; boundary value analysis; scenario testing |
| Quality characteristic | Performance efficiency; functional suitability |
| Level and mode | Unit and integration; all |
| Priority | P2 |
| Environment | ENV-1, ENV-2 |
| Preconditions | `SC-cache-readonly`; CF-3; reference key script; fake clock; fake host launch counter. |
| Scenario flow | Compute keys; run read-only and other Blueprints; repeat a request; store accepted and rejected results; move the clock; purge; compare prompts of two sessions. |
| Pass criteria | Keys equal the reference; hits start no session; stored entries follow the acceptance rule; expiry and purge behave at the next lookup. |
| Gate | none |
| Cases | TC-EXE-072 to TC-EXE-077 |

### TS-EXE-13 Agent Scaler: target, idle stop, termination request, retries

| Field | Value |
| --- | --- |
| ID | TS-EXE-13 |
| Title | Agent Scaler: target, idle stop, termination request, retries |
| Objective | Shows the target formula at its boundaries, the cycle actions, idle detection, the stop-as-request rule with late results, and the bounded retries with deterministic delays. |
| Feature set and components | EXE: SCL; core services Dispatcher, Agent Control, Ledger, Budget Guard |
| Trace | FR-SCL-01, DR-SCL-01, RT-CMP-06, RT-CMP-07, RS-OPERATIONS-18, PLG-3107, FR-SCL-02, DR-SCL-04, DR-SCL-06, DR-SCL-09, RT-CMP-08, RT-CMP-19, DR-SCL-02, DR-SCL-08, RT-CMP-09, DR-SCL-05, RT-CMP-10, RT-DLG-11, RT-LDG-26, GLO 4.4.20, DR-SCL-03, DR-SCL-07, DR-INS-07, RT-CMP-11, RT-CMP-12, RT-LDG-42, ADR-083 |
| Test conditions | TCOND-EXE-68: Target = min(max, ceil(queue/k)) with integer arithmetic<br>TCOND-EXE-69: A cycle signals claims or stops the longest-idle sessions through Agent Control<br>TCOND-EXE-70: Idle detection uses real events, a 10-minute window, and skips waiting states<br>TCOND-EXE-71: A stop is a request; the task is not cancelled or queued before confirmation; late results are not merged<br>TCOND-EXE-72: Retries are bounded and delays are exponential with deterministic jitter |
| Coverage items | Formula table of 10 rows plus invalid k and max<br>Boundaries: idle at 9 m 59 s and 10 m 01 s; retry 2 and 3 of limit 3; delay series n = 1 to 8<br>States cancelling(stalled), queued, failed(retries_exhausted)<br>Error code PLG-3107 |
| Technique | Boundary value analysis; decision table testing; state transition testing; metamorphic testing |
| Quality characteristic | Performance efficiency; reliability |
| Level and mode | Integration; all (daemon, fake clock) |
| Priority | P2 |
| Environment | ENV-1, ENV-2 |
| Preconditions | CF-5; fake clock; sessions with given last-event times; fake-codex interrupt variants. |
| Scenario flow | Compute targets; run cycles with different target and running counts; advance the clock for idle; stop with and without confirmation; lose hosts until the retry limit. |
| Pass criteria | Targets match the formula; stops pick the longest idle sessions; no task is cancelled or queued before confirmation; delays and states match the stated series. |
| Gate | none |
| Cases | TC-EXE-078 to TC-EXE-082 |

### TS-EXE-14 Output Check: verdict from schema and command, error handling, evidence

| Field | Value |
| --- | --- |
| ID | TS-EXE-14 |
| Title | Output Check: verdict from schema and command, error handling, evidence |
| Objective | Shows that the verdict is pass, fail, or error from the schema and the command exit code, that error is never a pass, and that the result is evidence linked to the artifact version. |
| Feature set and components | EXE: OCK; core services Ledger, Trail, Artifact Store, Human Attach |
| Trace | FR-OCK-01, DR-OCK-01, DR-OCK-06, RS-CHECK-01, RS-CHECK-14, PLG-3115, DR-OCK-02, RS-CHECK-02, RS-CHECK-07, B1, B9, DR-OCK-08, RT-LDG-39, RT-LDG-13, RS-CHECK-15, B11, FR-OCK-03, DR-OCK-05, RT-LDG-12, RT-LDG-38, RT-DLG-15, IF-MCP-10, RS-CHECK-16, GLO 4.1.12, DR-OCK-10, PLG-9005 |
| Test conditions | TCOND-EXE-73: The schema is evaluated first and names the failing pointer<br>TCOND-EXE-74: The exit code decides and the command comes from the snapshot<br>TCOND-EXE-75: A check that cannot reach a verdict is `error` and uses no retry<br>TCOND-EXE-76: The check record links to the artifact version and acceptance needs a pass on that version<br>TCOND-EXE-77: Command paths are validated and doctor reports a command in the writable tree |
| Coverage items | Verdict combinations (schema, command): (pass, pass), (pass, fail), (fail, not run), (pass, error)<br>Boundary: timeout 2 s with 1.9 s and 2.1 s<br>Acceptance causes check_not_passed, artifact_version_mismatch<br>Error code PLG-3115 |
| Technique | Equivalence partitioning; boundary value analysis; decision table testing; error guessing |
| Quality characteristic | Functional suitability; reliability; security |
| Level and mode | Integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | CF-1, CF-3; fixture programs `check-exit` and `check-sleep`; Trail write failpoint. |
| Scenario flow | Submit results against a schema; run commands with different exits and faults; link and accept on versions; validate command paths. |
| Pass criteria | Verdicts and records match the stated values; no error becomes a pass; a stale or mismatched version cannot be accepted. |
| Gate | none |
| Cases | TC-EXE-083 to TC-EXE-087 |

### TS-EXE-15 Output Check: retry limit, no-progress detection, tighten-only changes

| Field | Value |
| --- | --- |
| ID | TS-EXE-15 |
| Title | Output Check: retry limit, no-progress detection, tighten-only changes |
| Objective | Shows that a failing check returns the task to running until the retry limit, that no-progress detection stops the run at the stated counts including the read-only variant, and that limits can only be tightened. |
| Feature set and components | EXE: OCK, INS (Turn loop); core services Live Config, Agent Control |
| Trace | FR-OCK-01, DR-OCK-07, RT-TRN-17, RT-LDG-11, RT-LDG-13, RS-CHECK-11, B9, FR-OCK-02, DR-OCK-03, RT-TRN-09, RT-LDG-17, RS-CHECK-09, DR-OCK-09, RS-CHECK-10, FR-OCK-03, DR-OCK-04, PLG-9044, PLG-9045, B1, ADR-076, ADR-083 |
| Test conditions | TCOND-EXE-78: Retries n allow n repair rounds and the next fail ends the task<br>TCOND-EXE-79: The same call N times in a row stops the task, and not before<br>TCOND-EXE-80: The diff idle count stops the task; the read-only variant counts new call identities<br>TCOND-EXE-81: Retry limit and thresholds only tighten; completion condition is immutable |
| Coverage items | Boundaries: retries 2 (submissions 1 to 3) and 0; same_call run 2 and 3; idle_turns 3 and 4; read-only turn 5 and 6<br>Live values 3, 2, 1 against start 2<br>Error codes PLG-9044, PLG-9045 |
| Technique | Boundary value analysis; state transition testing; decision table testing |
| Quality characteristic | Functional suitability; reliability; security |
| Level and mode | Integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | CF-1, CF-3; fake host scripts with call sequences and diff hashes; Live Config. |
| Scenario flow | Report done repeatedly against a failing check; replay call and diff sequences; apply tightening and relaxing Live changes. |
| Pass criteria | Detection happens exactly at the stated count and at no other point; relaxations are rejected with the stated codes; effective values follow the minimum. |
| Gate | GATE G0-01 and GATE G0-05 (case 088: Claude `Stop` hook path and Codex next-turn path) |
| Cases | TC-EXE-088 to TC-EXE-091 |

### TS-EXE-16 Delegation lifecycle: delegate, collect, accept, request changes, contract versions

| Field | Value |
| --- | --- |
| ID | TS-EXE-16 |
| Title | Delegation lifecycle: delegate, collect, accept, request changes, contract versions |
| Objective | Shows the delegation operations for the Main Agent and the Sub-agent, the limits on delegation, the contract version and stale results, and the message rules. |
| Feature set and components | EXE: INS, RTR, BRF, OCK; core services Ledger, Hub, Trail; MCP tools |
| Trace | FR-DLG-01, RT-DLG-02, RT-DLG-19, DR-BRF-10, IF-MCP-07, IF-MCP-08, B10, RT-DLG-01, RT-DLG-03, RT-DLG-04, PLG-9019, PLG-9027, B1, RT-DLG-15, RT-DLG-16, RT-LDG-10, RT-LDG-12, IF-MCP-09, IF-MCP-10, IF-MCP-13, B9, GLO 4.1.12, GLO 4.4.11, FR-DLG-02, RT-DLG-06, RT-DLG-07, RT-DLG-08, RT-LDG-11, RT-LDG-29, IF-MCP-11, DR-BRF-08, RT-DLG-05, RT-DLG-09, RT-DLG-17, RT-DLG-18, PLG-9031 |
| Test conditions | TCOND-EXE-82: plugness_delegate creates a queued task and two records; an invalid Brief is rejected at intake<br>TCOND-EXE-83: Delegation tools exist only for a delegating Blueprint; a Sub-agent cannot delegate; no more than the delegator holds<br>TCOND-EXE-84: A report is not an acceptance; accept needs a pass on the same version<br>TCOND-EXE-85: request_changes increases the contract version and an older result is stale<br>TCOND-EXE-86: Amendments reach a running Sub-agent as a directive block; questions and bad hub messages follow the message rules |
| Coverage items | Operations delegate, status, collect, accept, request_changes, report_done<br>Boundary: budget 10.00 and 10.01 against 10.00 held<br>Contract versions 1, 2, 3 and stale flags<br>Error codes PLG-9019, PLG-9027, PLG-9031 |
| Technique | Scenario testing; decision table testing; boundary value analysis; state transition testing |
| Quality characteristic | Functional suitability; security |
| Level and mode | Integration and system; all (MCP, CLI, library) |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Main Agent `lead` and Sub-agent `coder` (`SC-delegate-and-links` shape); fake-claude with an MCP client (`VT-ENV-07`); Hub queue. |
| Scenario flow | Delegate a task; report and collect; accept with and without a pass; amend twice; deliver a stale result; send question and bad hub messages. |
| Pass criteria | Each operation returns the stated result or error; no stale attempt is accepted; the Trail has the stated records. |
| Gate | none |
| Cases | TC-EXE-092 to TC-EXE-096 |

### TS-EXE-17 Cancel, termination, late results, reconcile, and coordinator epoch

| Field | Value |
| --- | --- |
| ID | TS-EXE-17 |
| Title | Cancel, termination, late results, reconcile, and coordinator epoch |
| Objective | Shows that cancel is a request confirmed separately, that late results are marked, that cancel does not delete data, that an uncertain write is reconciled before any retry, and that a stale coordinator cannot change tasks. |
| Feature set and components | EXE: INS, SCL; core services Ledger, Connector gateway, Trail |
| Trace | FR-DLG-03, FR-DLG-01, RT-DLG-10, RT-LDG-18, RT-LDG-19, RT-LDG-20, RT-LDG-21, RT-LDG-22, IF-MCP-12, PLG-9058, GLO 4.4.20, GLO 4.4.13, RT-DLG-11, RT-DLG-13, RT-DLG-14, ADR-024, FR-DLG-04, RT-DLG-12, RT-LDG-14, RT-LDG-15, RT-LDG-16, RT-LDG-27, RT-LDG-28, B11, B8, FR-DLG-05, RT-DLG-20, RT-LDG-33, RT-LDG-34, RT-LDG-35, RT-LDG-29, PLG-9059, B10 |
| Test conditions | TCOND-EXE-87: Cancel moves to cancelling and cancelled follows termination; it is rejected in checking, reconcile, and terminal states<br>TCOND-EXE-88: A result after the cancel request is marked late and not merged; only the host and the Workcell are removed<br>TCOND-EXE-89: A lost write response gives reconcile and the external state is checked by key<br>TCOND-EXE-90: Mutating Main Agent operations are fenced by the epoch; the operator is not |
| Coverage items | All cancel transitions T14 to T18 and forbidden ones<br>Reconcile transitions T10, T11, T12, T23, T24<br>Epochs 1 and 2<br>Error codes PLG-9058, PLG-9059 |
| Technique | State transition testing; fault injection; boundary value analysis |
| Quality characteristic | Reliability; security |
| Level and mode | Integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Tasks in each state; fake host variants that ignore terminate or exit; connector `orders.create_order` with an external effect counter; two Main Agent starts. |
| Scenario flow | Cancel in each state; deliver late results; kill a host between request and response; start the Main Agent twice and call with the old epoch. |
| Pass criteria | Task states follow the stated transitions; no duplicate external effect; stale epoch calls change nothing; nothing is deleted by cancel. |
| Gate | none |
| Cases | TC-EXE-097 to TC-EXE-100 |

### TS-EXE-18 Dispatch and Scale defaults, concurrency slots, and the retry rule

| Field | Value |
| --- | --- |
| ID | TS-EXE-18 |
| Title | Dispatch and Scale defaults, concurrency slots, and the retry rule |
| Objective | Show the canonical defaults of the Operations parameters, the states that occupy a concurrency slot, the meaning of the retry limit as the maximum number of attempts, and the jitter bound. |
| Feature set and components | EXE: DSC, SCL; core services Dispatcher, Ledger |
| Trace | DR-DSC-02, DR-DSC-03, DR-DSC-04, DR-DSC-06, DR-DSC-08, DR-INS-07, DR-SCL-01, DR-SCL-02, DR-SCL-03, DR-SCL-04, DR-SCL-07, RT-CMP-02, RT-CMP-03, RT-CMP-06, RT-CMP-08, RT-CMP-09, RT-CMP-11, RT-CMP-12, RT-LDG-05, RT-LDG-07, RT-LDG-36, RT-LDG-37, RT-REC-03, RT-REC-04, RS-OPERATIONS-17, CHK-6019, ADR-062, ADR-063, ADR-064, B5, B6, PLG-3104 |
| Test conditions | TCOND-EXE-95: Defaults of dispatch and scale parameters; the old names are unknown keys; the sweep interval is not a field.<br>TCOND-EXE-96: Each of the six occupying states fills a slot, other states do not; a claim is refused at the limit.<br>TCOND-EXE-97: `retries.max` is the maximum number of attempts for the values 0, 1 and 3.<br>TCOND-EXE-98: The jitter bound follows `jitter_permille`. |
| Coverage items | Defaults lease 600 s, heartbeat 60 s, max_concurrent 4, scale.max 4, k 1, interval 30 s, idle_timeout 10 m, retries.max 3, backoff_base 5 s, backoff_cap 5 m, jitter_permille 100; states claimed, running, waiting, checking, reconcile, cancelling, queued, done; retries.max 0, 1, 3; jitter_permille 0, 100, 1000. |
| Technique | Boundary value analysis; equivalence partitioning; decision table testing |
| Quality characteristic | Functional suitability; reliability |
| Level and mode | Unit and integration; all (daemon, fake clock) |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | An Operations resource without the parameters under test; fake clock CF-4; SQLite Ledger. |
| Scenario flow | Read the effective values; fill slots state by state and try a claim; lose hosts until the limit; compute jitter. |
| Pass criteria | Defaults are exact; old names give PLG-3104; the slot rule and the retry rule hold at the boundaries. |
| Gate | none |
| Cases | TC-EXE-101 to TC-EXE-104 |

### TS-EXE-19 Approval timeout, grant lifetime, stop grace, and cache lifetime defaults

| Field | Value |
| --- | --- |
| ID | TS-EXE-19 |
| Title | Approval timeout, grant lifetime, stop grace, and cache lifetime defaults |
| Objective | Show that the Project and Cache defaults that EXE relies on are the single canonical values, and that the grant lifetime and the stop grace behave as the field tables say. |
| Feature set and components | EXE: INS, RCH; control and approval defaults |
| Trace | RS-PROJECT-53, RS-PROJECT-54, RS-CACHE-02, RT-DEC-18, DR-POL-14, DR-ATT-11, DR-CTL-03, DR-CTL-12, DR-RCH-04, RT-CMP-25, RT-DEC-02, RS-LIVE-02, RS-LIVE-09, PLG-9044, ADR-076, ADR-078, ADR-083, ADR-085, B1, B5 |
| Test conditions | TCOND-EXE-99: The defaults are `approvals.timeout` 15m, `approvals.grant_ttl` 10m, `control.stop_grace` 10s, `Cache.ttl` 1h, `Budget.waiting_timeout` 1h.<br>TCOND-EXE-100: A headless one-time grant lives `grant_ttl`; a retry after it is not matched.<br>TCOND-EXE-101: `grant_ttl` is changed by `live set`; `stop_grace` is not.<br>TCOND-EXE-102: A stop denies at once and the host is ended after `stop_grace`. |
| Coverage items | Five default values; retry at 9 m 59 s and 10 m 01 s; Live change of a free and of an immutable field; 9.9 s and 10.1 s after a stop. |
| Technique | Equivalence partitioning; boundary value analysis; state transition testing |
| Quality characteristic | Functional suitability; reliability |
| Level and mode | Integration; all |
| Priority | P2 |
| Environment | ENV-1, ENV-2 |
| Preconditions | CF-1 and CF-3; fake clock; fake host variants as named in the cases. |
| Scenario flow | Read the defaults; run the grant retries; change the two fields; stop a host that ignores the request. |
| Pass criteria | Defaults are exact; the grant expires at `grant_ttl`; the immutable field is refused with `immutable_field`; the host is ended at `stop_grace` and not before. |
| Gate | GATE G0-01 for TC-EXE-106 |
| Cases | TC-EXE-105 to TC-EXE-107 |

### TS-EXE-20 Static prompt sections and manifest values of a Class

| Field | Value |
| --- | --- |
| ID | TS-EXE-20 |
| Title | Static prompt sections and manifest values of a Class |
| Objective | Show that a volatile value in a static system prompt section is refused at `validate` with `PLG-6030`, and that a Class naming an effort that the host manifest does not list is refused at `plan` with `PLG-7011`. |
| Feature set and components | EXE: RCH, CLS, BPT |
| Trace | FR-RCH-02, DR-RCH-03, RT-CMP-26, FR-CLS-01, DR-CLS-01, PLG-6030, PLG-7011, B5, B6 |
| Test conditions | TCOND-EXE-103: A static section (`Blueprint.instructions`, managed-block text) with a time or session value is an error; the same value in the Brief is not.<br>TCOND-EXE-104: An effort that the manifest lists passes; one beyond the list fails at `plan` with exit 4. |
| Coverage items | Three partitions of the volatile value (static section A, static section B, per-session section) and the no-value partition; the last listed effort and one value beyond it. Error codes PLG-6030, PLG-7011 |
| Technique | Equivalence partitioning; boundary value analysis |
| Quality characteristic | Functional suitability; performance efficiency (shared prefix) |
| Level and mode | Integration; all |
| Priority | P2 |
| Environment | ENV-1 |
| Preconditions | CF-1; fake clock; fake-claude manifest with the efforts `low`, `medium`, `high`. |
| Scenario flow | Validate the four prompt variants and read the diagnostics; plan with a listed and an unlisted effort and read the exit code. |
| Pass criteria | `PLG-6030` appears only for a volatile value in a static section; `PLG-7011` appears only for the unlisted effort; exit codes are 3 and 4; no snapshot or host file is written on failure. |
| Gate | none |
| Cases | TC-EXE-108 to TC-EXE-109 |

## 3 Coverage summary

Requirement family to scenarios (generated from the case traces).

| Requirement family | Scenario IDs |
| --- | --- |
| Beliefs | TS-EXE-01, TS-EXE-02, TS-EXE-03, TS-EXE-04, TS-EXE-05, TS-EXE-06, TS-EXE-07, TS-EXE-08, TS-EXE-09, TS-EXE-10, TS-EXE-11, TS-EXE-12, TS-EXE-14, TS-EXE-15, TS-EXE-16, TS-EXE-17, TS-EXE-20 |
| DR-BPT | TS-EXE-02, TS-EXE-04, TS-EXE-05, TS-EXE-06 |
| DR-BRF | TS-EXE-02, TS-EXE-03, TS-EXE-07, TS-EXE-16 |
| DR-CLS | TS-EXE-05, TS-EXE-08, TS-EXE-20 |
| DR-DSC | TS-EXE-11, TS-EXE-18 |
| DR-INS | TS-EXE-01, TS-EXE-03, TS-EXE-04, TS-EXE-09, TS-EXE-13, TS-EXE-18 |
| DR-OCK | TS-EXE-14, TS-EXE-15 |
| DR-RCH | TS-EXE-12, TS-EXE-20 |
| DR-RTR | TS-EXE-10 |
| DR-SCL | TS-EXE-13, TS-EXE-18 |
| FR-BPT | TS-EXE-05, TS-EXE-06 |
| FR-BRF | TS-EXE-02, TS-EXE-07 |
| FR-CLS | TS-EXE-08, TS-EXE-20 |
| FR-DLG | TS-EXE-01, TS-EXE-16, TS-EXE-17 |
| FR-DSC | TS-EXE-11, TS-EXE-18 |
| FR-INS | TS-EXE-09 |
| FR-OCK | TS-EXE-01, TS-EXE-14, TS-EXE-15 |
| FR-RCH | TS-EXE-12, TS-EXE-20 |
| FR-RTR | TS-EXE-10 |
| FR-SCL | TS-EXE-13, TS-EXE-18 |
| FR-SES | TS-EXE-01, TS-EXE-02, TS-EXE-03, TS-EXE-04, TS-EXE-05, TS-EXE-06 |
| Glossary | TS-EXE-03, TS-EXE-04, TS-EXE-08, TS-EXE-10, TS-EXE-11, TS-EXE-13, TS-EXE-14, TS-EXE-16, TS-EXE-17 |
| IF-CLI | TS-EXE-01, TS-EXE-09, TS-EXE-12 |
| IF-MCP | TS-EXE-09, TS-EXE-14, TS-EXE-16, TS-EXE-17 |
| Other | TS-EXE-01, TS-EXE-02, TS-EXE-03, TS-EXE-04, TS-EXE-05, TS-EXE-07, TS-EXE-08, TS-EXE-11, TS-EXE-12, TS-EXE-13, TS-EXE-14, TS-EXE-15, TS-EXE-16, TS-EXE-17, TS-EXE-20 |
| RS-BLUEPRINT | TS-EXE-05, TS-EXE-12 |
| RS-BRIEF | TS-EXE-07 |
| RS-CACHE | TS-EXE-12, TS-EXE-19 |
| RS-CHECK | TS-EXE-14, TS-EXE-15 |
| RS-OPERATIONS | TS-EXE-11, TS-EXE-13, TS-EXE-18 |
| RS-ROUTES | TS-EXE-10 |
| RS-PROJECT | TS-EXE-19 |
| RS-LIVE, DR-LIV, PLG-9044, PLG-9045 | TS-EXE-05, TS-EXE-08, TS-EXE-11, TS-EXE-12, TS-EXE-15, TS-EXE-19 |
| RT-CMP | TS-EXE-11, TS-EXE-12, TS-EXE-13, TS-EXE-18 |
| RT-DLG | TS-EXE-13, TS-EXE-14, TS-EXE-16, TS-EXE-17 |
| RT-LDG | TS-EXE-01, TS-EXE-03, TS-EXE-08, TS-EXE-09, TS-EXE-11, TS-EXE-13, TS-EXE-18, TS-EXE-14, TS-EXE-15, TS-EXE-16, TS-EXE-17 |
| RT-SES | TS-EXE-01, TS-EXE-02, TS-EXE-03, TS-EXE-04, TS-EXE-05, TS-EXE-07, TS-EXE-08, TS-EXE-09, TS-EXE-11 |
| RT-TRN | TS-EXE-07, TS-EXE-08, TS-EXE-09, TS-EXE-15 |
