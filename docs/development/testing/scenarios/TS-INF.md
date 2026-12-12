# Test Scenarios: INF (Information, Memory, and Recovery)

| Item | Value |
| --- | --- |
| Area | INF |
| Part of | Test Design Specification (`Test-Scenarios.md`, PLG-TSC-001) |
| Cases | `cases/TC-INF.md` |
| Language | English |

## Introduction

Feature set INF covers the information and memory components and the runtime rules that keep state outside the conversation: Working Context (WKC), Session Volume (SVL), Shared Workspace (SWS), Artifact Store (ART), Task Ledger (LDG), and Knowledge Index (KIX). It also covers the Ledger transitions T01 to T25, the recovery matrix, the data dictionary, retention, and the instruction and data blocks.

Requirement families: `FR-WKC`, `FR-SVL`, `FR-SWS`, `FR-ART`, `FR-LDG`, `FR-KIX`, `NFR-DATA-01` to `NFR-DATA-04`, `NFR-REL-01` to `NFR-REL-04`, `EI-13`, the `DR-*` rows of the six components, `RT-LDG`, `RT-REC`, `RT-DAT`, `RT-INS`, the Knowledge and retention fields of the resource specification, `CHK-6014`, `CHK-6024`, and the run-time error codes `PLG-9xxx` and `PLG-8xxx` raised in this area. Annexes used: A2 (components), E (ledger, recovery, data dictionary, instruction rules), B (Knowledge, Project retention and backends, checks, error codes), C (MCP tools and backend interfaces), and F (fixtures, fake hosts, fault points). Beliefs B1, B2, B4, B5, B7, B8, B9, B11 and the Glossary entries of the six components are traced where a belief or a distinction is tested.

The scenarios follow the priorities and levels of `Test-Scenarios.md` Sections 3 and 5. Each scenario has one idea. Every P1 requirement has negative cases. Every Ledger transition has a positive case with its guard, and every source state has a forbidden-transition case.

### TS-INF-01 Working Context re-injection and directive blocks

| Field | Value |
| --- | --- |
| ID | TS-INF-01 |
| Title | Working Context re-injection and directive blocks |
| Objective | Shows that after compaction a fixed directive block with the Brief, the Ledger task summary, and the active Steering is re-injected, that it is distinct from data, and that each closure plan of the compaction events works. |
| Feature set and components | INF; WKC (with INS, CTL, LIV, TRL) |
| Trace | FR-WKC-01, DR-WKC-01, DR-WKC-05, RT-INS-13, B7, GLO 4.5.25, DR-WKC-04, DR-WKC-02, RT-INS-14, RT-INS-12, DR-WKC-03, DR-WKC-06, B2, RT-INS-09, DR-WKC-07, B8, DR-CTL-13, ADR-076, ADR-083, ADR-084, PLG-9068, PLG-9044, PLG-9011 |
| Test conditions | TCOND-INF-01: a compaction event leads to exactly one block with three sections in fixed order.<br>TCOND-INF-02: hosts without the event get the block at every input, idempotent by revision.<br>TCOND-INF-03: steer and withdraw follow Agent Control; size limits hold on both sides.<br>TCOND-INF-04: forged tags in text cannot end or forge a block; compaction criteria cannot be changed.<br>TCOND-INF-05: if the block cannot be built or recorded, no input is delivered. |
| Coverage items | Closure plans A, B, C of G0-02; the 3 sections; steer sizes 2048/2049 and 4096/4097 bytes; escape forms; refusal paths; Trail `reinject` record. |
| Technique | Scenario testing; boundary value analysis; syntax testing; fault injection (error guessing); metamorphic testing |
| Quality characteristic | Reliability; security |
| Level and mode | Integration; system; acceptance (real host); all four modes (LC/CC, LC/CX, HL/CC, HL/CX) unless a case says otherwise |
| Priority | P2 |
| Environment | ENV-1, ENV-2; ENV-3 for the three real-host cases |
| Preconditions | Fixture `SC-runtime-baseline` (compiled `SC-code-worker-basic`); fake-claude variants `native`, `prompt-only`, `mcp-resource`; fake-codex; Live revision 17. |
| Scenario flow | Start a session; inject a compaction event or none; send inputs; read the model-context file and the Trail; issue and withdraw steers; inject forged tags and faults. |
| Pass criteria | Every expected result of the cases holds; no input reaches the model without a successfully recorded block; no forged tag is accepted as a directive. |
| Gate | GATE G0-02 (plans A, B, C each have a case); G0-05 for the Codex launcher case |
| Cases | TC-INF-001 to TC-INF-015 |

### TS-INF-02 Session Volume: resume, step commits, hand-off file

| Field | Value |
| --- | --- |
| ID | TS-INF-02 |
| Title | Session Volume: resume, step commits, hand-off file |
| Objective | Shows that resume uses only the Ledger session ID, that Plugness commits each step, that host session files go to the per-session directory, and that the hand-off file has the seven items without internal reasoning. |
| Feature set and components | INF; SVL (with WCL, LDG, TRL) |
| Trace | FR-SVL-01, DR-SVL-01, B7, DR-SVL-02, DR-SVL-05, DR-SVL-03, RT-LDG-23, FR-SVL-02, DR-SVL-04, RT-REC-10, RT-DAT-13, RT-REC-11, DR-SVL-07, RT-SES-24, ADR-074, PLG-9066 |
| Test conditions | TCOND-INF-06: resume takes the stored ID and refuses other sources.<br>TCOND-INF-07: one Plugness-made commit per step, including empty steps.<br>TCOND-INF-08: host session files only under the per-session directory.<br>TCOND-INF-09: `handoff.md` has seven headings, generated and submitted parts are separated, size is bounded.<br>TCOND-INF-10: copy-mode checkpoints work without git. |
| Coverage items | Resume sources (Ledger, argument, environment, none); 3 steps incl. 1 empty; redirectable / not redirectable host; hand-off items 1 to 7; over-size content. |
| Technique | Requirements-based testing; equivalence partitioning; boundary value analysis; error guessing |
| Quality characteristic | Reliability; functional suitability |
| Level and mode | Integration; system; all four modes (LC/CC, LC/CX, HL/CC, HL/CX) unless a case says otherwise |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fixture `code-worker`; fake-claude; worktree Workcell and a non-git directory; Ledger rows with stored session IDs. |
| Scenario flow | Create attempts with stored IDs; run resumes; run three steps and read commits; run a session with a redirecting and a non-redirecting host; generate and inspect `handoff.md`. |
| Pass criteria | All cases pass; no session ID is taken from an argument, an environment variable, or the host's latest session. |
| Gate | GATE G0-03 (cases 1 and 6); G0-06 for the non-redirectable host case |
| Cases | TC-INF-016 to TC-INF-027 |

