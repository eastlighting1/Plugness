# 7. Intervening Live

> Languages: **English** | [한국어](../../user/ecosystem/07-intervene-live.md) | [简体中文](../../zh-CN/ecosystem/07-intervene-live.md)

This chapter covers changing direction, permissions, and capabilities without stopping or restarting an active run.

Live intervention rests on five mechanisms. [Live Config](#71-live-config) acts as the overlay store for settings that may change at runtime, while [Change Tiers](#72-change-tiers) define the allowed direction of change for each field and [Reflection Points](#73-reflection-points) determine when a change takes effect. Direct operator actions on a running session go through [Agent Control](#74-agent-control) (stop, pause, resume, steer, and change class), and workflows requiring human review or approval go through [Human Attach](#75-human-attach).

## 7.1 Live Config

**Live Config is a change store holding only items allowed to change during execution.** The session's starting configuration (snapshot) stays untouched, and permitted changes are layered on top.

### Commands

```sh
plugness live get --scope domain --id shop
plugness live set "Egress/research-net:spec.allow" '["dart.fss.or.kr"]' --scope domain --id strategy
plugness live set "Check/code-check:spec.retries" 0 --scope session --id s-impl-0412
plugness live history --scope domain --id shop
```

Keys use the format `<Kind>/<name>:spec.<key path>`, such as `Egress/research-net:spec.allow`, `Policy/migrator-policy:spec.rules`, or `Budget/devassist-budget:spec.limits.day_usd`; the reserved keys for Agent Control are `control.stop`, `control.pause`, `control.steer`, and `control.class`. Values are JSON, so strings must include quotes such as `'"300"'`. Scope is either `--scope domain --id <domain>` or `--scope session --id <session>`, and when both exist for the same key, the session value takes precedence. Expanding an `approval`-tier item creates an approval request and prints its request ID; once approved via `plugness approve <request ID>`, the value is applied automatically without re-running the command.

In the library, use `plugness.live.set({...})` and `plugness.live.get({...})`.

### Storage and History

Live Config persists its state across three locations: Domain-scoped values live in `.plugness/live/domain/<domain>.yaml`, session-scoped values live in `.plugness/live/session/<session>.yaml`, and an append-only history of all changes is recorded in `.plugness/live/history.jsonl`. Exclude `.plugness/live/` from git.

Every accepted change increments **revision** by 1 using a single project-wide counter whose numbers are never reused. History records the revision, timestamp, scope, actor, before/after values per key, and approval ID, and the same change is also logged in Action Trail as `config_change`. Writes are atomic (temp file → rename under an inter-process lock); failing to acquire the lock within 2 seconds produces `PLG-9047`, and a swap failure produces `PLG-9048`.

### How Decisions Read Live Config

Plugness does not use file watchers; **it reads Live Config directly on every decision.** A single decision uses exactly one revision and records that revision in the audit trail, so the same revision and same input always yield the same decision. If a Live file is corrupted (hash mismatch or parse failure), all decisions in that scope are denied (`PLG-9004`); if the history log is intact, the state file is rebuilt from history on the next startup.

### Rejected Changes

Invalid change requests are rejected without consuming a revision number. Attempting to change an `immutable` field or one without a defined tier fails with `PLG-9044`, and attempting to loosen beyond the start value (`relaxation_beyond_start`) fails with `PLG-9045`. Providing an `--approval` ID that does not exist, was already used, or belongs to a different change fails with `PLG-9046`, while targeting a session that has already ended fails with `PLG-9050`.

## 7.2 Change Tiers

Every configuration item belongs to one of four tiers, fixed in the schema ([Appendix A](09-appendix.md#a-complete-live-mutability-table)).

**`immutable`** fields cannot change during a session and only take effect in a new session; these include Blueprint tools, Fence, instructions, Brief, Domain, Workcell, Connector schemas, and Knowledge. **`tighten-only`** fields allow immediate tightening and reverting back toward the start value, while forbidding loosening beyond the start value; representative items include Policy rules, Egress allowlists, Shield rules, `web: on → off`, Dispatch Table, Links, `max_turns`, and Check retries. **`approval`** fields require a Human Attach approval record for expansions, covering Class model and effort as well as Budget ceilings. Finally, **`free`** fields are unrelated to security boundaries and may change in either direction, covering routing tables, alarm thresholds, cache TTL, dispatch/scaling parameters, approval timeouts, and secret values (key rotation).

### Computing `tighten-only` Values

Plugness combines the start value with the Live value so that whatever is written to Live, the effective value can never become looser than the start value. Allowlist sets evaluate to `start ∩ live`, whereas deny pattern lists evaluate to `start ∪ live`. Upper bounds (such as size or count) take `min(start, live)`, and lower bounds (such as thresholds) take `max(start, live)`. Decision rules evaluate both the start policy and the Live policy and take the stricter verdict (`deny > ask > allow`).

For example, if the start policy sets staging migrations to `ask`, Live can tighten it to `deny` and later revert it back to `ask`, but can never relax it to `allow`. Reversions are also logged in history with the actor.

## 7.3 Reflection Points

| Point | Meaning | Representative Items |
|---|---|---|
| **P1** Next decision | Applies on the next tool decision, proxy request, or check, even within an in-progress turn | Policy tightening, Egress tightening, Shield, Dispatch Table, Links, `control.stop`, approval timeout, secret values |
| **P2** Next turn | Applies after the current turn finishes, before the next input is sent | Steering, pause, Class change, `max_turns`, Budget ceilings |
| **P3** Next cycle | Applies on the next tick of out-of-session layers (Dispatcher, Scaler, Hub, Watch) | Routing tables, dispatch/scaling params, alarm thresholds, cache TTL |
| **P4** Next session | Applies starting from a new session | All `immutable` items, changes looser than the start value |

### Host Differences

The reflection points are identical on Claude Code and Codex; only the delivery mechanism differs. At P1, Claude Code uses hooks that read Live Config on every tool call, whereas on Codex, Plugness provides the file, shell, web, and Connector tools itself and reads Live Config on every call. At P2, Claude Code switches the model and effort before the next input while keeping the session alive, whereas Codex passes the new model and effort when starting the next turn. On both hosts, Steering is prepended to the next input as a `<plugness-directive rev="r">` block.

**Design tip.** Expose operations where live control matters (DB migrations, deployments) through a Command Connector instead of a shell. The commands that run and the shape of their arguments are fixed in configuration, so policy rules become simpler and fewer cases are missed.

### Turn Loop

On every turn, Plugness reads Live Config to apply P2 updates, enforces P1 on each decision inside the turn, updates Budget Guard afterward, and runs Output Check upon completion.

```mermaid
flowchart TD
  R["Read Live Config (revision r)"] --> C{"r > last applied revision?"}
  C -->|"Yes"| D["Compute P2 diffs and validate against tier rules"]
  D --> A["Apply diffs to host and record config_applied(r) in Action Trail"]
  C -->|"No"| I["Assemble next input (user input + active Steering)"]
  A --> I
  I --> T["Run turn (each decision reads Live Config: P1)"]
  T --> B["Update Budget Guard with turn usage"]
  B --> O{"Completion reported?"}
  O -->|"Yes"| OC["Run Output Check"]
  O -->|"No"| R
```

## 7.4 Agent Control

**Agent Control is a fixed set of five commands for intervening in a running Agent.** It is the primary entry point for Live Config updates.

| Command | Effect | Reflection | Example |
|---|---|---|---|
| `stop` | Denies all subsequent tool decisions and ends the session | P1 | `plugness control stop s-mig-07` |
| `pause` | Does not start the next turn; task enters `waiting(paused)` | P2 | `plugness control pause s-mig-07` |
| `resume` | Clears pause | P2 | `plugness control resume s-mig-07` |
| `steer` | Prepends a directive to the next input and includes it in the post-compaction reinjection block | P2 | `plugness control steer s-lead "Keep monetary columns as Decimal"` |
| `change-class` | Changes Class; upgrades require approval | P2 | `plugness control change-class s-mig-11 worker-strong` |

### Steering

Steering **does not modify the Brief**; it is attached as a separate block, so changing the goal itself requires starting a new session. If the Agent finishes before it has read a directive, it gets one more turn to read it before delivering the result, unless `max_turns` is already exhausted. Each directive is capped at 4096 bytes with at most 8 active directives per session; exceeding either limit is rejected (`PLG-9068`).

To clear a directive, pass its ID to `resume`, which removes it from the next input and the next reinjection block; unknown IDs fail with `PLG-9040`.

```sh
plugness control resume s-lead --clear-steer steer-3
```

A directive given to a Main Agent can be reflected in Briefs it creates afterward. To apply it to an already running Sub-agent, send it to that Sub-agent's session as well.

### Processing Order

Commands are processed in four strict steps: verify the issuer (a disallowed issuer fails with `PLG-9039`), record `control` in Action Trail, write `config_change` to session-scoped Live Config, and apply the change to the session. If any step fails, nothing is applied.

### Configuration

```yaml
# plugness.yaml (excerpt)
spec:
  control:
    allow: [stop, pause, resume, steer, change-class]
    issuers: [operator, main_agent]
    stop_grace: 30s
```

`allow` specifies the permitted commands and defaults to all five commands. `issuers` controls who may issue commands (default `[operator]`); adding `main_agent` lets a Main Agent control its own Sub-agents via the `plugness_control` tool. `stop_grace` (default `10s`) sets the grace period after `stop` before forcefully terminating the host process. Commands outside the five fail with `PLG-9038`, and commands invalid for the current state (such as pausing an already stopped session) fail with `PLG-9040`.

### Library

```ts
const session = plugness.session("s-mig-07");
await session.control.steer("Keep monetary columns as Decimal");
await session.control.changeClass("worker-strong");
await session.control.pause();
```

## 7.5 Human Attach

**Human Attach is the path for humans to inspect, approve, and take over running work.**

Approval requests arise from six sources: when a Policy decision returns `ask` ([3.3](03-boundaries.md#33-action-policy)), when Input Shield triggers `on_flag: ask` ([3.4](03-boundaries.md#34-input-shield)), when upgrading a Class via `change-class` ([7.4](#74-agent-control)), when raising a Budget ceiling ([6.6](06-run-many-agents.md#66-budget-guard)), when Intent Router cannot match a Blueprint ([6.1](06-run-many-agents.md#61-intent-router)), and when reconciling a Connector write whose outcome is uncertain ([4.3](04-connect-outside.md#43-private-connector)).

```mermaid
sequenceDiagram
  participant Agent
  participant Plugness
  participant Human as Operator
  Agent->>Plugness: Call requiring approval
  Plugness->>Plugness: Transition task to waiting(approval)
  Plugness->>Human: Send notification (stdout, file, webhook)
  alt Approved before timeout
    Human->>Plugness: plugness approve (with reason)
    Plugness->>Agent: Execute paused call as-is
  else Denied or timed out (PLG-9014)
    Human-->>Plugness: plugness deny (or timeout expires)
    Plugness->>Agent: Return denial reason as tool result
  end
```

### Handling Approvals

```sh
plugness approve --list
plugness approve apr-15 --reason "Verified misdelivery photo, refund 39,000 KRW"
plugness deny apr-16
```

```text
apr-15  support@cs  orders.issue_refund {amount: 39000, order_id: ORD-20261203}  rule refund-policy/refund-needs-human  expires in 9m
```

While waiting for approval, the Agent pauses on that call and the task enters `waiting(approval)`. Approving runs the paused call as it is, whereas denying delivers the reason as the tool result; both hosts behave identically. Arguments shown in the list have secret values masked, and under `retention.payload: hash_only` they are omitted altogether.

With `notify: webhook`, JSON is POSTed to `notify_target` each time a request is created, while `stdout` prints to the terminal running `run` or `serve`. **Timeouts deny** (`PLG-9014`), so an unanswered request never turns into an approval. Approvals, denials, and reasons are recorded in Action Trail. Actors without approval permission cannot decide (`PLG-9043`), operator operations require an operator token (`PLG-9049`), and Agents are never given approval tools. Unknown requests fail with `PLG-9041`, and already-decided requests fail with `PLG-9042`.

### Configuration

```yaml
# plugness.yaml (excerpt)
spec:
  approvals:
    timeout: 10m
    grant_ttl: 10m
    notify: webhook
    notify_target: https://chat.internal.example/hooks/cs-approvals
```

`timeout` (default `15m`) sets the approval deadline and is `free`, P1 (next request). `grant_ttl` (default `10m`, `free`, P1) defines the lifetime of a one-time approval for hosts that must retry an approved call; on the two hosts supported today, the call waits directly for approval, so this setting has no behavioral effect. Both `notify` (default `stdout`, with `file` and `webhook` options) and `notify_target` (file path or webhook URL) are `immutable`.

### Handling Approvals in the Library

```ts
const session = await plugness.run({
  blueprint: "support-agent",
  brief_file: "tasks/ticket-8812.yaml",
  host: "claude",
  onApproval: async (request) => {
    // request: requestId, tool, command, summary, expires
    if (await askHumanInChat(request.summary)) await request.allow();
    else await request.deny("Rejected by support agent");
  },
});
```
