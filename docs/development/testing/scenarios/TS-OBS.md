# Test Scenarios: Observation, Intervention, Live Configuration, Fingerprint (area OBS)

| Item | Value |
| --- | --- |
| Part | `Implement/docs/development/testing/scenarios/TS-OBS.md` of `Test-Scenarios.md` (PLG-TSC-001) |
| Cases | `Implement/docs/development/testing/cases/TC-OBS.md` (109 cases, `TC-OBS-001` to `TC-OBS-109`) |
| Feature set | Agent Watch (WCH), Action Trail (TRL), Agent Control (CTL), Human Attach (ATT), Budget Guard (BUD), Live Config (LIV), Run Fingerprint (FPR) |
| Requirement families | `FR-WCH`, `FR-TRL`, `FR-CTL`, `FR-ATT`, `FR-BUD`, `FR-LIV`, `FR-FPR`; the matching `DR-*` rows of Annex A3; `RT-LIV`, `RT-TRL`, `RT-FPR`, and the budget rules `RT-CMP-13` to `RT-CMP-21` of Annex E; `EI-15`; `CHK-6016`, `CHK-6022`; decisions ADR-019, ADR-025, ADR-026, ADR-034, ADR-036, ADR-037, ADR-074 to ADR-085 |
| Annexes used | A3 (items WCH, TRL, CTL, ATT, BUD, LIV, FPR), E (Live Config, Trail, Fingerprint, Budget Guard), B (Watch, Budget, Project fields, error codes), C (live, control, approve, trail, watch commands; operator token), F (fixtures, fake hosts, scenarios `SC-*`, component tests `ET-*`) |
| Beliefs and terms | B1, B5, B6, B8, B9, B11; Glossary entries approval (4.1.13), stopping (4.4.20), self-approval (4.3.20) |

Notes that apply to all scenarios of this part:

- Oracle: expected results come from the requirement text. The conflicts between annexes on exit codes and spellings are resolved (ADR-048 to ADR-073); the cases assert the canonical values: exit code 3 for a rejected `live set` or a refused `control` command (ADR-055), the stop-flag codes `CONTROL_BAD_STATE` and `LIVE_RELAXATION_REJECTED` (ADR-057), the tamper causes of `trail verify` (ADR-056), the alarm fields (ADR-059), the mask forms (ADR-065), and the unknown-model cost rule (ADR-048), and the decisions ADR-074 to ADR-085: `resume_failed`, `PLG-3114` for a missing target or endpoint, the `immutable_field` and `schema_invalid` reasons, the Budget names of Annex B, the defaults `15m` (approval timeout) and `1h` (`Cache.spec.ttl`, `Budget.spec.waiting_timeout`), cost rounded up per token kind, the Live key form `<Kind>/<name>:<keyPath>`, the Live records of Annex E, and the parameters `stop_grace` and `grant_ttl`.
- Gates: `GATE G0-01` (hook behavior), `G0-02` (session-end events), `G0-03` (usage reporting and runtime model change), `G0-05` (Codex approvals), `G0-06` (host version range), `G0-12` (Windows replace-while-reading). Where a closure plan differs, one case exists per plan: usage plans A, B, C (TC-OBS-070 to TC-OBS-072), Windows plans A and B (TC-OBS-083, TC-OBS-084), Claude pre-call recording by hook and by SDK callback (TC-OBS-024, TC-OBS-025), Codex pre-call recording by approval policy and by MCP-only tools (TC-OBS-028, TC-OBS-029).
- Default environments ENV-1 and ENV-2 unless stated.

### TS-OBS-01 Agent Watch: fixed metrics, labels, alarms

| Field | Value |
| --- | --- |
| ID | TS-OBS-01 |
| Title | Agent Watch: fixed metrics, labels, alarms |
| Objective | Show that the metric catalog is a closed constant, every sample is labelled by Domain, Blueprint and session, and alarms are fixed threshold rules whose threshold alone can change (P3). |
| Feature set and components | OBS; WCH (with LIV for threshold changes, TRL for `alarm` records) |
| Trace | FR-WCH-01, FR-WCH-02, DR-WCH-01, DR-WCH-02, DR-WCH-04, DR-WCH-05, DR-WCH-06, DR-WCH-07, RS-WATCH-10, RS-WATCH-14, RS-WATCH-15, CHK-6022, RS-ENV-11, RS-TYPE-06, RS-LIVE-09, ADR-059, ADR-055, ADR-076, ADR-083, PLG-4007, PLG-3104, PLG-3111, PLG-3107, PLG-6029, PLG-6022, PLG-9044 |
| Test conditions | TCOND-OBS-01: the catalog equals the release constant and no other name is emitted<br>TCOND-OBS-02: labels on every sample, session-less gauges, dropped unlabelled samples<br>TCOND-OBS-03: a threshold change applies at the next cycle<br>TCOND-OBS-04: only the threshold is free; other alarm fields and the catalog are immutable<br>TCOND-OBS-05: alarm rule fields (no `aggregate`, `severity`, `where`, `for`, `notify`; operators `gt`, `gte`, `lt`, `lte`), Duration range of `window`, and window against the 60 s evaluation cycle<br>TCOND-OBS-06: one notification and one record per transition<br>TCOND-OBS-07: at most one Watch resource |
| Coverage items | 16 catalog rows; labels `domain`, `blueprint`, `session`; window boundaries 0s, 1ms, 59s, 60s, 3650d, 3651d; threshold boundaries -1 and 0; cycle N and N+1 (cycle constant 60 s); transitions ok to firing and firing to ok; error codes PLG-4007, PLG-3104, PLG-3111, PLG-3107, PLG-6029, PLG-6022, PLG-9044 |
| Technique | requirements-based testing; equivalence partitioning; boundary value analysis; state transition testing; syntax testing |
| Quality characteristic | Functional suitability |
| Level and mode | Unit and integration; all |
| Priority | P2 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Release build with `conformance/metrics/catalog.json`; project with `Watch/main`; fake clock; fake Notifier; fake session `s-A` |
| Scenario flow | Compare the catalog with the constant and scan the emit sites; record decisions and usage and read labelled series; change a threshold during a cycle and run two cycles; try forbidden alarm changes; validate alarm rules; run an alarm through its transitions; validate two Watch resources |
| Pass criteria | All cases pass; no metric outside the 16 is emitted; every reject carries its code; each transition gives exactly one notification and one `alarm` record |
| Gate | none |
| Cases | TC-OBS-001 to TC-OBS-007 |

### TS-OBS-02 Agent Watch: opt-in export, buffer, operation, sink

