# 5. Delegating and Collecting Results

> Languages: **English** | [한국어](../../user/ecosystem/05-delegate-and-collect.md) | [简体中文](../../zh-CN/ecosystem/05-delegate-and-collect.md)

This chapter covers eight features that let a Main Agent delegate work, track progress, verify and accept results, and preserve essential context across compaction and restarts.

```mermaid
sequenceDiagram
  participant M as Main Agent
  participant P as Plugness
  participant S as Sub-agent
  M->>P: plugness_delegate
  Note over P: Check Dispatch Table, Ledger queued
  P->>S: Render Brief and create Workcell, perform task
  S->>P: plugness_report_done
  Note over P: Ledger checking, Output Check and Output Shield, save to Artifact Store
  P->>M: plugness_collect (submission, check results, unchecked items)
  M->>P: plugness_accept (Ledger done) or plugness_request_changes (contract +1)
```

Delegation and verification flow through Dispatch Table, Task Ledger, Output Check, and Accepting Results. Artifact Store, Working Context, Session Volume, and Shared Workspace preserve deliverables and state across the lifecycle.

## 5.1 Dispatch Table

**The Dispatch Table is a Main Agent's delegation allowlist.** It defines which Sub-agent Blueprints it may delegate to, for which task types, and with which tool scope.

```yaml
# .plugness/blueprints/lead.yaml
apiVersion: plugness/v1alpha1
kind: Blueprint
metadata: {name: lead}
spec:
  purpose: Split bug issues into implementation and review, and accept the final result.
  instructions: |-
    Split the issue into an implementation task and a review task.
    Accept a result only when its check passed and the reviewer found no blocking issue.
  handle: lead@shop
  class: lead
  domains: [shop]
  tools: [Read]
  fence: {fs: read_only, net: off, shell: off}
  shield: [code-shield]
  delegate:
    - {to: implementer, task_types: [bugfix], tools: [Read, apply_patch]}
    - {to: reviewer,    task_types: [review], tools: [Read]}
```

Every target must exist as a Blueprint. `implementer` is the one from Chapter 2; add a read-only `reviewer`:

```yaml
# .plugness/blueprints/reviewer.yaml
apiVersion: plugness/v1alpha1
kind: Blueprint
metadata: {name: reviewer}
spec:
  purpose: Review the implementation and report blocking issues.
  instructions: |-
    Review the submitted change against the done criteria.
    Report blocking issues first. Do not modify files.
  handle: reviewer@shop
  domains: [shop]
  tools: [Read]
  fence: {fs: read_only, net: off, shell: off}
  shield: [code-shield]
```

Each entry in `delegate` specifies three fields:

- `to`: Eligible target Sub-agent Blueprint.
- `task_types`: Allowed task types for that Blueprint. When non-empty, requests must supply a matching top-level `task_type`; omitting or leaving it empty allows only untyped delegation.
- `tools`: Tool subset grantable on delegation, which must stay within the target Blueprint's `tools` (`PLG-6023`).

### Behavior

- A Blueprint with a `delegate` table becomes a Main Agent and automatically receives `plugness_delegate`, `plugness_collect`, `plugness_accept`, `plugness_request_changes`, `plugness_cancel`, and `plugness_control`. Listing them manually without a `delegate` table raises `PLG-6028`.
- Every delegation is checked against the table; unlisted targets are denied with `PLG-9019`.
- **Delegation cannot exceed the delegator's own authority.** Wider scope, tools, or budget is denied with `PLG-9027` or `PLG-9052`.
- **Sub-agents do not re-delegate.** Attempts are denied with `depth_limit`; use Agent Link in Chapter 6 for direct Agent-to-Agent calls.
- Delegations render into Briefs and enter the Ledger as `queued`. Subtasks of a Main started with `plugness run` are run by that `run`; other queued tasks are run by `plugness serve`.
- While waiting for subtasks, the Main consumes no turns; Plugness notifies it when subtask state changes.
- Pass earlier deliverables to later tasks by listing artifact keys (e.g., `shop/shop-412.1/workcell.diff`) in `inputs`. Plugness checks the content and gives it to the Sub-agent. A key added with `plugness_request_changes` is delivered in the next turn. A wrong key of an existing task is rejected with `artifact_not_found`.

