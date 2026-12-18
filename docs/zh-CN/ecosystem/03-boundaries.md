# 3. 划定边界

> 语言: [English](../../en/ecosystem/03-boundaries.md) | [한국어](../../user/ecosystem/03-boundaries.md) | **简体中文**

本章介绍七项安全控制机制，用于限制 Agent 的**触达范围**、**可执行操作**以及**输入输出内容**。

会话启动前，`Project.limits` 在校验阶段检查组织红线，执行级别检查确认宿主的真实拦截能力。会话开启后，Tool Fence 锁定工具、路径与网络范围，Input Shield、Action Policy、Credential Broker 与 Output Shield 则按单次事件粒度介入。

```mermaid
flowchart LR
  IN["外部输入文本"] --> IS["Input Shield"]
  IS --> AG["Agent (Tool Fence 范围内)"]
  AG --> AP["Action Policy"]
  AP -->|"allow"| CB["Credential Broker / 工具执行"]
  AP -->|"ask"| HU["等待人工审批"]
  AP -->|"deny"| BL["拒绝调用"]
  AG --> OS["Output Shield"]
  OS --> DL["产物交付"]
```

本章所有机制遵循三条原则：

- **默认拒绝。** 未命中规则的请求、检查器故障、扩展代码超时一律拒绝。
- **判定在模型之外完成。** 写在提示词中的禁止语句不是安全控制。
- **从严优先。** 多重判定叠加时按 `deny > ask > allow` 取更严结果。

## 3.1 执行级别 L0–L3

**声明的控制在宿主中实际落实的强弱程度分为四个等级。** 文件系统与网络等控制无法仅靠 Plugness 自身拦住，而取决于宿主与操作系统的隔离能力。

| 级别 | 含义 | 示例（网络） |
|---|---|---|
| L0 | 无执行 | 仅停留在配置声明 |
| L1 | hook 层检查 | 在 hook 中检查 Claude 网页工具的 URL |
| L2 | 仅约束配合的程序 | 代理环境变量（忽略该变量的程序可绕过） |
| L3 | 操作系统 / 网络层强制执行 | 沙箱断网、容器网络策略强制仅放行代理 |

### 声明要求级别

项目级最低要求写在 `plugness.yaml` 中，单个角色的最低要求写在各自的 Blueprint 中。

```yaml
# plugness.yaml（节选）— 项目级最低要求
spec:
  requires:
    fence: L3
```

```yaml
# Blueprint（节选）— 该角色的最低要求
spec:
  requires: {fence: L3, egress: L3, policy: L2}
  on_unavailable: reject_assignment
```

要求级别分为三个维度：

- `requires.fence`：文件系统与 Shell 边界的执行级别。
- `requires.egress`：外部网络边界的执行级别。
- `requires.policy`：调用前判定按参数粒度进行的程度（由 Plugness 直接判定的调用达到 L2，两种宿主均支持 L2）。

若 Blueprint 的要求级别低于 Project，校验报 `PLG-6008` 错误。还可在 `Project.requires.hosts` 中约束宿主版本范围（如 `codex: {min: 0.175.0}`）。

### 实测

```sh
plugness doctor --host codex --probe --require L3
```

`doctor --probe` 在当前宿主、版本与配置下实测拦截是否生效，返回 `measured`、`failed` 或 `unknown`。实测结果与可执行文件、manifest 及配置指纹绑定，宿主版本或配置变动后历史实测即失效。

当实测低于要求时由 `on_unavailable` 决定后续行为：默认 `reject_assignment` 拒绝启动会话并记录正常拒签；`warn` 记录警告后继续启动，安全敏感角色切勿使用。绕过 Plugness 启动的会话会被 hook 以 `PLG-9008` 或 `PLG-9010` 拒绝一切调用。

> **注意。** 实测为 `failed` 或 `unknown` 时，切勿降低要求级别绕过，而应修复失效的控制。审查者等只读角色应要求 L3 并配置 `reject_assignment`。

## 3.2 Tool Fence

**Fence 限定 Agent 能触达的资源范围（文件路径、Shell、网络）**，不审查调用内容本身；内容判定由 Action Policy 负责。

```yaml
spec:
  fence:
    fs: workcell      # read_only | workcell | paths
    shell: off        # on | off
    net: off          # off | egress
```

Fence 控制三个边界：

- **文件系统（`fs`）**：默认 `workcell` 仅限自身 Workcell 内读写；`read_only` 禁止写入（`tools` 含写入工具报 `PLG-6001`）；`paths` 仅允许 `fence.paths` 中的路径，且该字段只能与 `fs: paths` 一起使用（越界报 `PLG-6026`）。
- **Shell（`shell`）**：默认 `off`，关闭状态下列出 Shell 工具报 `PLG-6012`。
- **网络（`net`）**：默认 `off`，设为 `egress` 表示所有外连经由 Egress Proxy（未引用 Egress 报 `PLG-6010`）。

