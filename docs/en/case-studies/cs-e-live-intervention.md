# CS-E Intervening During a Three-Day Migration

> Languages: **English** | [한국어](../../user/case-studies/cs-e-live-intervention.md) | [简体中文](../../zh-CN/case-studies/cs-e-live-intervention.md)

> **Core question:** Can you change a running Agent's direction and permissions without stopping it?
> **Lead roles:** Agent Control · Live Config (tiers, reflection points, tightening composition) · Working Context · Session Volume · Stop Requests and Late Results · Main Restart and Ownership · The Same Reflection Points on Both Hosts
> **Supporting roles:** Human Attach (→ [CS-B](cs-b-customer-data.md)) · Budget Guard (→ [CS-D](cs-d-resident-service.md)) · Agent Class (→ [CS-C](cs-c-web-research.md)) · Output Check no-progress detection (→ [CS-A](cs-a-first-agent-team.md)) · Agent Handle (→ [CS-D](cs-d-resident-service.md)) · Action Trail (→ [CS-F](cs-f-shared-platform-audit.md))
> **Verification status:** `Mock-model run`. The whole flow was run on Codex and Claude Code with the configuration in this document. Model responses and company systems were replaced by test servers. The three days were shortened.

## 1. Characters and Situation

**Han Jimin** is the tech lead on the payments platform team at an online payment gateway. She owns migrating 40 modules in the order service from an in-house ORM to SQLAlchemy 2.0: two weeks of manual work, or an estimated three days for an Agent team.

The setup: a Main Agent (Claude) sequences modules and delegates them; three or four implementer Agents (Codex) each migrate one module and run tests. Jimin cannot watch continuously for three days, so she needs to **intervene whenever necessary**.

This case follows three days in chronological order. Two colleagues appear alongside Jimin: **Kang Taeo** from Security reports a data migration in progress on the staging DB, and teammate **Moon Sungmin** accidentally tries to relax a permission.

## 2. Without Plugness

Last quarter, Jimin ran a similar migration directly across a handful of Claude Code and Codex sessions. The work itself progressed, but trying to intervene mid-flight over three days exposed seven recurring failures.

First, mid-run steering and permission changes refused to stick safely. Sending follow-up instructions in chat worked until long-session context compacted, erasing the "keep monetary fields as Decimal" directive added two days earlier so three modules got converted to `float` (**Incident 1**). Honoring an urgent Security request meant editing config files and restarting every session, wiping out in-flight context across five modules (**Incident 2**). When a teammate re-opened a permission because "tests were blocked," nobody knew who loosened it or when (**Incident 3**). Switching a struggling session directly to a stronger model bypassed budget approval and left no record of which session ran on which model (**Incident 4**).

Cancellation, recovery, and monitoring broke down just as easily. Pressing Ctrl+C to drop a module did not stop a test that had already started from finishing and delivering its result to Main, which integrated the cancelled module anyway (**Incident 5**). Resuming a crashed session with `--resume` restored chat history but not "which modules are done and which await review," and the restarted Main collided with the old Main that was not actually dead (**Incident 6**). Finally, relying on occasional manual check-ins let one implementer run the same failing test 40 times overnight (**Incident 7**).

Hosts already provide individual primitives like resume, model switching, and interruption. What is missing are **the rules of change**: what can change when, who must approve it, and when each change takes effect.

## 3. Best Practice

The sequence diagram below traces how `steer`, `live set`, `change-class`, and `pause`/`cancel` take effect across the `P1`–`P4` reflection points without stopping running sessions.

```mermaid
sequenceDiagram
    participant Op as Operator (Jimin)
    participant Core as Plugness Core + Live Config
    participant Attach as Human Attach
    participant Agent as Running Session (Codex / Claude)

    Op->>Core: control steer (rev 12)
    Core-->>Agent: P2 Next turn: inject directive (reinjected on compaction)

    Op->>Core: live set Policy tighten (rev 13: staging -> deny)
    Core-->>Agent: P1 Next decision: DENY in same turn

    Op->>Core: control change-class (worker -> worker-strong)
    Core->>Attach: Queue approval (Approval tier)
    Attach-->>Core: Approved
    Core-->>Agent: P2 Next turn: resume with effort=high

    Op->>Core: control pause / task cancel
    Core-->>Agent: P2 pause or stop_grace 30s (late results held)
    Note over Core,Agent: P3 Out-of-session cycle · P4 Immutable and relaxations wait for next session
```