### Delegation Request Payload

A Main Agent's `plugness_delegate` call carries the delegation contract:

```json
{"blueprint": "implementer", "task_type": "bugfix",
 "task": {"goal": "Charge the shipping fee once per order.",
          "done_criteria": ["All regression tests pass", "Only src files change"],
          "base_commit": "3f9c2e1d8b7a6c5e4f3021a9b8c7d6e5f4a3b2c1"},
 "budget": {"task_usd": 2.0}}
```

`base_commit` takes a full 40-character commit hash or `HEAD`. A human can queue the same task via CLI:

```sh
plugness task delegate --blueprint implementer --task-type bugfix --goal "Charge the shipping fee once per order." --done "All regression tests pass" --base-commit HEAD
```

**Live mutability:** Targets and `tools` are `tighten-only`, P1 (read on each delegation). Task type definitions are `immutable`.

`task_type` is preserved in the contract, Brief, and audit records; unlisted, missing, or malformed values are rejected before task creation and cannot be changed via amendments. Human CLI calls use operator privileges directly without checking a Main Agent's Dispatch Table, and tasks queued this way are executed by `plugness serve`.

## 5.2 Task Ledger

**The Ledger is the single source of truth for task state.** Check the Ledger—not the conversation—to see who is doing what, what is waiting, and how many attempts occurred.

### States

```mermaid
stateDiagram-v2
  [*] --> queued
  queued --> claimed
  claimed --> running
  running --> checking
  running --> waiting: input / approval / budget
  waiting --> running
  running --> reconcile: uncertain external write
  reconcile --> running
  running --> cancelling
  cancelling --> cancelled
  checking --> done
  checking --> failed
  done --> [*]
  failed --> [*]
  cancelled --> [*]
```

| State | Meaning |
|---|---|
| `queued` | Waiting to be dispatched |
| `claimed` | Claimed by a dispatcher (lease started) |
| `running` | Agent is executing |
| `checking` | Output Check running, or checks passed and waiting for acceptance |
| `waiting` | Waiting for approval, input, budget, or pause (e.g., `waiting(approval)`) |
| `reconcile` | Verifying whether a Connector write actually executed |
| `cancelling` | Cancellation requested, termination not yet confirmed |
| `done` / `failed` / `cancelled` | Terminal states |

### Rules

- **Agents never change state directly.** An Agent can only call `plugness_report_done`; Plugness transitions `checking` to `done` or `failed` based on Output Check.
- Every transition runs in a transaction; invalid transitions are rejected with `PLG-9058`.
- The state machine is fixed in Plugness core and cannot be modified by projects.

### Querying

```sh
plugness ledger ls --state waiting
plugness ledger show shop-412
```

```text
task       722235dc-e393-4bfa-9890-2afeb7f67d5b   settlement@payments
state      done (accepted by plugness)
attempts   1
           attempt-47269e7d8998d23d7ccc60b34c592d6b   submitted 2026-12-16T12:51:15.020Z   session s-9c34123f5592-54ab5684
check      pass
artifacts  payments/722235dc-e393-4bfa-9890-2afeb7f67d5b/workcell.diff
cost       $0.00
```

Agents use `plugness_status` to query only their own tasks and subtasks they delegated.

**Live mutability:** The state machine is `immutable`. Row data changes only via Plugness transition rules.

## 5.3 Output Check

**Output Check verifies whether a result meets completion criteria.** Format is verified with JSON Schema; functionality is verified by check command exit codes.

```yaml
# .plugness/checks/code-check.yaml
apiVersion: plugness/v1alpha1
kind: Check
metadata: {name: code-check}
spec:
  schema:
    type: object
    properties: {summary: {type: string}}
    required: [summary]
    additionalProperties: false
  commands:
    - {id: regression, run: [python, -m, unittest, discover, -s, tests], timeout: 60s, ok_exit: [0]}
  retries: 1
  no_progress: {same_call: 3, idle_turns: 2}
  auto_accept: false
```

