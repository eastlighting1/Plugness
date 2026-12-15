# CS-A Delegating Bug Fixes to an Agent Team for the First Time

> Languages: **English** | [한국어](../../user/case-studies/cs-a-first-agent-team.md) | [简体中文](../../zh-CN/case-studies/cs-a-first-agent-team.md)

> **Core question:** What must be locked down before trusting an Agent team for the first time?
> **Lead roles:** Agent Blueprint · Boot Brief · Workcell · Tool Port · Tool Fence · Dispatch Table · Output Check · Reader
> **Supporting roles:** Artifact Store · Output Shield (→ [CS-B](cs-b-customer-data.md)) · `doctor` (→ [CS-C](cs-c-web-research.md)) · Run Fingerprint (→ [CS-F](cs-f-shared-platform-audit.md))
> **Verification status:** The single-implementer flow is a `Verified run` ([run record](../../development/case-studies/codex-native-managed-run.md), [example project](../../../examples/harness-code-project/README.md)). The team setup adding Main and Reviewer, as well as the logs below, are `Design`. Passing `validate` on a configuration does not imply team execution or host admission success. Digests in the output are examples and change when the configuration changes.

> **Execution prerequisites for the team setup.** The example below is a design aligned with Codex tools and Classes across all roles. This YAML does not automatically pick Claude vs. Codex per role. Because public `serve` does not yet wire a worker provider, do not read a single-implementer success as a full-team execution success. The older host manifest in `dist/m7-windows-x64-validated` does not satisfy this configuration's L3 requirement. The actual single run used the local acceptance bundle from the run record above rather than lowering the required level to work around the gap.

## 1. Characters and Situation

**Park Seoyeon** is the backend lead at a five-person home-goods commerce startup. Her teammates already use Claude Code and Codex individually. Some hand entire PRs to an Agent; others only use it to read code. Result quality varies from person to person.

This week, Seoyeon wants to take the next step: hand over a bug issue so a Main Agent splits the work, an implementer fixes it, a reviewer checks it, and Seoyeon receives only a verified diff. The first target is an issue filed by **Lee Sua**, the customer support manager:

> "When a customer orders three items, the shipping fee is charged three times. Shipping should be charged once per order."

Seoyeon does not just want this one bug fixed. She wants **a team that works by the same rules next week no matter who delegates which issue**.

## 2. Without Plugness

Seoyeon first tried using Claude Code and Codex as-is. You can get quite far that way. The trouble starts when you try to harden it into "team rules."

| Alternative | What It Can Do | Difficulties Seoyeon Ran Into |
|---|---|---|
| Writing rules in `CLAUDE.md` and `AGENTS.md` | Share common team guidelines | Guidelines are only requests. She told the reviewer "do not edit files," yet the reviewer directly fixed a typo anyway (**Incident 1**) |
| Per-developer `settings.json` permissions | Allow/deny tools | Settings split and merge across `~/.claude` and the project. Effective permissions differed across developer laptops, producing different outcomes for the same issue (**Incident 2**) |
| Claude Code subagent definitions | Limit tools per role | Useful inside Claude, but the moment she ran the implementer on Codex, she had to port the same rules separately into Codex config. The two configs drifted apart |
| Manual `git worktree` | Isolate workspaces | Someone has to create and delete them every time. Once, two implementers worked in the same directory and overwrote each other's edits (**Incident 3**) |
| Hook scripts to run tests | Check on completion | Every teammate had a different script. An implementer changed a test expectation to `3900` and reported "all tests pass," and the hook script did not stop it (**Incident 4**) |
| Copy-pasting prompts | Task instructions | Rewriting goals, base commits, and acceptance criteria for every issue. If a condition was missed, nobody noticed (**Incident 5**) |

In short, alternatives let you build **each piece** individually. Binding those pieces into team rules—and verifying that those rules were actually enforced—still fell on Seoyeon.

## 3. Best Practice

### 3.1 Project Layout

