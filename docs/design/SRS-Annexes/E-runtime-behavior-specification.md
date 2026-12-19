# Annex E - Runtime Behavior Specification

Document ID: PLG-SRS-E. Parent: `Implement/docs/design/SRS.md`. Conventions: `Implement/docs/design/SRS-Annexes/00-conventions.md`.

This annex refines SRS Sections 3.2.7 (Session Lifecycle and Decision Pipeline), 3.2.13 (Live Config and Run Fingerprint), 3.2.15 (Delegation), 3.4 (Logical Database) and 3.6 (Reliability), and Appendix B. It states the runtime behavior of the Plugness core at implementation-requirement level. It does not repeat component-level acceptance criteria that belong to Annexes A1-A3, the IR and error catalog of Annex B, or the interfaces of Annex C. It links to them.

## 0 Reading Guide

### 0.1 ID areas

| Area | Section | Subject |
| --- | --- | --- |
| SES | 2 | Session start steps, failure handling, headless attach |
| DEC | 3 | Decision algorithm |
| LIV | 4 | Live Config |
| TRN | 5 | Turn loop |
| LDG | 6 | Task Ledger |
| DLG | 7 | Delegation lifecycle |
| REC | 8 | Recovery and idempotency |
| TRL | 9 | Action Trail |
| FPR | 10 | Run Fingerprint |
| CMP | 11 | Calculation rules (Dispatcher, Scaler, Budget Guard, Result Cache) |
| INS | 12 | Context and instruction rules |
| DAT | 13 | Data dictionary |

### 0.2 Columns and tags

Requirement tables use the columns: ID, Requirement, Parameters / Defaults, Failure behavior, Verification (method code, then `Given/When/Then`), Source, Parent, Pri, MS. "Source" gives `Baseline` (the design baseline, Annex G) or `PROPOSED: <rationale>`. `PROPOSED` marks text written beyond the original baseline. It is accepted by ADR-031 and is kept as a provenance mark; it does not mean pending. Every `PROPOSED` item that changes a design-document rule is listed in "Issues Found" (Section 15).

Numbers marked `[PD-En]` are defaults chosen so that the requirement can be implemented and tested now. They are provisional defaults (ADR-028), reviewed against the measurement named in "Issues Found". A default stays in force until it is changed through a documented decision.

The mode applicability of the runtime rules is the same in all four modes (`all: core`), except where a requirement names a host-specific apply mechanism. Host-specific mechanisms are given as requirements on the Plugness adapter. Host-side facts are tagged `[UNVERIFIED:G0-nn]` (SRS Appendix B.2).

### 0.3 Common definitions

| Term | Definition |
| --- | --- |
| `clock` | An `int64` count of milliseconds since 1970-01-01T00:00:00Z (UTC). Read by the caller, never by pure functions. |
| `digest(x)` | Lowercase hex of SHA-256 over the RFC 8785 canonical JSON of `x` (UTF-8). |
| `domain` | The Agent Domain ID. Every persistent row and every file scope carries it (AC-DOM-2). |
| Reason code | A lowercase snake_case token (or `rule:<id>`, `extension:<name>`) stored in `reason`. Reason codes in this annex are normative strings. |
| `PLG-9xxx` | Runtime error range (SRS Appendix C). The numbers are allocated by the Annex B error catalog (sections 7.6.9 and 7.6.10). This annex gives the symbolic reason and the code. |
| Terminal state | `done`, `failed`, `cancelled`. |
| Writer transaction | A SQLite `BEGIN IMMEDIATE` transaction in WAL mode. |

Time columns in SQLite are `INTEGER` `clock` values (UTC milliseconds). Durations are `INTEGER` milliseconds in storage and Go/Rust-style strings (`2s`, `10m`) only in YAML.

## 1 Scope Decisions Carried From the Sources

1. The state machine of the Ledger is immutable (AC-LDG-1). Section 6 lists the 18 transitions of the baseline as sourced transitions `T01-T18`. Seven more transitions `T19-T25` are needed by other baseline rules (failure per start step, cancel and termination, failure recovery, the time limit, the retry limit) and are tagged `PROPOSED`. They are accepted (ADR-018, ISS-E-01).
2. The decision function is pure (AC-POL-8). Everything it needs, including extension answers, the clock, and the Shield flag, arrives as input.
3. Writes to the Trail precede every action they describe (D6).
4. Live Config can tighten but never relax the start values (AC-LIV-5, AC-LIV-8).

## 2 Session Start (SES)

Parent requirements: FR-SES-01 to FR-SES-04. Milestone M2 (steps 1-15), M4 where Live Config is involved.

### 2.1 Step table (normative)

Notation: `snap` = start snapshot. `fail(S, R)` = the task goes to state S with reason R.

| # | Step | Inputs | Actions | Success output | Failure behavior (task state/reason; cleanup; code range) | Idempotency | Headless attach variant (Section 2.1, headless start) |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | Check snapshot, Blueprint, Domain | `domain` (required), `blueprint` name, `brief` input, snapshot ID or `latest` | Load `snapshots/<id>.json`; recompute the SHA-256 of its canonical JSON and compare with the ID; check that `domain` exists in `plugness.yaml`; check that the Blueprint exists in the snapshot and lists `domain` in its `domains`; check that the snapshot is not stale (ADR-012); validate the Brief values, including `base_commit` (ADR-035) | Verified `snap`, Blueprint, Domain handles | No task is created. Return error. Nothing to clean. PLG-9002 (snapshot missing or invalid), PLG-4004 (Domain not declared: AC-DOM-1), PLG-4001 (Blueprint not found), PLG-9003 (snapshot stale) | Read only. Repeating gives the same result for the same snapshot ID | Same. Missing Domain: use `Project` default Domain; if none, deny every call (AC-DOM-6) |
| 2 | Compute plan from capability manifest | `snap`, host name, `hosts/<host>.yaml` manifest | Run the same code as `plan`: per component, required level vs achievable level and the mechanism name; list files to generate | Plan object (mechanism per component, required and achievable level) | As step 1: no task. PLG-7001 (capability check) when a required control has no mechanism | Pure function of (`snap`, manifest). Deterministic | Same |
| 3 | Measure enforcement level (D11) | Plan, Blueprint `requires` levels | Run the probe set of `doctor --probe` for the controls the Blueprint requires, or reuse a measurement whose key matches (host binary version, manifest version, config digest) and whose age is within `session.probe_max_age`; compare measured vs required level; on success create the task row if none exists (`state=queued`, `origin=plugness`) | Measured levels `{control: level}`; task row in `queued` | No task is created (nothing to roll back). Measured < required: refuse the start. PLG-7002 | A reused measurement is valid only for an identical key. A task row is created at most once per `task_id` (insert-if-absent) | Same, except: when the measured level is lower than required, every later hook call is denied (X-04) and the Trail records one `session_start` with `outcome: refused` |
| 4 | Compute Run Fingerprint | Snapshot ID, Blueprint hash, host `--version`, driver version, measured levels, extension code hashes, Live revision, price table version, scanner version, Knowledge index version, workcell mode (planned) | Build the Fingerprint object, including `brief_hash` = SHA-256 of the canonical JSON of the Brief template hash and the Brief values (ADR-035), and compute its digest (Section 10) | Fingerprint JSON and `fp` digest. The session ID is derived here (RT-FPR-06) | Task stays `queued`. PLG-9060; the failure reason is `fingerprint_failed`. No cleanup | Pure for identical inputs | Runs at first hook call. Fields not known to Plugness are null: `workcell: none`, `launched_by: host` |
| 5 | Claim the task | `task_id`, worker identity, lease length, concurrency limit, budget headroom | In one writer transaction: `UPDATE tasks SET state='claimed', lease_owner=?, lease_expires=? WHERE domain=? AND task_id=? AND state='queued'`; proceed only if 1 row is affected; check concurrency and budget first (T01); write `state_transition` to the Trail in the same transaction | `claimed` task, lease | Affected rows = 0, or concurrency/budget gate closed: task stays `queued`. PLG-9061. Another worker may hold it. No cleanup | The conditional update makes a repeated claim by another worker fail. Repeating by the same owner while `claimed` and unexpired returns success without change | Skipped. The task is created directly in `running` with `origin: host` (see RT-SES-21) |
| 6 | Create the Workcell | Domain, `task_id`, `base_commit` (from the Brief values validated at step 1, ADR-035), Workcell root | Path `{workcell_root}/{domain}/{task_id}`; git worktree, or directory copy when the target is not a git repository; validate path (no `..`, no link or junction, no reserved name, length) | Workcell path, mode, base commit | `fail(failed, setup_failed)` via T19. Release resources in reverse order. PLG-8401 | If the path exists with the same `task_id` and base commit it is reused (resume); a different base commit is an error | Skipped. Fingerprint records `workcell: none` |
| 7 | Render and validate the Brief | Brief template, variables, Blueprint | Render with the fixed template engine (conditionals and loops only); check required fields `task_id`, `goal`, `done_criteria`, `base_commit`; save to session record and `sessions/<id>/brief.md` | Immutable rendered Brief and its digest | `fail(failed, setup_failed)` via T19; release the Workcell. PLG-8407 | Rendering is deterministic. The saved Brief is never overwritten (create-new, fail if exists with a different digest) | Skipped. The host owns the prompt. Brief is injected through the session-start event if available `[UNVERIFIED:G0-02]` |
| 8 | Start proxy, gateway, broker | Egress, Connector, Secret mapping from the Blueprint | Start the per-session Egress Proxy (when `web: on`); the connector gateway; the Credential Broker; write proxy address into the session environment allow-list | Listening endpoints and the session environment | `fail(failed, setup_failed)` via T19; stop started services in reverse order, then the Workcell. PLG-8405 | Services are named by session ID; a restart with the same ID reuses the endpoint if alive | Skipped for services the host launcher already started; otherwise started by the daemon at attach |
| 9 | Start the host | Driver, Blueprint host options, Workcell, session config dir, `PLUGNESS_SESSION` | Driver spawns the host process with Plugness-generated options; records an `attempts` row (`started`) | Host process handle, host session ID | `fail(failed, host_start_failed)` via T19; kill the host process, then step 6-8 cleanup. PLG-8404 | A new `attempts` row per start. The host session ID is stored for resume (AC-SVL-1) | Skipped. The host already started; the hook call carries the host session ID |
| 10 | Receive the loaded tool list | Host response | Driver reads the list of tools the host actually loaded | Tool list (names) | If the host gives no list within `session.toolcheck_timeout`: `fail(failed, host_start_failed)`; same cleanup as step 9 | Read only | Obtained from the host if the event exists; else step 11 runs at first `PreToolUse` against the Tool Port (AC-TPT-5) |
| 11 | Compare with the Blueprint | Loaded tool list, Blueprint Tool Port | Exact set comparison (names); any extra or missing tool is a mismatch | Match flag | `fail(failed, tool_mismatch)` via T19; kill host; cleanup. The difference is stored in the `host_event` payload. PLG-8403 | Deterministic | Mismatch makes the hook deny the tool call (reason `not_in_port`) |
| 12 | Move to `running` | `claimed` task, valid lease | T02 | `running` task, `attempts.started` set | The transition is rejected if the lease is lost or expired: kill host, cleanup, task per RT-REC-03. PLG-9062 | Repeat on `running` is a no-op | Task is inserted as `running`, `origin: host`, in one transaction with its `attempts` row |
| 13 | Run turns | TurnPlan | Turn loop (Section 5) | Turn results, usage | Section 5 and Section 8 | Per turn | Host drives turns; Plugness decides per hook event |
| 14 | Output Check then Output Shield | Completion report, Workcell diff, artifacts | `T06` (`running -> checking`); run Output Check (`pass`, `fail`, `error`); then Output Shield on the delivery set | Check result and Shield result linked to the artifact version | `fail` with retries left: T07. `fail` at the retry limit: T09. `error`: RT-LDG-39 (bounded re-run, then `failed(check_error)`). Shield violation blocks Delivery and counts as `fail` (RT-SES-16) | Re-running a check on the same artifact version gives a new `check_result` record with the same version link | `Stop` hook runs the same logic; for Codex headless, the end of the turn triggers it; an earlier `plugness_report_done` is only recorded |
| 15 | Store artifacts, clean Workcell, final state | Passing artifacts, diff | Write artifacts to the Artifact Store (immutable, checksum); store the Workcell diff; then, when the task is terminal, remove the Workcell only if the diff is stored (AC-WCL-4); while the task is `checking` or `waiting` the Workcell is kept (ADR-024); write `session_end`; set the final state | Artifacts, `session_end`, state | Diff or artifact write failure: the Workcell is kept, `session_end.outcome=cleanup_failed`, task stays `checking` (or the pre-state) and an operator alert is raised. PLG-9063 | Keys are write-once; a retry writes `@v2` only when content differs | Workcell is not removed (none). Artifacts stored from the host Workcell path if `report_done` named one |

### 2.2 Requirements

| ID | Requirement | Parameters / Defaults | Failure behavior | Verification | Source | Parent | Pri | MS |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| RT-SES-01 | The core shall execute the 15 steps of Section 2.1 in the given order, and shall not start step n+1 until step n has returned success. | - | A failing step ends the start with the behavior in Section 2.1 | E: Given a fake host and a failing step n for each n in 1-12 When session.run is called Then steps n+1 to 15 are not invoked (call log) and the end state equals the table row | Baseline | FR-SES-01 | M | M2 |
| RT-SES-02 | Step 1 shall verify the snapshot digest, the Domain, and the Blueprint, and shall create no task when it fails. | Snapshot digest = filename ID | Error PLG-9002 (snapshot), PLG-4004 (Domain), or PLG-4001 (Blueprint); no `tasks` row | U: Given a snapshot file with one changed byte When step 1 runs Then it returns the snapshot-invalid error and `tasks` has no new row | Baseline; AC-DOM-1 | FR-SES-01 | M | M2 |
| RT-SES-03 | Step 2 shall compute the plan from the host capability manifest using the code of `plan`, and shall fail with PLG-7001 when a control the Blueprint requires has no mechanism. | - | PLG-7001; no task | U: Given a Blueprint requiring L3 egress and a manifest without a mechanism When step 2 runs Then PLG-7001 is returned and the plan lists the control as unavailable | Baseline; SRS Appendix B.1 | FR-SES-01 | M | M2 |
| RT-SES-04 | Step 3 shall measure the enforcement level of every control the Blueprint requires and shall refuse the start when a measured level is below its required level. | `session.probe_max_age`: 15m `[PD-E01]` | PLG-7002; no task | E: Given a fake host that lets a forbidden write through When step 3 runs Then the start is refused and no task exists | D11; AC-EGR-3, AC-FNC-3 | FR-SES-01 | M | M2 |
| RT-SES-05 | At the end of a successful step 3 the core shall create the task row with `state=queued` if the caller did not supply an existing `task_id`. | `origin=plugness`, `attempt_count=0`, `contract_version=1`, `epoch` per RT-LDG-33 | A failure to insert is error PLG-9064 and the start ends | U: Given no task_id When step 3 succeeds Then exactly one `queued` row exists | PROPOSED: the baseline implies a queued task exists after step 3 but does not say who creates it | FR-SES-01 | M | M2 |
| RT-SES-06 | Step 4 shall compute the Run Fingerprint (Section 10), including `brief_hash` (ADR-035), and shall leave the task in `queued` when it fails. | - | reason `fingerprint_failed`; PLG-9060 | U: Given an unreadable host binary When step 4 runs Then the task is still `queued` | Baseline | FR-SES-01 | M | M2 |
| RT-SES-07 | Step 5 shall claim the task with one conditional update whose affected-row count is the success test, and shall record the transition in the same transaction. | Lease length `Operations.dispatch.lease` (default `10m` `[PD-E02]`) | Zero rows: task unchanged, PLG-9061 | P: Given N workers claiming one queued task concurrently When all run Then exactly one succeeds and the other N-1 fail | Baseline; AC-DSC-1 | FR-SES-01, FR-DSC-01 | M | M2 |
| RT-SES-08 | Step 6 shall create the Workcell at `{workcell_root}/{domain}/{task_id}` and shall set `failed(setup_failed)` through T19 when it fails. | Mode `worktree` or `copy` | Reverse-order cleanup; PLG-8401 | F: Given the Workcell root is read-only When step 6 runs Then the task is `failed(setup_failed)` and no directory remains | Baseline; AC-WCL-1..3 | FR-SES-02 | M | M2 |
| RT-SES-09 | Step 7 shall render the Brief with the fixed template, shall validate `task_id`, `goal`, `done_criteria`, `base_commit` (the value that step 1 validated and step 6 used), and shall save the result as an immutable file and session-record entry. | File `sessions/<id>/brief.md` | `failed(setup_failed)`; Workcell released | U: Given a Brief without `goal` When step 7 runs Then rendering fails and the task is `failed(setup_failed)` | Baseline; AC-BRF-1..4 | FR-SES-02 | M | M2 |
| RT-SES-10 | Step 8 shall start the Egress Proxy, connector gateway, and Credential Broker, and shall stop already-started services in reverse order when one fails. | Start order: broker, gateway, proxy; stop order: proxy, gateway, broker | `failed(setup_failed)`; PLG-8405 | F: Given the proxy port is taken When step 8 runs Then the gateway and broker are stopped and the Workcell is removed | Baseline | FR-SES-02 | M | M5 |
| RT-SES-11 | Step 9 shall start the host with Plugness-generated options and shall kill the host process and release steps 6-8 when it fails. | - | `failed(host_start_failed)`; PLG-8404 | E: Given a fake host that exits at start When step 9 runs Then the task is `failed(host_start_failed)` and no process remains | Baseline | FR-SES-02 | M | M2 |
| RT-SES-12 | Step 10 shall obtain the list of tools that the host actually loaded within `session.toolcheck_timeout`. | `session.toolcheck_timeout`: 10s `[PD-E03]` | `failed(host_start_failed)` | E: Given a fake host that sends no list When 10 s pass Then the task is `failed(host_start_failed)` | Baseline; AC-TPT-2 | FR-SES-01 | M | M2 |
| RT-SES-13 | Step 11 shall compare the loaded tool list with the Blueprint Tool Port by exact set equality, and shall fail the start with `tool_mismatch` on any difference. | Compare names, case-sensitive | `failed(tool_mismatch)`; difference saved in a `host_event` record | E: Given a host that loads one extra tool When step 11 runs Then the task is `failed(tool_mismatch)` and the record lists the extra tool | AC-TPT-2; Baseline | FR-SES-02 | M | M2 |
| RT-SES-14 | Step 12 shall execute T02 only if the caller still holds an unexpired lease for the task. | - | Rejected: kill host; cleanup; RT-REC-03 | F: Given a lease that expired between step 5 and 12 When step 12 runs Then T02 is rejected and the host is killed | Baseline | FR-SES-01 | M | M2 |
| RT-SES-15 | Step 13 shall run the turn loop of Section 5, and a failure in step 13 or later shall be handled by Section 6 and Section 8. | - | See Section 8 | E: Given a host crash in turn 2 When the loop runs Then RT-REC-03 applies | Baseline | FR-SES-01 | M | M2 |
| RT-SES-16 | Step 14 shall run Output Check first and Output Shield second, and an Output Shield violation shall block Delivery and be treated as an Output Check `fail`. | Shield after Check | `checking -> running` (retries left) or `failed(check_failed)` | E: Given a diff that touches a path outside the allowed paths When step 14 runs Then Delivery is blocked and the Trail has a `shield` record | Baseline; AC-OSH-3, AC-OSH-4; PROPOSED: Shield failure handling is not stated | FR-SES-01 | M | M2 |
| RT-SES-17 | Step 15 shall store the artifacts and the Workcell diff before it removes the Workcell, and shall not remove the Workcell when the diff store fails. | - | Workcell kept; `session_end.outcome=cleanup_failed`; alert | F: Given the artifact store rejects a write When step 15 runs Then the Workcell directory still exists | AC-WCL-4 | FR-SES-01 | M | M2 |
| RT-SES-18 | The Workcell shall be removed only when the task is in a terminal state; while the task is in `checking` or `waiting`, the Workcell shall be kept. | - | - | E: Given a task in `checking` after step 14 When the session ends Then the Workcell exists | PROPOSED: acceptance and `request_changes` need the Workcell, but the baseline start order puts cleanup in step 15; accepted (ADR-024) | FR-SES-01 | M | M2 |
| RT-SES-19 | A session shall not change Domain, Blueprint, Brief, Workcell path and base commit, index version, or snapshot ID after step 4. | - | Any attempt returns the error `immutable_start_value` (PLG-9023) and writes no change; for the index version the attempt is a `knowledge.search` call in the session context that names another `index_version` | U: Given a running session When a caller tries to set the Brief goal Then the call is rejected and the stored Brief is unchanged | Baseline; AC-DOM-4, AC-WCL-5, AC-BRF-4 | FR-SES-03 | M | M2 |
| RT-SES-20 | For a headless session, the first hook call shall attach the session by confirming the host session ID as `PLUGNESS_SESSION`, running steps 1-4, and creating the session task in state `running` with `origin: host`. For Codex, a session started through the Plugness launcher gets the full guarantees; a deliberate run of the unwrapped host binary is detected (`unmanaged_session`), not prevented (ADR-029). Host identifiers are `claude` and `codex` (ADR-038). | Attach key: `(domain, host_session_id)` | Measured level < required: every call denied (reason `enforcement_below_required`) | E: Given a fake Claude host with no prior attach When the first PreToolUse arrives Then a `running` task with `origin=host` exists and the Fingerprint has `launched_by=host` | Baseline; X-04 | FR-SES-04 | M | M2 |
| RT-SES-21 | The attach shall skip steps 5, 6, 7 and 9 when the host did the work, and shall record `workcell: none` and `launched_by: host` in the Fingerprint. | - | - | E: Given a host-started session When attach runs Then no Workcell directory is created and the Fingerprint fields are set | Baseline | FR-SES-04 | M | M2 |
| RT-SES-22 | The attach shall be idempotent: when two hook calls of one host session arrive at the same time, exactly one task and one attempt shall be created, and the other call shall use them. | Unique index on `attempts(domain, session_id)` | The losing transaction retries once, then reads the winner's rows | P: Given 8 parallel first calls with one session ID When all attach Then `tasks` has one row for the session | PROPOSED: FR-HST-09 says hook calls are independent, so a race is possible | FR-SES-04, FR-HST-09 | M | M2 |
| RT-SES-23 | A hook call whose session has no attach record and for which attach fails shall be denied with reason `unattached`. | - | deny | E: Given a corrupt snapshot When the first hook call arrives Then the decision is deny with `snapshot_invalid` | FR-HST-12; Baseline | FR-SES-04 | M | M2 |
| RT-SES-24 | A resume (`session.resume`) shall use the host session ID stored in `attempts.session_id` and shall create a new `attempts` row. | - | Missing session ID: `failed(resume_failed)` via T19 | E: Given an `aborted` attempt with a session ID When resume is called Then the host is started with that session ID and a new attempt row exists | AC-SVL-1 | FR-SES-01 | M | M2 |

### 2.3 Interactions

Step 5 uses CMP (Section 11.1). Step 14 uses OCK and OSH (Annex A2, A1). Cleanup uses WCL and ART. Error codes are defined in Annex B Section 7 (error catalog). Verification scenarios are in Annex F.

## 3 Decision Algorithm (DEC)

Parent requirements: FR-DEC-01 to FR-DEC-08, FR-POL-*, AC-POL-8. Milestone M2 (stages 0-6), M5 (stage 7, Shield).

### 3.1 Interface

```text
decide(snapshot, live_view, request, extension_results, clock) -> Decision
```

| Input | Content | Rules |
| --- | --- | --- |
| `snapshot` | The start snapshot (verified) | Read only |
| `live_view` | Effective Live values and the revision `live_revision` | One consistent read per decision (RT-LIV-17) |
| `request` | `domain`, `session`, `role`, `host`, `phase`, `tool`, `tool_input`, `call_chain`, `shield_flag` (bool), `stop_flag` (bool, taken from `live_view`) | `phase` is one of `pre_tool`, `approval_request`, `connector_call`, `proxy_request`, `link_call`, `delegate`. `shield_flag` is `PROPOSED`: the caller reads the current turn's Shield flag from session state |
| `extension_results` | List of `{name, decision, reason}`; a timeout, crash, or malformed answer has already been turned into `{decision: deny}` | Order: declared order of the extensions |
| `clock` | `int64` UTC milliseconds | Section 3.6 |

| Output field | Content |
| --- | --- |
| `decision` | `allow`, `ask`, or `deny` |
| `reason` | A reason code (Section 3.3) |
| `rule_id` | ID of the rule that determined the outcome, or null |
| `live_revision` | The revision used |
| `stages` | Ordered list of `{stage, result, reason}` for the stages evaluated |
| `needs_extensions` | Optional list of extension names that are required but missing from `extension_results` (RT-DEC-14) |

