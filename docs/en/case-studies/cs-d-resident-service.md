# CS-D A Resident Developer Support Service Handling Hundreds of Requests a Day

> Languages: **English** | [한국어](../../user/case-studies/cs-d-resident-service.md) | [简体中文](../../zh-CN/case-studies/cs-d-resident-service.md)

**Core question:** How do you operate an Agent service that nobody watches continuously?

- **Features covered:** Intent Router · Work Dispatcher · Agent Scaler · Task Ledger · Agent Handle · Budget Guard · Agent Watch · Backend Replacement and Library Entry Point
- **Related cases:** Agent Hub ([CS-F](cs-f-shared-platform-audit.md)) · Output Check ([CS-A](cs-a-first-agent-team.md)) · Human Attach ([CS-B](cs-b-customer-data.md))
- **Verification status:** The full flow was run on both Codex and Claude Code with a mock model. Model responses and company systems were replaced by test servers; the load of hundreds of requests was not reproduced.

## 1. Characters and Situation

**Lee Junho** is an SRE on the developer platform team at a B2B SaaS company with 300 engineers. The platform team is attaching an Agent service called "DevAssist" to the internal issue tracker. Adding a label assigns the issue to an Agent:

- `bug` label: reproduce the issue and open a draft fix PR.
- `question` label: search internal docs and post an answer.
- `deps` label: bump dependency versions and run tests.

Weekday volume is 300–500 requests per day, spiking on Monday mornings and right before releases. Junho's manager, platform team lead **Bae Sujin**, sets two conditions: "Start this service with a cumulative budget of \$6,000. And if something goes wrong, the system must know before a human does." If you need a monthly budget, separate period management is required; `domain_usd` below does not reset each month.

## 2. Six Incidents Without Plugness

Junho tried stitching together familiar internal tools—webhooks, job queues, workers, and monitoring—to run DevAssist, and six operational incidents followed immediately.

### Incident 1: Unmatched issues silently vanish

- **Attempt**: He routed incoming issue webhooks using a simple label `if/else` chain.

  ```ts
  if (labels.includes("bug")) enqueue("bugfixer", issue);
  else if (labels.includes("question")) enqueue("doc-answerer", issue);
  else if (labels.includes("deps")) enqueue("dep-bumper", issue);
  ```

- **Result**: Issues without labels or with conflicting labels like `bug, question` fell through the branch and vanished silently with no fallback queue.

### Incident 2: Two workers process the same issue concurrently

- **Attempt**: He pushed issues into a standard message queue with a 5-minute visibility timeout.

  ```json
  { "queue": "devassist-jobs", "visibilityTimeoutSec": 300 }
  ```

- **Result**: Because the queue tracked message delivery rather than Agent task state, long bug fixes exceeded 5 minutes and the queue redelivered the same issue to a second worker.

### Incident 3: Hung workers pass health checks

- **Attempt**: He monitored worker health with a periodic process check.

  ```sh
  */5 * * * * pgrep -f devassist-worker || systemctl restart devassist-worker
  ```

- **Result**: A worker stuck waiting on an upstream model call kept its OS process alive, passed every health check, and stalled 30 queued issues for half a day.

### Incident 4: Runaway spend surfaces a day too late

- **Attempt**: He relied on the cloud provider's daily billing dashboard to track LLM spend.

  ```sh
  # Daily cost cron running at 08:00 next morning
  aws ce get-cost-and-usage --granularity DAILY
  ```

- **Result**: Because billing aggregated the next day, a single looping bug-fix task burned \$200 overnight before anyone saw it.

### Incident 5: Worker restarts break conversation continuity

- **Attempt**: He stored each issue's thread mapping against the worker's ephemeral session ID.

  ```ts
  issueThreads.set(issue.id, worker.sessionId); // lost or invalidated on restart
  ```

- **Result**: Whenever a worker restarted, its session ID changed, so follow-up PR comments like "@devassist take another look" could not reconnect to the prior task.

### Incident 6: Agent-native failures stay invisible

- **Attempt**: He wired standard HTTP and application error logs into the team's generic log dashboard.

  ```text
  alert: http_5xx_rate > 1% for 5m
  ```

- **Result**: Because tool denials and failing checks still returned HTTP 200, a drop in Agent task success rate went unnoticed for two days, and policy deny bursts never triggered an alert.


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

### 3.1 Route Deterministically and Dispatch with Atomic Leases (Prevents Incidents 1, 2 & 3)

