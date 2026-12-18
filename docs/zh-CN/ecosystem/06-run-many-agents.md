# 6. 运维多个 Agent

> 语言: [English](../../en/ecosystem/06-run-many-agents.md) | [한국어](../../user/ecosystem/06-run-many-agents.md) | **简体中文**

本章介绍持续接收请求的常驻服务，以及多个团队的 Agent 相互协作的环境。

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

在常驻服务环境中，Intent Router 根据请求内容选择 Blueprint，Work Dispatcher 与 Agent Scaler 负责任务分配与扩缩容；Agent 间协作由 Agent Link 与 Agent Hub 承担，费用、监控与底层基础设施扩展则由 Budget Guard、Agent Watch 与 Backend 支撑。

## 6.0 启动常驻服务

```sh
plugness serve
plugness serve --host claude     # 所有会话固定使用同一宿主
```

`serve` 校验配置后持续分配待办任务并启动宿主会话。省略 `--host` 时，每个任务根据其 Blueprint 所用 Class 的模型厂商自动选择宿主。

同时，`serve` 会将卡死会话与中断任务重新放回队列、投递 Hub 消息、处理审批超时并计算指标告警。计算机休眠导致 lease 过期的会话也会自动回队重启。

任务从另一个终端或程序提交：

```sh
plugness task submit --text "运费被收取三次的 bug" --done "添加回归测试" --base-commit HEAD
plugness task delegate --blueprint bugfixer --task-type bugfix --goal "修复运费重复收取" --done "添加回归测试" --base-commit HEAD
```

`task submit` 由 Intent Router 选择 Blueprint，`task delegate` 直接指定；两条命令提交后立即返回，可用 `plugness ledger ls` 与 `plugness task collect` 查看结果。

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

**Intent Router 根据请求内容决定由哪个 Blueprint 承接。** 仅用于 `plugness task submit`；`task delegate` 直接指定 Blueprint，不经过 Router。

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

路由按三级优先级依次匹配，命中即停止：

1. **`intent.task_types`**：匹配请求中的 `task_type` 字段。
2. **`intent.keywords[]`**：匹配 `any` 列表中的任一关键词。
3. **`intent.classify`**：调用模型分类（默认 `enabled: false`）。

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

模型分类输出严格限定在 `choices` 与 `none` 之间，越界值、格式错误或失败均不采纳。

三级均未命中时遵循 `on_no_match`：默认 `human_review` 将请求送入人工审批队列（此时尚未创建 Ledger 任务），`reject` 则直接拒绝。

```sh
plugness approve --list                                 # 查看待复核请求
plugness approve apr-12 --blueprint bugfixer            # 指定 Blueprint 并创建任务
plugness deny apr-12                                    # 丢弃请求
```

路由结果与命中依据（级别、规则）均会写入记录。

**运行时变更：** 路由规则为自由变更，P3（下一请求）生效，不影响进行中的会话。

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

分配行为由 `spec.dispatch` 下四个字段控制：

- `max_concurrent`（默认 `4`）：最大并发任务数（自由变更，P3 下一次 claim 生效）。
- `lease`（默认 `10m`）与 `heartbeat`（默认 `1m`）：单次租约时长与心跳周期（均不可变），`lease` 必须不小于 `heartbeat` 的 3 倍（`PLG-6019`）。
- `policies[]`（默认 `[]`）：通过 `blueprint` 与 `min_queue` 设定分配条件（不可变）。

### 运行行为

认领（claim）为原子更新，租约时长在认领时锁定；过期后任务回队 `queued` 且该尝试记为 `lost`。触及预算或并发上限时不予认领（`PLG-9061`），每个项目只能定义一个 `Operations` 资源（`PLG-6022`）。

## 6.3 Agent Scaler

**Agent Scaler 根据队列长度调节运行中的 Agent 数量，并替换无响应的卡死会话。**

在 `Operations` 的 `spec.scale` 中配置扩缩容与重试参数：

- 数量与周期
  - `k`（默认 `1`）：单个 Agent 对应的待办任务数。
  - `max`（默认 `4`）：最大 Agent 数量。
  - `interval`（默认 `30s`）：队列评估周期。
  - `idle_timeout`（默认 `10m`）：无事件判定卡死的超时阈值。