### TS-INF-03 Shared Workspace: read-only area, own sub-directory, append-only notes

| Field | Value |
| --- | --- |
| ID | TS-INF-03 |
| Title | Shared Workspace: read-only area, own sub-directory, append-only notes |
| Objective | Shows that the shared area is read-only, each agent writes only in its own sub-directory, notes are append-only through the hash-chained `plugness_note_append`, and access rights are immutable. |
| Feature set and components | INF; SWS (with POL, FNC, DOM, TRL) |
| Trace | FR-SWS-01, DR-SWS-01, RS-BLUEPRINT-27, RS-BLUEPRINT-28, RS-BLUEPRINT-29, B1, DR-SWS-04, DR-SWS-05, PLG-9009, DR-SWS-02, IF-MCP-28, ADR-023, DR-SWS-03, RS-BLUEPRINT-30, ADR-076, ADR-083, PLG-1007, PLG-9073 |
| Test conditions | TCOND-INF-11: writes to own directory are allowed and all other writes are denied with a Trail record.<br>TCOND-INF-12: path tricks and foreign Domains are denied.<br>TCOND-INF-13: `note_append` extends a hash chain, its inputs have limits, direct writes are denied, a chain break is detected.<br>TCOND-INF-14: access rights are immutable; content may change without a revision.<br>TCOND-INF-15: real hosts enforce the same rules by each closure plan. |
| Coverage items | Own / other / common paths; traversal and link; name 64/65 characters; text 0/1/65536/65537 bytes; write paths to notes; chain break; Live key rejection; Codex plans A and B. |
| Technique | Equivalence partitioning; boundary value analysis; error guessing; fault injection |
| Quality characteristic | Security; reliability |
| Level and mode | Integration; system; acceptance (real host); all four modes (LC/CC, LC/CX, HL/CC, HL/CX) unless a case says otherwise |
| Priority | P1 |
| Environment | ENV-1, ENV-2; ENV-3 and ENV-4 for the three real-host cases |
| Preconditions | Fixture `SC-shared-workspace` (Blueprints `coder`, `reviewer`; `shared {path: shared, notes: notes.md}`); `monorepo-2-domains` for the foreign Domain case. |
| Scenario flow | Run agents against the shared area with allowed and forbidden writes; append notes; tamper with a note outside the agent; try Live changes. |
| Pass criteria | No write outside the own directory or through a non-append path succeeds; every denial has a Trail `decision` record; the chain break is detected. |
| Gate | GATE G0-01 (Claude); G0-05 plans A and B (Codex) |
| Cases | TC-INF-028 to TC-INF-042 |

### TS-INF-04 Artifact Store: key rule, immutability, versions, checksum, upload by Plugness only

| Field | Value |
| --- | --- |
| ID | TS-INF-04 |
| Title | Artifact Store: key rule, immutability, versions, checksum, upload by Plugness only |
| Objective | Shows the key rule, upload only by Plugness code in Delivery, immutability and `@v2` versions, the checksum verified on read, and the effects of failures. |
| Feature set and components | INF; ART (with DOM, TRL, WCL, OCK) |
| Trace | FR-ART-01, DR-ART-01, DR-ART-07, EI-13, DR-ART-02, B9, B1, DR-ART-03, FR-ART-02, DR-ART-05, DR-ART-04, RT-DAT-08, DR-ART-06, IF-BKD-03, PLG-9022, PLG-9009, IF-BKD-02, IF-BKD-09, IF-BKD-13, PLG-8408, RT-REC-01, PLG-9063, PLG-8402, B8, PLG-9070, PLG-9071, PLG-9069 |
| Test conditions | TCOND-INF-16: key and index row are built by `put` with a Trail record first.<br>TCOND-INF-17: only Delivery after Check and Shield pass writes; agent writes are denied.<br>TCOND-INF-18: altered bytes are detected on read.<br>TCOND-INF-19: immutability, versions, name rules, and Domain argument hold.<br>TCOND-INF-20: disk full and Trail failure leave a consistent state. |
| Coverage items | Key formation; checksum corruption (flip, truncate, delete); existing key (other / same content); `@v2`, `@v3`; segment 128/129 and key 255/256 bytes; reserved names; trigger columns; conformance suite. |
| Technique | Requirements-based testing; boundary value analysis; equivalence partitioning; fault injection |
| Quality characteristic | Security; reliability |
| Level and mode | Unit; integration; system; all four modes (LC/CC, LC/CX, HL/CC, HL/CX) unless a case says otherwise |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fixture `SC-backends-and-retention`; Domain `docs`; tasks `t-0001` in the Ledger; Workcell with `out/report.md`. |
| Scenario flow | Put and get artifacts; corrupt stored bytes; repeat writes; create versions; try agent writes under the store root; inject disk full and Trail failure. |
| Pass criteria | No artifact is overwritten or read with a wrong checksum; no agent writes to the store; every write has its Trail record. |
| Gate | none |
| Cases | TC-INF-043 to TC-INF-056 |

### TS-INF-05 Ledger transitions on the main path (T01 to T09)