| Field | Value |
| --- | --- |
| ID | TS-OBS-02 |
| Title | Agent Watch: opt-in export, buffer, operation, sink |
| Objective | Show that OpenTelemetry export is off by default and opens no outbound connection, that it works when enabled, and that the sample buffer, the `watch.metrics` operation, the estimated marker and the MetricsSink interface behave as specified. |
| Feature set and components | OBS; WCH (with BUD for `estimated`, EI-16 backends) |
| Trace | FR-WCH-02, EI-15, EI-16, DR-WCH-03, DR-WCH-04, DR-WCH-08, DR-WCH-09, DR-WCH-10, DR-WCH-11, RS-WATCH-01, RS-WATCH-16, NFR-SEC-09, FR-OPS-02, FR-OPS-07, IF-CLI-40, RS-WATCH-02, RS-WATCH-05, IR-61, ADR-058, ADR-075, B5, B11, PLG-3114, PLG-3107, PLG-8408 |
| Test conditions | TCOND-OBS-08: no export by default; zero outbound connections<br>TCOND-OBS-09: export on delivers the catalog with labels<br>TCOND-OBS-10: bad export configuration is a build error; a failing collector changes no decision<br>TCOND-OBS-11: buffer cap and age rules<br>TCOND-OBS-12: `watch.metrics` is equal in three paths; filters; store failure<br>TCOND-OBS-13: estimated samples are marked<br>TCOND-OBS-14: sink conformance |
| Coverage items | three default-off variants; buffer rows 100000 and 100001; ages 3599 s, 3601 s, 86399 s, 86401 s; three access paths; error codes PLG-3114, PLG-3107, PLG-8408 |
| Technique | equivalence partitioning; boundary value analysis; metamorphic testing; error guessing |
| Quality characteristic | Security (data flow off the machine); functional suitability; reliability |
| Level and mode | Integration; all |
| Priority | P1 for the default-off case (TC-OBS-008), P2 for the others |
| Environment | ENV-1, ENV-2 |
| Preconditions | Stub OTLP collector, stub webhook, network monitor, `metrics_buffer`, daemon, fake clock |
| Scenario flow | Run 10 minutes with export off and count connections; enable export and read the batch; supply bad configuration and stop the collector; fill the buffer; read `watch.metrics` through three paths; run an unknown-usage turn; run the sink suite |
| Pass criteria | Zero connections when export is off; the collector receives the catalog when on; no decision changes when the collector is down; the buffer never exceeds 100000 rows per Domain; the three results are equal; estimated samples are always marked |
| Gate | none |
| Cases | TC-OBS-008 to TC-OBS-014 |

### TS-OBS-03 Action Trail: append-only, record schema, chain per Domain, masking

| Field | Value |
| --- | --- |
| ID | TS-OBS-03 |
| Title | Action Trail: append-only, record schema, chain per Domain, masking |
| Objective | Show that the Trail accepts appends only, that each record has exactly the specified fields and one of the closed kinds, that chains are kept per Domain without gaps under concurrency, and that secrets never reach a stored byte. |
| Feature set and components | OBS; TRL (with CRB for secret values) |
| Trace | FR-TRL-01, DR-TRL-01, DR-TRL-02, DR-TRL-06, DR-TRL-07, DR-TRL-08, DR-TRL-09, DR-TRL-10, DR-TRL-15, RT-TRL-01, RT-TRL-02, RT-TRL-03, RT-TRL-04, RT-TRL-06, RT-TRL-09, RT-TRL-14, FR-DOM-02, FR-CRB-03, NFR-SEC-04, B8, PLG-9005 |
| Test conditions | TCOND-OBS-15: UPDATE and DELETE are aborted<br>TCOND-OBS-16: exact fields, Live revision, 23 kinds, unknown kind and extra field rejected<br>TCOND-OBS-17: one gap-free chain per Domain, genesis value<br>TCOND-OBS-18: broker and scanner masking, mask error denies |
| Coverage items | 23 event kinds plus one invalid kind; live_revision 7 and 0; 8+8 concurrent writers with 1000 records each; 10000 random secrets; three mask cases (broker, scanner, both) |
| Technique | error guessing; equivalence partitioning; random testing; boundary value analysis |
| Quality characteristic | Security; reliability |
| Level and mode | Unit and integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | `SC-runtime-baseline` Trail; fake Credential Broker; sentinel secrets `TESTSECRET-<name>`; scanner set `pii/v1` |
| Scenario flow | Attack the store with raw SQL; append all kinds and bad records; run 16 concurrent writers; record secrets in input, output and error text and scan the database bytes |
| Pass criteria | No update or delete succeeds; every bad record is rejected and counts as a write failure; each Domain has seq 1 to n with the genesis `prev_hash`; no secret byte is stored |
| Gate | none |
| Cases | TC-OBS-015 to TC-OBS-018 |

### TS-OBS-04 Action Trail: chain verification, query, replay

| Field | Value |
| --- | --- |
| ID | TS-OBS-04 |
| Title | Action Trail: chain verification, query, replay |
| Objective | Show that `trail verify` passes an intact chain and reports the first mismatch with the right kind, that a pinned head detects truncation, and that query and replay behave as specified. |
| Feature set and components | OBS; TRL |
| Trace | FR-TRL-01, DR-TRL-04, DR-TRL-10, DR-TRL-12, DR-TRL-13, DR-TRL-14, RT-TRL-05, RT-TRL-11, RT-TRL-15, NFR-SEC-05, FR-DEC-08, IF-CLI-36, B8, ADR-056, PLG-9037 |
| Test conditions | TCOND-OBS-19: intact chain passes; a tampered payload, hashed field or link is found at its seq<br>TCOND-OBS-20: gap, duplicate, first mismatch, per-Domain isolation<br>TCOND-OBS-21: pinned head detects truncation and tail replacement<br>TCOND-OBS-22: query filters, ordering, limits, paging<br>TCOND-OBS-23: replay match, mismatch, partial inputs |
| Coverage items | tamper points payload, `actor`, `prev_hash`; causes `payload_mismatch`, `hash_mismatch`, `prev_mismatch`, `gap`, `head_mismatch` and the result members `first_mismatch_seq` and `cause`; limit 100 default and 1000; replay modes full and partial; exit codes 0, 1, 2 |
| Technique | requirements-based testing; error guessing; boundary value analysis; metamorphic testing |
| Quality characteristic | Security; reliability; functional suitability |
| Level and mode | Integration; all |
| Priority | P1 (verify), P2 and P3 (replay, query) |
| Environment | ENV-1, ENV-2 |
| Preconditions | Domains `main` (100 records) and `docs` (50 records); database copies for each attack |
| Scenario flow | Verify intact; tamper and verify; delete and verify; pin head, truncate, verify; query with filters; replay a full and a redacted session |
| Pass criteria | `PLG-9037` and exit code 1 at the altered seq; other Domains verify; the first mismatch is reported; query and replay results match the specification |
| Gate | none |
| Cases | TC-OBS-019 to TC-OBS-023 |

### TS-OBS-05 Action Trail: record before act, write failure denies

