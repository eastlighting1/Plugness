# CS-D A Resident Developer Support Service Handling Hundreds of Requests a Day

> Languages: **English** | [한국어](../../user/case-studies/cs-d-resident-service.md) | [简体中文](../../zh-CN/case-studies/cs-d-resident-service.md)

> **Core question:** How do you operate an Agent service that nobody watches continuously?
> **Lead roles:** Intent Router · Work Dispatcher · Agent Scaler · Task Ledger · Agent Handle · Budget Guard · Agent Watch · Backend Replacement and Library Entry Point
> **Supporting roles:** Agent Hub (→ [CS-F](cs-f-shared-platform-audit.md)) · Output Check (→ [CS-A](cs-a-first-agent-team.md)) · Human Attach (→ [CS-B](cs-b-customer-data.md))
> **Verification status:** `Mock-model run`. The whole flow was run on Codex and Claude Code with the configuration in this document. Model responses and company systems were replaced by test servers. The load of hundreds of requests was not reproduced.

## 1. Characters and Situation

**Lee Junho** is an SRE on the developer platform team at a B2B SaaS company with 300 engineers. The platform team is attaching an Agent service called "DevAssist" to the internal issue tracker. Adding a label assigns the issue to an Agent:

- `bug` label: reproduce the issue and open a draft fix PR.
- `question` label: search internal docs and post an answer.
- `deps` label: bump dependency versions and run tests.

Weekday volume is 300–500 requests per day, spiking on Monday mornings and right before releases. Junho's manager, platform team lead **Bae Sujin**, sets two conditions: "Start this service with a cumulative budget of \$6,000. And if something goes wrong, the system must know before a human does." If you need a monthly budget, separate period management is required; `domain_usd` below does not reset each month.

## 2. Without Plugness

Junho already has familiar internal tooling: webhooks, job queues, workers, and monitoring. Yet stitching them together directly to run an Agent service quickly triggered six operational incidents.

First, routing and task ownership broke down. Wiring issue-tracker webhooks to label-based `if` branches meant issues with no label, or with two labels like `bug, question`, fell through the cracks and vanished (**Incident 1**). Putting Celery or SQS in front of workers did not solve ownership either: queues guarantee "message delivery," not "task state," so when the visibility timeout expired before a long Agent run finished, two workers ended up processing the same issue at once (**Incident 2**). Keeping a fixed worker pool behind cron health checks failed when a worker hung on a model call; its process stayed alive, passed every health check, and stalled 30 issues for half a day (**Incident 3**).

Cost control and observability showed the same blind spots. A cloud billing dashboard only aggregated spend the next day, so a single task stuck in a loop burned \$200 overnight (**Incident 4**). Using a single bot account to post comments lost continuity whenever a worker restarted and its session changed; a reviewer commenting "@devassist take another look" could not be tied back to the prior task (**Incident 5**). Even with centralized log dashboards, a drop in success rate went unnoticed for two days, and Agent-specific signals like policy allow/deny verdicts did not exist at all (**Incident 6**).

Each familiar tool works well on its own. The problem is that none of them know **Agent task state**. The queue knows messages, monitoring knows processes, and billing knows dollars. Nowhere knows "who is working on this issue right now, how much it has spent, and whether it is done."

## 3. Best Practice

The diagram below shows how the resident `plugness serve` daemon coordinates Intent Router, Task Ledger, Work Dispatcher, Agent Scaler, Budget Guard, and Agent Watch.

```mermaid
flowchart TD
    Webhook["Issue Webhook (Plugness.open)"] --> Router["Intent Router (task_type -> keywords -> classify)"]
    Router -- "no match" --> Human["Human Review Queue"]
    Router -- "matched blueprint" --> Ledger["Task Ledger + Queue (Postgres Backend)"]
    Ledger --> Dispatcher["Work Dispatcher (atomic claim + 20m lease)"]
    Scaler["Agent Scaler (max 12, idle 10m)"] --> Dispatcher
    Budget["Budget Guard (4 USD/task, 250 USD/day, 6000 USD/domain)"] -. "pause on exhausted" .-> Dispatcher
    Dispatcher --> Workers["Worker Pool (bugfixer / doc-answerer / dep-bumper)"]
    Workers --> Watch["Agent Watch (OTLP export + alarms)"]
```

### 3.1 Configuration Files

