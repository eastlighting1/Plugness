# CS-D 每日处理数百件请求的常驻开发支持服务

> 语言: [English](../../en/case-studies/cs-d-resident-service.md) | [한국어](../../user/case-studies/cs-d-resident-service.md) | **简体中文**

> **核心问题：** 如何运维一个无人值守的常驻 Agent 服务？
> **主角：** Intent Router · Work Dispatcher · Agent Scaler · Task Ledger · Agent Handle · Budget Guard · Agent Watch · Backend 替换与库入口
> **配角：** Agent Hub（→ [CS-F](cs-f-shared-platform-audit.md)） · Output Check（→ [CS-A](cs-a-first-agent-team.md)） · Human Attach（→ [CS-B](cs-b-customer-data.md)）
> **验证状态：** `模拟模型运行`。我们用本文的配置在 Codex 和 Claude Code 上运行了完整流程。模型响应和公司系统由测试服务器代替。未重现数百件请求的负载。

## 1. 人物与场景

**李俊浩**是一家拥有 300 名开发者的 B2B SaaS 公司的开发者平台团队 SRE。平台团队决定在内部 Issue 追踪系统中接入名为“DevAssist”的 Agent 服务：只要给 Issue 打上标签，Agent 就会接手处理。

- `bug` 标签：复现问题并创建修复 PR 草稿。
- `question` 标签：检索内部文档并回复解答。
- `deps` 标签：升级依赖版本并运行测试。

工作日每天有 300~500 件请求，高峰集中在周一上午和发版前夕。俊浩的上级、平台团队负责人**裴秀珍**提了两个条件：“这项服务的累计预算先定在 6,000 美元；另外，出了问题系统必须比人先发现。”如果需要按月重置预算，需另行进行周期管理，下文中的 `domain_usd` 不会按月清零。

## 2. 如果没有 Plugness

俊浩手头已经有一套熟悉的基础设施：Webhook、任务队列、Worker 和监控系统。但把它们直接拼起来跑 Agent 服务后，六起运维事故接二连三地出现了。

首先是路由与任务归属失控。在 Issue 追踪系统的 Webhook 里按标签写 `if` 分支，遇到没有标签或同时打了 `bug, question` 两个标签的 Issue 时，请求无处可去、直接石沉大海（**事故 1**）。引入 Celery、SQS 等任务队列后问题依然存在：队列只保证“消息投递”，不理解“任务状态”，可见性超时短于 Agent 的长耗时任务，导致同一个 Issue 被两个 Worker 同时处理（**事故 2**）。固定数量 Worker 加 cron 健康检查也拦不住卡死，因为卡在模型调用上的 Worker 进程依然存活、顺利通过健康检查，结果 30 个 Issue 被卡住整整半天（**事故 3**）。

费用管控与可观测性同样留有盲区。云账单控制台隔天才汇总费用，一个陷入死循环的任务一夜之间就烧掉了 200 美元（**事故 4**）。用单个机器人账号发表评论来对接外部系统时，Worker 一旦重启就会更换会话，评审者评论 `@devassist 再帮我看一下` 时根本无法关联回之前的任务（**事故 5**）。就算采集日志搭了看板，成功率下滑也是两天后才被发现，而且缺少“允许/拒绝判定数”这类 Agent 专属指标（**事故 6**）。

这些熟悉的工具在各自领域都运转良好，问题在于它们都不理解**Agent 任务的状态**。队列只认消息，监控只认进程，账单只认金额；没有任何地方知道“这个 Issue 现在归谁管、做到哪一步了、花了多少钱、是否已经结束”。

## 3. 最佳实践

下面的架构图展示了常驻进程 `plugness serve` 如何将 Intent Router、Task Ledger、Work Dispatcher、Agent Scaler、Budget Guard 与 Agent Watch 协同在一起。

```mermaid
flowchart TD
    Webhook["Issue Webhook (Plugness.open)"] --> Router["Intent Router (task_type -> 关键词 -> 模型分类)"]
    Router -- "未匹配" --> Human["人工审核队列 (human_review)"]
    Router -- "命中 Blueprint" --> Ledger["Task Ledger + Queue (Postgres Backend)"]
    Ledger --> Dispatcher["Work Dispatcher (原子 claim + 20 分钟 lease)"]
    Scaler["Agent Scaler (上限 12, 空闲 10 分钟)"] --> Dispatcher
    Budget["Budget Guard (单任务 4 USD, 日 250 USD, 域 6000 USD)"] -. "耗尽时暂停分派" .-> Dispatcher
    Dispatcher --> Workers["Worker 池 (bugfixer / doc-answerer / dep-bumper)"]
    Workers --> Watch["Agent Watch (OTLP 导出与告警)"]
```

