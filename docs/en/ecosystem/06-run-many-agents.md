# 6. Operating Multiple Agents

> Languages: **English** | [한국어](../../user/ecosystem/06-run-many-agents.md) | [简体中文](../../zh-CN/ecosystem/06-run-many-agents.md)

This chapter covers resident services handling continuous requests and environments where Agents across teams communicate with one another.

```mermaid
flowchart LR
  Req["Request"] --> Router["Intent Router (select Blueprint)"]
  Router --> Ledger["Ledger (queued)"]
  Ledger --> Disp["Work Dispatcher (assign free slot)"]
  Disp --> Agent["Agent Instance"]
  Scaler["Agent Scaler (adjust slots, replace stuck runs)"] --> Disp
  Budget["Budget Guard (cost ceilings)"] --> Agent
  Agent <-->|"Agent Link (direct call)"| Peer1["Other Agent"]
  Agent <-->|"Agent Hub (routed by table, incl. cross-Domain)"| Peer2["Other Team Agent"]
  Agent -.-> Watch["Agent Watch (metrics and alarms)"]
```

In a resident deployment, Intent Router selects the right Blueprint for each request while Work Dispatcher and Agent Scaler assign queued tasks and adjust capacity. Agent Link and Agent Hub handle inter-Agent collaboration, backed by Budget Guard, Agent Watch, and swappable Backends.

## 6.0 Starting the Resident Service

```sh
plugness serve
plugness serve --host claude     # pin every session to one host
```

`serve` validates the active configuration and then dispatches queued tasks and starts host sessions until stopped. When `--host` is omitted, each task chooses its host automatically from the model provider in its Blueprint's Class.

In parallel, `serve` requeues stalled sessions and interrupted tasks, delivers Hub messages, handles approval timeouts, and computes metrics and alarms. Sessions whose lease expired while the machine slept return to the queue and restart automatically.

Submit tasks from another terminal or program:

```sh
plugness task submit --text "Bug: shipping fee is charged three times" --done "Regression test added" --base-commit HEAD
plugness task delegate --blueprint bugfixer --task-type bugfix --goal "Fix the duplicate shipping fee" --done "Regression test added" --base-commit HEAD
```

`task submit` lets Intent Router pick the Blueprint, whereas `task delegate` names it directly. Both commands return immediately after queuing; inspect progress with `plugness ledger ls` and `plugness task collect`.

```ts
import { Plugness } from "plugness";

const plugness = await Plugness.open(".", {
  domain: "devassist",
  endpoint: process.env.PLUGNESS_ENDPOINT,   // address that serve prints when it starts
  tokenPath: process.env.PLUGNESS_TOKEN,     // <project>/.plugness/state/run/operator.token
});
try {
  await plugness.tasks.delegate({
    blueprint: "bugfixer",
    task_type: "bugfix",
    task: {goal: issue.title, inputs: [issue.url],
      done_criteria: ["regression test added", "all tests pass"], base_commit: issue.headSha},
  });
} finally { await plugness.close(); }
```

## 6.1 Intent Router

**Intent Router selects the responsible Blueprint based on request content.** It applies to `plugness task submit`; `task delegate` names the Blueprint directly and bypasses the Router.

```yaml
# .plugness/routes/devassist.yaml
apiVersion: plugness/v1alpha1
kind: Routes
metadata: {name: devassist-routes}
spec:
  intent:
    task_types: {bugfix: bugfixer, doc-answer: doc-answerer, dep-bump: dep-bumper}
    keywords:
      - {id: kw-bug,  any: [bug, error, repro, exception, stack trace], blueprint: bugfixer}
      - {id: kw-deps, any: [dependency, upgrade, CVE, bump], blueprint: dep-bumper}
    classify:
      enabled: true
      class: router
      choices: [bugfixer, doc-answerer, dep-bumper]
    on_no_match: human_review
```

Selection proceeds through three stages in priority order, stopping at the first match:

1. **`intent.task_types`**: Matches the request's `task_type` field directly to a Blueprint.
2. **`intent.keywords[]`**: Matches when any listed term in `any` appears in the request.
3. **`intent.classify`**: Falls back to model classification (disabled by default: `enabled: false`).