```yaml
# .plugness/routes/devassist.yaml
apiVersion: plugness/v1alpha1
kind: Routes
metadata: {name: devassist-routes}
spec:
  intent:
    task_types: {bugfix: bugfixer, doc-answer: doc-answerer, dep-bump: dep-bumper}
    keywords:
      - {id: kw-bug,  any: [버그, 에러, 재현, exception, stack trace], blueprint: bugfixer}
      - {id: kw-deps, any: [의존성, 업그레이드, CVE, bump], blueprint: dep-bumper}
    classify:
      enabled: true
      class: router
      choices: [bugfixer, doc-answerer, dep-bumper]
    on_no_match: human_review
```

```yaml
# .plugness/operations/devassist.yaml
apiVersion: plugness/v1alpha1
kind: Operations
metadata: {name: devassist-ops}
spec:
  dispatch:
    max_concurrent: 12
    lease: 20m
    heartbeat: 30s
    policies:
      - {id: keep-one-bugfixer, blueprint: bugfixer, min_queue: 1}
  scale:
    k: 4
    max: 12
    interval: 30s
    idle_timeout: 10m
    retries: {max: 2, backoff_base: 1m, backoff_cap: 10m, jitter_permille: 200}
```

```yaml
# .plugness/budgets/devassist.yaml
apiVersion: plugness/v1alpha1
kind: Budget
metadata: {name: devassist-budget}
spec:
  limits:
    task_usd: "4"
    day_usd: "250"
    domain_usd: "6000"
  pricing:
    version: "2026-12"
    models:
      claude-sonnet-5-5: {input_per_mtok: "3", output_per_mtok: "15"}
      claude-haiku-5-5:  {input_per_mtok: "1", output_per_mtok: "5"}
  on_exhausted: waiting
  waiting_timeout: 12h
```

```yaml
# .plugness/watch/devassist.yaml
apiVersion: plugness/v1alpha1
kind: Watch
metadata: {name: devassist-watch}
spec:
  alarms:
    - {id: success-drop, metric: task_success_permille, op: lt, threshold: 850, window: 1h}
    - {id: cost-spike,   metric: cost_micro_usd,        op: gt, threshold: 40000000, window: 1h}
    - {id: deny-burst,   metric: decisions_deny,        op: gt, threshold: 50, window: 15m}
  export:
    otlp: {enabled: true, endpoint: https://otel.internal.example:4318, protocol: http_protobuf, interval: 30s}
```

```yaml
# plugness.yaml (excerpt)
spec:
  include: [.plugness/extensions/postgres-ledger.yaml, .plugness/extensions/postgres-queue.yaml]
  domains:
    - id: devassist
  backends:
    ledger: {extension: postgres-ledger, options: {dsn_secret: secret://ledger_pg}}
    queue:  {extension: postgres-queue,  options: {dsn_secret: secret://ledger_pg}}
  retention: {ledger: 180d, trail: 400d, payload: redacted}
```

```yaml
# .plugness/blueprints/bugfixer.yaml (excerpt) — doc-answerer and dep-bumper follow the same shape
spec:
  handle: bugfixer@devassist
  class: worker
  budget: devassist-budget
  check: bugfix-check
```

```ts
// services/devassist/webhook.ts — Embedded as a library inside the company's existing webhook server
import { Plugness } from "plugness";

const plugness = await Plugness.open("/srv/devassist", {
  domain: "devassist",
  endpoint: process.env.PLUGNESS_ENDPOINT, tokenPath: process.env.PLUGNESS_TOKEN, // connects to the running serve
}); // Call plugness.close() on webhook server shutdown.

export async function onIssueLabeled(issue: Issue) {
  // Plugness chooses who handles the issue. If there is a bug label, the task type is sent too.
  return await plugness.tasks.submit({
    text: issue.title + "\n" + issue.body,
    ...(issue.labels.includes("bug") ? {task_type: "bugfix"} : {}),
    inputs: [issue.url], base_commit: issue.headSha, done_criteria: ["Check passes"],
  });
}
```

This call creates a `queued` task for the Blueprint that the Intent Router chose and returns right away. The resident process runs it.

```sh
plugness --root /srv/devassist serve
```

### 3.2 Execution and Results

**Monday 09:00–09:40, traffic surges.** The trace below lists what happened then in chronological order. Task IDs are shortened for readability.

**Concurrency prerequisite:** `bugfixer@devassist` is a single slot. A 12-slot pool declares separate Blueprints and Handles such as `bugfixer-01@devassist`, `bugfixer-02@devassist`, etc. If everything else is the same, the dispatcher picks an idle slot. A single Blueprint alone cannot run 12 concurrent sessions; names like `w-07` below represent those distinct slots.