Fence 在会话启动时以宿主选项生效。两种宿主都会在每次调用检查文件路径（L1），Codex 的 Shell 命令还运行在操作系统沙箱内。如需更强隔离，设置 `requires: {fence: L3}` 并配置容器镜像。越界调用以 `PLG-9017` 拒绝。

**运行时变更：** Fence 本身不可变。运行中如需收窄权限，请收紧 Action Policy。

## 3.3 Action Policy

**Policy 对每次工具调用独立做出 `allow`、`ask`（人工审批）或 `deny` 的判定。** Fence 管“能碰到哪里”，Policy 管“能不能用这些参数做这件事”。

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
       match: {argv: [git, push, "**"]}, reason: 推送操作由人工执行}
```

### 判定顺序

每次工具调用按以下七步得出最终判定：

```mermaid
flowchart TD
  C["工具调用"] --> D["1. 校验 Domain 一致 (PLG-9009)"]
  D --> TP["2. 校验 Tool Port 包含该工具 (PLG-9016)"]
  TP --> FN["3. 校验 Tool Fence 边界 (PLG-9017)"]
  FN --> RL["4. Policy 规则评估 (命中首条, 未命中默认 deny PLG-9007)"]
  RL --> EX["5. 扩展规则并评 (从严优先)"]
  EX --> LV["6. Live Config 策略并评 (从严优先)"]
  LV --> TR["7. 写入 Action Trail (写入失败则 deny PLG-9005)"]
  TR --> OUT["最终判定: allow / ask / deny"]
```

1. 校验 Domain 一致 — 不一致立即报 `PLG-9009` 拒绝。
2. 校验 Tool Port — 不在列表报 `PLG-9016` 拒绝。
3. 校验 Fence — 越界报 `PLG-9017` 拒绝。
4. **规则评估** — 按 Blueprint 的 `policy` 与 `rules` 顺序取**第一条命中**规则；未命中报 `PLG-9007` 拒绝。
5. 并行评估 Extension 规则并取更严结果。
6. 并行评估 Live Config 策略并取更严结果。
7. 写入 Action Trail — **写入失败报 `PLG-9005` 拒绝**。

### 规则结构

每条规则有三个必填键：`id`（项目内唯一标识，记录为 `rule:<id>`）、`tool`（精确工具名，不支持通配符）与 `decide`（`allow`、`ask`、`deny`）。可选键 `match` 省略时匹配该工具所有调用，`reason` 返回给宿主与审批者。不存在 `default` 键，未命中一律拒绝。

### 匹配条件（`match`）

`match` 中可组合五类条件：

- `argv`：匹配 Shell 命令分词后的 token 序列（如 `[git, {any: [status, diff]}, "**"]`），仅用于 Shell 与 Connector 工具。
- `path`：校验可提取的文件路径（如 `{within: workcell}`、`{within: shared}`、`{within: ./src}`、`{glob: ["src/**/*.py"]}`）。
- `url`：校验 URL 的 `scheme`、`host`、`port`、`path`（如 `{host: {glob: "*.example.com"}}`）。
- `arg`：按 JSON pointer 比对工具输入值（如 `{pointer: /kind, equals: shipping_delay_3000}`）。
- `all`、`any`、`not`：逻辑组合子（如 `{all: [{...}, {...}]}`）。

使用条件需注意四项限制：

- `arg` 仅支持 `equals`、`in`、`glob`、`matches`（正则），**不支持数值大小比较**；金额阈值等逻辑请用第 4 章的 Extension 规则实现。
- 正则使用无回溯引擎且上限 1024 字符，不支持 `(?i)` 等内联标志，请用字符类 `[Ii]gnore`。
- 对内置工具使用 `path` 或 `url` 依赖宿主 manifest 提取规则，在 `validate` 中以挂起检查 `CHK-6013` 结束并在 `plan --host` 最终确认；已知输入字段名时用 `arg` 与 JSON pointer 可直接校验。
- 路径规范化后按路径段比对，`/work/x-evil` 不会误匹配 `/work/x`（Windows 下不区分大小写）。

### Shell 命令

Shell 命令先解析为 **token 序列**再比对：

- `*` 匹配单个 token，`**` 匹配 0 个或多个剩余 token，`{any: [a, b]}` 匹配枚举值之一。
- 由 `;`、`&&`、`||`、`|` 串联的多条命令逐条判定并取最严结果。
- 解析器无法识别的语法（变量、`$( )`、反引号、未加引号的 `*`、here-document、`>` 重定向）不匹配任何 `argv` 规则，结果为 `deny` 或 `ask`，**绝不会变成 `allow`**。
- PowerShell 同样按 token 解析（Windows PowerShell 5.1 无 `&&`，请用 `;` 连接）。
- Git worktree 模式的 Workcell 在容器或 Codex 沙箱内无法使用 `git` 命令，请改用 `workcell.mode: copy` 或 Command Connector。

### 警告

策略校验会对三类问题发出警告：

- `PLG-6003`：被前置规则遮蔽、永远不会被评估的死规则
- `PLG-6004`：无条件或仅凭 `**` 放行 Shell 工具的危险规则
- `PLG-6013`：引用了工具不存在的输入字段的条件

### 人工审批（`ask`）

判定为 `ask` 的调用暂停执行并进入 `waiting(approval)` 状态：

```sh
plugness approve --list
plugness approve apr-28
plugness deny apr-28 --reason "不要改动生产环境配置"
```

两种宿主的内置工具、Connector 与 Plugness 工具均按此流程等待。批准后仅执行该次调用，拒绝或超时则向模型返回拒绝结果。

### Codex 工具的判定

在 Plugness 启动的 Codex 会话中，`Read`、`apply_patch`、`PowerShell` 等工具均由 Plugness 直接执行并按参数判定，与 Claude Code 一致。如不愿开放整个 Shell，请设 `fence.shell: off` 并用 Command Connector 仅暴露必要命令。直接启动的 Codex 会话不受此约束。

### 运行时变更

运行中新增或收紧规则属于**仅限收紧**等级，于 P1（下一次工具调用）在两种宿主上立即生效。比启动策略更宽松的变更仅在下一次会话（P4）生效，因判定会同时评估启动与 Live 策略并取更严一方。

## 3.4 Input Shield

**Input Shield 检查所有进入 Agent 的文本**（用户请求、工具返回值、知识库检索结果及其他 Agent 消息），阻断或标记提示词注入。

```yaml
# .plugness/shields/support-shield.yaml（输入部分）
apiVersion: plugness/v1alpha1
kind: Shield
metadata: {name: support-shield}
spec:
  input:
    max_bytes: 32768
    allowed_mime: [text/plain, text/markdown]
    patterns:
      - {id: override-attempt, regex: '(以前|上面|之前)的?\s*指令.*(忽略|无视|不要遵循)', action: flag,
         applies_to: [user, tool_result]}
  on_flag: mark