### 3.1 Configuration Files

```yaml
# plugness.yaml (excerpt)
spec:
  domains:
    - id: orders
  classes:
    lead:          {model: claude-opus-5-5, max_turns: 400}
    worker:        {model: gpt-6.2-sol, effort: medium, max_turns: 60}
    worker-strong: {model: gpt-6.2-sol, effort: high,   max_turns: 60}
  control:
    allow: [stop, pause, resume, steer, change-class]
    issuers: [operator, main_agent]
    stop_grace: 30s
  approvals: {timeout: 2h, notify: webhook, notify_target: https://chat.internal.example/hooks/orders-lead}
```

```yaml
# .plugness/blueprints/migrator-01.yaml
apiVersion: plugness/v1alpha1
kind: Blueprint
metadata: {name: migrator-01}
spec:
  purpose: Migrate one module to SQLAlchemy 2.0 and pass its tests.
  instructions: |-
    Migrate only the module in your brief. Keep public interfaces unchanged.
    Run tests only through the devtools.run_tests tool.
  handle: migrator-01@orders
  class: worker
  domains: [orders]
  tools: [Read, apply_patch, devtools.run_tests, devtools.migrate_staging]
  fence: {fs: workcell, net: off, shell: off}
  policy: [migrator-policy]
  shield: [migrator-shield]
  check: module-check
  budget: migration-budget
```

The file above defines one implementer slot. To run four slots in parallel, declare separate Blueprints `migrator-01`–`migrator-04` and Handles `migrator-01@orders`–`migrator-04@orders`, and list all four in Main's Dispatch Table. Policy, Check, and Budget may be shared, but an active Handle is never shared; once a slot finishes its task, that Handle can be reused.

```yaml
# .plugness/connectors/devtools.yaml — Expose only the needed commands instead of a shell
apiVersion: plugness/v1alpha1
kind: Connector
metadata: {name: devtools}
spec:
  type: command
  timeout: 15m
  tools:
    - name: run_tests
      description: Run the specified test path.
      argv: [python, -m, pytest, "{path}", -q]
      input: {type: object, properties: {path: {type: string, pattern: '^tests/[a-z_/]+$'}},
              required: [path], additionalProperties: false}
      output: lines
      returns: [output]
      ok_exit: [0, 1]
    - name: migrate_staging
      description: Apply Alembic migrations to the staging DB.
      argv: [alembic, -x, env=staging, upgrade, head]
      input: {type: object, properties: {}, additionalProperties: false}
      output: lines
      returns: [output]
      write: true
```

`devtools.run_tests` and `devtools.migrate_staging` are the names Blueprints use to invoke the Connector tools above. Staging DB migrations start as `ask` so a human confirms every run.

> **Limit of Command tools.** Command Connector tools have no `idempotency` and `status` fields, so `migrate_staging` (`write: true`) keeps a `PLG-6014` warning. A warning does not block snapshot creation, but it means there is no basis to reconcile an uncertain outcome. That is why the `ask` rule below has a human confirm it. This case's configuration passes validation with only that warning.

```yaml
# .plugness/policies/migrator-policy.yaml
apiVersion: plugness/v1alpha1
kind: Policy
metadata: {name: migrator-policy}
spec:
  rules:
    - {id: read,         tool: Read,                     decide: allow}
    - {id: patch,        tool: apply_patch,              decide: allow}
    - {id: tests,        tool: devtools.run_tests,       decide: allow}
    - {id: staging-ask,  tool: devtools.migrate_staging, decide: ask, reason: Lead must confirm staging DB changes}
```

`module-check` includes `no_progress: {same_call: 3, idle_turns: 2}`.

