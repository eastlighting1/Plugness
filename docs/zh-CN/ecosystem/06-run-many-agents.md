# 6. 运维多个 Agent

> 语言: [English](../../en/ecosystem/06-run-many-agents.md) | [한국어](../../user/ecosystem/06-run-many-agents.md) | **简体中文**

本章介绍持续接收请求的常驻服务，以及多个团队的 Agent 相互联系的环境。

```mermaid
flowchart LR
  Req["请求"] --> Router["Intent Router (选择负责 Blueprint)"]
  Router --> Ledger["Ledger (queued)"]
  Ledger --> Disp["Work Dispatcher (分配到空闲槽位)"]
  Disp --> Agent["Agent Instance"]
  Scaler["Agent Scaler (调整实例数, 替换卡死会话)"] --> Disp
  Budget["Budget Guard (费用上限)"] --> Agent
  Agent <-->|"Agent Link (直接调用)"| Peer1["其他 Agent"]
  Agent <-->|"Agent Hub (按路由表中转, 含跨 Domain)"| Peer2["其他团队 Agent"]
  Agent -.-> Watch["Agent Watch (指标与告警)"]
```

在常驻服务环境中，八个组件分工协作。首先由 [Intent Router](#61-intent-router)（`Routes.spec.intent`）根据请求内容选择负责的 Blueprint，再由 [Work Dispatcher](#62-work-dispatcher)（`Operations.spec.dispatch`）将待办任务分配到空闲的 Agent 槽位，而 [Agent Scaler](#63-agent-scaler)（`Operations.spec.scale`）负责按队列长度调节运行中的 Agent 数量并替换卡死会话。

Agent 之间的协作通过两条通道完成：[Agent Link](#64-agent-link)（`Blueprint.spec.links`）让 Agent 像调用工具一样直接调用另一个 Agent，[Agent Hub](#65-agent-hub)（`Routes.spec.hub`）则按路由表中转 Agent 间消息。整体运维的稳定性与可扩展性由强制执行费用上限的 [Budget Guard](#66-budget-guard)（`.plugness/budgets/`）、采集指标并在异常时告警的 [Agent Watch](#67-agent-watch)（`.plugness/watch/`），以及用于替换存储和队列等底层基础设施的 [Backend](#68-backend)（`Project.spec.backends`）提供保障。

## 6.0 启动常驻服务

```sh
plugness serve
plugness serve --host claude     # 所有会话固定使用同一宿主
```

`serve` 先校验要应用的配置，然后在退出之前持续分配待办任务并启动宿主会话。宿主按每个任务的 Blueprint 的 Class 决定（见[第 1 章](01-getting-started.md#选择宿主)）。与此同时，`serve` 会将卡死的会话和中断的任务重新放回队列，投递 Hub 消息，处理审批超时，并计算指标和告警。如果计算机休眠后唤醒，导致会话的分配时间（lease）已过，该会话也会以同样方式回到队列并重新启动。

任务从另一个终端或程序提交。

```sh
plugness task submit --text "运费被收取三次的 bug" --done "添加回归测试" --base-commit HEAD
plugness task delegate --blueprint bugfixer --task-type bugfix --goal "修复运费重复收取" --done "添加回归测试" --base-commit HEAD
```

`task submit` 由 [Intent Router](#61-intent-router) 选择负责的 Blueprint，`task delegate` 则直接指定。两条命令都在提交任务后立即结束。结果可用 `plugness ledger ls` 和 `plugness task collect` 查看。

```ts
import { Plugness } from "plugness";

const plugness = await Plugness.open(".", {
  domain: "devassist",
  endpoint: process.env.PLUGNESS_ENDPOINT,   // serve 启动时输出的地址
  tokenPath: process.env.PLUGNESS_TOKEN,     // <项目>/.plugness/state/run/operator.token
});
try {
  await plugness.tasks.delegate({
    blueprint: "bugfixer",
    task_type: "bugfix",
    task: {goal: issue.title, inputs: [issue.url],
      done_criteria: ["regression test added", "all tests pass"], base_commit: issue.headSha},
  });
} finally { await plugness.close(); }
```

## 6.1 Intent Router

**Intent Router 根据请求内容决定由哪个 Blueprint 承接。** 它用于通过 `plugness task submit` 提交的请求；`task delegate` 直接指定负责的 Blueprint，因此不经过它。

```yaml
# .plugness/routes/devassist.yaml
apiVersion: plugness/v1alpha1
kind: Routes
metadata: {name: devassist-routes}
spec:
  intent:
    task_types: {bugfix: bugfixer, doc-answer: doc-answerer, dep-bump: dep-bumper}
    keywords:
      - {id: kw-bug,  any: [bug, 错误, 复现, exception, stack trace], blueprint: bugfixer}
      - {id: kw-deps, any: [依赖, 升级, CVE, bump], blueprint: dep-bumper}
    classify:
      enabled: true
      class: router
      choices: [bugfixer, doc-answerer, dep-bumper]
    on_no_match: human_review
```

选择依据分为三级，按优先级依次检查，前一级命中后不再走后一级。第一级检查请求中的 `task_type` 字段，按 `intent.task_types` 的任务类型与 Blueprint 映射匹配；若未命中，第二级检查 `intent.keywords[]` 的关键词规则，只要出现 `any` 中任一词就路由至对应 Blueprint；最后第三级使用 `intent.classify` 进行模型分类，该项默认为 `enabled: false`。

```mermaid
flowchart TD
  Sub["请求 (task submit)"] --> S1{"第 1 级: task_type 是否匹配?"}
  S1 -->|"匹配"| Ledger["创建 Ledger 任务 (queued)"]
  S1 -->|"未匹配"| S2{"第 2 级: keywords 规则是否匹配?"}
  S2 -->|"匹配"| Ledger
  S2 -->|"未匹配"| S3{"第 3 级: classify 启用且分类成功?"}
  S3 -->|"从 choices 中选出"| Ledger
  S3 -->|"none 或失败"| NM{"on_no_match 策略"}
  NM -->|"human_review (默认)"| Rev["审批队列 (approve --blueprint)"]
  Rev -->|"批准"| Ledger
  Rev -->|"拒绝 (deny)"| Drop["丢弃请求"]
  NM -->|"reject"| Rej["直接拒绝请求"]
```

### 运行行为

模型分类的输出严格限定在 `choices` 中的 Blueprint 名称与 `none` 之间；列表外的值、格式错误或分类失败均不采纳。

若三级都未命中，则按 `on_no_match` 处理。默认值 `human_review` 会将请求送入人工复核队列，此时该请求**尚未成为 Ledger 任务**。它会出现在审批队列（`plugness approve --list`）中，由人工执行 `plugness approve apr-12 --blueprint bugfixer` 指定负责的 Blueprint 后才会创建任务，而 `plugness deny apr-12` 会丢弃该请求。若设为 `reject`，则直接拒绝未命中的请求。路由结果及命中依据（哪一级、哪条规则）均会写入记录。

**运行时变更：** 路由规则为自由变更，P3（下一请求）生效，不影响正在运行的会话。

## 6.2 Work Dispatcher

**Work Dispatcher 不检查请求内容，只负责将待办任务分配给空闲的 Agent 槽位。**

```yaml
# .plugness/operations/devassist.yaml
apiVersion: plugness/v1alpha1
kind: Operations
metadata: {name: devassist-ops}
spec:
  dispatch:
    max_concurrent: 12
    lease: 20m
    heartbeat: 30s
    policies:
      - {id: keep-one-bugfixer, blueprint: bugfixer, min_queue: 1}
  scale:
    k: 4
    max: 12
    interval: 30s
    idle_timeout: 10m
    retries: {max: 2, backoff_base: 1m, backoff_cap: 10m, jitter_permille: 200}
```

分配行为由 `spec.dispatch` 下的四个字段控制。`dispatch.max_concurrent` 设定最大并发任务数（默认 `4`），运行时可自由变更并于 P3（下一次 claim）生效。其余三个字段均为不可变：`dispatch.lease` 设定单次分配的租约有效期（默认 `10m`）；`dispatch.heartbeat` 设定存活心跳周期（默认 `1m`），且 `lease` 必须不小于 `heartbeat` 的 3 倍（PLG-6019）；`dispatch.policies[]`（默认 `[]`）通过 `blueprint` 与 `min_queue` 按 Blueprint 设定分配条件。

### 运行行为

认领（claim）为原子更新，两个分配器不会同时抢到同一任务。租约时长在 claim 时锁定，之后修改配置不会影响已认领任务的租约。租约过期后任务自动回到 `queued`，该次尝试记为 `lost`。触及预算上限或并发上限时不予认领（PLG-9061）。每个项目只能定义一个 Operations 资源（PLG-6022）。

## 6.3 Agent Scaler

**Agent Scaler 根据队列长度调节运行中的 Agent 数量，并替换无响应的卡死会话。**

扩缩容与重试参数在 `Operations` 的 `spec.scale` 中配置。`scale.k`（默认 `1`）定义单个 Agent 对应的待办任务数，`scale.max`（默认 `4`）限制最大 Agent 数量，`scale.interval`（默认 `30s`）决定评估周期，超过 `scale.idle_timeout`（默认 `10m`）无任何事件即判定会话卡死。重试次数由 `scale.retries.max`（默认 `3`）封顶，退避节奏由 `scale.retries.backoff_base`（默认 `5s`）、`backoff_cap`（默认 `5m`）和 `jitter_permille`（默认 `100`）控制。

### 运行行为

目标 Agent 数按 `min(max, ceil(队列长度 / k))` 计算，相同队列长度始终得到确定结果。距上一事件超过 `idle_timeout` 无任何动静时，Scaler 会中止会话并将任务重新放回队列，但等待所委派子任务的时间、等待人工审批的时间，以及 Connector 调用在自身 `timeout` 之内所花的时间不计算在内。因只重复同一调用、无进展而被中止的会话，其任务在重试上限之内也会回到队列。

配置了 `handle` 的 Blueprint 只有一个槽位，在前一个任务被验收之前，同一 Handle 的下一个任务会等待。如果设置 `fixer`、`fixer-01`、`fixer-02` 这样只有 Handle 不同的 Blueprint，它们可以相互替代。达到重试上限后任务转为 `failed`；当 Budget Guard 发出预算耗尽信号时，Scaler 会停止新的认领。

**运行时变更：** 所有参数均为自由变更，P3（下一评估周期）生效。

## 6.4 Agent Link

**Agent Link 允许 Agent A 像调用普通工具一样直接调用 Agent B**，适合结算 Agent 向汇率 Agent 查询汇率这类比任务委派更轻量的同步问答。

```yaml
# 结算 Agent（节选）
spec:
  links:
    allow: [{to: fx-rate}]
    max_depth: 2
```

```yaml
# 汇率 Agent（节选）：未配置 links，不能调用任何其他 Agent
spec:
  handle: fx-rate@payments
```

配置包含两个字段：`links.allow[].to`（默认 `[]`）列出允许该 Agent 调用的 Blueprint 名称或 Handle，`links.max_depth`（默认 `2`）限制调用链的最大深度。

### 运行行为

配置了 `links.allow` 的 Agent 会获得 `plugness_link` 工具。被调用的 Agent 以自己的工具和边界运行独立会话，通过 Check 的回答作为工具结果返回，无需另行验收，最长等待 5 分钟。输入与输出均按 Schema 校验。

Link 具有方向性，允许 A → B 不代表允许 B → A。配置中若出现环路（A → B → … → A），校验直接报错（PLG-6006）；运行时消息会携带调用链，若同一 Handle 再次出现则直接拒绝。`max_depth` 不得超过 `Project.limits.link_depth`。由于 Link 调用在宿主进程之外判定，因此在 Codex 中同样支持 P1 级实时控制。

Agent Link 与委派（Dispatch Table）适用场景不同。Agent Link 表现为单次工具调用并立即返回，结果按 Schema 检验，适合查汇率、查规章等简短查询；委派则会创建任务并由 Ledger 全程追踪，结果须经过 Output Check 与验收，适合产出独立交付物的工作。

**运行时变更：** 允许列表与最大深度仅限收紧，P1 生效。

## 6.5 Agent Hub

**Agent Hub 按策略与审计要求在 Agent 之间、Domain 之间中转消息。** 严格按路由表转发，不经过模型推理。

```yaml
# .plugness/routes/cross-team.yaml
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

路由规则写在 `hub.routes[]`（默认 `[]`）中，每条规则包含 `id`、源与目标 Handle（`from`、`to`）、允许的消息类型 `types`（如 `assign`、`amend`、`question`、`progress` 等），以及是否允许跨 Domain 路由的 `cross_domain`（默认 `false`）。全局层面由 `hub.max_payload_bytes`（默认 64 KiB）限制单条消息体上限，由 `hub.queue_limit`（默认 1000）限制队列积压上限。

### 运行行为

消息结构固定包含 `from`、`to`、`task_id`、`type`、`payload`、`chain`。路由表外的路径、未放行的消息类型，以及 `cross_domain: false` 的跨 Domain 发送一律拒绝（PLG-9009）。Schema 校验失败的消息会进入死信队列（dead-letter），不会静默丢弃，便于事后排查；队列已满时拒绝接收新消息（PLG-9031）并向发送方明确报错。

如果收到 `question` 的 Handle 没有运行中的会话，则以新任务启动会话。该 Agent 的回答以 `submit` 返回给提问方，任务通过 Check 后自动结束。等待回答的 Agent 不消耗 turn，收到回答后继续工作；如果未在时限内收到回答，任务以 `failed(input_timeout)` 结束。投递给接收方 Agent 的消息会经过 Input Shield（`applies_to: agent_message`）。默认队列基于 SQLite，可通过 `Project.backends.queue` 替换。

```sh
plugness hub send --to settlement@payments --type question --payload '{"merchant":"M-2231","question":"结算挂起原因"}'
```

人工发送的消息以 `operator@<domain>` 为来源。要使用此命令，路由表中必须有 `from: operator@payments, to: settlement@payments` 的路径。Agent 使用 `plugness_hub_send` 工具发送消息。

**运行时变更：** 路由表为自由变更，P3（下一条消息）生效；消息 Schema 不可变。

## 6.6 Budget Guard

**Budget Guard 强制执行费用上限**，覆盖会话、任务、Domain 与单日四个维度。

```yaml
# .plugness/budgets/devassist.yaml
apiVersion: plugness/v1alpha1
kind: Budget
metadata: {name: devassist-budget}
spec:
  limits:
    task_usd: "4"
    day_usd: "250"
    domain_usd: "6000"
  pricing:
    version: "2026-12"
    models:
      claude-sonnet-5-5: {input_per_mtok: "3", output_per_mtok: "15"}
      claude-haiku-5-5:  {input_per_mtok: "1", output_per_mtok: "5"}
  on_exhausted: waiting
  waiting_timeout: 12h
```

```yaml
# Blueprint（节选）
spec:
  budget: devassist-budget
```

上限在 `limits` 下通过 `session_usd`、`task_usd`、`day_usd`（UTC 单日）和 `domain_usd`（Domain 总累计上限，无按月重置）设定，金额均用字符串表示。单价信息由写入 Run Fingerprint 的 `pricing.version` 与各模型单价 `pricing.models.<模型>`（`input_per_mtok`、`output_per_mtok`、`cache_read_per_mtok`、`cache_write_per_mtok`、`max_output_tokens`）组成。预算耗尽时的行为由 `on_exhausted`（默认 `waiting`，也可设为 `failed`）和等待预算的最长时长 `waiting_timeout`（默认 `1h`）控制。

### 运行行为

每个 turn 结束时按“用量 × 单价表”累加费用，若用量记录失败则停止继续推进（PLG-9051）。一旦超出上限，系统不会在 turn 执行到一半时硬切断，但**不再启动下一个 turn**，Scaler 也会暂停新认领。设为 `on_exhausted: waiting` 时任务转入 `waiting(budget_exhausted)`，待预算变更获批后恢复。

Blueprint 所用 Class 的模型不在单价表中时会报校验错误（PLG-6016）。委派子任务时，子任务预算不得超过委派者剩余预算（PLG-9052）。若配置了 `Project.limits.budget`，所有 Budget 都必须在上限内，且所有 Blueprint 都必须声明 `budget`（见 [3.7](03-boundaries.md#37-projectlimits组织的底线)）。

**运行时变更：** 下调上限属于仅限收紧等级，在 P2 生效；上调上限属于需审批等级，同样在 P2 生效。执行上调命令后会创建审批请求，批准后立即应用并让等待中的任务继续执行。

```sh
plugness live set "Budget/devassist-budget:spec.limits.day_usd" '"300"' --scope domain --id devassist
plugness approve apr-77     # 批准后应用该值，等待中的任务继续执行
```

## 6.7 Agent Watch

**Agent Watch 以数值指标汇总运行状态，并在出现异常时触发告警。**

```yaml
# .plugness/watch/devassist.yaml
apiVersion: plugness/v1alpha1
kind: Watch
metadata: {name: devassist-watch}
spec:
  alarms:
    - {id: success-drop, metric: task_success_permille, op: lt, threshold: 850, window: 1h}
    - {id: cost-spike,   metric: cost_micro_usd,        op: gt, threshold: 40000000, window: 1h}
    - {id: deny-burst,   metric: decisions_deny,        op: gt, threshold: 50, window: 15m}
  export:
    otlp: {enabled: true, endpoint: https://otel.internal.example:4318, protocol: http_protobuf, interval: 30s}
```

告警规则配置在 `alarms[]`（默认 `[]`）中，包含 `id`、`metric`、比较运算符 `op`（`gt`、`gte`、`lt`、`lte`）、`threshold`、统计窗口 `window`（默认 `5m`）以及可选的 `domain` 和 `blueprint`。如需导出至 OpenTelemetry，可启用默认关闭的 `export.otlp`，并填写 `endpoint`、`protocol`（`http_protobuf` 或 `grpc`）、`interval` 与 `headers`。

### 运行行为

指标名称与单位随 Plugness 版本固定，填写目录外的指标名会报校验错误（PLG-4007）。告警采用固定阈值规则，评估周期为 60 秒，因此 `window` 短于 60 秒会报警告（PLG-6029）。告警设置与导出按 `plugness serve` 启动时激活的配置运行，修改配置后请重新启动 `serve`。Watch 故障（如导出失败）不会干扰安全判定，导出失败的样本会暂存于缓冲区。每个项目只能定义一个 Watch 资源（PLG-6022）。

```sh
plugness watch --name plugness.queue.length --window 15m
```

**运行时变更：** 告警阈值为自由变更，P3（下一次评估）生效；指标清单不可变。

## 6.8 Backend

**Backend 是 Plugness 对接外部基础设施的可插拔适配器。** 默认实现全部基于本地文件或 SQLite，团队规模扩大后可按需替换。

```yaml
# plugness.yaml（节选）
spec:
  include: [.plugness/extensions/postgres-ledger.yaml, .plugness/extensions/postgres-queue.yaml]
  backends:
    ledger: {extension: postgres-ledger, options: {dsn_secret: secret://ledger_pg}}
    queue:  {extension: postgres-queue,  options: {dsn_secret: secret://ledger_pg}}
```

| Backend | 默认实现 | 所属功能 |
|---|---|---|
| `ledger` | SQLite | Task Ledger、Handle 映射 |
| `queue` | SQLite | Agent Hub |
| `trail` | 本地文件 | Action Trail（可替换为 WORM 防篡改存储等） |
| `live` | 文件 | Live Config |
| `artifact` | 本地目录 | Artifact Store |
| `cache` | 本地 | Result Cache |
| `index` | 本地关键词 | Knowledge Index（`vector`·`hybrid` 检索必需） |
| `secret` | 环境变量·文件 | Credential Broker |
| `scanner` | 无 | Output Shield 外部扫描器 |
| `classifier` | 无 | Input Shield 分类器 |
| `metrics` | 本地 | Agent Watch |
| `notifier` | `serve` 的标准输出 | 审批请求与告警通知 |

适配器以 `type: backend` 的 Extension 实现，并通过 `include` 引入（见 [4.6](04-connect-outside.md#46-extension)）。正式接入前应先运行契约测试：

```sh
plugness backend test postgres-ledger
plugness backend test vault-secrets
```

命令中的名称为 Extension 名称。该测试在隔离的临时存储中检验适配器契约，并记住其代码哈希。未通过测试的适配器，或通过后代码发生变化的适配器不会被使用，会话会在启动前结束并给出原因。

适配器以 `mode: resident`、`protocol: 1` 声明，一个程序可以承担多个接口。可运行的示例位于仓库的 `examples/file-backend`，它是一个用文件实现全部接口的程序。即使接入 `ledger`、`queue`、`trail`、`live` 适配器，仍会继续使用本地 SQLite；本地记录按顺序复制到适配器，如果适配器拒绝，任务不会继续推进。

**运行时变更：** 不可变。
