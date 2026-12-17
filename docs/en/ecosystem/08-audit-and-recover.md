# 8. Recording, Auditing, and Recovering

> Languages: **English** | [한국어](../../user/ecosystem/08-audit-and-recover.md) | [简体中文](../../zh-CN/ecosystem/08-audit-and-recover.md)

This chapter covers proving what happened, diagnosing why something failed, and resuming interrupted work.

| Feature | Question |
|---|---|
| [Action Trail](#81-action-trail) | Who did what, when, and what was decided? Have records been tampered with? |
| [Run Fingerprint](#82-run-fingerprint) | Under what exact configuration did that run execute? |
| [Querying Runtime Configuration](#83-querying-runtime-configuration) | What settings and Live changes were active at that time? |
| [Failure Investigation Order](#84-failure-investigation-order) | Why did it fail—config issue or Agent issue? |
| [Retention Period](#85-retention-period) | How long and in what form are records kept? |
| [Resuming After Interruption](#86-resuming-after-interruption) | How do you continue after a process dies? |

## 8.1 Action Trail

**Action Trail is an append-only log recording who took what action.** It serves as the evidence base for auditing and recovery.

### Recording Principles

- **Record before executing.** Decisions and actions are written to Trail first, then executed. If writing to Trail fails, execution does not proceed (`PLG-9005`).
- **Append-only.** Existing records cannot be modified or deleted.
- **Hash-chained.** Each record includes the hash of the previous record; altering or removing an intermediate record breaks the chain.
- Every record carries a Domain ID.

### What Is Recorded

| Record | Contents |
|---|---|
| Decision | Domain, session, role, host, tool, input hash, snapshot ID, Live revision, matched rule, extension response, decision, reason |
| `config_change` | Live Config change: revision, scope, key, before/after hashes, approval ID |
| `config_applied` | Live revision applied by a session |
| `control` | Agent Control command and issuer |
| Approval | Approval request, decision, reason, approver |
| Delegation | Delegation contract, selection basis (Intent Router) |
| `write_intent` / `write_result` | Intent and outcome of Connector writes |
| Egress request | Allowed and denied outbound requests |

Raw input payloads are not stored by default—only hashes and redacted values ([8.5](#85-retention-period)).

### Integrity Verification

```powershell
plugness trail verify --domain payments
```

```text
trail payments: 49 records, seq 1..49, head sha256:77eb6b67c0f3f56d992324c233f99cd5b112173f893e5f32679d6686447a8bd7
chain: ok
```

- A broken chain reports `PLG-9037` (`TRAIL_CHAIN_BROKEN`).
- **Compare against an externally stored head.** A hash chain alone cannot detect a full rewrite of the store. Periodically record the head hash externally (ticket, audit system) and verify against it with `--head`:

  ```powershell
  plugness trail verify --domain payments --head sha256:77eb6b67…8bd7
  ```

- Never edit corrupted records to make verification pass. Preserve the original evidence first, then recover.
- If tamper-resistant (WORM) storage is required, attach an adapter to `Project.backends.trail`.

### Querying

```powershell
plugness trail query --domain payments --task sup-77120 --limit 50
plugness trail query --domain payments --session s-settle-0921 --type control
plugness trail replay s-settle-0921
```

```text
seq 14  2026-12-16T11:43:10.622Z  decision           Write   ask        live_rev 0  rule rules/edit
seq 15  2026-12-16T11:43:10.665Z  approval_request   apr-15  requested  live_rev 0  Review Write request: rule:rules/edit
seq 16  2026-12-16T11:43:10.668Z  state_transition   running → waiting  live_rev 0  approval
seq 17  2026-12-16T11:43:35.733Z  approval_decision  apr-15  timeout    live_rev 0  by plugness
```

| Filter | Meaning |
|---|---|
| `--domain` | Required; Domain to query |
| `--task`, `--session` | Narrow to a task or session |
| `--type` | Record type |
| `--from-seq`, `--limit` | Range |

`trail replay` recomputes a session's decisions from the stored snapshot ID, Live revisions, and inputs, and compares them against the log. It reports the count recomputed, any mismatches, and completeness (`full` or `digest_only`). Full recomputation from raw inputs is available only when `retention.payload: full`; otherwise it checks only the consistency of rule IDs and input hashes, and marks each decision as `skipped` with a reason.

**Live mutability:** `immutable`.

## 8.2 Run Fingerprint

**A Run Fingerprint is the fingerprint of all inputs needed to reproduce a session's setup.** It is computed and recorded whenever a session starts.

| Field | Example |
|---|---|
| Plugness version | `0.1.0` |
| Host SDK / CLI version | `codex 0.175.2` |
| Blueprint hash | Hash of this role definition |
| Merged config hash | Result of merging defaults, Project, Blueprint, and run arguments |
| Extension code hashes | `code_sha256` of each used Extension |
| Starting Live revision | Live Config revision at session start |
| Other | Brief fingerprint, Workcell mode, index version, pricing table version, external scanner version |

- If the Fingerprint cannot be computed, the session does not start and the task stays `queued` (`PLG-9060`).
- Matching Fingerprints mean "same boundaries and same inputs"—not identical model output.
- Attempting to change a session's start values (Domain, Blueprint, Brief, Workcell path, base commit, index version, snapshot ID) mid-run is rejected (`PLG-9023`).

## 8.3 Querying Runtime Configuration

When an audit asks "what was this Agent allowed to do back then?", inspect **the snapshot from execution time—not the current config**.

```powershell
plugness trail query --domain payments --type session_start     # find the session's snapshot ID
plugness read run_config --snapshot sha256:aa19…3e07
plugness read effective_config --role settlement --snapshot sha256:aa19…3e07
plugness live history --scope domain --id payments
```

- `run_config` returns the list of sessions that ran with that snapshot (`runs`), plus the Fingerprint, starting Live revision, Workcell, and host of the most recent session.
- `effective_config --snapshot` returns the merged configuration for that snapshot; later YAML edits never change its output.
- `live history` shows Live changes with revision, actor, before/after values, and approval ID.
- Inspect the rationale for a single decision with `explain`:

  ```powershell
  plugness explain --rule refund-needs-human --session s-support-0412
  ```

## 8.4 Failure Investigation Order

When a rule did not fire, the cause is one of three things: **different target**, **condition did not match**, or **feature unavailable**. Separating these tells you whether the bug is in YAML or in the Agent.

| Step | Command | What to Check |
|---|---|---|
| 1 | `plugness ledger show TASK` | State, waiting reason, attempt history |
| 2 | `plugness trail query --domain D --task TASK` | Sequence of decisions and actions, matched rules |
| 3 | `plugness trail verify --domain D` | Whether records are intact |
| 4 | `plugness explain --rule RULE --session S` | Why a rule did or did not match |
| 5 | `plugness explain PLG-nnnn` | Cause and fix for an error code |
| 6 | `plugness read run_config --snapshot ID` | Configuration and enforcement status at that time |
| 7 | `plugness doctor --json` | Build, tools, host status, recent Trail write health |

### Common Situations

| Situation | Action |
|---|---|
| `waiting(budget_exhausted)` | Raise the budget ceiling and approve it; the task then continues |
| `queued` with `host_lost` or `lease_lost` | The process died or the computer slept for a long time. `serve` runs the task again, or continue it with `plugness run --resume SESSION` |
| `waiting(approval)` | Review request ID and reason, then `approve` or `deny` |
| `reconcile` | Verify using the existing idempotency key and status endpoint; **never resend with a new key** |
| Output Check failure | Inspect results and unchecked items; request changes within retry limit |
| `on_unavailable` assignment rejection | Normal outcome; fix the control that failed measurement—do not lower required levels |
| `measured` is `failed` or `unknown` | Fix the failing control rather than lowering required levels |
| Repeated identical security failures | Retrying does not repair a broken dependency |

## 8.5 Retention Period

```yaml
# plugness.yaml (excerpt)
spec:
  retention: {trail: 1825d, ledger: 1825d, sessions: 90d, payload: redacted}
```

| Field | Default | Meaning |
|---|---|---|
| `trail` | `365d` | Action Trail retention period |
| `ledger` | `365d` | Task Ledger retention period |
| `sessions` | `30d` | Session log and working file retention period |
| `payload` | `redacted` | Storage format for raw inputs/outputs: `full` (raw), `redacted` (masked), `hash_only` (hash only) |

- Match regulatory retention requirements where applicable.
- `payload: full` stores raw payloads that may contain PII or secrets; use it only when strictly necessary.

## 8.6 Resuming After Interruption

### Resume

```powershell
plugness ledger show orm-mig.11      # check session ID and state
plugness run --resume s-mig-11       # continues from the previous conversation and Workcell
```

`plugness serve` runs interrupted tasks again by itself, so it does not need this command. Use it when a task started with `plugness run` was interrupted. You can set a time limit with `--timeout`.

- When `run` starts, it finds the interrupted session, returns the task to the queue, and continues it. If the previous process is still alive, it refuses with `resume_not_queued`.
- The new attempt continues the previous conversation in the same Workcell. If the host cannot continue the conversation, a new conversation starts from the Brief and the Ledger summary.
- Resume uses **only the session ID stored in the Ledger**.
- The Blueprint hash is recomputed; if it differs, resume is rejected (`PLG-9067`). If the role definition changed, start a new attempt.
- A `queued` task with no session ID cannot be resumed (`PLG-9066`); start a new attempt.
- On resume, the Handle mapping points to the new session via compare-and-set; if another process updated it first, the update fails.
- If an in-flight external write has an uncertain outcome, the task enters `reconcile` and is resolved through the declared status lookup.

### When the Main Agent Dies

- Subtask states live in the Ledger and are not lost. A resumed Main Agent sees its subtasks again via `plugness_status`.
- A task whose process died while it was waiting for human approval or for another Agent's answer becomes `failed(host_lost)`, because the waiting call cannot be brought back.
- Late requests from the previous Main Agent are rejected due to an epoch mismatch (`PLG-9059`), preventing two Main Agents from coordinating the same task concurrently.

### Daemon and Storage

- On startup, the daemon runs recovery first; if recovery fails, the daemon does not start (`PLG-9065`).
- Knowledge version pins left behind after a crash are preserved conservatively.
- Never manually delete active snapshots, Workcells, SQLite databases, or lock files. Verify process exit and ownership, and let retention policies clean them up.
- A Workcell is deleted only after its diff is saved to the Artifact Store; if saving fails, the Workcell is preserved (`PLG-9063`).
