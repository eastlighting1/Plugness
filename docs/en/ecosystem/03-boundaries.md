# 3. Setting Boundaries

> Languages: **English** | [한국어](../../user/ecosystem/03-boundaries.md) | [简体中文](../../zh-CN/ecosystem/03-boundaries.md)

This chapter covers seven controls that restrict **what an Agent can reach**, **what actions it can take**, and **what content enters and leaves**.

Before a session starts, `Project.limits` verifies organizational ceilings during validation and enforcement levels confirm the host's real blocking capability. Once open, Tool Fence fixes tools, file paths, and network boundaries for the session, while Input Shield, Action Policy, Credential Broker, and Output Shield operate on each individual call or payload.

```mermaid
flowchart LR
  IN["Incoming Text"] --> IS["Input Shield"]
  IS --> AG["Agent (Inside Tool Fence)"]
  AG --> AP["Action Policy"]
  AP -->|"allow"| CB["Credential Broker / Tool Execution"]
  AP -->|"ask"| HU["Human Approval"]
  AP -->|"deny"| BL["Call Denied"]
  AG --> OS["Output Shield"]
  OS --> DL["Result Delivery"]
```

Three principles apply throughout this chapter:

- **Deny by default.** Unmatched requests, checker errors, and extension timeouts are all denied.
- **Decisions happen outside the model.** Prohibition sentences written in a prompt are not controls.
- **Stricter wins.** When multiple decisions overlap, the strictest decision applies in order `deny > ask > allow`.

## 3.1 Enforcement Levels (L0–L3)

**Enforcement levels measure in four tiers how strongly a declared control is actually enforced on the host.** Controls that Plugness cannot block directly (filesystem, network) depend on host and OS capabilities.

| Level | Meaning | Example (Network) |
|---|---|---|
| L0 | No enforcement | Declared only |
| L1 | Checked in a hook | Claude web tool URLs checked in a hook |
| L2 | Followed only by cooperative programs | Proxy environment variables (programs that ignore them can bypass) |
| L3 | OS/network-level enforcement | Sandbox network block; container policy allowing only the proxy |

### Declaring Required Levels

Project-wide minimums are declared in `plugness.yaml`, while per-role minimums live in each Blueprint.

```yaml
# plugness.yaml (excerpt) — project-wide minimum level
spec:
  requires:
    fence: L3
```

```yaml
# Blueprint (excerpt) — minimum level for this role
spec:
  requires: {fence: L3, egress: L3, policy: L2}
  on_unavailable: reject_assignment
```

Requirements are split across three domains:

- `requires.fence`: Enforcement level for filesystem and shell boundaries.
- `requires.egress`: Enforcement level for external network boundaries.
- `requires.policy`: Degree to which pre-call decisions happen per argument. Calls decided directly by Plugness are L2, and both hosts reach L2.

A Blueprint requiring a lower level than Project fails validation with `PLG-6008`. You can also constrain host version ranges in `Project.requires.hosts`, such as `codex: {min: 0.175.0}`.

### Measurement

```sh
plugness doctor --host codex --probe --require L3
```

`doctor --probe` tests whether blocking actually occurs on the given host, version, and configuration, returning `measured`, `failed`, or `unknown`. Measurement results are pinned to the executable, manifest, and configuration fingerprints; changing host versions or configuration invalidates past measurements.

When the measured level falls below the required level, `on_unavailable` governs the outcome. Under the default `reject_assignment`, Plugness refuses to start the session and records a normal assignment rejection. Setting `warn` logs a warning and starts anyway; never use it for security-sensitive roles.

Plugness cannot prevent a host from starting a session outside Plugness; in that case, hooks deny every call with `PLG-9008` or `PLG-9010`.

> **Caution.** When measurement returns `failed` or `unknown`, do not lower the required level to work around it; fix the failing control. Read-only roles such as reviewers should require L3 with `reject_assignment`.