### 3.2 Stages

| # | Check | Component | Evaluated when | Result and reason on failure |
| --- | --- | --- | --- | --- |
| 0 | `request.stop_flag` is false | Agent Control | Always | `deny`, `stopped` |
| 1 | `request.domain` = the snapshot's target Domain | Agent Domain | Stage 0 passed | `deny`, `domain_mismatch` |
| 2 | `tool` is in the Tool Port, then Tool Fence allows the call | Tool Port, Tool Fence | Stage 1 passed | `deny`, `not_in_port` or `fence` |
| 3 | If the tool is a web access, the Web Gate is on | Web Gate | Stage 2 passed and tool kind = `web` | `deny`, `web_off` |
| 4 | If the call is a delegation, the target is in the Dispatch Table and the caller-to-callee pair is in the Link allow-list, the chain does not contain the callee, and the depth is within the limit | Dispatch Table, Agent Link | Stage 3 passed and `phase` = `delegate` or `link_call` | `deny`, `delegate_denied` |
| 5 | First matching rule in the start Policy; first matching rule in the Live Policy; stricter of the two | Action Policy | Stage 4 passed | `deny` with `no_rule` (no start rule matched), or the stricter decision with `rule:<id>` |
| 6 | Combine extension results with the stage-5 decision; strictest wins | Extensions | Stage 5 did not deny | `deny`/`ask` with `extension:<name>` if an extension raised the level |
| 7 | If `shield_flag` and the tool is write or exec, raise per `Shield.on_flag` | Input Shield | Stage 6 did not deny | `ask`/`deny` with `shield_flag` |

### 3.3 Reason codes (normative strings)

`stopped`, `domain_mismatch`, `not_in_port`, `fence`, `web_off`, `delegate_denied`, `no_rule`, `rule:<id>`, `extension:<name>`, `shield_flag`, `snapshot_invalid`, `live_corrupt`, `live_read_failed`, `trail_write_failed`, `enforcement_below_required`, `unattached`, `hook_unreachable` (PLG-9001). The reasons `snapshot_invalid`, `live_read_failed`, `trail_write_failed`, `enforcement_below_required`, `unattached` are `PROPOSED` names for conditions that the sources describe without a code (ISS-E-12). Their numbers are in Annex B section 7.6.9: `snapshot_invalid` PLG-9002, `live_corrupt` PLG-9004, `trail_write_failed` PLG-9005, `enforcement_below_required` PLG-9008, `unattached` PLG-9010, `live_read_failed` PLG-9057, `stale_coordinator` PLG-9059.

### 3.4 Strictness combination table

`combine(a, b)` returns the stricter of the two. Order: `deny` > `ask` > `allow`. The identity element is `allow`.

| a \ b | allow | ask | deny |
| --- | --- | --- | --- |
| allow | allow | ask | deny |
| ask | ask | ask | deny |
| deny | deny | deny | deny |

Situations from the baseline:

| Situation | Result |
| --- | --- |
| Start Policy `allow`, Live Policy `deny` | `deny` |
| Start Policy `deny`, Live Policy `allow` | `deny` (Live cannot relax) |
| Rule `allow`, extension `ask` | `ask` |
| Rule `allow`, extension timed out | `deny` |
| Rule `ask`, approval wait timed out | `deny` (decided by Human Attach after the decision is returned; see RT-DEC-17) |

### 3.5 Pseudocode (non-normative)

```text
fn decide(snap, live, req, ext, clock) -> Decision:
    st = []
    if req.stop_flag:                       return deny("stopped", st)
    if req.domain != snap.domain:           return deny("domain_mismatch", st)
    if tool not in snap.port(req.role):     return deny("not_in_port", st)
    if !fence_allows(snap.fence, req):      return deny("fence", st)
    if kind(req.tool)=="web" and !web_on(snap, live): return deny("web_off", st)
    if req.phase in (delegate, link_call) and !delegation_ok(snap, live, req):
                                            return deny("delegate_denied", st)
    s = first_match(snap.policy, req)                  # None => deny/no_rule
    if s is None:                           return deny("no_rule", st)
    l = first_match(live.policy, req)                  # None => neutral allow
    d = combine(s.decision, l?.decision ?? allow)
    rid = id of whichever determined d (start rule wins ties)
    if d == deny:                           return deny("rule:"+rid, st)
    missing = declared_extensions(snap, req) - names(ext)
    if missing:                             return NeedExtensions(missing)
    for e in ext (declared order): d2 = combine(d, e.decision)
    if d2 != d and e raised it: reason = "extension:"+e.name
    if req.shield_flag and effect(req.tool) in (write, exec):
        mode = effective(snap, live, "Shield.on_flag")
        if mode == "ask":  d2 = combine(d2, ask)  # allow -> ask
        if mode == "deny": d2 = deny
    return Decision(d2, reason, rid, live.revision, st)
```

### 3.6 Time and clock input rules

| Rule | Statement |
| --- | --- |
| C1 | The facade reads the wall clock once per request, before calling `decide`, as UTC milliseconds. |
| C2 | `decide` and every function it calls shall not read the system clock, the time zone, or a random source. |
| C3 | The decision record field `time` equals the `clock` argument. |
| C4 | Timeouts (extensions, approval waits, leases, hooks) are measured with a monotonic clock by the I/O layer. Only the resulting events enter `decide`. |
| C5 | Replay (`trail replay`) passes the recorded `time` as `clock`. |
| C6 | If `clock` is lower than the `time` of the previous Trail record of the Domain, the record is still written with the clock as read, and its payload carries `clock_regressed: true`. `PROPOSED`. |
| C7 | The retry jitter of CMP (RT-CMP-12) derives from `clock`, so a replay gives the same value. |

### 3.7 Requirements

| ID | Requirement | Parameters / Defaults | Failure behavior | Verification | Source | Parent | Pri | MS |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| RT-DEC-01 | The decision function shall have the signature `decide(snapshot, live_view, request, extension_results, clock)` and shall read no other state. | No clock, random, file, or network access in `plugness-policy` | Build fails dependency check (NFR-DC-01) | I: Given the crate manifest When dependencies are listed Then `plugness-policy` depends on no I/O crate | Baseline | FR-DEC-01 | M | M2 |
| RT-DEC-02 | The function shall evaluate the stages 0-7 of Section 3.2 in ascending order and shall stop at the first `deny`. | Stage numbers fixed | - | C: Given a request that fails stage 1 and stage 5 When decided Then reason = `domain_mismatch` and `stages` has two entries | Baseline | FR-DEC-02 | M | M2 |
| RT-DEC-03 | Stage 0 shall deny with `stopped` when the stop flag is set in the effective Live Config for the session or its Domain. | Flag key `control.stop` (RT-LIV-23) | - | E: Given `stop` issued When any later tool call is decided Then `deny/stopped` | Baseline; AC-CTL-3 | FR-DEC-02 | M | M4 |
| RT-DEC-04 | Stage 1 shall deny with `domain_mismatch` when the request Domain differs from the target Domain, and shall evaluate no later rule. | - | - | C: Given a request with Domain B for a session of Domain A When decided Then `deny/domain_mismatch` | AC-DOM-3 | FR-DEC-02 | M | M2 |
| RT-DEC-05 | Stage 2 shall check the Tool Port before the Tool Fence, and shall deny with `not_in_port` or `fence`. | Port match is exact name; no wildcard | - | C: Given a tool absent from the Port When decided Then `deny/not_in_port` | Baseline; AC-TPT-1, AC-TPT-5 | FR-DEC-02 | M | M2 |
| RT-DEC-06 | Stage 3 shall deny with `web_off` when the tool kind is `web` and the Web Gate is off. The Web Gate state is the stricter of the start value and the Live value. | Tool kind from Tool Port metadata (`kind: web`) `PROPOSED` | - | C: Given `web: on` at start and `web: off` in Live When a web tool is decided Then `deny/web_off` | AC-WEB-1, AC-WEB-3 | FR-DEC-02 | M | M5 |
| RT-DEC-07 | Stage 4 shall, for a delegation call, deny with `delegate_denied` unless the target is in the effective Dispatch Table, the pair is in the effective Link allow-list, the callee is not already in `call_chain`, and the chain depth is at most the effective depth limit. | Effective values per RT-LIV-04 | - | C: Given a chain `A,B` and a call to `A` When decided Then `deny/delegate_denied` | Baseline; AC-LNK-2, AC-DSP-2, AC-DSP-5 | FR-DEC-02 | M | M4 |
| RT-DEC-08 | Stage 5 shall find the first matching rule in the start Policy and the first matching rule in the Live Policy, shall deny with `no_rule` when no start rule matches, and shall otherwise use the stricter of the two decisions. | A Live Policy with no match contributes `allow` `PROPOSED` | `no_rule` deny | C: Given start `allow` rule R1 and Live `deny` rule R2 When decided Then `deny/rule:R2` | Baseline; AC-POL-2, AC-POL-7 | FR-DEC-02 | M | M2 |
| RT-DEC-09 | The decision `reason` shall name the rule that decided the outcome; when start and Live rules give the same level, the start rule ID shall be named. Both rule IDs shall be in `stages`. | - | - | U: Given both rules deny When decided Then reason = `rule:<start id>` | PROPOSED: tie-break not stated | FR-DEC-05 | M | M2 |
| RT-DEC-10 | The shell parser shall tokenize commands for argument rules; if it cannot parse the syntax, the call shall not match any `argv` rule, and `no_rule` shall apply unless another rule matches. | - | `deny/no_rule` or `ask` | P: Given random malformed shell strings When decided Then no `argv` rule matches and no panic occurs | Baseline; AC-POL-3, AC-POL-4, AC-POL-10 | FR-DEC-07 | M | M2 |
| RT-DEC-11 | Stage 6 shall combine every extension result with the stage-5 decision by the stricter function; an extension `allow` shall not change the decision. | Declared order | Missing result: RT-DEC-14 | U: Given rule `allow` and extension `ask` When decided Then `ask/extension:<name>` | Baseline; AC-POL-5 | FR-DEC-02, FR-POL-04 | M | M2 |
| RT-DEC-12 | The caller shall convert an extension timeout, crash, or malformed answer into `{decision: deny, reason: "<name>:timeout"}` (or `:crash`, `:malformed`) before calling `decide`. | Extension timeout per `extension.yaml` | deny | F: Given an extension that sleeps past its timeout When a rule-allowed call is decided Then `deny/extension:<name>` | Baseline; D9 | FR-DEC-07 | M | M2 |
| RT-DEC-13 | Stage 7 shall act only when `shield_flag` is true and the tool effect is `write` or `exec`; with `Shield.on_flag: mark` it shall change nothing and record the flag in `stages`; with `ask` it shall raise `allow` to `ask`; with `deny` it shall return `deny/shield_flag`. | Default `mark`; effective value is the stricter of start and Live (`mark < ask < deny`) | - | U: Given `on_flag: ask`, flag set, rule `allow`, tool `Write` When decided Then `ask/shield_flag` | Baseline | FR-DEC-04 | S | M5 |
| RT-DEC-14 | When extensions are declared for the request and their results are missing from `extension_results`, `decide` shall return `needs_extensions` and no final decision, and the caller shall call the extensions and call `decide` again with the results. | Maximum 2 calls per decision | After the second call a missing result is `deny` | U: Given two declared extensions and an empty result list When decided Then the output names both | PROPOSED: the function is pure, extension I/O occurs outside, and extensions need not be called when stages 0-5 deny; accepted (ADR-025) | FR-DEC-01 | M | M2 |
| RT-DEC-15 | The combining function shall be commutative, associative, idempotent, and have `allow` as identity. | Table 3.4 | - | P: Given random triples When combined in any order Then results are equal | Baseline; AC-POL-8 | FR-DEC-03 | M | M2 |
| RT-DEC-16 | A decision record shall hold the fields `domain`, `session`, `role`, `host`, `phase`, `tool`, `input_digest`, `snapshot_id`, `live_revision`, `stages`, `rule_id`, `extension_results`, `decision`, `reason`, `time`; `input_digest` = `digest(tool_input)`; the raw input shall not be stored unless `Project.retention.payload` is `full`. | `payload` mode default `redacted` | Record not written: RT-DEC-17 | U: Given retention `redacted` When a decision is recorded Then the payload has no raw input and has a masked summary | Baseline; AC-POL-9 | FR-DEC-05 | M | M2 |
| RT-DEC-17 | The core shall append the decision record (also for `ask` and `deny`) to the Trail and return the decision only after the append succeeded; if the append fails the core shall return `deny` with reason `trail_write_failed`. | One writer transaction per record | deny `trail_write_failed`; error logged with PLG-9005 | F: Given a read-only database When a decision is made Then the result is `deny/trail_write_failed` and the host receives deny | Baseline; AC-TRL-7; D6 | FR-DEC-06 | M | M2 |
| RT-DEC-18 | For an `ask` result the core shall create the approval request after the decision record is appended, and a timeout of the approval shall convert the outcome to `deny`. | `Project.approvals.timeout` default `15m` `[PD-E04]` | `approval_decision` with `timeout` | E: Given an `ask` and no operator answer When the timeout passes Then the host receives deny and the Trail has `approval_decision: timeout` | Baseline; AC-ATT-2 | FR-DEC-06, FR-ATT-01 | M | M4 |
| RT-DEC-19 | The core shall return `deny` in each situation of the error matrix (Section 3.8) with the stated reason. | Matrix 3.8 | As stated | F: one case per matrix row | Baseline | FR-DEC-07 | M | M2 |
| RT-DEC-20 | A decision made with the same snapshot, the same Live revision, the same request, the same extension results and the same clock shall be identical in the library, CLI, hook, and daemon paths. | Conformance vectors in `conformance/` | - | C: Given the vector set When run in Rust, Node, Python, CLI, daemon Then all outputs are equal | Baseline | FR-DEC-08 | M | M2 |
| RT-DEC-21 | Scores and thresholds in a decision shall be integers (classifier score in thousandths); decisions shall not use floating point. | - | - | I: Given the policy crate source When searched Then no `f32` or `f64` appears in decision paths | Baseline | FR-DEC-01 | M | M2 |
| RT-DEC-22 | The `phase` set `pre_tool`, `approval_request`, `connector_call`, `proxy_request`, `link_call`, `delegate` shall be the only phases that call `decide`. | - | Unknown phase: `deny`, reason `unknown_phase` | U: Given phase `foo` When decided Then `deny/unknown_phase` | PROPOSED: the sources use "phase" without a value list | FR-DEC-01 | M | M2 |

### 3.8 Error handling matrix

| Condition | Result | Reason | Source |
| --- | --- | --- | --- |
| Snapshot missing or fails verification (also stale snapshot, ADR-012) | deny for every call | `snapshot_invalid` | Baseline |
| Live Config file corrupt (Section 4.8) | deny for every call; not treated as "no Live value" | `live_corrupt` | Baseline |
| Live Config read fails transiently | retry up to `live.read_retries` (default 3 within 20 ms `[PD-E05]`); then deny | `live_read_failed` | Baseline |
| Trail write fails | deny | `trail_write_failed` | Baseline |
| Extension does not answer | that extension = deny | `extension:<name>` | Baseline |
| Shell parser does not understand the syntax | no `argv` rule matches; deny if no other rule | `no_rule` | Baseline |
| Classifier error | block (Input Shield decision) | `shield_flag` handling in ISH | Baseline; AC-ISH-3 |
| Daemon unreachable in headless mode and direct call fails | deny, message carries `PLG-9001` | `hook_unreachable` | FR-HST-06 |
| Unknown phase or malformed request | deny | `unknown_phase` or `malformed_request` | PROPOSED |

## 4 Live Config (LIV)

Parent requirements: FR-LIV-01 to FR-LIV-05, NFR-PORT-01, NFR-REL-03. Milestone M4. Mode applicability: all: core (storage and computation); apply mechanisms per host in Section 4.4.

### 4.1 Storage

| Item | Value | Source |
| --- | --- | --- |
| Domain scope file | `.plugness/live/domain/<domain>.yaml` | Baseline |
| Session scope file | `.plugness/live/session/<session-id>.yaml` | Baseline |
| Change history | `.plugness/live/history.jsonl` (append-only, one JSON object per line) | Baseline |
| Lock file | `.plugness/live/.lock` (one lock for the whole directory) | PROPOSED: Baseline names "a lock file" without a path |
| Temporary file | `<target>.<pid>.<random>.tmp` in the same directory as the target | PROPOSED: same directory keeps rename on one volume |
| File formats | Section 13.3 | - |

The directory is git-ignored and is readable and writable only by the current OS user (NFR-SEC-06).

### 4.2 Effective value computation

For a key `k` of scope session `s` in Domain `d`:

```text
override  = session[s][k] if present, else domain[d][k]     # session beats Domain
effective = tighten(start[k], override)                     # per merge kind of k
if override absent: effective = start[k]
```

`start[k]` is taken from the start snapshot. Every key has a merge kind declared by the Live Schema annotation `x-plugness-merge`. The annotation values are `PROPOSED` (the sources name the annotation, not its values); they are accepted (ADR-031), and `union` is added by ADR-034.

| Merge kind (`x-plugness-merge`) | Field type | `tighten(start, override)` | Typical fields |
| --- | --- | --- | --- |
| `intersect` | Set (allow-list) | `start ∩ override` (sets compared as sorted unique lists) | Domain/URL allow-list, Dispatch Table allow-list, Link allow-list, returned-field list, allowed change paths |
| `min` | Upper limit (number) | `min(start, override)` | Result size cap, call depth, maximum turns, cost cap, retry limit, no-progress N |
| `max` | Lower limit (number) where larger is stricter | `max(start, override)` | A pass score that must be reached |
| `stricter_policy` | Decision rules | Evaluate start rules and Live rules; take the stricter decision (RT-DEC-08) | Action Policy |
| `enum_order` | Ordered enumeration | The value that is later in the declared strictness order | Sandbox mode (`danger-full-access < workspace-write < read-only`, as declared in the schema) |
| `bool_strict` | Boolean | The schema's declared strict value if either start or override has it | Web Gate (`off` strict), `Shield.on_flag` uses `enum_order` |
| `union` | List of deny patterns | `start ∪ override` (sorted unique list; a lower layer can only add patterns, ADR-034) | Input Shield patterns, Output Shield rules |
| `free` | Any | `override` | Concurrency limit, TTL, thresholds of Watch, approval timeout, Scaler parameters, routing table |
| `approval` | Any | `override` only when it carries a valid approval ID; otherwise `tighten` by the field's own direction | Model, effort, cost cap raise |
| (no annotation) | - | Field is `immutable`; a Live write is rejected | All other fields |

A field whose stricter direction is not declared is `immutable` (Baseline). The direction (whether larger or smaller is stricter) is always declared per field; this annex does not infer it from the field name. For example, a classifier block threshold on a thousandths score blocks more as it gets lower, so its declared kind is `min`; a required minimum pass score blocks more as it gets higher, so its kind is `max`.

### 4.3 Live field catalog (from Baseline)

Logical names are used here; the YAML key paths are fixed in Annex B.

| Field (logical) | Component | Merge kind | Grade | Apply point |
| --- | --- | --- | --- | --- |
| Dispatch Table allow-list | DSP | `intersect` | tighten | P1 |
| Web Gate | WEB | `bool_strict` | tighten (on to off) | P1 (Claude), P2 (Codex, via network-off sandbox) |
| Egress allow-list, size cap | EGR | `intersect`, `min` | tighten | P1 |
| Connector returned fields, size cap | PCN | `intersect`, `min` | tighten | P1 |
| Link allow-list, call depth | LNK | `intersect`, `min` | tighten | P1 |
| Hub routing table | HUB | `free` | free | P3 |
| Action Policy rules | POL | `stricter_policy` | tighten | P1 (Claude); P2 for Codex built-in tools |
| Input Shield rules and block threshold | ISH | additive rules, `min`/`max` per field | tighten | P1; Codex user-input check P2 |
| Output Shield rules, allowed change paths | OSH | additive, `intersect` | tighten | P1 |
| Credential rotation | CRB | `free` | free | P1 |
| Model, effort | CLS | `approval` | approval | P2 |
| Maximum turns | CLS | `min` | tighten | P2 |
| Concurrency limit | DSC | `free` | free | P3 |
| Cache TTL | RCH | `free` | free | P3 |
| Scaler parameters (`max`, `k`, `N`, retry cap) | SCL | `free` | free | P3 |
| Retry limit, no-progress N | OCK | `min` | tighten | P1 (next check) |
| Steering | WKC/CTL | list (append, withdraw) | free | P2 |
| Watch thresholds | WCH | `free` | free | P3 |
| Approval timeout | ATT | `free` | free | P1 (next request) |
| Cost caps | BUD | `min` (tighten) / `approval` (raise) | tighten / approval | P2 |
| Sandbox mode | FNC/Codex | `enum_order` | tighten | P2 |
| `control.stop`, `control.pause` | CTL | `bool_strict` (set true is stricter) | tighten | P1 (stop), P2 (pause) |

### 4.4 Apply points: mechanics per host

| Point | Reader | Claude Code (hook path) | Codex (App Server path) | Headless |
| --- | --- | --- | --- | --- |
| P1 next decision | `decide` via `live_view` | `PreToolUse` and `PostToolUse` read Live Config on every call; the change applies within a turn | Approval-request decisions read Live Config each time. Egress Proxy, connectors, and Links read it for each call. Built-in tools are not reachable at P1 (G0-05) | Claude: same as hook path. Codex: connectors, Egress Proxy, Links only |
| P2 next turn | Turn loop (`plan_turn`) | Before the next input: call the host's model-change or permission-mode method; if the host does not support a runtime change, restart with `resume` and new options `[UNVERIFIED:G0-03]` | Before the next turn: resume the thread with new options; sandbox may change only to a stricter mode; if the host cannot change options on resume, end the thread, transfer a summary, and start a new thread (new session ID and new Fingerprint) `[UNVERIFIED:G0-05]` | Applied at the next `UserPromptSubmit` hook (Claude). While the host continues without user input only P1 items apply. Codex headless: not applicable (no turn control); the Plugness launcher (FR-HST-11) provides the turn boundary |
| P3 next cycle | Daemon loop | Dispatcher, Scaler, Hub, Watch read at their next evaluation | same | same |
| P4 next session | Session start | All `immutable` fields and every relaxation | same | same |

### 4.5 Revision numbering

| Rule | Statement |
| --- | --- |
| N1 | A revision is an `int64` starting at 1. Revision 0 means that no Live change exists. |
| N2 | There is one revision counter for the project. Every accepted change (`live.set`, a control command, a recovery back-fill) increments it by exactly 1. |
| N3 | The counter value is the `rev` of the last line of `history.jsonl`. A change request that carries several keys gets one revision. |
| N4 | Each Live file carries the revision of its last change. The `live_revision` of a view is `max(domain file rev, session file rev)`. |
| N5 | Given N2 and N4, `live_revision` identifies the Live state of a session uniquely (the Domain file content at the time is the last Domain change below that revision). |
| N6 | Gaps are not allowed. A gap or duplicate in `history.jsonl` makes the Live store corrupt (Section 4.8). |

N2-N5 are `PROPOSED`: the sources require a monotonic revision (AC-LIV-2) and a single `live_revision` in each record, but do not state the counter scope (ISS-E-05).

### 4.6 Write protocol (`live.set`)

| Step | Action | Failure |
| --- | --- | --- |
| 1 | Acquire the directory lock within `live.lock_timeout` (default 2 s `[PD-E05]`) | `live_lock_timeout`; nothing changed |
| 2 | Read both scope files under the lock; validate the request against the Live Schema; reject `immutable` keys; if the field grade is `approval` and the change expands the value, verify the approval (Section 4.7) | Rejection with the reason code (below); nothing changed |
| 3 | Compare with the start value; reject any relaxation beyond the start value, except an increase of an `approval`-grade field with a valid approval record (ADR-036); allow a revert within the start range (AC-LIV-8) | `relaxation_beyond_start` |
| 4 | Compute `r+1` where `r` is the counter | - |
| 5 | Write the new file content to a temporary file in the same directory; flush; `fsync` the file (Linux: also `fsync` the directory) | Remove the temp file; error `live_write_failed`; nothing changed |
| 6 | Replace the target by the temp file (Linux: `rename`; Windows: `ReplaceFileW` or `MoveFileEx` with replace-existing and write-through, with bounded retry, Section 4.9) | As step 5; if retries are exhausted, error `live_replace_failed` |
| 7 | Append one line to `history.jsonl`; `fsync` | Roll back (restore the previous content of the target, kept in memory in step 2); if rollback succeeds the change is not applied and the error is `live_history_failed`; if rollback fails the file is ahead of the history and recovery (RT-REC-08) back-fills |
| 8 | Append `config_change` to the Trail | As step 7 |
| 9 | Release the lock | The OS releases the lock if the process dies |

