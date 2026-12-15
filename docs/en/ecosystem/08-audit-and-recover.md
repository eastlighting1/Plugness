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
# example output (illustrative)
trail payments: 1,284,551 records, seq 1..1284551, head sha256:7d0c…91aa
chain: ok
```

- A broken chain reports `PLG-9037` (`TRAIL_CHAIN_BROKEN`).
- **Compare against an externally stored head.** A hash chain alone cannot detect a full rewrite of the store. Periodically record the head hash externally (ticket, audit system) and verify against it with `--head`:

  ```powershell
  plugness trail verify --domain payments --head sha256:7d0c…91aa
  ```

- Never edit corrupted records to make verification pass. Preserve the original evidence first, then recover.
- If tamper-resistant (WORM) storage is required, attach an adapter to `Project.backends.trail`.

### Querying

```powershell
plugness trail query --domain payments --task sup-77120 --limit 50
plugness trail query --domain payments --session s-settle-0921 --type control
plugness trail replay s-settle-0921
```

| Filter | Meaning |
|---|---|
| `--domain` | Required; Domain to query |
| `--task`, `--session` | Narrow to a task or session |
| `--type` | Record type |
| `--from-seq`, `--limit` | Range |

`trail replay` recomputes a session's decisions from the stored snapshot ID, Live revisions, and inputs, and compares them against the log. It reports the count recomputed, any mismatches, and completeness (`full` or `digest_only`). Full recomputation from raw inputs is available only when `retention.payload: full`; otherwise it checks consistency of rule IDs and input hashes.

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
plugness read run_config --snapshot sha256:aa19…3e07
plugness read effective_config --role settlement --snapshot sha256:aa19…3e07
plugness live history --scope domain --id payments
```

- `run_config` returns the pinned snapshot ID, Fingerprint hash, Live revisions applied so far, and per-control enforcement status.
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
| `waiting(budget)` | Resume after an approved budget increase |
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
| `payload` | `redacted` | Storage format for raw inputs/outputs: `full`, `redacted`, `hash_only` |

- Match regulatory retention requirements where applicable.
- `payload: full` stores raw payloads that may contain PII or secrets; use it only when strictly necessary.

## 8.6 Resuming After Interruption

### Resume

The current public resume API extends only to selecting the resume target from the Ledger. The target must be a task that has recovered back to `queued`; a `running` task is rejected with `resume_not_queued`. Even when selection succeeds, no host resume provider is wired yet, so it returns `trusted_host_measurement_required` with `model_started: false`. The hash verification and Handle swap below describe the internal resume lifecycle contract with a trusted provider connected, not a successful public command.

```powershell
plugness ledger show orm-mig.11      # check stored session ID and state
plugness run --resume s-mig-11       # public path currently does not resume the host
```

- Resume uses **only the session ID stored in the Ledger**.
- The Blueprint hash is recomputed; if it differs, resume is rejected (`PLG-9067`). If the role definition changed, start a new attempt.
- A `queued` task with no session ID cannot be resumed (`PLG-9066`); start a new attempt.
- On resume, the Handle mapping points to the new session via compare-and-set; if another process updated it first, the update fails.
- If an in-flight external write has an uncertain outcome, the task enters `reconcile` and is resolved through the declared status lookup.

### When the Main Agent Dies

- Subtask states live in the Ledger and are not lost. A resumed Main Agent sees its subtasks again via `plugness_status`.
- Late requests from the previous Main Agent are rejected due to an epoch mismatch (`PLG-9059`), preventing two Main Agents from coordinating the same task concurrently.

### Daemon and Storage

- On startup, the daemon runs recovery first; if recovery fails, the daemon does not start (`PLG-9065`).
- Knowledge version pins left behind after a crash are preserved conservatively.
- Never manually delete active snapshots, Workcells, SQLite databases, or lock files. Verify process exit and ownership, and let retention policies clean them up.
- A Workcell is deleted only after its diff is saved to the Artifact Store; if saving fails, the Workcell is preserved (`PLG-9063`).