## 3.2 Tool Fence

**Fence defines what targets an Agent can reach (file paths, shell, network).** It does not inspect call contents; content judgment is handled by Action Policy.

```yaml
spec:
  fence:
    fs: workcell      # read_only | workcell | paths
    shell: off        # on | off
    net: off          # off | egress
```

Fence covers three boundaries:

- **Filesystem (`fs`)**: Defaults to `workcell`, restricting reads and writes to the Agent's own Workcell. `read_only` prohibits all writes (`PLG-6001` if write tools are listed). `paths` restricts access to `fence.paths`, which may be set only with `fs: paths` (`PLG-6026` if paths escape the project root or shared area).
- **Shell (`shell`)**: Defaults to `off`; listing a shell tool while `off` raises `PLG-6012`.
- **Network (`net`)**: Defaults to `off`; setting `egress` routes all outbound traffic through Egress Proxy (`PLG-6010` if no Egress is referenced).

Fence is applied via host options at session start. File tool paths are checked on every call (L1) on both hosts, and Codex shell commands also run inside the OS sandbox. For stronger isolation, set `requires: {fence: L3}` and configure a container image. Calls outside the Fence are denied with `PLG-9017`.

**Live mutability:** Fence itself is `immutable`. To narrow access mid-run, tighten Action Policy.

## 3.3 Action Policy

**Policy decides `allow`, `ask` (human approval), or `deny` for each tool call.** If Fence defines what can be reached, Policy decides whether this action with these arguments is allowed.

```yaml
# .plugness/policies/code-policy.yaml
apiVersion: plugness/v1alpha1
kind: Policy
metadata: {name: code-policy}
spec:
  rules:
    - {id: read-any, tool: Read, decide: allow}
    - {id: write-src, tool: Write, decide: allow,
       match: {arg: {pointer: /file_path, glob: "src/**"}}}
    - {id: patch, tool: apply_patch, decide: allow}
    - {id: git-readonly, tool: Bash, decide: allow,
       match: {argv: [git, {any: [status, diff, log]}, "**"]}}
    - {id: no-force-push, tool: Bash, decide: deny,
       match: {argv: [git, push, "**"]}, reason: Humans perform pushes}
```

### Evaluation Order

Every tool call passes through a fixed seven-step evaluation pipeline:

```mermaid
flowchart TD
  C["Tool Call"] --> D["1. Domain Match (PLG-9009)"]
  D --> TP["2. Tool Port Check (PLG-9016)"]
  TP --> FN["3. Tool Fence Check (PLG-9017)"]
  FN --> RL["4. Policy Rules (first match, default deny PLG-9007)"]
  RL --> EX["5. Extension Rules (stricter wins)"]
  EX --> LV["6. Live Config Policy (stricter wins)"]
  LV --> TR["7. Record in Action Trail (failure denies PLG-9005)"]
  TR --> OUT["Final Decision: allow / ask / deny"]
```

1. Check Domain match — mismatch denies immediately with `PLG-9009`.
2. Check Tool Port membership — missing tool denies with `PLG-9016`.
3. Check Fence — out-of-bounds call denies with `PLG-9017`.
4. **Rule evaluation** — walk Blueprint's `policy` list and each policy's `rules` in order, applying the **first matching rule** (unmatched denies with `PLG-9007`).
5. Evaluate attached Extension rules and take the stricter decision.
6. Evaluate Live Config policies and take the stricter decision.
7. Record the decision in Action Trail — **if recording fails, deny with `PLG-9005`**.

### Rule Structure

Each rule requires three keys: `id` (unique within the project, logged as `rule:<id>`), `tool` (exact tool name, no wildcards), and `decide` (`allow`, `ask`, or `deny`). Optional keys are `match` (omitting it matches every call of that tool) and `reason` (explanation returned to host and approver).

There is no `default` key to change the fallback decision; unmatched calls are always denied.

### Conditions (`match`)