Rejection reason codes (`immutable_field` for an immutable or unannotated field, `schema_invalid` for an unknown kind, name, key path, or a value of the wrong type): `immutable_field`, `schema_invalid`, `relaxation_beyond_start`, `approval_required`, `approval_invalid`, `no_start_value`, `scope_invalid`. They are `PROPOSED` names; the rejection itself is sourced (AC-LIV-3, AC-LIV-8).

### 4.7 Approval-grade handling

| Step | Rule |
| --- | --- |
| A1 | An expanding change to an `approval` field (model, effort, cost-cap raise) creates an approval request of type `live_change` with the digest of `(scope, key, new value)`. State `pending`. |
| A2 | The operator answers with `plugness approve <id>` (or `deny`). The answer is written to the Trail (`approval_decision`). |
| A3 | `live.set` is called again with `approval_id`. Under the lock the core checks: the approval exists, status is `approved`, the digest matches, it is unused, and it has not expired. |
| A4 | After step 6 of Section 4.6 succeeds the approval status becomes `consumed` (same call). History line and file entry carry the `approval_id`. |
| A5 | The change is effective at its apply point (P2). A tightening change to the same field needs no approval. |
| A6 | An approval is valid for one request only (AC-ATT-6). It expires after `Project.approvals.timeout`; an expired or unanswered request is a denial (AC-ATT-2). |
| A7 | If the process dies after step 6 and before A4, recovery marks the approval `consumed` because the history line holds its ID. |

### 4.8 Corrupt-file handling

A Live file is corrupt when any of the following holds. This list is `PROPOSED` (the sources say only "corrupt").

1. The file cannot be parsed as the restricted YAML subset (aliases, tags, and merge keys are rejected like in configuration).
2. A key is unknown, `immutable`, or violates the Live Schema.
3. The scope header (`domain`, `session`) does not match the file path.
4. The stored `sha256` does not match the canonical JSON digest of the `values` map.
5. `revision` is missing, not an integer, or larger than the last revision of `history.jsonl` (the file is ahead of history: this case is repaired by RT-REC-08 first; it is corrupt only if repair fails).
6. The file is missing but `history.jsonl` has at least one entry for that scope that was not followed by a scope-removal entry.

Effects: in the affected scope every decision is `deny` with reason `live_corrupt`; `live.set` for the scope is rejected with `live_corrupt` unless it carries `rebuild_from_history: true` (operator only), which replays the scope's history lines into a new file; `doctor` reports the file and the cause. An absent file with no history lines is not corrupt: it means no Live override.

### 4.9 Windows write protocol

| Rule | Statement |
| --- | --- |
| W1 | Readers open Live files with share mode read, write, and delete, so that replacement succeeds while a reader holds the file open (AC-LIV-9). |
| W2 | The replacement call is retried when it fails with a sharing or access error: up to `live.replace_retries` attempts (default 10), with a delay that starts at 5 ms and doubles up to 100 ms (`[PD-E05]`). Total time is bounded by about 700 ms. |
| W3 | When the retries are exhausted the write fails with `live_replace_failed`; the temp file is removed; nothing changed. |
| W4 | The lock is taken with `LockFileEx` on `.lock`; Linux uses `flock`. Both release on process exit. |
| W5 | If the Windows test suite for W1-W3 fails (G0-12), the fallback mechanism is: write a new revision file and then update a small pointer file; readers read the pointer. This is a replacement mechanism with the same observable behavior `[UNVERIFIED:G0-12]`. |

### 4.10 Read protocol

| Step | Action |
| --- | --- |
| R1 | For each scope file: `stat` it; if `(size, mtime, revision header)` equals the cached tuple, reuse the parsed content. The check runs on every call. |
| R2 | Otherwise read and parse the file, validate it (Section 4.8), compute `values`, and refresh the cache. |
| R3 | After reading both files, read the revision headers again; if either differs from what was parsed, read again. Maximum 3 passes. |
| R4 | If still unstable after 3 passes or an I/O error persists after `live.read_retries`, the read fails (`live_read_failed`). |
| R5 | The result is one `live_view` with the effective values and `live_revision`. A decision uses exactly one `live_view`. |
| R6 | No file watching is used. |

### 4.11 Requirements

| ID | Requirement | Parameters / Defaults | Failure behavior | Verification | Source | Parent | Pri | MS |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| RT-LIV-01 | Live Config shall be stored in the files of Section 4.1, at Domain scope and session scope. | Paths in 4.1 | - | U: Given a session When live.set targets session scope Then `live/session/<id>.yaml` is written | AC-LIV-1 | FR-LIV-01 | M | M4 |
| RT-LIV-02 | The effective value shall be computed with the formula of Section 4.2: the session value overrides the Domain value, and the result is tightened against the start value. | - | - | P: Given random start, Domain, session values When computed Then session beats Domain and the result is never looser than start | Baseline; AC-LIV-1 | FR-LIV-01, FR-LIV-04 | M | M4 |
| RT-LIV-03 | Each field of the Live Schema shall declare a merge kind, a grade (`tighten`, `free`, `approval`), and an apply point; a field without a declared stricter direction shall be `immutable`. | Kinds in 4.2 | A write to such a field is rejected | U: Given a schema field without annotation When live.set targets it Then reason `immutable_field` | Baseline; AC-LIV-3 | FR-LIV-02 | M | M4 |
| RT-LIV-04 | For `intersect` fields the effective value shall be the intersection of the start and override sets. | Empty intersection is allowed and denies everything in that set | - | P: Given random sets When computed Then the result equals set intersection and is a subset of start | AC-LIV-5 | FR-LIV-04 | M | M4 |
| RT-LIV-05 | For `min` fields the effective value shall be `min(start, override)`, and for `max` fields `max(start, override)`. | Integers only | - | P: Given random integers When computed Then results equal min or max | AC-LIV-5 | FR-LIV-04 | M | M4 |
| RT-LIV-06 | For `union` fields the effective value shall be the union of the start and override lists (start union live, ADR-034). For `stricter_policy`, `enum_order`, and `bool_strict` fields the effective value shall be the stricter of the start and override values under the declared order. | - | - | C: Given start `workspace-write` and override `read-only` When computed Then `read-only` | Baseline | FR-LIV-04 | M | M4 |
| RT-LIV-07 | For `free` fields the effective value shall be the override value without tightening, and for `approval` fields the override shall be used only when it carries a valid approval ID. | - | Missing approval: the start value stays effective | U: Given a cost cap raise without approval When computed Then start value | Baseline | FR-LIV-04 | M | M4 |
| RT-LIV-08 | Every accepted change shall increase the revision counter by exactly 1 under the rules N1-N6. | One counter per project | Gap or duplicate: corrupt | P: Given random interleaved writers When all finish Then `history.jsonl` revisions are 1..n without gaps | AC-LIV-2; PROPOSED counter scope | FR-LIV-01 | M | M4 |
| RT-LIV-09 | The writer shall run the nine steps of Section 4.6 in that order. | `live.lock_timeout` 2 s | See 4.6 | F: Given a kill at each step When recovered Then the state matches 4.6 and RT-REC-08 | Baseline; AC-LIV-4 | FR-LIV-03 | M | M4 |
| RT-LIV-10 | A change request shall be validated against the Live Schema and rejected when it names an `immutable` field. | - | `immutable_field`, `schema_invalid` | U: Given a request for `Blueprint/coder:spec.tools` When validated Then rejected with the reason `immutable_field` | AC-LIV-3 | FR-LIV-02 | M | M4 |
| RT-LIV-11 | A request that relaxes a field beyond its start value shall be rejected with reason `relaxation_beyond_start`, except an increase of an `approval`-grade field that carries a valid approval record (ADR-036); and a request that reverts a tightening within the start range shall be accepted. | - | reject | U: Given a start cap 100 and Live 50 When set to 80 Then accepted; When set to 120 Then rejected | AC-LIV-8 | FR-LIV-02 | M | M4 |
| RT-LIV-12 | An approval-grade expansion shall be applied only after the approval check of Section 4.7. | One-use approval bound to the digest | `approval_required`, `approval_invalid` | U: Given a used approval ID When reused Then `approval_invalid` | Baseline; AC-ATT-6 | FR-LIV-02, FR-ATT-02 | M | M4 |
| RT-LIV-13 | Replacement of a Live file shall be atomic: a reader shall see either the complete old content or the complete new content. | Temp file in the same directory; fsync before replace | - | F: Given a reader looping during 1000 writes When read Then no partial content is seen | AC-LIV-4 | FR-LIV-03 | M | M4 |
| RT-LIV-14 | Writers shall use an inter-process lock that is released when the owning process exits. | OS lock on `.lock` | Timeout `live_lock_timeout` | F: Given a writer killed while holding the lock When another writer starts Then it acquires the lock | AC-LIV-4 | FR-LIV-03 | M | M4 |
| RT-LIV-15 | On Windows a write shall succeed while another process reads the file, using the retry rules W1-W3. | 10 attempts, 5 ms doubling to 100 ms | `live_replace_failed` | F: Given a Windows reader holding the file open When live.set runs Then it succeeds within the retry bound | AC-LIV-9; Baseline | FR-LIV-03 | M | M4 |
| RT-LIV-16 | The reader shall not use file watching, and shall check its cache by size, modification time, and revision on every call. | - | - | I: Given the source When searched Then no watcher API is used | AC-LIV-6; Baseline | FR-LIV-05 | M | M4 |
| RT-LIV-17 | One decision shall use one `live_view`; the reader shall re-read when revisions differ between the start and the end of one read, at most 3 passes. | 3 passes | `live_read_failed` after 3 | P: Given a writer racing a reader When decisions are made Then each recorded `live_revision` is a revision that existed | Baseline | FR-LIV-05 | M | M4 |
| RT-LIV-18 | A validated change shall be written to the Trail as `config_change` with the revision, scope, keys, actor, and approval ID. | Payload in 9.2 (keys in the form of RS-LIVE-09) | Failure after replace: RT-LIV-09 step 7-8 | U: Given an accepted change When recorded Then the Trail has `config_change` with that revision | AC-LIV-7 | FR-LIV-05 | M | M4 |
| RT-LIV-19 | A corrupt Live file (Section 4.8) shall make every decision in its scope `deny` with reason `live_corrupt`. | - | deny | F: Given a truncated file When a tool call is decided Then `deny/live_corrupt` | Baseline | FR-DEC-07 | M | M4 |
| RT-LIV-20 | The apply mechanics of Section 4.4 shall be implemented by the host drivers; for each host a change at P1 shall take effect on the next decision and at P2 before the next input. | Table 4.4 | Driver cannot apply a tightening: RT-TRN-12 | E: Given a fake host When a policy tightening is set mid-turn Then the next PreToolUse decision uses it | Baseline | FR-LIV-05 | M | M4 |
| RT-LIV-21 | When a Codex thread cannot take new options on resume, the driver shall end the thread, transfer a summary, and start a new thread, and the new session shall have a new Fingerprint. | Summary = Brief + Ledger summary + active Steering | If the new thread fails to start, task `failed(apply_failed)` | E: Given a fake Codex that refuses option changes on resume When sandbox is tightened Then a new thread starts and its Fingerprint differs | Baseline `[UNVERIFIED:G0-05]` | FR-LIV-05 | M | M4 |
| RT-LIV-22 | In headless mode, P2 changes shall be applied at the next `UserPromptSubmit` hook and P1 changes at once; `doctor` shall show this limit in the matrix. | - | - | E: Given a headless Claude session When a P2 change is set Then it appears at the next prompt hook | Baseline | FR-LIV-05 | M | M4 |
| RT-LIV-23 | The control flags shall be stored as reserved keys: `control.stop` (bool), `control.pause` (bool), `control.steer` (list of `{id, text, rev}`), `control.class` (object). Setting `control.stop` to false shall be rejected. | Reserved keys are `bool_strict` or list kinds | `LIVE_RELAXATION_REJECTED` (PLG-9045, reason `relaxation_beyond_start`) for stop reset | U: Given `control.stop` is true When live.set sets it false Then rejected with `relaxation_beyond_start` | AC-CTL-2; PROPOSED: sources store commands "in Live Config" without key names | FR-CTL-01 | M | M4 |
| RT-LIV-24 | A Live file shall be recoverable from `history.jsonl` by an operator-only `rebuild_from_history` option, and the rebuild shall record a `config_change` with `actor=operator` and `recovered: true`. | - | History line invalid: rebuild fails | F: Given a corrupt file and intact history When rebuild is run Then the file equals the last state in history | PROPOSED: needed to leave the `live_corrupt` state without deleting a file | FR-LIV-03 | S | M4 |

## 5 Turn Loop (TRN)

Parent requirements: FR-CLS-01, FR-CTL-01, FR-CTL-02, FR-BUD-01, FR-OCK-02, FR-WKC-01. Milestone M2 (loop), M4 (pause, steer, class change, budget gate).

### 5.1 Function split

| Function | Kind | Content |
| --- | --- | --- |
| `plan_turn` | Pure (core) | `plan_turn(snapshot, live_view, last_applied_rev, pending_inputs, usage, counters) -> TurnPlan` |
| Driver I/O | Impure (host driver) | Apply changes to the host, send the input, run the turn, return events and usage |
| Core I/O | Impure (core) | Read Live Config, write the Trail, update the Ledger and Budget |

`TurnPlan` fields:

| Field | Type | Meaning |
| --- | --- | --- |
| `apply` | list | Change items to apply to the host: `{key, from, to, method}` where `method` is `runtime_change`, `resume`, or `new_thread` |
| `directives` | list | Active Steering blocks (Section 5.4) |
| `gates` | list | Result of each progress gate: `{gate, passed, reason}` |
| `input` | string | Assembled next input (user input then directives) |
| `proceed` | bool | True only if every gate passed |
| `reason` | string | The first failing gate reason, else `ok` |
| `transition` | object or null | The Ledger transition to execute when `proceed` is false (target state, reason) |

### 5.2 Loop steps (per turn)

| Step | Action | Actor | Trail record |
| --- | --- | --- | --- |
| 1 | Read the Live snapshot (`live_view`, revision `r`) | Core | - |
| 2 | If `r > last_applied_rev`, compute the changes of P2 items | Core | - |
| 3 | Validate the changes with the rules of Section 4.2 and 4.7 | Core | - |
| 4 | Evaluate the progress gates (Section 5.3) in order | Core | `state_transition` if a gate stops the turn |
| 5 | Apply the changes to the host (model, permission mode, resume) | Driver | - |
| 6 | Append `config_applied(r)` | Core | `config_applied` |
| 7 | Build the next input: user input, then the active directives; pass it through the Input Shield | Core | `shield` |
| 8 | Run the turn. Tool decisions inside the turn read Live Config each time (P1) | Driver, Core | `decision`, `host_event` |
| 9 | After the turn: update Budget Guard from usage; update counters | Core | - |
| 10 | If the agent reported completion: run Output Check | Core | `check_result` |

Step 4 (gates) runs before step 5 (apply) so that no host change is made for a turn that will not run, except that a stop gate always wins. Steps 1-3 and 4 follow the source order 1-9 of the baseline with the progress gates inserted (Section 5.3); the numbering differs from the original design text (ISS-E-14).

### 5.3 Progress gate

Gates are evaluated in this order. The first failing gate decides `proceed=false`.

| # | Gate | Passes when | On failure: transition and reason |
| --- | --- | --- | --- |
| 1 | stop | `control.stop` is not set | Task `running -> cancelling` (reason `stopped`), via the cancel path T14-T17; the driver requests host termination |
| 2 | pause | `control.pause` is not set | Task `running -> waiting` (reason `paused`), T04; wait for `resume` |
| 3 | max turns | `turns_started < effective(max_turns)` | `running -> failed` (reason `max_turns`), T13 |
| 4 | budget | No scope of the Budget Guard has reached its cap (RT-CMP-17) | `running -> waiting` (reason `budget_exhausted`, ADR-037), T04 |
| 5 | no progress | The no-progress counters are below the effective N | `running -> failed` (reason `no_progress`), T13 |

Mapping `stop` to the cancel transitions is `PROPOSED` and accepted (ADR-018, ISS-E-08): the sources send the session to a "termination requested" state without naming the Ledger state (ISS-E-08).

### 5.4 Steering and directive blocks

The directive format is in Section 12.3. Rules:

1. `steer` does not change the Brief.
2. Each active directive is added before the next input, in ascending `id` order, and to every following input while it is active.
3. After compaction the re-injection block holds the Brief digest and text, the Ledger task summary, and the active directives (RT-INS-13).
4. A directive is withdrawn by the Control command `steer --withdraw <id>` (a Control command, P2).
5. Text inside a directive is operator text; it is escaped like data blocks (RT-INS-09) and limited to `control.steer_max_bytes` per directive (default 2048 bytes `[PD-E07]`).

### 5.5 Requirements

| ID | Requirement | Parameters / Defaults | Failure behavior | Verification | Source | Parent | Pri | MS |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| RT-TRN-01 | The turn plan shall be computed by the pure function `plan_turn` with the inputs and the `TurnPlan` output of Section 5.1, and the host drivers for Claude and Codex shall receive the same plan for the same inputs. | - | - | C: Given a vector set When plan_turn runs for both drivers Then the plans are identical | Baseline | FR-CLS-01 | M | M2 |
| RT-TRN-02 | Each turn shall follow the steps of Section 5.2, in the order stated there. | - | See steps | E: Given a fake host When a turn runs Then the Trail order is `config_applied`, `shield`, `decision`..., `check_result` | Baseline | FR-CLS-01 | M | M2 |
| RT-TRN-03 | The gates shall be evaluated in the order stop, pause, max turns, budget, no progress, and the first failing gate shall decide the transition. | Order fixed | Transition table in 5.3 | U: Given pause and exhausted budget When planned Then the reason is `paused` | Baseline | FR-CTL-02 | M | M2 |
| RT-TRN-04 | The stop gate shall move a running task to `cancelling` with reason `stopped` and shall make the driver request host termination. | Show `stopping` until the host confirms | Termination unconfirmed: stay in `cancelling` (RT-DLG-10) | E: Given `stop` When the next gate runs Then the task is `cancelling` and `stopping` is shown | Baseline; AC-CTL-3, AC-CTL-8 | FR-CTL-02 | M | M4 |
| RT-TRN-05 | The pause gate shall prevent the next turn from starting and move the task to `waiting(paused)`; `resume` shall return it to `running` and re-evaluate all gates. | `pause` is P2 | - | E: Given `pause` set mid-turn When the turn ends Then no new turn starts and the task is `waiting(paused)` | AC-CTL-4 | FR-CTL-02 | M | M4 |
| RT-TRN-06 | In headless mode the pause shall be effective by denying the next `UserPromptSubmit` with reason `paused`, and every tool call shall continue to be decided under P1. | - | - | E: Given a headless session and `pause` When the next prompt hook runs Then it is denied with `paused` | PROPOSED: headless has no turn loop; Baseline gives P2 as "next UserPromptSubmit" | FR-CTL-02 | M | M4 |
| RT-TRN-07 | Plugness shall count turns itself: `turns_started` is the number of turns whose input was sent, counted per task across attempts; a turn is counted at step 8, once. | Counter in `usage.turn_no` | Count lost on crash: the row inserted at turn start keeps it | U: Given max_turns 3 When the 4th turn is planned Then `failed(max_turns)` | AC-CLS-2; PROPOSED: per-task scope | FR-CLS-01 | M | M2 |
| RT-TRN-08 | The effective maximum turns shall be `min(start, Live)`; if the effective value is lower than `turns_started`, the max-turns gate shall fail at the next plan. | - | `failed(max_turns)` | U: Given 5 turns done and Live max 3 When planned Then `failed(max_turns)` | AC-CLS-4 | FR-CLS-02 | M | M4 |
| RT-TRN-09 | The no-progress gate shall fail when the same tool with the same argument digest has repeated `N` consecutive times, or the Workcell diff digest has not changed for `N` consecutive turns. | `N` = effective `Check.no_progress.n` (default 5 `[PD-E08]`); effective value is `min` | `failed(no_progress)` | P: Given random call sequences When N repeats occur Then the gate fails and not before | AC-OCK-3 | FR-OCK-02 | M | M2 |
| RT-TRN-10 | The budget gate shall consult the Budget Guard and move the task to `waiting(budget_exhausted)` when any scope has reached its cap. | RT-CMP-17 | - | E: Given a cap reached When planned Then `waiting(budget_exhausted)` and no turn starts | AC-BUD-2 | FR-BUD-01 | M | M4 |
| RT-TRN-11 | Changes at P2 shall be applied before the input is sent, with the method `runtime_change`, `resume`, or `new_thread`, and shall be recorded by `config_applied(r)` with the applied items and the method. | - | - | E: Given a model change approved When the next turn starts Then `config_applied` lists model from/to | Baseline | FR-CTL-02 | M | M4 |
| RT-TRN-12 | If the driver cannot apply a tightening change, the turn shall not run and the task shall go to `failed(apply_failed)`. | - | T13 | F: Given a driver that errors on sandbox change When the turn is planned Then `failed(apply_failed)` and no input is sent | PROPOSED: a looser-than-effective sandbox must not run | FR-CTL-02 | M | M4 |
| RT-TRN-13 | `change-class` shall be an `approval` change for model and effort and a tighten-only change for maximum turns, both at P2. | See 4.7 | Without approval the model stays | E: Given change-class without approval When the turn starts Then the model is unchanged | AC-CTL-6, AC-CLS-3 | FR-CTL-02 | M | M4 |
| RT-TRN-14 | A directive shall be prepended to the next input and to every input while active, and shall be part of the re-injection block. | Block format 12.3 | - | E: Given `steer` set When two turns run Then both inputs start with the directive | AC-CTL-5, AC-BRF-4, AC-WKC-1 | FR-CTL-02, FR-WKC-01 | M | M4 |
| RT-TRN-15 | The assembled input shall pass the Input Shield before it is sent. | - | Shield `block`: the input is not sent; task `waiting(input)` | E: Given an input with a blocked pattern When assembled Then it is not sent | Baseline step 6 | FR-DEC-04 | M | M5 |
| RT-TRN-16 | After each turn the core shall update the Budget Guard from the reported usage and update the counters, before the next plan. | - | No usage: RT-CMP-20 | U: Given usage reported When the turn ends Then `usage` has a row for the turn | Baseline step 8 | FR-BUD-01 | M | M4 |
| RT-TRN-17 | When the agent reports completion, the core shall run Output Check (`running -> checking` by T06), and a `fail` result with retries left shall return the task to `running` with the check feedback added to the next input. | Retry limit effective = `min(start, Live)` | Limit reached: T09 | E: Given a failing check and limit 2 When the third report fails Then `failed(check_failed)` | Baseline step 9; FR-OCK-01 | FR-OCK-01 | M | M2 |

## 6 Task Ledger (LDG)

Parent requirements: FR-LDG-01 to FR-LDG-03, NFR-DATA-01, NFR-DATA-02, NFR-REL-01. Milestone M2 (single-session transitions), M4 (multi-agent transitions: epoch, delegation). Mode applicability: all: core.

### 6.1 States

| State | Meaning | Terminal | Allowed `reason` values |
| --- | --- | --- | --- |
| `queued` | Waiting for assignment | no | `new`, `requeued`, `lease_expired`, `host_lost`, `stalled`, `retry_backoff` |
| `claimed` | Dispatcher gave a lease; execution has not started | no | - |
| `running` | Executing | no | - |
| `waiting` | Waiting for external input | no | `input`, `approval`, `budget_exhausted`, `paused`, `dependency` |
| `checking` | Completion reported; Output Check running or awaiting acceptance | no | - |
| `reconcile` | Result of an external write is uncertain; check needed | no | `write_unconfirmed` |
| `cancelling` | Cancel requested; termination not confirmed | no | `cancel_requested`, `stopped`, `stalled` |
| `done` | Accepted | yes | - |
| `failed` | Failed | yes | `setup_failed`, `host_start_failed`, `tool_mismatch`, `max_turns`, `no_progress`, `retries_exhausted`, `check_failed`, `check_error`, `unreconciled`, `budget_exhausted`, `input_timeout`, `apply_failed`, `resume_failed`, `host_lost` |
| `cancelled` | Termination confirmed | yes | `cancelled` |