| Field | Value |
| --- | --- |
| ID | TS-INF-05 |
| Title | Ledger transitions on the main path (T01 to T09) |
| Objective | Shows the transitions of the main path T01 to T09 with their guards, and the rejections when a guard fails. |
| Feature set and components | INF; LDG (with DSC, OCK, TRL) |
| Trace | FR-LDG-01, RT-LDG-05, DR-LDG-09, DR-LDG-02, NFR-DATA-01, PLG-9061, RT-LDG-30, PLG-9064, B8, RT-LDG-06, RT-LDG-31, NFR-DATA-02, PLG-9062, RT-LDG-07, RT-LDG-37, B11, RT-LDG-23, RT-LDG-08, RT-LDG-32, DR-LDG-07, ADR-037, PLG-9058, RT-LDG-09, FR-LDG-02, RT-LDG-10, DR-LDG-03, RT-LDG-11, IF-MCP-23, RT-LDG-12, B9, GLO 4.1.12, RT-LDG-13, RT-LDG-39, ADR-018, RT-CMP-18, DR-BUD-11, ADR-079 |
| Test conditions | TCOND-INF-21: T01 and T03 with their lease and limit guards.<br>TCOND-INF-22: T02 and T04 to T06 with their guards and rejection causes.<br>TCOND-INF-23: T07 to T09 with retry limits, acceptance, and the `error` path. |
| Coverage items | Transitions T01 to T09; guard columns of T01; reasons of T04; boundary lease expiry 1 ms; retry limit 2/3 and `check_failures` 0/1/2. |
| Technique | State transition testing; decision table testing; boundary value analysis; equivalence partitioning |
| Quality characteristic | Functional suitability; reliability |
| Level and mode | Unit; integration; all four modes (LC/CC, LC/CX, HL/CC, HL/CX) unless a case says otherwise |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Ledger DB with tasks in the needed source states; clock 1783000000000; `lease_ms` 120000; `retry_limit` 3; concurrency limit 2. |
| Scenario flow | For each transition: set the source state, apply the trigger with the guard satisfied, check state, fields, and Trail record; then violate each guard and check the rejection. |
| Pass criteria | Every transition produces its stated state and side effects; every violated guard produces the stated cause and no change. |
| Gate | GATE G0-11 (cases that use the MCP report tool) |
| Cases | TC-INF-057 to TC-INF-075 |

### TS-INF-06 Ledger failure and requeue transitions (T13, T19, T20, T21)

| Field | Value |
| --- | --- |
| ID | TS-INF-06 |
| Title | Ledger failure and requeue transitions (T13, T19, T20, T21) |
| Objective | Shows the failure and requeue transitions T13, T19, T20, T21 with reasons, deadlines, and the process-absence guard. |
| Feature set and components | INF; LDG (with SES, DRV, SCL) |
| Trace | FR-LDG-01, RT-LDG-17, DR-LDG-09, DR-LDG-07, RT-REC-03, RT-LDG-23, DR-SVL-03, PLG-8403, PLG-8404, RT-LDG-24, RT-LDG-32, RT-LDG-25, RT-REC-04, RT-CMP-18, DR-BUD-11, ADR-074, ADR-079 |
| Test conditions | TCOND-INF-24: T13 reasons and the host-loss path at the retry limit.<br>TCOND-INF-25: T19 for each start-step failure.<br>TCOND-INF-26: T20 deadline boundaries and reasons.<br>TCOND-INF-27: T21 only after confirmed process absence. |
| Coverage items | Transitions T13, T19, T20, T21; reasons `no_progress`, `max_turns`, `apply_failed`, `retries_exhausted`, `setup_failed`, `host_start_failed`, `tool_mismatch`, `resume_failed`, `budget_exhausted`, `input_timeout`, `host_lost`; deadline 1 ms before and at. |
| Technique | State transition testing; equivalence partitioning; boundary value analysis; decision table testing |
| Quality characteristic | Reliability |
| Level and mode | Integration; all four modes (LC/CC, LC/CX, HL/CC, HL/CX) unless a case says otherwise |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Ledger DB with tasks in `running`, `claimed`, `waiting`; fake host and fake driver; fake clock. |
| Scenario flow | Apply each trigger; check state, reason, attempt outcome, lease, and cleanup. |
| Pass criteria | Each transition yields the stated reason; no requeue happens while the process is alive. |
| Gate | none |
| Cases | TC-INF-076 to TC-INF-082 |

### TS-INF-07 Ledger cancel path (T14 to T18, T22 to T25)

| Field | Value |
| --- | --- |
| ID | TS-INF-07 |
| Title | Ledger cancel path (T14 to T18, T22 to T25) |
| Objective | Shows the cancel path T14 to T18 and T22 to T25 and the states in which cancel is not allowed. |
| Feature set and components | INF; LDG (with CTL, DRV, SCL, ATT) |
| Trace | FR-LDG-01, RT-LDG-18, RT-LDG-22, DR-LDG-09, IF-MCP-24, RT-LDG-19, RT-LDG-20, RT-LDG-21, RT-LDG-26, RT-LDG-42, ADR-018, RT-LDG-27, B11, RT-LDG-28, PLG-9058, ADR-044 |
| Test conditions | TCOND-INF-28: cancel from `queued`, `claimed`, `running`, `waiting` enters `cancelling` with the right side effects.<br>TCOND-INF-29: `cancelled` only after the driver confirms termination.<br>TCOND-INF-30: T22/T25 depend on the retry limit; T23/T24 route unmatched writes through `reconcile`.<br>TCOND-INF-31: cancel is rejected in six states. |
| Coverage items | Transitions T14 to T18, T22 to T25; reasons `cancel_requested`, `stopped`, `stalled`; `attempt_count` 2/3 with `retries.max` 3; six non-cancellable states. |
| Technique | State transition testing; boundary value analysis; equivalence partitioning |
| Quality characteristic | Reliability; functional suitability |
| Level and mode | Integration; all four modes (LC/CC, LC/CX, HL/CC, HL/CX) unless a case says otherwise |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Ledger DB with tasks in each source state; fake driver with controllable exit; approvals and write intents as needed. |
| Scenario flow | Request a cancel in each state; confirm or withhold the termination; check side effects. |
| Pass criteria | All stated transitions occur with their side effects; no `cancelled` without confirmation; the six cancel rejections return `cancel_not_allowed`. |
| Gate | none |
| Cases | TC-INF-083 to TC-INF-093 |