### 3.2 What Happened Over Three Days

The traces below are illustrative examples. Session IDs are shortened.

#### Day 1 14:10 — Steering Direction

Accounting flags that converting monetary fields to `float` introduces rounding errors. Jimin attaches the same directive to Main and the three running implementers:

```sh
plugness control steer s-lead "Keep monetary columns (amount, fee, vat) as Numeric/Decimal. Do not convert them to float."
plugness control steer s-mig-07 "Keep monetary columns (amount, fee, vat) as Numeric/Decimal. Do not convert them to float."
# Same command for s-mig-08 and s-mig-09
```

```text
[control] steer s-lead     recorded rev 12 → applies at next turn (P2)
[s-lead]  turn 88 input = user input + <plugness-directive rev="12">…</plugness-directive>
…
Day 2 09:42 [s-lead] context compacted (tokens 182k → 61k)
Day 2 09:42 [core]   reinjected fixed block: brief, ledger summary, directive rev 12
```

Even after context compacts the next day, the directive is reinjected automatically, and Main carries the requirement into new implementer Briefs.

#### Day 1 18:30 — Tightening Permissions: Live Config

Kang Taeo messages Jimin: "Another team is running a data migration on the staging DB. Do not run any staging migrations from now until tomorrow morning."

Jimin tightens the policy without stopping any session.

Live Config keys use `<Kind>/<name>:spec.<key-path>` with a JSON value. She sends the full policy rules array with the staging rule changed to `deny`:

```powershell
plugness live set "Policy/migrator-policy:spec.rules" `
  ((@(
    @{id="read"; tool="Read"; decide="allow"},
    @{id="patch"; tool="apply_patch"; decide="allow"},
    @{id="tests"; tool="devtools.run_tests"; decide="allow"},
    @{id="freeze-staging"; tool="devtools.migrate_staging"; decide="deny";
      reason="Staging data migration in progress (Kang Taeo, Security, until Day 2 10:00)"}
  ) | ConvertTo-Json -Compress)) --scope domain --id orders
```

```text
[live]    config_change rev 13 (domain orders, by jimin.han) Policy/migrator-policy:spec.rules tighten
[s-mig-08] devtools.migrate_staging  DENY  rule freeze-staging (live rev 13)   ← same turn, next call
```

Twenty minutes later, Moon Sungmin tries to change the same rule to `allow` because "a module test needs staging migration":

```text
PLG-9045 LIVE_RELAXATION_REJECTED
{reason: relaxation_beyond_start, key: "Policy/migrator-policy:spec.rules", rule: staging-ask,
 requested: allow, start: ask, effective: deny}