```yaml
# .plugness/checks/review-check.yaml — format for review results
apiVersion: plugness/v1alpha1
kind: Check
metadata: {name: review-check}
spec:
  schema:
    type: object
    required: [verdict, findings, evidence, unchecked_items]
    properties:
      verdict: {enum: [approve, request_changes]}
      findings: {type: array, items: {type: string}}
      evidence: {type: array, items: {type: string}}
      unchecked_items: {type: array, items: {type: string}}
    additionalProperties: false
  auto_accept: false
```

Check settings fall into two groups:

- Verification criteria
  - `schema`: JSON Schema for the completion report.
  - `commands[]` (default `[]`): Functional check commands specifying `id`, `run`, `cwd` (default `.`), `ok_exit` (default `[0]`), and `timeout` (default `5m`).
  - `extensions` (default `[]`): Additional `type: check` Extensions.
- Retry and acceptance controls
  - `retries` (default `2`): Maximum change requests on failure.
  - `no_progress`: Aborts stalled runs via `same_call` (default `3`, identical repeated calls) and `idle_turns` (default `4`, turns without diff changes).
  - `auto_accept` (default `false`): Automatically accepts when checks pass if `true`.

### Behavior

- Check commands run inside the Agent's Workcell under fixed timeouts by Plugness itself, independent of the Agent's claims.
- Failures request changes with failure details; exhausting `retries` transitions the task to `failed`.
- **No-progress detection**: Stalled Agents abort regardless of `retries`, preventing silent cost leaks.
- Including `unchecked_items` in review schemas makes the exact scope of verification visible to the Main Agent.

**Live mutability:** Criteria and check commands are `immutable`. `retries` and `no_progress` are `tighten-only`, P1 (next check).

## 5.4 Accepting Results

**Passing Output Check is not the same as acceptance.** Check validates format and tests; the Main Agent judges whether the result meets the goal and accepts it with `plugness_accept`.

```text
plugness_collect(shop-412)
→ {attempt_id: attempt-47269e7d…, state: checking, check: {result: pass}, stale: false, late: false,
   submission: {summary: "...", evidence: []},
   artifacts: [{key: shop/shop-412/workcell.diff, checksum: sha256:…, version: "1"}],
   unchecked: ["performance under load"]}

plugness_accept(shop-412, attempt_id: attempt-47269e7d…, rationale: "Regression tests pass, no blocking reviewer findings")
→ {state: done}
```

| Situation | Outcome |
|---|---|
| Attempt did not pass Check | Acceptance rejected (`check_not_passed`) |
| Result from a prior contract after criteria changed | `stale: true`; not auto-merged, rejected (`stale_attempt`) |
| Result arriving after a cancel request | `late: true`; not auto-merged |
| Artifact version changed | Acceptance rejected (`artifact_version_mismatch`) |

### Requesting Changes

```text
plugness_request_changes(shop-412, mode: add, changes: {done_criteria: ["Add a regression test for 3+ items"]})
→ {contract_version: 3}
```

- `mode: add` appends to existing criteria; `mode: replace` replaces them.
- Each change request increments the contract version by 1, marking results from older versions `stale`.
- Change requests cannot exceed the requester's own authority.

From the CLI, use these four commands to collect, accept, amend, or cancel tasks (obtain `ATTEMPT` from `attempt_id` in `task collect`; collecting before any attempt returns `no_attempt`):

```sh
# 1. Collect submission and check results
plugness task collect TASK

# 2. Accept the result
plugness task accept TASK --attempt ATTEMPT --rationale "Regression tests pass"

# 3. Request contract changes
plugness task changes TASK --mode add --changes '{"done_criteria":["Add regression test"]}'

# 4. Request cancellation
plugness task cancel TASK
```

When `auto_accept: true`, passing Check transitions directly to `done`; use only for mechanical tasks requiring no judgment. `plugness_cancel` enters `cancelling` until host termination is confirmed (`cancelled`) and does not delete the Workcell.

## 5.5 Artifact Store

