# 4. Connecting to the Outside

> Languages: **English** | [한국어](../../user/ecosystem/04-connect-outside.md) | [简体中文](../../zh-CN/ecosystem/04-connect-outside.md)

This chapter covers six features that connect Agents to the public web, internal services, company knowledge, and project code. The same three principles apply to every connection:

- **Open narrowly.** Expose only the required targets and operations.
- **Inspect everything coming in.** Every result arriving through a connection passes through Input Shield.
- **Record everything going out.** Every request and call is recorded in Action Trail.

For external network access, [Web Gate](#41-web-gate) (`Blueprint.spec.web`) opens or closes the path to the public internet, while [Egress Proxy](#42-egress-proxy) (`.plugness/egress/`) mediates and restricts all outbound connections through a single choke point. To expose a single internal service safely, use [Private Connector](#43-private-connector) (`.plugness/connectors/`); to search internal documents and return only relevant excerpts, attach a [Knowledge Index](#44-knowledge-index) (`.plugness/knowledge/`). Repeated read-only work can be accelerated with [Result Cache](#45-result-cache) (`.plugness/caches/`), and custom decisions or infrastructure adapters that cannot be expressed in YAML alone are wired in as an [Extension](#46-extension) (`kind: Extension` + `plugness_ext/`).

```mermaid
flowchart LR
  AG["Agent"] --> WG["Web Gate"]
  WG --> EG["Egress Proxy"]
  EG --> PUB["Public Internet / HTTP Targets"]
  AG --> PC["Private Connector"]
  PC --> INT["Internal Services / Local Commands"]
  AG --> KI["Knowledge Index"]
  KI --> DOC["Internal Documents"]
  AG --> RC["Result Cache"]
  AG --> EX["Extension (Project Code)"]
  PUB --> IS["Input Shield"]
  INT --> IS
  DOC --> IS
  IS --> AG
```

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

**Live mutability.** Switching from `off` to `on` is `immutable` and takes effect only in the next session. Closing access from `on` to `off` is `tighten-only` and applies at P1 (denied starting from the next web call) on both hosts.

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

`allow` lists permitted hostnames and supports wildcard patterns such as `*.example.com`, but must not contain IP addresses (`PLG-6018`). Targets that must be reached by IP go in `allow_ip` (default `[]`). `ports` defaults to `[80, 443]`, payload sizes are capped by `max_request_bytes` (default 1 MiB) and `max_response_bytes` (default 10 MiB), and `requires` sets the minimum enforcement level for this Egress (default `L1`).

### Behavior

- A local loopback proxy starts per session. The proxy address and credentials are passed only to the host execution environment.
- Requests outside the allowlist receive 403. Every request, whether allowed or denied, is logged in Action Trail.
- **A proxy alone does not stop bypasses.** Proxy environment variables are respected only by cooperative programs (L2). To stop programs that ignore the proxy, you need sandbox network blocking or container policies (L3). With `requires: L3`, the level is measured when the session starts, and the session does not start if it is not L3. L3 needs a container image ([Chapter 1](01-getting-started.md#l3-isolation-in-a-container)). If no image is set, `doctor --probe` reports it like this.

```text
host claude 2.1.186 (supported version)
  settlement
    egress  measured L1 (permission callback only)   required L3     FAIL
    fence   measured L1 (permission callback only)   required L3     FAIL
    policy  measured L2 (decided by Plugness)   required L2     ok
            hint: This Blueprint requires operating-system isolation (L2 or L3) … Build an image that contains Claude Code and set PLUGNESS_CLAUDE_IMAGE to its sha256 ID.
```

**Live mutability:** Allowlists and size limits are `tighten-only`, P1. The proxy reads Live Config on every request; the effective allowlist is the intersection of the start value and the Live value.

```sh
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
  web: on
  egress: orders-net
```

An HTTP Connector call counts as web access. Declare `web: on` and an `egress` in the Blueprint, and list the host of `base_url` in the Egress `allow`. A host that resolves to an internal address also needs `allow_ip` ([4.2](04-connect-outside.md#42-egress-proxy)). A write tool without `body` sends the inputs that its path and query do not use as a JSON body.

If the first `argv` value of a Command Connector is only a name, such as `python`, it is looked up on `PATH`. The command runs in `cwd` under the project root, not in the Agent's Workcell.

### Connector Types

| `type` | Target | Required Connector Fields | Required Tool Fields |
|---|---|---|---|
| `http` | Internal HTTP API | `base_url` | `path` (+ `method`, `params`, `headers`, `body`) |
| `sql` | Database | `driver`, `target` | `query` (+ `max_rows`) |
| `command` | Local command | None (`cwd`, `env` optional) | `argv` (+ `output`, `ok_exit`) |
| `file` | File store | `root` | `op` (`read` · `list`), `path` |
| `mcp` | Existing MCP server | `server` (+ `transport`) | None |

Every tool requires `name`, `description`, `input` (JSON Schema), and `returns`.

### What Is Enforced

- **Input schema.** Every call is validated against `input`; invalid calls do not run (`PLG-9028`). Every property in the schema must have a `type` (using `enum` alone produces `PLG-3105`).
- **Fixed request templates.** Paths, queries, and command templates are fixed in configuration, with input values substituted only into `{var}` placeholders. Inputs that accept free-form SQL, URLs, commands, or paths are an error (`PLG-6007`).
- **Return field allowlist.** Only fields listed in `returns` are returned to the Agent. `max_bytes` caps result size.
- **Timeout.** Exceeding `timeout` fails the call (`PLG-9029`).
- **Pinned schema.** If a tool's schema changes mid-run, calls are denied (`PLG-9013`).
- Results pass through the return filter and then Input Shield before reaching the Agent.

### Write Tools: Deduplication and Uncertain Outcomes

Tools with `write: true` declare two safeguards: `idempotency.key`, which ensures repeated requests with the same key are processed once by the service, and `status`, which provides an endpoint to query whether the write actually succeeded when the outcome is uncertain.

```mermaid
flowchart TD
  W["Write Tool Call (with idempotency.key)"] --> OK{"Clear response received?"}
  OK -->|"Yes"| DONE["Proceed normally"]
  OK -->|"No (timeout / lost)"| REC["Task state: reconcile"]
  REC --> ST["Query status endpoint for actual outcome"]
  ST --> CONF{"Confirmed before approval timeout?"}
  CONF -->|"Yes"| CONT["Continue task with confirmed result"]
  CONF -->|"No"| FAIL["failed(unreconciled)"]
```

- If no key is declared, Plugness generates and stores one from the Domain, task, tool, input hash, and call sequence. Retries after a lost response reuse the same key.
- If **execution outcome is uncertain** (for example, a timeout with no response), the task enters the `reconcile` state. Plugness queries `status` to confirm the actual outcome and proceed. If still unconfirmed by the approval timeout, the task ends in `failed(unreconciled)`.
- **Never bypass `reconcile` by sending a new key.** Doing so causes duplicate writes (such as double refunds).
- Write tools without `idempotency` and `status` emit a warning (`PLG-6014`).

> **Limit of Command tools.** Only `http` and `sql` have `idempotency` and `status`. A local command has no standard way to recognize a repeated request or to ask for the result later. So a Command tool with `write: true` keeps the `PLG-6014` warning. The warning does not block snapshot creation. Set such a tool to `ask` in Policy, or build it as an HTTP Connector if you need to look up the result.

### Command Connectors Instead of Shell

Shell calls are also decided command by command ([3.3](03-boundaries.md#shell-commands)), but the model chooses which commands come. If you expose only the needed commands as a Command Connector, the commands that can run and the shape of their arguments are fixed in configuration. The command runs outside the Agent's isolated area, so it can also use programs that are not in the container.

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

Tools with `output: lines` or `text` use `returns: [output]`. Output is read as UTF-8, or as the Windows console code page if it is not UTF-8. If the program in the first value is not on `PATH`, `plan` and `run` end with `connector_program_missing`.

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

Indexed documents are declared under `sources[]` with `id`, glob `paths`, and optional `exclude` patterns, while `max_file_bytes` (default 1 MiB) caps individual file size. Chunking is controlled by `chunking.strategy` (default `lines`, or `paragraphs` and `headings`), `chunking.max_lines` (default 40), and `chunking.overlap_lines` (default 5).

Search behavior uses `search.mode` (default `keyword`; `vector` and `hybrid` require an index Backend, `PLG-6024`), along with `search.top_k` (default 5), `min_score` (default 0), and `snippet_max_chars` (default 800). To lock a Blueprint to a particular build, set `pin.index_version`.

### Usage

```sh
plugness knowledge build strategy-wiki
plugness knowledge search "competitor pricing policy" -k 5
plugness knowledge search "competitor pricing policy" --index-version 14
```

### Behavior

- **The index version at session start is pinned for that session.** Rebuilding the index while a session runs does not change what that session sees; new versions take effect in the next session. This lets you state the exact source version behind every output.
- Versions pinned by an active session cannot be deleted (`PLG-9072`).
- Search parameters are fixed at the Blueprint level; Agents cannot alter them.
- Search results pass through Input Shield (`applies_to: retrieval`). Text inside documents is treated as data, not instructions.
- Missing indexes or build failures are errors and are never silently treated as empty success.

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

A Cache specification declares the eligible `task_types`, an entry lifetime `ttl` (default `1h`), and a capacity ceiling `max_entries` (default `10000`). Changing `data_version` (default `""`) invalidates older entries whenever the underlying source data changes.

### Behavior

- A result is stored when the task is accepted and looked up when the same task is delegated again. If a stored result exists, the task becomes `done` at once without running an Agent.
- Cache keys are hashed from the Blueprint hash, normalized input, data version, and Plugness version. Editing a Blueprint automatically produces a new key.
- **Read-only tasks only.** Attaching a Cache to a Blueprint that is not read-only is an error (`PLG-6020`), because caching a task with side effects would skip those side effects.
- To preserve prompt cache hit rates, Plugness fixes the ordering of the system prompt and tool list.

**Invalidation and mutability.**

```sh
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

A scanner and a classifier are called in the same way. The envelope fields `protocol`, `extension`, `call_id`, and `type` are the same, and only the rest differs.

```text
scanner     Request:  {…, "kind":"output", "content_ref":"data:application/octet-stream;base64,…"}
            Response: {"findings":[{"rule":"company/leak", "location":"text", "kind":"leak"}]}
classifier  Request:  {…, "text":"input to inspect"}
            Response: {"scores":{"injection":600}}
```

- A scanner is called once for the final answer and once for each changed file. If `findings` is not empty, delivery is blocked.
- Classifier scores are integers from 0 to 1000. The highest score is compared with the Shield thresholds. The timeout is at most 500ms.

An Extension declaration specifies `type` and `protocol` (the extension kind and contract version), `run` (the command to execute), and `mode` (`command` to spawn per call by default, or `resident` for a long-lived process). You can also configure per-call `timeout` and `startup_timeout`, a working directory `cwd`, an `env` allowlist naming the environment variables to pass through (unlisted variables are never passed), and `code_sha256` to pin the code.

### Rules

- **Load declarations via `spec.include`.** Extensions have no kind directory.
- **Extensions can only tighten decisions.** The final decision is the stricter of the rule decision and the extension decision. Returning `allow` never overrides a rule's `deny` or `ask`.
- **Failures deny.** Timeouts, exceptions, and malformed responses all evaluate to `deny` (`PLG-9006`). Any decision with an unloadable `rule` extension is denied, and `doctor` fails.
- **Pin your code.** `code_sha256` is the SHA-256 of the path-sorted JSON array of `(path, sha256)` pairs for all files under `plugness_ext/<name>/`. A mismatch prevents loading; omitting it emits a warning (`PLG-6021`). The hash is also recorded in the Run Fingerprint.
- Extensions run with the Plugness process's privileges and without a sandbox. `doctor` prints this fact along with each extension's hash. Include only trusted code.

> **Caution.** If `code_sha256` does not match the actual code, `validate` ends with a `PLG-6021` error and shows both the actual hash and the written hash. Check the code change, then copy the actual hash. If you put the declaration file (`extension.yaml`) inside `plugness_ext/<name>/`, the declaration itself is included in the hash, so keep declarations in `.plugness/extensions/` and load them via `include`.