| Field | Value |
| --- | --- |
| ID | TS-OBS-05 |
| Title | Action Trail: record before act, write failure denies |
| Objective | Show that for Claude the decision record is committed before the answer, that for Codex the pre-call record exists on every path Plugness decides while host events are recorded after execution, and that any write failure gives `deny`. |
| Feature set and components | OBS; TRL (with DEC, ATT, hosts) |
| Trace | FR-TRL-02, FR-DEC-06, DR-TRL-03, DR-TRL-05, DR-TRL-07, DR-TRL-17, RT-TRL-12, RT-TRL-13, NFR-PERF-06, NFR-REL-03, IF-HOST-14, IF-HOST-18, IF-HOST-19, IF-HOST-20, IF-MCP-04, B5, B8, PLG-9005 |
| Test conditions | TCOND-OBS-24: Claude hook order compute, append, return<br>TCOND-OBS-25: the same on the SDK callback path<br>TCOND-OBS-26: a failing store denies in all four modes<br>TCOND-OBS-27: busy timeout 1 s<br>TCOND-OBS-28: Codex approval path pre-call and post-call records<br>TCOND-OBS-29: Codex MCP-only path<br>TCOND-OBS-30: Codex failure paths |
| Coverage items | decisions allow, ask, deny; modes LC/CC, HL/CC, LC/CX, HL/CX; lock hold 500 ms and 3000 ms; pre-call kinds `decision`, `approval_request`, `write_intent`; `host_event` with `post_hoc: true`; gap marker |
| Technique | state transition testing; error guessing; boundary value analysis; scenario testing |
| Quality characteristic | Security; reliability |
| Level and mode | Integration and system; all four modes |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fake Claude host (`payload-map.yaml`), fake Codex App Server, Trail store wrapper that logs order and injects faults (`FP-TRL-DISK`) |
| Scenario flow | Send events and compare order logs; fail the store and decide; hold the write lock; run Codex approval, connector and item events; inject failure at each recording point |
| Pass criteria | The append is committed before every answer; every decision under a failing store is `deny` with reason `trail_write_failed` and no tool runs; a Codex pre-call failure refuses |
| Gate | GATE G0-01 for TC-OBS-024 (plan A hook) and TC-OBS-025 (plan C SDK callback); GATE G0-05 for TC-OBS-028 (plan A), TC-OBS-029 (plan B) and TC-OBS-030 |
| Cases | TC-OBS-024 to TC-OBS-030 |

### TS-OBS-06 Action Trail: payload modes, retention, TrailStore

| Field | Value |
| --- | --- |
| ID | TS-OBS-06 |
| Title | Action Trail: payload modes, retention, TrailStore |
| Objective | Show that payload modes are honored, that retention deletes a body only through an atomic `redaction` record and keeps the chain verifiable, and that a TrailStore adapter must pass the suite. |
| Feature set and components | OBS; TRL |
| Trace | FR-TRL-01, DR-TRL-08, DR-TRL-11, DR-TRL-12, DR-TRL-16, RT-TRL-07, RT-TRL-08, RT-TRL-10, RT-TRL-16, NFR-DATA-04, EI-16, B8, PLG-8408 |
| Test conditions | TCOND-OBS-31: `full`, `redacted`, `hash_only` payloads<br>TCOND-OBS-32: retention boundary, redaction record, failure and kill atomicity, undeclared deletion detected<br>TCOND-OBS-33: store conformance |
| Coverage items | three payload modes; age 364d23h59m59s and 365d1s; failing redaction append; kill; default and stub store |
| Technique | equivalence partitioning; boundary value analysis; fault injection |
| Quality characteristic | Reliability; security; maintainability |
| Level and mode | Integration; all |
| Priority | P2 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Three projects with different `retention.payload`; Domain with 50 records; `plugness backend test` |
| Scenario flow | Record under each mode; run retention at the boundary; inject failure and kill; delete a body without a record; run the store suite |
| Pass criteria | The chain verifies after a valid retention run; an undeclared deletion is detected at its seq; the stub store is not loaded |
| Gate | none |
| Cases | TC-OBS-031 to TC-OBS-033 |

### TS-OBS-07 Agent Control: commands, issuer, order, operator token

| Field | Value |
| --- | --- |
| ID | TS-OBS-07 |
| Title | Agent Control: commands, issuer, order, operator token |
| Objective | Show that exactly five commands exist, that issuer and command are checked against `Project.control.issuers` and `allow` with the role taken from the channel, that a command is written to the Trail and Live Config before it is applied, and that operator operations need the token. |
| Feature set and components | OBS; CTL (with TRL, LIV) |
| Trace | FR-CTL-01, DR-CTL-01, DR-CTL-02, DR-CTL-07, DR-CTL-09, DR-CTL-10, FR-OPS-02, NFR-SEC-07, IF-CLI-10, IF-CLI-31, IF-IPC-08, IF-IPC-12, ADR-019, ADR-026, ADR-055, DR-LIV-18, PLG-9038, PLG-9039, PLG-3111, PLG-9005, PLG-9047, PLG-9048, PLG-9049 |
| Test conditions | TCOND-OBS-34: five valid names, one invalid<br>TCOND-OBS-35: issuer and command matrix, claimed issuer ignored, schema values<br>TCOND-OBS-36: order and fault at each step<br>TCOND-OBS-37: equal results in three paths; token and role |
| Coverage items | 5 commands + `kill`; issuer roles operator, main_agent, agent; configurations with `root` and `kill`; faults at Trail, Live lock, Live replace, kill; codes listed in Trace |
| Technique | equivalence partitioning; decision table testing; state transition testing; metamorphic testing; error guessing |
| Quality characteristic | Security; functional suitability |
| Level and mode | Unit, integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | `SC-control-approvals`; operator token; agent connection with a per-session capability token; daemon |
| Scenario flow | Send each command; vary issuer and configuration; inject faults in the write order; send commands through library, CLI and daemon; call without the token and from an agent connection |
| Pass criteria | Refused commands leave a `control` record with `accepted: false` and no effect; nothing is applied before both writes succeed; the agent role cannot reach operator operations |
| Gate | none |
| Cases | TC-OBS-034 to TC-OBS-037 |

### TS-OBS-08 Agent Control: stop, stopping, confirmation

| Field | Value |
| --- | --- |
| ID | TS-OBS-08 |
| Title | Agent Control: stop, stopping, confirmation |
| Objective | Show that `stop` denies every later decision at once (P1), that the state `stopping` lasts until termination is confirmed and is never turned into `stopped` silently, that the stop flag is irreversible, and that an external write is not undone. |
| Feature set and components | OBS; CTL (with LIV, LDG, hosts) |
| Trace | FR-CTL-02, DR-CTL-03, DR-CTL-08, DR-CTL-11, DR-CTL-12, DR-CTL-15, RT-LIV-23, FR-LIV-02, FR-DLG-03, IF-HOST-23, DR-CTL-14, RT-LDG-09, RS-PROJECT-53, GLO 4.4.20, B1, B5, ADR-055, ADR-057, ADR-085, PLG-9045, PLG-9040 |
| Test conditions | TCOND-OBS-38: deny-all with reason `stopped`; failing host stop; grace period<br>TCOND-OBS-39: `stopping` until confirmation; request and confirmation are separate records<br>TCOND-OBS-40: dropped connection and missing completion<br>TCOND-OBS-41: hook-only inferred confirmation at 60 s<br>TCOND-OBS-42: stop flag cannot be cleared<br>TCOND-OBS-43: unconfirmed write leads to `reconcile` |
| Coverage items | grace 9 s and 10 s; inferred confirmation at 59 s and 60 s; fake host variants delay, drop, never complete, late result; transitions active to stopping to stopped; refused resume, pause and change-class (`CONTROL_BAD_STATE`, `already_stopping`, `already_stopped`) and refused live reset (`LIVE_RELAXATION_REJECTED`) |
| Technique | state transition testing; boundary value analysis; error guessing |
| Quality characteristic | Security; reliability |
| Level and mode | Integration and system; all four modes |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fake host with scripted calls, interrupt flow and delays; Ledger tasks; `write_intent` fixture |
| Scenario flow | Send `stop` into a call stream; poll the state; drop the connection; advance the clock; try to clear the flag; confirm termination with an open write intent |
| Pass criteria | Every decision after `stop` is `deny` (`stopped`); the state is `stopping` until a confirmation event; `control.stop` stays true; the task goes to `reconcile` when a write is unconfirmed |
| Gate | GATE G0-01 for TC-OBS-038 (hook deny-all and native interrupt); GATE G0-05 for TC-OBS-040 (`turn/interrupt`); GATE G0-02 for TC-OBS-041 (Stop or session-end event) |
| Cases | TC-OBS-038 to TC-OBS-043 |