### 3.1 配置文件

```yaml
# .plugness/routes/devassist.yaml
apiVersion: plugness/v1alpha1
kind: Routes
metadata: {name: devassist-routes}
spec:
  intent:
    task_types: {bugfix: bugfixer, doc-answer: doc-answerer, dep-bump: dep-bumper}
    keywords:
      - {id: kw-bug,  any: [缺陷, 错误, 复现, exception, stack trace], blueprint: bugfixer}
      - {id: kw-deps, any: [依赖, 升级, CVE, bump], blueprint: dep-bumper}
    classify:
      enabled: true
      class: router
      choices: [bugfixer, doc-answerer, dep-bumper]
    on_no_match: human_review
```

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

```yaml
# plugness.yaml（节选）
spec:
  include: [.plugness/extensions/postgres-ledger.yaml, .plugness/extensions/postgres-queue.yaml]
  domains:
    - id: devassist
  backends:
    ledger: {extension: postgres-ledger, options: {dsn_secret: secret://ledger_pg}}
    queue:  {extension: postgres-queue,  options: {dsn_secret: secret://ledger_pg}}
  retention: {ledger: 180d, trail: 400d, payload: redacted}
```

```yaml
# .plugness/blueprints/bugfixer.yaml（节选）— doc-answerer、dep-bumper 格式相同
spec:
  handle: bugfixer@devassist
  class: worker
  budget: devassist-budget
  check: bugfix-check
```

```ts
// services/devassist/webhook.ts — 以库的形式接入公司现有的 Webhook 服务器
import { Plugness } from "plugness";

const plugness = await Plugness.open("/srv/devassist", {
  domain: "devassist",
  endpoint: process.env.PLUGNESS_ENDPOINT, tokenPath: process.env.PLUGNESS_TOKEN, // 连接到运行中的 serve
}); // Webhook 服务器关闭时调用 plugness.close()。

export async function onIssueLabeled(issue: Issue) {
  // 负责角色由 Plugness 选择。若有 bug 标签，则一并发送任务类型。
  return await plugness.tasks.submit({
    text: issue.title + "\n" + issue.body,
    ...(issue.labels.includes("bug") ? {task_type: "bugfix"} : {}),
    inputs: [issue.url], base_commit: issue.headSha, done_criteria: ["Check passes"],
  });
}
```

该操作会为 Intent Router 选定的负责角色创建一个 `queued` 任务，然后立即返回。实际执行由常驻进程完成。

```sh
plugness --root /srv/devassist serve
```

### 3.2 运行与结果

**周一 09:00~09:40，请求集中涌入。** 以下按时间顺序整理了当时发生的事情（任务 ID 为便于阅读已作简化）。

**并发前提：** `bugfixer@devassist` 仅代表一个席位。要组建 12 席位池，需要像 `bugfixer-01@devassist`、`bugfixer-02@devassist` 这样为每个席位分别声明 Blueprint 和 Handle。只要其余内容相同，分派器就会挑选空闲席位。仅靠上面展示的单个 Blueprint 无法启动 12 个并发会话。下方日志中的 `w-07` 等名称即指代这些彼此独立的席位。

```text
09:00:12 router   iss-4410  task_type=bugfix               → bugfixer   (rule: task_type)
09:00:13 router   iss-4411  no label, "CVE-2026-1182 处理"  → dep-bumper (rule: kw-deps)
09:00:15 router   iss-4412  no label, "入职文档在哪里？"      → doc-answerer (rule: classify)
09:00:16 router   iss-4413  no label, "整理本季度 OKR"       → human_review (classify: out of choices)
09:00:30 scaler   queue 37 → target min(12, ceil(37/4)) = 10 workers (was 3)
09:00:31 dispatch iss-4410 queued → claimed by w-07 (lease 20m)
09:00:31 dispatch iss-4410 claim by w-09 rejected (already claimed)
09:14:02 scaler   w-04 no events for 10m on iss-4398 → stop, requeue (retry 1/2, backoff 1m)
09:22:40 core     iss-4401 checking → failed (bugfix-check: regression exit 1 after 1 retry)
09:23:05 core     iss-4405 running → waiting (input: reproduction steps missing)
09:40:00 watch    alarm deny-burst: decisions_deny 63 > 50 in 15m (blueprint dep-bumper)
```

俊浩看到 `deny-burst` 告警后迅速定位了原因：`dep-bumper` 一直在反复尝试访问未经允许的包仓库。由于策略已将其拦截，并未造成任何损失，俊浩只需修正该 Blueprint 的提示说明即可。