**Artifact Store keeps deliverables and long-lived documents as objects.** Workcell diffs, reports, and check logs are stored here, with file changes always named `workcell.diff`.

- Keys follow `{domain}/{task_id}/{name}`; invalid keys are rejected with `PLG-9069`.
- **Write-once.** Overwriting existing keys fails with `PLG-9071`, preserving accepted outputs.
- Checksums are recorded on write and verified on read; mismatches fail with `PLG-9070`.
- Uploads run in Plugness's delivery stage only after Output Shield passes, never by the Agent.
- Default storage is a local directory; attach an object-store adapter via `Project.backends.artifact`.

**Live mutability:** `immutable`.

## 5.6 Working Context

**Working Context is what the model currently sees.** When it fills up, the host compacts it probabilistically without guaranteeing what survives.

Plugness stores critical state outside the context (Brief files, Ledger, Live Config) and **reinjects a fixed block** after compaction containing three items: the rendered Boot Brief, a task summary of current Ledger state and contract, and active Steering directives from `control.steer`.

```text
# log example (illustrative)
[core] reinjected fixed block: brief, ledger summary, directive rev 12
```

Pass critical constraints via Brief or Steering rather than conversation so they survive compaction.

**Live mutability:** Compaction thresholds are `immutable`. Steering follows Agent Control (P2).

## 5.7 Session Volume

**A Session Volume holds one session's logs and working files,** enabling interrupted sessions to continue.

- Always resume using the **session ID stored in the Ledger**, never an ID from memory or logs.
- A git commit is created in the Workcell after each stage to mark clean resume points.
- Host SDK session files live in a per-session directory managed by Plugness.
- Resuming fails on a `queued` task without a session ID (`PLG-9066`) or a changed Blueprint hash (`PLG-9067`).

```sh
plugness ledger show shop-412        # check stored session ID
plugness run --resume s-impl-0412    # continue from previous conversation and Workcell
```

This differs from `plugness control resume`, which unpauses a paused session. See [8.6 Resuming After Interruption](08-audit-and-recover.md#86-resuming-after-interruption) for the full procedure.

**Live mutability:** `immutable`.

## 5.8 Shared Workspace

**Shared Workspace is a file area readable by multiple Agents.** Use it to gather outputs from multiple Agents, such as research notes feeding a report.

```yaml
# Research Agent (excerpt) — reads shared area, writes to its own subdirectory and shared notes
spec:
  shared: {path: shared/weekly, write_subdir: notes, notes: log.md}
```

```yaml
# Writer Agent (excerpt) — reads the notes. Its own folder has the default name (the Blueprint name)
spec:
  shared: {path: shared/weekly}
```

The area is split by Domain, and missing folders are created at session start:

```text
shared/weekly/<domain>/common/            Material that everyone reads (placed by humans)
shared/weekly/<domain>/agents/<name>/     Folder writable only by that Agent (write_subdir)
shared/weekly/<domain>/notes/log.md       Shared notes (one JSON entry per line)
```

Agents use these paths directly in file tools (even inside Workcells or containers); shell commands cannot see this area.

`spec.shared` accepts three fields:

- `path`: Root path of the shared area.
- `write_subdir`: Subdirectory this Agent may write to (defaults to the Blueprint name; Agents with `fence.fs: read_only` cannot write).
- `notes`: Single-segment shared notes file name, which automatically attaches `plugness_note_append`.

### Rules

- **The common area is read-only.** Each Agent writes only to its own subdirectory, preventing write contention.
- **Shared notes are append-only.** Notes are hash-chained; detecting a broken chain denies subsequent calls by that Agent with `PLG-9073`.
- Content written by other Agents is treated as data and passes through Input Shield.
- Contents can change at any time and are observed on the next read.

**Live mutability:** Access permissions are `immutable`. File contents are data, not configuration.

---

**Previous Chapter:** [Chapter 4. Connecting to the Outside](04-connect-outside.md) | **Next Chapter:** [Chapter 6. Operating Multiple Agents](06-run-many-agents.md) covers Intent Router, Work Dispatcher, Agent Scaler, Agent Link, Agent Hub, and Budget Guard.
