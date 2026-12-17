# 8. Recording, Auditing, and Recovering

> Languages: **English** | [한국어](../../user/ecosystem/08-audit-and-recover.md) | [简体中文](../../zh-CN/ecosystem/08-audit-and-recover.md)

This chapter covers proving what happened, diagnosing why something failed, and resuming interrupted work.

Six mechanisms answer the core audit and recovery questions. [Action Trail](#81-action-trail) proves who did what, when, what was decided, and whether records remain untampered, while [Run Fingerprint](#82-run-fingerprint) captures the exact configuration under which a run executed. [Querying Runtime Configuration](#83-querying-runtime-configuration) lets you inspect the settings and Live changes active at that time, and [Failure Investigation Order](#84-failure-investigation-order) separates configuration issues from Agent issues. Finally, [Retention Period](#85-retention-period) governs how long and in what form records are kept, and [Resuming After Interruption](#86-resuming-after-interruption) explains how to continue safely after a process dies.

## 8.1 Action Trail

**Action Trail is an append-only log recording who took what action.** It serves as the evidence base for auditing and recovery.

### Recording Principles

Action Trail follows four strict principles. First, **record before executing**: decisions and actions are written to Trail first and only then executed, so if writing to Trail fails, execution does not proceed (`PLG-9005`). Second, the log is **append-only**, meaning existing records cannot be modified or deleted. Third, records are **hash-chained**, with each record embedding the hash of the previous record so altering or removing an intermediate record breaks the chain. Finally, every record carries a Domain ID.

```mermaid
flowchart LR
  Act["Decision or action occurs"] --> Wr["Write to Action Trail first"]
  Wr -->|"Write fails"| Stop["Refuse execution (PLG-9005)"]
  Wr -->|"Write succeeds"| Exec["Execute action"]
  Wr --> R1["Record seq 1 (prev: genesis)"]
  R1 --> R2["Record seq 2 (prev: hash 1)"]
  R2 --> RN["Record seq N (head hash)"]
  RN -.->|"Periodic check (--head)"| Ext["External audit system (stored head)"]
```

### What Is Recorded

Every significant event in a session is captured as a structured record. Decision records store the Domain, session, role, host, tool, input hash, snapshot ID, Live revision, matched rule, extension response, decision, and reason. Configuration changes and applications are captured as `config_change` (revision, scope, key, before/after hashes, approval ID) and `config_applied` (Live revision applied by a session). The Trail also logs `control` records (Agent Control command and issuer), approval records (request, decision, reason, approver), delegation records (delegation contract and Intent Router selection basis), `write_intent` and `write_result` records for Connector writes, and all allowed or denied outbound Egress requests. Raw input payloads are not stored by default; only hashes and redacted values are kept ([8.5](#85-retention-period)).

### Integrity Verification

```sh
plugness trail verify --domain payments
```

```text
trail payments: 49 records, seq 1..49, head sha256:77eb6b67c0f3f56d992324c233f99cd5b112173f893e5f32679d6686447a8bd7
chain: ok
```

A broken chain reports `PLG-9037` (`TRAIL_CHAIN_BROKEN`). Because a hash chain alone cannot detect a full rewrite of the store, **compare against an externally stored head** by periodically recording the head hash in an external system (such as a ticket or audit platform) and verifying against it with `--head`:

```sh
plugness trail verify --domain payments --head sha256:77eb6b67…8bd7
```

Never edit corrupted records to make verification pass; preserve the original evidence first, then recover. If tamper-resistant (WORM) storage is required, attach an adapter to `Project.backends.trail`.

### Querying

```sh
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

When querying, `--domain` is required to select the target Domain; you can narrow results with `--task` or `--session`, filter by record type with `--type`, and bound the range with `--from-seq` and `--limit`.

`trail replay` recomputes a session's decisions from the stored snapshot ID, Live revisions, and inputs, and compares them against the log. It reports the count recomputed, any mismatches, and completeness (`full` or `digest_only`). Full recomputation from raw inputs is available only when `retention.payload: full`; otherwise it checks only the consistency of rule IDs and input hashes, and marks each decision as `skipped` with a reason.

**Live mutability:** `immutable`.

## 8.2 Run Fingerprint

**A Run Fingerprint is the fingerprint of all inputs needed to reproduce a session's setup.** It is computed and recorded whenever a session starts.

The Fingerprint binds together every element that defines the run environment: the Plugness version (e.g., `0.1.0`), the host SDK/CLI version (e.g., `codex 0.175.2`), the Blueprint hash of the role definition, the merged configuration hash (combining defaults, Project, Blueprint, and run arguments), the `code_sha256` hashes of all used Extensions, and the starting Live Config revision. It also incorporates the Brief fingerprint, Workcell mode, index version, pricing table version, and external scanner version.

If the Fingerprint cannot be computed, the session does not start and the task stays `queued` (`PLG-9060`). Matching Fingerprints mean "same boundaries and same inputs," not identical model output. Attempting to change a session's start values (Domain, Blueprint, Brief, Workcell path, base commit, index version, snapshot ID) mid-run is rejected (`PLG-9023`).

## 8.3 Querying Runtime Configuration

When an audit asks "what was this Agent allowed to do back then?", inspect **the snapshot from execution time, not the current config**.

```sh
plugness trail query --domain payments --type session_start     # find the session's snapshot ID
plugness read run_config --snapshot sha256:aa19…3e07
plugness read effective_config --role settlement --snapshot sha256:aa19…3e07
plugness live history --scope domain --id payments
```

`run_config` returns the list of sessions that ran with that snapshot (`runs`), plus the Fingerprint, starting Live revision, Workcell, and host of the most recent session. `effective_config --snapshot` returns the merged configuration for that snapshot, so later YAML edits never change its output. Use `live history` to inspect Live changes with revision, actor, before/after values, and approval ID, and use `explain` to inspect the rationale for a single decision:

```sh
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
| `on_unavailable` assignment rejection | Normal outcome; fix the control that failed measurement instead of lowering required levels |
| `measured` is `failed` or `unknown` | Fix the failing control rather than lowering required levels |
| Repeated identical security failures | Retrying does not repair a broken dependency |

## 8.5 Retention Period

```yaml
# plugness.yaml (excerpt)
spec:
  retention: {trail: 1825d, ledger: 1825d, sessions: 90d, payload: redacted}
```

Retention policy is configured under `spec.retention` with four fields: `trail` (Action Trail retention, default `365d`), `ledger` (Task Ledger retention, default `365d`), `sessions` (session log and working file retention, default `30d`), and `payload` (storage format for raw inputs/outputs: `full`, `redacted` by default, or `hash_only`).

Match regulatory retention requirements where applicable. Because `payload: full` stores raw payloads that may contain PII or secrets, use it only when strictly necessary.

## 8.6 Resuming After Interruption

### Resume

```sh
plugness ledger show orm-mig.11      # check session ID and state
plugness run --resume s-mig-11       # continues from the previous conversation and Workcell
```

`plugness serve` runs interrupted tasks again by itself, so it does not need this command. Use it when a task started with `plugness run` was interrupted; you can set a time limit with `--timeout`.

```mermaid
flowchart TD
  Int["Process interrupted"] --> Mode{"Run mode"}
  Mode -->|"plugness serve"| Auto["Auto-requeue and restart"]
  Mode -->|"plugness run"| Cmd["plugness run --resume SESSION"]
  Cmd --> Check{"Validate session ID and Blueprint hash"}
  Check -->|"No session ID"| E1["Rejected (PLG-9066)"]
  Check -->|"Blueprint changed"| E2["Rejected (PLG-9067)"]
  Check -->|"Valid"| Write{"Uncertain external write?"}
  Write -->|"Yes"| Rec["reconcile (verify via status lookup)"]
  Write -->|"No"| Cont{"Host can continue conversation?"}
  Cont -->|"Yes"| Same["Continue conversation in same Workcell"]
  Cont -->|"No"| Fresh["Start new conversation from Brief and Ledger summary"]
```

When `run` starts, it finds the interrupted session, returns the task to the queue, and continues it; if the previous process is still alive, it refuses with `resume_not_queued`. Resume uses **only the session ID stored in the Ledger**: a `queued` task with no session ID cannot be resumed (`PLG-9066`), and if the recomputed Blueprint hash differs because the role definition changed, resume is rejected (`PLG-9067`) and you must start a new attempt.

The new attempt continues the previous conversation in the same Workcell, or starts a new conversation from the Brief and Ledger summary if the host cannot continue it. On resume, the Handle mapping points to the new session via compare-and-set, failing if another process updated it first. If an in-flight external write has an uncertain outcome, the task enters `reconcile` and is resolved through the declared status lookup.

### When the Main Agent Dies

Subtask states live in the Ledger and are not lost; a resumed Main Agent sees its subtasks again via `plugness_status`. A task whose process died while waiting for human approval or for another Agent's answer becomes `failed(host_lost)`, because the waiting call cannot be brought back. Late requests from the previous Main Agent are rejected due to an epoch mismatch (`PLG-9059`), preventing two Main Agents from coordinating the same task concurrently.

### Daemon and Storage

On startup, the daemon runs recovery first, and if recovery fails, the daemon does not start (`PLG-9065`). Knowledge version pins left behind after a crash are preserved conservatively. Never manually delete active snapshots, Workcells, SQLite databases, or lock files; verify process exit and ownership and let retention policies clean them up. A Workcell is deleted only after its diff is saved to the Artifact Store, and if saving fails, the Workcell is preserved (`PLG-9063`).