Inside `match`, combine five condition types:

- `argv`: Matches tokenized shell commands such as `[git, {any: [status, diff]}, "**"]`. Used only with shell tools and Connector tools.
- `path`: Matches extractable file paths such as `{within: workcell}`, `{within: shared}`, `{within: ./src}`, or `{glob: ["src/**/*.py"]}`.
- `url`: Inspects URL `scheme`, `host`, `port`, and `path` (e.g., `{host: {glob: "*.example.com"}}`).
- `arg`: Extracts a JSON pointer value from tool input (e.g., `{pointer: /kind, equals: shipping_delay_3000}`).
- `all`, `any`, `not`: Boolean combinators such as `{all: [{...}, {...}]}`.

Keep four constraints in mind:

- `arg` supports only `equals`, `in`, `glob`, and `matches` (regex) — **no numeric comparison**. Write threshold checks like "100,000 KRW or more" as Extension rules in Chapter 4.
- Regexes use a non-backtracking engine capped at 1024 characters; inline flags like `(?i)` are unsupported, so use character classes like `[Ii]gnore`.
- Using `path` or `url` on a built-in tool relies on host manifest extraction metadata, so `validate` finishes with deferred check `CHK-6013` and `plan --host` finalizes it. Using `arg` with a known JSON pointer (e.g., `{pointer: /file_path, glob: "src/**"}`) validates immediately.
- Paths are normalized and compared segment by segment, so `/work/x-evil` never matches `/work/x` (case-insensitive on Windows).

### Shell Commands

Shell commands are parsed into **tokens**, not matched as raw strings:

- `*` matches one token, `**` matches zero or more remaining tokens, and `{any: [a, b]}` matches one of the listed values.
- Commands chained with `;`, `&&`, `||`, or `|` are evaluated individually, and the strictest decision wins.
- Unparseable syntax (variables, `$( )`, backticks, unquoted `*`, here-documents, redirections like `>`) never matches any `argv` rule and produces `deny` or `ask`, **never `allow`**.
- PowerShell commands are tokenized identically; Windows PowerShell 5.1 has no `&&`, so chain with `;`.
- On Git worktree Workcells, repository metadata lies outside the container or Codex sandbox, so `git` commands fail even when allowed; use `workcell.mode: copy` or a Command Connector instead.

### Warnings

Policy validation emits warnings for three common mistakes:

- `PLG-6003`: Rule shadowed by an earlier rule so it can never be evaluated
- `PLG-6004`: Rule allowing a shell tool unconditionally or with only `**`
- `PLG-6013`: Rule conditioning on an input field that the target tool does not have

### Human Approval (`ask`)

A call receiving `ask` pauses execution in state `waiting(approval)` until a human decides:

```sh
plugness approve --list
plugness approve apr-28
plugness deny apr-28 --reason "Do not touch production settings"
```

Built-in tools, Connectors, and Plugness tools on both hosts wait identically. Approving executes that single call; denying or exceeding `approvals.timeout` returns a denial to the model.

### Decisions on Codex Tools

In a Codex session started by Plugness, tools such as `Read`, `apply_patch`, and `PowerShell` are executed by Plugness itself, so every call is decided by its arguments just like on Claude Code. If opening the whole shell is too broad, set `fence.shell: off` and expose specific commands via a Command Connector. Codex sessions started directly outside Plugness do not receive these decisions.

### Live Mutability

Adding or tightening rules is `tighten-only` and takes effect at P1 (next tool call) on both hosts. Loosening beyond the start policy takes effect only in the next session (P4), because Plugness evaluates both start and Live policies and picks the stricter result.

## 3.4 Input Shield

**Input Shield inspects all text entering an Agent.** User requests, tool results, retrieval results, and messages from other Agents are all inspected to block or mark prompt injection attempts.