The `reason` values listed under `queued`, `cancelling`, `claimed`, `reconcile` and `resume_failed`, `apply_failed`, `host_lost`, `input_timeout` are `PROPOSED` names; the sources name `setup_failed`, `host_start_failed`, `tool_mismatch`, `max_turns`, `no_progress`, `retries_exhausted`, `unreconciled`, the five `waiting` reasons, and `budget_exhausted` (AC-BUD-6, see ISS-E-10).

### 6.2 Transitions

Common attributes of all rows: Parent FR-LDG-01 (and the cited FR where stated); priority M; milestone M2 unless the row says M4. Common side effects of every transition: one writer transaction updates `tasks.state`, `tasks.reason`, `tasks.updated`; appends a `state_transition` Trail record `{task, from, to, reason, trigger, actor, attempt}` in the same transaction; if the Trail append fails the transaction is rolled back and the transition does not happen (D6, AC-TRL-7). Rejection of a transition returns the error `transition_rejected` (PLG-9058) with a `cause` code; no row changes. `Actor` is the party whose request leads to the transition; the transition itself is always run by Plugness core code.

| ID | Transition | Trigger | Guard (all must hold) | Actor | Side effects (besides the common ones) | Rejection / error | Verification | Source |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| RT-LDG-05 (T01) | `queued -> claimed` | Dispatcher claim (session step 5) | Current state is `queued`; `not_before <= clock`; occupied slots of the Domain (tasks in `claimed`, `running`, `waiting`, `checking`, `reconcile`, or `cancelling`; DR-DSC-06) < effective concurrency limit (`Operations.dispatch.max_concurrent`); no Budget scope has reached its cap; the update affects exactly 1 row | Dispatcher | Set `lease_owner`, `lease_expires = clock + lease_ms`; `attempt_count += 1`; insert `leases` row; record the policy ID that justified the start (AC-DSC-5) | `claim_conflict` (0 rows), `concurrency_full`, `budget_closed` | P: Given N concurrent claims When run Then one succeeds | Baseline |
| RT-LDG-06 (T02) | `claimed -> running` | Session start step 12 | Tool list matched (step 11); `lease_owner` = caller; `lease_expires > clock` | Session (core run) | Create or complete the `attempts` row (`started = clock`); set `session_id`; start heartbeat | `lease_lost`; `tool_mismatch` is handled earlier by T19 | E: Given an expired lease When T02 is tried Then rejected `lease_lost` | Baseline |
| RT-LDG-07 (T03) | `claimed -> queued` | Lease expiry (sweeper) | State `claimed`; `lease_expires <= clock` | Dispatcher (sweeper) | Clear lease fields; mark the `leases` row `released(lease_expired)`; set `not_before` per RT-CMP-12; mark any attempt `aborted`; if `attempt_count >= retries.max` run T19 (`retries_exhausted`) instead of requeueing | none (idempotent no-op if state moved) | F: Given a worker killed after claim When the lease expires Then the task is `queued` | Baseline; AC-DSC-3 |
| RT-LDG-08 (T04) | `running -> waiting` | Approval pending, input needed (`question`), `pause` gate, budget gate | State `running`; `reason` in {`approval`, `input`, `paused`, `budget_exhausted`, `dependency`}; lease valid | Core run (from Control, Human Attach, Budget Guard, Hub) | Store `reason`; for `approval` link the `approvals` row; for `budget_exhausted` and `input` set `waiting_deadline` (RT-LDG-32); keep the lease alive by heartbeat | `transition_rejected(cause=bad_reason)` | E: Given `pause` When the turn ends Then `waiting(paused)` | Baseline |
| RT-LDG-09 (T05) | `waiting -> running` | Input arrived (`amend` or `submit` answer), approval decided (a denied or expired request gives the waiting call a refusal), `resume`, budget raise approved | State `waiting`; the event matches the `reason` (input to `waiting(input)`, approval to `waiting(approval)`, `resume` to `waiting(paused)`, approved raise to `waiting(budget_exhausted)`); `control.stop` not set; for `budget_exhausted` the gates pass again; lease valid | Operator, Main Agent, Hub, Human Attach | Clear `reason`, `waiting_deadline`; record the event ID in the Trail record | `event_mismatch`; stop set: `transition_rejected(cause=stopped)` (the Control command itself was already refused with `CONTROL_BAD_STATE`, reason `already_stopping` or `already_stopped`) | E: Given `waiting(budget_exhausted)` and an approved raise When processed Then `running` | Baseline |
| RT-LDG-10 (T06) | `running -> checking` | End of the turn (`Stop` hook or Codex turn completion). `plugness_report_done` during the turn is validated and recorded as `message(type=report)`; it changes no state and `plugness_collect` does not return it, because the final answer and the files are captured when the turn ends | State `running`; the report has `summary`, `artifacts` (keys within the task prefix), `evidence`; the attempt is the current attempt; attempt `contract_version` equals the task value | Sub-agent (tool call); transition run by core | Store artifact keys on the attempt; append `message(type=submit)`; start Output Check | `bad_report_format` (the task stays `running`, the tool returns the error); `stale_contract` | E: Given a report without evidence When submitted Then the task is still `running` | Baseline |
| RT-LDG-11 (T07) | `checking -> running` | Output Check `fail` with retries left; or `request_changes` | State `checking`; for check: `attempts.check_failures < retry_limit` (effective, `min(start, Live)`); for `request_changes`: valid epoch and `mode` | Core (check); Main Agent or operator (changes) | Increment `check_failures` (check path) or `contract_version` (changes path); store feedback for the next input | `retry_limit_reached` (see T09) | E: Given a failing check and 1 retry left When checked Then `running` | Baseline; PROPOSED: `request_changes` as a second trigger (needed by the delegation model) |
| RT-LDG-12 (T08) | `checking -> done` | Acceptance | State `checking`; Output Check result `pass` for the latest artifact version; acceptance valid (`plugness_accept` by Main Agent with current epoch and a valid per-session capability token, ADR-026, or operator `task accept`, or `Check.auto_accept: true`); accepted attempt and artifact version equal the checked ones; the attempt is not stale | Main Agent or operator | Append `acceptance` `{attempt_id, artifact_version, check_result_ref, accepted_by, rationale}`; end the attempt `submitted`; allow Workcell cleanup | `acceptance_invalid` with cause in {`check_not_pass`, `version_mismatch`, `stale_attempt`, `stale_coordinator`} | E: Given a pass with the wrong artifact version When accepted Then rejected | Baseline; FR-LDG-02 |
| RT-LDG-13 (T09) | `checking -> failed` | Output Check `fail` at the retry limit; or Output Check `error` that persists after the bounded re-run | State `checking`; `check_failures >= retry_limit`, or result `error` after the re-run | Core | `reason = check_failed` (fail) or `check_error` (error, ADR-018); for `error` a Human Attach request is created; end attempt `submitted` | none | U: Given the limit reached When the check fails Then `failed(check_failed)`; given a persistent `error` Then `failed(check_error)` | Baseline |
| RT-LDG-14 (T10) | `running -> reconcile` | Write tool response missing | State `running`; a `write_intent` with idempotency key exists without a `write_result` after `write.response_timeout` (default 60 s `[PD-E09]`) or at session loss | Core | `reason = write_unconfirmed`; reconcile procedure RT-REC-12 starts | none | F: Given a lost write response When detected Then `reconcile` | Baseline |
| RT-LDG-15 (T11) | `reconcile -> running` | Status query confirmed the effect or the absence of effect | State `reconcile`; `write_result` back-filled (effect present) or retry with the same key succeeded (effect absent) | Core | Back-fill `write_result{source: status_query}` | none | F: Given the effect present When status is queried Then `running` and no second write | Baseline |
| RT-LDG-16 (T12) | `reconcile -> failed` | Status unknown and human decision timed out | State `reconcile`; no `status_query` or no answer; the `approval` request of type `reconcile` timed out | Core | `reason = unreconciled` | none | F: Given no status query and no human answer When the timeout passes Then `failed(unreconciled)` | Baseline |
| RT-LDG-17 (T13) | `running -> failed` | No progress, maximum turns, host crash at the retry limit, driver cannot apply a change, second failure of the end-of-step Workcell commit for the same task (DR-SVL-02) | State `running`; the reason matches one of `no_progress`, `max_turns`, `host_lost` (with `attempt_count >= retries.max`), `apply_failed`, `retries_exhausted`, `setup_failed` (second commit failure only) | Core | End the attempt (`aborted` or `lost`); keep the Workcell until retention | none | E: Given N repeats When detected Then `failed(no_progress)` | Baseline |
| RT-LDG-18 (T14) | `queued -> cancelling` | Cancel request | State `queued`; request from Main Agent (current epoch), operator, or Control | Main Agent, operator | `reason = cancel_requested`; no host exists, so T18 follows at once in the same call (host termination is trivially confirmed) | `stale_coordinator`, `cancel_not_allowed` | E: Given a queued task When cancelled Then `cancelling` then `cancelled` | Baseline |
| RT-LDG-19 (T15) | `claimed -> cancelling` | Cancel request | State `claimed`; same requesters | Main Agent, operator | Release the lease row (`released(cancel)`); stop session setup if running | same | E: as T14 | Baseline |
| RT-LDG-20 (T16) | `running -> cancelling` | Cancel request, `stop` gate, Scaler stall stop | State `running`; requester allowed | Main Agent, operator, Control, Scaler | `reason` in {`cancel_requested`, `stopped`, `stalled`}; ask the driver to terminate the host | same | E: Given a running task When cancelled Then `cancelling` until the driver confirms | Baseline |
| RT-LDG-21 (T17) | `waiting -> cancelling` | Cancel request | State `waiting`; requester allowed | Main Agent, operator, Control | Expire pending approvals of the task (`denied(cancelled)`) | same | E: Given `waiting(approval)` When cancelled Then the approval is denied | Baseline |
| RT-LDG-22 (T18) | `cancelling -> cancelled` | Host termination confirmed | State `cancelling`; the driver reports process exit; no `write_intent` without `write_result` exists (else T23) | Driver | End the attempt `aborted`; late results are stored with `late: true` (RT-DLG-11) | none | F: Given no termination confirmation When time passes Then the task stays `cancelling` | Baseline |
| RT-LDG-23 (T19) | `claimed -> failed` | Session start step 6-11 failure; retries exhausted at requeue | State `claimed`; reason in {`setup_failed`, `host_start_failed`, `tool_mismatch`, `retries_exhausted`, `resume_failed`} | Core run | Release lease row; release resources in reverse order | none | F: Given step 9 fails When handled Then `failed(host_start_failed)` | PROPOSED: needed by Baseline, which fails tasks in steps 6-11 while they are `claimed`; accepted (ADR-018) |
| RT-LDG-24 (T20) | `waiting -> failed` | Waiting deadline passed; host lost while waiting | State `waiting`; `waiting_deadline <= clock`, or host process gone | Core (sweeper) | `reason = budget_exhausted` (from `waiting(budget_exhausted)`), `input_timeout` (from `waiting(input)`), `host_lost` (host gone); deny pending approvals | none | F: Given `waiting(budget_exhausted)` and no raise When the deadline passes Then `failed(budget_exhausted)` | PROPOSED: Baseline requires `waiting` to end in `failed`, but the original transition table has no such transition; accepted (ADR-018) |
| RT-LDG-25 (T21) | `running -> queued` | Host process exit confirmed with retries left | State `running`; heartbeat failed and the driver confirms process absence; `attempt_count < retries.max` | Core (recovery) | Mark the attempt `lost`; clear the lease; `reason = host_lost`; set `not_before` | none | F: Given a killed host When detected Then `queued` and the attempt is `lost` | PROPOSED: Baseline "return to queued", absent in the original transition table; accepted (ADR-018) |
| RT-LDG-26 (T22) | `cancelling -> queued` | Termination confirmed after a stall stop | State `cancelling` with `reason = stalled`; termination confirmed; `attempt_count < retries.max` (else T25) | Driver, Scaler | Same as T21 but the attempt is `aborted` | none | F: Given a stalled session When stopped and confirmed Then `queued` | PROPOSED: AC-SCL-2/5 require stop, confirmation, then re-queue; accepted (ADR-018) |
| RT-LDG-27 (T23) | `cancelling -> reconcile` | Termination confirmed but an unmatched `write_intent` exists | State `cancelling`; termination confirmed; unmatched intent | Driver | `reason = write_unconfirmed` | none | F: Given an unmatched intent When cancelled Then `reconcile` first | PROPOSED: Baseline "go through reconcile first"; accepted (ADR-018) |
| RT-LDG-28 (T24) | `reconcile -> cancelled` | Reconcile resolved after a cancel request | State `reconcile`; cancel request recorded earlier; status resolved or timed out | Core | Mark late results; `reason = cancelled` | none | F: Given T23 and status resolved When processed Then `cancelled` | PROPOSED: needed to leave `reconcile` after T23; accepted (ADR-018) |
| RT-LDG-42 (T25) | `cancelling -> failed` | Termination confirmed after a stall stop at the retry limit | State `cancelling` with `reason = stalled`; termination confirmed; `attempt_count >= retries.max` | Driver, Scaler | `reason = retries_exhausted`; end attempt `aborted` | none | U: Given the limit reached When a stalled session is stopped and confirmed Then `failed(retries_exhausted)` | PROPOSED: AC-SCL-2 and AC-SCL-3 together require it; accepted (ADR-018) |

Not allowed (rejected with `cancel_not_allowed`): cancel in `checking`, `reconcile`, `done`, `failed`, `cancelled`, `cancelling`. Not defined by the sources: cancel in `checking` and `reconcile`, and an acceptance timeout for `checking`; the rejection and the absence of a timeout are accepted (ISS-E-02, ADR-044).

### 6.3 Transition summary

| From \ To | queued | claimed | running | waiting | checking | reconcile | cancelling | done | failed | cancelled |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| queued | - | T01 | - | - | - | - | T14 | - | - | - |
| claimed | T03 | - | T02 | - | - | - | T15 | - | T19 | - |
| running | T21 | - | - | T04 | T06 | T10 | T16 | - | T13 | - |
| waiting | - | - | T05 | - | - | - | T17 | - | T20 | - |
| checking | - | - | T07 | - | - | - | - | T08 | T09 | - |
| reconcile | - | - | T11 | - | - | - | - | - | T12 | T24 |
| cancelling | T22 | - | - | - | - | T23 | - | - | T25 | T18 |
| done, failed, cancelled | - | - | - | - | - | - | - | - | - | - |

Total: 25 transitions (18 from the sources, 7 `PROPOSED`, accepted by ADR-018).

### 6.4 Data

The fields of `tasks` and `attempts` are those of NFR-DATA-01 and NFR-DATA-02. The column definitions are in Section 13.2. Additional columns marked `PROPOSED` are listed there.

| Field | Rule |
| --- | --- |
| `tasks.contract_version` | Integer starting at 1 when the task is created. It increases by 1 on `amend` and `request_changes`. |
| `tasks.epoch` | Meaningful only on the root task (`parent_task_id` is null). Starts at 0; see RT-LDG-33. |
| `tasks.attempt_count` | Number of claims (T01) of the task. |
| `tasks.origin` | `plugness` or `host` (RT-SES-20). |
| `attempts.outcome` | `submitted` (the attempt ended after a report), `aborted` (stopped by Plugness or by a lease or cancel), `lost` (host process vanished). Null while the attempt runs. |
| `attempts.fingerprint` | The Fingerprint digest (Section 10). |
| `attempts.artifact_keys` | JSON array of artifact keys. |

### 6.5 Requirements (rules beyond single transitions)

| ID | Requirement | Parameters / Defaults | Failure behavior | Verification | Source | Parent | Pri | MS |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| RT-LDG-01 | The Ledger shall implement exactly the 10 states of Section 6.1 and the transitions of Section 6.2. | Immutable definition | - | P: Given random (state, event) pairs When applied Then the next state is in Table 6.3 or the event is rejected | AC-LDG-1; ADR-006 | FR-LDG-01 | M | M2 |
| RT-LDG-02 | A transition not listed in Section 6.2 shall be rejected with `transition_rejected(cause=undefined_transition)`, and no row shall change. | - | reject | P: Given random pairs not in the table When attempted Then rejected and the row is unchanged | AC-LDG-6; D4 | FR-LDG-01 | M | M2 |
| RT-LDG-03 | A transition and its `state_transition` Trail record shall be written in one writer transaction. | `BEGIN IMMEDIATE` | Rollback on any failure | F: Given a kill between the update and the Trail insert When recovered Then neither or both exist | AC-LDG-2; AC-TRL-7 | FR-LDG-01, NFR-REL-01 | M | M2 |
| RT-LDG-04 | An agent shall not be able to request a state transition: the only agent-callable Ledger operations are `plugness_report_done` and read-only tools, and a transition shall be run only by Plugness core code. | - | Other tools absent from the Tool Port | E: Given an agent session When tools are listed Then there is no tool that writes `tasks.state` except report_done | AC-LDG-3 | FR-LDG-02 | M | M2 |
| RT-LDG-29 | A rejected transition shall return the error `transition_rejected` with fields `from`, `to`, `cause`, and shall write a `state_transition` record with `rejected: true` only for causes `stale_coordinator`, `lease_lost`, `acceptance_invalid`, and `brief_modified` (resume refused because `brief.md` no longer matches `brief_hash`). | Other rejections are not recorded | - | U: Given a stale epoch When accept is called Then the Trail has a rejected record | PROPOSED: security-relevant rejections are evidence | FR-LDG-01 | S | M2 |
| RT-LDG-30 | The `tasks` row shall hold the fields of NFR-DATA-01 with the value rules of Section 6.4. | - | - | U: Given a created task When read Then all fields have the stated types | NFR-DATA-01 | NFR-DATA-01 | M | M2 |
| RT-LDG-31 | The `attempts` row shall hold the fields of NFR-DATA-02, shall be created at session start step 9, and shall have `ended` and `outcome` set exactly once. | - | A second end is ignored | U: Given an ended attempt When ended again Then unchanged | NFR-DATA-02; AC-INS-4 | NFR-DATA-02 | M | M2 |
| RT-LDG-32 | A `waiting` task with reason `budget_exhausted` or `input` shall fail through T20 when `waiting_deadline` passes; the deadline is `clock + Budget.spec.waiting_timeout` for `budget_exhausted` and `clock + Project.spec.approvals.timeout` for `input`. | `Budget.spec.waiting_timeout` default 1 h `[PD-B8]`; `Project.spec.approvals.timeout` default 15 m `[PD-E04]`; approval waits use the approval timeout too | `failed(budget_exhausted)` for `budget_exhausted`; `failed(input_timeout)` for `input` | F: Given a deadline in the past When the sweeper runs Then `failed` | Baseline; value PROPOSED | FR-BUD-03 | M | M4 |
| RT-LDG-33 | The root task shall hold the coordinator `epoch`; the core shall add 1 to it, atomically, whenever a Main Agent session starts or restarts, and shall pass the new value to that session. | Initial value 0; first Main Agent start gives 1 | - | E: Given two Main Agent starts When both complete Then epochs are 1 and 2 | Baseline | FR-DLG-05 | S | M4 |
| RT-LDG-34 | Every mutating Main Agent operation (`delegate`, `accept`, `cancel`, `request_changes`) shall carry an epoch, and the core shall reject a request whose epoch differs from the root task's epoch with `stale_coordinator`. | Compared with the root of the task tree (at most 2 levels) | `stale_coordinator`; no change | E: Given a restarted Main Agent (epoch 2) When the old one (epoch 1) calls accept Then rejected | Baseline | FR-DLG-05 | S | M4 |
| RT-LDG-35 | Operator operations (`task accept`, `task cancel`) shall not carry an epoch and shall not be fenced by it. | - | - | U: Given epoch 2 When an operator cancels Then accepted | PROPOSED: the operator is the authority above the coordinator | FR-DLG-05 | S | M4 |
| RT-LDG-36 | A lease shall be granted by T01 for the duration `lease_ms` read at claim time, shall be extended only by the owner's heartbeat by the same `lease_ms`, and shall not be changed by a later configuration change. | `lease_ms` stored in `leases`; heartbeat interval `Operations.dispatch.heartbeat` (default 1 m, at most `lease_ms / 3`) `[PD-E02]` | Heartbeat from a non-owner: `lease_lost` | E: Given a lease config change after claim When the heartbeat runs Then the extension equals the original `lease_ms` | AC-DSC-2, AC-DSC-4; Baseline | FR-DSC-01, FR-DSC-02 | M | M2 |
| RT-LDG-37 | A lease sweeper shall run at daemon start, at every claim, and every sweep interval (the release constant 10 s, not a configuration field), and shall run T03 for expired `claimed` tasks and the recovery of RT-REC-03 for expired `running` tasks. | Sweep interval 10 s `[PD-E02]` | - | F: Given an expired lease When the sweeper runs Then the task is requeued | AC-DSC-3 | FR-DSC-01 | M | M2 |
| RT-LDG-38 | The acceptance of a task shall require both a passing Output Check on the exact artifact version and a valid acceptance request, and `Check.auto_accept: true` shall be recorded as the delegated operating policy in the `acceptance` record. | `auto_accept` default false | `acceptance_invalid` | E: Given pass and no acceptance When time passes Then still `checking` | Baseline | FR-LDG-02 | M | M2 |
| RT-LDG-39 | An Output Check result `error` shall not be treated as `pass`; the core shall re-run the check a bounded number of times (default once) and create a Human Attach request, and if the result is still `error` the task shall go through T09 to `failed(check_error)` (ADR-018); the `check_result` record shall keep `result: error`. | - | - | U: Given a check command that crashes When evaluated Then one re-run, then T09 `failed(check_error)`, and the evidence says `error` | AC-OCK-6; PROPOSED: the transition for `error` is not stated; accepted (ADR-018) | FR-OCK-01 | M | M2 |
| RT-LDG-40 | The Ledger shall offer read-only MCP tools (`plugness_status`, `plugness_collect`) and its default backend shall be SQLite. | - | - | E: Given a running task When `plugness_status` is called Then state, attempts and summary progress are returned | AC-LDG-4, AC-LDG-5 | FR-LDG-03 | M | M2 |
| RT-LDG-41 | The Handle mapping in `handles` shall be updated by compare-and-set on `(handle, expected_session_id)` and a Handle shall point to at most one active session. | Unique index on active handle | CAS failure: retry or `handle_conflict` | P: Given concurrent updates When run Then at most one active session per handle | AC-HDL-2, AC-HDL-4 | FR-LDG-01 | M | M4 |

## 7 Delegation Lifecycle (DLG)

Parent requirements: FR-DLG-01 to FR-DLG-05, FR-OPS-03. Milestone M4. Mode applicability: all: core (MCP tools `plugness_*`, library and CLI operations of the same names).

### 7.1 Concept mapping

| Concept (environment definition) | Implementation |
| --- | --- |
| Role | Blueprint (immutable, hashed) |
| Task | `tasks` row |
| Delegation contract | Rendered Brief with `contract_version` |
| Instance | Host session with a session ID |
| Execution attempt | `attempts` row linking instance, contract version, and Fingerprint |
| Artifact | Artifact Store object with key and checksum |
| Acceptance | Trail `acceptance` record linking attempt ID, artifact version, and check result |

### 7.2 Message kinds

Hub message fields: `message_id` (unique, for duplicate removal), `domain`, `from`, `to`, `task_id`, `type`, `payload`, `chain` (list of Handles). Delivery is at least once; the receiver removes duplicates by `message_id`.

| `type` | Purpose | Payload | Ledger effect | Related tool |
| --- | --- | --- | --- | --- |
| `assign` | Assignment | `{goal, inputs, done_criteria, scope, budget}` | Creates the task in `queued` (`contract_version=1`) | `plugness_delegate` |
| `amend` | Change of conditions | `{mode: "add" or "replace", changes}`; `mode` is required | `contract_version += 1`; also the carrier of an answer to a `question` (`mode: add`, `answers`) | `plugness_request_changes` |
| `question` | Question | `{question, needed}` | `running -> waiting(input)` (T04) | `plugness_hub_send` |
| `progress` | Progress report | `{summary, artifacts?}` | None | `plugness_hub_send` |
| `submit` | Result submission | `{summary, artifacts, evidence, unverified}` | `running -> checking` (T06) when the turn ends | `plugness_report_done` (recorded), then Delivery |
| `cancel` | Cancel request | `{reason}` | `-> cancelling` (T14-T17) | `plugness_cancel` |

`replace` replaces the earlier conditions. `add` adds to them. There is no message that resets all conditions. A message without `mode` for `amend`, or with a `type` outside this set, is sent to `hub_dead`.

### 7.3 Operations and guards

