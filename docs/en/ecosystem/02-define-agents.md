# 2. Defining Agents

> Languages: **English** | [한국어](../../user/ecosystem/02-define-agents.md) | [简体中文](../../zh-CN/ecosystem/02-define-agents.md)

This chapter covers the features that define "which Agent works, where it works, and what tools it works with."

| Feature | One-Line Summary | Config Location |
|---|---|---|
| [Project](#21-project) | Project-wide defaults and ceilings | `plugness.yaml` |
| [Agent Domain](#22-agent-domain) | Top-level boundary for Agents, data, and records | `Project.spec.domains` |
| [Agent Blueprint](#23-agent-blueprint) | Template for an Agent role | `.plugness/blueprints/` |
| [Boot Brief](#24-boot-brief) | Goal, inputs, and completion criteria for this task | `.plugness/briefs/`, task files |
| [Agent Class](#25-agent-class) | Named bundle of model, reasoning effort, and max turns | `Project.spec.classes` |
| [Agent Instance](#26-agent-instance) | One execution started from a Blueprint and Brief | `plugness run`, library |
| [Workcell](#27-workcell) | Isolated working directory per Agent | `Project.spec.workcell`, `Blueprint.spec.fence.fs` |
| [Tool Port](#28-tool-port) | Complete list of tools an Agent may use | `Blueprint.spec.tools` |
| [Agent Handle](#29-agent-handle) | Stable name used by other Agents and humans to address this Agent | `Blueprint.spec.handle` |

The examples in this chapter form a single project: a backend repository where a **lead (Main Agent)** receives an issue and splits it between an **implementer** and a **reviewer**.

## 2.1 Project

There is exactly one Project, in `plugness.yaml`. It sets defaults shared by all Agents and ceilings that no Blueprint may exceed.

```yaml
# plugness.yaml
apiVersion: plugness/v1alpha1
kind: Project
metadata: {name: shop-backend}
spec:
  domains:
    - id: shop
  default_domain: shop
  workcell: {root: .workcells, mode: auto}
  classes:
    standard: {model: gpt-6.2-sol, effort: low, max_turns: 8}
    review:   {model: gpt-6.2-sol, effort: low, max_turns: 6}
    lead:     {model: gpt-6.2-sol, effort: high, max_turns: 20}
  requires:
    fence: L3
    hosts:
      codex: {min: 0.175.0}
  approvals: {timeout: 15m}
```

| Field | Required | Default | Meaning | Details |
|---|---|---|---|---|
| `domains` | ✔ | — | List of Domains | [2.2](#22-agent-domain) |
| `default_domain` | | The single Domain if only one exists | Default Domain for calls that omit it | [2.2](#22-agent-domain) |
| `classes` | ✔ | — | Named model presets | [2.5](#25-agent-class) |
| `workcell` | | `{root: .plugness/state/workcells, mode: auto}` | Working directory root and mode | [2.7](#27-workcell) |
| `requires` | | `{egress: L1}` | Project-wide minimum enforcement levels and host version ranges | [3.1](03-boundaries.md#31-enforcement-levels-l0l3) |
| `limits` | | None | Ceilings no Blueprint may exceed | [3.7](03-boundaries.md#37-projectlimits-organizational-baseline) |
| `approvals` | | `{timeout: 15m, grant_ttl: 10m, notify: stdout}` | Approval timeout and notification | [7.5](07-intervene-live.md#75-human-attach) |
| `control` | | All five commands, issuer `operator` | Allowed scope for live control commands | [7.4](07-intervene-live.md#74-agent-control) |
| `backends` | | Local implementations | External infrastructure adapters | [6.8](06-run-many-agents.md#68-backend) |
| `retention` | | Trail & Ledger 365d, sessions 30d, payload `redacted` | Record retention periods | [8.5](08-audit-and-recover.md#85-retention-period) |
| `hooks` | | `{timeout: 2s, observe_fail_open: false}` | Host hook timeouts | — |
| `include` | | — | Config files outside kind directories | [1.2](01-getting-started.md#12-project-file-layout) |

**Live mutability:** Most of Project is `immutable` (P4). Exceptions are Class model and effort (`approval`, P2), Class `max_turns` (`tighten-only`, P2), and approval timeouts (`free`, P1).

## 2.2 Agent Domain

**A Domain is the top-level boundary to which Agents, tools, data, and records belong.** Different Domains cannot access each other's data or Agents.

**When to split Domains.** Split by any unit whose data must not mix, such as teams, customers, or products. For a small project used by one team, a single Domain is enough.

```yaml
# plugness.yaml (excerpt)
spec:
  domains:
    - {id: payments, paths: [teams/payments]}
    - {id: support,  paths: [teams/support]}
```

```yaml
# Blueprint (excerpt)
spec:
  domains: [payments]
  handle: settlement@payments
```

**Behavior.**

- A session never starts without a Domain ID. In the CLI, pass `--domain ID` (if omitted, the project's default Domain is resolved). In Node, connect with `Plugness.open(root, {domain, executable})` or `{domain, endpoint, tokenPath}`. Because Node's standalone execution path passes the literal string `default` when `domain` is omitted, always specify the project Domain explicitly.
- Workcells, Trail records, Ledger rows, artifact keys, and Live Config files all carry a Domain ID. Writes without a Domain are rejected by the storage layer (`PLG-9022`).
- In every decision, the policy engine checks **"request Domain = target Domain" first**. If they differ, it denies immediately before evaluating any rules (`PLG-9009`).
- A Connector also belongs to a Domain. If its declaration file is inside the `paths` of one Domain, only Agents of that Domain can use it. A Connector that is in no Domain's `paths` is shared.
- Cross-Domain communication is allowed only along routes explicitly marked `cross_domain: true` in the Agent Hub routing table ([6.5](06-run-many-agents.md#65-agent-hub)).

**Rules.**

- `paths` are the repository paths belonging to the Domain. Default is `["."]`. Overlapping paths between two Domains are an error (`PLG-6011`).

**Live mutability:** `immutable`.

## 2.3 Agent Blueprint

**A Blueprint is a template for an Agent role.** It defines purpose, instructions, model class, tools, boundaries, rules, and completion criteria. A Blueprint defines "what kind of Agent this is"; the [Boot Brief](#24-boot-brief) defines "what it is doing this time."

```yaml
# .plugness/blueprints/implementer.yaml
apiVersion: plugness/v1alpha1
kind: Blueprint
metadata: {name: implementer}
spec:
  purpose: Modify source files inside the assigned Workcell.
  instructions: |-
    Work only in the assigned Workcell. Modify src files only.
    Never modify tests to obtain a passing result.
  handle: implementer@shop
  class: standard
  domains: [shop]
  tools: [Read, apply_patch]
  fence: {fs: workcell, net: off, shell: off}
  web: off
  policy: [code-policy]
  shield: [code-shield]
  check: code-check
```

### Field Map

| Group | Fields | Defaults | Covered In |
|---|---|---|---|
| Identity | `purpose`, `instructions`, `handle`, `domains` | — | This chapter |
| Capability | `class` | `standard` | [2.5](#25-agent-class) |
| Tools | `tools`, `secrets` | — | [2.8](#28-tool-port), [3.6](03-boundaries.md#36-credential-broker) |
| Boundaries | `fence`, `web`, `egress`, `requires`, `on_unavailable` | `fence: {fs: workcell, net: off, shell: off}`, `web: off`, `on_unavailable: reject_assignment` | [Chapter 3](03-boundaries.md), [Chapter 4](04-connect-outside.md) |
| Enforcement | `policy`, `shield` | `shield: [shield-basic]` | [Chapter 3](03-boundaries.md) |
| Information | `knowledge`, `cache`, `shared` | — | [Chapter 4](04-connect-outside.md), [5.8](05-delegate-and-collect.md#58-shared-workspace) |
| Collaboration | `delegate`, `links` | `delegate: []`, `links: {allow: [], max_depth: 2}` | [5.1](05-delegate-and-collect.md#51-dispatch-table), [6.4](06-run-many-agents.md#64-agent-link) |
| Results | `check`, `budget` | — | [5.3](05-delegate-and-collect.md#53-output-check), [6.6](06-run-many-agents.md#66-budget-guard) |

### Writing Instructions

- Put role-level behavioral principles in `instructions`. Put task-specific details (issue number, base commit) in the Brief.
- Long instructions can be split out with `instructions: file://prompts/implementer.md`. Only files inside the project root are read.
- Do not put values that change per run (timestamps, random numbers, session IDs) in `instructions`. Changing the fixed prefix breaks prompt caching (`PLG-6030`).
- **Prohibition sentences are not controls.** "Never modify tests" is guidance for the model. To actually block it, use Output Shield's `allowed_paths` or Policy.

### Behavior

- When a session starts, the hashes of the Blueprint and merged configuration are recorded in the Run Fingerprint. That hash is the session's identity.
- On Claude Code, the configuration load scope is explicitly restricted to block user-local settings. On Codex, a session-specific `config.toml` and `AGENTS.md` are generated. User-global settings are never used.
- On resume, the Blueprint hash is recomputed; if it differs, resume is rejected (`PLG-9067`).

**Live mutability:** Blueprint itself is `immutable`. The only items changeable at runtime are `class` (`approval`), `web: on → off`, `delegate`, and `links` (`tighten-only`).

## 2.4 Boot Brief

**A Brief is the task information injected once at session start.** It captures the goal, inputs, and acceptance criteria in a fixed structure. The "delegation contract" a Main Agent uses to assign work to a Sub-agent is rendered as a Brief.

**Why keep it separate.** Task conditions given in conversation can be lost during context compaction. A Brief is stored in files and session records, and is reinjected after compaction ([5.6](05-delegate-and-collect.md#56-working-context)).

### Templates and Values

Briefs are used in two forms: a **template** defines the structure, and a **task file** supplies the values for this run.

```yaml
# .plugness/briefs/bugfix.yaml — template
apiVersion: plugness/v1alpha1
kind: Brief
metadata: {name: bugfix}
spec:
  template: |-
    Issue: {{issue}}
    Goal: {{goal}}
    Base: {{base_commit}}
    Acceptance: {{#each done_criteria}}{{this}}; {{/each}}
  required: [task_id, issue, goal, base_commit, done_criteria]
  types: {done_criteria: list}
```

```yaml
# tasks/shipping-fee.yaml — values for this task
apiVersion: plugness/v1alpha1
kind: Brief
metadata: {name: shipping-fee}
spec:
  from: bugfix
  values:
    task_id: shop-412
    issue: "Shipping fee is charged three times when ordering three items"
    goal: Charge the shipping fee once per order.
    base_commit: 3f9c2e1
    done_criteria: [All regression tests pass, Only src files change]
```

```sh
plugness run implementer --brief tasks/shipping-fee.yaml --host codex
```

| Field | Meaning |
|---|---|
| `template` | Body with variable placeholders (`{{name}}`). Use `{{#each}}` to expand lists |
| `required` / `optional` | Required and optional variables. Missing a required variable prevents the session from starting |
| `types` | Variable types (`list`, etc.) |
| `from` | Template name used by a task file |
| `values` | Variable values for this task |
| `references` | Reference materials passed along with the task |

**Rules.**

- `task_id`, `goal`, `done_criteria`, and `base_commit` are core fields of a delegation contract. Include them in the template's `required` list.
- Using a variable in `template` without declaring it in `required` or `optional` is an error (`PLG-6017`).
- The rendered Brief is saved in the session log and in `.plugness/state/`, so you can always inspect the exact instructions an Agent received.

**Live mutability:** `immutable`. To change the goal, start a new session. To add mid-run guidance without altering the Brief, attach it via Steering ([7.4](07-intervene-live.md#74-agent-control)).

## 2.5 Agent Class

**A Class is a named preset bundling model, reasoning effort, and maximum turns.** Blueprints reference a Class name rather than naming a model directly.

```yaml
# plugness.yaml (excerpt)
spec:
  classes:
    standard: {model: gpt-6.2-sol, effort: low, max_turns: 8}
    strong:   {model: gpt-6.2-sol, effort: high, max_turns: 30}
    lead:     {model: gpt-6.2-sol, effort: high, max_turns: 20}
```

**Why bundle into Classes.**

- Switching models does not require editing every Blueprint one by one.
- Cost and capability tiers are visible by name, so you can say "this task needs `strong`."
- Mid-run upgrades to a higher tier can be gated behind an approval flow.

**Behavior.**

- Plugness counts `max_turns` itself, independently of host SDK options. Once the limit is reached, no further turns start.
- If a Blueprint uses a Budget and its Class's model is missing from the Budget's pricing table, validation fails (`PLG-6016`), because cost cannot be computed for an unpriced model.

**Live mutability.**

| Item | Tier | Reflection | Method |
|---|---|---|---|
| Model, `effort` | `approval` | P2 | `plugness control change-class SESSION strong` → approve |
| `max_turns` | `tighten-only` | P2 | Live Config |

## 2.6 Agent Instance

**An Instance is one actual execution started from a Blueprint and a Brief.** Both Main Agents and Sub-agents are Instances. The difference in role comes from the tools Plugness attaches ([2.8](#28-tool-port)).

**How to start.**

```sh
plugness run implementer --brief tasks/shipping-fee.yaml --host codex
```

```ts
import { Plugness } from "plugness";

const plugness = await Plugness.open(".", {
  domain: "shop", executable: process.env.PLUGNESS_EXECUTABLE,
}); // Set PLUGNESS_EXECUTABLE to the absolute path of the bundle executable.
const session = await plugness.run({
  blueprint: "implementer",
  brief: { from: "bugfix", values: { task_id: "shop-412", /* ... */ } },
  host: "codex",
});
```

`run()` returns as soon as the session has started. It does not wait for the result. If you omit `executable`, the executable included in the package is used. To connect to an existing daemon, specify `endpoint` and `tokenPath` instead of `executable`. When finished with the library, call `await plugness.close()` to clean up the connection. Continue an interrupted session with `plugness run --resume` or `plugness.resume()` ([8.6](08-audit-and-recover.md#86-resuming-after-interruption)).

**What Plugness does at startup.**

1. Verifies the Domain, Blueprint, Brief, and snapshot.
2. Measures the host's enforcement level and compares it against the Blueprint's `requires`. If lower, refuses to start.
3. Computes and records the Run Fingerprint ([8.2](08-audit-and-recover.md#82-run-fingerprint)).
4. Claims the task in the Ledger and creates the Workcell.
5. Compares the actually loaded tool list against the Blueprint; aborts if they differ.
6. Injects the Brief and starts the turn loop.

**Instances are non-deterministic.** Given identical inputs, model outputs vary. What Plugness pins are the inputs (Fingerprint), boundaries (Fence, Policy), and checks (Output Check). The guarantee is not "always the same output," but "always an output within the same boundaries."

**Live mutability:** Execution state is changed only through Agent Control ([7.4](07-intervene-live.md#74-agent-control)).

## 2.7 Workcell

**A Workcell is a dedicated working directory where one Agent reads and writes files.** Multiple Agents can work on the same repository concurrently without mixing file edits.

```yaml
# plugness.yaml (excerpt)
spec:
  workcell: {root: .workcells, mode: auto}
```

```yaml
# Blueprint (excerpt)
spec:
  fence: {fs: workcell}
```

**Behavior.**

- The path is fixed to `{root}/{domain}/{task_id}`. If `root` is inside the project, add it to `.gitignore`.
- `mode: auto` uses a git worktree if the target is a git repository, or a directory copy otherwise. The mode used is recorded in the Run Fingerprint. You can also choose directly with `mode: worktree` or `mode: copy`. A git worktree needs git 2.45.1 or later.
- `copy` copies the current files of the project folder. It does not copy `.git`, `.plugness/state`, or `.plugness/generated/bin`. It does copy files matched by `.gitignore`. If the files exceed 64 MiB in total, or a path is longer than 240 characters, the session does not start and Plugness reports the reason. The copy has only a repository for checkpoints, so `git log` does not show earlier history. The files at session start are the first commit, and each step adds one, so `git status` and `git diff` show only what changed after the last commit.
- The base commit comes from the Brief's `base_commit`.
- When a session ends, Plugness **saves the diff to the Artifact Store first**, and only then deletes the Workcell. Because this order is fixed, outputs are never lost during cleanup. If saving fails, the Workcell is kept (`PLG-9063`).

**Relationship with `fence.fs`.**

| `fence.fs` | Meaning |
|---|---|
| `workcell` (default) | Read and write only inside its own Workcell |
| `read_only` | Cannot use write tools. Listing a write tool in `tools` is an error (`PLG-6001`) |
| `paths` | Only paths listed in `fence.paths`. Paths outside the project root or shared path are an error (`PLG-6026`) |

**Live mutability:** `immutable`, including both the path and the base commit.

> **Caution.** Do not manually delete active Workcells, SQLite databases, or lock files. For recovery after a crash, follow [8.6](08-audit-and-recover.md#86-resuming-after-interruption).

## 2.8 Tool Port

**The Tool Port is the sole interface through which an Agent interacts with the outside world.** Anything not listed here cannot be used.

```yaml
spec:
  tools: [Read, apply_patch, orders.get_order]
```

### Allowed Names

| Kind | Format | Examples |
|---|---|---|
| Host built-in tools | Host's tool name | Claude Code: `Read`, `Write`, `Edit`, `MultiEdit`, `Grep`, `Glob`, `Bash`, `WebFetch`, `NotebookEdit` / Codex: `Read`, `Write`, `Edit`, `apply_patch`, `Grep`, `Glob`, `PowerShell`, `cmd`, `WebFetch` |
| Connector tools | `<connector>.<tool>` | `orders.get_order`, `devtools.run_tests` |

- Wildcards are not allowed (`PLG-6002`). List each tool explicitly.
- `validate` checks names against the union of all hosts' tool lists; `plan` and `apply` re-check against the chosen host's list. For example, `Bash` exists on Claude Code but not on Codex.
- To include a shell tool (`Bash`, `PowerShell`, `cmd`), you must enable `fence.shell` (`PLG-6012`). When you need per-argument control, expose only the required commands through a Command Connector instead of a shell ([4.3](04-connect-outside.md#43-private-connector)).

### Tools Automatically Provided by Plugness

Do not list tools starting with `plugness_` in `tools`. Plugness attaches them based on role and configuration; listing them manually is an error.

| Tool | Recipient | Condition | Purpose |
|---|---|---|---|
| `plugness_read` | All | Always | Query configuration via Reader |
| `plugness_status` | All | Always | Query own task status |
| `plugness_hub_send` | All | Always | Send a message through Hub |
| `plugness_report_done` | Sub-agent | Session bound to a task | Report completion → trigger Output Check |
| `plugness_knowledge_search` | All | `knowledge` configured | Search internal knowledge |
| `plugness_note_append` | All | `shared` configured | Append to shared notes |
| `plugness_delegate` | Main Agent | Has `delegate` table | Delegate a subtask |
| `plugness_collect` | Main Agent | 〃 | Collect results |
| `plugness_accept` | Main Agent | 〃 | Accept results |
| `plugness_request_changes` | Main Agent | 〃 | Request changes |
| `plugness_cancel` | Main Agent | 〃 | Cancel a subtask |
| `plugness_control` | Main Agent | 〃 | Pause, resume, and instruct child sessions ([7.4](07-intervene-live.md#74-agent-control)) |
| `plugness_link` | All | Has `links.allow` | Call another Agent and get its answer ([6.4](06-run-many-agents.md#64-agent-link)) |

**Behavior.**

- Immediately after session start, Plugness compares the tool list actually loaded in the host against the computed list. If they differ, it aborts the session.
- If `Project.spec.limits.tools` is set, tools in Blueprints and delegation tables must be a subset of it (`PLG-5101`).
- Calling a tool outside the Tool Port is denied with `PLG-9016`.

**Live mutability:** The tool list is `immutable`. To disable a specific tool mid-run, tighten Action Policy ([3.3](03-boundaries.md#33-action-policy)).

## 2.9 Agent Handle

**A Handle is the stable name used by other Agents, humans, and external systems to address this Agent.** Its format is `name@domain`.

```yaml
spec:
  handle: reviewer@shop
```

**Why it is needed.** Session IDs change on every restart. If another Agent addresses a session ID, contact breaks on restart. A Handle never changes; only the session it points to changes.

**Behavior.**

- The mapping from Handle to current session is stored in the Ledger. Updates use compare-and-set: if two processes try to update it concurrently, only one succeeds (exceeding retry limit produces `PLG-9024`).
- Two Blueprints using the same Handle, or a Handle whose Domain is not in the Blueprint's `domains`, is an error (`PLG-6015`).
- Attempting to attach another session to a Handle that already has an active session is rejected (`PLG-9025`). Messages sent to an unknown Handle fail with `PLG-9026`.

**Live mutability:** `immutable`. The mapping updated when sessions swap is Ledger data, not configuration.
