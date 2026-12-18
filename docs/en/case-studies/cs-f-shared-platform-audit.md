# CS-F A Shared Multi-Team Agent Platform and Audit

> Languages: **English** | [한국어](../../user/case-studies/cs-f-shared-platform-audit.md) | [简体中文](../../zh-CN/case-studies/cs-f-shared-platform-audit.md)

**Core question:** How do you hold multiple teams' Agents to one baseline and prove what happened later?

- **Features covered:** Agent Domain · Config Merge Order and `Project.limits` · Extension Rules · Agent Link · Agent Hub · Action Trail · Run Fingerprint
- **Related cases:** Reader ([CS-A](cs-a-first-agent-team.md)) · Credential Broker ([CS-B](cs-b-customer-data.md)) · Egress Proxy ([CS-C](cs-c-web-research.md)) · Live Config ([CS-E](cs-e-live-intervention.md)) · Artifact Store ([CS-A](cs-a-first-agent-team.md))
- **Verification status:** The full flow was run on both Codex and Claude Code with a mock model. Model responses and company systems were replaced by test servers.

## 1. Characters and Situation

**Oh Hyunwoo** is a platform governance engineer at a licensed electronic-finance fintech company. Two teams run Agents on the platform:

- **Payments team** runs a merchant settlement Agent that inspects settlement status and calls an FX-rate Agent when currency conversion is needed.
- **Customer Support team** runs a merchant inquiry Agent. To answer "Why is this week's settlement delayed?", it has to ask the Payments team's Agent.

Hyunwoo's job is to let both teams move independently while ensuring **nobody crosses the company baseline**. Every quarter, internal auditor **Yoon Garam** asks questions like: "On December 3, an Agent answered Merchant R's inquiry with 'settlement on hold.' Show me the evidence behind that answer and the exact rules in effect at that time."

This quarter also brought an incident: SOC analyst **Namgung Seon** spotted signs that a partner PG API key had leaked to an external repository.

## 2. Seven Incidents Without Plugness

At first, each team ran its own Agents while company-wide governance relied on existing infrastructure. Once team boundaries and audit requirements met, seven gaps surfaced.

### Incident 1: Team boundaries erode through shared accounts

- **Attempt**: To speed up support answers, the Support team reused a read-only settlement DB credential directly.

  ```env
  # support-bot/.env
  SETTLE_DB_URL=postgres://settle_ro:***@settle-db.internal/ledger
  ```

- **Result**: Separate harnesses developed diverging forbidden-command lists, and Support's Agent accessed Payments' database directly with no domain boundary.

### Incident 2: Teams overwrite shared config templates

- **Attempt**: The platform team published a recommended YAML template in a shared repo.

  ```yaml
  # teams/payments/agent-config.yaml (copied from template)
  max_task_budget_usd: 20   # recommended baseline was 5
  ```

- **Result**: Because templates were only suggestions, one team quietly raised its per-task cap to 4× the company ceiling.

### Incident 3: Service meshes miss Agent call loops

- **Attempt**: Payments wired two internal Agents together over standard HTTP endpoints.

  ```text
  settlement-agent → POST /fx-rate → fx-agent → POST /settlement-status → ...
  ```

- **Result**: The API gateway saw only individual HTTP calls, missing the Agent-level recursion loop until traffic spiked.

### Incident 4: Cross-team queries vanish in Slack

- **Attempt**: Support and Payments passed inter-Agent questions through a shared Slack channel.

  ```text
  @settlement-bot urgent: merchant M-20931 hold reason?
  ```

- **Result**: Unstructured or malformed messages failed to parse and disappeared unanswered with no dead-letter queue.

### Incident 5: Central logs cannot prove tamper-evidence

- **Attempt**: Teams shipped Agent logs into ELK and Splunk for search and retention.

  ```json
  { "ts": "2026-12-03T05:12:40Z", "agent": "settlement", "action": "get_status" }
  ```

- **Result**: Searching was easy, but during audit Hyunwoo could not answer: "How do you prove these logs were never altered after the fact?"

### Incident 6: Git history misses live runtime state

- **Attempt**: To reconstruct December 3's rules, Hyunwoo checked out the repository commit from that date.

  ```sh
  git checkout $(git rev-list -1 --before="2026-12-03" main)
  ```

- **Result**: Git did not capture live overrides, host binary versions, measured isolation levels, or extension code hashes active at runtime.

### Incident 7: Rotating a leaked key halts all Agent services

- **Attempt**: When a partner PG key leaked, rotating it required redeploying every Agent container holding the env var.

  ```sh
  kubectl rollout restart deploy/settlement-agent deploy/support-agent
  ```

- **Result**: Merchant inquiry handling stalled across teams during the rolling restart.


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

### 3.1 Lock the Company Baseline with `Project.limits`, WORM Trail, and Vault (Prevents Incidents 1, 2, 5, 6 & 7)

