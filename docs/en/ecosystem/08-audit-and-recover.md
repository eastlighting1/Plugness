# 8. Recording, Auditing, and Recovering

> Languages: **English** | [한국어](../../user/ecosystem/08-audit-and-recover.md) | [简体中文](../../zh-CN/ecosystem/08-audit-and-recover.md)

This chapter covers proving what happened, diagnosing why something failed, and safely resuming interrupted work.

Action Trail and Run Fingerprint prove execution history and configuration integrity, while runtime snapshot queries and the failure investigation order isolate root causes quickly. Retention policies and crash recovery procedures support compliance and fault tolerance.

## 8.1 Action Trail

**Action Trail is an append-only log recording who took what action.** It serves as the evidence base for auditing and recovery.

### Recording Principles

Action Trail enforces four strict principles:

1. **Record before executing.** Decisions and actions are written to Trail first; if writing fails, execution is refused (`PLG-9005`).
2. **Append-only.** Existing records cannot be modified or deleted.
3. **Hash-chained.** Each record embeds the previous record's hash, so altering or removing any record breaks the chain.
4. **Domain-isolated.** Every record carries a Domain ID.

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

Every significant event in a session is captured as a structured record (raw inputs are omitted by default, keeping only hashes and redacted values):

- **Decisions and external I/O**
  - Decision records: Domain, session, role, host, tool, input hash, snapshot ID, Live revision, matched rule, extension response, decision, and reason.
  - Writes and network: `write_intent` and `write_result` for Connector writes, plus every allowed or denied outbound Egress request.
- **Configuration, control, and collaboration**
  - Config changes: `config_change` (revision, scope, key, before/after hashes, approval ID) and `config_applied` (Live revision applied by a session).
  - Control, approvals, and delegation: `control` commands and issuers, approval requests/decisions/reasons/approvers, delegation contracts, and Intent Router selection bases.

### Integrity Verification

```sh
plugness trail verify --domain payments
```

```text
trail payments: 49 records, seq 1..49, head sha256:77eb6b67c0f3f56d992324c233f99cd5b112173f893e5f32679d6686447a8bd7
chain: ok
```

A broken chain reports `PLG-9037`. Because a hash chain alone cannot detect a full rewrite of the store, **compare against an externally stored head** periodically using `--head`:

```sh
plugness trail verify --domain payments --head sha256:77eb6b67…8bd7
```

Never edit corrupted records to pass verification; preserve the original evidence first, then recover. For tamper-resistant (WORM) storage, attach an adapter to `Project.backends.trail`.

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

Queries require `--domain` and can be narrowed with `--task`, `--session`, `--type`, `--from-seq`, and `--limit`.

`trail replay` recomputes a session's decisions from the stored snapshot ID, Live revisions, and inputs, comparing them against the log. Full recomputation (`full`) requires `retention.payload: full`; otherwise it verifies rule IDs and input hashes (`digest_only`) and marks each decision `skipped` with a reason.

**Live mutability:** `immutable`.

## 8.2 Run Fingerprint

**A Run Fingerprint is the fingerprint of all inputs needed to reproduce a session's setup.** It is computed and recorded at session start.

The Fingerprint binds every element defining the run environment:

- **Runtime and configuration**: Plugness version (e.g., `0.1.0`), host SDK/CLI version (e.g., `codex 0.175.2`), Blueprint hash, merged config hash, Extension `code_sha256` hashes, and starting Live Config revision.
- **Task and dependencies**: Brief fingerprint, Workcell mode, Knowledge index version, Budget pricing table version, and external scanner version.

If the Fingerprint cannot be computed, startup fails with `PLG-9060` and the task stays `queued`. Matching Fingerprints guarantee identical boundaries and inputs, not identical model output. Modifying start values (Domain, Blueprint, Brief, Workcell path, base commit, index version, snapshot ID) mid-run is rejected (`PLG-9023`).

## 8.3 Querying Runtime Configuration

When an audit asks what an Agent was allowed to do at the time, inspect **the execution-time snapshot, not the current config**:

```sh
plugness trail query --domain payments --type session_start     # find the session's snapshot ID
plugness read run_config --snapshot sha256:aa19…3e07
plugness read effective_config --role settlement --snapshot sha256:aa19…3e07
plugness live history --scope domain --id payments
```

