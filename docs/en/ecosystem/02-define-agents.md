# 2. Defining Agents

> Languages: **English** | [한국어](../../user/ecosystem/02-define-agents.md) | [简体中文](../../zh-CN/ecosystem/02-define-agents.md)

This chapter covers the nine building blocks that define which Agent works, where it works, and what tools it uses. Project in `plugness.yaml` establishes project-wide boundaries, model presets, and workspace policy; a reusable Blueprint combines with a per-task Boot Brief to launch an Agent Instance that acts through its Tool Port and is addressed by its Agent Handle.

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

The examples in this chapter form a single backend project where a **lead** (Main Agent) receives an issue and splits it between an **implementer** and a **reviewer**.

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

Project fields fall into two groups:

- Core structure and boundaries
  - `domains` (required): Top-level isolation boundaries. If `default_domain` is omitted and only one Domain exists, it becomes the default automatically.
  - `classes` (required): Named model presets.
  - `workcell`: Working directory root and mode (default `{root: .plugness/state/workcells, mode: auto}`).
  - `requires` and `limits`: Project-wide minimum enforcement levels and host version ranges (`requires`, default `{egress: L1}`), plus organizational ceilings no Blueprint may exceed (`limits`, empty by default).
  - `include`: Additional configuration files or folders outside the standard kind directories.
- Operations and lifecycle control
  - `approvals`: Approval timeouts and notifications (default `{timeout: 15m, grant_ttl: 10m, notify: stdout}`).
  - `control`: Allowed live control commands and issuers (default all five commands, issuer `operator`).
  - `backends`: External infrastructure adapters (local implementations by default).
  - `retention`: Record retention periods (default Trail and Ledger 365 days, sessions 30 days, payload `redacted`).
  - `hooks`: Host hook timeouts (default `{timeout: 2s, observe_fail_open: false}`).

**Live mutability:** Most of Project is `immutable` (P4). Exceptions are Class model and `effort` (`approval`, P2), Class `max_turns` (`tighten-only`, P2), and approval timeouts (`free`, P1).

## 2.2 Agent Domain

**A Domain is the top-level boundary to which Agents, tools, data, and records belong.** Different Domains cannot access each other's data or Agents. Split Domains by any unit whose data must not mix (teams, customers, products); for a small single-team project, one Domain is enough.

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

