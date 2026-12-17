# 2. 定义 Agent

> 语言: [English](../../en/ecosystem/02-define-agents.md) | [한국어](../../user/ecosystem/02-define-agents.md) | **简体中文**

本章介绍用于定义“创建什么样的 Agent、在何处工作、使用什么工具”的各项功能。

| 功能 | 一句话说明 | 配置位置 |
|---|---|---|
| [Project](#21-project) | 项目全局公共配置与上限 | `plugness.yaml` |
| [Agent Domain](#22-agent-domain) | Agent、数据与记录归属的顶层边界 | `Project.spec.domains` |
| [Agent Blueprint](#23-agent-blueprint) | Agent 角色模板 | `.plugness/blueprints/` |
| [Boot Brief](#24-boot-brief) | 本次任务的目标、输入与完成条件 | `.plugness/briefs/`、任务文件 |
| [Agent Class](#25-agent-class) | 模型、推理强度与最大 turn 数的预设组合 | `Project.spec.classes` |
| [Agent Instance](#26-agent-instance) | 基于 Blueprint 与 Brief 启动的一次运行实例 | `plugness run`、SDK 库 |
| [Workcell](#27-workcell) | 每个 Agent 独立隔离的工作目录 | `Project.spec.workcell`、`Blueprint.spec.fence.fs` |
| [Tool Port](#28-tool-port) | Agent 可调用工具的完整白名单 | `Blueprint.spec.tools` |
| [Agent Handle](#29-agent-handle) | 其他 Agent 与人呼叫该 Agent 的固定名称 | `Blueprint.spec.handle` |

本章示例构成一个完整项目：在后端代码仓库中，**负责人（Main Agent）** 接收 Issue，并将其拆分委派给**实现者**与**审查者**。

## 2.1 Project

每个项目在 `plugness.yaml` 中仅放置一个 Project，用于声明全局公共配置，以及任何 Blueprint 都不可逾越的上限。

```yaml
# plugness.yaml
apiVersion: plugness/v1alpha1
kind: Project
metadata: {name: shop-backend}
spec:
  domains:
    - id: shop
  default_domain: shop
  workcell: {root: .workcells, mode: auto}
  classes:
    standard: {model: gpt-6.2-sol, effort: low, max_turns: 8}
    review:   {model: gpt-6.2-sol, effort: low, max_turns: 6}
    lead:     {model: gpt-6.2-sol, effort: high, max_turns: 20}
  requires:
    fence: L3
    hosts:
      codex: {min: 0.175.0}
  approvals: {timeout: 15m}
```

| 字段 | 必填 | 默认值 | 含义 | 详见 |
|---|---|---|---|---|
| `domains` | ✔ | — | Domain 列表 | [2.2](#22-agent-domain) |
| `default_domain` | | 若仅有一个 Domain 则默认为该 Domain | 未显式指定 Domain 时的默认值 | [2.2](#22-agent-domain) |
| `classes` | ✔ | — | 命名模型预设 | [2.5](#25-agent-class) |
| `workcell` | | `{root: .plugness/state/workcells, mode: auto}` | 工作目录位置与创建模式 | [2.7](#27-workcell) |
| `requires` | | `{egress: L1}` | 项目级最低执行级别与宿主版本范围 | [3.1](03-boundaries.md#31-执行级别-l0l3) |
| `limits` | | 无 | Blueprint 不可突破的上限 | [3.7](03-boundaries.md#37-projectlimits组织的底线) |
| `approvals` | | `{timeout: 15m, grant_ttl: 10m, notify: stdout}` | 审批超时与通知方式 | [7.5](07-intervene-live.md#75-human-attach) |
| `control` | | 全部五项命令，签发者 `operator` | 运行时控制命令的允许范围 | [7.4](07-intervene-live.md#74-agent-control) |
| `backends` | | 本地默认实现 | 外部基础设施适配器 | [6.8](06-run-many-agents.md#68-backend) |
| `retention` | | Trail·Ledger 365 天，会话 30 天，payload `redacted` | 记录保留期限 | [8.5](08-audit-and-recover.md#85-保留期限) |
| `hooks` | | `{timeout: 2s, observe_fail_open: false}` | 宿主 hook 超时配置 | — |
| `include` | | — | 类型目录之外的配置文件 | [1.2](01-getting-started.md#12-项目文件布局) |

**运行时变更：** Project 中绝大多数项不可变（P4）。例外包括 Class 的模型与 `effort`（需审批，P2）、Class 的 `max_turns`（仅限收紧，P2）、审批超时（自由，P1）。

## 2.2 Agent Domain

**Domain 是 Agent、工具、数据与记录归属的顶层隔离边界。** 不同 Domain 之间无法互相访问数据和 Agent。

**何时拆分。** 按团队、客户、产品等数据不可混用的维度划分。若仅由单个团队使用的小型项目，一个 Domain 即可满足需求。

```yaml
# plugness.yaml（节选）
spec:
  domains:
    - {id: payments, paths: [teams/payments]}
    - {id: support,  paths: [teams/support]}
```

```yaml
# Blueprint（节选）
spec:
  domains: [payments]
  handle: settlement@payments
```

**运行行为。**

- 任何会话都不能在缺少 Domain ID 的情况下启动。CLI 可通过 `--domain ID` 指定，省略时解析项目默认 Domain；Node 侧使用 `Plugness.open(root, {domain, executable})` 或 `{domain, endpoint, tokenPath}` 连接。Node 自托管路径若省略 `domain` 会传入字面量 `"default"`，因此应显式指定项目 Domain。
- Workcell、Trail 记录、Ledger 行、产物键名、Live Config 文件均带有 Domain ID。不带 Domain 的写入会被存储层直接拒绝（PLG-9022）。
- 判定引擎在每次判定时**最先**检查“请求 Domain = 目标 Domain”，不一致则不等评估其他规则直接拒绝（PLG-9009）。
- Connector 也归属 Domain。如果声明文件位于某个 Domain 的 `paths` 内，则只有该 Domain 的 Agent 可以使用。不属于任何 Domain 的 `paths` 的 Connector 为公用。
- 跨 Domain 通信仅允许通过 Agent Hub 路由表中明确标记 `cross_domain: true` 的路径进行（见 [6.5](06-run-many-agents.md#65-agent-hub)）。

**规则。**

- `paths` 指定归属该 Domain 的仓库路径，默认值为 `["."]`。两个 Domain 的路径存在重叠会报错（PLG-6011）。

**运行时变更：** 不可变。

## 2.3 Agent Blueprint

**Blueprint 是 Agent 角色的模板**，包含职责说明、指令、模型等级、工具、边界、规则与完成条件。Blueprint 回答“这是什么样的 Agent”，而“这一次要做什么”由 [Boot Brief](#24-boot-brief) 回答。

```yaml
# .plugness/blueprints/implementer.yaml
apiVersion: plugness/v1alpha1
kind: Blueprint
metadata: {name: implementer}
spec:
  purpose: 在分配的 Workcell 内修改源码。
  instructions: |-
    Work only in the assigned Workcell. Modify src files only.
    Never modify tests to obtain a passing result.
  handle: implementer@shop
  class: standard
  domains: [shop]
  tools: [Read, apply_patch]
  fence: {fs: workcell, net: off, shell: off}
  web: off
  policy: [code-policy]
  shield: [code-shield]
  check: code-check
```

### 字段索引

| 分组 | 字段 | 默认值 | 对应章节 |
|---|---|---|---|
| 身份 | `purpose`、`instructions`、`handle`、`domains` | — | 本章 |
| 能力 | `class` | `standard` | [2.5](#25-agent-class) |
| 工具 | `tools`、`secrets` | — | [2.8](#28-tool-port)、[3.6](03-boundaries.md#36-credential-broker) |
| 边界 | `fence`、`web`、`egress`、`requires`、`on_unavailable` | `fence: {fs: workcell, net: off, shell: off}`、`web: off`、`on_unavailable: reject_assignment` | [第 3 章](03-boundaries.md)、[第 4 章](04-connect-outside.md) |
| 判定 | `policy`、`shield` | `shield: [shield-basic]` | [第 3 章](03-boundaries.md) |
| 信息 | `knowledge`、`cache`、`shared` | — | [第 4 章](04-connect-outside.md)、[5.8](05-delegate-and-collect.md#58-shared-workspace) |
| 协作 | `delegate`、`links` | `delegate: []`、`links: {allow: [], max_depth: 2}` | [5.1](05-delegate-and-collect.md#51-dispatch-table)、[6.4](06-run-many-agents.md#64-agent-link) |
| 结果 | `check`、`budget` | — | [5.3](05-delegate-and-collect.md#53-output-check)、[6.6](06-run-many-agents.md#66-budget-guard) |

### 编写指令

- `instructions` 应只写角色的行为准则；本次任务的具体细节（如 Issue 编号、基线提交）应写在 Brief 中。
- 较长的指令可通过 `instructions: file://prompts/implementer.md` 拆分为独立文件，仅允许读取项目根目录内的文件。
- 不要在指令中放入时间、随机数、会话 ID 等每次运行都会变化的内容，否则会破坏固定前缀导致 prompt cache 失效（PLG-6030）。
- **禁止语句不是硬控制。** “不要修改测试文件”只是给模型的软指引；真正强制拦截需要借助 Output Shield 的 `allowed_paths` 或 Policy。

### 运行行为

- 会话启动时，Blueprint 及其合并结果的哈希会写入 Run Fingerprint，作为该会话的身份标识。
- 在 Claude Code 中会显式限定配置加载范围，屏蔽用户本地配置；在 Codex 中会生成会话专属的 `config.toml` 与 `AGENTS.md`，不使用用户全局配置。
- 恢复（resume）会话时会重新计算 Blueprint 哈希，若不一致则拒绝恢复（PLG-9067）。

**运行时变更：** Blueprint 本身不可变。运行期间可调整的仅有 `class`（需审批）、`web: on → off`、`delegate` 与 `links`（仅限收紧）。

## 2.4 Boot Brief

**Brief 是在会话启动时一次性注入的任务上下文**，以结构化形式固定目标、输入与验收标准。Main Agent 委派 Sub-agent 时签订的“委派契约”即渲染为 Brief。

**为何独立出来。** 通过对话传达的任务条件在上下文压缩时可能丢失。Brief 会持久化在文件与会话记录中，压缩后仍会重新注入（见 [5.6](05-delegate-and-collect.md#56-working-context)）。

### 模板与取值

Brief 分为两类：**模板**定义结构，**任务文件**提供本次运行的具体取值。

```yaml
# .plugness/briefs/bugfix.yaml — 模板
apiVersion: plugness/v1alpha1
kind: Brief
metadata: {name: bugfix}
spec:
  template: |-
    Issue: {{issue}}
    Goal: {{goal}}
    Base: {{base_commit}}
    Acceptance: {{#each done_criteria}}{{this}}; {{/each}}
  required: [task_id, issue, goal, base_commit, done_criteria]
  types: {done_criteria: list}
```

```yaml
# tasks/shipping-fee.yaml — 本次任务的具体取值
apiVersion: plugness/v1alpha1
kind: Brief
metadata: {name: shipping-fee}
spec:
  from: bugfix
  values:
    task_id: shop-412
    issue: "下单三件商品时被收取了三次运费"
    goal: Charge the shipping fee once per order.
    base_commit: 3f9c2e1
    done_criteria: [All regression tests pass, Only src files change]
```

```powershell
plugness run implementer --brief tasks/shipping-fee.yaml --host codex
```

| 字段 | 含义 |
|---|---|
| `template` | 含变量占位符（`{{名称}}`）的正文，支持用 `{{#each}}` 展开列表 |
| `required` / `optional` | 必填 / 可选变量；缺少必填变量时拒绝启动会话 |
| `types` | 变量类型（如 `list`） |
| `from` | 任务文件引用的模板名 |
| `values` | 本次任务的变量取值 |
| `references` | 随任务一同传入的参考资料 |

**规则。**

- `task_id`、`goal`、`done_criteria`、`base_commit` 是委派契约的核心字段，应放入模板的 `required` 中。
- 模板中使用了但未在 `required` 或 `optional` 中声明的变量会触发报错（PLG-6017）。
- 渲染后的最终文本会保存在会话记录与 `.plugness/state/` 的会话文件中，便于事后核查“该 Agent 当时收到的精确指令”。

**运行时变更：** 不可变。如需变更目标，请启动新会话；运行中追加指引应通过 Steering 注入而非修改 Brief（见 [7.4](07-intervene-live.md#74-agent-control)）。

## 2.5 Agent Class

**Class 是将模型、推理强度与最大 turn 数打包在一起的命名预设。** Blueprint 不直接填写模型名，而是引用 Class 名称。

```yaml
# plugness.yaml（节选）
spec:
  classes:
    standard: {model: gpt-6.2-sol, effort: low, max_turns: 8}
    strong:   {model: gpt-6.2-sol, effort: high, max_turns: 30}
    lead:     {model: gpt-6.2-sol, effort: high, max_turns: 20}
```

**为何抽象为 Class。**

- 切换模型时无需逐个修改所有 Blueprint。
- 成本与能力等级通过名称直观呈现，可以明确表达“这项任务需要 `strong`”。
- 可以在运行期间为模型升档挂载审批流程。

**运行行为。**

- `max_turns` 独立于宿主 SDK 选项，由 Plugness 亲自计数；达到上限后不再启动下一个 turn。
- 若启用了 Budget 的 Blueprint 所用 Class 的模型不在 Budget 单价表中，会直接报错（PLG-6016），因为缺少单价就无法核算费用。

**运行时变更。**

| 配置项 | 等级 | 时机 | 操作方式 |
|---|---|---|---|
| 模型、`effort` | 需审批 | P2 | `plugness control change-class SESSION strong` → 审批 |
| `max_turns` | 仅限收紧 | P2 | Live Config |

## 2.6 Agent Instance

**Instance 是基于特定 Blueprint 与 Brief 启动的一次真实运行。** Main Agent 与 Sub-agent 都是 Instance，两者的角色差异体现在 Plugness 自动装配的工具集上（见 [2.8](#28-tool-port)）。

**启动方式。**

```powershell
plugness run implementer --brief tasks/shipping-fee.yaml --host codex
```

```ts
import { Plugness } from "plugness";

const plugness = await Plugness.open(".", {
  domain: "shop", executable: process.env.PLUGNESS_EXECUTABLE,
}); // 设置所用 bundle 可执行文件的绝对路径。
const session = await plugness.run({
  blueprint: "implementer",
  brief: { from: "bugfix", values: { task_id: "shop-412", /* ... */ } },
  host: "codex",
});
```

`run()` 在会话启动后立即返回，不会等到结果产出。省略 `executable` 时，使用包内自带的可执行文件。连接已有守护进程时，用 `endpoint` 与 `tokenPath` 替代 `executable`。库使用完毕后调用 `await plugness.close()` 清理连接。中断的会话可用 `plugness run --resume` 或 `plugness.resume()` 继续（见 [8.6](08-audit-and-recover.md#86-从中断中继续)）。

**启动时 Plugness 执行的步骤。**

1. 核验 Domain、Blueprint、Brief 与快照。
2. 实测宿主执行级别并与 Blueprint 的 `requires` 比对，不足则拒绝启动。
3. 计算并记录 Run Fingerprint（见 [8.2](08-audit-and-recover.md#82-run-fingerprint)）。
4. 在 Ledger 中认领（claim）任务并创建 Workcell。
5. 将宿主实际加载的工具列表与 Blueprint 计算结果比对，不一致则中止。
6. 注入 Brief 并进入 turn 循环。

**Instance 具有非确定性。** 相同输入下模型的输出也会不同。Plugness 锁定的是输入（Fingerprint）、边界（Fence、Policy）与检验（Output Check）；它保证的不是“每次产出完全一致”，而是“每次产出都严格处于同一边界之内”。

**运行时变更：** 运行状态只能通过 Agent Control 改变（见 [7.4](07-intervene-live.md#74-agent-control)）。

## 2.7 Workcell

**Workcell 是分配给单个 Agent 专用的文件读写目录。** 即使多个 Agent 在同一仓库中并行作业，彼此的文件改动也不会互相干扰。

```yaml
# plugness.yaml（节选）
spec:
  workcell: {root: .workcells, mode: auto}
```

```yaml
# Blueprint（节选）
spec:
  fence: {fs: workcell}
```

**运行行为。**

- 目录路径固定为 `{root}/{domain}/{task_id}`。位于项目内的 `root` 应加入 `.gitignore`。
- `mode: auto` 在目标是 git 仓库时使用 git worktree，否则采用目录复制；实际使用的模式记录在 Run Fingerprint 中。也可以用 `mode: worktree` 和 `mode: copy` 直接指定。git worktree 需要 git 2.45.1 或更高版本。
- `copy` 复制项目目录中当前的文件。`.git`、`.plugness/state` 和 `.plugness/generated/bin` 不会复制，被 `.gitignore` 忽略的文件会复制。文件总量超过 64 MiB，或存在超过 240 个字符的路径时，会话不会启动，并会说明原因。副本中只有用于检查点的仓库，因此 `git log` 看不到以前的历史。会话启动时的文件是第一个提交，每个步骤结束时再增加一个提交，所以 `git status` 和 `git diff` 只显示上一次提交之后的改动。
- 基线提交取自 Brief 中的 `base_commit`。
- 会话结束时，**先将 diff 保存到 Artifact Store，再清理 Workcell**。该顺序严格固定，避免产物在清理阶段丢失；若保存失败则不会删除 Workcell（PLG-9063）。

**与 `fence.fs` 的关系。**

| `fence.fs` | 含义 |
|---|---|
| `workcell`（默认） | 仅允许在自身 Workcell 内读写 |
| `read_only` | 禁止使用写入工具；若在 `tools` 中列出写入工具则报错（PLG-6001） |
| `paths` | 仅允许访问 `fence.paths` 列出的路径；超出项目根目录或共享路径则报错（PLG-6026） |

**运行时变更：** 不可变，包括路径与基线提交。

> **注意。** 切勿手动删除运行中的 Workcell、SQLite 数据库或锁文件。强制终止后的恢复步骤请遵循 [8.6](08-audit-and-recover.md#86-从中断中继续)。

## 2.8 Tool Port

**Tool Port 是 Agent 与外界交互的唯一通道。** 未列于此的能力一概不可使用。

```yaml
spec:
  tools: [Read, apply_patch, orders.get_order]
```

### 允许填写的名称

| 类别 | 格式 | 示例 |
|---|---|---|
| 宿主内置工具 | 宿主原生工具名 | Claude Code：`Read`、`Write`、`Edit`、`MultiEdit`、`Grep`、`Glob`、`Bash`、`WebFetch`、`NotebookEdit` / Codex：`Read`、`Write`、`Edit`、`apply_patch`、`Grep`、`Glob`、`PowerShell`、`cmd`、`WebFetch` |
| Connector 工具 | `<connector>.<tool>` | `orders.get_order`、`devtools.run_tests` |

- 禁止使用通配符（PLG-6002），必须逐一列出。
- `validate` 按全部宿主工具的并集校验，`plan` 与 `apply` 按选定宿主的清单二次校验。例如 `Bash` 存在于 Claude Code 但不存在于 Codex。
- 若列出 Shell 工具（`Bash`、`PowerShell`、`cmd`），必须开启 `fence.shell`（PLG-6012）。若需要参数级控制，请不用 Shell，而用 Command Connector 仅暴露所需命令（见 [4.3](04-connect-outside.md#43-private-connector)）。

### Plugness 自动装配的工具

以 `plugness_` 开头的工具不要手写到 `tools` 中，Plugness 会按角色与配置自动挂载；手动填写反而会报错。

| 工具 | 挂载对象 | 触发条件 | 作用 |
|---|---|---|---|
| `plugness_read` | 全部 | 始终挂载 | 通过 Reader 查询配置 |
| `plugness_status` | 全部 | 始终挂载 | 查询自身任务状态 |
| `plugness_hub_send` | 全部 | 始终挂载 | 通过 Hub 发送消息 |
| `plugness_report_done` | Sub-agent | 绑定任务的会话 | 上报完成 → 触发 Output Check |
| `plugness_knowledge_search` | 全部 | 配置了 `knowledge` | 检索内部知识库 |
| `plugness_note_append` | 全部 | 配置了 `shared` | 向共享笔记追加内容 |
| `plugness_delegate` | Main Agent | 配置了 `delegate` 表 | 委派子任务 |
| `plugness_collect` | Main Agent | 同上 | 收集子任务结果 |
| `plugness_accept` | Main Agent | 同上 | 验收结果 |
| `plugness_request_changes` | Main Agent | 同上 | 要求修改 |
| `plugness_cancel` | Main Agent | 同上 | 取消子任务 |
| `plugness_control` | Main Agent | 同上 | 暂停、恢复子会话并下达指令（见 [7.4](07-intervene-live.md#74-agent-control)） |
| `plugness_link` | 全部 | 配置了 `links.allow` | 调用其他 Agent 并取得回答（见 [6.4](06-run-many-agents.md#64-agent-link)） |

**运行行为。**

- 会话启动后立即将宿主实际加载的工具清单与预期清单核对，若存在差异直接中止会话。
- 若配置了 `Project.spec.limits.tools`，Blueprint 及委派表中的工具必须为其子集（PLG-5101）。
- 调用未在 Tool Port 中的工具将触发 PLG-9016 并被拒绝。

**运行时变更：** 工具列表本身不可变。若需在运行中禁用某个工具，应通过收紧 Action Policy 实现（见 [3.3](03-boundaries.md#33-action-policy)）。

## 2.9 Agent Handle

**Handle 是供其他 Agent、人以及外部系统呼叫该 Agent 的固定名称**，格式为 `名称@domain`。

```yaml
spec:
  handle: reviewer@shop
```

**为何需要 Handle。** 会话 ID 每次重启都会变化，若其他 Agent 直接按会话 ID 联系，重启后就会断联。Handle 保持不变，变的只是其背后指向的当前活跃会话。

**运行行为。**

- Handle 与当前会话的映射关系保存在 Ledger 中，采用 compare-and-set 原子更新。若两个进程同时争抢更新，仅有一个能成功（超过重试上限报 PLG-9024）。
- 两个 Blueprint 共用同一 Handle，或 Handle 中的 Domain 不在 Blueprint 的 `domains` 内，均报错（PLG-6015）。
- 试图将新会话绑定到已有活跃会话的 Handle 会被拒绝（PLG-9025）；向不存在的 Handle 发消息报 PLG-9026。

**运行时变更：** 不可变。会话切换时变化的映射关系属于 Ledger 运行数据，而非配置项。