**查看任务状态：**

```sh
plugness --root /srv/devassist ledger ls
```

```text
TASK      TYPE        HANDLE                  STATE      ATTEMPT  COST
iss-4398  bugfix      bugfixer-04@devassist      running    2        $1.12
iss-4401  bugfix      bugfixer-01@devassist      failed     2        $2.40
iss-4405  bugfix      bugfixer-05@devassist      waiting    1        $0.31
iss-4410  bugfix      bugfixer-07@devassist      running    1        $0.18
…
```

未被分类的 `iss-4413` 尚处于写入 Ledger 之前的阶段，正在审批队列中等待指定负责人（可通过 `plugness approve --list` 查看）。只有等俊浩选定负责的 Blueprint 或将其驳回后，才会正式创建或结束任务。

**周四下午 4 点，日预算耗尽：**

```text
16:05:41 budget   day_usd 250.00 reached → new claims paused, 9 tasks waiting (timeout 12h)
16:05:41 scaler   target 0 new workers (budget exhausted)
```

运行中的任务不会开启下一轮 turn，随即停止。日累计额度在 UTC 00:00（韩国时间 09:00）进入新周期；之后只有在 task、session、Domain 累计上限同样允许的情况下，才会恢复新的 claim。已经处于 `waiting` 状态的任务仍受等待时限与恢复条件约束，并不会因为跨天就自动完成或必然恢复。

## 4. 深度拆解

### 片段 1：把请求送到负责人手中——规则优先，模型兜底

```yaml
intent:
  task_types: {bugfix: bugfixer, ...}
  keywords:   [...]
  classify:   {enabled: true, choices: [bugfixer, doc-answerer, dep-bumper]}
  on_no_match: human_review
```

- **做了什么。** Intent Router 分三步选定负责的 Blueprint：第一优先级匹配请求的 `task_type` 字段，第二优先级匹配关键词表，第三优先级才调用模型分类。模型分类的输出被限定在枚举选项（`choices`）内；若超出范围，则送入人工审核队列。选择结果与依据都会被记录。
- **为什么需要。** **事故 1** 是因为分支规则覆盖不到的请求被直接丢弃。在这里，无法匹配的请求也有明确去处（`human_review`）。把确定性规则放在前面，绝大多数请求无需调用模型即可完成分类，模型只用于真正模糊的边界情况。
- **变更特性。** 路由规则属于会话之外的层级，可以自由修改，并从下一条请求起生效。

### 片段 2：一件任务只归一名工作者——claim 与 lease

```yaml
dispatch: {max_concurrent: 12, lease: 20m, heartbeat: 30s}
```

- **做了什么。** Work Dispatcher 不关心请求内容，只负责将已批准的任务原子性地分配（claim）给空闲的 Agent Instance。分配附带租约（lease），租约到期后任务退回 `queued`。已分配任务的 lease 时长固定为分配时的配置值。
- **为什么需要。** **事故 2** 是因为通用队列的可见性超时不了解 Agent 任务的耗时。claim 是建立在 Task Ledger 上的原子更新，第二次 claim 会直接被拒绝（见 3.2 节的 `claim by w-09 rejected`）。

### 片段 3：替换停滞的工作者，超出重试上限则以失败收尾

```yaml
scale:
  k: 4
  max: 12
  idle_timeout: 10m
  retries: {max: 2, backoff_base: 1m, backoff_cap: 10m}
```

- **做了什么。** Agent Scaler 按 `min(max, ceil(队列长度 / k))` 计算目标工作者数量。如果自最后一次事件起 10 分钟内没有任何新事件，就会终止该会话并将任务重新入队；达到重试上限后则将状态置为 `failed`。
- **为什么需要。** **事故 3** 是把“进程活着”误当成了“还在干活”。Scaler 以 Agent 事件（工具调用、turn 完成）为依据判断是否停滞。由于扩缩容公式固定，随时都能解释清楚“为什么当前是 10 个”。

### 片段 4：任务状态的唯一事实来源

```text
queued → claimed → running → checking → done | failed
         + waiting · reconcile · cancelling · cancelled
```

- **做了什么。** 所有任务的状态统一存放在 Task Ledger 中。状态流转以事务执行，流转规则固化在 Plugness 内核中，Agent 无法直接篡改状态。
- **为什么需要。** 不同的失败原因会导向不同的状态，这正是 Ecosystem 设计中的“按失败原因分类应对”：
  - 输入不足 → `waiting`。缺少复现步骤的 `iss-4405` 即使重试也无济于事，应等待提交者补充信息。
  - 工具或环境故障 → 重新入队并退避。停滞的 `iss-4398` 交由其他工作者接手。
  - 结果未达标 → `failed`。未通过测试的 `iss-4401` 连同校验报告一起结束。
  - 外部写入结果不明 → `reconcile`。详见 [CS-B](cs-b-customer-data.md)。