```mermaid
flowchart TD
  Sub["Request (task submit)"] --> S1{"Stage 1: task_type matches?"}
  S1 -->|"Match"| Ledger["Create Ledger task (queued)"]
  S1 -->|"No match"| S2{"Stage 2: keywords rule matches?"}
  S2 -->|"Match"| Ledger
  S2 -->|"No match"| S3{"Stage 3: classify enabled and succeeds?"}
  S3 -->|"Selected from choices"| Ledger
  S3 -->|"none or failure"| NM{"on_no_match policy"}
  NM -->|"human_review (default)"| Rev["Approval queue (approve --blueprint)"]
  Rev -->|"Approved"| Ledger
  Rev -->|"Denied (deny)"| Drop["Discard request"]
  NM -->|"reject"| Rej["Reject request"]
```

### Behavior

Model classification output is constrained to `choices` plus `none`; out-of-list values, malformed outputs, and errors are never accepted.

If no stage matches, `on_no_match` applies. Under the default `human_review`, the request enters the approval queue (not yet a Ledger task) until a human assigns a Blueprint or discards it; `reject` rejects unmatched requests immediately.

```sh
plugness approve --list                                 # list pending review requests
plugness approve apr-12 --blueprint bugfixer            # assign Blueprint and create task
plugness deny apr-12                                    # discard request
```

Both the selected Blueprint and the matching stage/rule are recorded.

**Live mutability:** Routing rules are `free`, P3 (next request). In-progress sessions are unaffected.

## 6.2 Work Dispatcher

**Work Dispatcher ignores request content and assigns queued tasks to available Agent slots.**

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

Dispatching is controlled by four fields under `spec.dispatch`:

- `max_concurrent` (default `4`): Maximum concurrently running tasks (`free`, P3 next claim).
- `lease` (default `10m`) and `heartbeat` (default `1m`): Claim lease duration and liveness interval (both `immutable`). `lease` must be at least 3× `heartbeat` (`PLG-6019`).
- `policies[]` (default `[]`): Per-Blueprint dispatch conditions using `blueprint` and `min_queue` (`immutable`).

### Behavior

Claiming is atomic so two dispatchers never claim the same task. Lease duration is fixed at claim time; when a lease expires, the task returns to `queued` and that attempt is marked `lost`.

Tasks blocked by budget or concurrency limits are not claimed (`PLG-9061`), and a project may define only one `Operations` resource (`PLG-6022`).

## 6.3 Agent Scaler

**Agent Scaler adjusts the number of running Agents to queue depth and replaces stalled sessions.**

Configure scaling and retries under `spec.scale` in `Operations`:

- Capacity and timing
  - `k` (default `1`): Queued tasks per Agent.
  - `max` (default `4`): Maximum Agent count.
  - `interval` (default `30s`): Queue evaluation interval.
  - `idle_timeout` (default `10m`): Inactivity threshold before treating a session as stalled.
- Retry policy (`retries`)
  - `max` (default `3`): Maximum retries.
  - `backoff_base` (default `5s`), `backoff_cap` (default `5m`), `jitter_permille` (default `100`): Backoff schedule.

### Behavior

Target Agent count is deterministic: `min(max, ceil(queue_length / k))`. Sessions emitting no events for `idle_timeout` are stopped and their tasks requeued; time waiting on delegated subtasks, human approval, or Connector calls within `timeout` is excluded.

Tasks stopped for no progress also return to the queue up to the retry limit. A Blueprint with a `handle` has one slot, so subsequent tasks for that Handle wait until the previous one is accepted (use distinct Handles such as `fixer`, `fixer-01`, `fixer-02` for parallel workers). Exhausting retries marks the task `failed`, and Budget Guard exhaustion pauses new claims.

**Live mutability:** All parameters are `free`, P3 (next evaluation cycle).

## 6.4 Agent Link

**Agent Link lets Agent A invoke Agent B directly like a tool.** Use it for lightweight queries (such as an FX lookup) rather than full delegation.

```yaml
# Settlement Agent (excerpt)
spec:
  links:
    allow: [{to: fx-rate}]
    max_depth: 2
```

```yaml
# FX Agent (excerpt) — no links: this Agent cannot call anyone
spec:
  handle: fx-rate@payments
```

