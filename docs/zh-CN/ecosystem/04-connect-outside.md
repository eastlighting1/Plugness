# 4. 连接外部

> 语言: [English](../../en/ecosystem/04-connect-outside.md) | [한국어](../../user/ecosystem/04-connect-outside.md) | **简体中文**

本章介绍将 Agent 接入公网、内部服务、内部知识库与项目自定义代码的六项机制。所有外部连接均遵循相同的三条原则：

- **最小敞口。** 仅暴露必要的目标与操作。
- **入口必检。** 所有经由连接返回的数据都必须经过 Input Shield。
- **出口必记。** 所有对外请求与调用都记入 Action Trail。

在网络访问侧，[Web Gate](#41-web-gate)（`Blueprint.spec.web`）控制是否打开公开互联网入口，[Egress Proxy](#42-egress-proxy)（`.plugness/egress/`）将所有对外网络连接收口至单一代理并实施过滤。若要安全对接单个内部服务，可使用 [Private Connector](#43-private-connector)（`.plugness/connectors/`）；若要检索内部文档并仅返回相关片段，可挂载 [Knowledge Index](#44-knowledge-index)（`.plugness/knowledge/`）。重复执行的只读任务可通过 [Result Cache](#45-result-cache)（`.plugness/caches/`）复用历史结果，而 YAML 声明无法表达的自定义判定或基础设施适配，则通过 [Extension](#46-extension)（`kind: Extension` + `plugness_ext/`）挂载项目自研代码实现。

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

**Web Gate 是通往公开互联网的闸门。** 由于公网访问面最广、污染风险最高，默认处于关闭状态。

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

**规则。**

- 开启 `web: on` 时必须引用 `egress`（`PLG-6010`）。所有网页请求都经由 Egress Proxy 发出，所有响应都必须经过 Input Shield。
- `web: off` 的 Agent 发起网页调用会被 `PLG-9018` 拒绝。
- 像调研 Agent 这类必须阅读网页内容的场景，建议搭配 Input Shield 的 `on_flag: mark` 使用（见 [3.4](03-boundaries.md#34-input-shield)）。

**运行时变更。** 从 `off` 切换到 `on` 属于不可变变更，运行期间不允许开启，需等到下一次会话生效；从 `on` 切换到 `off` 属于仅限收紧，于 P1（从下一次网页调用起拒绝）生效，两种宿主表现一致。

## 4.2 Egress Proxy

**Egress Proxy 代理 Agent 发起的所有外部网络连接**，统一实施域名白名单与传输体积限制，将所有数据出站路径收口至一处。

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

`allow` 列出允许访问的主机名，支持 `*.example.com` 这类通配模式，但不可填写 IP 地址（`PLG-6018`）；必须通过 IP 访问的目标应写在 `allow_ip`（默认 `[]`）中。`ports`（默认 `[80, 443]`）限定允许端口，`max_request_bytes`（默认 1 MiB）与 `max_response_bytes`（默认 10 MiB）分别限制请求体与响应体大小，`requires`（默认 `L1`）则声明该 Egress 的最低执行级别。

### 运行行为

- 每个会话启动一个本地回环代理，代理地址与凭据仅注入宿主运行环境。
- 不在白名单内的请求返回 403；无论放行还是拒绝，所有请求均记录在 Action Trail 中。
- **仅靠代理本身无法防止绕过。** 代理环境变量只能约束配合的程序（L2）；要拦住忽略代理的程序，必须依赖沙箱断网或容器网络策略（L3）。设置 `requires: L3` 后，启动会话时会进行实测，达不到 L3 则不启动。L3 需要容器镜像（见[第 1 章](01-getting-started.md#用容器实现-l3-隔离)）。如果未指定镜像，`doctor --probe` 会给出如下提示。

```text
host claude 2.1.186 (supported version)
  settlement
    egress  measured L1 (permission callback only)   required L3     FAIL
    fence   measured L1 (permission callback only)   required L3     FAIL
    policy  measured L2 (decided by Plugness)   required L2     ok
            hint: This Blueprint requires operating-system isolation (L2 or L3) … Build an image that contains Claude Code and set PLUGNESS_CLAUDE_IMAGE to its sha256 ID.
```

**运行时变更。** 白名单与体积上限仅限收紧，P1 生效。代理每次收到请求都会读取 Live Config，最终生效的白名单为启动配置与 Live 配置的交集。

```sh
plugness live set "Egress/research-net:spec.allow" '["dart.fss.or.kr"]' --scope domain --id strategy
```

## 4.3 Private Connector

**Private Connector 是仅对接单一内部服务的窄口径工具集。** Agent 在不知道服务地址与凭据的情况下，只能调用预先定义好的操作。

**为何不用通用工具而用 Connector。** 赋予通用 HTTP 工具或数据库客户端，意味着 Agent 可以拼出任意 URL 或 SQL。Connector 将请求模板固化在配置中，只允许填入参数，让 Agent 能做什么在配置里一目了然。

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

在 Blueprint 中以 `<connector>.<tool>` 形式引用：

```yaml
spec:
  tools: [orders.get_order, orders.issue_refund]
  secrets: {orders: [secret://orders_api]}
  web: on
  egress: orders-net
```

HTTP Connector 调用按 Web 访问判定。请在 Blueprint 中声明 `web: on` 和 `egress`，并在 Egress 的 `allow` 中列出 `base_url` 的主机。解析到内部地址的主机还需要 `allow_ip`（见 [4.2](04-connect-outside.md#42-egress-proxy)）。未声明 `body` 的写入工具会把路径和查询未使用的输入作为 JSON 请求体发送。

如果 Command Connector 的 `argv` 第一个值只是名称（如 `python`），则从 `PATH` 中查找。命令在项目根目录下的 `cwd` 中运行，而不是在 Agent 的 Workcell 中。

### Connector 类型

| `type` | 连接目标 | 类型必填字段 | 工具必填字段 |
|---|---|---|---|
| `http` | 内部 HTTP API | `base_url` | `path`（另可选 `method`、`params`、`headers`、`body`） |
| `sql` | 数据库 | `driver`、`target` | `query`（另可选 `max_rows`） |
| `command` | 本地命令 | 无（`cwd`、`env` 可选） | `argv`（另可选 `output`、`ok_exit`） |
| `file` | 文件存储 | `root` | `op`（`read`·`list`）、`path` |
| `mcp` | 现有 MCP 服务 | `server`（另可选 `transport`） | 无 |

所有工具均必填 `name`、`description`、`input`（JSON Schema）与 `returns`。

### 强制执行的约束

- **输入 Schema 校验。** 每次调用前按 `input` 校验，不合法不执行（`PLG-9028`）。Schema 中每个属性都必须声明 `type`（只写 `enum` 会报 `PLG-3105`）。
- **固定请求模板。** 路径、查询与命令的模板固化在配置中，仅在 `{变量}` 占位处填入参数。接收任意自由 SQL、URL、命令或路径的输入定义会报错（`PLG-6007`）。
- **返回字段白名单。** 仅将 `returns` 列出的字段返回给 Agent，并以 `max_bytes` 限制返回体积。
- **超时控制。** 超出 `timeout` 即判失败（`PLG-9029`）。
- **Schema 锁定。** 运行期间工具 Schema 若发生变动，调用将被拒绝（`PLG-9013`）。
- 返回数据经字段过滤后，还需经过 Input Shield 才会送达 Agent。

### 写入工具：幂等与不确定结果

标记了 `write: true` 的工具应声明两项保护：`idempotency.key` 确保携带同一幂等键的重试请求在服务端只执行一次，`status` 则提供在结果不确定时反查实际执行状态的接口路径。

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

- 若未显式声明幂等键，Plugness 会根据 Domain、任务、工具、输入哈希与调用序号自动生成并保存；响应丢失后的重试会复用同一幂等键。
- 当出现超时无响应等**无法确定是否已执行**的情况时，任务会进入 `reconcile` 状态。Plugness 会通过 `status` 查询真实结果以继续推进；若直至审批超时仍无法确认，则以 `failed(unreconciled)` 结束。
- **切勿换一个新键重发来绕过 reconcile**，否则会导致重复执行（例如重复退款）。
- 缺少 `idempotency` 或 `status` 的写入工具会触发警告（`PLG-6014`）。

> **Command 工具的限制。** `idempotency` 与 `status` 仅适用于 `http` 和 `sql`。因为本地命令没有标准方法来识别相同请求，或在事后查询结果。所以 `write: true` 的 Command 工具会保留 `PLG-6014` 警告。警告不会阻止快照生成。这类工具请在 Policy 中设为 `ask`；如果需要查询结果，请改用 HTTP Connector。

### 用 Command Connector 替代 Shell

Shell 调用也会逐条命令判定（见 [3.3](03-boundaries.md#shell-命令)），但会出现什么命令由模型决定。仅用 Command Connector 暴露所需命令，可执行的命令和参数形式就固定在配置中。命令在 Agent 的隔离区域之外执行，因此也可以使用容器中没有的程序。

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

`output` 为 `lines` 或 `text` 的工具使用 `returns: [output]`。输出按 UTF-8 读取，如果不是 UTF-8，则按 Windows 控制台代码页读取。如果第一个值中的程序不在 `PATH` 中，`plan` 和 `run` 会以 `connector_program_missing` 结束。

**运行时变更。** 工具列表与 Schema 不可变；返回字段白名单与结果大小上限仅限收紧，P1 生效。

## 4.4 Knowledge Index

**Knowledge Index 负责检索内部文档，只向 Agent 返回相关片段**，结果中附带文档 ID 与索引版本号。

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

待索引文档在 `sources[]` 中通过 `id`、glob 形式的 `paths` 以及可选的 `exclude` 规则声明，单文件大小上限由 `max_file_bytes`（默认 1 MiB）控制。分块行为由 `chunking.strategy`（默认 `lines`，可选 `paragraphs`、`headings`）、`chunking.max_lines`（默认 40）与 `chunking.overlap_lines`（默认 5）共同决定。

检索模式由 `search.mode`（默认 `keyword`）指定，使用 `vector` 或 `hybrid` 时需要配置索引 Backend（`PLG-6024`）。返回条数、最低分与片段长度由 `search.top_k`（默认 5）、`min_score`（默认 0）和 `snippet_max_chars`（默认 800）控制；如需锁定到指定构建版本，可设置 `pin.index_version`。

### 使用方式

```sh
plugness knowledge build strategy-wiki
plugness knowledge search "竞品定价策略" -k 5
plugness knowledge search "竞品定价策略" --index-version 14
```

### 运行行为

- **会话启动时的索引版本会锁定到该会话。** 即使运行期间重建了索引，正在运行的会话仍继续读取旧版本，新版本从下一次会话生效，从而能准确追溯产物的依据版本。
- 被活跃会话锁定的索引版本不可删除（`PLG-9072`）。
- 检索参数在 Blueprint 级别固化，Agent 无法篡改。
- 检索结果会经过 Input Shield（`applies_to: retrieval`），文档中的语句一律视作数据而非指令。
- 索引缺失或构建失败直接报错，绝不以空结果冒充成功。

**运行时变更：** 不可变。

## 4.5 Result Cache

**Result Cache 复用相同只读任务的结果**，适合定期调研等反复读取同一批资料的场景，降低成本与耗时。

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

缓存配置通过 `task_types` 声明参与缓存的任务类型，通过 `ttl`（默认 `1h`）和 `max_entries`（默认 `10000`）控制有效期与最大条目数。修改 `data_version`（默认 `""`）即可在源数据更新时令旧条目自动失效。

### 运行行为

- 结果在任务被验收时保存，再次委派相同任务时查询。如果有已保存的结果，则不运行 Agent，任务直接变为 `done`。
- 缓存键由 Blueprint 哈希、规范化输入、数据版本与 Plugness 版本共同哈希生成；修改 Blueprint 会自动切换到新键。
- **仅限只读任务使用。** 若启用缓存的 Blueprint 不是只读角色，直接报错（`PLG-6020`），避免缓存跳过有副作用的写入操作。
- 为提高 prompt cache 命中率，Plugness 会固定系统提示词与工具列表的顺序。

**失效与变更。**

```sh
plugness cache purge --blueprint scout
plugness cache purge --older-than 3d
```

TTL 为自由变更，P3（下一次查询）生效；缓存键规则不可变。

## 4.6 Extension

**Extension 允许用项目代码挂载 YAML 声明无法表达的自定义判定或外部接入。** Plugness 按固定契约调用 Extension，并将其结果与其余判定合并。

| `type` | 职责 | 引用位置 |
|---|---|---|
| `rule` | 追加判定逻辑（如金额阈值、工作时间） | `Policy.spec.extensions` |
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

`rule` 扩展接收的请求与返回的响应采用固定格式：

```text
请求: {"protocol":1, "extension":"refund-limit", "call_id":"…", "type":"rule",
       "request":{"domain","session","role","host","phase","tool","input","chain","snapshot_id","live_revision"},
       "clock":"2026-12-11T09:00:00Z"}
响应: {"decision":"deny"|"ask"|"allow", "reason":"…"}
```

响应中只能包含 `decision` 与 `reason` 两个键；缺键、多键或值不在三者之中均视作格式错误并判 `deny`；退出码非 0 同样判 `deny`。`mode: resident` 会在会话期间常驻进程，通过 JSON-RPC 2.0（`extension.call`）通信。

`scanner` 与 `classifier` 的调用方式相同。信封中的 `protocol`、`extension`、`call_id`、`type` 一致，只有其余部分不同。

```text
scanner     请求: {…, "kind":"output", "content_ref":"data:application/octet-stream;base64,…"}
            响应: {"findings":[{"rule":"company/leak", "location":"text", "kind":"leak"}]}
classifier  请求: {…, "text":"待检查的输入"}
            响应: {"scores":{"injection":600}}
```

- `scanner` 会针对最终回答和每个已改动的文件各调用一次。`findings` 不为空时，交付会被阻断。
- `classifier` 的分数是 0 到 1000 之间的整数。取最高分与 Shield 的阈值比较。超时最长为 500ms。

Extension 声明使用 `type` 与 `protocol` 指定扩展类型和协议版本，用 `run` 声明启动命令，并通过 `mode` 选择 `command`（每次调用启动进程，默认）或 `resident`（常驻进程）。此外可配置单次调用超时 `timeout` 与启动超时 `startup_timeout`、工作目录 `cwd`，以及白名单形式的 `env`（仅填写需要传递的环境变量名称，未填写的变量不会传递），并通过 `code_sha256` 锁定代码完整性哈希。

### 规则

- **声明文件必须通过 `spec.include` 引入**，Extension 没有专属类型目录。
- **扩展只能把判定收得更严。** 最终判定取规则判定与扩展判定中更严格的一方；扩展返回 `allow` 无法推翻规则的 `deny` 或 `ask`。
- **失败即拒绝。** 超时、异常、不符合契约的响应一律判 `deny`（`PLG-9006`）。挂载了无法加载的 rule 扩展时，相关判定全部拒绝且 `doctor` 报错。
- **锁定代码哈希。** `code_sha256` 是将 `plugness_ext/<名称>/` 下所有文件的“路径 + SHA-256”按路径排序组成 JSON 数组后再取 SHA-256。哈希不匹配则拒绝加载；省略会报警告（`PLG-6021`）。该哈希同时记录在 Run Fingerprint 中。
- 扩展以 Plugness 进程自身权限运行，无沙箱隔离。`doctor` 会明确打印这一事实及各扩展的哈希，请仅加载受信任的代码。

> **注意。** 若 `code_sha256` 与实际代码不一致，`validate` 会以 `PLG-6021` 错误结束，并同时显示实际哈希和所填哈希。请先确认代码变更，再填入实际哈希。若把声明文件（`extension.yaml`）放进 `plugness_ext/<名称>/` 目录里，声明文件本身也会被计入哈希，因此应将声明文件放在 `.plugness/extensions/` 下并通过 `include` 引入。