### TS-INF-08 Ledger forbidden transitions and rejection rules

| Field | Value |
| --- | --- |
| ID | TS-INF-08 |
| Title | Ledger forbidden transitions and rejection rules |
| Objective | Shows that every undefined transition is rejected without change, that terminal states never change, and that agents cannot request transitions. |
| Feature set and components | INF; LDG |
| Trace | FR-LDG-01, RT-LDG-02, DR-LDG-06, PLG-9058, FR-LDG-02, B9, RT-LDG-01, DR-LDG-01, DR-LDG-09, RT-LDG-29, PLG-9059, PLG-9062, RT-DAT-07, DR-LDG-07, RT-LDG-04, DR-LDG-03, B1, PLG-3104 |
| Test conditions | TCOND-INF-32: at least one forbidden transition per source state is rejected with no change.<br>TCOND-INF-33: all 100 ordered pairs match Table 6.3; random pairs never leave the table.<br>TCOND-INF-34: the rejection error has a stable shape.<br>TCOND-INF-35: state and reason lists are closed; the state machine is not configurable.<br>TCOND-INF-36: an agent cannot change state except by `plugness_report_done`. |
| Coverage items | Forbidden pairs from each of 7 non-terminal sources and 3 terminal states; 25 allowed and 75 rejected pairs; error `transition_rejected` with `from`, `to`, `cause`. |
| Technique | State transition testing; decision table testing; random testing; error guessing |
| Quality characteristic | Security; reliability |
| Level and mode | Unit; integration; all four modes (LC/CC, LC/CX, HL/CC, HL/CX) unless a case says otherwise |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Ledger DB with one task per state; conformance vectors `conformance/ledger/`; seed 20261105. |
| Scenario flow | Request forbidden transitions and check row digests; run the exhaustive pair test; run the random test; try the agent tool surface. |
| Pass criteria | No forbidden request changes any row; the allowed set is exactly the 25 pairs. |
| Gate | GATE G0-11 (agent tool case) |
| Cases | TC-INF-094 to TC-INF-106 |

### TS-INF-09 Ledger atomicity, compare-and-set, epoch fence, and leases

| Field | Value |
| --- | --- |
| ID | TS-INF-09 |
| Title | Ledger atomicity, compare-and-set, epoch fence, and leases |
| Objective | Shows that transitions are atomic under process kill, that claims and handle updates are compare-and-set, that the epoch fences an old coordinator, and that leases follow the rules. |
| Feature set and components | INF; LDG, HDL (with DSC) |
| Trace | FR-LDG-01, DR-LDG-02, RT-LDG-03, RT-REC-01, NFR-REL-01, B8, RT-LDG-05, DR-LDG-05, FR-LDG-03, IF-BKD-10, NFR-DATA-03, RT-LDG-41, PLG-9024, PLG-9025, RT-LDG-33, RT-REC-09, BT-LDG-07, RT-LDG-34, IF-MCP-25, PLG-9059, FR-LDG-02, RT-LDG-35, RT-LDG-36, DR-LDG-09, B11, RT-LDG-37, RT-LDG-07 |
| Test conditions | TCOND-INF-37: a kill inside a transition leaves neither or both of state and Trail record.<br>TCOND-INF-38: concurrent claims and handle updates give one winner.<br>TCOND-INF-39: the epoch rises atomically and old epochs are rejected for every mutating call.<br>TCOND-INF-40: lease length is fixed at claim and the sweeper runs at its three points. |
| Coverage items | Kill at failpoint and at 100 random points; 16 concurrent claims; epoch 0,1,2; four mutating operations; heartbeat interval; sweeper triggers. |
| Technique | Fault injection (error guessing); random testing; decision table testing; boundary value analysis |
| Quality characteristic | Reliability; security |
| Level and mode | Integration; system; all four modes (LC/CC, LC/CX, HL/CC, HL/CX) unless a case says otherwise |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Ledger DB; `failpoints.json` with `FP-LDG-TXN`, `FP-TRL-APPEND`; two OS processes; fake clock. |
| Scenario flow | Arm failpoints and kill; restart and check invariants I2, I3; run concurrent claims; run epoch calls; vary the lease configuration after claim. |
| Pass criteria | Invariants I2 and I3 hold after every kill; exactly one winner per concurrent claim; stale epochs are rejected and recorded. |
| Gate | none |
| Cases | TC-INF-107 to TC-INF-118 |

### TS-INF-10 Acceptance, evidence, and read-only Ledger tools

| Field | Value |
| --- | --- |
| ID | TS-INF-10 |
| Title | Acceptance, evidence, and read-only Ledger tools |
| Objective | Shows that done means evidence plus acceptance, that the read-only Ledger tools are complete and change nothing, and that `amend` is atomic. |
| Feature set and components | INF; LDG (with MCP, OCK, DLG) |
| Trace | FR-LDG-02, DR-LDG-03, RT-LDG-04, B9, GLO 4.1.12, RT-LDG-38, ADR-044, RT-LDG-12, IF-MCP-21, PLG-9058, PLG-9059, RT-LDG-35, IF-CLI-46, IF-MCP-22, FR-LDG-03, DR-LDG-04, DR-LDG-08, RT-LDG-40, IF-MCP-01, PLG-9009, IF-MCP-05, DR-LDG-10 |
| Test conditions | TCOND-INF-41: a report does not reach `done`; a pass without acceptance stays in `checking`.<br>TCOND-INF-42: invalid acceptances are rejected with their causes.<br>TCOND-INF-43: operator acceptance and `auto_accept` are recorded as stated.<br>TCOND-INF-44: `plugness_status` and `plugness_collect` are read-only, scoped, and equal on all surfaces.<br>TCOND-INF-45: `amend` needs a mode and one transaction. |
| Coverage items | Acceptance paths (Main Agent, operator, delegated policy); 4 invalid-acceptance causes; status and collect fields; four surfaces; `amend` partitions. |
| Technique | Requirements-based testing; decision table testing; equivalence partitioning; metamorphic testing |
| Quality characteristic | Functional suitability; security |
| Level and mode | Integration; system; all four modes (LC/CC, LC/CX, HL/CC, HL/CX) unless a case says otherwise |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fixture Ledger with a parent and children; Output Check results `pass`/`fail`; epoch 2; capability token. |
| Scenario flow | Report, check, accept in all valid and invalid forms; call the read tools and compare with rows and across surfaces. |
| Pass criteria | No `done` without a passing check on the exact version and a valid acceptance; read tools change no row. |
| Gate | GATE G0-11 (case 1) |
| Cases | TC-INF-119 to TC-INF-127 |

