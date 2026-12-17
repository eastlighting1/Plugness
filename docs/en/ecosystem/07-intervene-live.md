# 7. Intervening Live

> Languages: **English** | [한국어](../../user/ecosystem/07-intervene-live.md) | [简体中文](../../zh-CN/ecosystem/07-intervene-live.md)

This chapter covers changing direction, permissions, and capabilities without stopping or restarting an active run.

Live Config stores permitted runtime overlays governed by change tiers and reflection points. Operators control active sessions directly through Agent Control, while approvals and handoffs flow through Human Attach.

## 7.1 Live Config

**Live Config is a change store holding only items allowed to change during execution.** The starting snapshot stays untouched, and permitted changes are layered on top.

### Commands

```sh
plugness live get --scope domain --id shop
plugness live set "Egress/research-net:spec.allow" '["dart.fss.or.kr"]' --scope domain --id strategy
plugness live set "Check/code-check:spec.retries" 0 --scope session --id s-impl-0412
plugness live history --scope domain --id shop
```

Four rules apply to Live Config commands:

- **Key format**: `<Kind>/<name>:spec.<key path>` (e.g., `Egress/research-net:spec.allow`, `Policy/migrator-policy:spec.rules`, `Budget/devassist-budget:spec.limits.day_usd`). Reserved Agent Control keys are `control.stop`, `control.pause`, `control.steer`, and `control.class`.
- **Value format**: Values are JSON, so strings include quotes such as `'"300"'`.
- **Scope**: `--scope domain --id <domain>` or `--scope session --id <session>`; session scope wins when both set the same key.
- **Approval-tier expansions**: Requesting an expansion prints an approval request ID; approving with `plugness approve <request ID>` applies the change automatically without re-running `live set`.

In the library, use `plugness.live.set({...})` and `plugness.live.get({...})`.

### Storage and History

Live Config stores state in three places under `.plugness/live/` (exclude this folder from Git):

- `.plugness/live/domain/<domain>.yaml`: Domain-scoped values
- `.plugness/live/session/<session>.yaml`: Session-scoped values
- `.plugness/live/history.jsonl`: Append-only change history

Every accepted change increments **revision** by 1 using a single non-reused project counter, logging revision, timestamp, scope, actor, before/after values, and approval ID (and `config_change` in Action Trail). Writes are atomic (temp file → rename under an inter-process lock); lock timeout after 2s raises `PLG-9047`, and swap failure raises `PLG-9048`.

### How Decisions Read Live Config

Plugness does not use file watchers; **it reads Live Config directly on every decision.** Each decision uses one revision and records it in the Trail, guaranteeing determinism for a given revision and input. Corrupted Live files deny all decisions in that scope (`PLG-9004`) and rebuild from intact history on next startup.

### Rejected Changes

Invalid changes are rejected without consuming a revision:

- `PLG-9044`: Attempting to modify an `immutable` or untiered field
- `PLG-9045`: Attempting to loosen beyond the start value (`relaxation_beyond_start`)
- `PLG-9046`: Missing, already-used, or mismatched `--approval` ID
- `PLG-9050`: Targeting a session that has already ended

## 7.2 Change Tiers