Two fields configure Links: `links.allow[].to` (default `[]`) lists callable Blueprints or Handles, and `links.max_depth` (default `2`) caps call chain depth.

### Behavior

An Agent with `links.allow` receives `plugness_link`. The called Agent runs a separate session with its own boundaries and returns its Check-verified answer as the tool result (max 5 minutes, no separate acceptance step), with both inputs and outputs schema-validated.

Links are directional (A → B does not allow B → A). Cycles in configuration fail validation (`PLG-6006`), and runtime call chains deny repeated Handles. `max_depth` cannot exceed `Project.limits.link_depth`, and Link calls are enforced at P1 on both hosts.

Use Agent Link for quick, schema-verified queries and Dispatch Table delegation for independent tasks that need Ledger tracking, Output Check, and acceptance.

**Live mutability:** Allowlist and depth limit are `tighten-only`, P1.

## 6.5 Agent Hub

**Agent Hub mediates messages between Agents and across Domains according to policy and audit trails.** It delivers only along routes in the routing table and never uses a model.

```yaml
# .plugness/routes/cross-team.yaml
apiVersion: plugness/v1alpha1
kind: Routes
metadata: {name: cross-team}
spec:
  hub:
    max_payload_bytes: 16384
    queue_limit: 500
    routes:
      - {id: support-asks-settlement, from: support-bot@support, to: settlement@payments,
         types: [question], cross_domain: true}
      - {id: settlement-answers, from: settlement@payments, to: support-bot@support,
         types: [submit], cross_domain: true}
      - {id: operator-asks-settlement, from: operator@payments, to: settlement@payments,
         types: [question]}
```

Hub configuration consists of routes and queue limits:

- `hub.routes[]` (default `[]`): Defines `id`, source/destination Handles (`from`, `to`), allowed `types` (`assign`, `amend`, `question`, `progress`, etc.), and `cross_domain` (default `false`).
- `hub.max_payload_bytes` (default 64 KiB) and `hub.queue_limit` (default `1000`): Cap message size and queue depth.

### Behavior

Message fields are fixed: `from`, `to`, `task_id`, `type`, `payload`, `chain`. Unlisted routes and disallowed types are rejected with `no_route`, and unauthorized cross-Domain sends with `domain_mismatch`. Rejected and invalid messages move to a dead-letter queue for inspection, and a full queue rejects new sends with `PLG-9031`.

A `question` sent to an idle Handle starts a new session whose `submit` reply returns to the asker (which waits without consuming turns, timing out as `failed(input_timeout)` if unanswered). Delivered messages pass through Input Shield (`applies_to: agent_message`), and the default SQLite queue can be replaced via `Project.backends.queue`.

```sh
plugness --domain payments hub send --to settlement@payments --type question --payload '{"merchant":"M-2231","question":"Reason for settlement hold"}'
```

Human-sent messages originate from `operator@<domain>` and require a matching route such as `operator-asks-settlement` above. After editing the routing table, restart `plugness serve` or run `plugness apply`; until then sends use the previously active table. Agents send messages with `plugness_hub_send`.

**Live mutability:** Routing table is `free`, P3 (next message). Message schema is `immutable`.

## 6.6 Budget Guard

**Budget Guard enforces cost ceilings** at the session, task, Domain, and daily levels.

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
# Blueprint (excerpt)
spec:
  budget: devassist-budget