### TS-INF-11 Knowledge Index: pinned version, search results, and Input Shield

| Field | Value |
| --- | --- |
| ID | TS-INF-11 |
| Title | Knowledge Index: pinned version, search results, and Input Shield |
| Objective | Shows that the index version is fixed per session, that results carry document ID and version and pass the Input Shield, and that search parameters are bounded. |
| Feature set and components | INF; KIX (with ISH, FPR, BPT) |
| Trace | FR-KIX-01, DR-KIX-01, DR-KIX-04, RS-KNOWLEDGE-17, DR-KIX-08, DR-KIX-03, DR-KIX-02, RS-KNOWLEDGE-16, B2, GLO 4.5.30, IF-MCP-06, RT-INS-09, DR-KIX-09, PLG-9016, B5, FR-KIX-02, IF-BKD-05, IF-BKD-16, DR-KIX-05, PLG-9023, PLG-9072, PLG-7012 |
| Test conditions | TCOND-INF-46: version pinned at start; a new build applies to the next session only.<br>TCOND-INF-47: a pinned version cannot be dropped.<br>TCOND-INF-48: result fields, order, and size limits hold at their boundaries.<br>TCOND-INF-49: injected content is blocked and counted; others are wrapped as data.<br>TCOND-INF-50: no knowledge, no index, and backend errors are visible, not silent. |
| Coverage items | Version 3 and 4; six non-terminal states for the drop; k 5/20/21/100; query 512/513 bytes; injection chunk; classifier error. |
| Technique | Scenario testing; boundary value analysis; equivalence partitioning; error guessing |
| Quality characteristic | Security; functional suitability |
| Level and mode | Integration; system; all four modes (LC/CC, LC/CX, HL/CC, HL/CX) unless a case says otherwise |
| Priority | P2 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fixture `SC-knowledge-fts` with a 20-file Markdown corpus; index version 3 current; Shield with the pattern rule. |
| Scenario flow | Start sessions around a build; search with varied parameters and content; try the drop; inject faults. |
| Pass criteria | Searches in a session use only its pinned version; blocked chunks never reach the agent; limits are applied as stated. |
| Gate | none |
| Cases | TC-INF-128 to TC-INF-140 |

### TS-INF-12 Knowledge Index: build, chunking, atomic publish, and configuration

| Field | Value |
| --- | --- |
| ID | TS-INF-12 |
| Title | Knowledge Index: build, chunking, atomic publish, and configuration |
| Objective | Shows that the build is offline, deterministic, atomic, and limited to the declared sources, that chunks keep their line ranges, and that adapters and configuration constraints are checked. |
| Feature set and components | INF; KIX |
| Trace | FR-KIX-02, DR-KIX-07, RS-KNOWLEDGE-01, RS-KNOWLEDGE-03, RS-KNOWLEDGE-04, DR-KIX-06, RS-KNOWLEDGE-07, RS-KNOWLEDGE-08, NFR-REL-01, RS-KNOWLEDGE-18, PLG-1002, RS-KNOWLEDGE-15, DR-KIX-08, CHK-6024, DR-KIX-05, PLG-6024, FR-KIX-01, DR-KIX-02, RS-KNOWLEDGE-09, RS-KNOWLEDGE-14, PLG-9044, PLG-3107, IF-BKD-09, IF-BKD-16, PLG-8408, RS-KNOWLEDGE-02, PLG-3115, PLG-3110, IR-58, IR-62, ADR-076, ADR-082, ADR-083 |
| Test conditions | TCOND-INF-51: the build is deterministic and honors include and exclude.<br>TCOND-INF-52: chunk ranges follow `max_lines` and `overlap_lines`.<br>TCOND-INF-53: failure or kill leaves the current version unchanged.<br>TCOND-INF-54: vector and hybrid modes need an adapter; adapters pass the conformance suite.<br>TCOND-INF-55: pin, immutability, and range constraints hold. |
| Coverage items | Two builds; 100-line chunking; kill at 50 %; outside-root source; file size 1048576/1048577 bytes; 4 search modes x adapter; sources 64/65; overlap 39/40. |
| Technique | Metamorphic testing; boundary value analysis; fault injection; decision table testing |
| Quality characteristic | Reliability; functional suitability |
| Level and mode | Integration; all four modes (LC/CC, LC/CX, HL/CC, HL/CX) unless a case says otherwise |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fixture `SC-knowledge-fts`; corpus variants; test adapters `idx-vec`, `idx-bad`. |
| Scenario flow | Build repeatedly and under faults; inspect chunks and versions; validate configuration variants; run the conformance suite. |
| Pass criteria | Same input gives the same `index_id`; a failed or killed build never changes `current`; constraint violations give the stated codes. |
| Gate | none |
| Cases | TC-INF-141 to TC-INF-150 |

### TS-INF-13 Recovery matrix: crash, lease, daemon restart, lock, corrupt Live file, Trail failure

