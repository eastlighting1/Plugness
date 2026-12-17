# 2. Defining Agents

> Languages: **English** | [한국어](../../user/ecosystem/02-define-agents.md) | [简体中文](../../zh-CN/ecosystem/02-define-agents.md)

This chapter covers the nine building blocks that define which Agent works, where it works, and what tools it uses. [Project](#21-project) in `plugness.yaml` establishes project-wide boundaries ([Agent Domain](#22-agent-domain)), model presets ([Agent Class](#25-agent-class)), and workspace policy ([Workcell](#27-workcell)). A reusable [Agent Blueprint](#23-agent-blueprint) combines with a per-task [Boot Brief](#24-boot-brief) to launch an [Agent Instance](#26-agent-instance), which interacts with the outside world exclusively through its [Tool Port](#28-tool-port) and is addressed by its stable [Agent Handle](#29-agent-handle).

```mermaid
flowchart TD
    PJ["Project (plugness.yaml)"] --> DM["Agent Domain (Top Boundary)"]
    PJ --> CL["Agent Class (Model, Effort, Max Turns)"]
    PJ --> WC_CFG["Workcell Policy (root & mode)"]
    BP["Agent Blueprint (Role Template)"] --> INST["Agent Instance (Single Run)"]
    BR["Boot Brief (Task Goal & Inputs)"] --> INST
    CL --> BP
    DM --> BP
    INST --> WC["Workcell (Isolated Directory)"]
    INST --> TP["Tool Port (Allowed Tools)"]
    INST --> HD["Agent Handle (name@domain)"]
```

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

Two fields in `Project.spec` are required: `domains` ([2.2](#22-agent-domain)) and named model presets in `classes` ([2.5](#25-agent-class)). When a call omits a Domain, `default_domain` supplies it (defaulting to the sole Domain when only one exists). Working directory placement and mode are governed by `workcell` ([2.7](#27-workcell), default `{root: .plugness/state/workcells, mode: auto}`). Minimum enforcement levels and host version ranges live in `requires` ([3.1](03-boundaries.md#31-enforcement-levels-l0l3), default `{egress: L1}`), while organizational ceilings that no Blueprint may surpass go in `limits` ([3.7](03-boundaries.md#37-projectlimits-organizational-baseline), none by default).

Operational and lifecycle settings also live on Project. `approvals` ([7.5](07-intervene-live.md#75-human-attach)) sets approval timeouts and notifications (default `{timeout: 15m, grant_ttl: 10m, notify: stdout}`), and `control` ([7.4](07-intervene-live.md#74-agent-control)) scopes live control commands (default all five commands, issuer `operator`). External infrastructure adapters are configured in `backends` ([6.8](06-run-many-agents.md#68-backend), local implementations by default), and `retention` ([8.5](08-audit-and-recover.md#85-retention-period)) sets record retention periods (Trail and Ledger 365 days, sessions 30 days, payload `redacted`). Finally, `hooks` configures host hook timeouts (default `{timeout: 2s, observe_fail_open: false}`), and `include` loads config files outside the standard kind directories ([1.2](01-getting-started.md#12-project-file-layout)).

**Live mutability:** Most of Project is `immutable` (P4). Exceptions are Class model and effort (`approval`, P2), Class `max_turns` (`tighten-only`, P2), and approval timeouts (`free`, P1).

## 2.2 Agent Domain

**A Domain is the top-level boundary to which Agents, tools, data, and records belong.** Different Domains cannot access each other's data or Agents. Split Domains by any unit whose data must not mix, such as teams, customers, or products; for a small project used by one team, a single Domain is enough.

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

A session never starts without a Domain ID. In the CLI, pass `--domain ID` (if omitted, the project's default Domain is resolved). In Node, connect with `Plugness.open(root, {domain, executable})` or `{domain, endpoint, tokenPath}`; because Node's standalone execution path passes the literal string `default` when `domain` is omitted, always specify the project Domain explicitly. Workcells, Trail records, Ledger rows, artifact keys, and Live Config files all carry a Domain ID, and writes without a Domain are rejected by the storage layer (`PLG-9022`).

In every decision, the policy engine checks **"request Domain = target Domain" first**, denying immediately before evaluating any rules if they differ (`PLG-9009`). Connectors also belong to a Domain: if a Connector declaration file sits inside one Domain's `paths`, only Agents of that Domain can use it, whereas a Connector outside all Domain `paths` is shared. Cross-Domain communication is allowed only along routes explicitly marked `cross_domain: true` in the Agent Hub routing table ([6.5](06-run-many-agents.md#65-agent-hub)). A Domain's `paths` default to `["."]`, and overlapping paths between two Domains trigger a validation error (`PLG-6011`).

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
| Identity | `purpose`, `instructions`, `handle`, `domains` | None | This chapter |
| Capability | `class` | `standard` | [2.5](#25-agent-class) |
| Tools | `tools`, `secrets` | None | [2.8](#28-tool-port), [3.6](03-boundaries.md#36-credential-broker) |
| Boundaries | `fence`, `web`, `egress`, `requires`, `on_unavailable` | `fence: {fs: workcell, net: off, shell: off}`, `web: off`, `on_unavailable: reject_assignment` | [Chapter 3](03-boundaries.md), [Chapter 4](04-connect-outside.md) |
| Enforcement | `policy`, `shield` | `shield: [shield-basic]` | [Chapter 3](03-boundaries.md) |
| Information | `knowledge`, `cache`, `shared` | None | [Chapter 4](04-connect-outside.md), [5.8](05-delegate-and-collect.md#58-shared-workspace) |
| Collaboration | `delegate`, `links` | `delegate: []`, `links: {allow: [], max_depth: 2}` | [5.1](05-delegate-and-collect.md#51-dispatch-table), [6.4](06-run-many-agents.md#64-agent-link) |
| Results | `check`, `budget` | None | [5.3](05-delegate-and-collect.md#53-output-check), [6.6](06-run-many-agents.md#66-budget-guard) |

### Writing Instructions and Behavior

Put role-level behavioral principles in `instructions`, and keep task-specific details (issue number, base commit) in the Brief. Long instructions can be moved to a file inside the project root via `instructions: file://prompts/implementer.md`. Avoid dynamic values such as timestamps, random numbers, or session IDs in `instructions`, because mutating the fixed prefix breaks prompt caching (`PLG-6030`). Remember that prohibition sentences like "Never modify tests" are guidance, not enforcement; to actually block edits, use Output Shield's `allowed_paths` or Policy.

When a session starts, the hashes of the Blueprint and merged configuration are recorded in the Run Fingerprint as the session's identity. On Claude Code, the configuration load scope is restricted to block user-local settings; on Codex, a session-specific `config.toml` and `AGENTS.md` are generated so user-global settings are never used. On resume, Plugness recomputes the Blueprint hash and rejects resumption if it differs (`PLG-9067`).

**Live mutability:** Blueprint itself is `immutable`. The only items changeable at runtime are `class` (`approval`), `web: on → off`, `delegate`, and `links` (`tighten-only`).

## 2.4 Boot Brief

**A Brief is the task information injected once at session start.** It captures the goal, inputs, and acceptance criteria in a fixed structure. The "delegation contract" a Main Agent uses to assign work to a Sub-agent is rendered as a Brief. Unlike task conditions given in conversation, which can be lost during context compaction, a Brief is stored in files and session records and reinjected after compaction ([5.6](05-delegate-and-collect.md#56-working-context)).

### Templates and Values

Briefs come in two forms: a **template** defines the structure, and a **task file** supplies the values for this run.

```yaml
# .plugness/briefs/bugfix.yaml (template)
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
# tasks/shipping-fee.yaml (values for this task)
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

In a template, `template` holds the body with `{{name}}` placeholders and `{{#each}}` list expansions, `required` and `optional` declare required and optional variables, and `types` specifies variable types such as `list`. In a task file, `from` selects the template, `values` supplies the values for this run, and `references` attaches reference materials. Missing any required variable prevents the session from starting.

Include `task_id`, `goal`, `done_criteria`, and `base_commit` in the template's `required` list because they form the core of a delegation contract. Referencing an undeclared variable in `template` is a validation error (`PLG-6017`). The rendered Brief is persisted in the session log and `.plugness/state/`, allowing you to inspect the exact instructions an Agent received later.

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

Grouping settings into Classes lets you switch models without editing every Blueprint individually, makes cost and capability tiers explicit by name ("this task needs `strong`"), and lets you gate mid-run tier upgrades behind an approval workflow.

Plugness counts `max_turns` itself independently of host SDK options, stopping before another turn starts once the limit is reached. If a Blueprint uses a Budget and its Class's model is missing from the Budget's pricing table, validation fails (`PLG-6016`) because cost cannot be computed for an unpriced model.

**Live mutability:** Model and `effort` are `approval` (P2), changed via `plugness control change-class SESSION strong` followed by approval. `max_turns` is `tighten-only` (P2), lowered through Live Config.

## 2.6 Agent Instance

**An Instance is one actual execution started from a Blueprint and a Brief.** Both Main Agents and Sub-agents are Instances; the difference in role comes from the tools Plugness attaches ([2.8](#28-tool-port)).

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

`run()` returns as soon as the session starts without waiting for the result. Omitting `executable` uses the binary bundled with the package; to connect to an existing daemon, pass `endpoint` and `tokenPath` instead. Call `await plugness.close()` when finished with the library, and continue an interrupted session with `plugness run --resume` or `plugness.resume()` ([8.6](08-audit-and-recover.md#86-resuming-after-interruption)).

At startup, Plugness executes a strict six-step sequence before entering the turn loop:

```mermaid
flowchart LR
    S1["1. Verify Snapshot & Brief"] --> S2["2. Probe Host vs requires"]
    S2 --> S3["3. Record Run Fingerprint"]
    S3 --> S4["4. Claim Task & Create Workcell"]
    S4 --> S5["5. Verify Loaded Tools"]
    S5 --> S6["6. Inject Brief & Start Turns"]
```

If the measured host enforcement level is below the Blueprint's `requires`, startup is refused; if the actually loaded tool list differs from the Blueprint, the session aborts immediately. **Instances are non-deterministic**: given identical inputs, model outputs vary. Plugness pins the inputs (Fingerprint), boundaries (Fence, Policy), and checks (Output Check), guaranteeing not "always the same output" but "always an output within the same boundaries."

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

The Workcell path is fixed to `{root}/{domain}/{task_id}`; if `root` lives inside the project, add it to `.gitignore`. `mode: auto` chooses a git worktree (requiring git 2.45.1 or later) when targeting a git repository, or a directory copy otherwise, recording the chosen mode in the Run Fingerprint. You can also force `mode: worktree` or `mode: copy`.

In `copy` mode, Plugness copies the current project files while excluding `.git`, `.plugness/state`, and `.plugness/generated/bin` (files matched by `.gitignore` are copied). If total size exceeds 64 MiB or any path exceeds 240 characters, startup is refused with an explanation. Because the copy holds only a checkpoint repository, `git log` does not show prior history; the starting files form the first commit and each step adds a commit, so `git status` and `git diff` reflect only changes since the last commit. The base commit comes from the Brief's `base_commit`. When a session ends, Plugness **saves the diff to the Artifact Store first** and only then removes the Workcell, ensuring outputs are never lost during cleanup; if saving fails, the Workcell is preserved (`PLG-9063`).

Filesystem scope is controlled by `fence.fs`. The default `workcell` restricts reads and writes to the Agent's own Workcell. `read_only` forbids write tools altogether (listing a write tool in `tools` causes `PLG-6001`). `paths` allows access only to paths listed in `fence.paths`, and listing paths outside the project root or shared path triggers `PLG-6026`.

**Live mutability:** `immutable`, including both the path and the base commit.

> **Caution.** Do not manually delete active Workcells, SQLite databases, or lock files. For recovery after a crash, follow [8.6](08-audit-and-recover.md#86-resuming-after-interruption).

## 2.8 Tool Port

**The Tool Port is the sole interface through which an Agent interacts with the outside world.** Anything not listed here cannot be used.

```yaml
spec:
  tools: [Read, apply_patch, orders.get_order]
```

`tools` accepts host built-in tool names and Connector tools formatted as `<connector>.<tool>` (such as `orders.get_order` or `devtools.run_tests`). Built-in lists differ by host: Claude Code offers `Read`, `Write`, `Edit`, `MultiEdit`, `Grep`, `Glob`, `Bash`, `WebFetch`, and `NotebookEdit`, while Codex offers `Read`, `Write`, `Edit`, `apply_patch`, `Grep`, `Glob`, `PowerShell`, `cmd`, and `WebFetch`. Wildcards are forbidden (`PLG-6002`), so list every tool explicitly. `validate` checks against the union of all hosts, and `plan` and `apply` re-check against the selected host. Listing a shell tool (`Bash`, `PowerShell`, `cmd`) requires enabling `fence.shell` (`PLG-6012`); when you need per-argument control, expose only the needed commands via a Command Connector instead of a shell ([4.3](04-connect-outside.md#43-private-connector)).

### Tools Automatically Provided by Plugness

Do not list tools starting with `plugness_` in `tools`. Plugness attaches them based on role and configuration; listing them manually is an error.

| Tool | Recipient | Condition | Purpose |
|---|---|---|---|
| `plugness_read` | All | Always | Query configuration via Reader |
| `plugness_status` | All | Always | Query own task status |
| `plugness_hub_send` | All | Always | Send a message through Hub |
| `plugness_report_done` | Sub-agent | Session bound to a task | Report completion and trigger Output Check |
| `plugness_knowledge_search` | All | `knowledge` configured | Search internal knowledge |
| `plugness_note_append` | All | `shared` configured | Append to shared notes |
| `plugness_delegate` | Main Agent | Has `delegate` table | Delegate a subtask |
| `plugness_collect` | Main Agent | Has `delegate` table | Collect results |
| `plugness_accept` | Main Agent | Has `delegate` table | Accept results |
| `plugness_request_changes` | Main Agent | Has `delegate` table | Request changes |
| `plugness_cancel` | Main Agent | Has `delegate` table | Cancel a subtask |
| `plugness_control` | Main Agent | Has `delegate` table | Pause, resume, and instruct child sessions ([7.4](07-intervene-live.md#74-agent-control)) |
| `plugness_link` | All | Has `links.allow` | Call another Agent and get its answer ([6.4](06-run-many-agents.md#64-agent-link)) |

Immediately after session start, Plugness compares the tool list actually loaded in the host against the computed list and aborts if they differ. If `Project.spec.limits.tools` is set, tools in Blueprints and delegation tables must be a subset of it (`PLG-5101`). Calling a tool outside the Tool Port is denied with `PLG-9016`.

**Live mutability:** The tool list is `immutable`. To disable a specific tool mid-run, tighten Action Policy ([3.3](03-boundaries.md#33-action-policy)).

## 2.9 Agent Handle

**A Handle is the stable name used by other Agents, humans, and external systems to address this Agent.** Its format is `name@domain`.

```yaml
spec:
  handle: reviewer@shop
```

Because session IDs change on every restart, addressing an Agent by session ID breaks contact whenever it restarts. A Handle stays constant while only the active session it points to changes.

The Handle-to-session mapping is stored in the Ledger and updated with compare-and-set semantics, so if two processes race to update it, only one succeeds (exceeding the retry limit produces `PLG-9024`). Two Blueprints sharing a Handle, or a Handle whose Domain is not in the Blueprint's `domains`, is an error (`PLG-6015`). Attaching a new session to a Handle that already has an active session is rejected (`PLG-9025`), and messages sent to an unknown Handle fail with `PLG-9026`.

**Live mutability:** `immutable`. The mapping updated when sessions swap is Ledger data, not configuration.