```text
09:00:12 router   iss-4410  task_type=bugfix                  → bugfixer   (rule: task_type)
09:00:13 router   iss-4411  no label, "CVE-2026-1182 fix"     → dep-bumper (rule: kw-deps)
09:00:15 router   iss-4412  no label, "Where is onboarding?"  → doc-answerer (rule: classify)
09:00:16 router   iss-4413  no label, "This quarter's OKRs"   → human_review (classify: out of choices)
09:00:30 scaler   queue 37 → target min(12, ceil(37/4)) = 10 workers (was 3)
09:00:31 dispatch iss-4410 queued → claimed by w-07 (lease 20m)
09:00:31 dispatch iss-4410 claim by w-09 rejected (already claimed)
09:14:02 scaler   w-04 no events for 10m on iss-4398 → stop, requeue (retry 1/2, backoff 1m)
09:22:40 core     iss-4401 checking → failed (bugfix-check: regression exit 1 after 1 retry)
09:23:05 core     iss-4405 running → waiting (input: reproduction steps missing)
09:40:00 watch    alarm deny-burst: decisions_deny 63 > 50 in 15m (blueprint dep-bumper)
```

Junho sees the `deny-burst` alarm and investigates: `dep-bumper` was repeatedly hitting an unapproved package registry. Policy was blocking it, so no damage occurred. Junho updates the Blueprint's instructions.

**Inspect task states:**

```sh
plugness --root /srv/devassist ledger ls
```

```text
TASK      TYPE        HANDLE                  STATE      ATTEMPT  COST
iss-4398  bugfix      bugfixer-04@devassist      running    2        $1.12
iss-4401  bugfix      bugfixer-01@devassist      failed     2        $2.40
iss-4405  bugfix      bugfixer-05@devassist      waiting    1        $0.31
iss-4410  bugfix      bugfixer-07@devassist      running    1        $0.18
…
```

The unclassified `iss-4413` sits before Ledger entry, waiting in the approval queue (`plugness approve --list`) for owner selection. Once Junho picks a Blueprint, the task is created; if Junho rejects it, the request ends.

**Thursday 16:00, daily budget exhausted:**

```text
16:05:41 budget   day_usd 250.00 reached → new claims paused, 9 tasks waiting (timeout 12h)
16:05:41 scaler   target 0 new workers (budget exhausted)
```

In-flight tasks stop without starting a new turn. The daily total rolls over to a new window at UTC 00:00 (09:00 KST). New claims resume only when task, session, and cumulative Domain caps also allow them. Tasks already in `waiting` follow their wait timeout and resume conditions, so a date rollover does not automatically complete or unconditionally resume them.

## 4. Walkthrough

### Piece 1. Route Requests to Owners—Rules First, Model Last

```yaml
intent:
  task_types: {bugfix: bugfixer, ...}
  keywords:   [...]
  classify:   {enabled: true, choices: [bugfixer, doc-answerer, dep-bumper]}
  on_no_match: human_review
```

- **What was done.** Intent Router selects a Blueprint in three stages: (1) explicit `task_type`, (2) keyword table, (3) model classification. Model classification is constrained to an enum of choices; anything outside goes to `human_review`. The decision and its rationale are recorded.
- **Why it is needed.** **Incident 1** happened because unmatched requests were dropped. Here, even unmatched requests have a defined destination (`human_review`). Putting deterministic rules first routes most traffic without calling a model; the model only handles genuinely ambiguous requests.
- **Changing rules.** Routing rules live outside sessions, so they can be changed freely and apply to the next request.

### Piece 2. One Task, One Worker—Claim and Lease

```yaml
dispatch: {max_concurrent: 12, lease: 20m, heartbeat: 30s}
```

- **What was done.** Work Dispatcher does not inspect request contents; it atomically assigns (`claim`) an approved task to an idle Agent Instance with a lease. If the lease expires, the task returns to `queued`. A task's lease duration is pinned at claim time.
- **Why it is needed.** **Incident 2** happened because the queue's visibility timeout did not understand Agent task duration. A claim is an atomic update on the Task Ledger, so a second claim is rejected (`claim by w-09 rejected` in Section 3.2).

### Piece 3. Replace Stalled Workers and Fail Cleanly Past the Limit

```yaml
scale:
  k: 4
  max: 12
  idle_timeout: 10m
  retries: {max: 2, backoff_base: 1m, backoff_cap: 10m}
```

- **What was done.** Agent Scaler computes the target worker count as `min(max, ceil(queue_length / k))`. If no events arrive for 10 minutes after the last event, it stops the session and requeues the task. Once retries hit the limit, the task transitions to `failed`.
- **Why it is needed.** **Incident 3** happened because "process is alive" was mistaken for "making progress." Scaler judges liveness by Agent events (tool calls, turn completions). Because the scaling formula is deterministic, you can always explain "why 10 workers right now?"