Shared DB credentials eroded team boundaries (**Incident 1**), and copied YAML templates let teams quietly quadruple their budgets (**Incident 2**) because governance was advisory rather than structural. In Plugness, Hyunwoo anchors the company floor in a single platform-managed `plugness.yaml` that every team config merges against in fixed order.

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

Four blocks inside this file address five incidents at once.

First, `domains` stamps every Workcell, Action Trail record, Ledger row, and artifact key with `payments` or `support`; any attempt to invoke a tool across domains is rejected first with `PLG-9009` (**Incident 1**).

Second, `limits` sets hard company ceilings—`task_usd: "5"`, `day_usd: "400"`, `max_turns: 120`, `link_depth: 2`, `requires: {fence: L3, egress: L3, policy: L2}`, allowed outbound hosts, and global `deny_rules` forbidding `pg_dump`/`mysqldump`. Any team Blueprint that exceeds a ceiling or omits a required `budget` or `requires` block fails `validate` with `PLG-5101` or `PLG-5102` before it can ever run (**Incident 2**).

Third, `retention` (`1825d` for 5-year compliance, `payload: redacted`) paired with `backends.trail: {extension: worm-trail-store}` writes hash-chained, log-before-execute records to WORM storage verifiable via `trail verify` (**Incident 5**). Alongside the trail, every run emits a Run Fingerprint capturing the exact snapshot ID, host binary version, live revision, measured isolation levels, and extension/Connector code hashes that Git history alone misses (**Incident 6**).

Fourth, `backends.secret: {extension: vault-secrets}` resolves `secret://` references inside the Connector per call rather than baking env vars into containers, so rotating a leaked key takes effect at `P1` with zero container restarts (**Incident 7**).

Company-wide operational rules—such as requiring human confirmation for settlement writes outside business hours—attach as hash-pinned `type: rule` Extensions.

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

Because `code_sha256` is verified on load and recorded in the Run Fingerprint, auditors can prove the exact rule binary that ran on any given date.

### 3.2 Scope Team Blueprints and Directional Agent Links (Prevents Incidents 1 & 3)

Inside `teams/payments/agents/`, the Payments team manages its own Blueprints and Egress rules without waiting on the platform team—yet every resource stays scoped to `domains: [payments]` and validated against `Project.limits` (**Incident 1**).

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

Notice how `links` eliminates the HTTP recursion loop of **Incident 3**. An API gateway or service mesh only sees isolated HTTP requests and cannot tell that `settlement` and `fx-rate` are calling each other in a circle. Agent Link restricts calls to declared `links.allow` edges (`settlement` may call `fx-rate`, while `fx-rate` has no `links` at all), tracks the full call chain to reject cycles immediately, and enforces `Project.limits.link_depth: 2` across the entire company.

### 3.3 Broker Cross-Team Messages Through Agent Hub (Prevents Incident 4)

Passing inter-Agent questions through a shared Slack channel failed in **Incident 4** because malformed messages quietly disappeared without a parser or dead-letter queue. Agent Hub replaces ad-hoc chat messages with a deterministic, model-free routing table.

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

Only explicitly declared `cross_domain: true` routes carrying allowed message types (`question` or `submit`) within `max_payload_bytes: 16384` are delivered. Any unlisted route, invalid message type, or schema violation is captured in the dead-letter queue with a structured failure reason instead of vanishing silently. Because the Hub runs without an LLM in the routing path and supports swappable Backend storage ([CS-D](cs-d-resident-service.md)), cross-team traffic remains predictable and auditable under load.

### 3.4 Execution and Results

#### Step 1: Reject Team Configs That Exceed Company Limits

When the Payments team tries to raise `task_usd` in `payments-budget` to `"20"`, `validate` blocks the change before deployment:

```sh
plugness --root . validate
```

```text
Configuration validation failed
teams/payments/agents/payments-budget.yaml:5:12  error  PLG-5101
Budget/payments-budget spec.limits.task_usd = "20" exceeds limit spec.limits.budget.task_usd = "5" (set at {"column":14,"layer":"project","line":15,"source":"plugness.yaml"})
hint: lower the value or raise the limit in Project.spec.limits
```

Notice that `PLG-5101` cites the exact file and line in `plugness.yaml` that owns the ceiling, so Payments must either split the task or request a platform limit change from Hyunwoo. Likewise, if a newly onboarded engineer adds a Blueprint and forgets `budget` or weakens `requires.egress`, the same validation step catches both:

```text
error  PLG-5102
Blueprint/refund-helper has no spec.budget, but limit spec.limits.budget.task_usd exists
error  PLG-5101
Blueprint/refund-helper spec.requires.egress = "L1" exceeds limit spec.limits.requires.egress = "L3"
```

#### Step 2: Enforce Domain, Link, and Hub Boundaries on a Live Inquiry

On December 3, Merchant R asks why this week's settlement has not arrived. An illustrative trace shows the allowed cross-team path:

```text
[support-bot@support] hub_send → settlement@payments  type question  route support-asks-settlement  ok
[settlement@payments] settle.get_status {merchant: M-20931}        allow
[settlement@payments] settle.get_hold_reason {merchant: M-20931}   allow
[settlement@payments] link → fx-rate@payments  chain [support-bot@support, settlement@payments]  depth 1  ok
[fx-rate@payments]    fx.get_rate {pair: USD/KRW}                  allow (egress api.fx-provider.example)
[settlement@payments] hub_send → support-bot@support  type submit   ok
[support-bot@support] draft: "Settlement is on hold until December 5 pending FX rate finalization for international payments."
```

Each boundary is verified along the way: `support-bot@support` sends a typed `question` over `support-asks-settlement`, `settlement@payments` calls `fx-rate@payments` at `depth 1` within `link_depth: 2`, and the answer returns as a typed `submit`.

Three negative cases from the same day show each guardrail refusing violations cleanly. First, if Support tries to call the settlement connector directly, Domain isolation blocks it before Policy even runs:

```text
[support-bot@support] settle.get_status  DENY  PLG-9009 domain_mismatch (support → payments)
```

Second, if an engineer tries to have `fx-rate` call `settlement` back, both the allowlist and cycle detection reject it:

```text
[fx-rate@payments] link → settlement@payments  DENY  not in link allowlist (fx-rate has no links)
                   (Even with an allowlist: chain already contains settlement@payments → cycle rejected)
```

Third, a malformed Hub message using an undeclared type (`"urgent"`) is preserved in the dead-letter queue (`dl-0412`) rather than silently dropped:

```text
[hub] message from support-bot@support type "urgent" → schema invalid (types) → dead-letter dl-0412
```

#### Step 3: Prove Tamper-Evidence and Reconstruct December 3 in Audit

In February 2027, internal auditor Yoon Garam asks for proof behind December 3's answer to Merchant R. Hyunwoo presents three verifiable artifacts.

First, verify that the WORM hash chain has not been altered:

```sh
plugness trail verify --domain payments
```

```text
trail payments: 1284551 records, seq 1..1284551, head sha256:c03e…71fa
chain: ok
```

`chain: ok` across all `1,284,551` records proves mathematically that no entry was edited or deleted after the fact.

Second, query the exact sequence of decisions, delegations, messages, and artifacts for task `sup-77120`:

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

Every row links the exact `rule`, `live_rev 41`, and artifact digest in chronological order.

Third, reconstruct the exact runtime configuration and code hashes in force at that moment via Reader:

```sh
plugness --json --domain payments read run_config --snapshot sha256:aa19…3e07
plugness --json --domain payments read effective_config --role settlement --snapshot sha256:aa19…3e07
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

This `fingerprint` block gives Yoon Garam everything Git history alone could not: the exact host binary (`claude 2.1.186`), snapshot ID, `live_revision_at_start: 39`, extension and Connector code digests, and measured `L3`/`L3`/`L2` isolation levels active when the answer was produced.

#### Step 4: Rotate a Leaked Key Without Stopping Any Agents

When SOC analyst Namgung Seon reports signs of a leaked partner PG key, Hyunwoo rotates the secret in Vault and tightens Egress live (using the `P1` live-tightening mechanism from [CS-E](cs-e-live-intervention.md)):

```text
[vault]  secret settle_db_ro, pg_partner rotated → v2
[broker] settle connector next call uses v2 (P1)          ← no restart
[live]   config_change rev 52 egress allow -= api.pg-partner.example  (tighten, P1)
[proxy]  api.pg-partner.example  403 (live rev 52)
```

Credential Broker fetches `v2` on the very next Connector call (`P1`), and Egress Proxy immediately returns `403` for `api.pg-partner.example` under `live rev 52`—containing the leak with zero container restarts and zero downtime for merchant support.

## 4. Incident-to-Control Summary

| Incident | Control | Effect |
| --- | --- | --- |
| Incident 1 (Shared accounts erode boundaries) | Agent Domain (`payments` / `support`) | Blocks cross-domain tool access first (`PLG-9009`) |
| Incident 2 (Teams override config templates) | `Project.limits` (`PLG-5101` / `PLG-5102`) | Fails validation when team budgets or isolation drop below floor |
| Incident 3 (Service meshes miss call loops) | Agent Link (`links.allow` + `link_depth: 2`) | Rejects unlisted edges, cycles, and excessive call depth |
| Incident 4 (Cross-team queries vanish in Slack) | Agent Hub (`cross-team.yaml` + dead-letter) | Enforces typed cross-domain routes; captures bad messages |
| Incident 5 (Logs lack tamper-evidence) | Action Trail (hash chain + WORM backend) | Logs before executing; `trail verify` proves chain integrity |
| Incident 6 (Git misses live runtime state) | Run Fingerprint + `read --snapshot` | Reconstructs exact snapshot, live rev, and code hashes |
| Incident 7 (Key rotation halts all Agents) | Credential Broker (`P1`) + Live Egress tighten | Rotates Vault keys and blocks leaked hosts with zero restarts |

---

**Next steps:** Explore detailed feature configuration in the [Agent Ecosystem User Guide](../ecosystem/README.md), or return to the [Case Studies Index](README.md).