| Operation | Caller | Input | Validation | Result |
| --- | --- | --- | --- | --- |
| `plugness_delegate` | Main Agent | `blueprint`, `task{goal, inputs, done_criteria, scope}`, `budget?`, `epoch` | Caller's Blueprint has `delegate`; target in Dispatch Table; `scope` and `budget` not above the Main Agent's values; epoch valid; Domain equal; artifact keys in `inputs` exist (`artifact_not_found`) | Creates task `queued`, renders the Brief, writes `delegation` records `created` and `assigned` (two records); returns `task_id`, `handle`, `contract_version`, `state` |
| `plugness_status` | Main Agent | `task_id` | Same Domain | State, attempts, summary progress |
| `plugness_collect` | Main Agent | `task_id` | Same Domain | Submission, artifact locations, Output Check result, unverified scope, `stale`, `stale_diff`, `late` flags |
| `plugness_accept` | Main Agent | `task_id`, `attempt_id`, `rationale`, `epoch` | RT-LDG-12 | `state: done` or rejection cause |
| `plugness_request_changes` | Main Agent | `task_id`, `changes`, `mode`, `epoch` | Task in `checking` or `running`; epoch valid | New `contract_version` |
| `plugness_cancel` | Main Agent | `task_id`, `epoch` | RT-LDG-18..21 | `state: cancelling` |
| `plugness_report_done` | Sub-agent | `task_id`, `summary`, `artifacts`, `evidence` | RT-LDG-10 | `state: running`; T06 follows when the turn ends |

### 7.4 Requirements

| ID | Requirement | Parameters / Defaults | Failure behavior | Verification | Source | Parent | Pri | MS |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| RT-DLG-01 | The delegation tools shall be exposed only in the tool list of a Blueprint that has `Blueprint.delegate`. | - | Absent otherwise | E: Given a Blueprint without `delegate` When tools are listed Then no `plugness_delegate` | Baseline | FR-DLG-01 | M | M4 |
| RT-DLG-02 | `plugness_delegate` shall create the task in `queued`, render the Brief, and write two separate Trail `delegation` records, `created` (instance prepared) and `assigned` (conditions given). | `contract_version = 1` | If assignment fails after creation the task remains `queued` with the `created` record only | F: Given a failure between the two writes When recovered Then the task is `queued` and a single `created` record exists | Baseline | FR-DLG-01 | M | M4 |
| RT-DLG-03 | A delegation shall be rejected when its `scope` or `budget` is larger than the delegating Main Agent's own scope or remaining budget. | - | `delegation_exceeds_authority` | U: Given a Main Agent with budget 10 When it delegates budget 20 Then rejected | Baseline | FR-DLG-01 | M | M4 |
| RT-DLG-04 | A Sub-agent shall not be able to create a Sub-agent; a request for another agent shall be sent to the Main Agent through the Hub. | Two levels only | `delegate_denied` in the decision | E: Given a Sub-agent When it calls delegate Then denied at stage 4 | Baseline | FR-DLG-01 | M | M4 |
| RT-DLG-05 | The Hub message kinds shall be exactly `assign`, `amend`, `question`, `progress`, `submit`, `cancel` with the payloads and effects of Section 7.2. | - | Others go to `hub_dead` | U: Given type `foo` When sent Then `hub_dead` | Baseline | FR-DLG-01 | M | M4 |
| RT-DLG-06 | An `amend` message shall carry `mode` (`add` or `replace`); a message without it shall be dead-lettered, and `replace` shall replace earlier conditions while `add` shall extend them. | Required field | `hub_dead` | U: Given amend without mode When sent Then dead-lettered | Baseline | FR-DLG-02 | M | M4 |
| RT-DLG-07 | `contract_version` shall start at 1 and increase by 1 for every accepted `amend` or `request_changes`; each `attempts` row shall store the version in force when it started. | - | - | U: Given two amends When applied Then version 3 | Baseline | FR-DLG-02 | M | M4 |
| RT-DLG-08 | A result whose attempt `contract_version` is lower than the task's current version shall be `stale`, shall not become an acceptance candidate automatically, and `plugness_collect` shall return `stale: true` with the list of changed conditions. | `stale_diff` = list of `{field, old, new}` | Accept of a stale attempt: `acceptance_invalid(stale_attempt)` | E: Given an amend after the attempt began When collected Then `stale: true` | Baseline; FR-DLG-02 | FR-DLG-02 | M | M4 |
| RT-DLG-09 | An amendment to a running Sub-agent shall be delivered as a directive block (`source="main-agent"`) before its next input. | Block format 12.3 | - | E: Given an amend When the next turn starts Then the input begins with the directive | PROPOSED: the sources define the message but not the delivery path to a running host | FR-DLG-02 | S | M4 |
| RT-DLG-10 | Cancel shall be a request: it shall move the task to `cancelling` and shall not move it to `cancelled` until the driver reports host termination. | `stopping` shown to the operator | Unconfirmed: stays `cancelling`; operator warning after `cancel.confirm_warn` (default 60 s `[PD-E11]`) | F: Given a host that ignores terminate When cancel is called Then the task stays `cancelling` | Baseline; AC-CTL-8, AC-SCL-5 | FR-DLG-03 | M | M4 |
| RT-DLG-11 | A tool result or artifact that arrives after a cancel request and before termination confirmation shall be stored with `late: true` and shall not be merged automatically. | Marker on `artifact_index.late` and in the Trail | - | F: Given a result after cancel When it arrives Then `late: true` and not collected as accepted | Baseline | FR-DLG-03 | M | M4 |
| RT-DLG-12 | On confirming termination, the driver shall look for `write_intent` records without `write_result` for the task, and if one exists the task shall go through `reconcile` (T23, T24) before it becomes `cancelled`. | - | - | F: Given an unmatched intent When termination is confirmed Then `reconcile` | Baseline | FR-DLG-03, FR-DLG-04 | M | M4 |
| RT-DLG-13 | Ending a session shall remove only the host process and the Workcell; artifacts, Ledger rows, and Trail records shall be deleted only after their retention period. | Defaults in 9.6 | - | I: Given the cleanup code When read Then it has no delete of artifacts or Ledger | Baseline | FR-DLG-03 | M | M4 |
| RT-DLG-14 | An artifact referenced by another task shall not be deleted. | `artifact_index.ref_tasks` | Deletion returns `artifact_referenced` | U: Given a referenced artifact When retention passes Then not deleted | Baseline | FR-DLG-03 | M | M4 |
| RT-DLG-15 | `plugness_accept` shall succeed only if the attempt's Output Check is `pass`, the artifact version equals the checked one, the attempt is not stale, the epoch is current, and for role `agent` the call carries the valid per-session capability token issued at session start (ADR-026); a report of completion alone shall not be accepted. | - | `acceptance_invalid(cause)` | E: Given a Sub-agent report without a passing check When accept is called Then rejected | Baseline | FR-LDG-02 | M | M4 |
| RT-DLG-16 | The `plugness_collect` result shall contain: submission, artifact locations, Output Check result, unverified scope, `stale`, `stale_diff`, and `late` flags. | - | - | U: Given a submitted task When collected Then all keys exist | Baseline | FR-DLG-01 | M | M4 |
| RT-DLG-17 | A question from a Sub-agent shall move the task to `waiting(input)` and an `amend(mode: add, answers)` from the Main Agent shall return it to `running`. | - | Wait timeout: RT-LDG-32 | E: Given a question When answered Then `running` | Baseline; PROPOSED: no message type for the answer | FR-DLG-01 | M | M4 |
| RT-DLG-18 | The Hub shall deliver only by the routing table, shall not use a model, and shall send messages that fail schema validation to `hub_dead`. | Queue bound `hub.max_queue` default 1000 `[PD-E12]`; above it new messages are rejected | `backpressure` | F: Given 1001 queued messages When one more is sent Then rejected | AC-HUB-3, AC-HUB-4, AC-HUB-6 | FR-DLG-01 | M | M4 |
| RT-DLG-19 | Delegation operations shall be recorded in the Trail with kinds `delegation` and `message`, and each automatic start shall carry the ID of the operating policy. | - | - | U: Given a delegate call When made Then records exist | AC-DSC-5 | FR-DLG-01 | M | M4 |
| RT-DLG-20 | Coordinator operations shall be fenced by the epoch of RT-LDG-34. | - | `stale_coordinator` | E: as RT-LDG-34 | Baseline | FR-DLG-05 | S | M4 |

## 8 Recovery and Idempotency (REC)

Parent requirements: NFR-REL-01 to NFR-REL-04, FR-DLG-04, FR-DLG-05, NFR-AVL-01. Milestone M3 (core cases), M4 (multi-agent cases).

### 8.1 Failure-by-failure matrix

| # | Failure | Detection | State at the time | Recovery action | Outcome / reason | Records |
| --- | --- | --- | --- | --- | --- | --- |
| F1 | Plugness process killed during a Live write | At the next start of any Plugness process (recovery routine R0) | A temp file may exist; the rename is atomic | Delete `*.tmp` files in `.plugness/live/` older than the lock; compare the revision of each file with the last `history.jsonl` line; if a file is ahead append the missing history line and a `config_change` record with `recovered: true` | Live state is either the old or the new content | `config_change(recovered)` |
| F2 | Process killed during a Trail append | Next open of the DB | SQLite transaction atomic | None needed; the chain is intact | No partial record | none |
| F3 | Process killed during a Ledger transition | Next open of the DB | Transaction rolled back | Resume from the state before the transition; the trigger is replayed by its source (sweeper, driver, caller) | No transition happened | none |
| F4 | Host process crash | Heartbeat failure; driver sees process exit | `running` with no host | Mark the attempt `lost`; if `attempt_count < retries.max` run T21 (`queued`, backoff); otherwise T13 (`failed(retries_exhausted)`); resume from the last Workcell commit and the stored session ID | `queued(host_lost)` or `failed` | `state_transition`, `host_event` |
| F5 | Lease expiry | Sweeper (RT-LDG-37) | `claimed` or `running` with `lease_expires <= clock` | `claimed`: T03. `running`: treat as F4 after the driver confirms the process is absent; if the process is alive the owner is told `lease_lost` and shall stop | `queued(lease_expired)` | `state_transition` |
| F6 | Daemon restart | Routine R0 at daemon start | Leases and queue in DB | Run R0: (1) delete stale temp files; (2) reconcile Live (F1); (3) sweep leases; (4) expire approvals past their timeout (deny); (5) re-run Output Check for `checking` tasks that have no `check_result` for the latest artifact version; (6) continue any `reconcile` tasks | State restored from DB | `config_change(recovered)`, `approval_decision(timeout)` |
| F7 | SQLite lock contention (`SQLITE_BUSY`) | Busy error after `store.busy_timeout` | any | Retry the statement with the busy timeout; a Ledger transition that still fails returns `store_busy` to the caller and changes nothing; a Trail append that fails makes the decision `deny` (`trail_write_failed`) | No state change; callers retry | log only |
| F8 | Live file corrupt | Read validation (Section 4.8) | any | All decisions in the scope are `deny/live_corrupt` until an operator repairs with `rebuild_from_history` | Fail-closed | `doctor` finding |
| F9 | Trail write failure (disk full, DB error) | Append error | any | The decision in progress is `deny`; Ledger transitions that need a record fail; the daemon sets a health flag `trail_unavailable`; headless hooks deny every security event | Fail-closed | stderr log with PLG-9005 |
| F10 | Lost write-tool response | Intent without result after `write.response_timeout` | `running` | Reconcile (Section 8.5) | `reconcile` | `write_intent`, `write_result` |
| F11 | Old coordinator reappears | Epoch check | any | Reject with `stale_coordinator` (RT-LDG-34) | No change | rejected record |
| F12 | Backend disconnect (remote store) | Backend error | any | Write operations fail; decisions are `deny`; read-only Reader queries continue from the local snapshot | Fail-closed | log |
| F13 | Main Agent restart | New Main Agent session start | root task `running` | Bump the epoch; the new agent reads Ledger and `handoff.md`; compares with live runtime state | Old agent fenced | `state_transition` |
| F14 | Process killed during Output Check | Daemon or next run | `checking` | Re-run the check (idempotent, a new `check_result` per run) | State unchanged | `check_result` |
| F15 | Process killed between artifact store and diff store | R0 | `checking` or terminal | Workcell kept; the next cleanup tries again; artifacts are write-once, so a retry with identical content is a no-op | No loss | `session_end(cleanup_failed)` |

F1-F13 are from the baseline (F7 and F9 are the SQLite-lock and Trail-failure cases named by NFR-REL-03; F12, F13 from the baseline failure-recovery rules). F14 and F15 are `PROPOSED`.

### 8.2 Requirements

| ID | Requirement | Parameters / Defaults | Failure behavior | Verification | Source | Parent | Pri | MS |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| RT-REC-01 | A process kill at any instruction shall leave Ledger and Trail consistent: every Ledger transition has its Trail record or neither exists, and the hash chain verifies. | WAL mode | - | F: Given a kill injected at 100 random points of a transition When recovered Then `trail verify` passes and Ledger state is valid | NFR-REL-01 | NFR-REL-01 | M | M2 |
| RT-REC-02 | The SQLite connection shall use WAL mode, `busy_timeout` = `store.busy_timeout` (default 5000 ms `[PD-E13]`), `synchronous=FULL` for the Trail and Ledger, and `foreign_keys=ON`. | See column | Open failure: all decisions `deny` | I: Given the DB handle When PRAGMAs are read Then the values match | Baseline; PROPOSED: pragma values | NFR-DATA-03 | M | M2 |
| RT-REC-03 | When a host process has crashed, the core shall mark the attempt `lost`, then run T21 if `attempt_count < retries.max`, else T13 with reason `retries_exhausted`, and shall resume later from the stored session ID and the last Workcell commit. | `retries.max` from `Operations.scale` (default 3 `[PD-E14]`) | - | F: Given a killed fake host When detected Then the attempt is `lost` and the task `queued` | Baseline; AC-INS-4, AC-SVL-1 | NFR-REL-03 | M | M2 |
| RT-REC-04 | The core shall detect a lost host by heartbeat failure or process exit and shall confirm process absence through the driver before it marks the attempt `lost`. | Heartbeat `Operations.dispatch.heartbeat` (default 1 m); failure after 2 misses | If the process is alive the owner is stopped (`lease_lost`) | F: Given a hung host When two heartbeats are missed Then the driver terminates it, then `lost` | Baseline; PROPOSED: miss count | NFR-REL-03 | M | M2 |
| RT-REC-05 | After a daemon restart the core shall run routine R0 (F6) before it serves any claim. | - | R0 failure: the daemon does not start; error PLG-9065 | F: Given a stale temp file and an expired lease When the daemon starts Then both are handled before the first claim | Baseline | NFR-REL-03 | M | M3 |
| RT-REC-06 | Where the SQLite lock cannot be obtained within `store.busy_timeout`, a Ledger transition shall return `store_busy` without change, and a decision shall be `deny` with `trail_write_failed`. | - | As stated | F: Given an external writer holding the lock for 10 s When a decision is made Then deny | NFR-REL-03 | NFR-REL-03 | M | M2 |
| RT-REC-07 | When the Trail cannot be written, no call shall be allowed: decisions are `deny`, the daemon shall set `trail_unavailable`, and `doctor` shall report it. | - | - | F: Given a full disk When a tool call arrives Then deny | AC-TRL-7; Baseline | NFR-REL-03 | M | M2 |
| RT-REC-08 | At start, the core shall delete stale Live temp files and shall bring `history.jsonl` and the Live files to agree: if a file's revision exceeds the last history revision the core shall append the missing history line and a `config_change(recovered: true)` record marked `backfilled` (ADR-025). | - | If the file cannot be explained by one missing line the Live store is corrupt | F: Given a kill after replace and before history append When restarted Then history and Trail contain the change | Baseline | NFR-REL-03 | M | M4 |
| RT-REC-09 | The coordinator ownership of a task tree shall be defined by the root `epoch`; the core shall raise it at every Main Agent start and shall reject any mutating request with another epoch. | RT-LDG-33, RT-LDG-34 | `stale_coordinator` | E: as RT-LDG-34 | Baseline | FR-DLG-05 | S | M4 |
| RT-REC-10 | The core shall update `handoff.md` in the Session Volume at the end of each step, with the seven items of Section 8.3, written atomically by temp file and replace. | One file per attempt; size at most 16 KiB `[PD-E15]` | Write failure: step is not marked complete; error logged | U: Given a completed step When it ends Then `handoff.md` has the seven sections | AC-SVL-4; Baseline | FR-SVL-02 | M | M2 |
| RT-REC-11 | The hand-off file shall not contain internal reasoning of the agent; items 1, 2, 3, 4, 7 shall be generated by the core from the Trail, Ledger, and Workcell diff; items 5 and 6 shall contain only text submitted by the agent. | - | - | I: Given the generator When read Then items 5-6 come only from submitted fields | Baseline | FR-SVL-02 | M | M2 |
| RT-REC-12 | The core shall follow the reconcile procedure of Section 8.5 for every write whose result is unknown. | Section 8.5 | `failed(unreconciled)` | F: Given a lost response When reconcile runs Then the steps of 8.5 occur in order | Baseline | FR-DLG-04 | M | M4 |
| RT-REC-13 | A write tool shall receive an idempotency key generated by the connector framework; two calls with the same key shall give the same result and shall not repeat the effect. | Key = `digest(domain, task_id, tool, input_digest, call_seq)` `[PD-E16]` | Tool without key support: Policy `ask` and a `validate` warning | F: Given the same key twice When called Then one effect | AC-PCN-7 | FR-DLG-04, NFR-REL-02 | M | M5 |
| RT-REC-14 | After a Backend disconnect the core shall make write operations fail and decisions `deny`, and shall continue read-only Reader queries from the local snapshot. | - | - | F: Given a disconnect When Reader queries Then answered | Baseline | NFR-REL-03 | M | M5 |
| RT-REC-15 | After a restart of a Main Agent the core shall make Ledger state, contract versions, artifacts, and acceptances available through `plugness_status` and `handoff.md` so that the new agent can reconcile them with the runtime. | - | - | E: Given a restart When status is called Then all tasks of the tree are listed | Baseline | FR-DLG-05 | S | M4 |

### 8.3 Hand-off file contents

`handoff.md` has the following sections in this order (Baseline). Section 13.4 gives the file format.

| # | Content | Source of content |
| --- | --- | --- |
| 1 | Current goal and constraints that do not change | Core: Brief and effective limits |
| 2 | Completed changes and the location of results | Core: Workcell diff and artifact index |
| 3 | Verification run and its actual result | Core: `check_result` records |
| 4 | Failed attempts and the reason | Core: Ledger attempts and Trail |
| 5 | Facts that are still uncertain | Agent: submitted text |
| 6 | The smallest next task | Agent: submitted text |
| 7 | Identifiers (idempotency keys) of external actions that shall not be repeated | Core: `write_intent` and `write_result` records |

### 8.4 Coordinator ownership (summary)

Epoch rules are in RT-LDG-33 to RT-LDG-35. The old coordinator is not stopped; its requests are rejected, which is called fencing.

### 8.5 External write reconciliation procedure

| Step | Action | Owner |
| --- | --- | --- |
| 1 | Before the call: append `write_intent {idempotency_key, tool, input_hash}` to the Trail | Connector framework |
| 2 | Call the tool and pass the idempotency key | Connector framework |
| 3 | On a response: append `write_result {idempotency_key, outcome}` | Connector framework |
| 4 | If there is an intent and no result after `write.response_timeout` (or at session loss): run T10 (`reconcile`) | Core |
| 5 | If the connector declares `status_query`: call it with the key; if the effect exists, append `write_result{source: status_query}` and run T11; if not, retry once with the same key, and on success append `write_result` and run T11 | Core |
| 6 | If there is no `status_query` or no answer: stay in `reconcile`, create an approval request of type `reconcile`, and notify through the Notifier | Core, operator |
| 7 | If no decision arrives within the approval timeout: T12 (`failed(unreconciled)`). Do not decide success or failure | Core |

For connectors of type `sql` and `http`, `idempotency` and `status` queries shall be declared. A write tool without the declaration starts at Policy `ask`, and `validate` shall warn (Baseline).

## 9 Action Trail (TRL)

Parent requirements: FR-TRL-01, FR-TRL-02, NFR-SEC-05, NFR-DATA-04. Milestone M2. Mode applicability: all: core (writes); recording path per host: Claude `hook` before the call, Codex `approval` path before the call and `host_event` after the call, other Codex events after the call.

### 9.1 Record schema

| Field | Type | Rule |
| --- | --- | --- |
| `schema` | integer | Record schema version; starts at 1. `PROPOSED` (the sources require a record schema integer, NFR-DC-06) |
| `seq` | integer >= 1 | Contiguous number inside one Domain. The first record has `seq = 1` |
| `domain` | text | Domain ID. One chain per Domain; chains do not mix (AC-DOM-2) |
| `type` | text | Event kind (Section 9.2) |
| `time` | integer | `clock` as read by the core (RT-DEC-16) |
| `session` | text or null | Session ID |
| `task` | text or null | Task ID |
| `attempt` | text or null | Attempt ID |
| `actor` | text | `agent`, `operator`, `plugness`, or `host` |
| `live_revision` | integer | Live revision at record time; 0 if none |
| `payload` | object or null | Kind-specific content; secrets masked. Null after retention deletion or in `hash_only` mode |
| `payload_digest` | text | `digest(payload)` as stored; for `hash_only` the digest of the full masked payload. `PROPOSED`, see RT-TRL-07 |
| `prev_hash` | text | `hash` of record `seq - 1`; 64 zeros for `seq = 1` (`PROPOSED` genesis value) |
| `hash` | text | Lowercase hex SHA-256 (RT-TRL-05) |

### 9.2 Event kinds and payloads

Event kinds 1-19 are from the baseline. The payload field lists are `PROPOSED` (the sources name the kinds but not their contents). Kinds 20-22 are `PROPOSED` additions required by other rules of the sources; they are accepted (ADR-031, ISS-E-11).

| # | Kind | Actor | Payload fields |
| --- | --- | --- | --- |
| 1 | `session_start` | plugness | `host`, `host_version`, `fingerprint` (digest), `snapshot_id`, `launched_by`, `workcell`, `outcome` (`started`, `refused`) |
| 2 | `session_end` | plugness | `outcome`, `final_state`, `cleanup` (`ok`, `cleanup_failed`) |
| 3 | `decision` | plugness | Fields of RT-DEC-16 |
| 4 | `shield` | plugness | `direction` (`input`, `output`), `source`, `result` (`pass`, `flag`, `block`), `rule_ids`, `score_milli` |
| 5 | `check_result` | plugness | `check`, `result` (`pass`, `fail`, `error`), `artifact_version`, `artifact_keys`, `exit_code`, `attempt` |
| 6 | `state_transition` | plugness | `from`, `to`, `reason`, `trigger`, `rejected` |
| 7 | `config_change` | operator, agent-control | `revision`, `scope`, `keys` (list of Live keys), `before_digest`, `after_digest`, `approval_id`, `recovered` |
| 8 | `config_applied` | plugness | `revision`, `items` (list of `{key, from, to}`), `method` |
| 9 | `approval_request` | plugness | `approval_id`, `kind` (`ask`, `live_change`, `reconcile`), `subject_digest`, `expires` |
| 10 | `approval_decision` | operator, plugness | `approval_id`, `outcome` (`approved`, `denied`, `timeout`, `cancelled`), `decided_by` |
| 11 | `control` | operator | `command`, `issuer`, `args_digest`, `steer_id` |
| 12 | `delegation` | agent, plugness | `step` (`created`, `assigned`), `task`, `parent`, `blueprint`, `contract_version`, `policy_id` |
| 13 | `message` | agent, plugness | `message_id`, `from`, `to`, `type`, `chain` |
| 14 | `acceptance` | agent, operator | `attempt_id`, `artifact_version`, `check_result_seq`, `accepted_by`, `auto_accept`, `rationale_digest` |
| 15 | `write_intent` | plugness | `idempotency_key`, `tool`, `input_hash` |
| 16 | `write_result` | plugness | `idempotency_key`, `outcome` (`success`, `failure`, `unknown`), `source` (`response`, `status_query`) |
| 17 | `host_event` | host | `event`, `summary`, `payload_digest`, `post_hoc` (true for events recorded after execution) |
| 18 | `redaction` | plugness | `target_seq`, `reason` (`retention`, `user_request`), `deleted_digest` |
| 19 | `egress` | plugness | `method`, `host`, `port`, `decision`, `bytes`, `status` |
| 20 | `cache_hit` | plugness | `key`, `blueprint_hash`, `created` (`PROPOSED`) |
| 21 | `usage_unknown` | plugness | `turn`, `estimated_micro_usd` (`PROPOSED`) |
| 22 | `unmanaged_session` | plugness | `session_id`, `source` (`session_file`, `process`) (`PROPOSED`, FR-HST-12) |

