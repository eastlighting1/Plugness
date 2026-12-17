# CS-F A Shared Multi-Team Agent Platform and Audit

> Languages: **English** | [한국어](../../user/case-studies/cs-f-shared-platform-audit.md) | [简体中文](../../zh-CN/case-studies/cs-f-shared-platform-audit.md)

> **Core question:** How do you hold multiple teams' Agents to one baseline and prove what happened later?
> **Lead roles:** Agent Domain · Config Merge Order and `Project.limits` · Extension Rules · Agent Link · Agent Hub · Action Trail · Run Fingerprint
> **Supporting roles:** Reader (→ [CS-A](cs-a-first-agent-team.md)) · Credential Broker (→ [CS-B](cs-b-customer-data.md)) · Egress Proxy (→ [CS-C](cs-c-web-research.md)) · Live Config (→ [CS-E](cs-e-live-intervention.md)) · Artifact Store (→ [CS-A](cs-a-first-agent-team.md))
> **Verification status:** `Mock-model run`. The whole flow was run on Codex and Claude Code with the configuration in this document. Model responses and company systems were replaced by test servers.

## 1. Characters and Situation

**Oh Hyunwoo** is a platform governance engineer at a licensed electronic-finance fintech company. Two teams run Agents on the platform:

- **Payments team** runs a merchant settlement Agent that inspects settlement status and calls an FX-rate Agent when currency conversion is needed.
- **Customer Support team** runs a merchant inquiry Agent. To answer "Why is this week's settlement delayed?", it has to ask the Payments team's Agent.

Hyunwoo's job is to let both teams move independently while ensuring **nobody crosses the company baseline**. Every quarter, internal auditor **Yoon Garam** asks questions like: "On December 3, an Agent answered Merchant R's inquiry with 'settlement on hold.' Show me the evidence behind that answer and the exact rules in effect at that time."

This quarter also brought an incident: SOC analyst **Namgung Seon** spotted signs that a partner PG API key had leaked to an external repository.

## 2. Without Plugness

At first, each team operated its own Agents, while company-wide controls relied on existing infrastructure. Once team boundaries and audit requirements met, seven gaps surfaced.

First, team isolation and baseline enforcement eroded quickly. Letting each team run its own harness and config produced diverging "forbidden command" lists, and Support's Agent ended up reusing a read-only settlement DB account directly (**Incident 1**). Distributing a shared config template did not stop teams from overwriting it; one team raised its per-task budget to 4× the template (**Incident 2**). The API gateway and service mesh enforced service-to-service rules but had no visibility into the Agent call chain, so the FX Agent called the settlement Agent back in a loop and spiked traffic (**Incident 3**). Passing cross-team Agent queries over a shared Slack channel left unstructured messages flying back and forth, with malformed messages silently vanishing and queries going unanswered (**Incident 4**).

Auditability and incident response exposed three more blind spots. Central log aggregators like ELK or Splunk made search easy, yet nobody could answer Audit's question: "How do you prove these logs were never altered?" (**Incident 5**). Git history could not reconstruct what was **actually in effect** on December 3 either, because live overrides, host versions, and extension code versions were missing (**Incident 6**). Finally, when a key leaked, rotating it forced a full restart of every Agent service, halting merchant inquiry handling during the rollout (**Incident 7**).

Each tool is adequate in its own layer. What is missing are boundaries and tamper-evident records at the **Agent layer**.

## 3. Best Practice

The diagram below illustrates how `Project.limits` enforces the company baseline across the `support` and `payments` Domains, how Agent Hub and Agent Link control communication, and how an auditor verifies history via Action Trail, Run Fingerprint, and Reader.

```mermaid
flowchart LR
    Limits["Project.limits (company floor)"] -. "validates" .-> Sup
    Limits -. "validates" .-> Settle
    Sup["support Domain (support-bot@support)"] -- "Agent Hub (cross-domain routes)" --> Settle["payments Domain (settlement@payments)"]
    Settle -- "Agent Link (depth <= 2)" --> FX["fx-rate@payments"]
    Settle --> Trail["Action Trail (hash chain + WORM)"]
    Settle --> FP["Run Fingerprint (snapshot + code hashes)"]
    Trail --> Audit["Auditor + Reader (trail verify / read --snapshot)"]
    FP --> Audit
```

