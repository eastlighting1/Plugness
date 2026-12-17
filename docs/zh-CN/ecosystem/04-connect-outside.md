# 4. 连接外部

> 语言: [English](../../en/ecosystem/04-connect-outside.md) | [한국어](../../user/ecosystem/04-connect-outside.md) | **简体中文**

本章介绍将 Agent 接入公网、内部服务、内部知识库与项目自定义代码的六项机制。所有外部连接遵循三条原则：

- **最小敞口。** 仅暴露必要的目标与操作。
- **入口必检。** 所有经由连接返回的数据都必须经过 Input Shield。
- **出口必记。** 所有对外请求与调用都记入 Action Trail。

网络侧通过 Web Gate 与 Egress Proxy 管控外连，内部服务与知识库通过 Private Connector 与 Knowledge Index 安全接入；重复只读任务由 Result Cache 复用，自定义判定或基础设施适配则通过 Extension 挂载项目代码。

```mermaid
flowchart LR
  AG["Agent"] --> WG["Web Gate"]
  WG --> EG["Egress Proxy"]
  EG --> PUB["公开互联网 / HTTP 目标"]
  AG --> PC["Private Connector"]
  PC --> INT["内部服务 / 本地命令"]
  AG --> KI["Knowledge Index"]
  KI --> DOC["内部文档"]
  AG --> RC["Result Cache"]
  AG --> EX["Extension (项目自研代码)"]
  PUB --> IS["Input Shield"]
  INT --> IS
  DOC --> IS
  IS --> AG
```

## 4.1 Web Gate

**Web Gate 是通往公开互联网的闸门。** 因公网访问面最广、污染风险最高，默认关闭。

```yaml
# .plugness/blueprints/scout.yaml（节选）
spec:
  tools: [WebFetch]
  web: on
  egress: research-net
  fence: {fs: read_only, net: egress, shell: off}
  requires: {egress: L3}
  shield: [research-shield]
```

- 开启 `web: on` 必须引用 `egress`（缺少报 `PLG-6010`）。所有网页请求经由 Egress Proxy，响应均经过 Input Shield。
- `web: off` 的 Agent 发起网页调用以 `PLG-9018` 拒绝。
- 调研类 Agent 建议配合 Input Shield 的 `on_flag: mark` 使用。

**运行时变更：** 从 `off` 开到 `on` 不可变（下一次会话生效）；从 `on` 关到 `off` 仅限收紧，于 P1（下一次网页调用）在两种宿主上生效。

## 4.2 Egress Proxy

**Egress Proxy 代理 Agent 发起的所有外部网络连接**，统一实施域名白名单与传输体积限制。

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

Egress 主要字段如下：

- `allow` 与 `allow_ip`：`allow` 列出允许主机名（支持 `*.example.com`），填 IP 会报 `PLG-6018`；IP 目标请写入 `allow_ip`（默认 `[]`）。
- `ports` 与体积上限：`ports` 默认 `[80, 443]`，`max_request_bytes`（默认 1 MiB）与 `max_response_bytes`（默认 10 MiB）限制传输大小。
- `requires`：声明该 Egress 的最低执行级别（默认 `L1`）。

### 运行行为

- 每个会话启动一个本地回环代理，地址与凭据仅注入宿主运行环境。
- 不在白名单内的请求返回 403，放行与拒绝均记入 Action Trail。
- **仅靠代理无法防止绕过。** 代理环境变量仅约束配合的程序（L2）；拦住忽略代理的程序需要沙箱断网或容器策略（L3）。设 `requires: L3` 时启动前会实测，未指定容器镜像时 `doctor --probe` 提示如下：

```text
host claude 2.1.186 (supported version)
  settlement
    egress  measured L1 (permission callback only)   required L3     FAIL
    fence   measured L1 (permission callback only)   required L3     FAIL
    policy  measured L2 (decided by Plugness)   required L2     ok
            hint: This Blueprint requires operating-system isolation (L2 or L3) … Build an image that contains Claude Code and set PLUGNESS_CLAUDE_IMAGE to its sha256 ID.
```

**运行时变更：** 白名单与体积上限仅限收紧，P1 生效。代理每次请求读取 Live Config，生效白名单为启动值与 Live 值的交集。

```sh
plugness live set "Egress/research-net:spec.allow" '["dart.fss.or.kr"]' --scope domain --id strategy
```

