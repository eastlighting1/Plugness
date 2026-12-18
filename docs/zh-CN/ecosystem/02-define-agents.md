# 2. 定义 Agent

> 语言: [English](../../en/ecosystem/02-define-agents.md) | [한국어](../../user/ecosystem/02-define-agents.md) | **简体中文**

本章介绍定义“创建什么样的 Agent、在何处工作、使用什么工具”的九项核心要素。`plugness.yaml` 中的 Project 声明全局边界、模型预设与工作目录策略，角色模板 Blueprint 与本次任务条件 Boot Brief 结合启动 Agent Instance，并通过 Tool Port 与 Agent Handle 对外交互。

```mermaid
flowchart TD
    PJ["Project (plugness.yaml)"] --> DM["Agent Domain (顶层隔离边界)"]
    PJ --> CL["Agent Class (模型·effort·max_turns)"]
    PJ --> WC_CFG["Workcell 配置 (root·mode)"]
    BP["Agent Blueprint (角色模板)"] --> INST["Agent Instance (单次运行)"]
    BR["Boot Brief (任务目标与输入)"] --> INST
    CL --> BP
    DM --> BP
    INST --> WC["Workcell (隔离工作目录)"]
    INST --> TP["Tool Port (工具白名单)"]
    INST --> HD["Agent Handle (名称@domain)"]
```

本章示例构成一个后端代码仓库项目：Main Agent **负责人**接收 Issue，并将其拆解委派给**实现者**与**审查者**。

## 2.1 Project

每个项目在 `plugness.yaml` 中仅放置一个 Project，用于声明全局公共默认值与任何 Blueprint 不可逾越的组织上限。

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

Project 的主要配置分为基础结构与运维控制两组：

- 基础结构与边界
  - `domains`（必填）：顶层隔离边界列表。仅有一个 Domain 时省略 `default_domain` 会自动采用该 Domain。
  - `classes`（必填）：命名模型预设列表。
  - `workcell`：工作目录位置与模式（默认 `{root: .plugness/state/workcells, mode: auto}`）。
  - `requires` 与 `limits`：项目级最低执行级别与宿主版本范围（`requires`，默认 `{egress: L1}`），以及不可突破的组织上限（`limits`，默认为空）。
  - `include`：引入类型目录之外的配置文件或文件夹。
- 运维与生命周期控制
  - `approvals`：审批超时与通知方式（默认 `{timeout: 15m, grant_ttl: 10m, notify: stdout}`）。
  - `control`：运行时控制命令的允许范围（默认允许全部五项命令，签发者 `operator`）。
  - `backends`：外部基础设施适配器（默认使用本地实现）。
  - `retention`：记录保留期限（默认 Trail 与 Ledger 365 天、会话 30 天、payload `redacted`）。
  - `hooks`：宿主 hook 超时配置（默认 `{timeout: 2s, observe_fail_open: false}`）。

**运行时变更：** Project 中绝大多数项不可变（P4）。例外包括 Class 的模型与 `effort`（需审批，P2）、Class 的 `max_turns`（仅限收紧，P2）、审批超时（自由，P1）。

## 2.2 Agent Domain

**Domain 是 Agent、工具、数据与记录归属的顶层隔离边界。** 不同 Domain 之间无法互相访问数据和 Agent。按团队、客户、产品等不可混用数据的维度划分 Domain；单团队小型项目使用一个 Domain 即可。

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

任何会话都不能在缺少 Domain ID 时启动。CLI 通过 `--domain ID` 指定（省略时解析项目默认 Domain）；Node SDK 通过 `Plugness.open(root, {domain, executable})` 或 `{domain, endpoint, tokenPath}` 连接，因自托管路径省略 `domain` 时会传入 `"default"`，请务必显式指定项目 Domain。Workcell、Trail 记录、Ledger 行、产物键名与 Live Config 文件均带有 Domain ID，缺少 Domain 的写入会被存储层以 `PLG-9022` 拒绝。

判定引擎每次判定都**最先**检查“请求 Domain = 目标 Domain”，不一致即以 `PLG-9009` 立即拒绝。位于某 Domain `paths` 内的 Connector 仅限该 Domain 使用，不在任何 `paths` 内的为公用。跨 Domain 通信仅允许 Agent Hub 路由表中显式声明 `cross_domain: true` 的路径，两个 Domain 的 `paths`（默认 `["."]`）重叠会报 `PLG-6011` 错误。

