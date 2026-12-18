# CS-E Intervening During a Three-Day Migration

> Languages: **English** | [한국어](../../user/case-studies/cs-e-live-intervention.md) | [简体中文](../../zh-CN/case-studies/cs-e-live-intervention.md)

**Core question:** Can you change a running Agent's direction and permissions without stopping it?

- **Features covered:** Agent Control · Live Config (tiers, reflection points, tightening composition) · Working Context · Session Volume · Stop Requests and Late Results · Main Restart and Ownership · Consistent Reflection Points Across Hosts
- **Related cases:** Human Attach ([CS-B](cs-b-customer-data.md)) · Budget Guard ([CS-D](cs-d-resident-service.md)) · Agent Class ([CS-C](cs-c-web-research.md)) · No-progress detection ([CS-A](cs-a-first-agent-team.md)) · Agent Handle ([CS-D](cs-d-resident-service.md)) · Action Trail ([CS-F](cs-f-shared-platform-audit.md))
- **Verification status:** The full flow was run on both Codex and Claude Code with a mock model. Model responses and company systems were replaced by test servers, and the three-day timeline was compressed.

## 1. Characters and Situation

**Han Jimin** is the tech lead on the payments platform team at an online payment gateway. She owns migrating 40 modules in the order service from an in-house ORM to SQLAlchemy 2.0: two weeks of manual work, or an estimated three days for an Agent team.

The setup: a Main Agent (Claude) sequences modules and delegates them; three or four implementer Agents (Codex) each migrate one module and run tests. Jimin cannot watch continuously for three days, so she needs to **intervene whenever necessary**.

This case follows three days in chronological order. Two colleagues appear alongside Jimin: **Kang Taeo** from Security reports a data migration in progress on the staging DB, and teammate **Moon Sungmin** accidentally tries to relax a permission.

## 2. Seven Incidents Without Plugness

Last quarter, Jimin ran a similar migration across raw Claude Code and Codex sessions. Trying to intervene mid-flight over three days exposed seven recurring failures.

### Incident 1: Context compaction erases critical instructions

- **Attempt**: Mid-migration, she typed an urgent rule into the active chat window.

  ```text
  User: From now on, keep monetary columns (amount, fee, vat) as Decimal.
  Never convert them to float.
  ```

- **Result**: After context compaction trimmed older chat turns, the instruction disappeared and three modules were converted to `float`.

### Incident 2: Permission changes force full restarts

- **Attempt**: When Security froze the staging DB, she edited the local config and restarted the sessions.

  ```sh
  # Edit .claude/settings.json to deny alembic, then restart
  pkill -f claude && claude --project orders
  ```

- **Result**: Restarting wiped out in-flight context across five modules that were mid-migration.

### Incident 3: Silent permission relaxation leaves no trail

- **Attempt**: A teammate loosened a local config file to unblock a failing test.

  ```json
  // .claude/settings.local.json
  { "permissions": { "allow": ["Bash(alembic *)"] } }
  ```

- **Result**: Staging migration ran unapproved, and nobody knew who changed the rule or when.

### Incident 4: Model upgrades bypass budget approval

- **Attempt**: To unstick a hard module, an engineer switched a running session to a pricier model directly.

  ```text
  /model opus-high
  ```

- **Result**: Spend jumped without budget approval, and there was no audit record showing which session ran on which model.

### Incident 5: Cancelled tasks deliver late results

- **Attempt**: When a module was deprecated mid-run, she hit `Ctrl+C` in the terminal.

  ```text
  ^C
  # Background pytest process still finishes and commits its result
  ```

- **Result**: An already-running command finished after the interrupt and delivered stale changes into Main.

### Incident 6: Resuming loses task state and creates split-brain Mains

- **Attempt**: After a VM reboot, she tried resuming the lead session from chat history.

  ```sh
  claude --resume s-lead
  ```

- **Result**: `--resume` restored chat logs without module completion state, and the restarted Main collided with the prior Main process that had not fully exited.

### Incident 7: Overnight loops go uncaught

- **Attempt**: She left the implementers running overnight with no automated stall detection.

  ```text
  pytest tests/report_export -q  # FAILED (attempt 1..40 overnight)
  ```

- **Result**: One implementer ran the exact same failing test 40 times overnight before anyone checked in the next morning.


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

### 3.1 Declare Control Verbs, Tiered Classes, and Worker Slots (Prevents Incidents 1, 4, 5 & 6)

Over a three-day migration, ad-hoc interventions break down in four predictable ways: chat reminders vanish after context compaction (**Incident 1**), direct `/model` switches bypass budget approval (**Incident 4**), `Ctrl+C` leaves in-flight commands delivering stale results (**Incident 5**), and `--resume` loses task state or spawns split-brain Mains (**Incident 6**). Pinning live control verbs, upgrade Classes, and approval routing in `plugness.yaml` turns every intervention into a tracked, state-aware operation.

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