```text
shop-backend/
├─ plugness.yaml
├─ .plugness/
│  ├─ blueprints/  main.yaml  implementer.yaml  reviewer.yaml
│  ├─ briefs/      bugfix.yaml
│  ├─ checks/      code-check.yaml  review-check.yaml
│  ├─ policies/    main-policy.yaml  code-policy.yaml  review-policy.yaml
│  └─ shields/     code-shield.yaml
├─ tasks/shipping-fee.yaml        # Brief values for this issue
├─ src/  tests/
```

### 3.2 Configuration Files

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
      codex:  {min: 0.175.0}
```

```yaml
# .plugness/blueprints/main.yaml
apiVersion: plugness/v1alpha1
kind: Blueprint
metadata: {name: main}
spec:
  purpose: Split a bug issue into implementation and review tasks and accept the final result.
  instructions: |-
    Split the issue into an implementation task and a review task.
    Accept a result only when its check passed and the reviewer found no blocking issue.
  handle: lead@shop
  class: lead
  domains: [shop]
  tools: [Read]
  policy: [main-policy]
  shield: [code-shield]
  fence: {fs: read_only, net: off, shell: off}
  web: off
  delegate:
    - {to: implementer, task_types: [bugfix], tools: [Read, apply_patch]}
    - {to: reviewer,    task_types: [review], tools: [Read]}
```

```yaml
# .plugness/blueprints/implementer.yaml
apiVersion: plugness/v1alpha1
kind: Blueprint
metadata: {name: implementer}
spec:
  purpose: Fix source files inside the assigned Workcell.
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

```yaml
# .plugness/blueprints/reviewer.yaml
apiVersion: plugness/v1alpha1
kind: Blueprint
metadata: {name: reviewer}
spec:
  purpose: Read implementation results and report findings with evidence without making direct edits.
  instructions: |-
    Review the submitted diff against the issue and the tests.
    Report findings with evidence. List what you did not check.
  handle: reviewer@shop
  class: review
  domains: [shop]
  tools: [Read]
  fence: {fs: read_only, net: off, shell: off}
  web: off
  policy: [review-policy]
  shield: [code-shield]
  check: review-check
  requires: {fence: L3}
  on_unavailable: reject_assignment
```

```yaml
# .plugness/briefs/bugfix.yaml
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
# tasks/shipping-fee.yaml
apiVersion: plugness/v1alpha1
kind: Brief
metadata: {name: shipping-fee}
spec:
  from: bugfix
  values:
    task_id: shop-412
    issue: "Shipping fee charged three times when ordering three items (Lee Sua, Support)"
    goal: Charge the shipping fee once per order.
    base_commit: 3f9c2e1
    done_criteria: [All regression tests pass, Only src files change]
```

```yaml
# .plugness/checks/code-check.yaml
apiVersion: plugness/v1alpha1
kind: Check
metadata: {name: code-check}
spec:
  schema:
    type: object
    properties: {summary: {type: string}}
    required: [summary]
    additionalProperties: false
  commands:
    - {id: regression, run: [python, -m, unittest, discover, -s, tests], timeout: 60s, ok_exit: [0]}
  retries: 1
  no_progress: {same_call: 3, idle_turns: 2}
  auto_accept: false
```

```yaml
# .plugness/checks/review-check.yaml
apiVersion: plugness/v1alpha1
kind: Check
metadata: {name: review-check}
spec:
  schema:
    type: object
    required: [verdict, findings, evidence, unchecked_items]
    properties:
      verdict: {enum: [approve, request_changes]}
      findings: {type: array, items: {type: string}}
      evidence: {type: array, items: {type: string}}
      unchecked_items: {type: array, items: {type: string}}
    additionalProperties: false
  auto_accept: false
```

```yaml
# .plugness/shields/code-shield.yaml
apiVersion: plugness/v1alpha1
kind: Shield
metadata: {name: code-shield}
spec:
  output:
    allowed_paths: ['src/**']
```

`code-policy` sets `Read` and `apply_patch` to `allow`, and `review-policy` allows only `Read`. Because Main's service tools are not allowed merely by being exposed, the following Policy declares them explicitly. Everything else has no matching rule and is denied.

