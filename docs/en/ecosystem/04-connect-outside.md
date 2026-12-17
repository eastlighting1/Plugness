# 4. Connecting to the Outside

> Languages: **English** | [한국어](../../user/ecosystem/04-connect-outside.md) | [简体中文](../../zh-CN/ecosystem/04-connect-outside.md)

This chapter covers six features that connect Agents to the public web, internal services, company knowledge, and project code. Three principles apply to every connection:

- **Open narrowly.** Expose only the required targets and operations.
- **Inspect everything coming in.** Every result arriving through a connection passes through Input Shield.
- **Record everything going out.** Every request and call is recorded in Action Trail.

Web Gate and Egress Proxy govern outbound network traffic, while Private Connector and Knowledge Index expose internal services and company documents safely. Result Cache reuses read-only work, and Extensions wire in custom project code when YAML declarations are not enough.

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

**Web Gate is the gateway to the public internet.** Because it is the widest access path and largest contamination entry point, it is closed by default.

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

- Setting `web: on` requires an `egress` reference (`PLG-6010`). All web requests pass through Egress Proxy, and all responses pass through Input Shield.
- Web calls by an Agent with `web: off` are denied with `PLG-9018`.
- For research roles that must read web content, pair this with Input Shield's `on_flag: mark`.

**Live mutability:** Opening `off → on` is `immutable` (next session only). Closing `on → off` is `tighten-only` at P1 (next web call) on both hosts.

## 4.2 Egress Proxy

**Egress Proxy mediates every outbound connection initiated by an Agent.** It enforces domain allowlists and size limits, funneling all outbound paths through one point.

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

Key fields of an Egress specification:

- `allow` and `allow_ip`: `allow` lists permitted hostnames (supporting wildcards like `*.example.com`) and rejects IP addresses (`PLG-6018`); list IP targets in `allow_ip` (default `[]`).
- `ports` and size caps: `ports` defaults to `[80, 443]`, while `max_request_bytes` (default 1 MiB) and `max_response_bytes` (default 10 MiB) cap transfer sizes.
- `requires`: Minimum enforcement level for this Egress (default `L1`).

### Behavior

- A local loopback proxy starts per session; its address and credentials are passed only to the host execution environment.
- Requests outside the allowlist receive 403, and every request (allowed or denied) is logged in Action Trail.
- **A proxy alone does not stop bypasses.** Proxy environment variables are respected only by cooperative programs (L2). Stopping programs that ignore the proxy requires sandbox network blocking or container policies (L3); with `requires: L3`, sessions refuse to start unless L3 is measured. If no container image is set, `doctor --probe` reports:

```text
host claude 2.1.186 (supported version)
  settlement
    egress  measured L1 (permission callback only)   required L3     FAIL
    fence   measured L1 (permission callback only)   required L3     FAIL
    policy  measured L2 (decided by Plugness)   required L2     ok
            hint: This Blueprint requires operating-system isolation (L2 or L3) … Build an image that contains Claude Code and set PLUGNESS_CLAUDE_IMAGE to its sha256 ID.
```

**Live mutability:** Allowlists and size limits are `tighten-only`, P1. The proxy reads Live Config on every request, intersecting the start allowlist with the Live allowlist.

```sh
plugness live set "Egress/research-net:spec.allow" '["dart.fss.or.kr"]' --scope domain --id strategy
```

## 4.3 Private Connector

**A Private Connector is a narrow bundle of tools connected to a single internal service.** The Agent calls predefined operations without knowing the service's address or credentials.

Giving an Agent a generic HTTP or DB client lets it construct arbitrary URLs or SQL. A Connector fills parameters into fixed request templates so what is possible is explicit in configuration.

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

In a Blueprint, reference tools as `<connector>.<tool>`:

```yaml
spec:
  tools: [orders.get_order, orders.issue_refund]
  secrets: {orders: [secret://orders_api]}
  web: on
  egress: orders-net
```

HTTP Connector calls count as web access: declare `web: on` and `egress` in the Blueprint and allow the host of `base_url` in Egress `allow` (plus `allow_ip` for internal addresses). Write tools without `body` send remaining inputs as a JSON body.

If a Command Connector's first `argv` value is a bare name like `python`, it is resolved on `PATH` and executed in `cwd` under the project root rather than inside the Agent's Workcell.

