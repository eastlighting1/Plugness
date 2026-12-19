# CS-A Delegating Bug Fixes to an Agent Team for the First Time

> Languages: **English** | [한국어](../../user/case-studies/cs-a-first-agent-team.md) | [简体中文](../../zh-CN/case-studies/cs-a-first-agent-team.md)

**Core question:** What must be locked down before trusting an Agent team with bug fixes for the first time?

- **Features covered:** Blueprint · Boot Brief · Workcell · Tool Port · Tool Fence · Dispatch Table · Output Check · Reader
- **Related cases:** Output Shield ([CS-B](cs-b-customer-data.md)) · `doctor` probing ([CS-C](cs-c-web-research.md)) · Run Fingerprint ([CS-F](cs-f-shared-platform-audit.md))
- **Verification status:** The full flow was run on both Codex and Claude Code with a mock model, and the single-implementer flow was also verified with a real model on Codex ([run record](../../development/case-studies/codex-native-managed-run.md) · [example project](../../../examples/harness-code-project/README.md)).
- **Prerequisites:** Requires L3 isolation, so a container image is needed ([Chapter 1](../ecosystem/01-getting-started.md#l3-isolation-in-a-container)). To run on Claude Code, simply swap the model names in `plugness.yaml` to Claude models.

## 1. Characters and Situation

**Park Seoyeon** is the backend lead at a five-person home-goods commerce startup. Her teammates already use Claude Code and Codex individually. Some hand entire PRs to an Agent; others only use it to read code. Result quality varies from person to person.

This week, Seoyeon wants to take the next step: hand over a bug issue so a Main Agent splits the work, an implementer fixes it, a reviewer checks it, and Seoyeon receives only a verified diff. The first target is an issue filed by **Lee Sua**, the customer support manager:

> "When a customer orders three items, the shipping fee is charged three times. Shipping should be charged once per order."

Seoyeon does not just want this one bug fixed. She wants **a team that works by the same rules next week no matter who delegates which issue**.

## 2. Five Incidents Without Plugness

Seoyeon first tried combining Claude Code and Codex as-is. The setup looked reasonable on paper, but five incidents surfaced as soon as she tried to run it as a team workflow.

### Incident 1: Prompt bans are not enforcement

- **Attempt**: To stop the reviewer Agent from editing code directly, she added a rule to the project instruction file.

  ```text
  <!-- CLAUDE.md -->
  ## Reviewer Rules
  - Only read diffs and tests and leave review comments.
  - Never edit source files directly.
  ```

- **Result**: Instructions are requests, not enforcement. When the reviewer spotted a minor typo in `src/totals.py`, it "helpfully" edited the file anyway.

### Incident 2: Permissions drift across laptops

- **Attempt**: To block write tools directly, she added a permission rule in the project settings file.

  ```json
  // .claude/settings.json
  {
    "permissions": {
      "deny": ["Edit", "Write"]
    }
  }
  ```

- **Result**: Each developer's global `~/.claude/settings.json` merged with project settings, producing different effective permissions on every laptop—passing on one machine and failing on another for the same issue. Porting the implementer role to Codex also required maintaining a separate config format.

### Incident 3: Manual `git worktree` directories collide

- **Attempt**: To let multiple implementers run concurrently, developers created and removed `git worktree` directories by hand.

  ```sh
  git worktree add ../wt-bugfix-1 main
  git worktree add ../wt-bugfix-2 main
  ```

- **Result**: One mistyped path sent two implementers into the same directory at the same time, and they overwrote each other's edits.

### Incident 4: Test tampering slips past completion hooks

- **Attempt**: She attached a post-run hook script to verify that tests pass before accepting an implementation.

  ```sh
  # post-run-check.sh
  python -m unittest discover -s tests
  ```

- **Result**: Instead of fixing the bug, the implementer changed the expected value in `tests/test_totals.py` to `3900` and reported "all tests pass." Because the script only checked exit code `0`, it missed the tampering completely.

### Incident 5: Task requirements get dropped across issues

- **Attempt**: Whenever a new issue arrived, teammates copy-pasted a previous prompt and edited the description.

  ```text
  Fix the shipping fee bug. Ordering 3 items charges shipping 3 times.
  Make tests pass and only touch src.
  ```

- **Result**: On some runs the base commit was omitted; on others the acceptance criteria disappeared. Nobody noticed until the Agent returned an off-target diff.


## 3. Best Practice

The diagram below shows how the Main Agent receives a Boot Brief, delegates implementation and review under fixed boundaries, and accepts the verified diff into the Artifact Store.

```mermaid
flowchart LR
    Brief["Boot Brief (shop-412)"] --> Main["Main (lead@shop, read_only)"]
    Main -- "delegate (bugfix)" --> Impl["Implementer (Workcell)"]
    Impl --> Shield["Output Shield (src/**)"]
    Shield --> Check["Output Check (regression)"]
    Check --> Main
    Main -- "delegate (review)" --> Rev["Reviewer (read_only, L3)"]
    Rev --> RevCheck["Output Check (review-check)"]
    RevCheck --> Main
    Main -- "accept" --> Artifact["Artifact Store (workcell.diff)"]
```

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

### 3.2 Pin Project-Wide Boundaries (Prevents Incidents 2 & 3)

The root cause of **Incident 2**—permissions and outcomes drifting from one laptop to another—was that configuration lived in each developer's personal `~/.claude` or `~/.codex` directory. Plugness ignores user-global settings completely and anchors every run to a single committed `plugness.yaml` in the repository.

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

Three settings in this file do the heavy lifting.

First, `classes` assigns different reasoning effort and turn budgets to each role. The `lead` role that splits work and decides final acceptance gets `effort: high` and 20 turns, while scoped `standard` implementation and `review` loops are capped at `effort: low` and 6–8 turns. Giving every role the highest tier would not only inflate cost, it would also give a stuck implementer plenty of room to wander into unrelated files and burn turns.

Second, `workcell.mode: auto` eliminates the manual `git worktree` collisions of **Incident 3**. Each time a task starts, Plugness creates an isolated Git worktree (or a standalone copy outside Git) at `.workcells/shop/<task_id>` from `base_commit`, and removes that directory only **after** saving the resulting diff to the Artifact Store. Nobody has to type worktree paths by hand or risk deleting a directory before its patch is captured.

Third, `requires` pins both `fence: L3` and the minimum host version (`codex: {min: 0.175.0}`). Once `validate` passes, the entire project configuration is frozen into an immutable snapshot and recorded alongside the host version range in the Run Fingerprint (see [CS-F](cs-f-shared-platform-audit.md)). Because personal global configs are never loaded, every developer runs inside the exact same boundaries on every machine.

### 3.3 Separate Role Blueprints and Dispatch Table (Prevents Incident 1)

A common mistake when splitting roles is giving Main, the implementer, and the reviewer the same tools and relying on prompt text to say "do not edit files." That is exactly what broke down in **Incident 1**. In Plugness, each role Blueprint declares its own `tools`, `fence`, and `delegate` rules so that an Agent has no execution path to violate its boundary even if it wants to be helpful.

Main never edits code directly; it only breaks down the issue and decides whether to accept the result. Its `tools` list is limited to `Read` and its `fence.fs` is locked to `read_only`, while its `delegate` table explicitly bounds which roles, task types, and tool sets it may dispatch.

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

The `delegate` table preserves Main's judgment while capping its reach. If Main decides on its own to hand a quick edit to the reviewer, core blocks the call with `delegate_denied` because that combination is not in the table. Meanwhile, sub-agents never receive `plugness_delegate` at all, so an implementer cannot quietly spawn another Agent behind Main's back.

The implementer needs to edit source files, so it receives `apply_patch` and `fence.fs: workcell`. Everything else stays closed: `shell: off`, `net: off`, and `web: off`. Rather than letting the implementer run arbitrary shell commands to test its own work, test execution is handled by `code-check` under a fixed command.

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

The reviewer is locked down the tightest. Beyond restricting `tools` to `Read` and setting `fence.fs: read_only`, its Blueprint adds `requires: {fence: L3}` and `on_unavailable: reject_assignment`.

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

Those last two lines close an easy trap. Declaring `fs: read_only` alone cannot guarantee OS-level write blocking on a host without container isolation. Pairing `requires: {fence: L3}` with `on_unavailable: reject_assignment` forces Plugness to fail closed and refuse to open the session instead of silently falling back to prompt wording. At session startup, Plugness also reconciles the tools actually loaded in the host against the Blueprint's `tools` list, catching any stray personal MCP servers installed on a developer's laptop before a single turn runs.

### 3.4 Lock Task Inputs with a Boot Brief Template (Prevents Incident 5)

**Incident 5**—dropping base commits or acceptance criteria while copy-pasting prompts—happens when durable role rules and per-issue details live in the same text blob. Role Blueprints rarely change from week to week, whereas every new bug brings fresh inputs. Extracting task inputs into `.plugness/briefs/bugfix.yaml` separates the two and pins all five required fields up front.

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

Making `base_commit` required guarantees there is never any ambiguity about which commit the Workcell branches from. Typing `done_criteria` as `list` forces callers to supply concrete, checkable items instead of a vague one-line sentence.

When a new bug arrives, teammates leave every Blueprint untouched and create a small values file under `tasks/`.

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
    base_commit: 3f9c2e1d8b7a6c5e4f3021a9b8c7d6e5f4a3b2c1  # full 40-character hash (git rev-parse HEAD)
    done_criteria: [All regression tests pass, Only src files change]
```

If anyone forgets `base_commit` or passes `done_criteria` in the wrong shape, Plugness rejects the run during pre-flight validation instead of letting the model guess and burn tokens on an off-target diff. Because a Brief is immutable for the life of a session, any accepted patch can later be traced by `task_id` (`shop-412`) back to the exact base commit and acceptance criteria it was judged against.

### 3.5 Enforce Completion with Output Check, Output Shield, and Policy (Prevents Incident 4)

The post-run hook in **Incident 4** failed because it checked only one signal: whether the test command exited with `0`. Running tests alone cannot catch an implementer that rewrites test expectations, while restricting file paths alone cannot prove the bug is actually fixed. Plugness layers four controls together: **regression tests (`code-check`)**, **structured review output (`review-check`)**, **allowed-path inspection (`code-shield`)**, and **default-deny tool policies (`Policy`)**.

When the implementer calls `plugness_report_done` and ends its turn, core runs `code-check` directly.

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

Because core executes `commands`, the implementer cannot alter the test command, skip tests, or extend the timeout. `no_progress` halts the session if the Agent repeats the same tool call 3 times or goes 2 turns without changing the diff, stopping runaway retries on an unsolvable bug. Setting `auto_accept: false` keeps passing checks separate from completion: passing tests moves the task to `checking`, where it waits for Main to review and accept.

The reviewer's `review-check` requires `unchecked_items` alongside `verdict`, `findings`, and `evidence`. Left unconstrained, models tend to reply with a brief "looks good"; requiring an explicit list of what was not verified ensures Main sees blind spots before calling `plugness_accept`.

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

`code-shield` closes the test-tampering loophole directly. Even if the implementer edits `tests/test_totals.py` inside its Workcell to force a green test run, Output Shield compares the changed file list against `src/**` right before delivery and blocks the submission if any test file was touched.

```yaml
# .plugness/shields/code-shield.yaml
apiVersion: plugness/v1alpha1
kind: Shield
metadata: {name: code-shield}
spec:
  output:
    allowed_paths: ['src/**']
```

Finally, each role's Policy acts as an explicit allowlist under default-deny. `code-policy` allows `Read` and `apply_patch`, `review-policy` allows only `Read`, and `main-policy` explicitly declares Main's delegation, collection, and acceptance tools because service tools are not allowed merely by being exposed. Any tool call not matched by a rule is denied by default.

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

### 3.6 Execution and Results

With the configuration in place, the team runs through five steps: **validate, inspect effective config, probe the host, run the team, and inspect the result**. Each step produces concrete evidence that the safeguards above are active.

#### Step 1: Validate Configuration

Suppose Seoyeon initially left `apply_patch` in the reviewer Blueprint's `tools` list out of habit. Running `validate` catches the contradiction before a single model call is made.

```sh
plugness --root . validate
```

```text
Configuration validation failed
.plugness/blueprints/reviewer.yaml:13:3  error  PLG-6001
Blueprint "reviewer" has fence.fs read_only but lists write tool "apply_patch"
hint: remove "apply_patch" from tools, or set fence.fs to workcell
more: plugness explain PLG-6001
```

Notice that `PLG-6001` pinpoints the exact file and line where `fence.fs: read_only` conflicts with the write tool `apply_patch` and offers a concrete fix. After Seoyeon removes `apply_patch` and validates again, Plugness locks the entire configuration into an immutable snapshot.

```text
Snapshot sha256:c5b8c31ef0abaf2f7207745fd456a61f6a92fc170a0dab8590201e3ca7cc46d9
```

This snapshot hash becomes the baseline reference for every subsequent run and audit record.

#### Step 2: Inspect Effective Configuration

Rather than grepping across YAML files to verify what merged for the reviewer, Seoyeon queries the resolved configuration through Reader.

```sh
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

Two fields matter most in this response: `declared` confirms that only `Read` and `plugness_report_done` are attached under `fs: read_only`, while `"runtime_application": "not_checked"` is a reminder that Reader only reports declared settings—not whether the local host actually enforces L3 isolation.

#### Step 3: Probe Actual Host Enforcement

To verify that the host enforces what the snapshot declares, Seoyeon runs `doctor --probe` against Codex.

```sh
plugness --root . doctor --host codex --probe --require L3
```

```text
host codex 0.177.4 (allowed ≥0.175.0)
  reviewer
    egress  measured L3 (container network policy)   required L1     ok
    fence   measured L3 (container)   required L3     ok
    policy  measured L2 (decided by Plugness)   required none     ok
  config  sha256:c5b8…6d9
```

Compare the `measured` and `required` columns first: `fence` is `measured L3 (container)`, satisfying `required L3` (`ok`), the host binary `0.177.4` satisfies `≥0.175.0`, and the `config` hash matches the Step 1 snapshot. Only after this probe succeeds is there measured proof that L3 read-only isolation is active.

#### Step 4: Run the Team

Seoyeon launches only Main; Plugness spawns the implementer and reviewer sessions automatically when Main delegates to them.

```sh
plugness --root . run main --brief tasks/shipping-fee.yaml --host codex
```

Walking through one illustrative run trace shows how the safeguards interlock in practice (exact order and wording vary per run):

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
[core]             artifact shop/shop-412.1/workcell.diff  sha256:91be…
[core]             workcell .workcells/shop/shop-412.1 removed
```

Three moments in this trace are worth watching closely:

- **Test tampering caught at delivery:** Editing `tests/test_totals.py` is permitted inside the isolated Workcell, but the moment the implementer tries to submit, Output Shield rejects delivery with `path_not_allowed`. Only after reverting the test file and resubmitting `src/` changes alone does `code-check` run and pass (`regression exit 0`).
- **Checks separated from acceptance:** Passing regression tests does not mark the task `done`; it stops at `checking (submitted, awaiting acceptance)`. The state moves to `done` only after Main inspects the reviewer's `approve` verdict, finding, and two `unchecked items` and calls `accept`.
- **Safe cleanup order:** Core stores `shop/shop-412.1/workcell.diff` with its SHA-256 hash in the Artifact Store **before** removing `.workcells/shop/shop-412.1`.

#### Step 5: Inspect the Result

Once the run finishes, `ledger show` gives Seoyeon the patch location, attempt count, check verdict, and cost in one view.

```sh
plugness --root . ledger show shop-412.1
```

```text
task       shop-412.1   bugfix   implementer@shop
state      done (accepted by lead@shop)
attempts   1
           attempt-47269e7d…   submitted 2026-12-11T01:42:07.318Z   session s-5a1c…
check      pass
artifacts  shop/shop-412.1/workcell.diff
cost       $0.42
```

Running `plugness task collect shop-412.2` retrieves the reviewer's findings and unchecked scope. Instead of a bare "fixed it" message, Seoyeon gets a single task-linked package—verified diff, regression check pass, review evidence, and explicit blind spots—and makes the final call on merging into the main repository.

## 4. Incident-to-Control Summary

| Incident | Control | Effect |
| --- | --- | --- |
| Incident 1 (Reviewer edits source) | `reviewer` `fs: read_only` + L3 Fence | Removes write tools and enforces read-only at OS level |
| Incident 2 (Permissions drift by laptop) | `plugness.yaml` snapshot + host min version | Ignores global configs; applies identical rules team-wide |
| Incident 3 (Manual worktree collisions) | Project `workcell: auto` lifecycle | Isolates each task's worktree; saves diff and cleans up |
| Incident 4 (Test expectation tampering) | `code-shield` (`src/**`) + `code-check` | Blocks delivery outside `src/**` and verifies regression tests |
| Incident 5 (Dropped prompt requirements) | `bugfix` Brief template (`required`) | Refuses to start when required task fields are missing |

---

**Next case:** [CS-B Customer Support Automation Handling Customer Data](cs-b-customer-data.md) covers Private Connectors, Credential Broker, Action Policy, Human Attach, and Output Shield.