```

Budget specifications configure three areas:

- **Cost ceilings (`limits`)**: `session_usd`, `task_usd`, `day_usd` (UTC day), and `domain_usd` (cumulative, no monthly reset), all written as strings.
- **Pricing (`pricing`)**: `version` (recorded in Run Fingerprint) and per-model rates under `models.<model>` (`input_per_mtok`, `output_per_mtok`, `cache_read_per_mtok`, `cache_write_per_mtok`, `max_output_tokens`).
- **Exhaustion handling**: `on_exhausted` (default `waiting`, or `failed`) and `waiting_timeout` (default `1h`).

### Behavior

After each turn, cost is computed as `usage × pricing table` (recording failures halt execution with `PLG-9051`). Exceeding a ceiling never aborts an active turn mid-flight, but **blocks the next turn** and stops new claims; with `on_exhausted: waiting`, tasks pause in `waiting(budget_exhausted)` until an approved increase arrives.

Unpriced Class models fail validation (`PLG-6016`), delegated subtask budgets cannot exceed the delegator's remaining budget (`PLG-9052`), and `Project.limits.budget` enforces project-wide ceilings across all Blueprints.

**Live mutability:** Lowering a ceiling is `tighten-only` (P2); raising a ceiling requires `approval` (P2).

```sh
plugness live set "Budget/devassist-budget:spec.limits.day_usd" '"300"' --scope domain --id devassist
plugness approve apr-77     # applies the increase and resumes waiting tasks
```

## 6.7 Agent Watch

**Agent Watch aggregates operational metrics and fires alarms on anomalies.**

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

- **Alarm rules (`alarms[]`, default `[]`)**: Define `id`, `metric`, `op` (`gt`, `gte`, `lt`, `lte`), `threshold`, `window` (default `5m`), and optional `domain`/`blueprint` filters.
- **External export (`export.otlp`, disabled by default)**: Configure `endpoint`, `protocol` (`http_protobuf` or `grpc`), `interval`, and `headers`.

### Behavior

Metric names and units are fixed per Plugness version (`PLG-4007` for unknown metrics). Alarms evaluate every 60 seconds, so a `window` under 60s emits `PLG-6029`.

Alarms and exports use the configuration active when `plugness serve` started (restart `serve` after editing). Export failures buffer samples without affecting security decisions, and a project may define only one `Watch` resource (`PLG-6022`).

```sh
plugness watch --name plugness.queue.length --window 15m
```

**Live mutability:** Alarm thresholds are `free`, P3 (next evaluation). Metric catalog is `immutable`.

## 6.8 Backend

**Backends are swappable adapters Plugness uses for external infrastructure.** All defaults are local (files, SQLite); attach adapters as teams scale.

```yaml
# plugness.yaml (excerpt)
spec:
  include: [.plugness/extensions/postgres-ledger.yaml, .plugness/extensions/postgres-queue.yaml]
  backends:
    ledger: {extension: postgres-ledger, options: {dsn_secret: secret://ledger_pg}}
    queue:  {extension: postgres-queue,  options: {dsn_secret: secret://ledger_pg}}
```

| Backend | Default | Used By |
|---|---|---|
| `ledger` | SQLite | Task Ledger, Handle mappings |
| `queue` | SQLite | Agent Hub |
| `trail` | Local files | Action Trail (WORM storage, etc.) |
| `live` | Files | Live Config |
| `artifact` | Local directory | Artifact Store |
| `cache` | Local | Result Cache |
| `index` | Local keyword | Knowledge Index (`vector` / `hybrid` search) |
| `secret` | Env vars / files | Credential Broker |
| `scanner` | None | Output Shield external scanner |
| `classifier` | None | Input Shield classifier |
| `metrics` | Local | Agent Watch |
| `notifier` | stdout of `serve` | Approval and alarm notifications |

Build adapters as `type: backend` Extensions loaded via `include`, and run the contract test before attaching:

```sh
plugness backend test postgres-ledger --interface LedgerStore
plugness backend test vault-secrets --interface SecretStore
```

`--interface` names the contract to test and is required while the adapter is not yet listed in `backends`. The names are `LedgerStore`, `QueueStore`, `TrailStore`, `LiveStore`, `ArtifactStore`, `CacheStore`, `IndexStore`, `SecretStore`, `MetricsSink`, and `Notifier`.

The contract test verifies the adapter against an isolated store and pins its code hash; untested or modified adapters refuse to start.

Declare adapters with `mode: resident` and `protocol: 1` (one program may serve multiple interfaces; see `examples/file-backend` in the repository). Local SQLite remains active alongside `ledger`, `queue`, `trail`, or `live` adapters, replicating records in order and halting if the adapter rejects them.

**Live mutability:** `immutable`.

---

**Previous Chapter:** [Chapter 5. Delegating and Collecting Results](05-delegate-and-collect.md) | **Next Chapter:** [Chapter 7. Intervening Live](07-intervene-live.md) covers Live Config, change tiers, reflection points, Agent Control, and Human Attach.