- 重试策略（`retries`）
  - `max`（默认 `3`）：最大重试次数。
  - `backoff_base`（默认 `5s`）、`backoff_cap`（默认 `5m`）、`jitter_permille`（默认 `100`）：退避节奏控制。

### 运行行为

目标数量按 `min(max, ceil(队列长度 / k))` 确定性计算。超过 `idle_timeout` 无事件则中止会话并回队，但等待子任务、人工审批及 Connector 调用超时内的时间不计入空闲时间。

无进展中止的任务在重试上限内同样回队。配置了 `handle` 的 Blueprint 只有一个槽位，同一 Handle 的后续任务会等待前序任务验收（可用 `fixer`、`fixer-01`、`fixer-02` 等不同 Handle 并行）。达重试上限转为 `failed`，预算耗尽时暂停新认领。

**运行时变更：** 所有参数均为自由变更，P3（下一评估周期）生效。

## 6.4 Agent Link

**Agent Link 允许 Agent A 像调用工具一样直接调用 Agent B**，适合查汇率等轻量同步问答。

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

配置包含两个字段：`links.allow[].to`（默认 `[]`）列出允许调用的 Blueprint 或 Handle，`links.max_depth`（默认 `2`）限制最大调用深度。

### 运行行为

配置了 `links.allow` 的 Agent 获得 `plugness_link` 工具。被调 Agent 独立运行会话并在通过 Check 后直接返回工具结果（最长等待 5 分钟，无单独验收），输入输出均做 Schema 校验。

Link 具有方向性（允许 A → B 不允许 B → A），配置环路报 `PLG-6006`，运行时调用链重复出现同一 Handle 亦拒绝。`max_depth` 不可超过 `Project.limits.link_depth`，且在两种宿主上均支持 P1 控制。

短查询（汇率、规则核对）用 Agent Link，独立交付物且需 Ledger 追踪与验收的工作用委派（Dispatch Table）。

**运行时变更：** 允许列表与最大深度仅限收紧，P1 生效。

## 6.5 Agent Hub

**Agent Hub 按策略与审计要求在 Agent 间、Domain 间中转消息**，严格按路由表转发且不经模型推理。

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
      - {id: operator-asks-settlement, from: operator@payments, to: settlement@payments,
         types: [question]}
