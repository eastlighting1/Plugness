# 7. Intervening Live

> Languages: **English** | [한국어](../../user/ecosystem/07-intervene-live.md) | [简体中文](../../zh-CN/ecosystem/07-intervene-live.md)

This chapter covers changing direction, permissions, and capabilities without stopping or restarting an active run.

| Feature | Purpose |
|---|---|
| [Live Config](#71-live-config) | Overlay store for settings that may change at runtime |
| [Change Tiers](#72-change-tiers) | Allowed direction of change for each field |
| [Reflection Points](#73-reflection-points) | When a change takes effect |
| [Agent Control](#74-agent-control) | Stop, pause, resume, steer, and change class |
| [Human Attach](#75-human-attach) | Human review and approval |

## 7.1 Live Config

**Live Config is a change store holding only items allowed to change during execution.** The session's starting configuration (snapshot) stays untouched, and permitted changes are layered on top.

### Commands

```powershell
plugness live get --scope domain --id shop
plugness live set "Egress/research-net:spec.allow" '["dart.fss.or.kr"]' --scope domain --id strategy
plugness live set "Check/code-check:spec.retries" 0 --scope session --id s-impl-0412
plugness live history --scope domain --id shop
```

- **Keys** use the format `<Kind>/<name>:spec.<key path>`—for example, `Egress/research-net:spec.allow`, `Policy/migrator-policy:spec.rules`, or `Budget/devassist-budget:spec.limits.day_usd`. Reserved keys for Agent Control are `control.stop`, `control.pause`, `control.steer`, and `control.class`.
- **Values** are JSON. Strings must include quotes, e.g., `'"300"'`.
- **Scope** is `--scope domain --id <domain>` or `--scope session --id <session>`. When both exist for the same key, the session value takes precedence.
- Expanding an `approval`-tier item creates an approval request and prints the request ID. When it is approved with `plugness approve <request ID>`, the value is applied. You do not need to run the command again.

In the library, use `plugness.live.set({...})` and `plugness.live.get({...})`.

### Storage and History

| Location | Contents |
|---|---|
| `.plugness/live/domain/<domain>.yaml` | Domain-scoped values |
| `.plugness/live/session/<session>.yaml` | Session-scoped values |
| `.plugness/live/history.jsonl` | Append-only history of all changes |

- Every accepted change increments **revision** by 1. There is one counter project-wide, and revisions are never reused.
- History records revision, timestamp, scope, actor, before/after values per key, and approval ID. The same change is also logged in Action Trail as `config_change`.
- Writes are atomic (temp file → rename, inter-process lock). Failing to acquire the lock within 2 seconds produces `PLG-9047`; swap failure produces `PLG-9048`.
- Exclude `.plugness/live/` from git.

### How Decisions Read Live Config

- Plugness does not use file watchers; **it reads Live Config directly on every decision.**
- A single decision uses exactly one revision and records that revision in the audit trail. The same revision and same input always yield the same decision.
- If a Live file is corrupted (hash mismatch or parse failure), all decisions in that scope are denied (`PLG-9004`). If the history log is intact, it is rebuilt from history on the next startup.

### Rejected Changes

| Code | Situation |
|---|---|
| `PLG-9044` | Attempting to change an `immutable` field or one without a defined tier |
| `PLG-9045` | Attempting to loosen beyond the start value (`relaxation_beyond_start`) |
| `PLG-9046` | The approval ID given with `--approval` does not exist, was already used, or belongs to a different change |
| `PLG-9050` | Targeting a session that has already ended |

Rejected changes do not consume a revision number.

## 7.2 Change Tiers

Every configuration item belongs to one of four tiers, fixed in the schema ([Appendix A](09-appendix.md#a-complete-live-mutability-table)).

| Tier | Meaning | Representative Items |
|---|---|---|
| **`immutable`** | Cannot change during a session; takes effect in a new session | Blueprint tools, Fence, instructions, Brief, Domain, Workcell, Connector schemas, Knowledge |
| **`tighten-only`** | Tightening is immediate; reverting toward the start value is allowed; loosening beyond the start value is forbidden | Policy rules, Egress allowlists, Shield rules, `web: on → off`, Dispatch Table, Links, `max_turns`, Check retries |
| **`approval`** | Expanding requires an approval record from Human Attach | Class model and effort, Budget ceilings |
| **`free`** | Bidirectional; values unrelated to security boundaries | Routing tables, alarm thresholds, cache TTL, dispatch/scaling params, approval timeouts, secret values (key rotation) |

### Computing `tighten-only` Values

Plugness combines the start value with the Live value so that whatever is written to Live, the effective value can never become looser than the start value.

| Value Kind | Effective Value |
|---|---|
| Sets (allowlists) | `start ∩ live` |
| Deny pattern lists | `start ∪ live` |
| Upper bounds (size, count) | `min(start, live)` |
| Lower bounds (thresholds) | `max(start, live)` |
| Decision rules | Evaluate both start policy and Live policy; take the stricter (`deny > ask > allow`) |

For example, if the start policy sets staging migrations to `ask`, Live can tighten it to `deny` and later revert it back to `ask`, but can never relax it to `allow`. Reversions are also logged in history with the actor.

## 7.3 Reflection Points

| Point | Meaning | Representative Items |
|---|---|---|
| **P1** Next decision | Applies on the next tool decision, proxy request, or check—even within an in-progress turn | Policy tightening, Egress tightening, Shield, Dispatch Table, Links, `control.stop`, approval timeout, secret values |
| **P2** Next turn | Applies after the current turn finishes, before the next input is sent | Steering, pause, Class change, `max_turns`, Budget ceilings |
| **P3** Next cycle | Applies on the next tick of out-of-session layers (Dispatcher, Scaler, Hub, Watch) | Routing tables, dispatch/scaling params, alarm thresholds, cache TTL |
| **P4** Next session | Applies starting from a new session | All `immutable` items, changes looser than the start value |

### Host Differences

The reflection points are the same on both hosts. Only the way they are applied differs.

| | Claude Code | Codex |
|---|---|---|
| P1 | Hooks read Live Config on every tool call | Plugness provides the file, shell, web, and Connector tools itself and reads Live Config on every call |
| P2 | Changes the model and effort before the next input while keeping the session | Passes the new model and effort when the next turn starts |

On both hosts, Steering is prepended to the next input as a `<plugness-directive rev="r">` block.

**Design tip.** Expose operations where live control matters (DB migrations, deployments) through a Command Connector instead of a shell. The commands that run and the shape of their arguments are fixed in configuration, so policy rules become simpler and fewer cases are missed.

### Turn Loop

Plugness runs the following sequence on every turn:

```text
1. Read Live Config (revision r)
2. If r > last applied revision, compute diffs for P2 items
3. Validate diffs against tier rules
4. Apply diffs to the host
5. Record config_applied(r) in Action Trail
6. Assemble next input = user input + active Steering
7. Run the turn (decisions inside the turn read Live Config per decision: P1)
8. After the turn, update Budget Guard with usage
9. If completion was reported, run Output Check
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

- Steering **does not modify the Brief**; it is attached as a separate block. To change the goal itself, start a new session.
- If the Agent finishes before it has read a directive, it gets one more turn to read it before the result is delivered. If `max_turns` is used up, the task ends as it is.
- Each directive is capped at 4096 bytes, with at most 8 active directives per session; exceeding either is rejected (`PLG-9068`).
- To clear a directive, pass its ID to `resume`; it is omitted from the next input and next reinjection block. Unknown IDs fail with `PLG-9040`.

```powershell
plugness control resume s-lead --clear-steer steer-3
```

- A directive given to a Main Agent can be reflected in Briefs it creates afterward. To apply it to an already running Sub-agent, send it to that Sub-agent's session as well.

### Processing Order

Commands are processed in this order; if any step fails, nothing is applied:

1. Verify issuer (disallowed issuer → `PLG-9039`)
2. Record `control` in Action Trail
3. Write to session-scoped Live Config (`config_change`)
4. Apply to the session

### Configuration

```yaml
# plugness.yaml (excerpt)
spec:
  control:
    allow: [stop, pause, resume, steer, change-class]
    issuers: [operator, main_agent]
    stop_grace: 30s
```

| Field | Default | Meaning |
|---|---|---|
| `allow` | All five commands | Permitted commands |
| `issuers` | `[operator]` | Who may issue commands; adding `main_agent` lets a Main Agent control its own Sub-agents with the `plugness_control` tool |
| `stop_grace` | `10s` | Grace period after `stop` before forcefully terminating the host process |

Commands outside the five fail with `PLG-9038`; commands invalid for the current state (such as pausing an already stopped session) fail with `PLG-9040`.

### Library

```ts
const session = plugness.session("s-mig-07");
await session.control.steer("Keep monetary columns as Decimal");
await session.control.changeClass("worker-strong");
await session.control.pause();
```

## 7.5 Human Attach

**Human Attach is the path for humans to inspect, approve, and take over running work.**

### When Approval Is Required

| Case | Source |
|---|---|
| Policy decision is `ask` | [3.3](03-boundaries.md#33-action-policy) |
| Input Shield `on_flag: ask` | [3.4](03-boundaries.md#34-input-shield) |
| Class upgrade (`change-class`) | [7.4](#74-agent-control) |
| Budget ceiling increase | [6.6](06-run-many-agents.md#66-budget-guard) |
| Intent Router cannot match a Blueprint | [6.1](06-run-many-agents.md#61-intent-router) |
| Reconciling a Connector write with uncertain outcome | [4.3](04-connect-outside.md#43-private-connector) |

### Handling Approvals

```powershell
plugness approve --list
plugness approve apr-15 --reason "Verified misdelivery photo, refund 39,000 KRW"
plugness deny apr-16
```

```text
apr-15  support@cs  orders.issue_refund {amount: 39000, order_id: ORD-20261203}  rule refund-policy/refund-needs-human  expires in 9m
```

- While waiting for approval, the Agent pauses on that call and the task enters `waiting(approval)`. If you approve, the paused call runs as it is. If you deny, the reason is delivered as the tool result. Both hosts behave the same.
- The arguments shown in the list have secret values masked. With `retention.payload: hash_only`, the arguments are not shown.
- With `notify: webhook`, JSON is POSTed to `notify_target` each time a request is created. `stdout` prints to the terminal that runs `run` or `serve`.
- **Timeouts deny** (`PLG-9014`). An unanswered request never turns into an approval.
- Approvals, denials, and reasons are recorded in Action Trail.
- Actors without approval permission cannot decide (`PLG-9043`). Operator operations require an operator token (`PLG-9049`). Agents are never given approval tools.
- Unknown requests fail with `PLG-9041`; already-decided requests fail with `PLG-9042`.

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

| Field | Default | Meaning | Live Mutability |
|---|---|---|---|
| `timeout` | `15m` | Approval deadline | `free`, P1 (next request) |
| `grant_ttl` | `10m` | Lifetime of the one-time approval used on hosts that must retry an approved call. On the two hosts supported now, the call itself waits for approval, so this value has no effect on behavior | `free`, P1 |
| `notify` | `stdout` | Notification channel: `stdout`, `file`, `webhook` | `immutable` |
| `notify_target` | — | File path or webhook URL | `immutable` |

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