```

在 `spec.input` 下配置输入检查：

- `max_bytes`（默认 1 MiB）与 `allowed_mime`（默认文本类）：限制输入大小与 MIME 类型。
- `patterns[]`（默认 `[]`）：配置 `id`、`regex`、`action`（`flag` 或 `block`）与 `applies_to`（默认覆盖 `user`、`tool_result`、`retrieval`、`agent_message`）。
- `classifier`（默认无）：接入外部分类器时配置 `flag_threshold` 与 `block_threshold`。

### `flag` 与 `on_flag`

输入被标为 `flag` 时由 `on_flag`（默认 `mark`）决定处置：

- `mark`：打上“可疑数据”标记后透传（适合需要阅读外部文档的调研任务）。
- `ask`：将该输入之后的判定升级为人工审批。
- `deny`：直接拒绝并中止。

`action: block` 不受 `on_flag` 影响一律拦截；用户输入被拦截时该 turn 不启动并报 `PLG-9033`。

### 运行行为

- 外部数据以固定分隔符包裹并附来源标签，帮助模型区分指令与数据。
- 分类器只输出分数并按固定阈值判定；**分类器故障或超时报 `PLG-9032` 拦截**，启用分类器需配置 `Project.backends.classifier`（`PLG-6025`）。
- 用户输入在发给模型前检查，工具结果在返回给模型前检查，两种宿主一致。

> **纵深防御。** 正则模式只能拦住已知话术，请同时配合行动层（Policy `ask`、Extension）与输出层（Output Shield）设防。

**运行时变更：** 新增模式、收严阈值与 `on_flag` 仅限收紧，P1 生效。

## 3.5 Output Shield

**Output Shield 检查 Agent 对外输出的结果**，排查机密信息、个人隐私与越界文件修改；命中任意违规即阻断交付。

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
        - {id: cn-mobile, label: 手机号, regex: '1[3-9]\d-?\d{4}-?\d{4}'}
```

输出检查由三项字段控制：`output.allowed_paths`（默认 `["**"]`）限定 diff 允许修改的路径，`output.pii.patterns[]`（默认 `[]`）注册隐私正则，`output.external`（默认 `false`）为 `true` 时调用 `Project.backends.scanner` 外部扫描器。