### TS-OBS-09 Agent Control: pause, steer, change-class, state table

| Field | Value |
| --- | --- |
| ID | TS-OBS-09 |
| Title | Agent Control: pause, steer, change-class, state table |
| Objective | Show that `pause` blocks the next turn without interrupting the running one, that `steer` reaches the next input and the re-injection block within its limits, that `change-class` follows the approval grade rules, and that every state and command pair follows the transition table. |
| Feature set and components | OBS; CTL (with ATT, LIV, WKC, CLS) |
| Trace | FR-CTL-02, DR-CTL-04, DR-CTL-05, DR-CTL-06, DR-CTL-11, DR-CTL-13, DR-CTL-14, DR-ATT-10, FR-WKC-01, FR-CLS-02, ADR-036, ADR-083, ADR-084, PLG-9040, PLG-9045 |
| Test conditions | TCOND-OBS-44: pause lets the turn finish; resume restarts<br>TCOND-OBS-45: directive block form, escaping, size 4096, count 8, clear<br>TCOND-OBS-46: model or effort change needs approval; denial and expiry keep the class<br>TCOND-OBS-47: maximum turns may only be reduced; unknown class<br>TCOND-OBS-48: all state and command pairs; repeated commands |
| Coverage items | directive text 4096 and 4097 bytes; 8 and 9 directives; classes `standard`, `deep`, `short`; approval outcomes approved, denied, expired; 17 state and command pairs |
| Technique | state transition testing; boundary value analysis; equivalence partitioning |
| Quality characteristic | Functional suitability; security |
| Level and mode | Integration; all |
| Priority | P2 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fake host session at turn 2 or 3; classes `standard` (20 turns), `deep` (40 turns), `short` (10 turns); Input Shield on |
| Scenario flow | Pause during a turn and resume; steer, compact, and read the re-injection block; send limits; change class with approve, deny, timeout; apply every pair of the transition table |
| Pass criteria | The running turn is not interrupted; the directive form and limits hold; no class change without approval when model or effort differ; refused and repeated commands create no Live revision |
| Gate | GATE G0-03 for TC-OBS-046 (runtime model change) |
| Cases | TC-OBS-044 to TC-OBS-048 |

### TS-OBS-10 Human Attach: requests, decisions, timeout, states

| Field | Value |
| --- | --- |
| ID | TS-OBS-10 |
| Title | Human Attach: requests, decisions, timeout, states |
| Objective | Show that only a final `ask` creates a request, that approve and deny decide it, that an unanswered request expires to deny at its timeout, that the state machine and the single decision race are correct, and that an approval is valid for one request only. |
| Feature set and components | OBS; ATT (with TRL, LIV) |
| Trace | FR-ATT-01, FR-ATT-02, DR-ATT-01, DR-ATT-02, DR-ATT-03, DR-ATT-04, DR-ATT-05, DR-ATT-06, DR-ATT-08, DR-ATT-09, DR-ATT-15, IF-CLI-32, IF-LIB-04, IF-HOST-31, GLO 4.1.13, B1, B5, PLG-9014, PLG-9042, PLG-3106 |
| Test conditions | TCOND-OBS-49: ask creates one pending request with the id `apr-<seq>`<br>TCOND-OBS-50: approve, deny, library callback<br>TCOND-OBS-51: expiry boundary, late decision, free timeout for the next request<br>TCOND-OBS-52: transitions, forbidden transitions, parallel decisions<br>TCOND-OBS-53: one request only; session-wide only by explicit Policy rule |
| Coverage items | rule decisions allow, ask, deny; expiry at 899999 ms and 900000 ms; timeout values 15m, 1m, `soon`; 5 valid and 5 forbidden transitions; 1000 races |
| Technique | equivalence partitioning; boundary value analysis; state transition testing; random testing |
| Quality characteristic | Security; functional suitability |
| Level and mode | Integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Rules allow `Read`, ask `Bash git push`, deny `Bash rm -rf /`; fake clock; operator token; fake Codex offering a session-scope option |
| Scenario flow | Decide calls; approve and deny; advance the clock through expiry; change the timeout; attempt every transition; race decisions; repeat an approved call |
| Pass criteria | One pending request per `ask`; the denial path writes `approval_decision` with the right outcome; late decisions get `PLG-9042`; exactly one winner per race; an approval never covers a second call |
| Gate | none |
| Cases | TC-OBS-049 to TC-OBS-053 |

### TS-OBS-11 Human Attach: authority, notifier, cancellation, grant, residual risk

| Field | Value |
| --- | --- |
| ID | TS-OBS-11 |
| Title | Human Attach: authority, notifier, cancellation, grant, residual risk |
| Objective | Show that only the operator may decide a request, that the Notifier delivers each request (default standard output), that pending requests are cancelled when a session stops, that headless Claude sessions use a one-time grant for the identical retry, and that `doctor` reports the self-approval risk. |
| Feature set and components | OBS; ATT (with CTL, NOT, doctor) |
| Trace | FR-ATT-01, FR-ATT-02, FR-ATT-03, DR-ATT-04, DR-ATT-07, DR-ATT-11, DR-ATT-12, DR-ATT-13, DR-ATT-14, FR-CTL-02, EI-16, EI-24, NFR-SEC-07, NFR-SEC-09, IF-IPC-12, ADR-026, ADR-058, ADR-075, ADR-085, RS-PROJECT-40, RS-PROJECT-54, IR-61, GLO 4.3.20, PLG-9041, PLG-9042, PLG-9043, PLG-3114 |
| Test conditions | TCOND-OBS-54: unknown, decided, and unauthorized callers<br>TCOND-OBS-55: stdout, file, webhook; delivery failure; missing target (`PLG-3114` at the parent `spec.approvals`); target present for stdout (`PLG-3114` at the field)<br>TCOND-OBS-56: `stop` cancels pending requests<br>TCOND-OBS-57: grant for the identical retry, ttl boundary, other digest<br>TCOND-OBS-58: residual-risk check by enforcement level |
| Coverage items | caller classes operator, shell without token, agent with and without token; adapters stdout, file, webhook; grant ttl 599999 ms and 600001 ms (default `10m`); doctor checks 1 to 3 at L2 and L3 |
| Technique | decision table testing; equivalence partitioning; boundary value analysis; state transition testing |
| Quality characteristic | Security |
| Level and mode | Integration; all (grant: HL/CC) |
| Priority | P1 (P2 for notifier and doctor) |
| Environment | ENV-1, ENV-2 |
| Preconditions | Pending requests `apr-30`, `apr-31`; stub webhook; HL/CC fake host with `hooks.timeout: 2s`; Blueprint with `Bash` allowed |
| Scenario flow | Call approve from each caller class; create requests under each notifier; stop a session with pending requests; run the headless ask and retry sequence; run `doctor` on three configurations |
| Pass criteria | Refused callers leave the request pending and write no `approval_decision`; each request is delivered once; a stop cancels all pending requests and issues no grant; a grant is used once and expires; the mark is shown at L1 and L2 |
| Gate | GATE G0-01 for TC-OBS-057 |
| Cases | TC-OBS-054 to TC-OBS-058 |

