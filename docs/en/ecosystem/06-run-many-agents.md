# 6. Operating Multiple Agents

> Languages: **English** | [한국어](../../user/ecosystem/06-run-many-agents.md) | [简体中文](../../zh-CN/ecosystem/06-run-many-agents.md)

This chapter covers resident services handling continuous requests and environments where Agents across teams communicate with one another.

```text
Request ─→ Intent Router ─→ Ledger(queued) ─→ Work Dispatcher ─→ Agent Instance
           select Blueprint                   assign free slot        │
                                                   ↑                  │
                                             Agent Scaler       Budget Guard
                                             adjust slots &     cost ceilings
                                             replace stuck runs

Agent ←── Agent Link (direct call) ──→ Agent
Agent ←── Agent Hub (routed by table, incl. cross-Domain) ──→ Agent
                      Agent Watch: metrics and alarms
```

| Feature | Purpose | Config |
|---|---|---|
| [Intent Router](#61-intent-router) | Selects the responsible Blueprint from request content | `Routes.spec.intent` |
| [Work Dispatcher](#62-work-dispatcher) | Assigns queued tasks to available Agent slots | `Operations.spec.dispatch` |
| [Agent Scaler](#63-agent-scaler) | Scales running Agent count and replaces stalled sessions | `Operations.spec.scale` |
| [Agent Link](#64-agent-link) | Lets one Agent call another directly like a tool | `Blueprint.spec.links` |
| [Agent Hub](#65-agent-hub) | Mediates messages between Agents via a routing table | `Routes.spec.hub` |
| [Budget Guard](#66-budget-guard) | Enforces cost ceilings | `.plugness/budgets/` |
| [Agent Watch](#67-agent-watch) | Collects metrics and fires alarms on anomalies | `.plugness/watch/` |
| [Backend](#68-backend) | Swaps storage, queues, and other infrastructure | `Project.spec.backends` |

## 6.0 Starting the Resident Service

```powershell
plugness serve
plugness serve --host claude     # pin every session to one host
```

`serve` validates the configuration it will apply, then does the following until it is stopped.

- It assigns queued tasks and starts host sessions. The host is chosen for each task by the Blueprint's Class ([Chapter 1](01-getting-started.md#choosing-a-host)).
- It returns stalled sessions and interrupted tasks to the queue, delivers Hub messages, handles approval timeouts, and computes metrics and alarms.

A session whose assignment time (lease) passed while the computer was asleep also returns to the queue and starts again in the same way.

Submit tasks from another terminal or program.

```powershell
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

**Intent Router selects the responsible Blueprint based on request content.** Selection proceeds through three stages; once an earlier stage matches, later stages are skipped.

It is used for requests submitted with `plugness task submit`. `task delegate` names the Blueprint directly, so it does not go through the Router.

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

| Priority | Basis | Config |
|---|---|---|
| 1 | Request's `task_type` field | `intent.task_types` (task type → Blueprint) |
| 2 | Keyword rules | `intent.keywords[]` (matches if any listed term appears) |
| 3 | Model classification | `intent.classify` (`enabled: false` by default) |

### Behavior

- Model classification output is constrained to the Blueprint names in `choices` plus `none`. Out-of-list values, malformed outputs, and classification failures are never accepted as selections.
- If no stage matches, `on_no_match` applies:
  - `human_review` (default): Places the request in the human review queue. At this point it is **not yet a Ledger task**. It appears in the approval queue (`plugness approve --list`), and the task is created when a human assigns a Blueprint with `plugness approve apr-12 --blueprint bugfixer`. `plugness deny apr-12` discards the request.
  - `reject`: Rejects the request.
- Both the selected Blueprint and the basis (stage and rule) are recorded.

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

| Field | Default | Meaning | Live Mutability |
|---|---|---|---|
| `dispatch.max_concurrent` | 4 | Maximum concurrently running tasks | `free`, P3 (next claim) |
| `dispatch.lease` | `10m` | Duration of a single claim lease | `immutable` |
| `dispatch.heartbeat` | `1m` | Liveness heartbeat interval; `lease` must be at least 3× `heartbeat` (`PLG-6019`) | `immutable` |
| `dispatch.policies[]` | `[]` | Per-Blueprint dispatch conditions (`blueprint`, `min_queue`) | `immutable` |

### Behavior

- Claiming is an atomic update: two dispatchers never claim the same task simultaneously.
- Lease duration is fixed at claim time; changing config does not alter leases already held.
- When a lease expires, the task returns to `queued` and that attempt is recorded as `lost`.
- Tasks are not claimed if blocked by budget or concurrency limits (`PLG-9061`).
- A project may have only one `Operations` resource (`PLG-6022`).

## 6.3 Agent Scaler

**Agent Scaler adjusts the number of running Agents to queue depth and replaces stalled sessions.**

| Field | Default | Meaning |
|---|---|---|
| `scale.k` | 1 | Queued tasks per Agent |
| `scale.max` | 4 | Maximum Agent count |
| `scale.interval` | `30s` | Evaluation interval |
| `scale.idle_timeout` | `10m` | Session is treated as stalled if no events occur for this duration |
| `scale.retries.max` | 3 | Maximum retry count |
| `scale.retries.backoff_base` / `backoff_cap` / `jitter_permille` | `5s` / `5m` / 100 | Retry backoff parameters |

### Behavior

- Target Agent count = `min(max, ceil(queue_length / k))`—deterministic for a given queue length.
- If no event occurs for `idle_timeout` after the last event, the session is stopped and the task is returned to the queue. Time spent waiting for delegated subtasks, waiting for human approval, or in a Connector call within its own `timeout` is not counted.
- The task of a session stopped for no progress because it only repeated the same call also returns to the queue, up to the retry limit.
- A Blueprint with a `handle` has one slot. The next task for the same Handle waits until the previous one is accepted. Blueprints that differ only in Handle, such as `fixer`, `fixer-01`, and `fixer-02`, can stand in for each other.
- Once retries hit the limit, the task transitions to `failed`.
- When Budget Guard signals exhaustion, Scaler stops new claims.

**Live mutability:** All parameters are `free`, P3 (next evaluation cycle).

## 6.4 Agent Link

**Agent Link lets Agent A invoke Agent B directly like a tool.** Use it for lightweight queries—such as a settlement Agent asking an FX Agent for an exchange rate—rather than full delegation.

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

| Field | Default | Meaning |
|---|---|---|
| `links.allow[].to` | `[]` | Targets this Agent may invoke |
| `links.max_depth` | 2 | Maximum call chain depth |

### Behavior

- An Agent with `links.allow` receives the `plugness_link` tool. In `to`, write a Blueprint name or a Handle. The called Agent runs a separate session with its own tools and boundaries, and the answer that passed Check comes back as the tool result. There is no separate acceptance. The call waits at most 5 minutes.
- Links are directional: allowing A → B does not allow B → A.
- Cycles in configuration (A → B → … → A) are validation errors (`PLG-6006`).
- At runtime, the call chain travels with the message; if the same Handle reappears in the chain, the call is denied.
- Inputs and outputs are validated against schemas.
- `max_depth` cannot exceed `Project.limits.link_depth`.
- Because Link calls are evaluated outside the host process, they are enforced at P1 on Codex as well.

**Link vs. Delegation.**

| | Agent Link | Delegation (Dispatch Table) |
|---|---|---|
| Shape | Single tool call, immediate response | Task creation, Ledger tracking |
| Result verification | Schema | Output Check + acceptance |
| Best for | Short queries (FX lookup, policy check) | Work producing standalone artifacts |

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

| Field | Default | Meaning |
|---|---|---|
| `hub.routes[]` | `[]` | `id`, `from`, `to` (Handles), `types`, `cross_domain` |
| `routes[].types` | `assign`, `amend`, `question`, `progress`, etc. | Allowed message types |
| `routes[].cross_domain` | `false` | Whether the route may cross Domains |
| `hub.max_payload_bytes` | 64 KiB | Maximum message size |
| `hub.queue_limit` | 1000 | Maximum queue depth |

### Behavior

- Message fields are fixed: `from`, `to`, `task_id`, `type`, `payload`, `chain`.
- Unlisted routes, disallowed types, and cross-Domain messages with `cross_domain: false` are denied (`PLG-9009`).
- Messages failing schema validation go to a dead-letter queue so they can be inspected rather than silently dropped.
- When the queue is full, new messages are rejected (`PLG-9031`) so the sender knows.
- If the Handle that receives a `question` has no running session, a session is started with a new task. That Agent's answer goes back to the asker as `submit`, and the task ends automatically when it passes Check. The Agent waiting for the answer uses no turns and continues its work when the answer arrives. If the answer does not arrive in time, the task ends in `failed(input_timeout)`.
- Messages delivered to a receiving Agent pass through Input Shield (`applies_to: agent_message`).
- The default queue is SQLite; swap it via `Project.backends.queue`.

```powershell
plugness hub send --to settlement@payments --type question --payload '{"merchant":"M-2231","question":"Reason for settlement hold"}'
```

Messages sent by a human come from `operator@<domain>`. To use this command, the routing table must have a route with `from: operator@payments, to: settlement@payments`.

Agents send messages via the `plugness_hub_send` tool.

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

| Field | Default | Meaning |
|---|---|---|
| `limits.session_usd` / `task_usd` / `day_usd` / `domain_usd` | — | Session, task, UTC day, and cumulative Domain ceilings (no monthly reset). Amounts are written as strings |
| `pricing.version` | — | Pricing table version; recorded in Run Fingerprint |
| `pricing.models.<model>` | — | `input_per_mtok`, `output_per_mtok`, `cache_read_per_mtok`, `cache_write_per_mtok`, `max_output_tokens` |
| `on_exhausted` | `waiting` | On exhaustion: `waiting` (wait for budget) or `failed` |
| `waiting_timeout` | `1h` | Maximum time to wait for budget |

### Behavior

- After each turn, cumulative cost is computed as `usage × pricing table`. If usage recording fails, execution does not proceed (`PLG-9051`).
- Once a ceiling is exceeded, **the next turn does not start** (an in-progress turn is not cut off mid-flight). Scaler stops new claims.
- With `on_exhausted: waiting`, the task enters `waiting(budget_exhausted)` and resumes after an approved budget increase.
- If a Blueprint's Class model is missing from the pricing table, validation fails (`PLG-6016`).
- A delegated subtask's budget cannot exceed the delegator's remaining budget (`PLG-9052`).
- If `Project.limits.budget` is set, every Budget must stay within it and every Blueprint must declare `budget` ([3.7](03-boundaries.md#37-projectlimits-organizational-baseline)).

**Live mutability.**

| Change | Tier | Reflection |
|---|---|---|
| Lowering ceiling | `tighten-only` | P2 |
| Raising ceiling | `approval` | P2. The command creates an approval request, and the change applies as soon as it is approved |

```powershell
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

| Field | Default | Meaning |
|---|---|---|
| `alarms[]` | `[]` | `id`, `metric`, `op` (`gt` · `gte` · `lt` · `lte`), `threshold`, `window` (`5m`), optional `domain` · `blueprint` |
| `export.otlp` | Disabled | OpenTelemetry export (`endpoint`, `protocol`: `http_protobuf` · `grpc`, `interval`, `headers`) |

### Behavior

- Metric names and units are fixed per Plugness version. An unlisted metric name is a validation error (`PLG-4007`).
- Alarms are fixed threshold rules. Because evaluation runs every 60 seconds, a `window` shorter than 60s emits a warning (`PLG-6029`).
- Alarms and exports run from the configuration that `plugness serve` activated when it started. If you change the configuration, restart `serve`.
- Watch failures (such as export failures) never affect security decisions; failed exports buffer samples.
- A project may have only one `Watch` resource (`PLG-6022`).

```powershell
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

- Build adapters as `type: backend` Extensions and load them via `include` ([4.6](04-connect-outside.md#46-extension)).
- Run the contract test before attaching an adapter:

```powershell
plugness backend test postgres-ledger
plugness backend test vault-secrets
```

The name is the Extension name. This test verifies the adapter contract against an isolated temporary store and remembers its code hash. An adapter that has not passed the test, or whose code changed after it passed, is not used, and the session ends with the reason before it starts.

- Declare an adapter with `mode: resident` and `protocol: 1`. One program may serve several interfaces.
- A working example is in `examples/file-backend` in the repository. It is one program that implements every interface with files.
- The local SQLite stays in use even when you attach a `ledger`, `queue`, `trail`, or `live` adapter. Local records are copied to the adapter in order, and if the adapter refuses them, the work does not proceed.

**Live mutability:** `immutable`.
