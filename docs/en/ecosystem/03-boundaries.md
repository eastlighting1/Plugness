# 3. Setting Boundaries

> Languages: **English** | [한국어](../../user/ecosystem/03-boundaries.md) | [简体中文](../../zh-CN/ecosystem/03-boundaries.md)

This chapter covers the features that restrict **what an Agent can reach**, **what actions it can take**, and **what content enters and leaves**.

| Feature | Question | Unit of Judgment |
|---|---|---|
| [Enforcement Levels](#31-enforcement-levels-l0l3) | Is this control actually enforced on this host? | Session start |
| [Tool Fence](#32-tool-fence) | Which tools, paths, and networks can it reach? | Entire session |
| [Action Policy](#33-action-policy) | Is this call allowed with these arguments? | Single call |
| [Input Shield](#34-input-shield) | Could incoming content act like an instruction? | Single input |
| [Output Shield](#35-output-shield) | Does the output contain secrets, PII, or unauthorized edits? | Single output |
| [Credential Broker](#36-credential-broker) | Are credentials kept invisible to the Agent? | Single connector call |
| [Project.limits](#37-projectlimits-organizational-baseline) | What ceiling can no team config exceed? | Config validation |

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
| L2 | Followed only by cooperative programs | Proxy environment variables; programs that ignore them can bypass |
| L3 | OS/network-level enforcement | Sandbox network block; container policy allowing only the proxy |

### Declaring Required Levels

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

| Field | Target |
|---|---|
| `requires.fence` | Filesystem and shell boundaries ([3.2](#32-tool-fence)) |
| `requires.egress` | External network boundary ([4.2](04-connect-outside.md#42-egress-proxy)) |
| `requires.policy` | Degree to which pre-call decisions happen per argument ([3.3](#33-action-policy)). Calls that Plugness decides itself are L2, and both hosts can reach L2 |

- A Blueprint requiring a lower level than Project is an error (`PLG-6008`).
- You can specify host version ranges in `Project.requires.hosts`, e.g., `codex: {min: 0.175.0}`.

### Measurement

```powershell
plugness doctor --host codex --probe --require L3
```

`doctor --probe` tests whether blocking actually occurs on the given host, version, and configuration. The result is `measured`, `failed`, or `unknown`. Measurement results are preserved together with fingerprints of the executable, manifest, and configuration. If the host version or configuration changes, past measurements are no longer valid evidence for the new setup.

**When measured is below required.**

| `on_unavailable` | Outcome |
|---|---|
| `reject_assignment` (default) | Refuses to start the session. Assignment rejection is a normal outcome, not an execution success |
| `warn` | Logs a warning and starts anyway. Do not use for security-sensitive roles |

Plugness cannot prevent a host from starting a session outside Plugness. In that case, hooks deny every call (`PLG-9008`, `PLG-9010`).

> **Caution.** When measurement returns `failed` or `unknown`, do not lower the required level to work around it—fix the failing control. Roles that must remain read-only, such as reviewers, should require L3 with `reject_assignment`.

## 3.2 Tool Fence

**Fence defines what targets an Agent can reach (file paths, shell, network).** It does not inspect call contents; content judgment is handled by [Action Policy](#33-action-policy).

```yaml
spec:
  fence:
    fs: workcell      # read_only | workcell | paths
    shell: off        # on | off
    net: off          # off | egress
    paths: []         # allowed paths when fs: paths
```

| Field | Value | Default | Meaning |
|---|---|---|---|
| `fs` | `read_only` | | No writes. Listing a write tool in `tools` produces `PLG-6001` |
| | `workcell` | ✔ | Read and write only inside its own [Workcell](02-define-agents.md#27-workcell) |
| | `paths` | | Only paths listed in `paths`. Paths outside the project root and shared path produce `PLG-6026` |
| `shell` | `on` / `off` | `off` | Whether shell tools are enabled. Listing a shell tool while `off` produces `PLG-6012` |
| `net` | `off` / `egress` | `off` | When `egress`, outbound traffic goes only through [Egress Proxy](04-connect-outside.md#42-egress-proxy). Missing an Egress reference produces `PLG-6010` |

**Per-host application.** Fence is applied via host options at session start. On both hosts, the paths of file tools are checked on every call (L1). Shell commands on Codex also run inside the OS sandbox. If you need stronger isolation, write `requires: {fence: L3}` in the Blueprint and set a container image ([Chapter 1](01-getting-started.md#l3-isolation-in-a-container)). The whole host then runs in a container.

**Violations.** Calls outside the Fence are denied with `PLG-9017`.

**Live mutability:** Fence itself is `immutable`. To narrow access mid-run, tighten Action Policy.

## 3.3 Action Policy

**Policy decides `allow`, `ask` (human approval), or `deny` for each tool call.** If Fence defines "what can be reached," Policy decides "whether this action with these arguments is allowed."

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
    - {id: git-readonly, tool: Bash, decide: allow,
       match: {argv: [git, {any: [status, diff, log]}, "**"]}}
    - {id: no-force-push, tool: Bash, decide: deny,
       match: {argv: [git, push, "**"]}, reason: Humans perform pushes}
```

### Evaluation Order

1. Check Domain match (mismatch denies immediately, `PLG-9009`)
2. Check that the tool is in Tool Port (otherwise `PLG-9016`)
3. Check Fence (outside denies with `PLG-9017`)
4. **Rule evaluation**: Walk the Blueprint's `policy` list in order, and each policy's `rules` in order; use the **first matching rule**. If no rule matches, `deny` (`PLG-9007`)
5. If Extension rules are attached, evaluate them as well and take the stricter decision
6. If Live Config policies exist, evaluate them as well and take the stricter decision
7. Record the decision in Action Trail. **If recording fails, deny** (`PLG-9005`)

### Rule Structure

| Key | Required | Meaning |
|---|---|---|
| `id` | ✔ | Rule ID unique within the project; recorded in Trail as `rule:<id>` |
| `tool` | ✔ | Exact tool name; wildcards not allowed |
| `decide` | ✔ | `allow`, `ask`, or `deny` |
| `match` | | Condition; if omitted, applies to all calls of that tool |
| `reason` | | Explanation returned to the host and human |

There is no `default` key to change the fallback decision. Unmatched calls are always denied.

### Conditions (`match`)

| Condition | Target | Example |
|---|---|---|
| `argv` | Shell command tokens | `[git, {any: [status, diff]}, "**"]` |
| `path` | File path (when extractable from the tool) | `{within: workcell}`, `{within: shared}`, `{within: ./src}`, `{glob: ["src/**/*.py"]}` |
| `url` | URL `scheme`, `host`, `port`, `path` | `{host: {glob: "*.example.com"}}` |
| `arg` | JSON pointer value in tool input | `{pointer: /kind, equals: shipping_delay_3000}` |
| `all`, `any`, `not` | Boolean combinators | `{all: [{...}, {...}]}` |

- `arg` supports only `equals`, `in`, `glob`, and `matches` (regex). **There is no numeric comparison.** Conditions like "100,000 KRW or more" are written as Extension rules ([4.6](04-connect-outside.md#46-extension)).
- Regular expressions run on a non-backtracking engine and are limited to 1024 characters. Inline flags like `(?i)` are not supported; express case-insensitivity with character classes like `[Ii]gnore`.
- Using `path` or `url` on a built-in tool requires the host manifest to define how to extract paths/URLs from that tool's input. Because `validate` cannot verify this, it ends with "Validation evidence incomplete" (deferred check `CHK-6013`), which is finalized in `plan --host`. If you know the input field name, using `arg` with a JSON pointer (e.g., `{pointer: /file_path, glob: "src/**"}`) validates immediately. `argv` is used only with shell tools and Connector tools.
- Paths are normalized and compared segment by segment—not by string prefix—so `/work/x-evil` does not match `/work/x`. Comparisons are case-insensitive on Windows.

### Shell Commands

Shell commands are parsed into **tokens**, not matched as raw strings.

- `*` matches one token, `**` matches zero or more remaining tokens, and `{any: [a, b]}` matches one of the listed values.
- Commands chained with `;`, `&&`, `||`, or `|` are evaluated individually, and the strictest decision wins.
- Syntax the parser cannot understand (variables, `$( )`, backticks, unquoted `*`, here-documents, redirections such as `>`) never matches any `argv` rule and results in `deny` or `ask`—**never `allow`**.
- PowerShell commands are tokenized the same way. Windows PowerShell 5.1 has no `&&`, so join commands with `;`.
- If the Workcell is a Git worktree, the repository data is outside the isolated area. So inside a container or in the Codex shell, `git` commands do not work even when they are allowed. If an Agent needs `git`, use `workcell.mode: copy` or expose the needed commands through a Command Connector ([4.3](04-connect-outside.md#43-private-connector)).

### Warnings

| Code | Situation |
|---|---|
| `PLG-6003` | Rule shadowed by an earlier rule and never evaluated |
| `PLG-6004` | Rule allowing a shell tool unconditionally or with only `**` |
| `PLG-6013` | Rule conditioning on an input field the tool does not have (never matches) |

### Human Approval (`ask`)

A call that gets an `ask` decision does not run and waits for a human. The work status becomes `waiting(approval)`.

```powershell
plugness approve --list
plugness approve apr-28
plugness deny apr-28 --reason "Do not touch production settings"
```

Built-in tools of both hosts, Connectors, and Plugness tools all wait in the same way. If you approve, only that one call runs. If you deny it or `approvals.timeout` passes, the model receives a denial ([Chapter 7](07-intervene-live.md)).

### Decisions on Codex Tools

In a Codex session started by Plugness, tools such as `Read`, `apply_patch`, and `PowerShell` are also run by Plugness, not by Codex. So every call is decided by its arguments, exactly as on Claude Code. If opening the whole shell is too much, turn the shell off (`fence.shell: off`) and expose only the needed commands through a Command Connector. A Codex session started directly, without Plugness, does not get these decisions.

### Live Mutability

| Change | Tier | Reflection |
|---|---|---|
| Adding or tightening rules | `tighten-only` | P1 (next tool call). Same on both hosts |
| Loosening beyond start policy | — | Next session (P4) |

Evaluation runs both the start policy and Live policy and takes the stricter decision. Thus writing `allow` in Live Config can never loosen beyond the start policy ([7.2](07-intervene-live.md#72-change-tiers)).

## 3.4 Input Shield

**Input Shield inspects all text entering an Agent.** User requests, tool results, retrieval results, and messages from other Agents are all inspected. Its goal is to block or mark data that attempts to act as instructions (prompt injection).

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

| Field | Default | Meaning |
|---|---|---|
| `input.patterns[]` | `[]` | `id`, `regex`, `action` (`flag` · `block`), `applies_to` |
| `applies_to` | All four | `user`, `tool_result`, `retrieval`, `agent_message` |
| `input.max_bytes` | 1 MiB | Maximum input size |
| `input.allowed_mime` | Text types | Allowed MIME types |
| `input.classifier` | None | Classifier score `flag_threshold` and `block_threshold` |
| `on_flag` | `mark` | How to handle `flag`ged input |

### `flag` and `on_flag`

| `on_flag` | Result | When to Use |
|---|---|---|
| `mark` | Delivers input tagged as "suspicious data" | When the task requires reading external documents (research) |
| `ask` | Escalates subsequent decisions after that input to human approval | When marking alone is not enough |
| `deny` | Rejects the input | When work must stop upon seeing flagged input |

A pattern with `action: block` blocks the input regardless of `on_flag`. If user input is blocked, that turn does not start (`PLG-9033`).

### Behavior

- External data is wrapped in fixed delimiters with a provenance tag so the model can distinguish "this part is data."
- A classifier outputs only a score; the decision uses fixed thresholds. **Classifier errors or timeouts block** (`PLG-9032`). Using a classifier requires `Project.backends.classifier` (`PLG-6025`).
- User input is inspected before it is sent to the model, and tool results before they are returned to the model. This is the same on both hosts.

> **Defense in depth.** Patterns catch only known phrasing. Combine Input Shield with action-stage controls (Policy `ask`, Extension rules) and output-stage controls (Output Shield) so that an injection slipping past marking still cannot cause harm.

**Live mutability:** Adding patterns, tightening thresholds, and tightening `on_flag` are `tighten-only`, P1.

## 3.5 Output Shield

**Output Shield inspects results leaving an Agent.** It checks for secrets, PII, and unauthorized file edits. Any single violation blocks result delivery.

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

| Field | Default | Meaning |
|---|---|---|
| `output.allowed_paths` | `["**"]` | Paths the diff is allowed to modify |
| `output.pii.patterns[]` | `[]` | PII regular expressions (`id`, `label`, `regex`) |
| `output.external` | `false` | When `true`, also runs the external scanner in `Project.backends.scanner` |

### Behavior

- Built-in checks cover two areas: **raw secret value matching** against secrets held by Credential Broker, and **PII regexes**.
- The file list of the Workcell diff is checked against `allowed_paths`. For example, if an implementer edits test files, delivery is blocked.
- The external scanner receives the final answer and the new contents of changed files. Scanner errors, timeouts, or malformed responses count as violations (`PLG-9034`). The scanner version is recorded in the Run Fingerprint.
- If violations remain after exhausting retries, delivery is permanently blocked (`PLG-9035`). If content keeps changing after inspection, `PLG-9036` is raised.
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

- `secrets` maps "Connector name → `secret://name` references." Never put raw secret values in configuration. Values that look like plaintext secrets cause a validation error (`PLG-6005`) without printing the value.
- A secret used by a Connector that is not mapped in the Blueprint causes `PLG-4005`; a reference unknown to the secret store causes `PLG-4006` at `plan` time.
- On each call, the secret is fetched from the Broker and passed only to the Connector process. Return values and audit records mask it.
- Environment variables for Agent sessions are built strictly from an allowlist.
- If a secret cannot be retrieved, the call fails (`PLG-9030`) without falling back to another source.
- File-based secret stores must live in a private location outside Workcells and shared paths.

**Live mutability:** The mapping between Connectors and secrets is `immutable`. The secret value itself (key rotation) is `free`, P1—the next call uses the new key.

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
| `budget.*_usd` | Budget ceilings | Must be ≤ limit |
| `max_turns` | Class `max_turns` | ≤ limit |
| `link_depth` | Blueprint `links.max_depth` | ≤ limit |
| `requires.*` | Blueprint and Egress required enforcement levels | ≥ limit |
| `tools` | Tools in Blueprints and delegation tables | Subset |
| `fence.fs`, `fence.shell` | Blueprint Fence | Equal or stricter |
| `net.*` | Egress allowlists, response sizes, web usage | Subset / ≤ limit |
| `deny_rules` | All Blueprint decisions | Deny rules always evaluated alongside |

### Behavior

- Exceeding a limit is never clamped—it is a **configuration error** (`PLG-5101`). The error reports the value, the limit, and where the limit was defined:

  ```text
  teams/payments/agents/payments-budget.yaml:5:12  error  PLG-5101
  Budget/payments-budget spec.limits.task_usd = "20" exceeds limit spec.limits.budget.task_usd = "5" (set at {"column":14,"layer":"project","line":15,"source":"plugness.yaml"})
  hint: lower the value or raise the limit in Project.spec.limits
  ```

- **Omission is also an error.** Omitting a limited field does not fall back to defaults (`PLG-5102`). For example, if `limits.budget` is set, every Blueprint must declare `budget`; if `limits.requires.egress: L3` is set, every Blueprint must explicitly set `requires.egress` to L3 or higher. Values produced by defaults are checked too: if Egress's default `max_response_bytes` (10 MiB) exceeds `limits.net.max_response_bytes`, each Egress must specify a smaller value explicitly.
- `deny_rules` are evaluated alongside every Blueprint's Policy. Even if a team Policy says `allow`, these rules deny.

**Live mutability:** `immutable`. To change ceilings, edit `plugness.yaml` and re-validate and re-apply.