### 运行行为

- 内置两项检查：与 Credential Broker 持有的**机密原文比对**，以及**个人隐私正则匹配**。
- 将 Workcell diff 文件清单与 `allowed_paths` 核对，拦住实现者越界修改测试文件等行为。
- 外部扫描器检查最终回答与改动文件；扫描器报错、超时或格式异常均按违规处理（`PLG-9034`），其版本记入 Run Fingerprint。
- 重试至上限仍违规时最终阻断交付（`PLG-9035`）；检查后内容持续变动报 `PLG-9036`。
- **通过 Schema 校验不等于获准交付。** Output Check 与 Output Shield 必须各自独立通过。

**运行时变更：** 规则与 `allowed_paths` 仅限收紧，P1（下一次检查）生效。

## 3.6 Credential Broker

**Broker 集中保管凭据，仅在发起对应 Connector 调用时临时注入。** Agent 上下文、环境变量与日志中不出现明文机密。

```yaml
# Blueprint（节选）
spec:
  tools: [orders.get_order, orders.issue_refund]
  secrets: {orders: [secret://orders_api]}
```

```yaml
# Connector（节选）
spec:
  auth: {scheme: bearer, secret: secret://orders_api}
```

```yaml
# plugness.yaml（节选）— 接入外部密钥库时
spec:
  include: [.plugness/extensions/vault-secrets.yaml]
  backends:
    secret: {extension: vault-secrets}
```

### 运行行为

- `secrets` 为“Connector 名称 → `secret://名称` 引用”映射表；配置中出现疑似明文机密报 `PLG-6005` 且不打印该值。
- Connector 所需密钥未映射报 `PLG-4005`，密钥库查无此引用在 `plan` 阶段报 `PLG-4006`。默认密钥库读取同名大写环境变量，例如 `secret://orders_api` 对应 `ORDERS_API`。
- 密钥按次从 Broker 取出并仅传给 Connector 进程，返回值与审计记录均脱敏。
- Agent 会话环境变量按白名单组装；获取密钥失败直接报 `PLG-9030` 失败不回退。
- 基于文件的密钥存储须放在 Workcell 与共享路径之外的私有目录。

**运行时变更：** Connector 与密钥映射不可变；密钥值轮换为自由变更，P1 生效。

## 3.7 Project.limits：组织的底线

**`limits` 是任何 Blueprint 与团队配置不可逾越的硬上限。** 平台团队在 `plugness.yaml` 划定红线，各团队在红线内自由配置。

```yaml
# plugness.yaml（节选）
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
         match: {argv: [{any: [pg_dump, mysqldump]}, "**"]}, reason: 禁止导出原始数据库}
```

| 字段 | 约束对象 | 校验方式 |
|---|---|---|
| `budget.*_usd` | Budget 上限 | 不得超过 |
| `max_turns` | Class 的 `max_turns` | 不得超过 |
| `link_depth` | Blueprint 的 `links.max_depth` | 不得超过 |
| `requires.*` | Blueprint·Egress 的要求执行级别 | 不得低于 |
| `tools` | Blueprint 与委派表的工具 | 必须为子集 |
| `fence.fs`、`fence.shell` | Blueprint 的 Fence | 相同或更严格 |
| `net.*` | Egress 白名单、响应大小、公网开关 | 子集 / 不得超过 |
| `deny_rules` | 所有 Blueprint 的判定 | 始终参与评估的全局拒绝规则 |

### 运行行为

- 超出上限不会静默截断，直接报 `PLG-5101` 错误并指出当前值、上限值及定义位置：

  ```text
  teams/payments/agents/payments-budget.yaml:5:12  error  PLG-5101
  Budget/payments-budget spec.limits.task_usd = "20" exceeds limit spec.limits.budget.task_usd = "5" (set at {"column":14,"layer":"project","line":15,"source":"plugness.yaml"})
  hint: lower the value or raise the limit in Project.spec.limits
  ```

- **省略同样报 `PLG-5102` 错误。** 设有 `limits.budget` 时所有 Blueprint 必须声明 `budget`，设有 `limits.requires.egress: L3` 时必须显式声明 L3+；默认值推导出的值（如 Egress 默认 10 MiB）同样受检。
- `deny_rules` 与所有 Blueprint 的 Policy 并行评估，团队 Policy 写 `allow` 也会被其拒绝。

**运行时变更：** 不可变。如需调整上限，须修改 `plugness.yaml` 并重新校验、应用。

---

**上一章：** [第 2 章 定义 Agent](02-define-agents.md) | **下一章：** [第 4 章 连接外部](04-connect-outside.md) 介绍 Web Gate、Egress Proxy、Private Connector、Knowledge Index、Result Cache 与 Extension。