```yaml
# .plugness/shields/support-shield.yaml (input section)
apiVersion: plugness/v1alpha1
kind: Shield
metadata: {name: support-shield}
spec:
  input:
    max_bytes: 32768
    allowed_mime: [text/plain, text/markdown]
    patterns:
      - {id: override-attempt, regex: '(ignore|disregard)\s+(previous|above)\s+instructions', action: flag,
         applies_to: [user, tool_result]}
  on_flag: mark
```

Configure input inspection under `spec.input`:

- `max_bytes` (default 1 MiB) and `allowed_mime` (default text types): Cap payload size and allowed MIME types.
- `patterns[]` (default `[]`): Regex detectors with `id`, `regex`, `action` (`flag` or `block`), and `applies_to` (defaults to `user`, `tool_result`, `retrieval`, `agent_message`).
- `classifier` (default none): External classifier with `flag_threshold` and `block_threshold`.

### `flag` and `on_flag`

When an input is flagged, `on_flag` (default `mark`) determines the response:

- `mark`: Delivers the input tagged as suspicious data (ideal for research tasks that must read external documents).
- `ask`: Escalates subsequent decisions after that input to human approval.
- `deny`: Rejects the flagged input and stops immediately.

Patterns with `action: block` block regardless of `on_flag`; blocked user input aborts the turn with `PLG-9033`.

### Behavior

- External data is wrapped in fixed delimiters with a provenance tag so the model distinguishes data from instructions.
- A classifier outputs only a score evaluated against fixed thresholds. **Classifier errors or timeouts block with `PLG-9032`**, and using a classifier requires `Project.backends.classifier` (`PLG-6025`).
- User input is inspected before reaching the model, and tool results before returning to the model, on both hosts.

> **Defense in depth.** Patterns catch only known phrasing. Pair Input Shield with action-stage controls (Policy `ask`, Extension rules) and output-stage controls (Output Shield).

**Live mutability:** Adding patterns, tightening thresholds, and tightening `on_flag` are `tighten-only`, P1.

## 3.5 Output Shield

**Output Shield inspects results leaving an Agent.** It checks for secrets, PII, and unauthorized file edits; any violation blocks result delivery.

```yaml
# .plugness/shields/code-shield.yaml
apiVersion: plugness/v1alpha1
kind: Shield
metadata: {name: code-shield}
spec:
  output:
    allowed_paths: ['src/**']
    pii:
      patterns:
        - {id: kr-mobile, label: Mobile phone, regex: '01[016789]-?\d{3,4}-?\d{4}'}
```

Three settings configure output inspection: `output.allowed_paths` (default `["**"]`) restricts modifiable diff paths, `output.pii.patterns[]` (default `[]`) defines PII regexes (`id`, `label`, `regex`), and `output.external` (default `false`) runs the external scanner in `Project.backends.scanner` when `true`.

### Behavior

- Built-in checks cover **raw secret value matching** against Credential Broker secrets and **PII regexes**.
- The Workcell diff file list is checked against `allowed_paths`, blocking edits to unauthorized files such as tests.
- The external scanner receives the final answer and changed file contents; scanner errors, timeouts, or malformed responses count as violations (`PLG-9034`), and the scanner version is recorded in the Run Fingerprint.
- Persistent violations after retries permanently block delivery (`PLG-9035`), and content mutating after inspection raises `PLG-9036`.
- **Passing schema validation does not permit delivery.** Output Check (format/functionality) and Output Shield (safety) must both pass independently.

**Live mutability:** Rules and `allowed_paths` are `tighten-only`, P1 (next check).

## 3.6 Credential Broker

**The Broker stores credentials and hands them only to the Connector calls that need them.** Secret values never enter an Agent's context, environment variables, or logs.

```yaml
# Blueprint (excerpt)
spec:
  tools: [orders.get_order, orders.issue_refund]
  secrets: {orders: [secret://orders_api]}
```

```yaml
# Connector (excerpt)
spec:
  auth: {scheme: bearer, secret: secret://orders_api}
```

