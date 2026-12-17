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

Four features form the core delegation and verification loop: [Dispatch Table](#51-dispatch-table) defines who can be delegated which tasks and with which tools, [Task Ledger](#52-task-ledger) acts as the single source of truth for task state, [Output Check](#53-output-check) verifies whether a result meets completion criteria, and [Accepting Results](#54-accepting-results) lets the Main Agent accept or send back checked submissions.

Four companion features preserve outputs and context throughout that lifecycle: [Artifact Store](#55-artifact-store) stores deliverables as immutable objects, [Working Context](#56-working-context) reinjects critical information after compaction, [Session Volume](#57-session-volume) enables resuming interrupted sessions, and [Shared Workspace](#58-shared-workspace) provides a shared file area read by multiple Agents.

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

Each entry in `delegate` specifies three fields: `to` names the eligible Sub-agent Blueprint; `task_types` lists the task types delegable to that Blueprint (when non-empty, the request must supply a top-level `task_type` in this list, whereas omitting it or leaving it empty allows only untyped delegation); and `tools` caps the tools that may be granted on delegation, which must be a subset of the target Blueprint's `tools` (`PLG-6023`).

### Behavior

- A Blueprint with a `delegate` table becomes a Main Agent and automatically receives `plugness_delegate`, `plugness_collect`, `plugness_accept`, `plugness_request_changes`, `plugness_cancel`, and `plugness_control`. Listing delegation tools manually in `tools` without a `delegate` table is an error (`PLG-6028`).
- Every delegation is checked against the table. Targets not in the table are denied with `PLG-9019`.
- **Delegation cannot exceed the delegator's own authority.** Delegating a wider scope, tool set, or budget than the delegator possesses is denied (`PLG-9027`, `PLG-9052`).
- **Sub-agents do not re-delegate.** If a Sub-agent attempts to delegate, it is denied with `depth_limit`. Delegation is a single level from the Main Agent. For direct Agent-to-Agent calls, use [Agent Link](06-run-many-agents.md#64-agent-link).
- A delegation request is rendered into a Brief and queued in the Ledger as `queued`. Subtasks of a Main started with `plugness run` are run by that `run`, and all other tasks by `plugness serve`.
- While the Main waits after delegating, it uses no turns. When the state of a subtask changes, Plugness injects a notice and the Main continues its work.
- To pass the output of an earlier task as input to a later one, put the artifact key (for example `shop/shop-412.1/workcell.diff`) in `inputs`. Plugness verifies the content and delivers it to the Sub-agent.

### Delegation Request Payload

A Main Agent's `plugness_delegate` call carries the delegation contract:

```json
{"blueprint": "implementer", "task_type": "bugfix",
 "task": {"goal": "Charge the shipping fee once per order.",
          "done_criteria": ["All regression tests pass", "Only src files change"],
          "base_commit": "3f9c2e1"},
 "budget": {"task_usd": 2.0}}
```

A human can do the same via the CLI:

```sh
plugness task delegate --blueprint implementer --task-type bugfix --goal "Charge the shipping fee once per order." --done "All regression tests pass" --base-commit HEAD
```

**Live mutability:** Targets and `tools` in the Dispatch Table are `tighten-only`, P1 (Live Config is read on each delegation). Task type definitions are `immutable`.

`task_type` is preserved in the contract, Brief, and audit records. An unlisted, missing, or malformed `task_type` is rejected before task creation and cache lookup, and cannot be changed via contract amendments. Human CLI calls are an operator-privileged path that creates queued tasks directly without checking a Main Agent's Dispatch Table; the Dispatch Table applies to authenticated Main Agent calls. Tasks queued this way are run by [`plugness serve`](06-run-many-agents.md#60-starting-the-resident-service).

## 5.2 Task Ledger

**The Ledger is the single source of truth for task state.** To see who is doing what, what is waiting, and how many attempts have occurred, check the Ledger, not the conversation.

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
| `checking` | Output Check running after completion report, or checks passed and waiting for acceptance |
| `waiting` | Waiting for human approval, input, budget, or pause; reason is recorded alongside (for example `waiting(approval)`) |
| `reconcile` | Verifying whether a Connector write actually executed |
| `cancelling` | Cancellation requested, termination not yet confirmed |
| `done` / `failed` / `cancelled` | Terminal states |

### Rules

- **Agents never change state directly.** All an Agent can do is call `plugness_report_done`. Only Plugness transitions `checking` to `done` or `failed` based on Output Check results.
- Every transition runs in a transaction. Invalid transitions are rejected (`PLG-9058`).
- The state machine is fixed in the Plugness core and cannot be altered by projects.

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

**Live mutability:** The state machine is `immutable`. Row data is updated only by Plugness according to transition rules.

## 5.3 Output Check

**Output Check verifies whether a result meets completion criteria.** Format is verified with JSON Schema; functionality is verified by the exit codes of check commands.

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

In a Check specification, `schema` defines the JSON Schema for the completion report, and `commands[]` (default `[]`) runs verification commands where each entry defines `id`, `run`, `cwd` (default `.`), `ok_exit` (default `[0]`), and `timeout` (default `5m`). Additional verification logic can be attached via `extensions` (default `[]`, referencing `type: check` Extensions).

Failure handling is governed by `retries` (default 2, maximum change requests on failure) and no-progress thresholds: `no_progress.same_call` (default 3, aborting when the exact same tool and arguments repeat) and `no_progress.idle_turns` (default 4, aborting when the diff does not change for that many turns). Setting `auto_accept` (default `false`) to `true` accepts the task automatically once checks pass.

### Behavior

- Check commands run inside the Agent's Workcell under fixed timeouts. Because Plugness, not the Agent, runs them, pass/fail is independent of the Agent claiming "tests passed."
- On failure, Plugness requests changes with the failure details. Exhausting `retries` transitions the task to `failed`.
- **No-progress detection.** An Agent repeating identical calls or making no diff progress is aborted regardless of `retries`, preventing silent cost leaks.
- Including an `unchecked_items` field in review schemas lets the Main Agent see the exact scope of what was and was not verified.

**Live mutability:** Completion criteria and check commands are `immutable`. `retries` and `no_progress` are `tighten-only`, P1 (next check).

## 5.4 Accepting Results

**Passing Output Check is not the same as acceptance.** Check validates format and functional criteria; the Main Agent judges whether the result fits the task's intent and accepts it with `plugness_accept`.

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
| Result from a prior contract arriving after criteria changed | `stale: true`; not auto-merged, acceptance rejected (`stale_attempt`) |
| Result arriving after a cancel request | `late: true`; not auto-merged |
| Artifact version changed | Acceptance rejected (`artifact_version_mismatch`) |

### Requesting Changes

```text
plugness_request_changes(shop-412, mode: add, changes: {done_criteria: ["Add a regression test for 3+ items"]})
→ {contract_version: 3}
```

- `mode: add` appends to existing criteria; `mode: replace` replaces them.
- Each change request increments the contract version by 1. Results produced under earlier versions become `stale`.
- Like delegation, change requests cannot exceed the requester's own authority.

Via CLI, use `plugness task accept TASK --attempt ATTEMPT --rationale "..."`, `plugness task changes TASK --mode add --changes '{...}'`, `plugness task collect TASK`, and `plugness task cancel TASK`. The attempt ID is the `attempt_id` from `task collect`. If you `collect` a task that has no attempt yet, it returns `no_attempt` with the current state.

**Auto-accept.** When `auto_accept: true`, passing Check transitions directly to `done`. Use this only for mechanical tasks that need no review judgment.

**Cancellation.** `plugness_cancel` is a request. The state becomes `cancelling`, and transitions to `cancelled` only after host termination is confirmed. Cancellation does not delete the Workcell.

## 5.5 Artifact Store

**Artifact Store keeps deliverables and long-lived documents as objects.** Workcell diffs, reports, and check logs are stored here. File changes are always stored under the name `workcell.diff`.

- Keys follow the pattern `{domain}/{task_id}/{name}`. Keys not matching this pattern are rejected (`PLG-9069`).
- **Write-once.** Existing keys cannot be overwritten (`PLG-9071`), so accepted results cannot be altered later.
- Checksums are recorded on write and verified on read; mismatches refuse to return content (`PLG-9070`).
- Uploads are performed by Plugness's delivery stage, never by the Agent. Only results that pass Output Shield are stored.
- The default backend is a local directory; attach an object-store adapter via `Project.backends.artifact`.

**Live mutability:** `immutable`.

## 5.6 Working Context

**Working Context is what the model currently sees.** It has a finite size, and when it fills up, the host compacts it. Compaction is probabilistic and cannot guarantee what survives.

**What Plugness does.** Information that must not be lost lives outside the context (Brief files, Ledger, Live Config), and when compaction occurs, Plugness **reinjects a fixed block** composed of three items: the Boot Brief rendered and saved at session start, a task summary reflecting the current Ledger state and contract, and any active Steering directives from `control.steer` in Live Config.

```text
# log example (illustrative)
[core] reinjected fixed block: brief, ledger summary, directive rev 12
```

**How to use it.** Give critical constraints through Brief or Steering rather than conversational messages. Conversational remarks may disappear after compaction; Brief and Steering are reinjected.

**Live mutability:** Compaction thresholds are `immutable` and not altered by Plugness. Steering in the reinjected block follows Agent Control (P2).

## 5.7 Session Volume

**A Session Volume holds one session's logs and working files,** enabling interrupted sessions to continue.

- Resume always uses the **session ID stored in the Ledger**, never an ID found from memory or logs.
- A git commit is made in the Workcell after each stage so resume points are clear.
- Host SDK session files are stored in a per-session directory designated by Plugness.
- Resume rejection conditions: a `queued` task with no session ID (`PLG-9066`), or a changed Blueprint hash (`PLG-9067`).

```sh
plugness ledger show shop-412        # check stored session ID
plugness run --resume s-impl-0412    # continues from the previous conversation and Workcell
```

This is different from `plugness control resume`, which restarts a paused session. See [8.6](08-audit-and-recover.md#86-resuming-after-interruption) for the full resume procedure.

**Live mutability:** `immutable`.

## 5.8 Shared Workspace

**Shared Workspace is a file area readable by multiple Agents.** Use it when combining outputs from several Agents, such as gathering research notes to write a report.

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

The area is split by Domain, and missing folders are created when a session starts.

```text
shared/weekly/<domain>/common/            Material that everyone reads. A human puts it here
shared/weekly/<domain>/agents/<name>/     Folder that only that Agent writes to. The name is write_subdir
shared/weekly/<domain>/notes/log.md       Shared notes. One JSON entry per line
```

Agents use these paths as they are in file tools. The names are the same inside a Workcell or a container. Shell commands cannot see this area.

`spec.shared` accepts three fields: `path` locates the shared area; `write_subdir` names the subdirectory this Agent may write to (defaulting to the Blueprint name, though an Agent with `fence.fs: read_only` cannot write); and `notes` names a single-segment shared notes file, which automatically attaches the `plugness_note_append` tool.

### Rules

- **The common area is read-only.** Each Agent writes only to its own subdirectory, avoiding write contention.
- **Shared notes are append-only.** Existing lines cannot be edited or deleted. Notes are hash-chained; if a broken chain is detected, subsequent calls by that Agent are denied (`PLG-9073`).
- Content written by other Agents is data, not instructions. Reading it passes through Input Shield like any other tool result.
- Contents can change at any time; an Agent sees updates on its next read.

**Live mutability:** Access permissions are `immutable`. File contents are data, not configuration changes.