### TS-OBS-12 Budget Guard: cost, limits, scopes, exhaustion

| Field | Value |
| --- | --- |
| ID | TS-OBS-12 |
| Title | Budget Guard: cost, limits, scopes, exhaustion |
| Objective | Show that cost is integer micro-USD computed as usage times the price table, that a reached limit stops the next turn and new claims, that the four scopes are evaluated with the smallest headroom first, that limit changes follow the grade rules, and that exhaustion is not completion. |
| Feature set and components | OBS; BUD (with LIV, ATT, DSC, LDG, CLS) |
| Trace | FR-BUD-01, FR-BUD-02, FR-BUD-03, FR-FPR-01, FR-DLG-01, FR-DSC-01, DR-BUD-01, DR-BUD-02, DR-BUD-03, DR-BUD-04, DR-BUD-05, DR-BUD-06, DR-BUD-08, DR-BUD-09, DR-BUD-10, DR-BUD-11, DR-BUD-12, DR-BUD-13, DR-BUD-14, DR-BUD-15, RT-CMP-13, RT-CMP-14, ADR-048, RT-CMP-15, RT-CMP-16, RT-CMP-17, RT-CMP-18, RT-CMP-19, RS-BUDGET-13, RS-BUDGET-15, RS-BUDGET-16, RS-BUDGET-17, RS-BUDGET-19, CHK-6016, VT-CNF-22, ADR-036, ADR-037, ADR-077, ADR-079, ADR-080, ADR-082, DR-CTL-04, DR-LIV-17, IF-MCP-19, B5, B9, PLG-9051, PLG-9045, PLG-9046, PLG-9052, PLG-3104, PLG-3105, PLG-3107, PLG-3115, PLG-6016 |
| Test conditions | TCOND-OBS-59: cost vectors, rounding up per token kind and then adding (a vector with two kinds), usage row<br>TCOND-OBS-60: overflow (`budget_overflow`), unpriced model, failed usage write<br>TCOND-OBS-61: limit reached, running turn not interrupted, overrun<br>TCOND-OBS-62: four scopes, tie order, UTC day<br>TCOND-OBS-63: reduction, raise with and without approval, ceiling<br>TCOND-OBS-64: waiting state, `Budget.spec.waiting_timeout`, resume, no completion<br>TCOND-OBS-65: claim gate<br>TCOND-OBS-66: headless pause with cause budget<br>TCOND-OBS-67: delegation budget against headroom<br>TCOND-OBS-68: resource errors; Annex B names (`waiting_timeout`, `pricing.models.<model>.max_output_tokens`), `pricing.version` 64 and 65 characters; price version in the Fingerprint |
| Coverage items | cumulative 999, 1000, 1200 against limit 1000; tokens 1000000 and 1000001 at price 1; one input plus one output token at price 1 (2 per kind, not 1); headroom ties; day boundary `1767311999999` and `1767312000000`; `waiting_timeout` 59m59s and 60m; delegation 799, 800, 801 against 800; error codes listed in Trace |
| Technique | boundary value analysis; decision table testing; random testing; state transition testing; syntax testing; metamorphic testing |
| Quality characteristic | Functional suitability; reliability; security |
| Level and mode | Unit and integration; all (TC-OBS-066 headless) |
| Priority | P1 for cost, limits, scopes, exhaustion; P2 for claim gate, delegation, resource errors |
| Environment | ENV-1, ENV-2 |
| Preconditions | `SC-budget-per-review`; models `m-mid` and `m-tiny`; big-integer reference; fake clock; Dispatcher; `plugness_delegate` |
| Scenario flow | Compute costs; end turns until limits are reached; check scopes; change limits with and without approval; let tasks wait, time out, and resume; try a claim; send a headless prompt; delegate with budgets; validate resources |
| Pass criteria | Costs equal the reference; the next turn is blocked at used greater than or equal to limit; the smallest-headroom scope is named; raises need an approved single-use request and stay within the Project ceiling; exhausted tasks are never `done`; each build error carries its code |
| Gate | GATE G0-01 for TC-OBS-066 |
| Cases | TC-OBS-059 to TC-OBS-068 |

### TS-OBS-13 Budget Guard: unknown usage and the host usage forms

| Field | Value |
| --- | --- |
| ID | TS-OBS-13 |
| Title | Budget Guard: unknown usage and the host usage forms |
| Objective | Show that a turn without usage is recorded as `usage_unknown` with a conservative estimate that is never shown as measured, and that the three ways of obtaining usage (payload, transcript, gateway) give the same cost. |
| Feature set and components | OBS; BUD (with WCH, hosts) |
| Trace | FR-BUD-01, FR-BUD-03, DR-BUD-01, DR-BUD-07, RT-CMP-20, RT-CMP-21, RS-BUDGET-18, IF-HOST-15, B11 |
| Test conditions | TCOND-OBS-69: estimate formula with `bytes_per_token` 2 and rounding per kind, boundary 6000 and 6001 bytes, absent maximum output (constant 16384) and `pricing.models.<model>.max_output_tokens`, display marking<br>TCOND-OBS-70: payload form (plan A)<br>TCOND-OBS-71: transcript form (plan B)<br>TCOND-OBS-72: gateway form (plan C) |
| Coverage items | input bytes 6000 and 6001; `max_output_tokens` default and 4096; usage forms `payload`, `transcript`, gateway, `none` |
| Technique | boundary value analysis; metamorphic testing; equivalence partitioning |
| Quality characteristic | Functional suitability; reliability |
| Level and mode | Unit and integration; LC/CC, HL/CC, LC/CX, HL/CX |
| Priority | P1 for TC-OBS-069; P2 for the usage forms |
| Environment | ENV-1, ENV-2 (ENV-3 and ENV-4 for the real-host checks of the same plans) |
| Preconditions | `fake-claude` usage forms; local gateway; model `m-mid` |
| Scenario flow | End a turn with no usage and read all outputs; end the same measured turn through each usage form |
| Pass criteria | Estimated amounts carry `estimated` in `ledger`, `watch` and `doctor`; a `usage_unknown` record exists; the three forms give 6000 micro-USD for 1000 input and 200 output tokens |
| Gate | GATE G0-03: one case per closure plan (A payload TC-OBS-070, B transcript TC-OBS-071, C gateway TC-OBS-072) |
| Cases | TC-OBS-069 to TC-OBS-072 |

### TS-OBS-14 Live Config: storage, revisions, validation, approval grade