### 9.3 Append procedure

1. Mask secrets in the payload: replace each value that matches the Credential Broker's secret list with `[REDACTED:secret://<name>]`, and apply the personal-data patterns when `Project.retention.payload` is not `full`.
2. Apply the payload mode (RT-TRL-08).
3. Open `BEGIN IMMEDIATE`.
4. Read `(seq, hash)` of the last record of the Domain (none: `seq = 0`, `hash = 64 zeros`).
5. Set `seq = last + 1`, `prev_hash = last hash`; compute `payload_digest` and `hash`.
6. `INSERT`; the unique index on `(domain, seq)` rejects a duplicate.
7. `COMMIT`. If any step fails, the append fails and the caller applies RT-DEC-17 (decisions) or rolls back its own transaction (Ledger).

### 9.4 Retention and deletion

| Item | Rule |
| --- | --- |
| Modes | `Project.retention.payload`: `full`, `redacted` (default), `hash_only` |
| Defaults | Trail 365 days, Ledger 365 days, session volumes 30 days (`Project.retention`; NFR-DATA-04) |
| Expiry | After the retention period, the `payload` body is set to null, `payload_digest` remains, and a `redaction` record is appended |
| User request | Same procedure; the deletion itself is recorded |
| Never | A Trail record is never deleted or changed in any other field |
| Chain | Because `hash` is computed with `payload_digest` and not the body (RT-TRL-05), chain verification still passes after body deletion |

### 9.5 Verify and replay

| Operation | Behavior |
| --- | --- |
| `trail.verify` (Domain) | Recompute the chain from `seq = 1`: check `seq` is contiguous, `prev_hash` equals the previous `hash`, `hash` matches recomputation, `payload_digest` matches a non-null payload, and each `redaction` targets an existing `seq`. If `expected_head` is given, compare it with the last `hash`. Output per Domain: `{ok, checked, first_mismatch_seq, cause}` with `cause` in `gap`, `prev_mismatch`, `hash_mismatch`, `payload_mismatch`, `head_mismatch`. |
| `trail replay <session>` | For each `decision` record of the session: load the snapshot named by `snapshot_id`; rebuild the Live state at `live_revision` from `history.jsonl`; take `tool_input` from the record; use the recorded `extension_results` and `time` as `clock`; call `decide`; compare `decision`, `reason`, `rule_id`, `stages`. Output per record: `match`, `mismatch`, or `skipped(cause)`. |
| Full replay | Possible only for sessions stored with `payload: full` |
| Partial replay | For other sessions the replay checks only that `rule_id` exists in the snapshot and that equal `input_digest` values gave equal decisions |

### 9.6 Requirements

| ID | Requirement | Parameters / Defaults | Failure behavior | Verification | Source | Parent | Pri | MS |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| RT-TRL-01 | The Trail shall be append-only: no operation of the core shall update or delete a `trail` row except the payload retention operation of RT-TRL-10. | DB triggers `BEFORE UPDATE` and `BEFORE DELETE` abort except the retention path `PROPOSED` | Abort with error | F: Given a raw UPDATE of `hash` When executed Then the trigger aborts it | AC-TRL-1 | FR-TRL-01 | M | M2 |
| RT-TRL-02 | Each record shall have the fields of Section 9.1, including `live_revision`. | - | Missing field: the append fails | U: Given a record without `live_revision` When appended Then rejected | AC-TRL-2; Baseline | FR-TRL-01 | M | M2 |
| RT-TRL-03 | There shall be one hash chain per Domain with `seq` contiguous from 1, and a record of one Domain shall never reference another Domain's chain. | Unique `(domain, seq)` | - | P: Given interleaved appends of two Domains When verified Then both chains verify separately | Baseline; AC-DOM-2 | FR-TRL-01 | M | M2 |
| RT-TRL-04 | The core shall append with the procedure of Section 9.3 inside one writer transaction. | - | RT-DEC-17 | P: Given 8 concurrent appenders When all finish Then `seq` has no gap | Baseline | FR-TRL-01 | M | M2 |
| RT-TRL-05 | `hash` shall be the lowercase hex SHA-256 of the RFC 8785 canonical JSON of the record with the fields `hash` and `payload` removed and `payload_digest` kept. | UTF-8 | - | C: Given vector records When hashed Then equal to the expected hash in all language bindings | Baseline; PROPOSED: `payload_digest` is part of the hash input so that body deletion keeps the chain valid | FR-TRL-01, NFR-SEC-05 | M | M2 |
| RT-TRL-06 | `prev_hash` of the first record of a Domain shall be 64 zero characters. | - | - | U: Given an empty Domain When the first record is appended Then `prev_hash` = zeros | PROPOSED: genesis value is not stated | FR-TRL-01 | M | M2 |
| RT-TRL-07 | `payload_digest` shall be the digest of the payload as stored, and in `hash_only` mode the digest of the full masked payload with `payload` set to null. | - | - | U: Given `hash_only` When recorded Then `payload` is null and `payload_digest` is set | Baseline; PROPOSED | FR-TRL-01 | M | M2 |
| RT-TRL-08 | The payload mode shall follow `Project.retention.payload`: `full` stores the payload as masked, `redacted` stores a masked summary without raw input, `hash_only` stores no payload. | Default `redacted` | - | U: Given each mode When a decision is recorded Then the payload matches the mode | Baseline | FR-TRL-01 | M | M2 |
| RT-TRL-09 | Secrets shall be masked before a record is hashed or stored, so that no Broker-held secret value appears in `payload`. | Mask text `[REDACTED:secret://<name>]` | Masking error: the append fails | P: Given random payloads containing a secret When recorded Then the stored text has no secret | AC-TRL-6; AC-CRB-5 | FR-TRL-01 | M | M2 |
| RT-TRL-10 | After the retention period the core shall set `payload` to null for the expired record, keep `payload_digest`, and append a `redaction` record naming the target `seq`. | Retention per Section 9.4 | - | U: Given an expired record When retention runs Then chain verification passes and a `redaction` exists | Baseline; NFR-DATA-04 | FR-TRL-01 | S | M2 |
| RT-TRL-11 | `trail verify` shall recompute each Domain chain and report the first mismatching `seq` and the cause, and shall compare an externally pinned head hash when one is given. | `expected_head` optional | Nonzero exit on mismatch | F: Given a modified payload byte When verified Then `payload_mismatch` at that seq | Baseline; AC-TRL-4 | FR-TRL-01 | M | M2 |
| RT-TRL-12 | For Claude `PreToolUse` the decision record shall be appended before the decision is returned. | RT-DEC-17 | deny | E: Given a Claude hook call When it returns allow Then the `decision` record's `seq` was committed before | AC-TRL-3 | FR-TRL-02 | M | M2 |
| RT-TRL-13 | For Codex, host item and turn events shall be recorded after they happened with `post_hoc: true`, and a pre-call record shall exist for each call decided by Plugness (approval request, connector). | - | - | E: Given a Codex command approval When decided Then a `decision` record precedes the response | AC-TRL-5 | FR-TRL-02 | M | M2 |
| RT-TRL-14 | The event kinds shall be exactly the 22 kinds of Section 9.2; an append of another kind shall be rejected. | Kind list in schema | Reject | U: Given kind `foo` When appended Then rejected | Baseline | FR-TRL-01 | M | M2 |
| RT-TRL-15 | Replay shall behave as in Section 9.5 and shall report `skipped` with a cause where the input is not stored. | - | - | E: Given a `full` session When replayed Then every decision `match`es | Baseline | FR-TRL-01 | S | M3 |
| RT-TRL-16 | The `redaction` record shall be appended in the same transaction as the body deletion, so that the two cannot be separated by a crash. | - | Rollback | F: Given a kill in the middle When recovered Then both or neither | Baseline | FR-TRL-01 | M | M2 |

## 10 Run Fingerprint (FPR)

Parent requirements: FR-FPR-01, FR-FPR-02. Milestone M0 (computation), M2 (per-session record).

### 10.1 Fields

All keys are lowercase snake_case. A value that is not known or not applicable is the JSON `null`; a key is never omitted. The key names are `PROPOSED`; the field content is from Baseline and FR-FPR-01.

| Group | Key | Type | Source |
| --- | --- | --- | --- |
| required (D7) | `plugness_version` | text | Build info |
| required | `driver_version` | text | Host driver |
| required | `host_binary_version` | object `{name, version}` | Host `--version` |
| required | `blueprint_hash` | text | Canonical JSON digest of the Blueprint |
| required | `merged_config_hash` | text | Snapshot ID |
| required | `extension_code_hashes` | object name to hash | Extension loader |
| required | `live_revision_at_start` | integer | LiveStore |
| added | `os`, `arch` | text | Runtime |
| added | `schema_version`, `resolver_version` | text | Build info |
| added | `price_table_version` | text | Budget |
| added | `scanner_version` | text or null | Scanner |
| added | `workcell_mode`, `base_commit` | text | Workcell (`none` in headless) |
| added | `knowledge_index_version` | text or null | Knowledge |
| added | `launched_by` | `plugness` or `host` | Mode |
| added | `brief_hash` | text or null | SHA-256 of the canonical JSON of the Brief template hash and the Brief values, computed at step 4 (ADR-035); null in headless attach |
| added | `capability_manifest_version` | text | Host manifest |
| added | `measured_enforcement` | object control to level | `doctor` measurement |
| added | `frontend_identity` | object `{name, version, hash}` | FR-FPR-01 |
| added | `golden_id` | text or null | FR-GLD-05 |
| added | `fingerprint_schema` | integer | `PROPOSED`: version of this structure |

### 10.2 Hash procedure

1. Build the object with all keys of Section 10.1.
2. Serialize it as RFC 8785 canonical JSON (sorted keys, no whitespace).
3. `fp = lowercase hex SHA-256` of the UTF-8 bytes.
4. Store `fp` in `attempts.fingerprint`, the full JSON at `sessions/<id>/fingerprint.json`, and `fp` in the `session_start` record.

### 10.3 Requirements

| ID | Requirement | Parameters / Defaults | Failure behavior | Verification | Source | Parent | Pri | MS |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| RT-FPR-01 | The Fingerprint shall contain the seven required keys of Section 10.1. | - | A required value not obtainable: step 4 fails (`fingerprint_failed`) | U: Given a session start When the Fingerprint is built Then the seven keys are non-null | AC-FPR-1; D7 | FR-FPR-01 | M | M2 |
| RT-FPR-02 | The Fingerprint shall contain the added keys of Section 10.1, including `brief_hash` (ADR-035), with `null` for a value not applicable. | - | - | U: Given a headless session When built Then `workcell_mode` = `none`, `launched_by` = `host` | AC-FPR-2; Baseline | FR-FPR-01 | M | M2 |
| RT-FPR-03 | The Fingerprint shall be hashed by the procedure of Section 10.2, and the hash shall be independent of the order of keys. | - | - | C: Given two objects with different key order When hashed Then equal | AC-FPR-4 | FR-FPR-02 | M | M0 |
| RT-FPR-04 | Every session shall have exactly one Fingerprint, written at step 4; for a headless session it shall be written at the first hook call. | - | - | E: Given a headless session When the first hook arrives Then the Fingerprint exists | AC-FPR-3 | FR-FPR-02 | M | M2 |
| RT-FPR-05 | The host binary version shall be measured by running the host with `--version`, and a version outside the range of the capability manifest shall be reported by `doctor` as a warning and shall refuse the start when `Project.requires.hosts` does not allow it. | Range in `hosts/*.yaml` | Refuse: PLG-7004 | E: Given a host version outside the range When started Then refused | Baseline `[UNVERIFIED:G0-06]` | FR-FPR-01 | M | M3 |
| RT-FPR-06 | The session ID created by `plugness run` shall be `s-<first 12 hex of fp>-<8 hex random>`, where the random part is read by the facade outside pure code. | - | - | U: Given two runs of equal configuration When started Then equal prefix and different suffix | Baseline; PROPOSED format | FR-FPR-02 | S | M2 |
| RT-FPR-07 | A Codex new-thread fallback (RT-LIV-21) shall create a new session with a new Fingerprint. | - | - | E: as RT-LIV-21 | Baseline | FR-FPR-02 | M | M4 |

## 11 Calculation Rules (CMP)

Parent requirements: FR-DSC-01 to FR-DSC-03, FR-SCL-01, FR-SCL-02, FR-BUD-01 to FR-BUD-03, FR-RCH-01, FR-RCH-02. Milestone M4 (DSC, SCL, BUD, RCH). Mode applicability: all: core (daemon or single-process); Dispatcher and Scaler need the daemon for continuous operation, and in single-session use they run on demand in the calling process.

### 11.1 Work Dispatcher

The claim statement is:

```sql
UPDATE tasks
   SET state='claimed', lease_owner=:owner, lease_expires=:now+:lease_ms, attempt_count=attempt_count+1, updated=:now
 WHERE domain=:domain AND task_id=:task AND state='queued' AND not_before<=:now;
```

The claim succeeds only when the affected-row count is 1. The transaction first checks the concurrency count and the Budget gates.

### 11.2 Agent Scaler

```text
target   = min(max, ceil(queue_len / k))      # integer: (queue_len + k - 1) / k
queue_len = count(tasks where state = 'queued' and not_before <= now)
delta    = target - running_sessions
delta > 0 : signal the Dispatcher to claim delta tasks
delta < 0 : request termination of |delta| idle sessions, longest idle first
```

Retry delay for the n-th retry (n starts at 1): `delay = min(backoff_cap, backoff_base * 2^(n-1))`, `jitter = u64(SHA-256(task_id || n || (clock / 1000)))[0..8] mod (delay * jitter_permille / 1000 + 1)` with `jitter_permille` default 100, `not_before = clock + delay + jitter`, all integer milliseconds.

### 11.3 Budget Guard

```text
cost_micro_usd(turn) = sum over token kinds t of ceil( tokens[t] * price[t] / 1_000_000 )
price[t] in micro-USD per million tokens (integer)
spent[scope] = sum of cost_micro_usd of all usage rows in the scope
headroom[scope] = cap[scope] - spent[scope]
gate passes only if headroom[scope] > 0 for every scope that has a cap
```