```

The change is rejected and no revision is written. Because the starting value was `ask`, the loosest state reachable via Live Config is `ask`. The most Sungmin can do is revert the rule back to `ask`, which still requires lead approval per call. Reverting within the starting envelope is allowed, and `live history` records who changed it and when.

#### Day 2 10:30 — Expanding Capability and Budget: Approval

The `settlement` module fails tests on its third attempt. Jimin decides to upgrade this implementer's Class and raise its task budget:

```sh
plugness control change-class s-mig-11 worker-strong
```

```text
[control]  change-class s-mig-11 worker → worker-strong  requires approval (model/effort: approval)
[approval] apr-9031 queued (expires 2h)
```

Jimin cannot approve this alone; the team lead owning platform budget must approve. The lead receives the notification and approves:

```sh
plugness approve apr-9031 --reason "Approved effort=high for settlement module only"
```

```text
[control]  change-class applied at next turn (P2): s-mig-11 resumed with effort=high
```

Raising a budget cap follows the same approval flow. Until approval arrives, neither options nor budget change.

#### Day 2 15:00 — Cancellation and Late Results

Product decides `legacy-report` will be deprecated next quarter. Jimin cancels the task:

```sh
plugness task cancel orm-mig.17
```

```text
[core]  orm-mig.17 running → cancelling (stop requested, grace 30s)
[core]  orm-mig.17 devtools.run_tests finished after stop request → result held, not delivered to lead
[core]  orm-mig.17 cancelling → cancelled (session stop confirmed)
```

A test started before cancellation finishes and produces output, but it is held back rather than automatically integrated into Main.

#### Day 2 23:10 — Main Crashes

The VM running Main reboots for a scheduled OS patch. Jimin discovers this the next morning:

```sh
plugness ledger show orm-mig
```

```text
task       orm-mig   lead@orders   running (owner session s-lead, last event Day 2 23:09)
children   31 done · 3 running · 2 submitted (awaiting acceptance) · 1 cancelled · 3 queued
```

```ts
// As a command: plugness run --resume s-lead
const session = await plugness.resume({ task_id: "orm-mig" });
```

Plugness finds the interrupted session, returns the task to the queue, and starts a new attempt from the saved conversation and Workcell. If you operate it as a resident service (`plugness serve`), it continues by itself without this command.

```text
[core]  resume orm-mig from ledger session s-lead (checkpoint Day 2 23:02, commit 8a1f3c0)
[core]  reconcile with runtime: s-mig-12 actually finished → submitted; s-mig-13, s-mig-14 alive
[core]  handle lead@orders → s-lead' (compare-and-set ok)
[core]  message from stale process (s-lead, pid 4410) rejected: not the current owner of lead@orders
```

#### Day 3 02:15 — Spinning Implementer

```text
[s-mig-15] devtools.run_tests {path: tests/report_export}  (3rd identical call, diff unchanged for 2 turns)
[core]     no_progress detected → stop, orm-mig.22 requeued (retry 1/2)
```

This happens while Jimin is asleep; it is stopped automatically before a human ever checks in.

## 4. Walkthrough

### Piece 1. Keep the Brief Intact; Steer Direction with Steering

```sh
plugness control steer s-lead "Keep monetary columns (amount, fee, vat) as ..."
```

- **What was done.** Mid-run guidance was sent via Steering rather than editing the Brief. Steering injects a separate `<plugness-directive rev="r">` block ahead of the next input, recording the command in Action Trail and Live Config first and applying it on the next turn.
- **Why it is needed.** The Brief records the contract under which the task started; editing it obscures which conditions produced earlier outputs. Steering separates the original contract from mid-run directives. If the goal itself changes, start a new session instead.

### Piece 2. Keep Non-Negotiable Information Outside Context So Compaction Never Erases It

```text
[core] reinjected fixed block: brief, ledger summary, directive rev 12
```

- **What was done.** Whenever the host compacts context, Plugness reinjects a fixed block containing the Boot Brief, the Ledger task summary, and active Steering directives.
- **Why it is needed.** **Incident 1** happened because critical instructions lived only inside chat history. Compaction is probabilistic and cannot guarantee what survives. Keeping essential state outside Working Context (Brief file, Ledger, Live Config) and reinjecting it after compaction prevents silent drift.

### Piece 3. Tighten Immediately; Loosen Only in the Next Session

```text
start   staging-ask:    ask
rev 13  freeze-staging: deny    → DENY on next call
request freeze-staging: allow   → PLG-9045, looser than start (ask); no revision written
allowed freeze-staging: ask     → revert within start envelope; recorded in history
```

- **What was done.** Policy was tightened live via Live Config. Every setting belongs to one of four tiers:

  | Tier | Meaning | Examples |
  |---|---|---|
  | Immutable | Cannot change during a session | Blueprint, Brief, Workcell, tool list |
  | Tighten-only | Tightening applies immediately; reverting up to the start value is allowed; relaxing beyond the start value waits for the next session | Action Policy, Egress allowlist, `max_turns` |
  | Approval | Expansion requires an approval record | Model, reasoning effort, budget cap increase |
  | Free | Bidirectional; unrelated to security boundaries | Routing tables, alarm thresholds, cache TTL |

- **How it is enforced.** Plugness composes the start value and the Live value: sets take the intersection, upper bounds take the minimum, lower bounds take the maximum, and verdicts take the stricter policy. Requests looser than the start value fail with `PLG-9045`. Reverts within the start envelope succeed but record actor and timestamp in `live history`. Thus nobody can secretly relax permissions past startup (**Incident 3**), and even reverts remain auditable. Every verdict records the revision used.
- **Why it is needed.** **Incident 2** happened because changing permissions required restarting sessions. Tightening is safe to apply immediately; loosening is risky and requires a new session with a new Fingerprint.

### Piece 4. Four Reflection Points

- **What was done.** Every change takes effect at a defined reflection point:
  - `P1` Next decision: next tool-call evaluation, even within the same turn (policy tightening lives here).
  - `P2` Next turn: after the current turn ends (Steering, Class changes, `pause`).
  - `P3` Next cycle: next tick of out-of-session layers like Dispatcher or Scaler.
  - `P4` Next session: all immutable items.
- **Host differences.** The reflection points are the same. On Claude Code the hook reads Live Config on every call, and on Codex the tools that Plugness provides do.
- **Choice in this case.** Even though implementers run on Codex, blocking staging took effect **in the same turn** in Section 3.2, because implementers had no shell and only called commands through a Command Connector (`devtools`). With a shell, each command would also be decided, but when one tool is one command, you can name exactly what to block.

### Piece 5. Capability and Cost Expansion Requires Approval

```sh
plugness control change-class s-mig-11 worker-strong
plugness approve apr-9031 --reason "..."
```

- **What was done.** `change-class` is an Approval-tier change: it enters Human Attach's approval queue and applies on the next turn once approved, recording approver, reason, and revision in the Trail. Budget cap increases follow the same tier.
- **Why it is needed.** **Incident 4** happened because costly changes occurred with no record. Until approved (or if expired or denied), options do not change. Because `control.issuers` includes `main_agent`, Main can **request** a Class upgrade, but a human still approves it.

### Piece 6. Stops Have Distinct Semantics—and a Stop Request Is Not Stop Confirmation

```text
running → cancelling → cancelled
devtools.run_tests finished after stop request → result held, not delivered
```

- **What was done.** Each command has a clear meaning: `pause` stops starting new turns; `stop` denies all subsequent tool calls and halts execution; cancelling a task moves it to `cancelling` and only transitions to `cancelled` once session termination is confirmed.
- **Why it is needed.** **Incident 5** happened because a cancel request was treated as "already finished." Tool calls already in flight may still produce late results, which are never auto-integrated under cancelled conditions. Stopping does not undo external writes already performed; rollbacks must be issued as separate tasks.

### Piece 7. Recover Across Crashes—With Strictly One Coordinator

```text
resume orm-mig from ledger session s-lead (checkpoint …, commit 8a1f3c0)
handle lead@orders → s-lead' (compare-and-set ok)
message from stale process rejected: not the current owner
```

- **What was done.** Resume always reads the session ID from the Ledger. Session Volume records git commit checkpoints in the Workcell at each stage. The resumed Main reconciles Ledger records against live runtime state. The Handle switches to the new session via compare-and-set, rejecting messages from any stale process.
- **Why it is needed.** **Incident 6** combined two failures: recovering only chat history loses task state (the Ledger knows "31 done, 2 awaiting acceptance"), and having two active Mains corrupts ordering and acceptance. A task must have strictly one active Main, enforced by Handle ownership.

### Piece 8. Stop Spinning Workers Before Humans Notice

```yaml
no_progress: {same_call: 3, idle_turns: 2}   # module-check
```

- **What was done.** Repeating the same tool and arguments three times or leaving the diff unchanged for two turns triggers Output Check's no-progress stop, requeuing the task within retry limits.
- **Why it is needed.** **Incident 7** happened because a human was the watchdog. Retry limits and no-progress thresholds can only be **tightened** at runtime: making them stricter overnight is immediate, while loosening waits for the next session.

## 5. Boundaries of This Case

- Jimin decides what to change. Plugness guarantees when and under what rules each change takes effect.
- Cancelling or stopping never rolls back external changes that already occurred; reverting an applied staging DB migration is a separate task.
- Resume recovers only up to the last saved checkpoint; unrecorded reasoning after that checkpoint is not restored.