Every configuration item belongs to one of four schema-fixed tiers (see [Appendix A](09-appendix.md#a-complete-live-mutability-table) for the full table):

- **`immutable`**: Cannot change during a session; takes effect only in a new session (Blueprint tools, Fence, instructions, Brief, Domain, Workcell, Connector schemas, Knowledge).
- **`tighten-only`**: Immediate tightening and reverting toward the start value are allowed, but never loosening past start (Policy rules, Egress allowlists, Shield rules, `web: on → off`, Dispatch Table, Links, `max_turns`, Check retries).
- **`approval`**: Expansions require Human Attach approval (Class model/`effort`, Budget ceilings).
- **`free`**: Unrelated to security boundaries and mutable in both directions (routing tables, alarm thresholds, cache TTL, dispatch/scaling params, approval timeouts, secret values/key rotation).

### Computing `tighten-only` Values

Plugness combines the start value with the Live value so effective settings never loosen past start:

- Allowlist sets evaluate to `start ∩ live`; deny pattern lists evaluate to `start ∪ live`.
- Upper bounds take `min(start, live)`; lower bounds take `max(start, live)`.
- Policy rules evaluate both start and Live policies and pick the stricter verdict (`deny > ask > allow`).

For example, if the start policy sets staging migrations to `ask`, Live can tighten it to `deny` and revert back to `ask`, but never relax it to `allow`. Reversions are logged with the actor.

## 7.3 Reflection Points

| Point | Meaning | Representative Items |
|---|---|---|
| **P1** Next decision | Next tool decision, proxy request, or check (even mid-turn) | Policy tightening, Egress tightening, Shield, Dispatch Table, Links, `control.stop`, approval timeout, secret values |
| **P2** Next turn | After the current turn finishes, before the next input | Steering, pause, Class change, `max_turns`, Budget ceilings |
| **P3** Next cycle | Next tick of out-of-session layers (Dispatcher, Scaler, Hub, Watch) | Routing tables, dispatch/scaling params, alarm thresholds, cache TTL |
| **P4** Next session | Starting from a new session | All `immutable` items, changes looser than start |

### Host Differences

Reflection points are identical on Claude Code and Codex; only the delivery mechanism differs. At P1, Claude Code reads Live Config in hooks on every tool call, while Codex reads it in Plugness's directly executed tools.

At P2, Claude Code switches model and `effort` before the next input while keeping the session alive, whereas Codex passes them when starting the next turn. On both hosts, Steering is prepended as `<plugness-directive rev="r">`.

> **Design tip.** Expose operations needing live control (DB migrations, deployments) via a Command Connector rather than a shell so command and argument shapes stay fixed in configuration.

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

| Command | Effect | Reflection |
|---|---|---|
| `stop` | Denies all subsequent tool decisions and ends the session | P1 |
| `pause` | Does not start the next turn (`waiting(paused)`) | P2 |
| `resume` | Clears pause | P2 |
| `steer` | Prepends directive to next input and post-compaction block | P2 |
| `change-class` | Changes Class (upgrades require approval) | P2 |

```sh
plugness control stop s-mig-07
plugness control pause s-mig-07
plugness control resume s-mig-07
plugness control steer s-lead "Keep monetary columns as Decimal"
plugness control change-class s-mig-11 worker-strong
```

### Steering

Steering **does not modify the Brief**; it attaches as a separate block, so changing the goal requires a new session. If the Agent finishes before reading a directive, it gets one more turn unless `max_turns` is exhausted. Each directive is capped at 4096 bytes with at most 8 active per session (`PLG-9068` on overflow).

Clear a directive by passing its ID to `resume` (unknown IDs fail with `PLG-9040`):

```sh
plugness control resume s-lead --clear-steer steer-3
```

Directives sent to a Main Agent can inform future Briefs; to affect an already running Sub-agent, steer that Sub-agent's session as well.

### Processing Order

Commands execute in four strict steps; if any step fails, nothing is applied:

1. Verify issuer (`PLG-9039` if disallowed)
2. Record `control` in Action Trail
3. Write `config_change` to session-scoped Live Config
4. Apply change to the session

### Configuration

```yaml
# plugness.yaml (excerpt)
spec:
  control:
    allow: [stop, pause, resume, steer, change-class]
    issuers: [operator, main_agent]
    stop_grace: 30s
```

`allow` defaults to all five commands; `issuers` defaults to `[operator]` (adding `main_agent` enables `plugness_control` for Sub-agents); `stop_grace` (default `10s`) sets the grace period before force-killing after `stop`. Unknown commands fail with `PLG-9038`, and state-invalid commands (like pausing a stopped session) fail with `PLG-9040`.

### Library

```ts
const session = plugness.session("s-mig-07");
await session.control.steer("Keep monetary columns as Decimal");
await session.control.changeClass("worker-strong");
await session.control.pause();
```

## 7.5 Human Attach

**Human Attach is the path for humans to inspect, approve, and take over running work.**

Approval requests flow into Human Attach from six sources:

- A Policy decision returning `ask`
- Input Shield triggering `on_flag: ask`
- Upgrading a Class via `change-class`
- Raising a Budget ceiling
- Intent Router failing to match a Blueprint (`human_review`)
- Reconciling a Connector write with an uncertain outcome (`reconcile`)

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

While waiting, the Agent pauses on that call in `waiting(approval)`. Approving executes the paused call; denying returns the reason to the model (identical on both hosts). Listed arguments mask secrets and are omitted under `retention.payload: hash_only`.

`notify: webhook` POSTs JSON to `notify_target`, while `stdout` prints to the terminal running `run` or `serve`. **Timeouts deny (`PLG-9014`)**, never approve. All decisions and reasons are logged in Action Trail. Unauthorized actors fail with `PLG-9043`, operator commands require an operator token (`PLG-9049`), Agents never receive approval tools, unknown requests fail with `PLG-9041`, and already-decided requests fail with `PLG-9042`.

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

`timeout` (default `15m`) is `free`, P1 (next request). `grant_ttl` (default `10m`, `free`, P1) applies to hosts that must retry approved calls and has no effect on Claude Code or Codex. `notify` (default `stdout`, or `file`/`webhook`) and `notify_target` are `immutable`.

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

---

**Previous Chapter:** [Chapter 6. Operating Multiple Agents](06-run-many-agents.md) | **Next Chapter:** [Chapter 8. Recording, Auditing, and Recovering](08-audit-and-recover.md) covers Action Trail, Run Fingerprint, querying runtime config, failure investigation, and resume.