```yaml
# .plugness/policies/main-policy.yaml
apiVersion: plugness/v1alpha1
kind: Policy
metadata: {name: main-policy}
spec:
  rules:
    - {id: read, tool: Read, decide: allow}
    - {id: delegate, tool: plugness_delegate, decide: allow}
    - {id: status, tool: plugness_status, decide: allow}
    - {id: collect, tool: plugness_collect, decide: allow}
    - {id: accept, tool: plugness_accept, decide: allow}
    - {id: request-changes, tool: plugness_request_changes, decide: allow}
```

### 3.3 Execution and Results

**1. Validate configuration.** Out of habit, Seoyeon initially included `apply_patch` in the reviewer Blueprint's `tools`.

```powershell
plugness --root . validate
```

```text
Configuration validation failed
.plugness/blueprints/reviewer.yaml:13:3  error  PLG-6001
Blueprint "reviewer" has fence.fs read_only but lists write tool "apply_patch"
hint: remove "apply_patch" from tools, or set fence.fs to workcell
more: plugness explain PLG-6001
```

The conflict surfaces before execution. Seoyeon removes `apply_patch` and validates again. Passing validation produces an immutable snapshot.

```text
Snapshot sha256:c5b8c31ef0abaf2f7207745fd456a61f6a92fc170a0dab8590201e3ca7cc46d9
```

**2. Inspect what actually applies to the reviewer.**

```powershell
plugness --root . --json read effective_config --role reviewer
```

```json
{
  "status": "ok",
  "snapshot_id": "sha256:c5b8…6d9",
  "role": "reviewer",
  "declared": {
    "tools": ["Read", "plugness_report_done"],
    "fence": {"fs": "read_only", "net": "off", "shell": "off"},
    "check": "review-check",
    "requires": {"fence": "L3"}
  },
  "source": {"file": ".plugness/blueprints/reviewer.yaml", "key_path": "spec"},
  "runtime_application": "not_checked"
}
```

**3. Verify enforcement level.**

```powershell
plugness --root . doctor --host codex --probe --require L3
```

```text
host codex 0.175.0 (allowed ≥0.175.0)
fence   measured L3 (OS sandbox)   required L3   ok
config  snapshot sha256:c5b8…6d9  ok
```

**4. Team execution design.** The command and trace below represent the target integration once a worker provider is wired and all roles pass admission. They are not a record of a successful team run on the current public CLI. To reproduce the currently working single-implementer run, follow the verified run record linked at the top.

```powershell
plugness --root . run main --brief tasks/shipping-fee.yaml --host codex
```

Below is an illustrative flow for a single run. Exact wording varies from run to run.

```text
[lead@shop]        task shop-412 started (snapshot c5b8…, fingerprint fp-2c80…)
[lead@shop]        delegate → implementer  (task shop-412.1, type bugfix)
[implementer@shop] workcell .workcells/shop/shop-412.1  base 3f9c2e1
[implementer@shop] apply_patch src/totals.py  allow
[implementer@shop] apply_patch tests/test_totals.py  allow (edit inside Workcell)
[core]             delivery blocked: Output Shield path_not_allowed tests/test_totals.py
[implementer@shop] reverted tests/test_totals.py and resubmitted src changes only
[implementer@shop] report_done → check code-check: regression exit 0
[core]             shop-412.1 checking (submitted, awaiting acceptance)
[lead@shop]        delegate → reviewer  (task shop-412.2, type review)
[reviewer@shop]    report_done → verdict approve, 1 finding, 2 unchecked items
[lead@shop]        accept shop-412.1
[core]             shop-412.1 checking → done (accepted)
[core]             artifact shop/shop-412.1/patch.diff  sha256:91be…
[core]             workcell .workcells/shop/shop-412.1 removed
```

**5. Inspect the result.**

```powershell
plugness --root . ledger show shop-412.1
```

```text
task       shop-412.1   bugfix   implementer@shop
state      done (accepted by lead@shop)
attempts   1
check      code-check   regression exit 0
artifacts  shop/shop-412.1/patch.diff   shop/shop-412.1/check.json
review     shop-412.2   verdict approve
           finding:   invoice_total has no guard against negative quantity (out of scope here)
           unchecked: free-shipping threshold policy, international shipping rates
```