**运行时变更：** 不可变。

## 2.3 Agent Blueprint

**Blueprint 是 Agent 角色的模板**，包含职责说明、指令、模型等级、工具、边界、规则与完成条件。Blueprint 定义“这是什么样的 Agent”，Boot Brief 定义“这一次要做什么”。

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

该 Blueprint 引用了后续章节定义的三个资源：`code-policy` 与 `code-shield`（[第 3 章](03-boundaries.md)）、`code-check`（[第 5 章](05-delegate-and-collect.md)）。创建这些文件之前，`validate` 与 `run` 会以 `PLG-4001` 停止。

### 字段索引

| 分组 | 字段 | 默认值 |
|---|---|---|
| 身份与能力 | `purpose`、`instructions`、`handle`、`domains`、`class` | `class: standard` |
| 工具与机密 | `tools`、`secrets` | 无 |
| 边界 | `fence`、`web`、`egress`、`requires`、`on_unavailable` | `fence: {fs: workcell, net: off, shell: off}`、`web: off`、`on_unavailable: reject_assignment` |
| 判定 | `policy`、`shield` | `shield: [shield-basic]` |
| 信息与结果 | `knowledge`、`cache`、`shared`、`check`、`budget` | 无 |
| 协作 | `delegate`、`links` | `delegate: []`、`links: {allow: [], max_depth: 2}` |

### 编写指令与运行行为

`instructions` 只写角色的行为准则，把 Issue 编号、基线提交等本次任务细节留给 Brief。较长指令可通过 `instructions: file://prompts/implementer.md` 拆分为项目根目录内的独立文件。

不要在指令中放入时间、随机数、会话 ID 等动态值，否则会破坏固定前缀导致 prompt cache 失效。若其中含有带时刻的日期、UUID 或 Plugness 会话 ID，`validate` 会报 `PLG-6030` 错误。“不要修改测试文件”这类语句仅为软指引，实际拦截须使用 Output Shield 的 `allowed_paths` 或 Policy。

会话启动时，Blueprint 及其合并结果的哈希写入 Run Fingerprint。Claude Code 会限制加载范围以屏蔽用户本地配置，Codex 会生成会话专属的 `config.toml` 与 `AGENTS.md`，均不读取用户全局配置。恢复会话时重新计算 Blueprint 哈希，不一致则以 `PLG-9067` 拒绝恢复。

**运行时变更：** Blueprint 本身不可变。运行期间仅可调整 `class`（需审批）、`web: on → off`、`delegate` 与 `links`（仅限收紧）。

## 2.4 Boot Brief

**Brief 是在会话启动时一次性注入的任务上下文**，以固定结构保存目标、输入与验收标准，Main Agent 的委派契约也会渲染为 Brief。对话中的要求可能在上下文压缩时丢失，而 Brief 会持久化并在压缩后重新注入。

### 模板与取值

Brief 分为两类：**模板**定义结构，**任务文件**提供本次运行的具体取值。

```yaml
# .plugness/briefs/bugfix.yaml（模板）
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
# tasks/shipping-fee.yaml（本次任务的具体取值）
apiVersion: plugness/v1alpha1
kind: Brief
metadata: {name: shipping-fee}
spec:
  from: bugfix
  values:
    task_id: shop-412
    issue: "下单三件商品时被收取了三次运费"
    goal: Charge the shipping fee once per order.
    base_commit: 3f9c2e1d8b7a6c5e4f3021a9b8c7d6e5f4a3b2c1  # 完整 40 位哈希（git rev-parse HEAD）
    done_criteria: [All regression tests pass, Only src files change]
```

```sh
plugness run implementer --brief tasks/shipping-fee.yaml --host codex
```

模板通过 `template` 编写 `{{名称}}` 占位符与 `{{#each}}` 列表展开，用 `required`、`optional` 声明变量，并用 `types` 指定 `list` 等类型。任务文件通过 `from` 指定模板、在 `values` 填值，并用 `references` 附加参考资料；缺少必填变量会阻止启动。