| Field | Value |
| --- | --- |
| ID | TS-OBS-14 |
| Title | Live Config: storage, revisions, validation, approval grade |
| Objective | Show that Live Config is stored per Domain and session with the session value first, that revisions increase by exactly one, that changes are validated against the Live Schema, that a relaxation beyond the start value is rejected, and that an approval-grade increase needs a valid single-use approval. |
| Feature set and components | OBS; LIV (with ATT, TRL) |
| Trace | FR-LIV-01, FR-LIV-02, FR-ATT-02, DR-LIV-01, DR-LIV-02, DR-LIV-03, DR-LIV-08, DR-LIV-11, DR-LIV-12, DR-LIV-16, DR-LIV-17, DR-ATT-10, RT-LIV-01, RT-LIV-02, RT-LIV-03, RT-LIV-07, RT-LIV-08, RT-LIV-10, RT-LIV-11, RT-LIV-12, RS-LIVE-02, RS-LIVE-09, ADR-036, ADR-076, ADR-083, ADR-084, PLG-9044, PLG-9045, PLG-9046, PLG-3106 |
| Test conditions | TCOND-OBS-73: scope files, precedence, file format (`plugness_live`, `values`, `approvals`), key syntax<br>TCOND-OBS-74: one revision counter under concurrency and kill; history line members of Annex E<br>TCOND-OBS-75: immutable and unannotated (`immutable_field`), unknown and wrong type (`schema_invalid`), free<br>TCOND-OBS-76: relaxation boundary and revert<br>TCOND-OBS-77: approval id validity classes |
| Coverage items | start value 10 with 5, 8, 10, 11, 12; 4 writers times 250 changes; approval ids valid, other value, denied, reused, above ceiling; error codes PLG-9044, PLG-9045, PLG-9046, PLG-3106 |
| Technique | equivalence partitioning; boundary value analysis; random testing; decision table testing; syntax testing |
| Quality characteristic | Security; reliability; functional suitability |
| Level and mode | Unit and integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Live Schema from `SC-live-annotations`; Domain `main`; sessions `s-A`, `s-B`; approved and denied requests prepared |
| Scenario flow | Write Domain and session values and read the effective one; run concurrent writers; call `live set` for each field class; walk the relaxation values; run the approval-id cases |
| Pass criteria | Session value beats Domain value; revisions are 1 to n without gap; rejected changes use no revision and carry their code and reason; an approval is consumed by the write and cannot be reused |
| Gate | none |
| Cases | TC-OBS-073 to TC-OBS-077 |

### TS-OBS-15 Live Config: effective value computation

| Field | Value |
| --- | --- |
| ID | TS-OBS-15 |
| Title | Live Config: effective value computation |
| Objective | Show that the effective value follows the merge kind of the field: intersection for sets, union for deny-pattern lists, minimum, maximum, stricter, free and approval rules, and the start value when no override exists. |
| Feature set and components | OBS; LIV |
| Trace | FR-LIV-04, DR-LIV-05, DR-LIV-10, RT-LIV-02, RT-LIV-04, RT-LIV-05, RT-LIV-06, RT-LIV-07, ADR-034 |
| Test conditions | TCOND-OBS-78: `intersect` and `union` vectors<br>TCOND-OBS-79: `min`, `max`, `stricter_policy`, `enum_order`, `bool_strict`; random vectors never looser than start<br>TCOND-OBS-80: `free`, `approval`, no override, no annotation, out-of-range override |
| Coverage items | one vector per row of the computation table (at least two per row); 10000 random vectors per kind |
| Technique | equivalence partitioning; random testing; metamorphic testing |
| Quality characteristic | Security; functional suitability |
| Level and mode | Unit; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Conformance vectors for `tighten`; reference function |
| Scenario flow | Evaluate every vector; run random vectors; write one value through `live set` and read the effective value |
| Pass criteria | The result equals the reference value; no result is looser than the start value; a Live rule with decision `allow` has no effect |
| Gate | none |
| Cases | TC-OBS-078 to TC-OBS-080 |

### TS-OBS-16 Live Config: atomic write, lock, recovery, Windows

| Field | Value |
| --- | --- |
| ID | TS-OBS-16 |
| Title | Live Config: atomic write, lock, recovery, Windows |
| Objective | Show that `live.set` writes atomically under an inter-process lock, that a kill at any step is repaired at the next start without reusing a revision, and that on Windows a write succeeds while another process reads, with a bounded retry. |
| Feature set and components | OBS; LIV (with TRL) |
| Trace | FR-LIV-03, DR-LIV-04, DR-LIV-07, DR-LIV-09, DR-LIV-18, DR-LIV-19, RT-LIV-09, RT-LIV-13, RT-LIV-14, RT-LIV-15, RT-REC-08, NFR-PORT-01, ADR-025, ADR-084, PLG-9047, PLG-9048 |
| Test conditions | TCOND-OBS-81: kill at each of the nine steps; reader sees old or new file only; back-filled history line (`op: recovered`) and `config_change` with `recovered: true`<br>TCOND-OBS-82: lock wait 2 s, dead holder<br>TCOND-OBS-83: Windows replace while reading, bounded retry (plan A)<br>TCOND-OBS-84: pointer file fallback (plan B) |
| Coverage items | kill points temp write, flush, rename, history append, Trail append; lock hold 1500 ms and 3000 ms; reader hold 500 ms and 5 s; 100 writes; retry bound 1.5 s |
| Technique | state transition testing (fault at each step); boundary value analysis; metamorphic testing |
| Quality characteristic | Reliability; portability |
| Level and mode | Integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 (TC-OBS-083 and TC-OBS-084 in ENV-2) |
| Preconditions | Fault points `FP-LIV-RENAME` and one per step; a reader process; a lock holder process |
| Scenario flow | Write while killing the process at each step and restart; hold the lock; write while a reader holds the file open |
| Pass criteria | The target is always the complete old or complete new file; a missing history line is back-filled with a marked `config_change`; the lock is always released; Windows writes succeed within the bound or fail with `PLG-9048` |
| Gate | GATE G0-12: plan A in TC-OBS-083, plan B in TC-OBS-084 |
| Cases | TC-OBS-081 to TC-OBS-084 |

### TS-OBS-17 Live Config: read protocol, corruption, config_change, apply points, access

| Field | Value |
| --- | --- |
| ID | TS-OBS-17 |
| Title | Live Config: read protocol, corruption, config_change, apply points, access |
| Objective | Show that every decision reads Live Config directly with one revision and no file watching, that a corrupt file denies its scope, that a validated change is recorded and takes effect at its apply point on each host, and that Live operations are operator-only. |
| Feature set and components | OBS; LIV (with DEC, TRL, hosts, frontends) |
| Trace | FR-LIV-02, FR-LIV-05, FR-LIV-01, FR-DEC-07, FR-FPR-02, DR-LIV-06, DR-LIV-07, DR-LIV-13, DR-LIV-14, DR-LIV-15, DR-LIV-20, DR-LIV-21, DR-LIV-22, RT-LIV-16, RT-LIV-17, RT-LIV-18, RT-LIV-19, RT-LIV-20, RT-LIV-21, RT-LIV-22, RT-LIV-24, RT-FPR-07, NFR-SEC-01, IF-CLI-30, IF-MCP-01, YF-TLS-13, B11, PLG-9004, PLG-9044, PLG-9049, PLG-9050 |
| Test conditions | TCOND-OBS-85: no watcher API; cache validation; one revision per decision; re-read bound 3<br>TCOND-OBS-86: corruption causes and scopes of denial; rebuild from history<br>TCOND-OBS-87: one `config_change` per change with `revision`, `scope`, `keys`, `before_digest`, `after_digest`, `approval_id`, `recovered`; P1 to P4<br>TCOND-OBS-88: Codex resume refusal gives a new thread<br>TCOND-OBS-89: operator token, no agent tool, ended session<br>TCOND-OBS-90: exported schema annotations |
| Coverage items | corruption causes (a) to (g); apply points P1, P2, P3, P4; headless P2; 5 sampled immutable fields; schema of two frontends |
| Technique | random testing; equivalence partitioning; state transition testing; error guessing; metamorphic testing |
| Quality characteristic | Security; reliability; compatibility |
| Level and mode | Unit, integration, system; all |
| Priority | P1 (TC-OBS-085, 086, 089), P2 (the others) |
| Environment | ENV-1, ENV-2 |
| Preconditions | Domain `main` with sessions; intact `history.jsonl`; fake Claude headless host; fake Codex that refuses option changes; both frontends |
| Scenario flow | Scan the source and race a writer against decisions; corrupt files and decide; make changes of each apply point; refuse a Codex resume; call Live operations without the token; export and compare schemas |
| Pass criteria | `deny` with `live_corrupt` in the affected scope, also where the rule says allow; each change applies at its point and is recorded once; Live operations are not agent tools |
| Gate | GATE G0-01 for TC-OBS-087 (headless step); GATE G0-05 for TC-OBS-088 |
| Cases | TC-OBS-085 to TC-OBS-090 |