What Seoyeon receives is not a bare "I fixed it." The patch, check results, review notes, and unchecked scope are all bound to a single task ID. Seoyeon decides whether to merge into the main repository.

## 4. Walkthrough

### Piece 1. Start with the Same Configuration Regardless of Whose Laptop Runs It

```yaml
# plugness.yaml
requires:
  hosts:
    codex:  {min: 0.175.0}
```

- **What was done.** Configuration starts from the project file. Plugness merges settings in a fixed order (Plugness defaults → `plugness.yaml` → Blueprint → runtime arguments). User-global configs such as `~/.claude` and `~/.codex` are ignored. Allowed host version ranges are pinned as well.
- **Why it is needed.** **Incident 2** happened because "which settings were in effect" varied by developer. The merged result is saved as a start snapshot, and versions and hashes are recorded in the Run Fingerprint. With the same snapshot, every teammate runs inside the same boundaries.
- **See also.** Organizational limits and using Fingerprints in audits are covered in [CS-F](cs-f-shared-platform-audit.md).

### Piece 2. Separate "Which Agent" from "What It Is Doing This Time"

```yaml
# blueprints/implementer.yaml        # tasks/shipping-fee.yaml
handle: implementer@shop             from: bugfix
class: standard                      values: {task_id: shop-412, goal: ..., base_commit: 3f9c2e1, ...}
```

- **What was done.** Roles are declared as Blueprints, and each assignment as a Boot Brief. A Brief is rendered from a template with values, and the session refuses to start if any `required` field is missing.
- **Why it is needed.** Roles are reused while tasks are defined fresh each time. Without this split, rewriting instructions per issue leads to missed criteria (**Incident 5**). A Brief does not change during a session, so the acceptance criteria remain clear afterward. Changing direction mid-run is handled by Steering in [CS-E](cs-e-live-intervention.md).
- **Ecosystem mapping.** Role (Blueprint), Task (`task_id` in the Brief), Instance (actual session), and Attempt (`attempts`) are recorded separately. Even if a task is retried, you can tell which attempt produced which result.

### Piece 3. Give Each Implementer an Isolated Workspace

```yaml
workcell: {root: .workcells, mode: auto}     # plugness.yaml
fence: {fs: workcell, ...}                   # implementer.yaml
```

- **What was done.** Each task gets a Workcell at `{root}/{domain}/{task_id}`. In a Git repo, Plugness creates a worktree at the Brief's `base_commit`; otherwise it creates a copy. The implementer's filesystem access is confined to its own Workcell.
- **Why it is needed.** **Incident 3** happened because humans managed workspaces manually. The Runner creates Workcells and cleans them up in a fixed order: the diff is saved to the Artifact Store **before** the worktree is removed, so cleanup never loses results.
- **When to choose isolation.** Isolation fits independent code changes. When multiple reviewers inspect one shared document, shared input with a single writer fits better—see [CS-C](cs-c-web-research.md).

### Piece 4. Only the Tools Placed in Its Hands Can Be Used

```yaml
tools: [Read, apply_patch]
```

- **What was done.** Tool Port is declared as an explicit array; wildcards are rejected. When a session starts, Plugness compares the **actually loaded tool list** against this declaration and refuses to start if they differ.
- **Plugness tools are attached automatically.** List only host built-in tools and `<connector>.<tool>` in `tools`. Plugness adds its own tools according to role: every role receives `plugness_read`, `plugness_report_done`, `plugness_status`, and `plugness_hub_send`. A Main with `delegate` also receives `plugness_delegate`, `plugness_collect`, `plugness_accept`, and `plugness_request_changes`. Sub-agents do not receive delegation tools, so they cannot re-delegate.
- **Why it is needed.** Declared tools and loaded tools drift easily—for example, when an MCP server from a user's global config sneaks in. Without the startup comparison, teams mistake a declaration for enforcement.

### Piece 5. The Reviewer Cannot Edit—By Enforcement, Not Suggestion

```yaml
fence: {fs: read_only, net: off, shell: off}
requires: {fence: L3}
on_unavailable: reject_assignment
```