`task_id`、`goal`、`done_criteria`、`base_commit` 是委派契约的核心字段，建议列入 `required`。模板引用未声明变量会报 `PLG-6017` 错误。渲染结果保存在会话记录与 `.plugness/state/` 中，便于事后核查。

**运行时变更：** 不可变。如需变更目标请启动新会话；运行中追加指引请使用第 7 章的 Steering。

## 2.5 Agent Class

**Class 是将模型、推理强度与最大 turn 数打包的命名预设。** Blueprint 不直接填写模型名，而是引用 Class 名称。

```yaml
# plugness.yaml（节选）
spec:
  classes:
    standard: {model: gpt-6.2-sol, effort: low, max_turns: 8}
    strong:   {model: gpt-6.2-sol, effort: high, max_turns: 30}
    lead:     {model: gpt-6.2-sol, effort: high, max_turns: 20}
```

使用 Class 可以在更换模型时无需逐个修改 Blueprint，让成本与能力等级清晰可见，并支持为运行中的升档操作挂载人工审批。

`max_turns` 由 Plugness 独立计数，达到上限后不再启动下一 turn。若 Blueprint 启用了 Budget 且其 Class 模型不在单价表中，校验会报 `PLG-6016` 错误。

**运行时变更：** 模型与 `effort` 为需审批等级（P2），通过 `plugness control change-class SESSION strong` 发起并经审批生效；`max_turns` 为仅限收紧等级（P2），通过 Live Config 下调。

## 2.6 Agent Instance

**Instance 是基于 Blueprint 与 Brief 启动的一次真实运行。** Main Agent 与 Sub-agent 都是 Instance，角色差异来源于 Plugness 自动挂载的工具集。

```sh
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

`run()` 在会话启动后立即返回。省略 `executable` 使用内置可执行文件，连接已有守护进程时改传 `endpoint` 与 `tokenPath`。结束后调用 `await plugness.close()`，中断会话通过 `plugness run --resume` 或 `plugness.resume()` 继续。

会话启动前按严格顺序执行六个步骤：

```mermaid
flowchart LR
    S1["1. 核验快照与 Brief"] --> S2["2. 实测宿主 vs requires"]
    S2 --> S3["3. 记录 Run Fingerprint"]
    S3 --> S4["4. 认领任务并建 Workcell"]
    S4 --> S5["5. 核对已加载工具清单"]
    S5 --> S6["6. 注入 Brief 并启动 turn"]
```

实测级别低于 `requires` 会拒绝启动，实际加载工具与 Blueprint 不一致也会立即中止。**Instance 具有非确定性**：Plugness 锁定输入、边界与检验，保证的不是“每次产出完全一致”，而是“每次产出都严格处于同一边界之内”。

**运行时变更：** 运行状态只能通过 Agent Control 改变。

## 2.7 Workcell

**Workcell 是分配给单个 Agent 专用的文件读写目录。** 多个 Agent 在同一仓库并行作业时文件修改互不干扰。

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

路径固定为 `{root}/{domain}/{task_id}`，位于项目内时请加入 `.gitignore`。`mode: auto` 对 Git 仓库自动选用 `git worktree`（需 Git 2.45.1+），否则使用目录复制，并将实际模式写入 Run Fingerprint；也可显式指定 `mode: worktree` 或 `mode: copy`。

`copy` 模式复制当前项目文件，排除 `.git`、`.plugness/state` 与 `.plugness/generated/bin`（保留被 `.gitignore` 忽略的文件）。总大小超过 64 MiB 或路径超过 240 字符时会拒绝启动并说明原因。

副本中仅包含检查点仓库，`git log` 不显示历史记录；启动文件为首个提交，每阶段新增提交，基线提交取自 Brief 的 `base_commit`。会话结束时**先将 diff 存入 Artifact Store 再删除 Workcell**，保存失败则报 `PLG-9063` 并保留 Workcell。

文件系统访问范围由 `fence.fs` 控制：

- `workcell`（默认）：仅限在自身 Workcell 内读写。
- `read_only`：禁止写入工具，在 `tools` 中列出写入工具报 `PLG-6001` 错误。
- `paths`：仅允许 `fence.paths` 中的路径，越界报 `PLG-6026` 错误。

**运行时变更：** 不可变，包括路径与基线提交。

> **注意。** 切勿手动删除运行中的 Workcell、SQLite 数据库或锁文件。强制终止后的恢复步骤见 [8.6 从中断中继续](08-audit-and-recover.md#86-从中断中继续)。

## 2.8 Tool Port

**Tool Port 是 Agent 与外界交互的唯一通道。** 未列于此的能力一概不可使用。

```yaml
spec:
  tools: [Read, apply_patch, orders.get_order]