| Field | Value |
| --- | --- |
| ID | TS-INF-13 |
| Title | Recovery matrix: crash, lease, daemon restart, lock, corrupt Live file, Trail failure |
| Objective | Shows the recovery outcomes of the failure matrix: host crash, lease expiry, daemon restart, SQLite lock, corrupted Live file, Trail write failure, backend loss, Main Agent restart, and the atomic snapshot swap. |
| Feature set and components | INF; recovery (LDG, TRL, LIV, DSC, ART, IR) |
| Trace | NFR-REL-03, RT-REC-03, FR-SVL-01, DR-SVL-01, RT-LDG-25, B7, RT-LDG-17, FR-LDG-01, RT-REC-04, RT-LDG-37, RT-LDG-36, RT-REC-05, PLG-9065, RT-REC-06, RT-REC-02, PLG-9005, RT-REC-08, RT-DAT-10, PLG-9004, ADR-025, RT-REC-07, DR-LDG-02, B8, NFR-REL-01, RT-REC-01, RT-REC-14, IF-BKD-06, RT-REC-15, RT-REC-09, RT-LDG-33, FR-LDG-03, DR-ART-05, DR-ART-02, NFR-REL-04, RT-DAT-11, PLG-9002, B5, RT-LIV-24, DR-LIV-19, ADR-084 |
| Test conditions | TCOND-INF-56: host loss ends in requeue or failure by the retry limit, resuming from session ID and last commit.<br>TCOND-INF-57: lease expiry and missed heartbeats are handled after confirmed process absence.<br>TCOND-INF-58: routine R0 runs in order before any claim.<br>TCOND-INF-59: lock contention and Trail failure are fail-closed.<br>TCOND-INF-60: corrupted Live files deny until repaired; a kill around Live write is repaired.<br>TCOND-INF-61: no partial or stale configuration is used. |
| Coverage items | Failure rows F1 to F15 (except F10 and F11 in other scenarios); retry limit 3 and 4; heartbeat misses 1/2; lock 4 s/10 s with timeout 5000 ms; three corruption causes. |
| Technique | Scenario testing; fault injection (error guessing); boundary value analysis; equivalence partitioning |
| Quality characteristic | Reliability |
| Level and mode | System; all four modes (LC/CC, LC/CX, HL/CC, HL/CX) unless a case says otherwise |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fake hosts and driver; `failpoints.json`; fake clock; external lock holder; stub remote backend. |
| Scenario flow | Arm a fault or inject the condition; restart the process; check the invariants I1 to I6 and the stated outcome. |
| Pass criteria | All stated outcomes and invariants hold; no call is allowed while the Trail or Live state is unusable. |
| Gate | GATE G0-03 (case 1) |
| Cases | TC-INF-151 to TC-INF-167 |

### TS-INF-14 External writes: idempotency key and reconcile (T10, T11, T12)

| Field | Value |
| --- | --- |
| ID | TS-INF-14 |
| Title | External writes: idempotency key and reconcile (T10, T11, T12) |
| Objective | Shows that a write with an unknown result goes to `reconcile`, is resolved by the idempotency key, and never produces a second effect; covers T10, T11, T12. |
| Feature set and components | INF; LDG (with connector framework, ATT) |
| Trace | FR-LDG-01, NFR-REL-02, RT-LDG-14, RT-REC-12, B11, GLO 4.4.16, RT-LDG-15, RT-LDG-16, DR-LDG-09, RT-REC-13, IF-BKD-08, CHK-6014, PLG-6014 |
| Test conditions | TCOND-INF-62: a missing write result leads to `reconcile` at the response timeout.<br>TCOND-INF-63: a status query or one retry with the same key resolves it without a second effect.<br>TCOND-INF-64: with no status query and no human decision the task fails as `unreconciled`.<br>TCOND-INF-65: keys are deterministic; same key means same effect; write tools without declaration start at `ask`. |
| Coverage items | Transitions T10, T11 (effect present and absent), T12; timeout 59999/60000 ms; approval timeout 14/15 min; kill points `FP-WRITE-INTENT`, `FP-WRITE-CALLED`. |
| Technique | State transition testing; boundary value analysis; fault injection; equivalence partitioning |
| Quality characteristic | Reliability |
| Level and mode | System; all four modes (LC/CC, LC/CX, HL/CC, HL/CX) unless a case says otherwise |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fake connector with an external fixture counting effects; connector variants with and without `status_query`; `write.response_timeout` 60 s. |
| Scenario flow | Append an intent, drop the response, advance the clock, run the reconcile steps; kill at the write failpoints. |
| Pass criteria | The external effect count equals the count of distinct keys in every case; the task ends in `running` or `failed(unreconciled)` as stated. |
| Gate | none |
| Cases | TC-INF-168 to TC-INF-176 |

### TS-INF-15 Data dictionary: tables, columns, constraints, WAL, files

| Field | Value |
| --- | --- |
| ID | TS-INF-15 |
| Title | Data dictionary: tables, columns, constraints, WAL, files |
| Objective | Shows that the SQLite schema matches the dictionary, that every table is Domain-scoped, that the database runs in WAL mode and is safe for several processes, and that files have the stated format and permissions. |
| Feature set and components | INF; data dictionary (LDG, TRL, ART, KIX and all tables) |
| Trace | NFR-DATA-01, RT-DAT-03, RT-DAT-07, RT-LDG-30, DR-LDG-02, NFR-DATA-02, RT-DAT-04, RT-LDG-31, RT-DAT-01, FR-LDG-01, RT-DAT-02, IF-BKD-03, PLG-9022, RT-DAT-06, EI-13, NFR-DATA-03, RT-REC-02, DR-LDG-05, RT-DAT-09, NFR-DC-06, RT-DAT-05, RT-TRL-01, RT-DAT-14, RT-DAT-10, PLG-9004, RT-DAT-11, NFR-REL-04, RT-DAT-12, RT-DAT-13, EI-16, IF-BKD-02 |
| Test conditions | TCOND-INF-66: tables `tasks` and `attempts` have the stated columns and constraints.<br>TCOND-INF-67: all 14 tables have `domain` and domain-first keys; null Domain is rejected.<br>TCOND-INF-68: pragmas and single-file storage; several processes are safe; network file system warning.<br>TCOND-INF-69: schema versions, trigger protection, permissions.<br>TCOND-INF-70: file formats of Live, snapshot, `applied.json`. |
| Coverage items | Fourteen tables; CHECK constraints; unique session; pragmas `wal`/5000/FULL/ON; local and network path; schema version equal and higher; update and delete triggers; permissions. |
| Technique | Requirements-based testing; equivalence partitioning; decision table testing; error guessing |
| Quality characteristic | Reliability; security; portability |
| Level and mode | Unit; integration; all four modes (LC/CC, LC/CX, HL/CC, HL/CX) unless a case says otherwise |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fresh DB and project; test mounts for the network case; Windows UNC path in ENV-2. |
| Scenario flow | Inspect schema; insert invalid rows; read pragmas; run parallel processes; run doctor on prepared locations. |
| Pass criteria | The schema equals the dictionary; every constraint rejects its violation; doctor warns on network locations. |
| Gate | none |
| Cases | TC-INF-177 to TC-INF-192 |