Scopes and their key: `session` (session ID), `task` (task ID across attempts), `domain` (Domain ID, all time), `day` (UTC day of the turn's `clock`: `floor(clock / 86_400_000)`). Token kinds: `input`, `output`, `cache_read`, `cache_write` (`PROPOSED`: the sources say "by token kind"). The price table is `Budget.pricing`, per model, with a version string.

### 11.4 Result Cache

```text
key = SHA-256( RFC8785( { "blueprint_hash": H, "input": normalize(I), "data_version": D, "plugness_version": V } ) )
```

Normalization of `I` (all JSON strings): Unicode NFC; line ends to LF; leading and trailing white space removed; white space inside a string is not changed (inner runs are not collapsed, because collapsing could join two different requests; ADR-060); object keys sorted (by RFC 8785). The white-space rules are `PROPOSED` (the sources say "white space, key order, NFC are fixed" without the rule).

### 11.5 Requirements

| ID | Requirement | Parameters / Defaults | Failure behavior | Verification | Source | Parent | Pri | MS |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| RT-CMP-01 | A claim shall be the single conditional update of Section 11.1 inside one writer transaction, and shall succeed if and only if exactly one row is affected. | `BEGIN IMMEDIATE` | 0 rows: `claim_conflict` | P: Given 20 concurrent claimers of 1 task When run Then 1 succeeds | Baseline; AC-DSC-1 | FR-DSC-01 | M | M4 |
| RT-CMP-02 | The lease length shall be read from `Operations.dispatch.lease` at the instant of the claim and stored in `leases.lease_ms`; the heartbeat shall extend the lease by the stored value. | Default 10 min `[PD-E02]` | - | U: Given a config change after claim When heartbeat Then extension equals the stored value | Baseline; AC-DSC-2 | FR-DSC-01 | M | M4 |
| RT-CMP-03 | The Dispatcher shall not claim when the occupied slots of the Domain (tasks in `claimed`, `running`, `waiting`, `checking`, `reconcile`, or `cancelling`) are at or above the effective concurrency limit. | Limit is `free` P3; read at each claim | `concurrency_full` | E: Given limit 2, one `running` and one `waiting` task When a claim is tried Then refused | Baseline; AC-DSC-4 | FR-DSC-02 | M | M4 |
| RT-CMP-04 | The Dispatcher shall not read request content, and every automatic start shall record the ID of the delegated operating policy that allowed it in the `state_transition` record. | - | Missing policy ID: claim refused | U: Given an automatic start When recorded Then `policy_id` is set | AC-DSC-5 | FR-DSC-03 | M | M4 |
| RT-CMP-05 | Among claimable tasks the Dispatcher shall choose by ascending `created`, then ascending `task_id`. | - | - | U: Given tasks created at t1<t2 When claimed Then t1 first | PROPOSED: the sources do not define the order | FR-DSC-01 | S | M4 |
| RT-CMP-06 | The Scaler target shall be `min(max, ceil(queue_len / k))` using integer arithmetic, with `k` an integer >= 1 and `max` an integer >= 1. | `Operations.scale.max`, `k`; both `free` P3 | `k < 1` rejected at validation (PLG-3107) | P: Given random queue, k, max When computed Then equals the formula and never exceeds max | AC-SCL-1 | FR-SCL-01 | M | M4 |
| RT-CMP-07 | `queue_len` shall count tasks in `queued` whose `not_before` has passed; `waiting` tasks shall not count. | - | - | U: Given 3 queued (1 in backoff) When computed Then 2 | PROPOSED: definition of queue length | FR-SCL-01 | M | M4 |
| RT-CMP-08 | At each evaluation the Scaler shall compare the target with the number of running sessions, signal the Dispatcher when the target is larger, and request termination of idle sessions, longest idle first, when it is smaller. | Evaluation cycle `Operations.scale.interval` default 30 s `[PD-E18]` | - | E: Given target 1 and 3 running When evaluated Then 2 termination requests | Baseline | FR-SCL-01 | M | M4 |
| RT-CMP-09 | The Scaler shall stop a session when no event has arrived for `N` minutes, by a termination request (T16, reason `stalled`), shall return the task to `queued` only after termination is confirmed (T22), and shall not mark it `cancelled`. | `N` = `Operations.scale.idle_timeout` `[PD-E18]` (default 10 minutes) | Unconfirmed: stays `cancelling` | F: Given a session silent for N minutes When evaluated Then `cancelling` then `queued` after confirmation | AC-SCL-2, AC-SCL-5 | FR-SCL-01, FR-SCL-02 | M | M4 |
| RT-CMP-10 | A late result from a stopped session shall not be merged automatically. | RT-DLG-11 | - | F: as RT-DLG-11 | AC-SCL-5 | FR-SCL-02 | M | M4 |
| RT-CMP-11 | When `attempt_count` has reached the retry limit at a requeue point, the task shall become `failed(retries_exhausted)` (T19, T13, or T25) instead of `queued`. | `Operations.scale.retries.max` default 3 `[PD-E14]`; effective value is `free` P3 | - | U: Given limit 3 and the third lost attempt When handled Then `failed(retries_exhausted)` | AC-SCL-3 | FR-SCL-01 | M | M4 |
| RT-CMP-12 | The retry delay shall be `min(cap, base * 2^(n-1))` plus a jitter computed from the formula of Section 11.2 using `clock`, and the result shall be stored in `tasks.not_before` so that a replay gives the same value. | `backoff_base` 5 s, `backoff_cap` 5 min `[PD-E19]` | - | U: Given fixed clock and task When computed twice Then equal | Baseline | FR-SCL-01 | M | M4 |
| RT-CMP-13 | Money shall be computed in integer micro-USD with no floating point; the cost of a turn shall be the sum over token kinds `t` of `ceil(tokens[t] * price[t] / 1_000_000)` with 128-bit intermediate arithmetic. | Round up per token kind, then add | Overflow: error `budget_overflow`, gate closed | P: Given random tokens and prices When computed Then equals big-integer reference | Baseline; AC-BUD-1 | FR-BUD-01 | M | M4 |
| RT-CMP-14 | A price table shall list, per model ID, integer prices for `input`, `output`, `cache_read`, `cache_write` per million tokens and a version string; a model absent from the table shall be costed at the highest price in the table and marked `estimated: true`. | Version goes to the Fingerprint | - | U: Given an unknown model When costed Then `estimated: true` | AC-BUD-3; PROPOSED: unknown-model rule | FR-BUD-01 | M | M4 |
| RT-CMP-15 | Spent amounts shall be accumulated at the end of each turn for the four scopes `session`, `task`, `domain`, `day`. | Day = UTC day | - | U: Given turns across midnight UTC When accumulated Then two day totals | AC-BUD-5 | FR-BUD-02 | M | M4 |
| RT-CMP-16 | The effective cap of a scope shall be `min(start, Live)`, and a raise above the start value shall need an approval (P2). | RT-LIV-07 | - | P: as RT-LIV-05 | AC-BUD-4 | FR-BUD-02 | M | M4 |
| RT-CMP-17 | The budget gate shall close (`proceed=false`) when `headroom <= 0` for any scope that has a cap; the reported scope shall be the one with the smallest headroom, ties in the order session, task, domain, day. | - | `waiting(budget_exhausted)` | P: Given random caps and spend When evaluated Then closed iff some headroom <= 0 and the reported scope is the minimum | AC-BUD-5; PROPOSED: tie-break | FR-BUD-02 | M | M4 |
| RT-CMP-18 | When the gate closes, the task shall go to `waiting(budget_exhausted)`; an approved raise shall return it to `running`; without a raise within `Budget.spec.waiting_timeout` it shall become `failed(budget_exhausted)`. | RT-LDG-32 | - | E: Given a closed gate and no raise When the deadline passes Then `failed(budget_exhausted)` | Baseline; AC-BUD-6 | FR-BUD-03 | M | M4 |
| RT-CMP-19 | While any cap of the Domain is reached, the Scaler shall make no new claim. | - | - | E: Given a reached Domain cap When a claim is tried Then refused `budget_closed` | AC-BUD-2 | FR-BUD-01 | M | M4 |
| RT-CMP-20 | When the host reports no usage the core shall append `usage_unknown` and compute a conservative estimate: `ceil(max_output_tokens * output_price / 1_000_000) + ceil(ceil(input_bytes / bytes_per_token) * input_price / 1_000_000)`, marked `estimated: true`; `max_output_tokens` is `Budget.spec.pricing.models{}.max_output_tokens` of the model, or 16384 when absent. | `bytes_per_token` 2 `[PD-E20]` | - | U: Given no usage When the turn ends Then the row has `estimated: true` | Baseline; AC-BUD-7 | FR-BUD-03 | M | M4 |
| RT-CMP-21 | An estimated amount shall never be reported as measured in any output (`ledger`, `watch`, `doctor`). | Field `estimated` shown beside every amount | - | U: Given an estimated row When listed Then the output marks it | AC-BUD-7 | FR-BUD-03 | M | M4 |
| RT-CMP-22 | The cache key shall be the SHA-256 of the canonical JSON of the object in Section 11.4, with the normalization stated there. | - | - | C: Given vector inputs that differ only in outer white space, line endings, and key order When keyed Then equal keys; and inputs that differ in inner white space When keyed Then different keys | AC-RCH-1; Baseline | FR-RCH-01 | M | M4 |
| RT-CMP-23 | A result shall be cached only if the Blueprint has `fence.fs: read_only` and its Tool Port contains no tool with effect `write` or `exec` (a tool with unknown effect counts as `write`). | Tool effect from Tool Port metadata `PROPOSED` | Otherwise no lookup and no store | U: Given a Blueprint with a write tool When cached Then not cached | AC-RCH-2 | FR-RCH-01 | M | M4 |
| RT-CMP-24 | A cache lookup shall be scoped by Domain, shall occur before step 5 of the session start, and on a hit shall return the stored result without creating a task or a session, and shall append `cache_hit` to the Trail. | PK `(domain, key)` | - | E: Given a stored result When the same input arrives Then the result returns and no `tasks` row is created | Baseline; PROPOSED: no task on a hit | FR-RCH-01 | M | M4 |
| RT-CMP-25 | The cache TTL shall be `free` (P3, next lookup); an expired entry shall not be returned; `plugness cache purge` shall delete entries by Blueprint hash, by key, or all, and shall take effect at the next lookup. | `Cache.ttl` default 1 h `[PD-B11]` | - | E: Given a purge When looked up Then miss | AC-RCH-4 | FR-RCH-02 | S | M4 |
| RT-CMP-26 | The system prompt order shall be fixed as: managed instruction block, `Blueprint.instructions`, Brief, directive blocks in ascending id; the tool list shall be sorted by name in byte order. | - | - | U: Given two starts of one Blueprint When prompts are built Then equal bytes (without directives) | AC-RCH-3; PROPOSED: the order | FR-RCH-02 | S | M4 |

## 12 Context and Instruction Rules (INS)

Parent requirements: FR-OPS-08, FR-WKC-01, FR-BRF-03, FR-ISH-*. Milestone M2 (blocks, directives), M5 (data blocks). Mode applicability: all: core (generation); delivery to the host is by `hook`, `launcher`, or generated files depending on the mode (Annex C, host integration).

### 12.1 Where information lives

One source of truth per item. The same information is not stored in two places.

| Information | Source of truth | How the agent gets it |
| --- | --- | --- |
| Work method, tool rules (static) | `Blueprint.instructions`, managed block in the instruction file | Loaded at start |
| Goal and completion criteria of this task | Brief (immutable) | Injected at start; re-injection block |
| Additional instructions | Steering (only while active) | Directive block before the input |
| Task state, attempts | Task Ledger | `plugness_status`; re-injection summary |
| Configuration values and origin | Reader | `plugness_read` |
| Hand-off | `handoff.md` in the Session Volume | File read |
| Artifacts | Artifact Store | Key |
| Searchable knowledge | Knowledge Index | `plugness_knowledge_search` |

Temporary state shall not be written into instruction files.

### 12.2 Managed instruction block

The block is written by `apply` between the exact markers `<!-- plugness:begin -->` and `<!-- plugness:end -->`. The marker lines carry no attribute. The snapshot ID is carried on exactly one text line inside the block, `plugness-snapshot: sha256:<64 hex>` (Annex C IF-HOST-50), which `drift` reads; the line counts toward the size limits of RT-INS-03. The markers and the host identifiers `claude` and `codex` are fixed by ADR-038.

Example (non-normative):

```markdown
<!-- plugness:begin snapshot=sha256:3f9c...a1 -->
## Plugness
- Call `plugness_read` first when you need configuration. Do not search YAML directly.
- When the work is done call `plugness_report_done` with a summary, artifact locations, and the checks you ran with their results.
- A completion report is not acceptance. Acceptance needs verification results that meet the criteria.
- Check task state with `plugness_status`. Do not write state in this file.
- These items are enforced in the tool layer, not requested by this text: write scope, external access, commands that need approval.
- If a call is denied, do not work around it. Report the denial reason code.
<!-- plugness:end -->
```

### 12.3 Directive block and data block

Directive block (Example, non-normative):

```text
<plugness-directive rev="17" id="steer-3" source="operator">
Read the test log first.
</plugness-directive>
```

Data block (Example, non-normative):

```text
<plugness-data source="tool:Read" ref="docs/a.md" trust="untrusted" shield="pass" sha256="9a3f...">
...body...
</plugness-data>
```

### 12.4 Requirements

| ID | Requirement | Parameters / Defaults | Failure behavior | Verification | Source | Parent | Pri | MS |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| RT-INS-01 | Each information item of Section 12.1 shall have exactly one source of truth, and the agent-facing text shall refer to the source, not copy its state. | Table 12.1 | - | I: Given the generated block and Brief templates When read Then no Ledger state is copied | Baseline | FR-OPS-08 | M | M2 |
| RT-INS-02 | The managed block shall be static: it shall not contain a timestamp, session ID, task ID, or task state. | Static check: no match of RFC 3339 timestamp, `s-[0-9a-f]{12}-`, or task ID pattern | `drift` reports `block_not_static` | U: Given a block with a timestamp When checked Then reported | Baseline rule 1 | FR-OPS-08 | M | M2 |
| RT-INS-03 | The managed block shall be at most 40 lines and 4096 bytes. | Defaults 40 / 4096 | `doctor` error `block_too_large` | U: Given a 41-line block When checked Then error | Baseline rule 2 | FR-OPS-08 | M | M2 |
| RT-INS-04 | The total of the managed block and the user's instruction files on one load path shall be at most the host limit; `doctor` shall warn at 75 % of the limit and fail above it. | Codex `project_doc_max_bytes` 32768 (documented default; the installed value is read by `doctor`) `[UNVERIFIED:G0-06]` | warn at 75 %, error above | M: Given 25 KiB of user text When doctor runs Then warning | Baseline rule 2 | FR-OPS-08 | M | M3 |
| RT-INS-05 | The block shall contain the snapshot ID in the begin line, and `drift` shall report the block as stale when the ID differs from the current snapshot. | - | `drift` finding | U: Given a changed snapshot When drift runs Then stale | Baseline rule 3 | FR-OPS-08 | M | M3 |
| RT-INS-06 | The block shall state separately what is enforced and what is advice, and shall state that reading the file does not grant authority. | - | - | I: Given the template When read Then both lists exist | Baseline rule 4 | FR-OPS-08 | M | M2 |
| RT-INS-07 | The block shall hold only project-wide instructions; Blueprint-specific instructions shall be injected at session start. | - | - | I: Given two Blueprints When the block is generated Then equal | Baseline rule 5 | FR-OPS-08 | M | M2 |
| RT-INS-08 | `apply` shall change only text between the markers, and the generated block shall equal the template output bytes for the current snapshot (the static check compares bytes). | - | `drift` finding | U: Given a manual edit inside the block When drift runs Then reported | FR-HST-02; PROPOSED: byte comparison as the static check | FR-OPS-08 | M | M3 |
| RT-INS-09 | External data shall be wrapped in `plugness-data` blocks with attributes `source`, `ref`, `trust`, `shield`, `sha256` (digest of the body), and every occurrence of the string `<plugness-` in the body shall be escaped as `&lt;plugness-`. | `trust` = `untrusted`; `shield` in `pass`, `flag` | Wrapping error: the data is not delivered | U: Given a body containing `<plugness-directive` When wrapped Then the body shows `&lt;plugness-directive` | Baseline; AC-ISH-1; PROPOSED: escape form | FR-ISH-01 | M | M5 |
| RT-INS-10 | The delimiters shall not be treated as a defense by themselves: the enforcement of a policy shall depend on the tool-layer decision (Policy, Fence) only. | - | - | I: Given the decision code When read Then no stage reads data-block markers | Baseline | NFR-SEC-01 | M | M2 |
| RT-INS-11 | A result that reaches the model without passing through Plugness (a host built-in tool result) shall be marked by the `PostToolUse` hook in the way the host allows; where the host allows no marking, the tool shall be restricted to Policy `ask` or replaced by a Private Connector. | `[UNVERIFIED:G0-02]` | - | E: Given a host built-in result When the hook cannot mark Then the tool is set to `ask` | Baseline | FR-ISH-01 | M | M5 |
| RT-INS-12 | A directive block shall have the attributes `rev` (the Live revision of the change), `id` (`steer-<n>` where `n` is a per-session counter from 1), and `source` (`operator`, `main-agent`, or `plugness`), shall be distinct from data blocks, and its text shall be escaped like data. | Max `control.steer_max_bytes` 2048 | Over limit: the `steer` command is rejected | U: Given a 3000-byte steer When issued Then rejected | AC-WKC-3; Baseline | FR-WKC-01 | M | M4 |
| RT-INS-13 | After compaction the core shall re-inject one block holding, in this order, the Brief, the Ledger task summary, and the active directives, and shall refresh it at each `UserPromptSubmit` idempotently (by revision) when the host offers no compaction event. | `[UNVERIFIED:G0-02]` | - | E: Given a compaction event When the next input is sent Then the block is present once | AC-WKC-1; FR-WKC-01 | FR-WKC-01 | M | M2 |
| RT-INS-14 | The compaction criteria shall not change in a session, and the directives inside the re-injection block shall follow Control commands (P2). | - | - | U: Given a withdrawn directive When the block is rebuilt Then it is absent | AC-WKC-2 | FR-WKC-01 | M | M4 |
| RT-INS-15 | Instruction validation shall report three separate results: static (block present, snapshot ID current, size within limits, no state text), loading (the host read the block, by `doctor --probe` `[UNVERIFIED:G0-08]`), and behavior (the agent followed the block, by evaluation tasks), and a pass of one shall never be presented as a pass of another. | Three result fields | A check not run is reported `not_run` | U: Given a static pass and no probe When reported Then loading = `not_run` | Baseline | FR-OPS-08 | M | M3 |

## 13 Data Dictionary (DAT)

Parent requirements: NFR-DATA-01 to NFR-DATA-04, Section 3.4.1 of the SRS. Milestone M2 (tables of Ledger, Trail), M4 (Hub, approvals, budget, Live files), M5 (Knowledge, Watch). Mode applicability: all: core.

### 13.1 Conventions

| Item | Rule |
| --- | --- |
| Database | One SQLite file `.plugness/state/plugness.db`, WAL mode |
| Column types | SQLite `TEXT`, `INTEGER`, `BLOB`. JSON is stored as `TEXT` holding RFC 8785 canonical JSON. Booleans are `INTEGER` 0 or 1 with `CHECK (x IN (0,1))` |
| Time | `INTEGER` UTC milliseconds (`clock`) |
| Domain | Every table has `domain TEXT NOT NULL` and every primary key and every unique index starts with `domain` (AC-DOM-2, AC-DOM-5) |
| Source tag | "S" = column named in the sources. "P" = `PROPOSED`: the sources name only the table, or add a column that the algorithm of this annex needs |
| Index names | `ix_<table>_<columns>`; unique indexes `ux_<table>_<columns>` |

### 13.2 SQLite tables

#### 13.2.1 `tasks` (LDG, DSC)

| Column | Type | Constraints | Tag / meaning |
| --- | --- | --- | --- |
| `domain` | TEXT | NOT NULL | S |
| `task_id` | TEXT | NOT NULL | S |
| `parent_task_id` | TEXT | NULL; FK `(domain, parent_task_id)` to `tasks` | S. Null for a root task |
| `blueprint` | TEXT | NOT NULL | S |
| `contract_version` | INTEGER | NOT NULL DEFAULT 1 CHECK (>= 1) | S |
| `state` | TEXT | NOT NULL CHECK (IN the 10 states) | S |
| `reason` | TEXT | NULL | S |
| `epoch` | INTEGER | NOT NULL DEFAULT 0 CHECK (>= 0) | S. Meaningful on root rows |
| `lease_owner` | TEXT | NULL | S |
| `lease_expires` | INTEGER | NULL | S |
| `attempt_count` | INTEGER | NOT NULL DEFAULT 0 | S |
| `created` | INTEGER | NOT NULL | S |
| `updated` | INTEGER | NOT NULL | S |
| `origin` | TEXT | NOT NULL CHECK (IN ('plugness','host')) | S |
| `not_before` | INTEGER | NOT NULL DEFAULT 0 | P. Earliest claim time (retry backoff) |
| `waiting_deadline` | INTEGER | NULL | P. Deadline for `waiting` |

Primary key `(domain, task_id)`. Table constraint: `lease_owner` and `lease_expires` are both null or both non-null, and non-null only in states `claimed`, `running`, `waiting`. Indexes: `ix_tasks_claim (domain, state, not_before, created, task_id)`; `ix_tasks_parent (domain, parent_task_id)`; `ix_tasks_lease (lease_expires) WHERE lease_expires IS NOT NULL`.

#### 13.2.2 `attempts` (LDG)

| Column | Type | Constraints | Tag / meaning |
| --- | --- | --- | --- |
| `domain` | TEXT | NOT NULL | S |
| `attempt_id` | TEXT | NOT NULL | S |
| `task_id` | TEXT | NOT NULL; FK `(domain, task_id)` | S |
| `contract_version` | INTEGER | NOT NULL | S. Version in force at start |
| `session_id` | TEXT | NOT NULL | S. Host session ID |
| `host` | TEXT | NOT NULL CHECK (IN ('claude','codex')) | S |
| `fingerprint` | TEXT | NOT NULL | S. Digest of the Fingerprint |
| `started` | INTEGER | NOT NULL | S |
| `ended` | INTEGER | NULL | S |
| `outcome` | TEXT | NULL CHECK (IN ('submitted','aborted','lost')) | S. Null while running; `ended` and `outcome` are both null or both set |
| `artifact_keys` | TEXT | NOT NULL DEFAULT '[]' | S. JSON array |
| `check_failures` | INTEGER | NOT NULL DEFAULT 0 | P. Output Check failures of this attempt |
| `last_heartbeat` | INTEGER | NULL | P |
| `host_pid` | INTEGER | NULL | P. For the process-absence check (RT-REC-04) |

Primary key `(domain, attempt_id)`. Indexes: `ux_attempts_session (domain, session_id)` unique; `ix_attempts_task (domain, task_id, started)`.

#### 13.2.3 `handles` (HDL)

| Column | Type | Constraints | Tag / meaning |
| --- | --- | --- | --- |
| `domain` | TEXT | NOT NULL | P |
| `handle` | TEXT | NOT NULL | P. Form `name@domain`, checked by regular expression (AC-HDL-1) |
| `session_id` | TEXT | NULL | P. Active session |
| `task_id` | TEXT | NULL | P |
| `version` | INTEGER | NOT NULL DEFAULT 0 | P. Compare-and-set counter |
| `updated` | INTEGER | NOT NULL | P |

Primary key `(domain, handle)`. Index: `ux_handles_active (domain, session_id) WHERE session_id IS NOT NULL` unique; `ix_handles_task (domain, task_id)`.

#### 13.2.4 `leases` (DSC)

| Column | Type | Constraints | Tag / meaning |
| --- | --- | --- | --- |
| `domain` | TEXT | NOT NULL | P |
| `lease_id` | TEXT | NOT NULL | P |
| `task_id` | TEXT | NOT NULL; FK | P |
| `owner` | TEXT | NOT NULL | P |
| `granted` | INTEGER | NOT NULL | P |
| `lease_ms` | INTEGER | NOT NULL CHECK (> 0) | P. Fixed at claim (RT-CMP-02) |
| `expires` | INTEGER | NOT NULL | P |
| `released` | INTEGER | NULL | P |
| `release_reason` | TEXT | NULL | P. `lease_expired`, `cancel`, `completed`, `lost` |

Primary key `(domain, lease_id)`. Indexes: `ix_leases_task (domain, task_id)`; `ix_leases_open (expires) WHERE released IS NULL`. The authoritative lease is the pair in `tasks`; this table keeps `lease_ms` and the history (ISS-E-13).

#### 13.2.5 `trail` (TRL)

| Column | Type | Constraints | Tag / meaning |
| --- | --- | --- | --- |
| `schema` | INTEGER | NOT NULL DEFAULT 1 | P |
| `domain` | TEXT | NOT NULL | S |
| `seq` | INTEGER | NOT NULL CHECK (>= 1) | S |
| `type` | TEXT | NOT NULL CHECK (IN the 22 kinds) | S |
| `time` | INTEGER | NOT NULL | S |
| `session` | TEXT | NULL | S |
| `task` | TEXT | NULL | S |
| `attempt` | TEXT | NULL | S |
| `actor` | TEXT | NOT NULL CHECK (IN ('agent','operator','plugness','host')) | S |
| `live_revision` | INTEGER | NOT NULL DEFAULT 0 | S |
| `payload` | TEXT | NULL | S. JSON |
| `payload_digest` | TEXT | NOT NULL | P |
| `prev_hash` | TEXT | NOT NULL | S |
| `hash` | TEXT | NOT NULL | S |

Primary key `(domain, seq)`. Indexes: `ix_trail_session (domain, session, seq)`; `ix_trail_task (domain, task, seq)`; `ix_trail_type (domain, type, seq)`; `ux_trail_hash (domain, hash)` unique. Triggers prevent `UPDATE` (except `payload` set to NULL by retention) and `DELETE`.

#### 13.2.6 `approvals` (ATT)

| Column | Type | Constraints | Tag / meaning |
| --- | --- | --- | --- |
| `domain` | TEXT | NOT NULL | P |
| `approval_id` | TEXT | NOT NULL | P |
| `kind` | TEXT | NOT NULL CHECK (IN ('ask','live_change','reconcile')) | P |
| `session_id` | TEXT | NULL | P |
| `task_id` | TEXT | NULL | P |
| `status` | TEXT | NOT NULL CHECK (IN ('pending','approved','denied','timeout','cancelled','consumed')) | P |
| `subject_digest` | TEXT | NOT NULL | P. Digest of the subject (tool call, Live change, or write) |
| `subject_summary` | TEXT | NOT NULL | P. Masked summary for the operator |
| `requested` | INTEGER | NOT NULL | P |
| `expires` | INTEGER | NOT NULL | P. `requested + timeout` |
| `decided` | INTEGER | NULL | P |
| `decided_by` | TEXT | NULL | P |
| `consumed` | INTEGER | NULL | P. Time of use (live_change) |

Primary key `(domain, approval_id)`. Indexes: `ix_approvals_open (domain, status, expires)`; `ix_approvals_task (domain, task_id)`.

#### 13.2.7 `hub_queue` and `hub_dead` (HUB)

`hub_queue`:

| Column | Type | Constraints | Tag / meaning |
| --- | --- | --- | --- |
| `domain` | TEXT | NOT NULL | P |
| `message_id` | TEXT | NOT NULL | P. Duplicate removal key (AC-HUB-6) |
| `seq` | INTEGER | NOT NULL | P. Per-Domain increasing delivery order |
| `from_handle` | TEXT | NOT NULL | S (`from`) |
| `to_handle` | TEXT | NOT NULL | S (`to`) |
| `task_id` | TEXT | NULL | S |
| `type` | TEXT | NOT NULL CHECK (IN the 6 kinds) | S |
| `payload` | TEXT | NOT NULL | S. JSON |
| `chain` | TEXT | NOT NULL DEFAULT '[]' | S. JSON array of Handles |
| `enqueued` | INTEGER | NOT NULL | P |
| `deliver_after` | INTEGER | NOT NULL DEFAULT 0 | P |
| `delivery_count` | INTEGER | NOT NULL DEFAULT 0 | P |
| `state` | TEXT | NOT NULL CHECK (IN ('queued','delivered','acked')) | P |

Primary key `(domain, message_id)`. Index: `ix_hub_queue_next (domain, to_handle, state, seq)`.

`hub_dead`: columns `domain`, `message_id`, `raw` (TEXT, the original message), `reason` (TEXT, for example `schema_invalid`, `bad_type`, `missing_mode`), `detail` (TEXT), `dead_at` (INTEGER), all NOT NULL except `detail`, all P. Primary key `(domain, message_id, dead_at)`. Index: `ix_hub_dead_time (domain, dead_at)`.

#### 13.2.8 `result_cache` (RCH)

| Column | Type | Constraints | Tag / meaning |
| --- | --- | --- | --- |
| `domain` | TEXT | NOT NULL | P |
| `key` | TEXT | NOT NULL | P. Section 11.4 |
| `blueprint_hash` | TEXT | NOT NULL | P |
| `data_version` | TEXT | NOT NULL | P |
| `plugness_version` | TEXT | NOT NULL | P |
| `result` | BLOB | NOT NULL | P |
| `created` | INTEGER | NOT NULL | P |
| `expires` | INTEGER | NOT NULL | P |
| `hit_count` | INTEGER | NOT NULL DEFAULT 0 | P |

Primary key `(domain, key)`. Indexes: `ix_result_cache_bp (domain, blueprint_hash)`; `ix_result_cache_exp (expires)`.

#### 13.2.9 `artifact_index` (ART)

| Column | Type | Constraints | Tag / meaning |
| --- | --- | --- | --- |
| `domain` | TEXT | NOT NULL | P |
| `key` | TEXT | NOT NULL | S. `{domain}/{task_id}/{name}` with `@v<n>` for n >= 2 |
| `task_id` | TEXT | NOT NULL | P |
| `attempt_id` | TEXT | NULL | P |
| `name` | TEXT | NOT NULL | P |
| `version` | INTEGER | NOT NULL DEFAULT 1 | P |
| `checksum` | TEXT | NOT NULL | S. SHA-256 hex |
| `size` | INTEGER | NOT NULL | P |
| `location` | TEXT | NOT NULL | S. Backend URI |
| `created` | INTEGER | NOT NULL | P |
| `late` | INTEGER | NOT NULL DEFAULT 0 CHECK (IN (0,1)) | P |
| `ref_tasks` | TEXT | NOT NULL DEFAULT '[]' | P. JSON array of referencing task IDs |

Primary key `(domain, key)`. Index: `ix_artifact_task (domain, task_id)`. A trigger rejects `UPDATE` of `checksum`, `location`, and `version`.

#### 13.2.10 `knowledge_fts` (KIX)

Virtual table `CREATE VIRTUAL TABLE knowledge_fts USING fts5(domain UNINDEXED, index_version UNINDEXED, doc_id UNINDEXED, doc_version UNINDEXED, chunk_id UNINDEXED, path UNINDEXED, line_start UNINDEXED, line_end UNINDEXED, body, tokenize='unicode61')`. All columns are P except that the sources require document ID, version, file, and line range (AC-KIX-3, AC-KIX-6). Every query shall filter by `domain` and by the session's pinned `index_version`.

#### 13.2.11 `usage` (BUD, TRN)

| Column | Type | Constraints | Tag / meaning |
| --- | --- | --- | --- |
| `domain` | TEXT | NOT NULL | P |
| `attempt_id` | TEXT | NOT NULL | P |
| `turn_no` | INTEGER | NOT NULL CHECK (>= 1) | P. Row inserted when the turn starts |
| `task_id` | TEXT | NOT NULL | P |
| `session_id` | TEXT | NOT NULL | P |
| `started` | INTEGER | NOT NULL | P |
| `ended` | INTEGER | NULL | P |
| `model` | TEXT | NULL | P |
| `tokens_input` | INTEGER | NULL | P |
| `tokens_output` | INTEGER | NULL | P |
| `tokens_cache_read` | INTEGER | NULL | P |
| `tokens_cache_write` | INTEGER | NULL | P |
| `cost_micro_usd` | INTEGER | NULL | P. Integer micro-USD |
| `estimated` | INTEGER | NOT NULL DEFAULT 0 CHECK (IN (0,1)) | P |
| `price_table_version` | TEXT | NULL | P |
| `day` | INTEGER | NOT NULL | P. `floor(started / 86_400_000)` |
| `applied_rev` | INTEGER | NOT NULL DEFAULT 0 | P. Last applied Live revision |
| `tool_digest` | TEXT | NULL | P. Digest of the last tool name and arguments (no-progress) |
| `repeat_count` | INTEGER | NOT NULL DEFAULT 0 | P. Consecutive identical calls |
| `diff_digest` | TEXT | NULL | P. Workcell diff digest at turn end |

Primary key `(domain, attempt_id, turn_no)`. Indexes: `ix_usage_session (domain, session_id)`; `ix_usage_task (domain, task_id)`; `ix_usage_day (domain, day)`.

#### 13.2.12 `metrics_buffer` (WCH)

| Column | Type | Constraints | Tag / meaning |
| --- | --- | --- | --- |
| `domain` | TEXT | NOT NULL | P |
| `metric_id` | INTEGER | NOT NULL | P. Increasing |
| `name` | TEXT | NOT NULL | P. Fixed names per Plugness version (AC-WCH-1) |
| `unit` | TEXT | NOT NULL | P |
| `value` | INTEGER | NOT NULL | P. Integer in the unit's base |
| `labels` | TEXT | NOT NULL | P. JSON with `domain`, `blueprint`, `session` |
| `observed` | INTEGER | NOT NULL | P |
| `exported` | INTEGER | NULL | P. Null until exported |

Primary key `(domain, metric_id)`. Index: `ix_metrics_pending (domain, exported, observed)`.

#### 13.2.13 `schema_meta`

| Column | Type | Constraints | Tag / meaning |
| --- | --- | --- | --- |
| `domain` | TEXT | NOT NULL DEFAULT '*' | P. The value `*` marks a project-wide row |
| `key` | TEXT | NOT NULL | P. `db_schema`, `trail_schema`, `ledger_schema` |
| `value` | INTEGER | NOT NULL | P |

Primary key `(domain, key)`. A newer binary reads older values; an older binary that finds a higher value refuses to open the DB (NFR-DC-06).

### 13.3 File formats

#### 13.3.1 Live Config file (Domain and session scope)

Restricted YAML (no aliases, tags, merge keys). Keys appear in the order shown; `values` keys are sorted.

```yaml
# Example (non-normative)
plugness_live: 1
scope:
  domain: web-research
  session: null            # session ID for a session-scope file
revision: 42
sha256: 5d1e...            # digest of the canonical JSON of `values`
updated: 1783000000000
values:
  Budget/default:spec.limits.session_usd: "5"
  Egress/default:spec.allow: [docs.example.com]
  control.pause: false
approvals:
  Budget/default:spec.limits.session_usd: apr-0031
```

| Key | Type | Rule |
| --- | --- | --- |
| `plugness_live` | integer | Format version, 1 |
| `scope.domain`, `scope.session` | text, text or null | Must match the path |
| `revision` | integer | Revision of the last change to this file (Section 4.5) |
| `sha256` | text | Digest of `values` |
| `updated` | integer | `clock` of the last change |
| `values` | map | Live key to value; a Live key is `<Kind>/<name>:<keyPath>` (Annex B RS-LIVE-09) or a reserved key `control.<name>`; every key is a field of the Live Schema |
| `approvals` | map | Live key to approval ID, only for `approval` fields that exceed the start value |

#### 13.3.2 `history.jsonl`

One JSON object per line, canonical form, appended with `fsync`.

| Key | Type | Rule |
| --- | --- | --- |
| `rev` | integer | The revision; the lines form the sequence 1..n |
| `time` | integer | `clock` |
| `scope` | object | `{domain, session}` |
| `actor` | text | Issuer |
| `op` | text | `set`, `unset`, `remove_scope`, `recovered` |
| `keys` | object | Live key (RS-LIVE-09 form) to `{before, after}` (masked for secrets) |
| `approval_id` | text or null | - |
| `file_sha256` | text | `sha256` of the resulting file `values` |

The line layout is `PROPOSED` (the sources name the file but not its fields).

#### 13.3.3 Snapshot files

`.plugness/state/snapshots/<id>.json` holds the canonical JSON of the IR and `<id>.json` is named by the lowercase hex SHA-256 of exactly those bytes. `<id>.origin.json` holds the origin map from each value to (file, key path, layer) (AC-RBL-7); it is not part of the digest. The IR content is defined in Annex B.

#### 13.3.4 `applied.json`

The layout of `.plugness/state/applied.json` is the one of Annex C Section 7.5.4 (IF-HOST-54); this annex does not define a second layout. Example (non-normative):

```json
{"schema":1,"snapshot_id":"sha256:...","hosts":{"claude":{"manifest_version":"2026-10-01","files":[
 {"path":".claude/settings.json","kind":"json_entries","managed_sha256":"sha256:...","entries":[{"id":"hook:PreToolUse","sha256":"sha256:..."}]},
 {"path":"CLAUDE.md","kind":"block","managed_sha256":"sha256:...","block_lines":38}]}}}
```

Normative members (Annex C): `schema`, `snapshot_id`, `hosts.<h>.manifest_version`, `hosts.<h>.files[]` with `path`, `kind` (`json_entries`, `block`, `whole`), `managed_sha256`, and optionally `entries` and `block_lines`. The file holds no time and no backup path, so that a second `apply` with unchanged configuration writes a byte-equal file (RT-DAT-12). `drift` compares `managed_sha256` with the managed part of the current file. The content (file hashes, managed marker) is FR-HST-02.

#### 13.3.5 `handoff.md`

```markdown
# Hand-off
attempt: att-0007
generated: 2026-11-05T10:15:00Z   (display only; stored time is in the Trail)
contract_version: 3

## 1 Goal and fixed constraints
## 2 Completed changes and result locations
## 3 Verification run and actual result
## 4 Failed attempts and reasons
## 5 Facts still uncertain
## 6 Smallest next task
## 7 External actions not to repeat (idempotency keys)
```

Example (non-normative). The seven headings are normative and appear in this order. Sections 5 and 6 contain only agent-submitted text. No internal reasoning is stored.

### 13.4 Requirements

| ID | Requirement | Parameters / Defaults | Failure behavior | Verification | Source | Parent | Pri | MS |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| RT-DAT-01 | Every SQLite table of Section 13.2 shall have a `domain` column, and every primary key and unique index shall start with `domain`. | - | Schema test fails | U: Given the schema When inspected Then all 14 tables comply | AC-DOM-2, AC-DOM-5 | NFR-DATA-01 | M | M2 |
| RT-DAT-02 | The storage API shall require a `domain` argument for every call. | Type signature | Compile error | U: Given the API When a call lacks `domain` Then it does not compile | AC-DOM-5 | NFR-DATA-01 | M | M2 |
| RT-DAT-03 | The `tasks` table shall have the columns, types, and constraints of Section 13.2.1. | - | - | U: Given a fresh DB When `PRAGMA table_info` is read Then equal | NFR-DATA-01 | NFR-DATA-01 | M | M2 |
| RT-DAT-04 | The `attempts` table shall have the columns, types, and constraints of Section 13.2.2. | - | - | U: as RT-DAT-03 | NFR-DATA-02 | NFR-DATA-02 | M | M2 |
| RT-DAT-05 | The `trail` table shall have the columns of Section 13.2.5 and the triggers that prevent update and delete. | - | - | F: Given a DELETE When executed Then aborted | AC-TRL-1 | FR-TRL-01 | M | M2 |
| RT-DAT-06 | The tables `handles`, `leases`, `approvals`, `hub_queue`, `hub_dead`, `result_cache`, `artifact_index`, `knowledge_fts`, `usage`, `metrics_buffer` shall have the columns of Sections 13.2.3 to 13.2.12. | - | - | U: as RT-DAT-03 | Baseline; columns PROPOSED | NFR-DATA-01 | M | M4 |
| RT-DAT-07 | A `CHECK` constraint shall restrict `tasks.state` to the 10 states, `trail.type` to the 22 kinds, and `hub_queue.type` to the 6 message kinds. | - | Insert fails | U: Given state `foo` When inserted Then rejected | AC-LDG-6 | FR-LDG-01 | M | M2 |
| RT-DAT-08 | The `artifact_index` shall reject changes to `checksum`, `location`, and `version` of an existing row. | Trigger | Abort | U: Given an UPDATE of `checksum` When executed Then aborted | AC-ART-5 | FR-ART-02 | M | M2 |
| RT-DAT-09 | The database shall record schema versions in `schema_meta` and a binary shall refuse to open a database with a higher schema version. | - | `schema_too_new` | U: Given a higher version When opened Then refused | NFR-DC-06 | NFR-DATA-03 | M | M2 |
| RT-DAT-10 | A Live Config file shall have the format of Section 13.3.1 and a line of `history.jsonl` the format of Section 13.3.2. | - | Violation: corrupt (Section 4.8) | U: Given a file missing `sha256` When read Then `live_corrupt` | AC-LIV-1; layout PROPOSED | FR-LIV-01 | M | M4 |
| RT-DAT-11 | Snapshot files shall be named by the SHA-256 of their bytes and shall not be modified after writing. | Write by temp file and rename | Mismatch: `snapshot_invalid` | U: Given a modified snapshot When loaded Then `snapshot_invalid` | NFR-REL-04 | FR-IR-06 | M | M0 |
| RT-DAT-12 | `applied.json` shall have the layout of Annex C Section 7.5.4 (summarized in Section 13.3.4) and shall be rewritten atomically by temp file and rename. | - | - | U: Given two `apply` runs When the second changes nothing Then `applied.json` is byte-equal | FR-HST-02 | FR-HST-02 | M | M3 |
| RT-DAT-13 | `handoff.md` shall have the seven headings of Section 13.3.5 in order. | - | - | U: Given a generated file When parsed Then seven headings in order | AC-SVL-4 | FR-SVL-02 | M | M2 |
| RT-DAT-14 | The state directory, database, Live directory, and temporary files shall be accessible only to the current OS user (Linux mode 0700 for directories and 0600 for files; Windows ACL with only the current user). | - | `doctor` error `permissions` | M: Given the directories When doctor runs Then the modes/ACLs match | NFR-SEC-06 | NFR-SEC-06 | M | M2 |
| RT-DAT-15 | Retention shall apply the defaults Trail 365 days, Ledger 365 days, and session volumes 30 days, configurable in `Project.retention`, and deleting a class shall keep the Trail chain verifiable. | Defaults as stated | - | I: Given a retention run When verify runs Then ok | NFR-DATA-04 | NFR-DATA-04 | S | M3 |

## 14 Coverage Statement

### 14.1 Topics of the original runtime-semantics text covered

| Topic of the original runtime-semantics text | Covered in | Status |
| --- | --- | --- |
| Start order | 2.1, RT-SES-01..18 | covered |
| Failure per step | 2.1, RT-SES-02..19 | covered |
| Headless start | 2.1, RT-SES-20..23 | covered |
| Input and output | 3.1 | covered |
| Stages | 3.2, RT-DEC-02..09 | covered |
| Strictness combination | 3.4, RT-DEC-15 | covered |
| Shield flag | RT-DEC-13 | covered |
| Decision record | RT-DEC-16 | covered |
| Record before execute | RT-DEC-17 | covered |
| Error handling | 3.8, RT-DEC-19 | covered |
| Storage and access | 4.6, 4.10, RT-LIV-09..17 | covered |
| Effective value | 4.2, RT-LIV-02..07 | covered |
| Apply points | 4.4, RT-LIV-20..22 | covered |
| Approval grade | 4.7, RT-LIV-12 | covered |
| Function split | 5.1, RT-TRN-01 | covered |
| Loop steps | 5.2, RT-TRN-02 | covered |
| Progress gate | 5.3, RT-TRN-03..10 | covered |
| Steering | 5.4, RT-TRN-14, RT-INS-12 | covered |
| States | 6.1, RT-LDG-01 | covered |
| Transitions | 6.2, RT-LDG-05..28, RT-LDG-42 | covered |
| Data | 6.4, 13.2.1, 13.2.2 | covered |
| Concept mapping | 7.1 | covered |
| Message kinds | 7.2, RT-DLG-05..06 | covered |
| Stale results | RT-DLG-08 | covered |
| Cancel and termination | RT-DLG-10..12 | covered |
| Delete separation | RT-DLG-13..14 | covered |
| Failure recovery | 8.1, RT-REC-01..08 | covered |
| Coordinator ownership | RT-LDG-33..35, RT-REC-09 | covered |
| Hand-off file | 8.3, RT-REC-10..11, 13.3.5 | covered |
| External write | 8.5, RT-REC-12..13 | covered |
| Record | 9.1 | covered |
| Event kinds | 9.2, RT-TRL-14 | covered |
| Retention | 9.4, RT-TRL-10 | covered |
| Verify and replay | 9.5, RT-TRL-11, RT-TRL-15 | covered |
| Fingerprint | 10, RT-FPR-01..07 | covered |
| Dispatcher | 11.1, RT-CMP-01..05 | covered |
| Scaler | 11.2, RT-CMP-06..12 | covered |
| Budget Guard | 11.3, RT-CMP-13..21 | covered |
| Result Cache | 11.4, RT-CMP-22..26 | covered |
| Where information lives | 12.1, RT-INS-01 | covered |
| Managed block | 12.2, RT-INS-02..08 | covered |
| Data/instruction boundary | 12.3, RT-INS-09..11 | covered |
| Instruction validation | RT-INS-15 | covered |

Other design content covered: process model (used by REC), tables and Live files, determinism (DEC and TRL), apply mechanics (LIV 4.4; hooks, DEC phases), delegation (DLG), and the acceptance criteria for LDG (AC-LDG-1..6), DSC (1..5), SCL (1..5), CTL (1..8), ATT (1..7), TRL (1..7), BUD (1..7), WKC (1..3), SVL (1..4), through the requirements cited in the "Source" column; Baseline.

### 14.2 Counts

| Item | Count |
| --- | --- |
| Session start steps specified | 15 of 15 |
| Decision stages specified | 8 of 8 (0-7) |
| Ledger states | 10 of 10 |
| Ledger transitions specified | 25 (18 from the baseline counting the four-way cancel row as four, plus 7 `PROPOSED`) |
| Trail event kinds | 22 (19 sourced, 3 `PROPOSED`) |
| SQLite tables with column definitions | 14 (13 of the 13 named in the baseline, plus `schema_meta`) |
| File formats defined | 5 (Live Config, `history.jsonl`, snapshot, `applied.json`, `handoff.md`) |
| Fingerprint keys | 7 required keys and 16 added keys |

Requirement counts by area are in Section 14.3.

### 14.3 Requirement counts

| Area | Requirements | Highest ID | Contiguous |
| --- | --- | --- | --- |
| SES | 24 | 24 | yes |
| DEC | 22 | 22 | yes |
| LIV | 24 | 24 | yes |
| TRN | 17 | 17 | yes |
| LDG | 42 | 42 | yes |
| DLG | 20 | 20 | yes |
| REC | 15 | 15 | yes |
| TRL | 16 | 16 | yes |
| FPR | 7 | 07 | yes |
| CMP | 26 | 26 | yes |
| INS | 15 | 15 | yes |
| DAT | 15 | 15 | yes |
| Total | 243 | | |

## 15 Issues Found

Disposition (2026-11-05, ADR-044): every issue below is closed. The resolution stated in its row is adopted, and the text of this annex already reflects it. Numeric `[PD-E*]` tags are provisional defaults (ADR-028). Items tagged `[UNVERIFIED:G0-nn]` are gates (ADR-045).

### 15.1 Conflicts and gaps (closed)

| ID | Issue | Where | Resolution (adopted) |
| --- | --- | --- | --- |
| ISS-E-01 | The Ledger state machine is declared immutable (AC-LDG-1), but the sourced table has no transition for: failure in `claimed` (session steps 6-11), failure of a `waiting` task by timeout, host loss returning `running` to `queued`, stop-then-requeue after a stall, cancellation that passes through `reconcile`, and failure after a stalled stop at the retry limit. Other baseline rules (failure per start step, cancel and termination, failure recovery, the time limit, the retry limit) require them. | Baseline | Added T19-T25 as `PROPOSED`; accepted, and FR-LDG-01 and the transition list of the data requirements are extended accordingly. Decision: ADR-018. |
| ISS-E-02 | Cancel is not defined for `checking` and `reconcile`. A task in `checking` has no timeout, so a missing Main Agent leaves it there forever. `waiting(dependency)` has no defined trigger. | Baseline | Cancel is rejected in those states (`cancel_not_allowed`). A `checking` acceptance timeout is not specified; none is added. Decision: ADR-018. |
| ISS-E-03 | The sources say steps 4-5 leave the task `queued` but steps 1-3 create no task; the creation point is not stated. Step 4-5 failures used the code range PLG-5xxx, which Appendix C assigns to merge, inference and limits; a claim failure is a runtime condition. Status: resolved for the code numbers. Annex B section 7.6 now gives these failures run-time codes: PLG-9060 (fingerprint) and PLG-9061 (claim). | Baseline; SRS Appendix C | Task is created at the end of step 3 (RT-SES-05). The range mismatch is closed by the PLG-9xxx codes named above. |
| ISS-E-04 | Step 15 of the start order removes the Workcell and sets the final state, but `done` needs a later acceptance (and `request_changes` needs the Workcell). Failure of Output Shield or of artifact storage in steps 14-15 has no stated behavior. | Baseline | RT-SES-16, RT-SES-17, RT-SES-18 (Workcell is kept until the task is terminal, then cleaned). Decision: ADR-024. |
| ISS-E-05 | The scope of the Live revision counter is not stated (per file, per scope, per Domain, or per project) although each decision record has a single `live_revision`. | AC-LIV-2; Baseline | One project-wide counter (Section 4.5, N1-N6). |
| ISS-E-06 | Record-before-execute (D6) conflicts with the Live write order: the file is replaced (step 6) before the Trail record (step 8), so a window exists in which a change is effective but not yet recorded. | Baseline | Kept the sourced order; recovery back-fills the record and marks it `backfilled` (RT-REC-08). The exception is accepted. Decision: ADR-025. |
| ISS-E-07 | The decision function is pure and takes extension answers as input, but extensions are I/O. The sources do not say when extensions are called (always, or only if stages 0-5 pass). The Shield flag is not in the listed inputs of `decide`. | Baseline | `needs_extensions` two-call protocol (RT-DEC-14); `shield_flag` added to `request` (Section 3.1). Decision: ADR-025. |
| ISS-E-08 | `stop` is not mapped to a Ledger transition ("send the session to a termination-requested state"). | Baseline | Mapped to `running -> cancelling(stopped)` (Section 5.3). Decision: ADR-018. |
| ISS-E-09 | The Live Policy contribution when no Live rule matches is not defined (if "no rule = deny" applied to the Live Policy, an absent Live Policy would deny everything). Ties between a start rule and a Live rule have no stated reason. | Baseline | Live no-match is neutral (`allow`); start rule wins ties (RT-DEC-08, RT-DEC-09). |
| ISS-E-10 | Reason naming for budget differs: the original design text uses `waiting(reason=budget)` and AC-BUD-6 and FR-BUD-03 use `budget_exhausted`. The failed reasons `apply_failed`, `resume_failed`, `host_lost`, `check_failed`, `input_timeout` are not named in the sources. | Baseline; AC-BUD-6 | `waiting(budget_exhausted)` and `failed(budget_exhausted)`; other names `PROPOSED` and accepted. Decision: ADR-037. |
| ISS-E-11 | Three recorded events (`cache_hit`, `usage_unknown`, `unmanaged_session`) are required by other rules but are not among the 19 Trail kinds. The payload fields of all kinds are not defined in the sources. The formula `hash = SHA-256(canonical JSON(record without hash))` (original record definition) cannot keep the chain valid after body deletion unless the hash uses the body's digest (the original retention rule). | Baseline-8.3, §10.4; FR-HST-12 | 22 kinds; `payload_digest` field in the hash input (RT-TRL-05, RT-TRL-07). FR-TRL-01 is extended accordingly. Decision: ADR-031. |
| ISS-E-12 | Several denial reasons and runtime error names had no code in the sources (`snapshot_invalid`, `live_read_failed`, `trail_write_failed`, `enforcement_below_required`, `unattached`, `transition_rejected`, `stale_coordinator`, and others). Status: resolved. Annex B section 7.6 allocates the numbers; codes added to section 7.6.10 with Src `Annex E; PROPOSED`: PLG-8407, PLG-9057, PLG-9058, PLG-9059, PLG-9060, PLG-9061, PLG-9062, PLG-9063, PLG-9064, PLG-9065. | Baseline | Symbolic reasons stay as the normative strings; the codes accompany them. |
| ISS-E-13 | `tasks` has `lease_owner` and `lease_expires`, and the storage list also has a `leases` table. The split of duties is not stated. | Baseline | `tasks` is authoritative for the current lease; `leases` stores `lease_ms` and history (Section 13.2.4). |
| ISS-E-14 | The turn loop order of Baseline (read, diff, validate, apply, record, assemble, run, update, check) places the progress gates at "before the turn" without a step number. | Baseline | Gates evaluated at step 4, before the host change (Section 5.2). |
| ISS-E-15 | The annotation `x-plugness-merge` is named but its values and the Live key names are not. The stricter direction of each field is "declared by the schema" but no declaration list exists. | Baseline | Merge kinds of Section 4.2 and logical field names of Section 4.3. Annex B defines the schema and key paths. Decision: ADR-034 (`union`). |
| ISS-E-16 | The maximum-turn counter scope (per session, per attempt, or per task) is not stated. | AC-CLS-2 | Per task across attempts (RT-TRN-07). |
| ISS-E-17 | The session ID is said to include the Fingerprint hash, but in headless mode the host supplies the session ID. | Baseline | Format for `plugness run` only (RT-FPR-06); headless keeps the host ID. The Fingerprint also carries `brief_hash`. Decision: ADR-035. |
| ISS-E-18 | `live.set` needs a `rebuild_from_history` option and `trail.verify` needs `expected_head`; they are not in the operation list's parameters. The operator-only rule for Live repair is new. | FR-OPS-01; Baseline | Annex C carries the parameters (RT-LIV-24, RT-TRL-11). Decision: ADR-040. |
| ISS-E-19 | The six Hub message kinds have no kind for the answer to a `question`. Delivery of an `amend` to a running host is not specified. | Baseline | Answer = `amend(mode: add, answers)`; delivery as a directive block (RT-DLG-09, RT-DLG-17). |
| ISS-E-20 | On a cache hit the sources do not say whether a task and a session exist. | Baseline | No task, no session; `cache_hit` record (RT-CMP-24). |
| ISS-E-21 | `NFR-DATA-01` and `NFR-DATA-02` list the exact fields of `tasks` and `attempts`; the algorithms need extra columns (`not_before`, `waiting_deadline`, `check_failures`, `last_heartbeat`, `host_pid`). | SRS 3.4.2 | Added as `PROPOSED` columns; accepted, and the field lists of the data requirements include them. Decision: ADR-031. |
| ISS-E-22 | Step 3 says "measure the enforcement level" at each start; a full probe on every start may be too slow for headless attach (50 ms hook target) and the sources give no cache rule. | Baseline | A measurement may be reused when its key matches and its age is below `session.probe_max_age` (RT-SES-04). |
| ISS-E-23 | Host loss while a task is `waiting` has no stated recovery. The Domain-scope budget has no time window. | Baseline | Host loss in `waiting` ends in `failed(host_lost)` by T20. Domain scope is cumulative over all time. Decision: ADR-018. |
| ISS-E-24 | Operator operations are exempt from the epoch fence; the sources do not say. | Baseline | RT-LDG-35 as `PROPOSED`. |
| ISS-E-25 | The cost cap rule is "when the cap is exceeded" in Baseline and "reached" in FR-BUD-01; a single turn can overshoot the cap because usage is known only after the turn. | Baseline; FR-BUD-01 | Gate closes at `headroom <= 0` (reached). Mid-turn stop on `PostToolUse` usage is not specified. |

### 15.2 Numeric tags (`PD`)

All defaults below are provisional defaults (ADR-028). Each is reviewed against the stated measurement.

| ID | Parameter | Default used | Review measurement |
| --- | --- | --- | --- |
| PD-E01 | `session.probe_max_age` | 15 min | Measure probe cost on both OS (G0-08) |
| PD-E02 | `Operations.dispatch.lease`, `Operations.dispatch.heartbeat`, sweep interval | 10 min, 1 min, 10 s | Fault-injection runs of host crash and daemon restart |
| PD-E03 | `session.toolcheck_timeout` | 10 s | Real host start time on both hosts |
| PD-E04 | `Project.approvals.timeout` | 15 min | Operator review. Decision: ADR-078. |
| PD-E05 | `live.lock_timeout`, `live.read_retries`, `live.replace_retries` and delays | 2 s; 3 within 20 ms; 10 attempts, 5 ms doubling to 100 ms | Windows replace-while-reading test (G0-12) |
| PD-E06 | Total Windows replace budget | about 700 ms | Same |
| PD-E07 | `control.steer_max_bytes` | 2048 | Operator review |
| PD-E08 | `Check.no_progress.n` | 5 | Evaluation tasks (Baseline) |
| PD-E09 | `write.response_timeout` | 60 s | Connector latency measurement |
| PD-E10 | `Budget.spec.waiting_timeout` (Annex B PD-B8) | 1 h | Operator review. Decision: ADR-079. |
| PD-E11 | `cancel.confirm_warn` | 60 s | Host termination latency measurement |
| PD-E12 | `hub.max_queue` | 1000 | Load test |
| PD-E13 | `store.busy_timeout` | 5000 ms | Concurrency test with daemon and hooks |
| PD-E14 | `Operations.scale.retries.max` | 3 | Operator review |
| PD-E15 | `handoff.md` size limit | 16 KiB | Review of real hand-offs |
| PD-E16 | Idempotency key construction | `digest(domain, task_id, tool, input_digest, call_seq)` | Connector conformance suite |
| PD-E17 | `Cache.ttl` (Annex B PD-B11) | 1 h | Operator review. Decision: ADR-078. |
| PD-E18 | `Operations.scale.interval`, `idle_timeout` | 30 s, 10 min | Operator review |
| PD-E19 | Retry `backoff_base`, `backoff_cap` | 5 s, 5 min | Operator review |
| PD-E20 | `bytes_per_token` for estimates | 2 | Compare estimates with real usage. Decision: ADR-080. |
| PD-E21 | Numeric PLG-9xxx codes for the symbolic reasons. Resolved: allocated by Annex B section 7.6 (see ISS-E-12). | allocated | Annex B catalog |

### 15.3 `UNVERIFIED` items used

| Tag | Used in | Host fact checked by the gate (ADR-045) |
| --- | --- | --- |
| G0-02 | RT-INS-11, RT-INS-13, Section 2.1 (steps 7, 10) | Session-start and compaction events; marking of host tool results |
| G0-03 | Section 4.4 (P2 on Claude) | Runtime model change, usage reporting |
| G0-05 | RT-LIV-21, Section 4.4 (Codex) | Option change on `resume`; approval for all writes |
| G0-06 | RT-FPR-05, RT-INS-04 | Codex project config and `AGENTS.md` size limit |
| G0-08 | RT-SES-04, RT-INS-15 | Probe without model calls |
| G0-12 | Section 4.9 (W5), RT-LIV-15 | Windows replace-while-reading; fallback pointer file |