```

`tools` 仅接受宿主内置工具名和 `<connector>.<tool>` 格式的 Connector 工具（如 `orders.get_order`、`devtools.run_tests`）。

- 各宿主内置工具清单
  - **Claude Code**：`Read`、`Write`、`Edit`、`MultiEdit`、`Grep`、`Glob`、`Bash`、`WebFetch`、`NotebookEdit`
  - **Codex**：`Read`、`Write`、`Edit`、`apply_patch`、`Grep`、`Glob`、`PowerShell`、`cmd`、`WebFetch`
- 校验与安全规则
  - 禁止使用通配符（`PLG-6002`），必须逐一显式列出。
  - `validate` 按全部宿主工具并集校验，`plan` 与 `apply` 按选定宿主清单二次校验。
  - 列出 Shell 工具（`Bash`、`PowerShell`、`cmd`）必须开启 `fence.shell`（`PLG-6012`）；如需参数级控制，应使用 Command Connector 仅暴露必要命令。

### Plugness 自动装配的工具

以 `plugness_` 开头的工具不要手写到 `tools` 中，Plugness 按角色与配置自动挂载；手动填写会报错。

| 工具 | 挂载条件 | 作用 |
|---|---|---|
| `plugness_read` | 所有 Agent（始终） | 通过 Reader 查询配置 |
| `plugness_status` | 所有 Agent（始终） | 查询自身任务状态 |
| `plugness_hub_send` | 所有 Agent（始终） | 通过 Hub 发送消息 |
| `plugness_report_done` | 绑定任务的 Sub-agent | 上报完成并触发 Output Check |
| `plugness_knowledge_search` | 配置了 `knowledge` | 检索内部知识库 |
| `plugness_note_append` | 配置了 `shared` | 向共享笔记追加内容 |
| `plugness_delegate` | Main Agent（有 `delegate` 表） | 委派子任务 |
| `plugness_collect` | Main Agent（有 `delegate` 表） | 收集子任务结果 |
| `plugness_accept` | Main Agent（有 `delegate` 表） | 验收结果 |
| `plugness_request_changes` | Main Agent（有 `delegate` 表） | 要求修改 |
| `plugness_cancel` | Main Agent（有 `delegate` 表） | 取消子任务 |
| `plugness_control` | Main Agent（有 `delegate` 表） | 暂停、恢复子会话并下达指令 |
| `plugness_link` | 配置了 `links.allow` | 调用其他 Agent 并取得回答 |

会话启动后立即核对实际加载工具清单，不一致则中止。若配置了 `Project.spec.limits.tools`，Blueprint 与委派表中的工具必须为其子集（`PLG-5101`）；调用 Tool Port 之外的工具以 `PLG-9016` 拒绝。

**运行时变更：** 工具列表不可变。如需运行中禁用某工具，请收紧 Action Policy。

## 2.9 Agent Handle

**Handle 是供其他 Agent、人与外部系统呼叫该 Agent 的固定名称**，格式为 `名称@domain`。

```yaml
spec:
  handle: reviewer@shop
```

会话 ID 每次重启都会变化，按会话 ID 联系会在重启后断联。固定 Handle 而只切换背后指向的活跃会话即可解决此问题。

Handle 与会话的映射保存在 Ledger 中并通过 compare-and-set 更新（超过重试上限报 `PLG-9024`）。两个 Blueprint 共用同一 Handle 或 Domain 不在 `domains` 内报 `PLG-6015` 错误；向已有活跃会话的 Handle 绑定新会话报 `PLG-9025`，向不存在的 Handle 发消息报 `PLG-9026`。

**运行时变更：** 不可变。会话切换更新的映射属于 Ledger 数据而非配置。

---

**上一章：** [第 1 章 快速开始](01-getting-started.md) | **下一章：** [第 3 章 划定边界](03-boundaries.md) 介绍执行级别 L0–L3、Tool Fence、Action Policy、Shield、Credential Broker 与 `Project.limits`。
