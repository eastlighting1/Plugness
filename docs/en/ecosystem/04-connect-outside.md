# 4. Connecting to the Outside

> Languages: **English** | [한국어](../../user/ecosystem/04-connect-outside.md) | [简体中文](../../zh-CN/ecosystem/04-connect-outside.md)

This chapter covers connecting Agents to the public web, internal services, company knowledge, and project code. The same principles apply to every connection:

- **Open narrowly.** Expose only the required targets and operations.
- **Inspect everything coming in.** Every result arriving through a connection passes through Input Shield.
- **Record everything going out.** Every request and call is recorded in Action Trail.

| Feature | Connection Target | Config |
|---|---|---|
| [Web Gate](#41-web-gate) | Public internet | `Blueprint.spec.web` |
| [Egress Proxy](#42-egress-proxy) | All outbound connections | `.plugness/egress/` |
| [Private Connector](#43-private-connector) | One internal service | `.plugness/connectors/` |
| [Knowledge Index](#44-knowledge-index) | Internal documents | `.plugness/knowledge/` |
| [Result Cache](#45-result-cache) | Reusing prior results | `.plugness/caches/` |
| [Extension](#46-extension) | Custom project code | `kind: Extension` + `plugness_ext/` |

## 4.1 Web Gate

**Web Gate is the gateway to the public internet.** Because it is the widest access path and the largest contamination entry point, it is closed by default.

```yaml
# .plugness/blueprints/scout.yaml (excerpt)
spec:
  tools: [WebFetch]
  web: on
  egress: research-net
  fence: {fs: read_only, net: egress, shell: off}
  requires: {egress: L3}
  shield: [research-shield]
```

**Rules.**

- Setting `web: on` requires an `egress` reference (`PLG-6010`). All web requests pass through Egress Proxy, and all responses pass through Input Shield.
- Web calls by an Agent with `web: off` are denied with `PLG-9018`.
- For roles that must read web content, such as research Agents, pair this with Input Shield's `on_flag: mark` ([3.4](03-boundaries.md#34-input-shield)).

**Live mutability.**

| Change | Allowed | Reflection |
|---|---|---|
| `off → on` | No (`immutable`) | Next session |
| `on → off` | `tighten-only` | Claude Code P1 (hook denies web tool calls), Codex P2 (resume with network-off sandbox) |

## 4.2 Egress Proxy

**Egress Proxy mediates every outbound connection initiated by an Agent.** It enforces domain allowlists and size limits, and funnels all outbound paths through one point.

```yaml
# .plugness/egress/research-net.yaml
apiVersion: plugness/v1alpha1
kind: Egress
metadata: {name: research-net}
spec:
  allow:
    - dart.fss.or.kr
    - "*.rival-a.example"
    - news.trusted-wire.example
  ports: [443]
  max_response_bytes: 2097152
  requires: L3
```

| Field | Default | Meaning |
|---|---|---|
| `allow` | — | Allowed hosts. Wildcard patterns like `*.example.com` are supported. Do not put IP addresses here (`PLG-6018`) |
| `allow_ip` | `[]` | Targets that must be reached by IP |
| `ports` | `[80, 443]` | Allowed ports |
| `max_request_bytes` | 1 MiB | Maximum request size |
| `max_response_bytes` | 10 MiB | Maximum response size |
| `requires` | `L1` | Minimum enforcement level for this Egress |

### Behavior

- A local loopback proxy starts per session. The proxy address and credentials are passed only to the host execution environment.
- Requests outside the allowlist receive 403. Every request—allowed or denied—is logged in Action Trail.
- **A proxy alone does not stop bypasses.** Proxy environment variables are respected only by cooperative programs (L2). To stop programs that ignore the proxy, you need sandbox network blocking or container policies (L3). With `requires: L3`, `doctor` probes enforcement and refuses to start the session if L3 is not met.

```text
# doctor output example (illustrative)
egress  required L3  measured L2  (proxy env only; direct socket not blocked)
PLG-9008 measured level L2 is below the required L3; all calls are denied
```

**Live mutability:** Allowlists and size limits are `tighten-only`, P1. The proxy reads Live Config on every request; the effective allowlist is the intersection of the start value and the Live value.

```powershell
plugness live set "Egress/research-net:spec.allow" '["dart.fss.or.kr"]' --scope domain --id strategy
```

## 4.3 Private Connector

**A Private Connector is a narrow bundle of tools connected to a single internal service.** The Agent calls predefined operations without knowing the service's address or credentials.

**Why Connectors instead of generic tools.** Giving an Agent a generic HTTP client or DB client lets it construct arbitrary URLs or SQL. A Connector fills parameters into fixed request templates, making what is possible explicit in configuration.

### HTTP Connector Example

```yaml
# .plugness/connectors/orders.yaml
apiVersion: plugness/v1alpha1
kind: Connector
metadata: {name: orders}
spec:
  type: http
  base_url: https://orders.internal.example
  auth: {scheme: bearer, secret: secret://orders_api}
  timeout: 5s
  tools:
    - name: get_order
      description: Retrieve status for a single order linked to a ticket.
      method: GET
      path: /v2/orders/{order_id}
      input:
        type: object
        properties: {order_id: {type: string, pattern: '^ORD-[0-9]{8}$'}}
        required: [order_id]
        additionalProperties: false
      returns: [order_id, status, items, shipping.eta]
      max_bytes: 8192
    - name: issue_refund
      description: Issue a refund for a misdelivered order.
      method: POST
      path: /v2/refunds
      input:
        type: object
        properties:
          ticket_id: {type: string}
          order_id: {type: string, pattern: '^ORD-[0-9]{8}$'}
          amount: {type: integer, minimum: 1}
        required: [ticket_id, order_id, amount]
        additionalProperties: false
      returns: [refund_id, status, amount]
      write: true
      idempotency: {key: ticket_id}
      status: {path: "/v2/refunds/by-ticket/{ticket_id}"}
```

In a Blueprint, reference them as `<connector>.<tool>`:

```yaml
spec:
  tools: [orders.get_order, orders.issue_refund]
  secrets: {orders: [secret://orders_api]}
```

### Connector Types

| `type` | Target | Required Connector Fields | Required Tool Fields |
|---|---|---|---|
| `http` | Internal HTTP API | `base_url` | `path` (+ `method`, `params`, `headers`, `body`) |
| `sql` | Database | `driver`, `target` | `query` (+ `max_rows`) |
| `command` | Local command | — (`cwd`, `env` optional) | `argv` (+ `output`, `ok_exit`) |
| `file` | File store | `root` | `op` (`read` · `list`), `path` |
| `mcp` | Existing MCP server | `server` (+ `transport`) | — |

Every tool requires `name`, `description`, `input` (JSON Schema), and `returns`.

### What Is Enforced

- **Input schema.** Every call is validated against `input`; invalid calls do not run (`PLG-9028`). Every property in the schema must have a `type` (using `enum` alone produces `PLG-3105`).
- **Fixed request templates.** Paths, queries, and command templates are fixed in configuration, with input values substituted only into `{var}` placeholders. Inputs that accept free-form SQL, URLs, commands, or paths are an error (`PLG-6007`).
- **Return field allowlist.** Only fields listed in `returns` are returned to the Agent. `max_bytes` caps result size.
- **Timeout.** Exceeding `timeout` fails the call (`PLG-9029`).
- **Pinned schema.** If a tool's schema changes mid-run, calls are denied (`PLG-9013`).
- Results pass through the return filter and then Input Shield before reaching the Agent.

### Write Tools: Deduplication and Uncertain Outcomes

Tools with `write: true` declare two things:

| Declaration | Purpose |
|---|---|
| `idempotency.key` | Ensures repeated requests with the same key are processed once by the service |
| `status` | Endpoint to query whether the write actually succeeded when the outcome is uncertain |

- If no key is declared, Plugness generates and stores one from the Domain, task, tool, input hash, and call sequence. Retries after a lost response reuse the same key.
- If **execution outcome is uncertain** (for example, a timeout with no response), the task enters the `reconcile` state. Plugness queries `status` to confirm the actual outcome and proceed. If still unconfirmed by the approval timeout, the task ends in `failed(unreconciled)`.
- **Never bypass `reconcile` by sending a new key.** Doing so causes duplicate writes (such as double refunds).
- Write tools without `idempotency` and `status` emit a warning (`PLG-6014`).

> **Gap in current build.** `command` tools do not have `idempotency` or `status` fields, so a `command` tool with `write: true` always retains the `PLG-6014` warning. Although the warning hint suggests starting with `ask` in Policy, the warning still appears in the current build even with an `ask` rule. Warnings do not block snapshot creation.

### Command Connectors Instead of Shell on Codex

Here, "built-in shell" refers to the standard SDK execution path, distinct from the Core file-tool adapter on the Native managed path ([3.3](03-boundaries.md#per-argument-control-in-codex)).

Codex's built-in shell cannot be intercepted per call. Exposing only the required commands as a Command Connector enables per-argument policy evaluation and live control (P1).

```yaml
# .plugness/connectors/devtools.yaml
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
```

Tools with `output: lines` or `text` use `returns: [output]`.

**Live mutability:** Tool lists and schemas are `immutable`. Return field lists and result size caps are `tighten-only`, P1.

## 4.4 Knowledge Index

**Knowledge Index searches internal documents and returns only the relevant excerpts to an Agent.** Results carry the document ID and index version.

```yaml
# .plugness/knowledge/strategy-wiki.yaml
apiVersion: plugness/v1alpha1
kind: Knowledge
metadata: {name: strategy-wiki}
spec:
  sources:
    - {id: competitor-notes, paths: [wiki/competitors/**]}
    - {id: roadmap, paths: [wiki/roadmap/**], exclude: [wiki/roadmap/drafts/**]}
  chunking: {strategy: headings, max_lines: 80}
  search: {mode: keyword, top_k: 8, min_score: 40}
```

```yaml
# Blueprint (excerpt)
spec:
  knowledge: strategy-wiki     # attaches the plugness_knowledge_search tool
```

| Field | Default | Meaning |
|---|---|---|
| `sources[]` | — | `id`, `paths` (glob), `exclude` |
| `chunking.strategy` | `lines` | `lines`, `paragraphs`, `headings` |
| `chunking.max_lines` / `overlap_lines` | 40 / 5 | Chunk size and overlap |
| `search.mode` | `keyword` | `keyword`, `vector`, `hybrid`. The latter two require an index Backend (`PLG-6024`) |
| `search.top_k`, `min_score`, `snippet_max_chars` | 5, 0, 800 | Search parameters |
| `max_file_bytes` | 1 MiB | Maximum file size to index |
| `pin.index_version` | — | Pin to a specific index version |

### Usage

```powershell
plugness knowledge build strategy-wiki
plugness knowledge search "competitor pricing policy" --k 5
plugness knowledge search "competitor pricing policy" --index-version 14
```

### Behavior

- **The index version at session start is pinned for that session.** Rebuilding the index while a session runs does not change what that session sees; new versions take effect in the next session. This lets you state the exact source version behind every output.
- Versions pinned by an active session cannot be deleted (`PLG-9072`).
- Search parameters are fixed at the Blueprint level; Agents cannot alter them.
- Search results pass through Input Shield (`applies_to: retrieval`). Text inside documents is treated as data, not instructions.
- Missing indexes or build failures are errors—never silently treated as empty success.

**Live mutability:** `immutable`.

## 4.5 Result Cache

**Result Cache reuses results of identical read-only tasks.** It reduces cost and time for recurring research or repeated reads of the same sources.

```yaml
# .plugness/caches/research-cache.yaml
apiVersion: plugness/v1alpha1
kind: Cache
metadata: {name: research-cache}
spec:
  task_types: [source-digest]
  ttl: 6d
  max_entries: 2000
```

```yaml
# Blueprint (excerpt)
spec:
  cache: research-cache
  fence: {fs: read_only, net: egress, shell: off}
```

| Field | Default | Meaning |
|---|---|---|
| `task_types` | — | Task types eligible for caching |
| `ttl` | `1h` | Entry lifetime |
| `max_entries` | 10000 | Maximum cached entries |
| `data_version` | `""` | Source data version; changing it invalidates older entries |

### Behavior

- Cache keys are hashed from the Blueprint hash, normalized input, data version, and Plugness version. Editing a Blueprint automatically produces a new key.
- **Read-only tasks only.** Attaching a Cache to a Blueprint that is not read-only is an error (`PLG-6020`), because caching a task with side effects would skip those side effects.
- To preserve prompt cache hit rates, Plugness fixes the ordering of the system prompt and tool list.

**Invalidation and mutability.**

```powershell
plugness cache purge --blueprint scout
plugness cache purge --older-than 3d
```

`ttl` is `free`, P3 (next lookup). Key rules are `immutable`.

## 4.6 Extension

**Extensions attach custom project code for decisions or integrations that YAML declarations alone cannot express.** Plugness invokes Extensions through a fixed contract and combines their output with other decisions.

| `type` | Purpose | Referenced From |
|---|---|---|
| `rule` | Additional policy judgment (e.g., amount limit, business hours) | `Policy.spec.extensions` |
| `check` | Additional completion check | `Check.spec.extensions` |
| `scanner` | External scanner for Output Shield | `Project.backends.scanner` |
| `classifier` | Classifier for Input Shield | `Project.backends.classifier` |
| `backend` | Infrastructure adapter (storage, queue, secrets, etc.) | `Project.backends.*` |
| `connector` | Custom Connector implementation | Connector |

### Declaration and Code

```yaml
# .plugness/extensions/refund-limit.yaml
apiVersion: plugness/v1alpha1
kind: Extension
metadata: {name: refund-limit}
spec:
  type: rule
  protocol: 1
  run: [node, plugness_ext/refund-limit/main.mjs]
  timeout: 2s
  code_sha256: "<hash computed from files under plugness_ext/refund-limit/>"
```

```yaml
# plugness.yaml (excerpt)
spec:
  include: [.plugness/extensions/refund-limit.yaml]
```

```yaml
# .plugness/policies/support-policy.yaml (excerpt)
spec:
  extensions: [refund-limit]
```

```js
// plugness_ext/refund-limit/main.mjs — route refunds >= 100,000 KRW to humans
// command mode: reads one request JSON line from stdin, writes one response JSON line to stdout.
let raw = "";
process.stdin.on("data", (chunk) => (raw += chunk));
process.stdin.on("end", () => {
  const { request } = JSON.parse(raw);
  const tooLarge = request.tool === "orders.issue_refund" && request.input.amount >= 100000;
  const answer = tooLarge
    ? { decision: "deny", reason: "Refunds of 100,000 KRW or more require settlement team processing" }
    : { decision: "allow", reason: "Within limit" };   // allow does not relax existing decisions
  process.stdout.write(JSON.stringify(answer) + "\n");
});
```

A `rule` extension receives requests and returns responses in this fixed shape:

```text
Request:  {"protocol":1, "extension":"refund-limit", "call_id":"…", "type":"rule",
           "request":{"domain","session","role","host","phase","tool","input","chain","snapshot_id","live_revision"},
           "clock":"2026-12-11T09:00:00Z"}
Response: {"decision":"deny"|"ask"|"allow", "reason":"…"}
```

The response must contain only the two keys `decision` and `reason`. Missing keys, extra keys, a value outside those three choices, or a non-zero exit code all result in `deny`. `mode: resident` keeps the process alive for the session and communicates via JSON-RPC 2.0 (`extension.call`).

| Field | Meaning |
|---|---|
| `type`, `protocol` | Extension type and contract version |
| `run` | Command to execute |
| `mode` | `command` (spawn per call, default) or `resident` (long-lived) |
| `timeout`, `startup_timeout` | Per-call and startup timeouts |
| `env`, `cwd` | Execution environment |
| `code_sha256` | Code-pinning hash |

### Rules

- **Load declarations via `spec.include`.** Extensions have no kind directory.
- **Extensions can only tighten decisions.** The final decision is the stricter of the rule decision and the extension decision. Returning `allow` never overrides a rule's `deny` or `ask`.
- **Failures deny.** Timeouts, exceptions, and malformed responses all evaluate to `deny` (`PLG-9006`). Any decision with an unloadable `rule` extension is denied, and `doctor` fails.
- **Pin your code.** `code_sha256` is the SHA-256 of the path-sorted JSON array of `(path, sha256)` pairs for all files under `plugness_ext/<name>/`. A mismatch prevents loading; omitting it emits a warning (`PLG-6021`). The hash is also recorded in the Run Fingerprint.
- Extensions run with the Plugness process's privileges and without a sandbox. `doctor` prints this fact along with each extension's hash. Include only trusted code.

> **Caution.** In the current build, if `code_sha256` does not match the actual code, `validate` prints only `Configuration validation failed` without a diagnostic list. When you see a diagnostic-free failure, recompute extension hashes first. Do not place declaration files (`extension.yaml`) inside `plugness_ext/<name>/` or they will be included in the code hash; keep declarations in `.plugness/extensions/` and load them via `include`.