`run_config` returns sessions run under that snapshot (`runs`) plus the latest Fingerprint, starting Live revision, Workcell, and host. `effective_config --snapshot` shows the merged config for that snapshot regardless of later YAML edits. Inspect Live changes with `live history` and single-decision rationales with `explain`:

```sh
plugness explain --rule refund-needs-human --session s-support-0412
```

## 8.4 Failure Investigation Order

When a rule did not fire, the cause is one of three things: **different target**, **condition did not match**, or **feature unavailable**. Follow these seven steps in order to separate YAML issues from Agent issues:

```sh
# 1. Check task state, waiting reason, and attempt history
plugness ledger show TASK

# 2. Inspect sequence of decisions, actions, and matched rules
plugness trail query --domain D --task TASK

# 3. Verify Action Trail hash chain integrity
plugness trail verify --domain D

# 4. Explain why a specific rule did or did not match
plugness explain --rule RULE --session S

# 5. Look up the cause and fix for an error code
plugness explain PLG-nnnn

# 6. Inspect the snapshot configuration and enforcement status at run time
plugness read run_config --snapshot ID

# 7. Check build, tools, host status, and recent Trail write health
plugness doctor --json
```

### Common Situations

| Situation | Action |
|---|---|
| `waiting(budget_exhausted)` | Raise the budget ceiling and approve it to resume |
| `queued` with `host_lost` or `lease_lost` | Process died or machine slept; `serve` restarts automatically, or run `plugness run --resume SESSION` |
| `waiting(approval)` | Review request ID and reason, then `approve` or `deny` |
| `reconcile` | Verify via existing idempotency key and status endpoint (**never resend with a new key**) |
| Output Check failure | Review results and unchecked items; request changes within retry limit |
| `on_unavailable` assignment rejection | Normal outcome; fix the failing control instead of lowering required levels |
| `measured` is `failed` or `unknown` | Fix the failing control rather than lowering required levels |
| Repeated identical security failures | Retrying does not repair a broken dependency |

## 8.5 Retention Period

```yaml
# plugness.yaml (excerpt)
spec:
  retention: {trail: 1825d, ledger: 1825d, sessions: 90d, payload: redacted}
```

Retention policy is configured under `spec.retention` with four fields: `trail` (default `365d`), `ledger` (default `365d`), `sessions` (default `30d`), and `payload` (`redacted` by default, or `full`/`hash_only`).

Match regulatory requirements where applicable, and use `payload: full` only when strictly necessary because raw payloads may contain PII or secrets.

## 8.6 Resuming After Interruption

### Resume

```sh
plugness ledger show orm-mig.11      # check session ID and state
plugness run --resume s-mig-11       # continue from previous conversation and Workcell
```

`plugness serve` restarts interrupted tasks automatically; use `--resume` (optionally with `--timeout`) when a `plugness run` task was interrupted.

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

When `run` starts, it requeues the interrupted session and continues it (refusing with `resume_not_queued` if the previous process is still alive). Resume uses **only the session ID stored in the Ledger**: `queued` tasks without a session ID fail with `PLG-9066`, and changed Blueprint hashes fail with `PLG-9067` (start a new attempt instead).

The new attempt continues in the same Workcell (or starts a fresh conversation from the Brief and Ledger summary if the host cannot resume), updates Handle mappings via compare-and-set, and resolves uncertain external writes through `reconcile`.

### When the Main Agent Dies

Subtask states live in the Ledger and survive; a resumed Main sees them via `plugness_status`. Tasks whose process died while waiting for approval or another Agent's answer become `failed(host_lost)`. Late requests from the previous Main are rejected on epoch mismatch (`PLG-9059`).

### Daemon and Storage

On startup, the daemon runs recovery first and refuses to start if recovery fails (`PLG-9065`). Knowledge version pins left after a crash are preserved conservatively. Never manually delete active snapshots, Workcells, SQLite databases, or lock files; let retention policies clean them up. A Workcell is deleted only after its diff is saved to the Artifact Store (`PLG-9063` preserves it on save failure).

---

**Previous Chapter:** [Chapter 7. Intervening Live](07-intervene-live.md) | **Next Chapter:** [Appendix](09-appendix.md) provides the complete live-mutability table, common error codes, Agent tool list, and file layout.