### 3.1 Configuration Files

```yaml
# plugness.yaml — Managed by the platform team (Hyunwoo)
apiVersion: plugness/v1alpha1
kind: Project
metadata: {name: fin-agent-platform}
spec:
  include: [.plugness/extensions/after-hours-write.yaml, .plugness/extensions/worm-trail-store.yaml,
            .plugness/extensions/vault-secrets.yaml,
            teams/payments/agents, teams/support/agents]   # Also load YAML files from team folders
  domains:
    - {id: payments, paths: [teams/payments]}
    - {id: support,  paths: [teams/support]}
  classes:
    standard: {model: claude-sonnet-5-5, max_turns: 40}
  limits:
    budget: {task_usd: "5", day_usd: "400"}
    max_turns: 120
    link_depth: 2
    requires: {fence: L3, egress: L3, policy: L2}
    net: {allow: [api.pg-partner.example, api.fx-provider.example, settle.internal.example], max_response_bytes: 1048576}
    deny_rules:
      - {id: no-raw-sql-export, tool: Bash, decide: deny,
         match: {argv: [{any: [pg_dump, mysqldump]}, "**"]}, reason: Raw DB dumps are forbidden}
  requires:
    hosts: {codex: {min: 0.175.0}}
  retention: {trail: 1825d, ledger: 1825d, sessions: 90d, payload: redacted}
  backends:
    trail:  {extension: worm-trail-store}
    secret: {extension: vault-secrets}
```

```yaml
# .plugness/extensions/after-hours-write.yaml — Company-wide extension rule
apiVersion: plugness/v1alpha1
kind: Extension
metadata: {name: after-hours-write}
spec:
  type: rule
  protocol: 1
  run: [node, plugness_ext/after-hours-write/main.mjs]   # Settlement write tools between 18:00–09:00 weekdays → ask
  timeout: 1s
  code_sha256: "0000000000000000000000000000000000000000000000000000000000000000"   # Actual value: hash computed from files under plugness_ext/<name>/. Refuses to load on mismatch.
```

```yaml
# teams/payments/agents/settlement.yaml — Managed by the Payments team
apiVersion: plugness/v1alpha1
kind: Blueprint
metadata: {name: settlement}
spec:
  purpose: Query and explain merchant settlement status.
  instructions: |-
    Answer settlement questions using the settlement connector.
    Ask fx-rate for currency conversion.
  handle: settlement@payments
  class: standard
  budget: payments-budget
  requires: {fence: L3, egress: L3, policy: L2}
  domains: [payments]
  tools: [settle.get_status, settle.get_hold_reason]
  secrets: {settle: [secret://settle_db_ro]}
  web: on               # HTTP calls of a Connector also go through Egress
  egress: settle-net    # allows only settle.internal.example and api.pg-partner.example
  links:
    allow: [{to: fx-rate}]
    max_depth: 2
  policy: [payments-policy]
  shield: [payments-shield]
```

```yaml
# teams/payments/agents/fx-rate.yaml
spec:
  handle: fx-rate@payments
  budget: payments-budget
  requires: {fence: L3, egress: L3, policy: L2}
  domains: [payments]
  tools: [fx.get_rate]
  secrets: {fx: [secret://fx_api]}
  web: on
  egress: fx-net
  fence: {fs: read_only, net: egress, shell: off}
  # No links: fx-rate cannot call any other Agent
```

```yaml
# teams/payments/agents/settle-net.yaml — fx-net follows the same shape
apiVersion: plugness/v1alpha1
kind: Egress
metadata: {name: settle-net}
spec:
  allow: [settle.internal.example, api.pg-partner.example]
  max_response_bytes: 1048576
  requires: L3
```