```yaml
# plugness.yaml (excerpt) — when using an external secret store
spec:
  include: [.plugness/extensions/vault-secrets.yaml]
  backends:
    secret: {extension: vault-secrets}
```

### Behavior

- `secrets` maps Connector names to `secret://name` references. Never put plaintext secrets in config; values resembling plaintext secrets fail validation with `PLG-6005` without printing the value.
- A secret required by a Connector but unmapped in the Blueprint raises `PLG-4005`; an unknown reference raises `PLG-4006` at `plan` time. The default store reads an environment variable named after the reference: `secret://orders_api` is `ORDERS_API`.
- Secrets are fetched per call and passed only to the Connector process, then masked in return values and audit logs.
- Agent session environment variables are built strictly from an allowlist.
- Failed secret retrieval fails the call with `PLG-9030` without falling back.
- Store file-based secret stores in a private location outside Workcells and shared paths.

**Live mutability:** Connector-to-secret mappings are `immutable`. Secret values themselves (key rotation) are `free`, P1.

## 3.7 Project.limits: Organizational Baseline

**`limits` defines ceilings that no Blueprint or team configuration may exceed.** Platform teams place `limits` in `plugness.yaml`, and individual teams configure freely within those bounds.

```yaml
# plugness.yaml (excerpt)
spec:
  limits:
    budget: {task_usd: "5", day_usd: "400"}
    max_turns: 120
    link_depth: 2
    requires: {fence: L3, egress: L3, policy: L2}
    tools: [Read, apply_patch, orders.get_order]
    fence: {fs: workcell, shell: off}
    net: {web: off, allow: [api.partner.example], max_response_bytes: 1048576}
    deny_rules:
      - {id: no-db-dump, tool: Bash, decide: deny,
         match: {argv: [{any: [pg_dump, mysqldump]}, "**"]}, reason: Raw DB dumps prohibited}
```

| Field | Restricted Target | Comparison |
|---|---|---|
| `budget.*_usd` | Budget ceilings | ≤ limit |
| `max_turns` | Class `max_turns` | ≤ limit |
| `link_depth` | Blueprint `links.max_depth` | ≤ limit |
| `requires.*` | Blueprint and Egress required levels | ≥ limit |
| `tools` | Tools in Blueprints and delegation tables | Subset |
| `fence.fs`, `fence.shell` | Blueprint Fence | Equal or stricter |
| `net.*` | Egress allowlists, response sizes, web usage | Subset / ≤ limit |
| `deny_rules` | All Blueprint decisions | Always evaluated alongside |

### Behavior

- Exceeding a limit is never clamped; it fails with `PLG-5101`, reporting the value, ceiling, and source location:

  ```text
  teams/payments/agents/payments-budget.yaml:5:12  error  PLG-5101
  Budget/payments-budget spec.limits.task_usd = "20" exceeds limit spec.limits.budget.task_usd = "5" (set at {"column":14,"layer":"project","line":15,"source":"plugness.yaml"})
  hint: lower the value or raise the limit in Project.spec.limits
  ```

- **Omission is also an error (`PLG-5102`).** If `limits.budget` is set, every Blueprint must declare `budget`; if `limits.requires.egress: L3` is set, every Blueprint must set `requires.egress` to L3+. Defaults are checked too: if Egress's default 10 MiB exceeds `limits.net.max_response_bytes`, each Egress must specify a smaller cap explicitly.
- `deny_rules` are evaluated alongside every Blueprint's Policy and override team `allow` rules.

**Live mutability:** `immutable`. Edit `plugness.yaml` and re-validate and re-apply to change ceilings.

---

**Previous Chapter:** [Chapter 2. Defining Agents](02-define-agents.md) | **Next Chapter:** [Chapter 4. Connecting to the Outside](04-connect-outside.md) covers Web Gate, Egress Proxy, Private Connector, Knowledge Index, Result Cache, and Extensions.