### Connector Types

| `type` | Target | Required Fields (Connector / Tool) |
|---|---|---|
| `http` | Internal HTTP API | `base_url` / `path` (`method`, `params`, `headers`, `body` optional) |
| `sql` | Database | `driver`, `target` / `query` (`max_rows` optional) |
| `command` | Local command | None (`cwd`, `env` optional) / `argv` (`output`, `ok_exit` optional) |
| `file` | File store | `root` / `op` (`read` · `list`), `path` |
| `mcp` | Existing MCP server | `server` (`transport` optional) / None |

Every tool requires `name`, `description`, `input` (JSON Schema), and `returns`.

### What Is Enforced

- **Input schema**: Every call is validated against `input` (`PLG-9028` on mismatch). Each property must declare `type` (`enum` alone raises `PLG-3105`).
- **Fixed request templates**: Paths, queries, and commands are fixed with `{var}` substitution; free-form SQL, URLs, commands, or paths raise `PLG-6007`.
- **Return field allowlist**: Only fields listed in `returns` reach the Agent, capped by `max_bytes`.
- **Timeout and pinned schema**: Exceeding `timeout` fails with `PLG-9029`, and mid-run schema changes deny calls with `PLG-9013`.
- **Input inspection**: Filtered results pass through Input Shield before reaching the Agent.

### Write Tools: Deduplication and Uncertain Outcomes

Tools with `write: true` declare two safeguards: `idempotency.key` ensures repeated requests with the same key execute once, and `status` provides an endpoint to verify whether a write succeeded when the response is lost.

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

- Without a declared key, Plugness generates and persists one from Domain, task, tool, input hash, and call sequence, reusing it on retries.
- When **execution outcome is uncertain**, the task enters `reconcile` and queries `status`; if still unconfirmed by the approval timeout, it ends in `failed(unreconciled)`.
- **Never bypass `reconcile` with a new key**, or you risk duplicate writes such as double refunds.
- Write tools without `idempotency` and `status` emit `PLG-6014` warnings.

> **Limit of Command tools.** Only `http` and `sql` support `idempotency` and `status`, so `write: true` Command tools keep the `PLG-6014` warning (which does not block snapshots). Gate them with `ask` in Policy or use an HTTP Connector when status lookup is needed.

### Command Connectors Instead of Shell

Shell calls are decided command by command, but the model still chooses which commands to invoke. Exposing only needed commands via a Command Connector fixes both the command and argument shape in configuration, and runs outside the container so host tools remain usable.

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

Tools with `output: lines` or `text` use `returns: [output]`. Output is decoded as UTF-8 (falling back to the Windows console code page). If the program in `argv[0]` is missing from `PATH`, `plan` and `run` fail with `connector_program_missing`.

**Live mutability:** Tool lists and schemas are `immutable`. Return field lists and size caps are `tighten-only`, P1.

## 4.4 Knowledge Index

**Knowledge Index searches internal documents and returns only relevant excerpts to an Agent.** Results carry the document ID and index version.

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

Knowledge configuration splits into indexing and search:

- Indexing and chunking
  - `sources[]`: Declares `id`, glob `paths`, and optional `exclude` patterns, with per-file size capped by `max_file_bytes` (default 1 MiB).
  - `chunking`: Controls `strategy` (default `lines`, or `paragraphs`/`headings`), `max_lines` (default 40), and `overlap_lines` (default 5).
- Search and pinning
  - `search.mode`: Defaults to `keyword`; `vector` and `hybrid` require an index Backend (`PLG-6024`).
  - Result controls: `top_k` (default 5), `min_score` (default 0), `snippet_max_chars` (default 800), and optional `pin.index_version`.

### Usage

```sh
plugness knowledge build strategy-wiki
plugness knowledge search "competitor pricing policy" -k 5
plugness knowledge search "competitor pricing policy" --index-version 14
```

### Behavior

- **The index version at session start is pinned for that session.** Rebuilding mid-run affects only subsequent sessions.
- Versions pinned by active sessions cannot be deleted (`PLG-9072`).
- Search parameters are fixed at the Blueprint level and cannot be altered by Agents.
- Search results pass through Input Shield (`applies_to: retrieval`) so document text is treated as data, not instructions.
- Missing indexes or build failures raise errors rather than returning empty success.