```yaml
# .plugness/routes/cross-team.yaml — Cross-team messages move only through the Hub routing table
apiVersion: plugness/v1alpha1
kind: Routes
metadata: {name: cross-team}
spec:
  hub:
    max_payload_bytes: 16384
    queue_limit: 500
    routes:
      - {id: support-asks-settlement, from: support-bot@support, to: settlement@payments,
         types: [question], cross_domain: true}
      - {id: settlement-answers, from: settlement@payments, to: support-bot@support,
         types: [submit], cross_domain: true}
```

### 3.2 Execution and Results

**1. Payments tries to raise its budget.** The Payments team raises `task_usd` in `payments-budget` to `"20"`:

```sh
plugness --root . validate
```

```text
Configuration validation failed
teams/payments/agents/payments-budget.yaml:5:12  error  PLG-5101
Budget/payments-budget spec.limits.task_usd = "20" exceeds limit spec.limits.budget.task_usd = "5" (set at {"column":14,"layer":"project","line":15,"source":"plugness.yaml"})
hint: lower the value or raise the limit in Project.spec.limits
```

The Payments team must either request an increase from Hyunwoo or split the work. A team config cannot silently override a company ceiling.

If a newly onboarded teammate adds another Blueprint and forgets `budget` and `requires`, the same validation step catches it:

```text
error  PLG-5102
Blueprint/refund-helper has no spec.budget, but limit spec.limits.budget.task_usd exists
error  PLG-5101
Blueprint/refund-helper spec.requires.egress = "L1" exceeds limit spec.limits.requires.egress = "L3"
```

**2. A merchant inquiry crosses team boundaries.** On December 3, Merchant R asks, "Why hasn't this week's settlement arrived?" An illustrative trace:

```text
[support-bot@support] hub_send → settlement@payments  type question  route support-asks-settlement  ok
[settlement@payments] settle.get_status {merchant: M-20931}        allow
[settlement@payments] settle.get_hold_reason {merchant: M-20931}   allow
[settlement@payments] link → fx-rate@payments  chain [support-bot@support, settlement@payments]  depth 1  ok
[fx-rate@payments]    fx.get_rate {pair: USD/KRW}                  allow (egress api.fx-provider.example)
[settlement@payments] hub_send → support-bot@support  type submit   ok
[support-bot@support] draft: "Settlement is on hold until December 5 pending FX rate finalization for international payments."
```

That same day, if the Support Agent tries to read the settlement DB directly, the Domain check blocks it first:

```text
[support-bot@support] settle.get_status  DENY  PLG-9009 domain_mismatch (support → payments)
```

If a Payments engineer tries to make `fx-rate` call `settlement` back to "also check settlement status," the cycle is rejected:

```text
[fx-rate@payments] link → settlement@payments  DENY  not in link allowlist (fx-rate has no links)
                   (Even with an allowlist: chain already contains settlement@payments → cycle rejected)
```

A malformed Hub message goes to the dead-letter queue:

```text
[hub] message from support-bot@support type "urgent" → schema invalid (types) → dead-letter dl-0412
```

**3. February 2027, audit.** To answer Yoon Garam's question, Hyunwoo presents three pieces of evidence.

First, prove the records have not been tampered with:

```sh
plugness trail verify --domain payments
```

```text
trail payments: 1284551 records, seq 1..1284551, head sha256:c03e…71fa
chain: ok
```

Second, inspect what actually happened during that task:

```sh
plugness trail query --domain payments --task sup-77120 --limit 50
```

```text
seq 902114  2026-12-03T05:12:40.114Z  decision    settle.get_status       allow   live_rev 41  rule payments-policy/read-status
seq 902115  2026-12-03T05:12:41.020Z  decision    settle.get_hold_reason  allow   live_rev 41  rule payments-policy/read-hold
seq 902118  2026-12-03T05:12:43.871Z  delegation  settlement → fx-rate    link    live_rev 41  depth 1
seq 902121  2026-12-03T05:12:58.402Z  message     submit                          live_rev 41  {"summary":"…"}
seq 902122  2026-12-03T05:12:58.467Z  artifact    payments/sup-77120/workcell.diff  put  live_rev 41  sha256:e3b0c44298fc
```

Third, reconstruct the exact configuration and runtime environment in force at the time:

```sh
plugness --json read run_config --snapshot sha256:aa19…3e07
plugness --json read effective_config --role settlement --snapshot sha256:aa19…3e07
```

```json
{
  "plugness_version": "0.1.0",
  "host": {"name": "claude", "binary_version": "2.1.186"},
  "blueprint_hash": "sha256:5d0c…",
  "snapshot_id": "sha256:aa19…3e07",
  "extension_code_hashes": {"after-hours-write": "sha256:77f1…"},
  "connector_code_hashes": {"settle": "sha256:0b4e…", "fx": "sha256:e912…"},
  "live_revision_at_start": 39,
  "price_table_version": "2026-12",
  "measured_levels": {"FNC": "L3", "EGR": "L3", "POL": "L2"}
}
```

This shows only the `fingerprint` part. Yoon Garam receives concrete proof: "That answer came from these rules, this code, and this configuration, and the trail has not been altered."

**4. Key-leak incident.** Namgung Seon reports signs of a leaked partner PG key. Hyunwoo responds without stopping any Agents:

```text
[vault]  secret settle_db_ro, pg_partner rotated → v2
[broker] settle connector next call uses v2 (P1)          ← no restart
[live]   config_change rev 52 egress allow -= api.pg-partner.example  (tighten, P1)
[proxy]  api.pg-partner.example  403 (live rev 52)
```

## 4. Walkthrough

### Piece 1. One Domain per Team—Checked First on Every Evaluation

```yaml
domains:
  - {id: payments, paths: [teams/payments]}
  - {id: support,  paths: [teams/support]}
```

- **What was done.** Each team has its own Agent Domain. Starting a session requires a Domain ID, and every resource (Workcells, Trail records, Ledger rows, and artifact keys) is tagged with its Domain ID. The policy engine checks `request domain == target domain` first.
- **Teams own their own files.** Team configs live under `teams/<team>/agents/` and are loaded via `include` in the company `plugness.yaml`. Teams edit only their own folder, while company caps and shared rules stay in the platform file. Everything validates together into a single snapshot.
- **Why it is needed.** **Incident 1** happened because account sharing eroded team boundaries. Different Domains cannot access each other's data or Agents; approved cross-team exchanges go strictly through the Hub (Piece 5). Domain is immutable mid-session.

### Piece 2. Team Configs Cannot Cross the Company Baseline

```yaml
limits:
  budget: {task_usd: "5", day_usd: "400"}
  requires: {fence: L3, egress: L3, policy: L2}
  deny_rules: [...]
```

- **What was done.** Configuration merge order is fixed: Plugness defaults → `plugness.yaml` → Blueprint → runtime arguments, with later layers overriding earlier ones, except that any value exceeding `Project.limits` fails validation instead of overriding. `deny_rules` layer on top of every team's policies as hard denies.
- **Why it is needed.** **Incident 2** happened because templates were merely recommendations. Here, a config that exceeds limits cannot even build a snapshot (Section 3.2 ①). Inside those bounds, teams remain autonomous: Payments manages its own policies and Blueprints.
- **Omissions are errors too.** When the company sets a budget limit, every Blueprint must declare a `budget` (`PLG-5102`), and its required enforcement levels must meet or exceed the company floor. An omitted requirement defaults to `L1`, which is weaker than `L3` and fails (`PLG-5101`). Leaving a field blank never bypasses the baseline.

### Piece 3. Company Policies Beyond the Rule Language—As Strictly Narrowing Extensions

```yaml
kind: Extension
spec: {type: rule, run: [node, plugness_ext/after-hours-write/main.mjs], timeout: 1s}
```

- **What was done.** Time-based rules like "require approval for settlement writes after 18:00 on weekdays" are added as a company-wide Extension rule.
- **Why it is needed.** Extension code can only tighten a verdict; the final outcome is the stricter of the rule verdict and the extension verdict. Adding a company extension can never allow something a team policy forbade. Timeouts and exceptions fail closed (`deny`). Extension code hashes are recorded in the Fingerprint so audits can prove exactly which code made the decision. For a monetary threshold example, see [CS-B](cs-b-customer-data.md).