```

Hub 配置分为路由表与容量限制：

- `hub.routes[]`（默认 `[]`）：定义 `id`、源与目标 Handle（`from`、`to`）、允许消息类型 `types`（`assign`、`amend`、`question`、`progress` 等）以及 `cross_domain`（默认 `false`）。
- `hub.max_payload_bytes`（默认 64 KiB）与 `hub.queue_limit`（默认 `1000`）：限制消息体积与队列积压。

### 运行行为

消息字段固定为 `from`、`to`、`task_id`、`type`、`payload`、`chain`。路由外路径与禁用类型以 `no_route` 拒绝，未授权的跨 Domain 发送以 `domain_mismatch` 拒绝；被拒绝或 Schema 校验失败的消息进入死信队列，队列满时以 `PLG-9031` 拒收。

向空闲 Handle 发送 `question` 会启动新会话，其 `submit` 回复返回提问方（等待方不消耗 turn，超时记为 `failed(input_timeout)`）。投递消息经过 Input Shield（`applies_to: agent_message`），默认 SQLite 队列可通过 `Project.backends.queue` 替换。

```sh
plugness --domain payments hub send --to settlement@payments --type question --payload '{"merchant":"M-2231","question":"结算挂起原因"}'
```

人工消息来源为 `operator@<domain>`，需在路由表中配置对应路径（如上例的 `operator-asks-settlement`）。修改路由表后请重启 `plugness serve` 或执行 `plugness apply`，在此之前仍按先前生效的路由表判定；Agent 通过 `plugness_hub_send` 发送。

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

Budget 配置包含三部分：

- **费用上限（`limits`）**：`session_usd`、`task_usd`、`day_usd`（UTC 单日）与 `domain_usd`（累计上限，无月度重置），金额均以字符串书写。
- **单价表（`pricing`）**：记入 Run Fingerprint 的 `version` 及各模型单价 `models.<模型>`（`input_per_mtok`、`output_per_mtok`、`cache_read_per_mtok`、`cache_write_per_mtok`、`max_output_tokens`）。
- **耗尽处置**：`on_exhausted`（默认 `waiting` 或 `failed`）与最长等待时长 `waiting_timeout`（默认 `1h`）。

### 运行行为

每轮结束按“用量 × 单价表”累加费用（记录失败报 `PLG-9051` 中止）。超限不会强断当前 turn，但**不再启动下一 turn** 并暂停新认领；`on_exhausted: waiting` 下任务进入 `waiting(budget_exhausted)` 待审批加额后继续。

Class 模型未在单价表报 `PLG-6016`，子任务预算超出委派者余量报 `PLG-9052`，且所有 Budget 均受 `Project.limits.budget` 约束。

**运行时变更：** 下调上限为仅限收紧（P2），上调上限为需审批（P2）。

```sh
plugness live set "Budget/devassist-budget:spec.limits.day_usd" '"300"' --scope domain --id devassist
plugness approve apr-77     # 批准后立即生效并恢复等待中的任务
```

## 6.7 Agent Watch

**Agent Watch 以数值指标汇总运行状态，并在异常时触发告警。**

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

- **告警规则（`alarms[]`，默认 `[]`）**：定义 `id`、`metric`、`op`（`gt`/`gte`/`lt`/`lte`）、`threshold`、`window`（默认 `5m`）及可选 `domain`/`blueprint`。
- **外部导出（`export.otlp`，默认关闭）**：启用后配置 `endpoint`、`protocol`（`http_protobuf`/`grpc`）、`interval` 与 `headers`。

### 运行行为

指标名与单位随版本固定（未知指标报 `PLG-4007`）；告警每 60 秒评估一次，`window` 短于 60 秒报 `PLG-6029` 警告。

告警与导出使用 `plugness serve` 启动时的配置（修改后请重启 `serve`）。Watch 导出失败会缓冲样本而不影响安全判定，每个项目仅允许一个 `Watch` 资源（`PLG-6022`）。

```sh
plugness watch --name plugness.queue.length --window 15m
```

**运行时变更：** 告警阈值为自由变更，P3（下一次评估）生效；指标清单不可变。

## 6.8 Backend

**Backend 是 Plugness 对接外部基础设施的可插拔适配器。** 默认全部使用本地文件或 SQLite，随团队规模扩展可按需替换。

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
| `trail` | 本地文件 | Action Trail（可换为 WORM 存储等） |
| `live` | 文件 | Live Config |
| `artifact` | 本地目录 | Artifact Store |
| `cache` | 本地 | Result Cache |
| `index` | 本地关键词 | Knowledge Index（`vector`·`hybrid` 必需） |
| `secret` | 环境变量·文件 | Credential Broker |
| `scanner` | 无 | Output Shield 外部扫描器 |
| `classifier` | 无 | Input Shield 分类器 |
| `metrics` | 本地 | Agent Watch |
| `notifier` | `serve` 的标准输出 | 审批请求与告警通知 |

适配器以 `type: backend` 的 Extension 实现并通过 `include` 引入，接入前须先通过契约测试：

```sh
plugness backend test postgres-ledger --interface LedgerStore
plugness backend test vault-secrets --interface SecretStore
```

`--interface` 指定要测试的契约；适配器尚未写入 `backends` 时必须提供。可用名称为 `LedgerStore`、`QueueStore`、`TrailStore`、`LiveStore`、`ArtifactStore`、`CacheStore`、`IndexStore`、`SecretStore`、`MetricsSink` 与 `Notifier`。

测试在隔离临时存储中校验契约并锁定代码哈希；未通过或代码变更的适配器无法启动。

适配器以 `mode: resident`、`protocol: 1` 声明（单程序可实现多个接口，参考仓库 `examples/file-backend`）。接入 `ledger`、`queue`、`trail`、`live` 适配器时仍保留本地 SQLite，按序复制到适配器，适配器拒绝则任务不继续。

**运行时变更：** 不可变。

---

**上一章：** [第 5 章 委派与收集](05-delegate-and-collect.md) | **下一章：** [第 7 章 运行时干预](07-intervene-live.md) 介绍 Live Config、变更等级、生效时机、Agent Control 与 Human Attach。