Three settings here work together. `control.allow` enables `steer` directives that are stored outside Working Context and reinjected automatically whenever a session compacts—so a Day 1 accounting rule survives Day 2 compaction (**Incident 1**). Defining `worker-strong` alongside `worker` and routing `change-class` through `approvals` (`timeout: 2h`) guarantees that upgrading a stuck module to `effort: high` requires budget-owner approval rather than happening silently (**Incident 4**). And `stop_grace: 30s` separates a stop request (`cancelling`) from confirmed termination (`cancelled`), holding back any tool output that finishes after cancellation instead of delivering stale changes to Main (**Incident 5**).

Each migrator worker is bound to its own Blueprint, dedicated Handle, and isolated Workcell.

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

The file above defines one implementer slot. To run four slots in parallel, declare separate Blueprints `migrator-01`–`migrator-04` and Handles `migrator-01@orders`–`migrator-04@orders`, and list all four in Main's Dispatch Table. Policy, Check, and Budget may be shared, but an active Handle is never shared; once a slot finishes its task, that Handle can be reused. Combining dedicated Handles with Task Ledger compare-and-set ownership and Session Volume checkpoints means that if Main crashes, resuming restores exact module state and rejects messages from any lingering old Main process (**Incident 6**).

### 3.2 Replace Raw Shell with Command Connector and Tighten-Only Policy (Prevents Incidents 2, 3 & 7)

Giving migrators a raw shell makes live permission changes impossible without restarting sessions (**Incident 2**) and invites silent local overrides (**Incident 3**). Instead, `devtools.yaml` keeps `shell: off` and exposes only the two exact commands the migration needs through a Command Connector.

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

`devtools.run_tests` locks arguments to `^tests/[a-z_/]+$` with `ok_exit: [0, 1]`, while `devtools.migrate_staging` takes no free-form arguments at all. Because these are discrete named tools rather than arbitrary shell strings, Action Policy can govern each one independently.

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

Starting `devtools.migrate_staging` at `ask` establishes the live-config envelope. Live Config divides every setting into four tiers: Immutable (Blueprint, Brief, tools), Tighten-only (Policy, Egress, `max_turns`), Approval (model, effort, budget increases), and Free (routing, alarms, cache TTL). When Security freezes the staging DB, Jimin can tighten `staging-ask` from `ask` to `deny` and have it take effect at `P1`—the very next tool call in the same turn—across both Codex and Claude Code with zero restarts (**Incident 2**). Conversely, if a teammate tries to loosen the rule to `allow` past its starting `ask` state, Plugness rejects the change with `PLG-9045`, while `live history` records every valid revision (**Incident 3**).

Finally, `module-check` includes `no_progress: {same_call: 3, idle_turns: 2}`. If a migrator repeats the exact same failing test call three times without changing its diff across two turns, core stops and requeues the worker automatically while operators are asleep—preventing the 40-attempt overnight loop of **Incident 7**.

### 3.3 What Happened Over Three Days

The traces below are illustrative examples with shortened session IDs, walking through six live interventions across the three-day migration.

#### Day 1 14:10: Steering Direction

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

Notice the Day 2 `09:42` lines: even after context compacts from `182k` down to `61k` tokens, core automatically reinjects `directive rev 12` alongside the Brief and ledger summary, and Main carries that requirement into every new implementer Brief.

#### Day 1 18:30: Tightening Permissions via Live Config

Kang Taeo messages Jimin: "Another team is running a data migration on the staging DB. Do not run any staging migrations from now until tomorrow morning." Jimin tightens the policy without stopping any session.

Live Config keys use `<Kind>/<name>:spec.<key-path>` with a JSON value. She sends the full policy rules array with the staging rule changed to `deny`:

Run this block in PowerShell 7.3 or later (`pwsh`); Windows PowerShell 5.1 strips the quotes inside the JSON argument. A configuration must already be active from `serve` or a run, otherwise the command answers `snapshot_absent`.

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

Watch the timing on `s-mig-08`: `live rev 13` takes effect at `P1` on the very next tool call in the same turn, blocking `migrate_staging` while keeping all five active migrations in memory.

Twenty minutes later, Moon Sungmin tries to change the same rule to `allow` because "a module test needs staging migration":

```text
PLG-9045 LIVE_RELAXATION_REJECTED
{reason: relaxation_beyond_start, key: "Policy/migrator-policy:spec.rules", rule: staging-ask,
 requested: allow, start: ask, effective: deny}
```

Plugness rejects the request with `PLG-9045` and writes no revision. Because the starting value was `ask`, the loosest state reachable via Live Config is `ask` (reverting within the starting envelope is allowed and logged in `live history`, and still requires lead approval per call).

#### Day 2 10:30: Expanding Capability and Budget via Approval

The `settlement` module fails tests on its third attempt. Jimin requests a Class upgrade for `s-mig-11`:

```sh
plugness control change-class s-mig-11 worker-strong
```

```text
[control]  change-class s-mig-11 worker → worker-strong  requires approval (model/effort: approval)
[approval] apr-9031 queued (expires 2h)
```

Because `change-class` sits in the Approval tier, Jimin cannot apply it unilaterally; the team lead owning platform budget reviews the notification and approves it:

```sh
plugness approve apr-9031 --reason "Approved effort=high for settlement module only"
```

```text
[control]  change-class applied at next turn (P2): s-mig-11 resumed with effort=high
```

The upgrade applies cleanly at `P2` on `s-mig-11`'s next turn without losing its existing Workcell or conversation. Raising a budget cap follows the exact same approval flow; until approval arrives, neither options nor budget change.

#### Day 2 15:00: Cancellation and Late Results

Product decides `legacy-report` will be deprecated next quarter. Jimin cancels the task cleanly:

```sh
plugness task cancel orm-mig.17
```

```text
[core]  orm-mig.17 running → cancelling (stop requested, grace 30s)
[core]  orm-mig.17 devtools.run_tests finished after stop request → result held, not delivered to lead
[core]  orm-mig.17 cancelling → cancelled (session stop confirmed)
```

Even though `devtools.run_tests` had already started and finished during the 30-second grace window, core holds its output instead of delivering stale results into Main, then confirms `cancelled`.

#### Day 2 23:10: Main Crashes and Recovers

The VM running Main reboots for a scheduled OS patch. The next morning, Jimin inspects the parent task state in the Ledger:

```sh
plugness ledger show orm-mig
```

```text
task       orm-mig   lead@orders   running (owner session s-lead, last event Day 2 23:09)
children   31 done · 3 running · 2 submitted (awaiting acceptance) · 1 cancelled · 3 queued
```

Every child module's exact state (`31 done`, `3 running`, `2 submitted`, `1 cancelled`, `3 queued`) is preserved in the Ledger rather than trapped in chat history. Jimin resumes Main:

```ts
// As a command: plugness run --resume s-lead
const session = await plugness.resume({ task_id: "orm-mig" });
```

Plugness finds the interrupted session, returns the task to the queue, and starts a new attempt from the saved conversation and Workcell (under `plugness serve`, this recovery happens automatically).

```text
[core]  resume orm-mig from ledger session s-lead (checkpoint Day 2 23:02, commit 8a1f3c0)
[core]  reconcile with runtime: s-mig-12 actually finished → submitted; s-mig-13, s-mig-14 alive
[core]  handle lead@orders → s-lead' (compare-and-set ok)
[core]  message from stale process (s-lead, pid 4410) rejected: not the current owner of lead@orders
```

Look at the last three lines: core reconciles live child workers (`s-mig-12` already finished and is marked `submitted`, while `s-mig-13` and `s-mig-14` stay alive), swaps `lead@orders` to `s-lead'` via compare-and-set, and immediately rejects a stray message from the old `pid 4410`—preventing split-brain Mains.

#### Day 3 02:15: Stopping a Spinning Implementer Overnight

```text
[s-mig-15] devtools.run_tests {path: tests/report_export}  (3rd identical call, diff unchanged for 2 turns)
[core]     no_progress detected → stop, orm-mig.22 requeued (retry 1/2)
```

On the third identical test call with no diff change across two turns, `no_progress` trips automatically while Jimin is asleep—stopping the loop and requeuing `orm-mig.22` within its retry cap instead of burning 40 turns overnight.

## 4. Incident-to-Control Summary

| Incident | Control | Effect |
| --- | --- | --- |
| Incident 1 (Compaction erases directives) | `control steer` + fixed-block reinjection | Keeps directives outside Working Context; reinjects on compaction |
| Incident 2 (Policy changes force restarts) | Live Config tighten at `P1` + Command Connector | Applies `deny` on the very next call without stopping sessions |
| Incident 3 (Silent permission relaxation) | Live Config Tighten-only tier (`PLG-9045`) | Blocks relaxation past startup; logs every revision in `live history` |
| Incident 4 (Unapproved model upgrades) | `change-class` + Human Attach (`P2`) | Queues approval before changing model/effort or budget |
| Incident 5 (Cancelled tasks deliver late) | `task cancel` (`cancelling` → `cancelled`) | Holds late tool output instead of delivering it to Main |
| Incident 6 (Resume loses state / split-brain) | Task Ledger + Session Volume + Handle CAS | Restores checkpoint state and rejects stale Main processes |
| Incident 7 (Overnight retry loops) | `no_progress: {same_call: 3, idle_turns: 2}` | Stops spinning workers automatically and requeues within limits |

---

**Next case:** [CS-F A Shared Multi-Team Agent Platform and Audit](cs-f-shared-platform-audit.md) covers Agent Domain, `Project.limits`, Agent Link and Hub, Action Trail, and Run Fingerprint.