### TS-INF-16 Retention defaults and deletion that keeps the Trail verifiable

| Field | Value |
| --- | --- |
| ID | TS-INF-16 |
| Title | Retention defaults and deletion that keeps the Trail verifiable |
| Objective | Shows the retention defaults and settings and that deletion of one record class keeps the Trail chain verifiable. |
| Feature set and components | INF; retention (TRL, SVL, ART, LDG) |
| Trace | NFR-DATA-04, RT-DAT-15, RS-PROJECT-43, RS-PROJECT-44, RS-PROJECT-45, RS-PROJECT-46, RS-PROJECT-52, PLG-3115, DR-SVL-06, RT-TRL-10, RT-TRL-11, B8, RT-TRL-16, NFR-REL-01, DR-ART-08, IR-62, ADR-082 |
| Test conditions | TCOND-INF-71: defaults and configured values.<br>TCOND-INF-72: Trail retention not below Ledger retention.<br>TCOND-INF-73: session volumes are removed at the limit but not for non-terminal tasks.<br>TCOND-INF-74: body redaction and user-request deletion keep `trail verify` passing.<br>TCOND-INF-75: referenced artifacts are kept. |
| Coverage items | Defaults 365/365/30 days; Trail 364d/365d; session 30 d minus 1 ms and 30 d; redaction of payloads; tamper detection; artifact referenced / unreferenced. |
| Technique | Boundary value analysis; metamorphic testing; equivalence partitioning; fault injection |
| Quality characteristic | Reliability; maintainability |
| Level and mode | Integration; all four modes (LC/CC, LC/CX, HL/CC, HL/CX) unless a case says otherwise |
| Priority | P2 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fake clock; Trail with 10 records; volumes, artifacts, and Ledger rows of known age. |
| Scenario flow | Run retention at chosen clocks; verify the Trail before and after; request a deletion; tamper with a retained payload. |
| Pass criteria | After every retention or deletion operation `trail verify` is ok unless a retained byte was tampered with, in which case it reports `payload_mismatch`. |
| Gate | none |
| Cases | TC-INF-193 to TC-INF-200 |

### TS-INF-17 Instruction blocks, data blocks, and validation results

| Field | Value |
| --- | --- |
| ID | TS-INF-17 |
| Title | Instruction blocks, data blocks, and validation results |
| Objective | Shows the rules of the managed instruction block, the data block, and the three validation results. |
| Feature set and components | INF; INS (instruction blocks, data blocks) |
| Trace | RT-INS-02, RT-INS-01, B7, RT-INS-03, RT-INS-04, FR-OPS-08, RT-INS-05, RT-INS-08, RT-INS-07, RT-INS-06, B4, RT-INS-15, RT-INS-09, B2, RT-INS-10, B1, RT-INS-11 |
| Test conditions | TCOND-INF-76: the managed block is static, small, current, and equals the template bytes.<br>TCOND-INF-77: the combined size is checked against the host limit with a warning at 75 %.<br>TCOND-INF-78: data blocks escape forged tags and delimiters never decide policy.<br>TCOND-INF-79: static, loading, and behavior results stay separate. |
| Coverage items | Block lines 40/41 and bytes 4096/4097; totals 24575, 24576, 32768, 32769 bytes; static variants; edit inside the block; marked / unmarked host results. |
| Technique | Boundary value analysis; metamorphic testing; equivalence partitioning; decision table testing |
| Quality characteristic | Maintainability; security |
| Level and mode | Unit; integration; all four modes (LC/CC, LC/CX, HL/CC, HL/CX) unless a case says otherwise |
| Priority | P2 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Generated instruction files; fake hosts with and without result marking; Codex limit 32768 bytes. |
| Scenario flow | Generate and edit blocks; run drift and doctor; wrap data; make policy decisions with and without forged markers. |
| Pass criteria | Each violation is reported with the stated finding; the three results are never merged; forged markers never change a decision. |
| Gate | GATE G0-06 (size case); G0-08 (loading result); G0-02 (unmarked host result) |
| Cases | TC-INF-201 to TC-INF-211 |

### TS-INF-18 Second commit failure and the immutable index pin

| Field | Value |
| --- | --- |
| ID | TS-INF-18 |
| Title | Second commit failure and the immutable index pin |
| Objective | Show that the second failure of the end-of-step Workcell commit fails the task with reason setup_failed, and that a knowledge search in a session context cannot name another index version. |
| Feature set and components | INF: SVL, LDG, KIX |
| Trace | DR-SVL-02, DR-LDG-07, RT-LDG-17, DR-KIX-01, RT-SES-19, PLG-9023, ADR-053, ADR-054, B5, B7 |
| Test conditions | TCOND-INF-60: The first commit failure marks the step uncommitted; the second for the same task is T13 with reason setup_failed and the Workcell is kept.<br>TCOND-INF-61: A search naming a version other than the pinned one is rejected in the agent role and in an operator call that names a session; it changes nothing. |
| Coverage items | Commit failure count 1 and 2 for one task, and 1 failure each for two tasks; pinned version against another version, role agent, operator with and without session. |
| Technique | Boundary value analysis; fault injection; decision table testing |
| Quality characteristic | Reliability; security |
| Level and mode | Integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | `code-worker` with a worktree Workcell; Knowledge `docs` with versions 3 and 4; session `S1` pinned to 3. |
| Scenario flow | Inject commit failures at two step ends; send the search calls and compare Trail counts. |
| Pass criteria | One failure never fails a task, the second does with setup_failed; rejected searches leave no record. |
| Gate | none |
| Cases | TC-INF-212 to TC-INF-213 |