A session never starts without a Domain ID. In the CLI, pass `--domain ID` (omitting it resolves the project's default Domain). In Node, connect with `Plugness.open(root, {domain, executable})` or `{domain, endpoint, tokenPath}`; because Node's standalone path passes `"default"` when `domain` is omitted, always specify the project Domain explicitly. Workcells, Trail records, Ledger rows, artifact keys, and Live Config files all carry a Domain ID, and writes without one are rejected with `PLG-9022`.

In every decision, the policy engine checks **"request Domain = target Domain" first**, denying immediately with `PLG-9009` if they differ. Connectors declared inside one Domain's `paths` are usable only by that Domain's Agents, while Connectors outside all Domain `paths` are shared. Cross-Domain communication is allowed only on routes explicitly marked `cross_domain: true` in Agent Hub, and overlapping Domain `paths` (default `["."]`) trigger `PLG-6011`.

**Live mutability:** `immutable`.

## 2.3 Agent Blueprint

**A Blueprint is a template for an Agent role.** It defines purpose, instructions, model class, tools, boundaries, rules, and completion criteria. A Blueprint defines what kind of Agent this is; the Boot Brief defines what it is doing this time.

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

This Blueprint refers to three resources defined in later chapters: `code-policy` and `code-shield` ([Chapter 3](03-boundaries.md)) and `code-check` ([Chapter 5](05-delegate-and-collect.md)). Create them before running `validate` or `run`; until then both stop with `PLG-4001`.

### Field Map

| Group | Fields | Defaults |
|---|---|---|
| Identity & capability | `purpose`, `instructions`, `handle`, `domains`, `class` | `class: standard` |
| Tools & secrets | `tools`, `secrets` | None |
| Boundaries | `fence`, `web`, `egress`, `requires`, `on_unavailable` | `fence: {fs: workcell, net: off, shell: off}`, `web: off`, `on_unavailable: reject_assignment` |
| Enforcement | `policy`, `shield` | `shield: [shield-basic]` |
| Information & results | `knowledge`, `cache`, `shared`, `check`, `budget` | None |
| Collaboration | `delegate`, `links` | `delegate: []`, `links: {allow: [], max_depth: 2}` |

### Writing Instructions and Behavior

Put role-level principles in `instructions`, and keep task-specific details (issue number, base commit) in the Brief. Long instructions can live in a separate file inside the project root via `instructions: file://prompts/implementer.md`.

Do not put dynamic values such as timestamps, random numbers, or session IDs in `instructions`: they change the fixed prefix and break prompt caching. A date with a time, a UUID, or a Plugness session ID in `instructions` fails validation with `PLG-6030`. Remember that prohibition sentences like "Never modify tests" are guidance, not enforcement; use Output Shield's `allowed_paths` or Policy to actually block edits.

At startup, the hashes of the Blueprint and merged configuration are recorded in the Run Fingerprint. On Claude Code, user-local settings are blocked; on Codex, a session-specific `config.toml` and `AGENTS.md` are generated so user-global settings are never read. On resume, Plugness recomputes the Blueprint hash and rejects resumption with `PLG-9067` if it differs.

**Live mutability:** Blueprint itself is `immutable`. The only runtime-changeable items are `class` (`approval`), `web: on → off`, `delegate`, and `links` (`tighten-only`).

## 2.4 Boot Brief

**A Brief is the task information injected once at session start.** It captures the goal, inputs, and acceptance criteria in a fixed structure, and a Main Agent's delegation contract is rendered as a Brief. Unlike conversational instructions that can vanish during context compaction, a Brief is persisted and reinjected after compaction.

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
    base_commit: 3f9c2e1d8b7a6c5e4f3021a9b8c7d6e5f4a3b2c1  # full 40-character hash (git rev-parse HEAD)
    done_criteria: [All regression tests pass, Only src files change]
```

```sh
plugness run implementer --brief tasks/shipping-fee.yaml --host codex
```

In a template, `template` holds the body with `{{name}}` placeholders and `{{#each}}` list expansions, `required` and `optional` declare variables, and `types` specifies types such as `list`. In a task file, `from` selects the template, `values` supplies values, and `references` attaches reference materials. Missing any required variable prevents startup.

Include `task_id`, `goal`, `done_criteria`, and `base_commit` in `required` because they form the core of a delegation contract. Referencing an undeclared variable raises `PLG-6017`. The rendered Brief is persisted in the session log and `.plugness/state/` so you can inspect the exact instructions an Agent received later.

**Live mutability:** `immutable`. Start a new session to change the goal, or attach mid-run guidance via Steering in Chapter 7.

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

Grouping settings into Classes lets you swap models without editing every Blueprint, makes cost and capability tiers explicit by name, and lets you gate mid-run upgrades behind human approval.

Plugness counts `max_turns` independently of host SDK options and stops before starting another turn once the limit is reached. If a Blueprint uses a Budget and its Class model is missing from the Budget's pricing table, validation fails with `PLG-6016`.

**Live mutability:** Model and `effort` are `approval` (P2), changed via `plugness control change-class SESSION strong` followed by approval. `max_turns` is `tighten-only` (P2) through Live Config.

## 2.6 Agent Instance

**An Instance is one actual execution started from a Blueprint and a Brief.** Both Main Agents and Sub-agents are Instances; the difference in role comes from the tools Plugness attaches.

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

`run()` returns immediately once the session starts. Omitting `executable` uses the bundled binary; to connect to a running daemon, pass `endpoint` and `tokenPath` instead. Call `await plugness.close()` when finished, and resume an interrupted session with `plugness run --resume` or `plugness.resume()`.

At startup, Plugness executes a strict six-step sequence before entering the turn loop:

```mermaid
flowchart LR
    S1["1. Verify Snapshot & Brief"] --> S2["2. Probe Host vs requires"]
    S2 --> S3["3. Record Run Fingerprint"]
    S3 --> S4["4. Claim Task & Create Workcell"]
    S4 --> S5["5. Verify Loaded Tools"]
    S5 --> S6["6. Inject Brief & Start Turns"]
```

If measured host enforcement is below `requires`, startup is refused; if the loaded tool list differs from the Blueprint, the session aborts immediately. **Instances are non-deterministic**: Plugness pins inputs, boundaries, and checks, guaranteeing not identical output, but always output within identical boundaries.

**Live mutability:** Execution state is changed only through Agent Control.

## 2.7 Workcell

**A Workcell is a dedicated working directory where one Agent reads and writes files.** Multiple Agents can edit the same repository concurrently without mixing changes.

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

The Workcell path is fixed to `{root}/{domain}/{task_id}`; if `root` is inside the project, add it to `.gitignore`. `mode: auto` chooses a Git worktree (requiring Git 2.45.1+) for Git repositories or a directory copy otherwise, recording the chosen mode in the Run Fingerprint. You can also set `mode: worktree` or `mode: copy` directly.

In `copy` mode, Plugness copies current project files while excluding `.git`, `.plugness/state`, and `.plugness/generated/bin` (files matched by `.gitignore` are included). Total size over 64 MiB or any path longer than 240 characters refuses startup with an explanation.

Because the copy contains only a checkpoint repository, `git log` does not show prior history; starting files form the first commit and each step adds a commit, so `git status` and `git diff` show only changes since the last commit. The base commit comes from the Brief's `base_commit`. When a session ends, Plugness **saves the diff to the Artifact Store first** and only then removes the Workcell; if saving fails, `PLG-9063` is raised and the Workcell is preserved.

Filesystem scope is controlled by `fence.fs`:

- `workcell` (default): Restricts reads and writes to the Agent's own Workcell.
- `read_only`: Forbids write tools; listing a write tool in `tools` raises `PLG-6001`.
- `paths`: Allows access only to `fence.paths`; paths outside the project root or shared path raise `PLG-6026`.

**Live mutability:** `immutable`, including both the path and base commit.

> **Caution.** Do not manually delete active Workcells, SQLite databases, or lock files. Follow [8.6 Resuming After Interruption](08-audit-and-recover.md#86-resuming-after-interruption) for crash recovery.

## 2.8 Tool Port

**The Tool Port is the sole interface through which an Agent interacts with the outside world.** Anything not listed here cannot be used.

```yaml
spec:
  tools: [Read, apply_patch, orders.get_order]
```

`tools` accepts host built-in tool names and Connector tools formatted as `<connector>.<tool>` (such as `orders.get_order` or `devtools.run_tests`).

- Built-in tools by host
  - **Claude Code**: `Read`, `Write`, `Edit`, `MultiEdit`, `Grep`, `Glob`, `Bash`, `WebFetch`, `NotebookEdit`
  - **Codex**: `Read`, `Write`, `Edit`, `apply_patch`, `Grep`, `Glob`, `PowerShell`, `cmd`, `WebFetch`
- Validation and safety rules
  - Wildcards are forbidden (`PLG-6002`), so list every tool explicitly.
  - `validate` checks against the union of all hosts, while `plan` and `apply` re-check against the selected host.
  - Listing a shell tool (`Bash`, `PowerShell`, `cmd`) requires enabling `fence.shell` (`PLG-6012`); for per-argument control, expose specific commands via a Command Connector instead.

### Tools Automatically Provided by Plugness

Do not list tools starting with `plugness_` in `tools`. Plugness attaches them based on role and configuration; listing them manually is an error.

| Tool | Provided When | Purpose |
|---|---|---|
| `plugness_read` | All Agents (always) | Query configuration via Reader |
| `plugness_status` | All Agents (always) | Query own task status |
| `plugness_hub_send` | All Agents (always) | Send a message through Hub |
| `plugness_report_done` | Sub-agent bound to a task | Report completion and trigger Output Check |
| `plugness_knowledge_search` | `knowledge` configured | Search internal knowledge |
| `plugness_note_append` | `shared` configured | Append to shared notes |
| `plugness_delegate` | Main Agent (`delegate` table) | Delegate a subtask |
| `plugness_collect` | Main Agent (`delegate` table) | Collect results |
| `plugness_accept` | Main Agent (`delegate` table) | Accept results |
| `plugness_request_changes` | Main Agent (`delegate` table) | Request changes |
| `plugness_cancel` | Main Agent (`delegate` table) | Cancel a subtask |
| `plugness_control` | Main Agent (`delegate` table) | Pause, resume, and instruct child sessions |
| `plugness_link` | `links.allow` configured | Call another Agent and get its answer |

Immediately after startup, Plugness compares loaded host tools against the computed list and aborts on mismatch. If `Project.spec.limits.tools` is set, tools in Blueprints and delegation tables must be a subset (`PLG-5101`). Calling a tool outside the Tool Port is denied with `PLG-9016`.

**Live mutability:** The tool list is `immutable`. To disable a tool mid-run, tighten Action Policy.

## 2.9 Agent Handle

**A Handle is the stable name used by other Agents, humans, and external systems to address this Agent.** Its format is `name@domain`.

```yaml
spec:
  handle: reviewer@shop
```

Because session IDs change on every restart, addressing an Agent by session ID breaks contact on restart. A Handle stays constant while only the active session it points to changes.

The Handle-to-session mapping is stored in the Ledger and updated with compare-and-set semantics; exceeding the retry limit produces `PLG-9024`. Two Blueprints sharing a Handle, or a Handle whose Domain is not in the Blueprint's `domains`, raises `PLG-6015`. Attaching a new session to an already active Handle is rejected with `PLG-9025`, and messages to an unknown Handle fail with `PLG-9026`.

**Live mutability:** `immutable`. The mapping updated when sessions swap is Ledger data, not configuration.

---

**Previous Chapter:** [Chapter 1. Getting Started](01-getting-started.md) | **Next Chapter:** [Chapter 3. Setting Boundaries](03-boundaries.md) covers enforcement levels L0–L3, Tool Fence, Action Policy, Shields, Credential Broker, and `Project.limits`.