### TS-OBS-18 Run Fingerprint

| Field | Value |
| --- | --- |
| ID | TS-OBS-18 |
| Title | Run Fingerprint |
| Objective | Show that every session has one Fingerprint with all specified fields, that its hash is canonical and independent of item order, that any changed input changes the hash, that a headless session records it at the first hook call, and that the host version range is enforced. |
| Feature set and components | OBS; FPR (with SES, BUD, GLD, Reader) |
| Trace | FR-FPR-01, FR-FPR-02, FR-GLD-05, FR-SES-03, FR-SES-04, FR-HST-01, FR-HST-12, FR-RDR-01, DR-FPR-01, DR-FPR-02, DR-FPR-03, DR-FPR-04, DR-FPR-05, DR-FPR-06, DR-FPR-07, DR-FPR-08, DR-FPR-09, DR-FPR-10, DR-FPR-11, DR-BUD-03, DR-TRL-07, DR-TRL-09, RT-FPR-01, RT-FPR-02, RT-FPR-03, RT-FPR-04, RT-FPR-05, RT-FPR-06, NFR-DC-02, IF-HOST-09, IF-HOST-41, IF-HOST-45, B6, PLG-9060, PLG-7004 |
| Test conditions | TCOND-OBS-91: all fields, `none` and `null` rules, extra field rejected<br>TCOND-OBS-92: each of seven required items missing stops start<br>TCOND-OBS-93: canonical hash, 1000 permutations, forbidden members<br>TCOND-OBS-94: equal runs equal hash; each input change changes it; session id forms<br>TCOND-OBS-95: headless first-call record and write failure<br>TCOND-OBS-96: `launched_by` and unmanaged sessions<br>TCOND-OBS-97: host version boundaries<br>TCOND-OBS-98: immutability, diff, `run_config` |
| Coverage items | 22 fields; seven required items removed one by one; 100 vectors times 1000 permutations in five bindings; six changed inputs; versions 0.9.9, 1.0.0, 1.9.9, 2.0.0 against the range; error codes PLG-9060, PLG-7004 |
| Technique | equivalence partitioning; metamorphic testing; boundary value analysis; scenario testing |
| Quality characteristic | Reliability; functional suitability; portability |
| Level and mode | Unit, integration, system; all (TC-OBS-095 headless) |
| Priority | P1 (fields, hash, first call), P2 (range, diff) |
| Environment | ENV-1, ENV-2 |
| Preconditions | `SC-runtime-baseline`, `SC-golden-image`, `conformance/fingerprint/vectors.json`; fake hosts with settable `--version` |
| Scenario flow | Build the Fingerprint for full and headless sessions; remove items; hash permutations in five bindings; change inputs; vary host versions; try to rewrite and diff |
| Pass criteria | The Fingerprint has exactly the specified fields; the hash form is `sha256:` plus 64 lowercase hex digits and is equal in all bindings; the first headless call finds the file and the `session_start` record before the answer; start stops with `PLG-9060` when an item is missing |
| Gate | GATE G0-01 for TC-OBS-095; GATE G0-06 for TC-OBS-097 |
| Cases | TC-OBS-091 to TC-OBS-098 |

### TS-OBS-19 Stopped tasks in the Ledger and exit codes of operator commands

| Field | Value |
| --- | --- |
| ID | TS-OBS-19 |
| Title | Stopped tasks in the Ledger and exit codes of operator commands |
| Objective | Show that a Ledger event that would wake a stopped task is rejected with `transition_rejected` and cause `stopped` without a Trail record, and that rejected, refused, unknown and absent operator commands exit with 3, 3, 2 and 1. |
| Feature set and components | OBS; CTL (with LDG, LIV, CLI) |
| Trace | DR-CTL-12, DR-CTL-01, DR-CTL-07, DR-LIV-03, RT-LDG-09, DR-LDG-06, IF-CLI-30, IF-CLI-31, ADR-052, ADR-055, ADR-057, ADR-076, PLG-9058, PLG-9012 |
| Test conditions | TCOND-OBS-99: cause `stopped` is returned, not recorded, and changes no row<br>TCOND-OBS-100: exit code by outcome class |
| Coverage items | cause `stopped` against the four recorded causes; exit codes 3, 2, 1, 0 for ten commands |
| Technique | state transition testing; decision table testing |
| Quality characteristic | Security; functional suitability |
| Level and mode | Integration; all |
| Priority | P1 (Ledger), P2 (exit codes) |
| Environment | ENV-1, ENV-2 |
| Preconditions | Task `t-1` in `waiting(approval)` with the stop flag set; active session `s-A`; ended session `s-E`; operator token |
| Scenario flow | Send a wake-up event to a stopped task; run ten operator commands and record exit codes |
| Pass criteria | The rejected transition names cause `stopped` and leaves Trail and row unchanged; each command exits with the code of its outcome class |
| Gate | none |
| Cases | TC-OBS-099 to TC-OBS-100 |

### TS-OBS-20 Project parameters of Agent Control and Human Attach: stop grace and grant lifetime