### TS-INF-19 Waiting deadlines and the Live records

| Field | Value |
| --- | --- |
| ID | TS-INF-19 |
| Title | Waiting deadlines and the Live records |
| Objective | Show that the waiting deadline of each reason comes from its one source, and that the Live history and the Trail record of a Live change have the fields and the key form of the runtime annex. |
| Feature set and components | INF: LDG; Live Config records |
| Trace | RT-LDG-08, RT-LDG-24, RT-LDG-32, RT-CMP-18, DR-LDG-07, DR-BUD-11, RS-BUDGET-15, PLG-3104, PLG-9044, DR-LIV-02, DR-LIV-07, DR-LIV-11, DR-LIV-19, DR-CTL-13, RT-LIV-08, RT-LIV-18, RT-LIV-23, RT-DAT-10, RS-LIVE-09, ADR-076, ADR-079, ADR-083, ADR-084, B5, B8 |
| Test conditions | TCOND-INF-80: The deadline of `waiting(input)` is the clock plus `approvals.timeout`; that of `waiting(budget_exhausted)` is the clock plus `Budget.waiting_timeout`; `Operations.dispatch.waiting_timeout` is an unknown key.<br>TCOND-INF-81: One revision counter serves all scopes of the project.<br>TCOND-INF-82: The history line and the `config_change` payload have the fixed fields; the key form is `<Kind>/<name>:<keyPath>` or `control.<name>`. |
| Coverage items | Two waiting reasons x default and set `waiting_timeout`; three Live changes in two scopes and two Domains; fields of the history line (8) and of the Trail payload (7). |
| Technique | Equivalence partitioning; requirements-based testing; negative testing |
| Quality characteristic | Reliability; functional suitability |
| Level and mode | Integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fake clock; Project, Budget, Egress, and Blueprint as named in the cases. |
| Scenario flow | Apply T04 and sweep for the deadlines; make three Live changes and read the history and the Trail. |
| Pass criteria | Deadlines equal the stated sums; the unknown key and the immutable field are refused; revisions are 1, 2, 3; the records hold exactly the stated fields. |
| Gate | none |
| Cases | TC-INF-214 to TC-INF-215 |

## Coverage summary

Requirement family to scenarios (generated from the Trace fields of the cases).

| Requirement family | Scenarios |
| --- | --- |
| FR-WKC | TS-INF-01 |
| FR-SVL | TS-INF-02, TS-INF-13 |
| FR-SWS | TS-INF-03 |
| FR-ART | TS-INF-04 |
| FR-LDG | TS-INF-05, TS-INF-06, TS-INF-07, TS-INF-08, TS-INF-09, TS-INF-10, TS-INF-13, TS-INF-14, TS-INF-15 |
| FR-KIX | TS-INF-11, TS-INF-12 |
| NFR-DATA | TS-INF-05, TS-INF-09, TS-INF-15, TS-INF-16 |
| NFR-REL | TS-INF-09, TS-INF-12, TS-INF-13, TS-INF-14, TS-INF-15, TS-INF-16 |
| DR-WKC | TS-INF-01 |
| DR-SVL | TS-INF-02, TS-INF-06, TS-INF-13, TS-INF-16, TS-INF-18 |
| DR-SWS | TS-INF-03 |
| DR-ART | TS-INF-04, TS-INF-13, TS-INF-16 |
| DR-LDG | TS-INF-18, TS-INF-05, TS-INF-06, TS-INF-07, TS-INF-08, TS-INF-09, TS-INF-10, TS-INF-13, TS-INF-14, TS-INF-15, TS-INF-19 |
| DR-KIX | TS-INF-11, TS-INF-12, TS-INF-18 |
| RT-LDG | TS-INF-18, TS-INF-02, TS-INF-05, TS-INF-06, TS-INF-07, TS-INF-08, TS-INF-09, TS-INF-10, TS-INF-13, TS-INF-14, TS-INF-15, TS-INF-19 |
| RT-REC | TS-INF-02, TS-INF-04, TS-INF-06, TS-INF-09, TS-INF-13, TS-INF-14, TS-INF-15 |
| RT-DAT | TS-INF-02, TS-INF-04, TS-INF-08, TS-INF-13, TS-INF-15, TS-INF-16, TS-INF-19 |
| RT-INS | TS-INF-01, TS-INF-11, TS-INF-17 |
| RT-TRL | TS-INF-15, TS-INF-16 |
| RS-PROJECT | TS-INF-16 |
| RS-LIVE, RS-BUDGET, DR-LIV, RT-LIV, DR-BUD, RT-CMP | TS-INF-19 |
| RS-BLUEPRINT | TS-INF-03 |
| RS-KNOWLEDGE | TS-INF-11, TS-INF-12 |
| IF-MCP | TS-INF-03, TS-INF-05, TS-INF-07, TS-INF-09, TS-INF-10, TS-INF-11 |
| IF-BKD | TS-INF-04, TS-INF-09, TS-INF-11, TS-INF-12, TS-INF-13, TS-INF-14, TS-INF-15 |
| IF-CLI | TS-INF-10 |
| PLG error codes | TS-INF-03, TS-INF-04, TS-INF-05, TS-INF-06, TS-INF-07, TS-INF-08, TS-INF-09, TS-INF-10, TS-INF-11, TS-INF-12, TS-INF-13, TS-INF-14, TS-INF-15, TS-INF-16 |
| Philosophy beliefs | TS-INF-01, TS-INF-02, TS-INF-03, TS-INF-04, TS-INF-05, TS-INF-07, TS-INF-08, TS-INF-09, TS-INF-10, TS-INF-11, TS-INF-13, TS-INF-14, TS-INF-16, TS-INF-17 |
| Glossary entries | TS-INF-01, TS-INF-05, TS-INF-10, TS-INF-11, TS-INF-14 |
| BT-LDG | TS-INF-09 |
| FR-OPS | TS-INF-17 |
| NFR-DC | TS-INF-15 |