- **What was done.** The reviewer's filesystem access is locked to `read_only`, requiring OS-level enforcement (L3). If L3 cannot be enforced, the assignment is rejected outright.
- **Why it is needed.** **Incident 1** happened because "do not edit" was just a prompt instruction, which only conveys an expectation to the model. When measured enforcement falls below the required level, Plugness refuses to start the session instead of silently falling back to prompt wording. Running `doctor` in Section 3.3 surfaces that measurement beforehand.
- **Host selection.** This example pins all three roles to Codex. Actual isolation levels are confirmed by measurement per host version and execution path. Mixing hosts requires implementing and verifying per-role host provider selection separately. The difference between SDK built-in tools and Core-managed adapters is covered in [CS-E](cs-e-live-intervention.md).

### Piece 6. Fix Who Can Delegate What in a Table

```yaml
delegate:
  - {to: implementer, task_types: [bugfix], tools: [Read, apply_patch]}
  - {to: reviewer,    task_types: [review], tools: [Read]}
```

- **What was done.** The Dispatch Table pins which targets Main may delegate to, which task types are permitted, and which tools each child Agent gets. Any delegation outside the table is denied (`delegate_denied`).
- **Why it is needed.** Even if Main decides "let's have the reviewer patch this too," the table disallows it. When the task type is clear, Plugness launches the sub-agent directly instead of letting the model improvise. Main keeps judgment, while the table bounds that judgment.

### Piece 7. Checks—Not the Agent's Self-Report—Decide Completion

```yaml
commands:
  - {id: regression, run: [python, -m, unittest, discover, -s, tests], ok_exit: [0]}
no_progress: {same_call: 3, idle_turns: 2}
auto_accept: false
---
output:
  allowed_paths: ['src/**']       # code-shield
```

- **What was done.** An Agent can only call `plugness_report_done`. Plugness performs the state transition based on the Output Check result. Structure is validated with JSON Schema, and behavior is judged by check command exit codes. Repeating the same call three times or leaving the diff unchanged for two turns triggers a no-progress stop. Before delivery, Output Shield checks every modified path in the diff against `src/**`.
- **Why it is needed.** **Incident 4** happened because the check only looked at "did tests pass?" Output Shield blocks **delivery** of any result that modified tests. Because this Policy allows `apply_patch` itself, the edit is not blocked at write time inside the Workcell; preventing the edit itself would require an additional path-level Policy enforceable on that execution path. Check commands and completion criteria cannot be modified mid-session.

### Piece 8. Submission and Acceptance Are Separate Acts

```yaml
auto_accept: false        # code-check
delegate: [...]           # main — having a delegate table also attaches plugness_accept and plugness_request_changes
```

- **What was done.** Even a result that passes checks is not accepted automatically. Main inspects the review output as well and calls `plugness_accept` or `plugness_request_changes`.
- **Why it is needed.** Even when individual tasks meet their own criteria, how outputs fit together still needs verification. Final acceptance responsibility stays with Main. The reviewer's `unchecked_items` field records what was not verified, keeping the acceptance decision honest.

### Piece 9. Neither Agents Nor Humans Grep Configuration Files

```powershell
plugness read effective_config --role reviewer
```

- **What was done.** Before running, Seoyeon queried the reviewer's effective configuration through the Reader. Agents run the same query mid-session using `plugness_read`.
- **Why it is needed.** Finding `read_only` in a YAML file does not prove writes are blocked for the current role. Reader returns the value alongside its source file, key path, and snapshot ID. `runtime_application: not_checked` explicitly means "this is what is declared; runtime enforcement has not been verified yet." Runtime enforcement is confirmed by `doctor` and execution records. Keeping declaration, condition evaluation, and enforcement distinct is the core principle.
- **One source of truth.** The `validate` error in Section 3.3 comes from the same configuration core. Because Reader and the rule builder share one model, "what you queried" and "what gets applied" never diverge.

## 5. Boundaries of This Case

- Plugness does not fix bugs—the implementer Agent does. Plugness pins the boundaries that Agent works in and how completion is judged.
- Plugness does not judge whether your tests adequately catch the bug. Test quality belongs to the team.
- Merging into the main repository is intentionally excluded from automatic delivery. Seoyeon inspects the patch and makes that call.