| Field | Value |
| --- | --- |
| ID | TS-OBS-20 |
| Title | Project parameters of Agent Control and Human Attach: stop grace and grant lifetime |
| Objective | Show that `Project.spec.control.stop_grace` (default `10s`, immutable, P4) is the time between a stop request and the forced end of a Plugness-started process group, and that `Project.spec.approvals.grant_ttl` (default `10m`, free, P1) is the life of the one-time grant for a retried headless call, that the grant is consumed by the first matching call, and that an unused grant expires. |
| Feature set and components | OBS; CTL, ATT (with LIV) |
| Trace | DR-CTL-03, DR-ATT-11, RS-PROJECT-53, RS-PROJECT-54, FR-CTL-02, FR-ATT-01, FR-ATT-02, IF-HOST-23, ADR-029, ADR-076, ADR-085, PLG-9044, PLG-3106, PLG-3107 |
| Test conditions | TCOND-OBS-101: stop grace default, forced end, immutable<br>TCOND-OBS-102: configured stop grace, zero value, unmanaged host<br>TCOND-OBS-103: grant lifetime default, free field, expiry<br>TCOND-OBS-104: single use and match key of the grant |
| Coverage items | stop grace 9999 ms, 10000 ms, 2999 ms, 3000 ms; grant lifetime 599999 ms, 600001 ms, 59999 ms, 60001 ms; values `0s` and integer `3`; match key parts session, tool, digest, rule |
| Technique | boundary value analysis; equivalence partitioning; decision table testing |
| Quality characteristic | Security; functional suitability |
| Level and mode | Integration; HL/CC |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | HL/CC fake host started by the Plugness wrapper; operator token; rules ask `Bash git push` and ask `Bash git tag` |
| Scenario flow | Stop a session and read the process group at the grace boundary; approve a request and retry at the lifetime boundary; change the lifetime through `live set`; race two retries |
| Pass criteria | The forced end happens at the grace and not before; `stop_grace` cannot be changed live; the grant lives for `grant_ttl`, is consumed once, and expires without a state change |
| Gate | GATE G0-01 |
| Cases | TC-OBS-101 to TC-OBS-104 |

### TS-OBS-21 Names, defaults and records fixed by decisions ADR-074 to ADR-084

| Field | Value |
| --- | --- |
| ID | TS-OBS-21 |
| Title | Names, defaults and records fixed by decisions ADR-074 to ADR-084 |
| Objective | Show that the OTLP export names and defaults, the wait deadlines of `waiting(input)` and `waiting(budget_exhausted)`, the single Live key form, and the failure reason of a resume without a session ID are the canonical values of the annexes. |
| Feature set and components | OBS; WCH, LDG, LIV, SES |
| Trace | RT-LDG-08, RT-LDG-23, RT-LDG-24, RT-LDG-32, DR-BUD-11, DR-WCH-03, DR-LIV-16, DR-INS-07, DR-SVL-01, RT-SES-24, DR-RCH-04, DR-RCH-05, RT-CMP-22, RT-CMP-25, RS-CACHE-05, RS-WATCH-05, RS-LIVE-09, ADR-074, ADR-075, ADR-076, ADR-078, ADR-079, ADR-081, ADR-083, ADR-084 |
| Test conditions | TCOND-OBS-105: OTLP names, defaults, grades<br>TCOND-OBS-106: deadlines of the two wait reasons<br>TCOND-OBS-107: Live key form and its use in file, history and Trail<br>TCOND-OBS-108: resume without session ID<br>TCOND-OBS-109: cache time to live default `1h` and free at P3; cache key keeps inner white space |
| Coverage items | first batch at 59999 ms and 60000 ms; deadlines 899999, 900000, 3599999, 3600000 ms; three old key forms; reasons `resume_failed` and `no_session_id`; cache lookups at 3599999 ms and 3600001 ms; inner double space against single space |
| Technique | equivalence partitioning; boundary value analysis; syntax testing; error guessing |
| Quality characteristic | Functional suitability |
| Level and mode | Integration; all |
| Priority | P1 (deadlines, key form), P2 (OTLP names, resume) |
| Environment | ENV-1, ENV-2 |
| Preconditions | Stub collector; fake clock; Domain `main`; tasks in `waiting` |
| Scenario flow | Validate OTLP variants; run the sweeper at the boundaries; set Live keys in the canonical and old forms; resume without a stored session ID |
| Pass criteria | Names and defaults are those of Annex B; the deadlines are `clock + Project.spec.approvals.timeout` and `clock + Budget.spec.waiting_timeout`; old key forms are rejected with `schema_invalid`; a resume without a session ID fails with `resume_failed` |
| Gate | none |
| Cases | TC-OBS-105 to TC-OBS-109 |

## Coverage summary

| Requirement family | Scenarios |
| --- | --- |
| FR-WCH-01, FR-WCH-02, DR-WCH-01 to DR-WCH-11, EI-15, RS-WATCH-*, ADR-058, ADR-059, ADR-075 | TS-OBS-01, TS-OBS-02, TS-OBS-21 |
| FR-TRL-01, FR-TRL-02, DR-TRL-01 to DR-TRL-17, RT-TRL-01 to RT-TRL-16, NFR-SEC-05, NFR-DATA-04, ADR-056, ADR-065 | TS-OBS-03, TS-OBS-04, TS-OBS-05, TS-OBS-06 |
| FR-CTL-01, FR-CTL-02, DR-CTL-01 to DR-CTL-15, RS-PROJECT-53, ADR-019, ADR-055, ADR-057, ADR-085 | TS-OBS-07, TS-OBS-08, TS-OBS-09, TS-OBS-19, TS-OBS-20 |
| FR-ATT-01, FR-ATT-02, FR-ATT-03, DR-ATT-01 to DR-ATT-15, RS-PROJECT-54, ADR-026, ADR-085 | TS-OBS-10, TS-OBS-11, TS-OBS-20 |
| FR-BUD-01, FR-BUD-02, FR-BUD-03, DR-BUD-01 to DR-BUD-15, RT-CMP-13 to RT-CMP-21, RT-LDG-08, RT-LDG-24, RT-LDG-32, RS-BUDGET-13 to RS-BUDGET-19, CHK-6016, ADR-037, ADR-048, ADR-077, ADR-079, ADR-080 | TS-OBS-12, TS-OBS-13, TS-OBS-21 |
| FR-LIV-01 to FR-LIV-05, DR-LIV-01 to DR-LIV-22, RT-LIV-01 to RT-LIV-24, RS-LIVE-09, ADR-025, ADR-034, ADR-036, ADR-055, ADR-057, ADR-076, ADR-083, ADR-084 | TS-OBS-14, TS-OBS-15, TS-OBS-16, TS-OBS-17, TS-OBS-21 |
| FR-FPR-01, FR-FPR-02, DR-FPR-01 to DR-FPR-11, RT-FPR-01 to RT-FPR-07 | TS-OBS-18 (RT-FPR-07 also TS-OBS-17) |
| CHK-6022, PLG-4007, PLG-6029, PLG-6022, PLG-3104, PLG-3105, PLG-3106, PLG-3107, PLG-3111, PLG-3114, PLG-3115, PLG-6016 | TS-OBS-01, TS-OBS-02, TS-OBS-07, TS-OBS-11, TS-OBS-12, TS-OBS-14, TS-OBS-20, TS-OBS-21 |
| DR-INS-07, DR-SVL-01, RT-SES-24, RT-LDG-23, ADR-074 | TS-OBS-21 |
| DR-RCH-04, DR-RCH-05, RS-CACHE-05, RT-CMP-22, RT-CMP-25, ADR-078, ADR-081 | TS-OBS-21 |
| PLG-9004, PLG-9005, PLG-9012, PLG-9014, PLG-9037 to PLG-9052, PLG-9058, PLG-9060, PLG-7004, PLG-8408 | TS-OBS-02, TS-OBS-03 to TS-OBS-11, TS-OBS-12, TS-OBS-14, TS-OBS-16, TS-OBS-17, TS-OBS-18, TS-OBS-19 |

ADR-048 resolved the rule for a model absent from the price table (highest table price, `estimated: true`); TC-OBS-060 asserts it. ADR-080 fixes the cost rounding (per token kind, then added); TC-OBS-059 and TC-OBS-069 assert it.