### 片段 5：会话更替，名称不变

```yaml
handle: bugfixer@devassist
```

- **做了什么。** Agent Handle 是供其他 Agent、人员或外部系统定位该 Agent 的固定名称，始终指向当前活跃会话。映射关系存储在 Ledger 中，并通过 compare-and-set 原子更新。
- **为什么需要。** **事故 5** 是因为外部系统必须直接记住会话 ID。引入 Handle 后，即便底层工作者发生替换，也只需更新 Handle 映射，Issue 追踪系统依然向同一个名称发送消息。多个 Handle 之间的消息中转详见 [CS-F](cs-f-shared-platform-audit.md) 的 Agent Hub。

### 片段 6：预算上限是强制执行的

```yaml
limits: {task_usd: "4", day_usd: "250", domain_usd: "6000"}
pricing: {version: "2026-12", ...}
on_exhausted: waiting
```

- **做了什么。** Budget Guard 在每轮 turn 结束时按“用量 × 单价表”核算累计费用。一旦达到上限，当前会话不再启动下一轮 turn，Scaler 也会暂停新的 claim。上限可按任务、会话、日和 Domain 四个维度设置，单价表版本会记录在 Run Fingerprint 中。
- **为什么需要。** **事故 4** 是因为费用仅在事后统计。需注意，`task_usd: "4"` 是阻止开启下一轮 turn 的阈值，而非预先冻结进行中 turn 费用的绝对最高账单额，因此最后一轮 turn 结束后可能会略微超出。`day_usd` 按 UTC 日累计，`domain_usd` 是整个 Domain 的总累计上限；处于 `waiting` 的任务则按已批准预算、恢复条件和等待时限处理。
- **变更特性。** 下调上限可立即生效；上调上限则需要审批，具体场景详见 [CS-E](cs-e-live-intervention.md)。

### 片段 7：系统比人更早察觉异常

```yaml
alarms:
  - {id: success-drop, metric: task_success_permille, op: lt, threshold: 850, window: 1h}
  - {id: deny-burst,   metric: decisions_deny,        op: gt, threshold: 50,  window: 15m}
```

- **做了什么。** Agent Watch 采集指标并通过 OpenTelemetry 导出，同时依据固定阈值规则触发告警。指标涵盖 Agent 特有维度：判定延迟、允许/请求审批/拒绝判定数、Token 用量、费用及任务成功率。
- **为什么需要。** **事故 6** 是因为只有通用基础设施指标。拒绝判定数突然飙升，说明策略本身成功挡住了越界行为，但 Agent 的指令或运行环境出了问题；3.2 节中俊浩正是借此发现了 `dep-bumper` 的异常。指标名称与单位随 Plugness 版本固定，不会轻易破坏监控看板。

### 片段 8：无缝运行在公司现有基础设施之上

```yaml
backends:
  ledger: {extension: postgres-ledger, ...}
  queue:  {extension: postgres-queue, ...}
```
```ts
const plugness = await Plugness.open("/srv/devassist", {
  domain: "devassist", endpoint: process.env.PLUGNESS_ENDPOINT, tokenPath: process.env.PLUGNESS_TOKEN,
});
```

- **做了什么。** 将 Ledger 和队列的默认实现（SQLite）替换为公司自有的 Postgres 适配器。适配器以 `type: backend` 的 Extension 资源声明，并通过 `include` 引入。现有的 Webhook 服务器则通过库入口（而非 CLI）集成 Plugness。
- **为什么需要。** Plugness 并不绑定项目基础设施，外部存储全部隐藏在 Backend 接口之后，由项目方按需替换适配器。适配器是否符合接口契约，可通过 `plugness backend test postgres-ledger` 检验。库与 CLI 共用同一内核，因此判定结果完全一致：俊浩在运维排查时用 CLI（`ledger ls`），在服务集成时用库。

## 5. 本案例的边界

- Issue 修得好不好，取决于各个 Blueprint 与校验命令的质量；Plugness 负责让任务公平分派、不卡死、且在预算内完成。
- 容器编排与服务器部署由俊浩的现有基础设施负责，`plugness serve` 只是运行在其上的进程。
- 收到告警后的处置仍归人工负责；Plugness 提供的是精准告警及排查依据（哪个 Blueprint、哪类判定）。
