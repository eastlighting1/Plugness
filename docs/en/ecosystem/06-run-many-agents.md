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

In a resident deployment, eight components divide the operational responsibilities. First, [Intent Router](#61-intent-router) (`Routes.spec.intent`) inspects incoming requests to select the responsible Blueprint, and [Work Dispatcher](#62-work-dispatcher) (`Operations.spec.dispatch`) assigns queued tasks to available Agent slots. [Agent Scaler](#63-agent-scaler) (`Operations.spec.scale`) scales the number of running Agents to match queue depth and replaces stalled sessions.

Inter-Agent collaboration runs through two channels: [Agent Link](#64-agent-link) (`Blueprint.spec.links`) lets one Agent call another directly like a tool, while [Agent Hub](#65-agent-hub) (`Routes.spec.hub`) mediates messages between Agents via a routing table. Overall reliability and growth are backed by [Budget Guard](#66-budget-guard) (`.plugness/budgets/`) to enforce cost ceilings, [Agent Watch](#67-agent-watch) (`.plugness/watch/`) to collect metrics and fire alarms on anomalies, and [Backend](#68-backend) (`Project.spec.backends`) to swap storage, queues, and other infrastructure.

## 6.0 Starting the Resident Service

```sh
plugness serve
plugness serve --host claude     # pin every session to one host
```

`serve` validates the configuration it will apply, then assigns queued tasks and starts host sessions until it is stopped. The host is chosen for each task by the Blueprint's Class ([Chapter 1](01-getting-started.md#choosing-a-host)). In parallel, `serve` returns stalled sessions and interrupted tasks to the queue, delivers Hub messages, handles approval timeouts, and computes metrics and alarms. A session whose assignment time (lease) passed while the computer was asleep also returns to the queue and starts again in the same way.

Submit tasks from another terminal or program.

```sh
plugness task submit --text "Bug: shipping fee is charged three times" --done "Regression test added" --base-commit HEAD
plugness task delegate --blueprint bugfixer --task-type bugfix --goal "Fix the duplicate shipping fee" --done "Regression test added" --base-commit HEAD
```

With `task submit`, the [Intent Router](#61-intent-router) chooses who handles the task. With `task delegate`, you choose directly. Both commands queue the task and end right away. See the result with `plugness ledger ls` and `plugness task collect`.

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

**Intent Router selects the responsible Blueprint based on request content.** It is used for requests submitted with `plugness task submit`; `task delegate` names the Blueprint directly, so it bypasses the Router.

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

Selection proceeds through three stages in priority order, and once an earlier stage matches, later stages are skipped. First, the Router checks the request's `task_type` field against `intent.task_types` (mapping task type to Blueprint). If that does not match, it evaluates the keyword rules in `intent.keywords[]`, selecting a Blueprint when any listed term in `any` appears. Finally, if enabled (`enabled: false` by default), it falls back to model classification via `intent.classify`.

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

Model classification output is constrained to the Blueprint names in `choices` plus `none`. Out-of-list values, malformed outputs, and classification failures are never accepted as selections.

If no stage matches, `on_no_match` applies. Under the default `human_review`, the request is placed in the human review queue; at this point it is **not yet a Ledger task**. It appears in the approval queue (`plugness approve --list`), and the task is created when a human assigns a Blueprint with `plugness approve apr-12 --blueprint bugfixer`, whereas `plugness deny apr-12` discards the request. Setting `on_no_match` to `reject` rejects unmatched requests immediately. Both the selected Blueprint and the basis (stage and rule) are recorded.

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

Dispatching is governed by four fields under `spec.dispatch`. `dispatch.max_concurrent` sets the maximum number of concurrently running tasks (default `4`) and is `free`, P3 (next claim) for live mutability. The remaining three fields are `immutable`: `dispatch.lease` sets the duration of a single claim lease (default `10m`), `dispatch.heartbeat` sets the liveness heartbeat interval (default `1m`) with `lease` required to be at least 3× `heartbeat` (`PLG-6019`), and `dispatch.policies[]` (default `[]`) defines per-Blueprint dispatch conditions using `blueprint` and `min_queue`.

### Behavior

Claiming is an atomic update, so two dispatchers never claim the same task simultaneously. Lease duration is fixed at claim time, meaning config changes do not alter leases already held. When a lease expires, the task returns to `queued` and that attempt is recorded as `lost`. Tasks are not claimed if blocked by budget or concurrency limits (`PLG-9061`), and a project may have only one `Operations` resource (`PLG-6022`).

## 6.3 Agent Scaler

**Agent Scaler adjusts the number of running Agents to queue depth and replaces stalled sessions.**

Scaling and retry behavior are configured under `spec.scale` in `Operations`. `scale.k` (default `1`) sets the number of queued tasks per Agent, `scale.max` (default `4`) caps the maximum Agent count, and `scale.interval` (default `30s`) sets how often Scaler evaluates queue depth. If a session emits no events for `scale.idle_timeout` (default `10m`), it is treated as stalled. Retries are bounded by `scale.retries.max` (default `3`), with backoff governed by `scale.retries.backoff_base` (default `5s`), `backoff_cap` (default `5m`), and `jitter_permille` (default `100`).

### Behavior

Target Agent count is computed as `min(max, ceil(queue_length / k))`, which is deterministic for a given queue length. If no event occurs for `idle_timeout` after the last event, the session is stopped and the task returns to the queue; time spent waiting for delegated subtasks, waiting for human approval, or in a Connector call within its own `timeout` is not counted. Tasks from sessions stopped for no progress because they only repeated the same call also return to the queue, up to the retry limit.

A Blueprint with a `handle` has one slot, so the next task for the same Handle waits until the previous one is accepted. Blueprints that differ only in Handle, such as `fixer`, `fixer-01`, and `fixer-02`, can stand in for each other. Once retries hit the limit, the task transitions to `failed`, and when Budget Guard signals exhaustion, Scaler stops new claims.

**Live mutability:** All parameters are `free`, P3 (next evaluation cycle).

## 6.4 Agent Link

**Agent Link lets Agent A invoke Agent B directly like a tool.** Use it for lightweight queries, such as a settlement Agent asking an FX Agent for an exchange rate, rather than full delegation.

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

Configuration takes two fields: `links.allow[].to` (default `[]`) lists the Blueprint names or Handles this Agent may invoke, and `links.max_depth` (default `2`) caps the maximum call chain depth.

### Behavior

An Agent with `links.allow` receives the `plugness_link` tool. The called Agent runs a separate session with its own tools and boundaries, and the answer that passed Check comes back as the tool result with no separate acceptance step, waiting at most 5 minutes. Inputs and outputs are validated against schemas.

Links are directional: allowing A → B does not allow B → A. Cycles in configuration (A → B → … → A) are validation errors (`PLG-6006`), and at runtime the call chain travels with the message so that if the same Handle reappears in the chain, the call is denied. `max_depth` cannot exceed `Project.limits.link_depth`. Because Link calls are evaluated outside the host process, they are enforced at P1 on Codex as well.

Agent Link and Delegation (Dispatch Table) serve different shapes of work. Agent Link is a single tool call with an immediate response verified by schema, making it suited to short queries like FX lookups or policy checks. Delegation creates a tracked Ledger task verified through Output Check and acceptance, making it suited to work that produces standalone artifacts.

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
```

Routing rules live in `hub.routes[]` (default `[]`), where each route defines `id`, source and destination Handles (`from` and `to`), allowed message types (`types`, such as `assign`, `amend`, `question`, `progress`), and whether the route may cross Domains (`cross_domain`, default `false`). At the Hub level, `hub.max_payload_bytes` caps individual message size (default 64 KiB) and `hub.queue_limit` caps maximum queue depth (default 1000).

### Behavior

Message fields are fixed: `from`, `to`, `task_id`, `type`, `payload`, `chain`. Unlisted routes, disallowed types, and cross-Domain messages with `cross_domain: false` are denied (`PLG-9009`). Messages failing schema validation go to a dead-letter queue so they can be inspected rather than silently dropped, and when the queue is full, new messages are rejected (`PLG-9031`) so the sender knows immediately.

If the Handle that receives a `question` has no running session, a session is started with a new task. That Agent's answer goes back to the asker as `submit`, and the task ends automatically when it passes Check. The Agent waiting for the answer uses no turns and continues its work when the answer arrives; if the answer does not arrive in time, the task ends in `failed(input_timeout)`. Messages delivered to a receiving Agent pass through Input Shield (`applies_to: agent_message`). The default queue is SQLite and can be swapped via `Project.backends.queue`.

```sh
plugness hub send --to settlement@payments --type question --payload '{"merchant":"M-2231","question":"Reason for settlement hold"}'
```

Messages sent by a human come from `operator@<domain>`. To use this command, the routing table must have a route with `from: operator@payments, to: settlement@payments`. Agents send messages via the `plugness_hub_send` tool.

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

Cost ceilings are specified under `limits` as `session_usd`, `task_usd`, `day_usd` (UTC day), and `domain_usd` (cumulative Domain ceiling with no monthly reset), all written as strings. Pricing is defined by `pricing.version` (recorded in the Run Fingerprint) and per-model rates under `pricing.models.<model>` (`input_per_mtok`, `output_per_mtok`, `cache_read_per_mtok`, `cache_write_per_mtok`, `max_output_tokens`). Exhaustion handling is controlled by `on_exhausted` (default `waiting`, or `failed`) and `waiting_timeout` (default `1h`) for the maximum budget wait duration.

### Behavior

After each turn, cumulative cost is computed as `usage × pricing table`, and if usage recording fails, execution does not proceed (`PLG-9051`). Once a ceiling is exceeded, an in-progress turn is not cut off mid-flight, but **the next turn does not start**, and Scaler stops new claims. With `on_exhausted: waiting`, the task enters `waiting(budget_exhausted)` and resumes after an approved budget increase.

If a Blueprint's Class model is missing from the pricing table, validation fails (`PLG-6016`). A delegated subtask's budget cannot exceed the delegator's remaining budget (`PLG-9052`), and if `Project.limits.budget` is set, every Budget must stay within it and every Blueprint must declare `budget` ([3.7](03-boundaries.md#37-projectlimits-organizational-baseline)).

**Live mutability:** Lowering a ceiling is `tighten-only` and reflects at P2. Raising a ceiling requires `approval` and also reflects at P2: the command creates an approval request, and as soon as it is approved, the change applies and waiting tasks continue.

```sh
plugness live set "Budget/devassist-budget:spec.limits.day_usd" '"300"' --scope domain --id devassist
plugness approve apr-77     # when approved, the value applies and waiting tasks continue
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

Alarm rules are defined in `alarms[]` (default `[]`) using `id`, `metric`, comparison operator `op` (`gt`, `gte`, `lt`, `lte`), `threshold`, aggregation `window` (default `5m`), and optional `domain` and `blueprint` filters. External telemetry export is disabled by default and configured under `export.otlp` with `endpoint`, `protocol` (`http_protobuf` or `grpc`), `interval`, and `headers`.

### Behavior

Metric names and units are fixed per Plugness version, so an unlisted metric name is a validation error (`PLG-4007`). Alarms are fixed threshold rules evaluated every 60 seconds, so a `window` shorter than 60s emits a warning (`PLG-6029`). Alarms and exports run from the configuration that `plugness serve` activated when it started; restart `serve` after changing the configuration. Watch failures (such as export failures) never affect security decisions, and failed exports buffer samples. A project may have only one `Watch` resource (`PLG-6022`).

```sh
plugness watch --name plugness.queue.length --window 15m
```

**Live mutability:** Alarm thresholds are `free`, P3 (next evaluation). Metric catalog is `immutable`.

## 6.8 Backend

**Backends are swappable adapters Plugness uses for external infrastructure.** All default implementations are local (files, SQLite); as teams grow, projects attach adapters.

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
| `trail` | Local files | Action Trail (swap for WORM storage, etc.) |
| `live` | Files | Live Config |
| `artifact` | Local directory | Artifact Store |
| `cache` | Local | Result Cache |
| `index` | Local keyword | Knowledge Index (required for `vector` / `hybrid` search) |
| `secret` | Env vars / files | Credential Broker |
| `scanner` | None | Output Shield external scanner |
| `classifier` | None | Input Shield classifier |
| `metrics` | Local | Agent Watch |
| `notifier` | stdout of `serve` | Approval and alarm notifications |

Build adapters as `type: backend` Extensions and load them via `include` ([4.6](04-connect-outside.md#46-extension)). Run the contract test before attaching an adapter:

```sh
plugness backend test postgres-ledger
plugness backend test vault-secrets
```

The name is the Extension name. This test verifies the adapter contract against an isolated temporary store and remembers its code hash. An adapter that has not passed the test, or whose code changed after it passed, is not used, and the session ends with the reason before it starts.

Declare an adapter with `mode: resident` and `protocol: 1`; one program may serve several interfaces. A working example is in `examples/file-backend` in the repository, implementing every interface with files in one program. Note that local SQLite stays in use even when you attach a `ledger`, `queue`, `trail`, or `live` adapter: local records are copied to the adapter in order, and if the adapter refuses them, the work does not proceed.

**Live mutability:** `immutable`.