## 4.3 Private Connector

**Private Connector 是仅对接单一内部服务的窄口径工具集。** Agent 在不知道服务地址与凭据的情况下，只能调用预先定义的操作。

相比通用 HTTP 或数据库客户端，Connector 将请求模板固化在配置中、只允许填入参数，让 Agent 的能力边界一目了然。

### HTTP Connector 示例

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
      description: 查询工单关联的单笔订单状态。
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
      description: 为发错货的订单发起退款。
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

在 Blueprint 中以 `<connector>.<tool>` 引用：

```yaml
spec:
  tools: [orders.get_order, orders.issue_refund]
  secrets: {orders: [secret://orders_api]}
  web: on
  egress: orders-net
```

HTTP Connector 调用按 Web 访问判定，请在 Blueprint 中声明 `web: on` 与 `egress` 并在 Egress `allow` 列出 `base_url` 主机（内部地址还需 `allow_ip`）。未声明 `body` 的写入工具将剩余输入作为 JSON 请求体发送。

Command Connector 的 `argv` 首项为程序名（如 `python`）时从 `PATH` 查找，命令在项目根下的 `cwd` 运行而非 Workcell 中。

### Connector 类型

| `type` | 连接目标 | 必填字段（类型 / 工具） |
|---|---|---|
| `http` | 内部 HTTP API | `base_url` / `path`（可选 `method`、`params`、`headers`、`body`） |
| `sql` | 数据库 | `driver`、`target` / `query`（可选 `max_rows`） |
| `command` | 本地命令 | 无（可选 `cwd`、`env`） / `argv`（可选 `output`、`ok_exit`） |
| `file` | 文件存储 | `root` / `op`（`read`·`list`）、`path` |
| `mcp` | 现有 MCP 服务 | `server`（可选 `transport`） / 无 |

所有工具均必填 `name`、`description`、`input`（JSON Schema）与 `returns`。

### 强制执行的约束

- **输入 Schema 校验**：每次调用按 `input` 校验，不合法报 `PLG-9028`；每个属性必须声明 `type`（只写 `enum` 报 `PLG-3105`）。
- **固定请求模板**：路径、查询与命令模板固定并仅替换 `{变量}`；接收自由 SQL、URL、命令或路径报 `PLG-6007`。
- **返回字段白名单**：仅返回 `returns` 列出的字段并受 `max_bytes` 限制。
- **超时与 Schema 锁定**：超时报 `PLG-9029`，运行中 Schema 变动报 `PLG-9013`。
- **入口检查**：过滤后的结果再经 Input Shield 送达 Agent。

### 写入工具：幂等与不确定结果

`write: true` 工具通过 `idempotency.key` 防止重复执行，通过 `status` 在结果不确定时反查真实状态。

```mermaid
flowchart TD
  W["写入工具调用 (携带 idempotency.key)"] --> OK{"是否收到明确响应?"}
  OK -->|"是"| DONE["正常推进任务"]
  OK -->|"否 (超时 / 响应丢失)"| REC["任务进入 reconcile 状态"]
  REC --> ST["通过 status 路径查询真实状态"]
  ST --> CONF{"审批超时前确认结果?"}
  CONF -->|"是"| CONT["按确认结果继续推进"]
  CONF -->|"否"| FAIL["failed(unreconciled)"]
```

- 未声明幂等键时 Plugness 自动生成并持久化，响应丢失重试时复用同键。
- 结果不确定时任务进入 `reconcile` 状态并通过 `status` 核实；审批超时前仍未确认则以 `failed(unreconciled)` 结束。
- **切勿换新键重发绕过 `reconcile`**，以免造成双重退款等重复写入。
- 缺少 `idempotency` 或 `status` 的写入工具会发出 `PLG-6014` 警告。

> **Command 工具的限制。** `idempotency` 与 `status` 仅支持 `http` 和 `sql`，因此 `write: true` 的 Command 工具会保留 `PLG-6014` 警告（不阻止快照生成）。请在 Policy 中设为 `ask`，或改用 HTTP Connector。

### 用 Command Connector 替代 Shell