### Piece 4. Single Source of Truth for Task State

```text
queued → claimed → running → checking → done | failed
         + waiting · reconcile · cancelling · cancelled
```

- **What was done.** All task state lives in one Task Ledger. Transitions are transactional, and the state machine is fixed in the Plugness core; Agents cannot mutate state directly.
- **Why it is needed.** Different failure causes transition to different states, implementing the Ecosystem's failure-cause classification:
  - Missing input → `waiting`. Retrying `iss-4405` without reproduction steps is pointless; wait for the issue author.
  - Tool/environment failure → requeue with backoff. Another worker picks up the stalled `iss-4398`.
  - Quality check failure → `failed`. `iss-4401` ends with its check report attached.
  - Uncertain external write → `reconcile`. Covered in [CS-B](cs-b-customer-data.md).

### Piece 5. Sessions Change; the Name Stays

```yaml
handle: bugfixer@devassist
```

- **What was done.** Agent Handle is the stable address other Agents, humans, and external systems use to reach an Agent. It points to the currently active session, stored in the Ledger and updated via compare-and-set.
- **Why it is needed.** **Incident 5** happened because external systems had to know raw session IDs. When a worker is replaced, only the Handle mapping updates; the issue tracker keeps sending messages to the same name. Multi-Handle message routing is covered under Agent Hub in [CS-F](cs-f-shared-platform-audit.md).

### Piece 6. Spending Limits Are Enforced

```yaml
limits: {task_usd: "4", day_usd: "250", domain_usd: "6000"}
pricing: {version: "2026-12", ...}
on_exhausted: waiting
```

- **What was done.** At the end of every turn, Budget Guard computes cumulative spend from usage × price table. Once a limit is reached, the session starts no new turn and Scaler pauses new claims. Limits can be set per task, session, day, and Domain. The price table version is recorded in the Run Fingerprint.
- **Why it is needed.** **Incident 4** happened because costs were tallied after the fact. `task_usd: "4"` prevents starting the next turn; because it does not pre-reserve the cost of an in-progress turn, the final turn can exceed the threshold. `day_usd` is the UTC daily total, and `domain_usd` is the cumulative Domain cap. Tasks in `waiting` follow approved budget, resume conditions, and wait timeout.
- **Changing limits.** Tightening a cap takes effect immediately; raising it requires approval (see [CS-E](cs-e-live-intervention.md)).

### Piece 7. The System Knows Before Humans Do

```yaml
alarms:
  - {id: success-drop, metric: task_success_permille, op: lt, threshold: 850, window: 1h}
  - {id: deny-burst,   metric: decisions_deny,        op: gt, threshold: 50,  window: 15m}
```

- **What was done.** Agent Watch collects metrics, exports them over OpenTelemetry, and evaluates fixed-threshold alarms. Metrics include Agent-native signals: policy decision latency, allow/ask/deny counts, tokens, spend, and task success rate.
- **Why it is needed.** **Incident 6** happened because only generic infra metrics existed. A sudden spike in `decisions_deny` signals that policy is doing its job, but an Agent's instructions or environment are misconfigured. That is how Junho spotted the `dep-bumper` issue in Section 3.2. Metric names and units are pinned to the Plugness version so dashboards do not break.

### Piece 8. Run on Top of Company Infrastructure

```yaml
backends:
  ledger: {extension: postgres-ledger, ...}
  queue:  {extension: postgres-queue, ...}
```
```ts
const plugness = await Plugness.open("/srv/devassist", {
  domain: "devassist", endpoint: process.env.PLUGNESS_ENDPOINT, tokenPath: process.env.PLUGNESS_TOKEN,
});
```

- **What was done.** The default SQLite implementations for Ledger and Queue are swapped out for company Postgres adapters, declared as `type: backend` Extensions and loaded via `include`. The existing webhook server embeds Plugness as a library rather than shelling out to the CLI.
- **Why it is needed.** Plugness stays agnostic to your infrastructure. External storage sits behind Backend interfaces, and `plugness backend test postgres-ledger` verifies adapter conformance. Because the library and CLI share the same core, they produce identical decisions: Junho uses the CLI (`ledger ls`) for live ops and the library for service integration.

## 5. Boundaries of This Case

- How well issues are fixed depends on each Blueprint and the quality of its check commands. Plugness ensures tasks are fairly dispatched, do not stall silently, and stay within budget.
- Container orchestration and server deployment belong to Junho's infrastructure; `plugness serve` is a process running on top of it.
- Responding to alarms remains human work. Plugness provides the alarm and the evidence (which Blueprint, which verdicts).