### Piece 4. Direct In-Team Calls Have Fixed Direction and Depth

```yaml
# settlement.yaml                         # fx-rate.yaml
links:                                    # no links
  allow: [{to: fx-rate}]
  max_depth: 2
```

- **What was done.** Agent Link lets one Agent call another like a tool. Allowlists are directional (`caller → callee`), the call chain travels with every message, and revisiting any Handle already in the chain is rejected. Inputs and outputs are schema-validated, and `link_depth: 2` caps chain depth company-wide.
- **Why it is needed.** The loop in **Incident 3** happened because the service mesh did not know the Agent call chain. Link allowlists and depth limits can only be tightened at runtime.

### Piece 5. Cross-Team Messages Move Only Through the Hub Routing Table

```yaml
routes:
  - {id: support-asks-settlement, from: support-bot@support, to: settlement@payments,
     types: [question], cross_domain: true}
```

- **What was done.** Cross-Domain messages are brokered by Agent Hub, which uses no model, only a routing table. The message envelope (`from`, `to`, `task_id`, `type`, `payload`, `chain`) is pinned to the Plugness version. Unlisted routes, disallowed types, and schema errors go to the dead-letter queue instead of being delivered.
- **Why it is needed.** **Incident 4** happened because an unstructured channel swallowed failures. Dead-lettered messages remain inspectable with their failure reasons. Support never sees settlement data directly; it can only send a `question`, and Payments replies with a `submit`. Link is for direct calls within a team; Hub is for brokered communication across teams.
- **Changes.** The routing table lives outside sessions, so it can be updated freely for the next message. The message schema is immutable. Queue storage can be swapped via a Backend ([CS-D](cs-d-resident-service.md)).

### Piece 6. Tamper-Evident Records—Log Before Execute

```yaml
retention: {trail: 1825d, payload: redacted}
backends: {trail: {extension: worm-trail-store}}
```

- **What was done.** Action Trail is append-only and hash-chained, recording the Live Config revision used for each decision. On both hosts, the record is written first and execution is allowed second. Retention is 5 years with PII-redacted payloads, backed by the company's WORM storage adapter.
- **Why it is needed.** `trail verify` directly answers **Incident 5** ("how do you prove nothing was altered?"): mutating a single record breaks the chain. Because logging precedes execution, no action occurs unrecorded; if logging fails, execution is blocked.

### Piece 7. Retrieve the Exact Configuration From That Day

```sh
plugness read run_config --snapshot sha256:aa19…3e07
plugness read effective_config --role settlement --snapshot sha256:aa19…3e07
```

- **What was done.** Every session writes a Run Fingerprint capturing Plugness/SDK/CLI versions, Blueprint hash, merged config hash, Extension and Connector code hashes, starting Live Config revision, price table version, and measured enforcement levels. Reader can query **the snapshot pinned to that run**, not just the latest config.
- **Why it is needed.** **Incident 6** happened because Git only knows declared config. Fingerprint + snapshot queries prove what was **actually applied**. Because Agent outputs are non-deterministic, you cannot replay the exact phrasing, but you can prove the result stayed strictly inside the same boundaries.

### Piece 8. Respond to Incidents Without Stopping—Always Tightening

```text
[broker] settle connector next call uses v2 (P1)
[live]   egress allow -= api.pg-partner.example  (tighten, P1)
```

- **What was done.** Secret values rotate freely at runtime because Connectors fetch them from Credential Broker on every call. Tightening the Egress allowlist applies immediately.
- **Why it is needed.** **Incident 7** happened because keys were baked into running processes. Here, key rotation takes effect on the next call and compromised destinations are blocked on the next request. By contrast, the **binding** between a Connector and a secret reference is immutable; pointing a Connector at a different secret still requires a new session. Full live-change rules are covered in [CS-E](cs-e-live-intervention.md).

## 5. Boundaries of This Case

- Each team decides what to build with Agents. The platform provides the baseline and the audit trail.
- Trail covers the Agent layer; it does not replace audit logs in other layers such as DB access logs or network logs.
- Infrastructure like WORM storage and Vault is provided by the company; Plugness consumes them through Backend interfaces.
