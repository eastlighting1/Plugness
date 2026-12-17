# 3. 划定边界

> 语言: [English](../../en/ecosystem/03-boundaries.md) | [한국어](../../user/ecosystem/03-boundaries.md) | **简体中文**

本章介绍如何限制 Agent 的**触达范围**、**可执行操作**以及**输入输出内容**。

| 功能 | 解决的问题 | 判定粒度 |
|---|---|---|
| [执行级别](#31-执行级别-l0l3) | 当前宿主是否真正强制执行了这项控制？ | 会话启动 |
| [Tool Fence](#32-tool-fence) | 可触达哪些工具、路径与网络？ | 整个会话 |
| [Action Policy](#33-action-policy) | 能否以这组参数发起本次调用？ | 单次调用 |
| [Input Shield](#34-input-shield) | 输入内容是否试图伪装成指令？ | 单次输入 |
| [Output Shield](#35-output-shield) | 输出结果是否包含机密、隐私或越界改动？ | 单份产物 |
| [Credential Broker](#36-credential-broker) | 凭据是否对 Agent 完全不可见？ | 单次连接器调用 |
| [Project.limits](#37-projectlimits组织的底线) | 任何团队配置都不可逾越的红线是什么？ | 配置校验 |

本章所有机制均遵循三条原则：

- **默认拒绝。** 未命中规则的请求、检查器故障、扩展代码超时，一律拒绝。
- **判定在模型之外完成。** 写在提示词中的禁止语句不是安全控制。
- **从严优先。** 多重判定叠加时，按 `deny > ask > allow` 取更严格的结果。

## 3.1 执行级别 L0–L3

**声明的控制在宿主中实际落实的强弱程度分为四个等级。** 因为文件系统、网络等控制无法仅靠 Plugness 自身拦住，而取决于宿主与操作系统的隔离能力。

| 级别 | 含义 | 示例（网络） |
|---|---|---|
| L0 | 无执行 | 仅停留在配置声明 |
| L1 | hook 层检查 | 在 hook 中检查 Claude 网页工具的 URL |
| L2 | 仅约束配合的程序 | 代理环境变量；忽略该变量的程序可绕过 |
| L3 | 操作系统 / 网络层强制执行 | 沙箱断网、容器网络策略强制仅放行代理 |

### 声明要求级别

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

| 项 | 对应范围 |
|---|---|
| `requires.fence` | 文件系统与 Shell 边界（见 [3.2](#32-tool-fence)） |
| `requires.egress` | 外部网络边界（见 [4.2](04-connect-outside.md#42-egress-proxy)） |
| `requires.policy` | 调用前的判定在多大程度上按参数粒度进行（见 [3.3](#33-action-policy)）。由 Plugness 直接判定的调用为 L2，两种宿主最高都能达到 L2 |

- 若 Blueprint 的要求级别低于 Project 的要求级别，直接报错（PLG-6008）。
- 可在 `Project.requires.hosts` 中约束宿主版本范围，如 `codex: {min: 0.175.0}`。

### 实测

```powershell
plugness doctor --host codex --probe --require L3
```

`doctor --probe` 会在当前宿主、版本与配置下实地测试拦截是否生效，结果分为 `measured`、`failed`、`unknown`。实测结果会与可执行文件、manifest 及配置指纹一并留存；只要宿主版本或配置发生变化，历史实测即失效，不能作为新配置的依据。

**实测低于要求时的处理。**

| `on_unavailable` | 结果 |
|---|---|
| `reject_assignment`（默认） | 拒绝启动会话。拒绝分配属于正常结果，不算运行成功 |
| `warn` | 记录警告后继续启动。安全敏感角色切勿使用 |

如果宿主绕过 Plugness 自行启动了会话，Plugness 无法阻拦其启动，此时 hook 会拒绝一切调用（PLG-9008、PLG-9010）。

> **注意。** 实测结果为 `failed` 或 `unknown` 时，切勿通过降低要求级别来蒙混过关，而应修复失效的控制机制。越是审查者这类“必须只读”的角色，越应要求 L3 并配置 `reject_assignment`。

## 3.2 Tool Fence

**Fence 限定 Agent 能触达的资源范围（文件路径、Shell、网络）**，不审查调用内容本身；内容判定由 [Action Policy](#33-action-policy) 负责。

```yaml
spec:
  fence:
    fs: workcell      # read_only | workcell | paths
    shell: off        # on | off
    net: off          # off | egress
    paths: []         # fs: paths 时的允许路径
```

| 字段 | 取值 | 默认 | 含义 |
|---|---|---|---|
| `fs` | `read_only` | | 禁止写入；若 `tools` 含写入工具报 PLG-6001 |
| | `workcell` | ✔ | 仅限在自身 [Workcell](02-define-agents.md#27-workcell) 内读写 |
| | `paths` | | 仅限 `paths` 中列出的路径；超出项目根或共享路径报 PLG-6026 |
| `shell` | `on` / `off` | `off` | 是否允许 Shell 工具；`off` 时列出 Shell 工具报 PLG-6012 |
| `net` | `off` / `egress` | `off` | `egress` 表示所有外连必须经由 [Egress Proxy](04-connect-outside.md#42-egress-proxy)；未引用 Egress 报 PLG-6010 |

**按宿主落地。** Fence 在会话启动时以宿主选项的形式应用。两种宿主都会在每次调用时检查文件工具的路径（L1）。Codex 的 Shell 命令还会在操作系统沙箱中运行。如果需要更强的隔离，请在 Blueprint 中写明 `requires: {fence: L3}` 并指定容器镜像（见[第 1 章](01-getting-started.md#用容器实现-l3-隔离)）。这样整个宿主都会在容器中运行。

**越界处理。** 超出 Fence 的调用会报 PLG-9017 并被拒绝。

**运行时变更：** Fence 本身不可变。运行期间如需收窄权限，可收紧 Action Policy。

## 3.3 Action Policy

**Policy 对每一次工具调用独立做出 `allow`（放行）、`ask`（请求人工审批）或 `deny`（拒绝）的判定。** 如果说 Fence 管“能碰到哪里”，Policy 管的就是“能不能用这些参数做这件事”。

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
       match: {argv: [git, push, "**"]}, reason: 推送操作由人工执行}
```

### 判定顺序

1. 校验 Domain 一致（不一致立即拒绝，PLG-9009）
2. 校验工具在 Tool Port 内（不在报 PLG-9016）
3. 校验 Fence（越界报 PLG-9017）
4. **规则评估**：按 Blueprint 的 `policy` 列表顺序及其内部 `rules` 顺序逐条匹配，命中**第一条**即采用其结果；无任何规则命中则 `deny`（PLG-9007）
5. 若配置了扩展规则（Extension），一并评估并取更严格的结果
6. 若存在 Live Config 策略，一并评估并取更严格的结果
7. 将判定写入 Action Trail。**写入失败则拒绝执行**（PLG-9005）

### 规则结构

| 键 | 必填 | 含义 |
|---|---|---|
| `id` | ✔ | 项目内唯一的规则 ID，写入审计记录时记为 `rule:<id>` |
| `tool` | ✔ | 精确工具名，不允许通配符 |
| `decide` | ✔ | `allow`、`ask`、`deny` |
| `match` | | 匹配条件；省略则对该工具的所有调用生效 |
| `reason` | | 返回给宿主与人工审批者的说明 |

不存在用于更改默认判定的 `default` 键——未命中规则永远拒绝。

### 匹配条件（`match`）

| 条件 | 匹配对象 | 示例 |
|---|---|---|
| `argv` | Shell 命令分词后的 token 序列 | `[git, {any: [status, diff]}, "**"]` |
| `path` | 文件路径（前提是能从工具参数中提取路径） | `{within: workcell}`、`{within: shared}`、`{within: ./src}`、`{glob: ["src/**/*.py"]}` |
| `url` | URL 的 `scheme`、`host`、`port`、`path` | `{host: {glob: "*.example.com"}}` |
| `arg` | 工具输入中的 JSON pointer 取值 | `{pointer: /kind, equals: shipping_delay_3000}` |
| `all`、`any`、`not` | 逻辑组合条件 | `{all: [{...}, {...}]}` |

- `arg` 仅支持 `equals`、`in`、`glob`、`matches`（正则），**不支持数值大小比较**。类似“金额满 10 万”的条件应通过 Extension 规则实现（见 [4.6](04-connect-outside.md#46-extension)）。
- 正则使用无回溯引擎执行，长度上限 1024 字符，不支持 `(?i)` 等内联标志；忽略大小写请用字符类 `[Ii]gnore`。
- 对内置工具使用 `path` 或 `url` 条件时，宿主 manifest 中必须定义从该工具输入提取路径/URL 的方式。`validate` 阶段无法确认宿主，会以“Validation evidence incomplete”（挂起检查 `CHK-6013`）结束，直到 `plan --host` 才最终定论。若已知输入字段名，直接用 `arg` 配合 JSON pointer（如 `{pointer: /file_path, glob: "src/**"}`）即可在校验阶段直接通过。`argv` 仅用于 Shell 工具与 Connector 工具。
- 路径先做规范化，再按路径段比对而非字符串前缀比对，因此 `/work/x-evil` 不会误匹配 `/work/x`。Windows 下不区分大小写。

### Shell 命令

Shell 命令会先解析为 **token 序列**而非纯字符串进行比对：

- `*` 匹配单个 token，`**` 匹配剩余 0 个或多个 token，`{any: [a, b]}` 匹配枚举值之一。
- 由 `;`、`&&`、`||`、`|` 串联的多条命令会逐条判定并取最严格结果。
- 解析器无法识别的语法（变量、`$( )`、反引号、未加引号的 `*`、here-document、`>` 等重定向）不会匹配任何 `argv` 规则，结果为 `deny` 或 `ask`，**绝不会变成 `allow`**。
- PowerShell 命令同样按 token 方式解析。Windows PowerShell 5.1 没有 `&&`，请用 `;` 连接。
- 如果 Workcell 是 Git worktree，仓库数据位于隔离区域之外。因此在容器内或 Codex 的 Shell 中，即使允许 `git` 命令也无法使用。如果 Agent 必须使用 `git`，请使用 `workcell.mode: copy`，或用 Command Connector 暴露所需命令（见 [4.3](04-connect-outside.md#43-private-connector)）。

### 警告

| 错误码 | 场景 |
|---|---|
| PLG-6003 | 被前置规则遮蔽、永远不会被评估到的死规则 |
| PLG-6004 | 无条件或仅凭 `**` 放行 Shell 工具的规则 |
| PLG-6013 | 引用了工具并不存在的输入字段的条件（永远无法命中） |

### 人工审批（`ask`）

判定为 `ask` 的调用不会执行，而是等待人工处理。任务状态变为 `waiting(approval)`。

```powershell
plugness approve --list
plugness approve apr-28
plugness deny apr-28 --reason "不要改动生产环境配置"
```

两种宿主的内置工具、Connector 和 Plugness 工具都以相同方式等待。批准后只执行该次调用；被拒绝或超过 `approvals.timeout` 时，模型会收到拒绝结果（见 [第 7 章](07-intervene-live.md)）。

### Codex 工具的判定

在由 Plugness 启动的 Codex 会话中，`Read`、`apply_patch`、`PowerShell` 等工具也由 Plugness 而不是 Codex 执行。因此与 Claude Code 一样，每次调用都会根据参数进行判定。如果不放心开放整个 Shell，可关闭 Shell（`fence.shell: off`），仅把必要的命令用 Command Connector 暴露出来。不经 Plugness 而直接启动的 Codex 会话不受此判定约束。

### 运行时变更

| 变更 | 等级 | 时机 |
|---|---|---|
| 新增或收紧规则 | 仅限收紧 | P1（下一次工具调用）。两种宿主相同 |
| 比启动策略更宽松 | — | 下一次会话（P4） |

判定时会同时评估启动策略与 Live 策略并取更严的一方，因此在 Live Config 中写 `allow` 也绝不会放宽启动时的基线策略（见 [7.2](07-intervene-live.md#72-变更等级)）。

## 3.4 Input Shield

**Input Shield 检查所有进入 Agent 的文本**，覆盖用户请求、工具返回值、知识库检索结果以及其他 Agent 发来的消息，目的是阻断或标记试图把数据伪装成指令的内容（prompt injection）。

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

| 字段 | 默认值 | 含义 |
|---|---|---|
| `input.patterns[]` | `[]` | `id`、`regex`、`action`（`flag`·`block`）、`applies_to` |
| `applies_to` | 四类全部 | `user`、`tool_result`、`retrieval`、`agent_message` |
| `input.max_bytes` | 1 MiB | 单次输入字节上限 |
| `input.allowed_mime` | 文本类 | 允许的 MIME 类型 |
| `input.classifier` | 无 | 分类器分数的 `flag_threshold`、`block_threshold` |
| `on_flag` | `mark` | 被标记为 `flag` 后的处置方式 |

### `flag` 与 `on_flag`

| `on_flag` | 效果 | 适用场景 |
|---|---|---|
| `mark` | 给输入打上“可疑数据”标记后继续透传 | 必须阅读外部文档才能完成任务（如调研） |
| `ask` | 将该输入之后的判定升级为人工审批 | 仅做标记仍不放心时 |
| `deny` | 直接拒绝 | 一旦出现可疑输入就必须中止任务时 |

`action: block` 的模式不受 `on_flag` 影响，一律直接拦截；若用户输入被拦截，该 turn 不会启动（PLG-9033）。

### 运行行为

- 外部数据会用固定分隔符包裹并附带来源标签，帮助模型区分“指令”与“数据”。
- 分类器只输出分数，由固定阈值决定处置。**分类器故障或超时一律按拦截处理**（PLG-9032）。启用分类器需配置 `Project.backends.classifier`（PLG-6025）。
- 用户输入在发送给模型之前检查，工具结果在返回给模型之前检查。两种宿主相同。

> **纵深防御。** 正则模式只能拦住已知话术。为防止漏网的注入造成实质危害，应同时在行动层（Policy 的 `ask`、Extension 规则）和输出层（Output Shield）设防。

**运行时变更：** 新增模式、收严阈值、收严 `on_flag` 属于仅限收紧，P1 生效。

## 3.5 Output Shield

**Output Shield 检查 Agent 对外输出的结果**，排查机密信息、个人隐私（PII）以及越界文件修改。只要命中任意一条违规，就会阻断结果交付（delivery）。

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

| 字段 | 默认值 | 含义 |
|---|---|---|
| `output.allowed_paths` | `["**"]` | 允许 diff 修改的路径范围 |
| `output.pii.patterns[]` | `[]` | 个人隐私正则（`id`、`label`、`regex`） |
| `output.external` | `false` | 为 `true` 时同时调用 `Project.backends.scanner` 外部扫描器 |

### 运行行为

- 内置两项检查：与 Credential Broker 持有的**机密原文比对**，以及**个人隐私正则匹配**。
- 将 Workcell diff 涉及的文件清单与 `allowed_paths` 核对。例如实现者改动了测试文件会被拦截。
- 外部扫描器会收到最终回答和已改动文件的新内容。扫描器报错、超时或返回格式异常一律按违规处理（PLG-9034）；扫描器版本记入 Run Fingerprint。
- 重试至上限仍存在违规时，最终阻断交付（PLG-9035）；若检查后内容持续变动则报 PLG-9036。
- **通过 Schema 校验不等于获准交付。** Output Check（格式与功能）与 Output Shield（安全）必须各自独立通过。

**运行时变更：** 规则与 `allowed_paths` 仅限收紧，P1（下一次检查）生效。

## 3.6 Credential Broker

**Broker 集中保管凭据，仅在发起对应 Connector 调用时临时注入。** Agent 的上下文、环境变量与日志中都不会出现明文机密。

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

- `secrets` 是“Connector 名称 → `secret://名称` 引用”的映射表，配置中绝不写明文。若配置中出现疑似明文机密，会直接报错（PLG-6005）且不打印该值。
- Connector 所需密钥未在 Blueprint 中映射报 PLG-4005；密钥库中查无此引用则在 `plan` 阶段报 PLG-4006。
- 密钥每次调用时从 Broker 实时取出并仅传给 Connector 进程，返回值与审计记录均做脱敏处理。
- Agent 会话的环境变量严格按白名单组装。
- 获取密钥失败时调用直接失败（PLG-9030），不会回退到其他来源。
- 基于文件的密钥存储必须放在 Workcell 与共享路径之外的私有目录。

**运行时变更。** Connector 与密钥引用的映射关系不可变；密钥值本身（密钥轮换）为自由变更、P1 生效，下一次调用即使用新密钥。

## 3.7 Project.limits：组织的底线

**`limits` 是任何 Blueprint 与团队配置都不可逾越的硬上限。** 平台团队在 `plugness.yaml` 中划定红线，各业务团队在红线内自由配置。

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

- 超出上限的值不会静默截断，而是直接报**配置错误**（PLG-5101），错误中会同时指出当前值、上限值及上限定义位置：

  ```text
  teams/payments/agents/payments-budget.yaml:5:12  error  PLG-5101
  Budget/payments-budget spec.limits.task_usd = "20" exceeds limit spec.limits.budget.task_usd = "5" (set at {"column":14,"layer":"project","line":15,"source":"plugness.yaml"})
  hint: lower the value or raise the limit in Project.spec.limits
  ```

- **省略同样报错。** 凡设有上限的字段，省略时不会放行默认值（PLG-5102）。例如设定了 `limits.budget`，则所有 Blueprint 都必须声明 `budget`；设定了 `limits.requires.egress: L3`，则所有 Blueprint 都必须显式声明 `requires.egress` 且不低于 L3。默认值推导出的结果也会受检：若 Egress 默认响应上限（10 MiB）大于 `limits.net.max_response_bytes`，每个 Egress 都必须显式写明上限。
- `deny_rules` 会与所有 Blueprint 的 Policy 一并评估，即使团队 Policy 写了 `allow` 也会被其拒绝。

**运行时变更：** 不可变。如需调整上限，必须修改 `plugness.yaml` 并重新校验、应用。