**Live mutability:** `immutable`.

## 4.5 Result Cache

**Result Cache reuses results of identical read-only tasks,** reducing cost and latency for recurring research or repeated reads.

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

A Cache declares eligible `task_types`, lifetime `ttl` (default `1h`), and capacity `max_entries` (default `10000`). Changing `data_version` (default `""`) invalidates prior entries when underlying data changes.

### Behavior

- Results are stored upon task acceptance and reused on matching delegations, completing immediately as `done` without running an Agent.
- Cache keys hash the Blueprint hash, normalized input, `data_version`, and Plugness version; editing a Blueprint produces a new key automatically.
- **Read-only tasks only.** Attaching a Cache to a non-read-only Blueprint fails validation with `PLG-6020`.
- Plugness fixes system prompt and tool ordering to preserve prompt cache hit rates.

### Invalidation and Mutability

```sh
plugness cache purge --blueprint scout
plugness cache purge --older-than 3d
```

**Live mutability:** `ttl` is `free`, P3 (next lookup). Key rules are `immutable`.

## 4.6 Extension

**Extensions attach custom project code for decisions or integrations that YAML declarations alone cannot express.** Plugness invokes Extensions through a fixed contract and combines their output with other decisions.

| `type` | Purpose | Referenced From |
|---|---|---|
| `rule` | Additional policy judgment (amount limits, business hours) | `Policy.spec.extensions` |
| `check` | Additional completion check | `Check.spec.extensions` |
| `scanner` | External scanner for Output Shield | `Project.backends.scanner` |
| `classifier` | Classifier for Input Shield | `Project.backends.classifier` |
| `backend` | Infrastructure adapter (storage, queue, secrets) | `Project.backends.*` |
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

Responses must contain only `decision` and `reason`; missing/extra keys, invalid values, or non-zero exit codes all result in `deny`. `mode: resident` keeps the process alive and communicates over JSON-RPC 2.0 (`extension.call`).

Scanners and classifiers share the same envelope fields (`protocol`, `extension`, `call_id`, `type`):

```text
scanner     Request:  {…, "kind":"output", "content_ref":"data:application/octet-stream;base64,…"}
            Response: {"findings":[{"rule":"company/leak", "location":"text", "kind":"leak"}]}
classifier  Request:  {…, "text":"input to inspect"}
            Response: {"scores":{"injection":600}}
```

- Scanners run once for the final answer and once per changed file; any non-empty `findings` blocks delivery.
- Classifier scores are integers from 0 to 1000 compared against Shield thresholds, with a maximum timeout of 500ms.

Extension declarations specify:

- **Contract and execution**: `type`, `protocol`, command `run`, and `mode` (`command` per call by default, or `resident` long-lived process).
- **Timeouts and environment**: `timeout`, `startup_timeout`, `cwd`, and an `env` allowlist (unlisted variables are never passed).
- **Integrity**: `code_sha256` pinning the extension code.

### Rules

- **Load declarations via `spec.include`.** Extensions have no kind directory.
- **Extensions can only tighten decisions.** Returning `allow` never relaxes a rule's `deny` or `ask`.
- **Failures deny (`PLG-9006`).** Timeouts, exceptions, and malformed responses evaluate to `deny`; an unloadable `rule` extension denies all decisions and fails `doctor`.
- **Pin your code.** `code_sha256` is the SHA-256 of the path-sorted JSON array of `(path, sha256)` pairs under `plugness_ext/<name>/`. Mismatches prevent loading, omission warns (`PLG-6021`), and the hash is recorded in the Run Fingerprint.
- Extensions run with Plugness's privileges and without a sandbox; `doctor` prints this fact and every extension's hash. Include only trusted code.

> **Caution.** A mismatched `code_sha256` fails `validate` with `PLG-6021` showing both hashes. Keep declaration files in `.plugness/extensions/` (loaded via `include`) rather than inside `plugness_ext/<name>/`, or the declaration itself will alter the code hash.

---

**Previous Chapter:** [Chapter 3. Setting Boundaries](03-boundaries.md) | **Next Chapter:** [Chapter 5. Delegating and Collecting Results](05-delegate-and-collect.md) covers Dispatch Table, Task Ledger, Output Check, Acceptance, and Artifact Store.