Shell 调用虽会逐条判定，但命令内容仍由模型决定。用 Command Connector 仅暴露必要命令可将命令与参数形态固化在配置中，且运行在容器之外，可使用容器内没有的工具。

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
      description: 运行指定路径下的测试。
      argv: [python, -m, pytest, "{path}", -q]
      input: {type: object, properties: {path: {type: string, pattern: '^tests/[a-z_/]+$'}},
              required: [path], additionalProperties: false}
      output: lines
      returns: [output]
      ok_exit: [0, 1]
```

`output` 为 `lines` 或 `text` 时使用 `returns: [output]`，输出按 UTF-8（非 UTF-8 时回退 Windows 控制台代码页）读取。若首项程序不在 `PATH` 中，`plan` 和 `run` 以 `connector_program_missing` 终止。

**运行时变更：** 工具列表与 Schema 不可变；返回字段白名单与结果大小上限仅限收紧，P1 生效。

## 4.4 Knowledge Index

**Knowledge Index 负责检索内部文档，只向 Agent 返回相关片段**，结果附带文档 ID 与索引版本号。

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
# Blueprint（节选）
spec:
  knowledge: strategy-wiki     # 自动挂载 plugness_knowledge_search 工具
```

Knowledge 配置分为索引与检索两部分：

- 索引与分块
  - `sources[]`：通过 `id`、glob `paths` 与可选 `exclude` 声明文档，单文件上限由 `max_file_bytes`（默认 1 MiB）控制。
  - `chunking`：通过 `strategy`（默认 `lines`，可选 `paragraphs`、`headings`）、`max_lines`（默认 40）与 `overlap_lines`（默认 5）控制分块。
- 检索与版本锁定
  - `search.mode`：默认 `keyword`；使用 `vector` 或 `hybrid` 需配置索引 Backend（缺少报 `PLG-6024`）。
  - 返回控制：`top_k`（默认 5）、`min_score`（默认 0）、`snippet_max_chars`（默认 800）与可选的 `pin.index_version`。

### 使用方式

```sh
plugness knowledge build strategy-wiki
plugness knowledge search "竞品定价策略" -k 5
plugness knowledge search "竞品定价策略" --index-version 14
```

### 运行行为

- **会话启动时的索引版本会锁定到该会话**，运行中重建索引仅对后续会话生效。
- 被活跃会话锁定的版本不可删除（`PLG-9072`）。
- 检索参数在 Blueprint 级别固化，Agent 无法修改。
- 检索结果经过 Input Shield（`applies_to: retrieval`），文档内容视作数据而非指令。
- 索引缺失或构建失败直接报错，绝不以空结果冒充成功。

**运行时变更：** 不可变。

## 4.5 Result Cache

**Result Cache 复用相同只读任务的结果**，适合定期调研等反复读取同一资料的场景。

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
# Blueprint（节选）
spec:
  cache: research-cache
  fence: {fs: read_only, net: egress, shell: off}
```

缓存通过 `task_types` 声明任务类型，通过 `ttl`（默认 `1h`）与 `max_entries`（默认 `10000`）控制有效期与容量；修改 `data_version`（默认 `""`）可在源数据更新时令旧条目失效。

### 运行行为

- 结果在任务验收时保存，再次委派相同任务时直接命中转为 `done` 而无需运行 Agent。
- 缓存键由 Blueprint 哈希、规范化输入、数据版本与 Plugness 版本共同计算。
- **仅限只读任务使用。** 为非只读 Blueprint 挂载缓存报 `PLG-6020` 错误。
- Plugness 固定系统提示词与工具列表顺序以提高 prompt cache 命中率。

### 失效与变更

```sh
plugness cache purge --blueprint scout
plugness cache purge --older-than 3d
```

**运行时变更：** `ttl` 为自由变更，P3（下一次查询）生效；缓存键规则不可变。

## 4.6 Extension

**Extension 允许用项目代码挂载 YAML 无法表达的自定义判定或外部接入。** Plugness 按固定契约调用并将结果与其余判定合并。

| `type` | 职责 | 引用位置 |
|---|---|---|
| `rule` | 追加判定逻辑（金额阈值、工作时间等） | `Policy.spec.extensions` |
| `check` | 追加完成条件检查 | `Check.spec.extensions` |
| `scanner` | Output Shield 的外部扫描器 | `Project.backends.scanner` |
| `classifier` | Input Shield 的分类器 | `Project.backends.classifier` |
| `backend` | 存储、队列、密钥等基础设施适配器 | `Project.backends.*` |
| `connector` | 自定义 Connector 实现 | Connector |

### 声明与代码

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
  code_sha256: "<由 plugness_ext/refund-limit/ 下所有文件计算得到的哈希>"
```