**Incident 1** happened because a flat `if/else` chain had no fallback for unlabeled or ambiguous issues. Intent Router replaces that brittle branch with a three-stage pipeline—deterministic rules first, constrained classification last, and an explicit human fallback when nothing fits.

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

Checking `task_types` and `keywords` before calling the `router` classifier keeps obvious traffic fast and deterministic, without paying model latency on every webhook. When an issue has no label and no matching keyword, `classify` can pick only from `choices`; anything outside those three roles—like an OKR question—falls into `on_no_match: human_review` so it queues for triage instead of silently vanishing.

Once routed, Work Dispatcher and Agent Scaler replace both the 5-minute queue visibility timeout (**Incident 2**) and the `pgrep` process monitor (**Incident 3**).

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

Instead of redelivering messages after a short visibility window, Work Dispatcher claims tasks atomically on the Task Ledger with a `20m` lease renewed every `30s` by heartbeats, rejecting any competing claim (`already claimed`) while `keep-one-bugfixer` ensures bug fixes are never starved by doc questions (**Incident 2**). Agent Scaler computes the pool target deterministically (`min(max, ceil(queue_length / k))`) and watches Agent event streams rather than OS process liveness: if a worker emits no events for `idle_timeout: 10m`, the scaler stops it and requeues the task with jittered backoff (`max: 2`, `1m` to `10m`), clearing hung upstream calls automatically (**Incident 3**).

### 3.2 Enforce Turn-by-Turn Spend Caps and Agent-Native Alarms (Prevents Incidents 4 & 6)

Relying on a next-day billing dashboard failed in **Incident 4** because a single looping task could burn \$200 hours before the daily report ran. Budget Guard moves cost accounting into the turn loop itself.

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

After every turn, core prices token usage against the pinned `pricing` table (`version: "2026-12"`) and checks three nested ceilings: `task_usd: "4"` stops any single runaway issue, `day_usd: "250"` caps daily bursts, and `domain_usd: "6000"` holds Bae Sujin's cumulative service cap. The moment any ceiling is hit, `on_exhausted: waiting` pauses new turns and new claims instead of silently failing or continuing to burn spend (tightening caps takes effect immediately, while raising them requires approval as in [CS-E](cs-e-live-intervention.md)).

To fix **Incident 6**, where HTTP 200 responses hid failing checks and policy denials for two days, Agent Watch exports Agent-native metrics over OTLP with explicit alarm thresholds.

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

Alerting directly on `task_success_permille` (`< 850`), hourly `cost_micro_usd` (`> $40`), and `decisions_deny` (`> 50` in `15m`) catches broken Blueprints, runaway spend, and policy deny bursts within minutes—even when every upstream HTTP call returns `200`.

### 3.3 Back Task State with Postgres, Stable Handles, and Library Submission (Prevents Incident 5)

For a resident service handling hundreds of issues a day, Junho swaps the default SQLite storage for Postgres Ledger and Queue backends (`type: backend` Extensions, verified before deployment via `plugness backend test postgres-ledger`) and sets explicit retention windows.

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

Storing task state in Postgres keeps explicit states—`waiting` (missing input), `failed` (check failure), and `reconcile` (uncertain external write, see [CS-B](cs-b-customer-data.md))—intact across crashes without triggering retry storms.

To eliminate **Incident 5**, where worker restarts broke PR conversation threads, each Blueprint binds to a stable Agent Handle rather than an ephemeral session ID.

```yaml
# .plugness/blueprints/bugfixer.yaml (excerpt) — doc-answerer and dep-bumper follow the same shape
spec:
  handle: bugfixer@devassist
  class: worker
  budget: devassist-budget
  check: bugfix-check
```

`bugfixer@devassist` maps to the active worker session via compare-and-set in the Task Ledger, so follow-up PR comments like `@devassist take another look` keep reaching the right logical worker even after process restarts (cross-Handle routing is covered in [CS-F](cs-f-shared-platform-audit.md)).

Finally, instead of building a separate HTTP ingestion layer that can drift from CLI tooling, Junho embeds `Plugness.open` directly inside the existing webhook server and connects it to the resident `plugness serve` daemon.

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

This call creates a `queued` task for the Blueprint that the Intent Router chose and returns immediately, while the resident process drives dispatching, scaling, and checks:

```sh
plugness --root /srv/devassist serve
```