```yaml
# plugness.yaml（节选）
spec:
  include: [.plugness/extensions/refund-limit.yaml]
```

```yaml
# .plugness/policies/support-policy.yaml（节选）
spec:
  extensions: [refund-limit]
```

```js
// plugness_ext/refund-limit/main.mjs — 10 万韩元及以上的退款交由人工处理
// command 模式：从标准输入读取一行请求 JSON，向标准输出写入一行响应 JSON。
let raw = "";
process.stdin.on("data", (chunk) => (raw += chunk));
process.stdin.on("end", () => {
  const { request } = JSON.parse(raw);
  const tooLarge = request.tool === "orders.issue_refund" && request.input.amount >= 100000;
  const answer = tooLarge
    ? { decision: "deny", reason: "10 万以上退款需走结算团队审批流程" }
    : { decision: "allow", reason: "在限额内" };   // allow 不会放宽已有判定
  process.stdout.write(JSON.stringify(answer) + "\n");
});
```

`rule` 扩展的请求与响应采用固定格式：

```text
请求: {"protocol":1, "extension":"refund-limit", "call_id":"…", "type":"rule",
       "request":{"domain","session","role","host","phase","tool","input","chain","snapshot_id","live_revision"},
       "clock":"2026-12-11T09:00:00Z"}
响应: {"decision":"deny"|"ask"|"allow", "reason":"…"}
```

响应只能包含 `decision` 与 `reason` 两个键；格式错误或非 0 退出码均判 `deny`。`mode: resident` 常驻进程并通过 JSON-RPC 2.0（`extension.call`）通信。

`scanner` 与 `classifier` 共用相同的信封字段（`protocol`、`extension`、`call_id`、`type`）：

```text
scanner     请求: {…, "kind":"output", "content_ref":"data:application/octet-stream;base64,…"}
            响应: {"findings":[{"rule":"company/leak", "location":"text", "kind":"leak"}]}
classifier  请求: {…, "text":"待检查的输入"}
            响应: {"scores":{"injection":600}}
```

- `scanner` 对最终回答与每个改动文件各调用一次，`findings` 非空即阻断交付。
- `classifier` 返回 0 到 1000 的整数分数，取最高分与 Shield 阈值比较，超时上限 500ms。

Extension 声明的主要字段包括：

- **契约与运行**：`type`、`protocol`、启动命令 `run` 与运行模式 `mode`（默认按次启动 `command`，或常驻 `resident`）。
- **超时与环境**：`timeout`、`startup_timeout`、`cwd` 与环境变量白名单 `env`（未列变量不传递）。
- **完整性**：通过 `code_sha256` 锁定代码哈希。

### 规则

- **声明文件必须通过 `spec.include` 引入**，Extension 无专属类型目录。
- **扩展只能把判定收得更严。** 扩展返回 `allow` 无法推翻规则的 `deny` 或 `ask`。
- **失败即拒绝（`PLG-9006`）。** 超时、异常或非法响应均判 `deny`，无法加载的 `rule` 扩展会导致相关判定全拒且 `doctor` 失败。
- **锁定代码哈希。** `code_sha256` 为 `plugness_ext/<名称>/` 下所有文件（按路径排序的 JSON 数组）的 SHA-256；不匹配拒绝加载，省略报 `PLG-6021` 警告，哈希同时记入 Run Fingerprint。
- 扩展以 Plugness 进程权限运行且无沙箱隔离，`doctor` 会明确打印该信息与各扩展哈希，请仅加载受信任代码。

> **注意。** 若 `code_sha256` 与实际代码不符，`validate` 以 `PLG-6021` 失败并显示双方哈希。请将声明文件放在 `.plugness/extensions/` 并通过 `include` 引入，不要放进 `plugness_ext/<名称>/` 导致声明文件自身改变代码哈希。

---

**上一章：** [第 3 章 划定边界](03-boundaries.md) | **下一章：** [第 5 章 委派与收集](05-delegate-and-collect.md) 介绍 Dispatch Table、Task Ledger、Output Check、结果验收与 Artifact Store。