Because `Plugness.open` uses the exact same core semantics as CLI commands like `ledger ls`, webhook ingestion and operations never drift apart.

### 3.4 Execution and Results

Before reading the Monday morning trace, note one concurrency prerequisite: `bugfixer@devassist` is a single slot. A 12-slot pool declares separate Blueprints and Handles (`bugfixer-01@devassist`, `bugfixer-02@devassist`, and so on) so the dispatcher can pick an idle slot; a single Blueprint alone cannot run 12 concurrent sessions, and names like `w-07` below represent those distinct slots.

#### Step 1: Monday Morning Traffic Surge (09:00–09:40)

The chronological trace below (with shortened task IDs) shows routing, scaling, atomic claims, stall recovery, and Agent-native alarms firing under load:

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

Five safeguards are visible in this single 40-minute window:

- **Four-path routing:** `iss-4410` matches `task_type`, `iss-4411` matches `kw-deps`, `iss-4412` goes to `classify`, and the off-topic OKR issue `iss-4413` lands safely in `human_review`.
- **Deterministic scaling and atomic claims:** At queue depth `37`, the scaler expands from `3` to `10` workers (`ceil(37/4)`), and when `w-07` and `w-09` race for `iss-4410`, the second claim is rejected immediately.
- **Event-driven stall recovery:** When `w-04` emits no events for `10m` on `iss-4398`, the scaler stops it and requeues with a `1m` backoff instead of waiting on a dead OS check.
- **Explicit failure vs. waiting states:** `iss-4401` transitions to `failed` after exhausting its regression check retry, while `iss-4405` pauses in `waiting` because reproduction steps are missing.
- **Agent-native alerting:** `deny-burst` fires at `63 > 50` denials in `15m`, leading Junho straight to `dep-bumper` repeatedly hitting an unapproved package registry. Because Policy blocked every attempt, no damage occurred, and Junho fixes the Blueprint's instructions.

#### Step 2: Inspect Task States in the Ledger

Running `ledger ls` gives Junho a single view of active, failed, and waiting tasks with attempt counts and live spend:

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

Notice that `iss-4398` is on attempt `2` after its stall requeue, while the unclassified `iss-4413` does not appear here at all—it sits before Ledger entry in the approval queue (`plugness approve --list`). Once Junho picks a Blueprint, the task is created; if he rejects it, the request ends cleanly.

#### Step 3: Thursday Daily Budget Exhaustion (16:00)

Late Thursday afternoon, heavy traffic hits the daily ceiling:

```text
16:05:41 budget   day_usd 250.00 reached → new claims paused, 9 tasks waiting (timeout 12h)
16:05:41 scaler   target 0 new workers (budget exhausted)
```

Budget Guard halts new claims on the exact turn `day_usd 250.00` is crossed, and the scaler drops its target to `0` so idle workers do not spin up. In-flight tasks stop without starting a new turn. The daily total rolls over to a new window at UTC 00:00 (09:00 KST), and new claims resume only when task, session, and cumulative Domain caps also allow them. Tasks already in `waiting` follow their wait timeout (`12h`) and resume conditions, so a date rollover does not automatically complete or unconditionally resume them.

## 4. Incident-to-Control Summary

| Incident | Control | Effect |
| --- | --- | --- |
| Incident 1 (Unmatched issues vanish) | Intent Router (`on_no_match: human_review`) | Routes by rules then classifier; queues unmatched items |
| Incident 2 (Duplicate worker processing) | Work Dispatcher (atomic `claim` + `20m` lease) | Rejects concurrent claims and requeues expired leases |
| Incident 3 (Hung workers pass health checks) | Agent Scaler (`idle_timeout: 10m`) | Tracks Agent events, stops stalled workers, and requeues |
| Incident 4 (Runaway spend spotted next day) | Budget Guard (`task`/`day`/`domain` caps) | Tallies spend per turn and pauses claims on exhaustion |
| Incident 5 (Restarts break conversation links) | Agent Handle + Task Ledger CAS | Keeps external addressing stable across worker restarts |
| Incident 6 (Agent-native failures invisible) | Agent Watch (OTLP + fixed alarms) | Alerts on success drop, cost spike, and `decisions_deny` |

---

**Next case:** [CS-E Intervening During a Three-Day Migration](cs-e-live-intervention.md) covers Steering, Live Config, approval-gated Class upgrades, cancellation, and recovery.
