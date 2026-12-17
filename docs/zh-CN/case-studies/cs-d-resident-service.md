# CS-D 每日处理数百件请求的常驻开发支持服务

> 语言: [English](../../en/case-studies/cs-d-resident-service.md) | [한국어](../../user/case-studies/cs-d-resident-service.md) | **简体中文**

**核心问题：** 如何运维一个无人值守的常驻 Agent 服务？

- **涉及功能：** Intent Router · Work Dispatcher · Agent Scaler · Task Ledger · Agent Handle · Budget Guard · Agent Watch · Backend 替换与库入口
- **关联案例：** Agent Hub（[CS-F](cs-f-shared-platform-audit.md)） · Output Check（[CS-A](cs-a-first-agent-team.md)） · Human Attach（[CS-B](cs-b-customer-data.md)）
- **验证状态：** 已用模拟模型在 Codex 和 Claude Code 上运行完整流程；模型响应和公司系统由测试服务器代替，未重现数百件请求负载。

## 1. 人物与场景

**李俊浩**是一家拥有 300 名开发者的 B2B SaaS 公司的开发者平台团队 SRE。平台团队决定在内部 Issue 追踪系统中接入名为“DevAssist”的 Agent 服务：只要给 Issue 打上标签，Agent 就会接手处理。

- `bug` 标签：复现问题并创建修复 PR 草稿。
- `question` 标签：检索内部文档并回复解答。
- `deps` 标签：升级依赖版本并运行测试。

工作日每天有 300~500 件请求，高峰集中在周一上午和发版前夕。俊浩的上级、平台团队负责人**裴秀珍**提了两个条件：“这项服务的累计预算先定在 6,000 美元；另外，出了问题系统必须比人先发现。”如果需要按月重置预算，需另行进行周期管理，下文中的 `domain_usd` 不会按月清零。

## 2. 没有 Plugness 时会发生的 6 起事故

俊浩最初直接拼接了手头熟悉的 Webhook、任务队列、Worker 与监控系统来运行 DevAssist，结果六起运维事故接连爆发。

### 事故 1：未匹配标签的 Issue 石沉大海

- **尝试**：Webhook 处理函数里按标签写了几个简单的 `if` 分支来分派任务。

  ```ts
  if (labels.includes("bug")) enqueue("bugfixer", issue);
  else if (labels.includes("deps")) enqueue("dep-bumper", issue);
  // 无标签或同时带 bug、question 标签的 Issue 被直接忽略
  ```

- **结果**：没打标签或标签组合不在预设分支里的 Issue 悄无声息地被丢弃，用户等了一整天没有任何回复。

### 事故 2：同一 Issue 被两个 Worker 并发处理

- **尝试**：团队使用通用消息队列派发任务，并为消息配置了 5 分钟的可见性超时。

  ```json
  {
    "queue": "devassist-jobs",
    "visibility_timeout_sec": 300
  }
  ```

- **结果**：通用队列只管投递消息而不了解 Agent 任务状态；某次修复超过 5 分钟还没跑完，队列把同一条 Issue 又派给了第二个 Worker，两个 PR 互相打架。

### 事故 3：卡死的 Worker 依然通过健康检查

- **尝试**：运维脚本每分钟检查 Worker 进程是否存活，以此判断服务健康。

  ```sh
  # healthcheck.sh
  pgrep -f "devassist-worker" >/dev/null || systemctl restart devassist-worker
  ```

- **结果**：卡在模型响应上的 Worker 进程依然存活，次次通过健康检查，导致 30 个 Issue 堵了整整半天。

### 事故 4：费用失控隔天才发现

- **尝试**：团队没有在运行路径上做实时计费，只能靠次日查看云账单控制台掌握开销。

  ```text
  2026-12-10 Daily Cost Report (generated next morning):
    model_api_usage: $248.30  (single issue #4209 looped 190 turns overnight)
  ```

- **结果**：一个陷入死循环的任务一夜烧掉 200 多美元，等到第二天看到账单时为时已晚。

### 事故 5：Worker 重启后上下文断裂

- **尝试**：每次部署或崩溃重启后，Worker 都会为新会话分配一个随机 ID。

  ```ts
  const sessionId = `worker-${crypto.randomUUID()}`;
  registerWebhookTarget(sessionId);
  ```

- **结果**：评审者在 PR 里评论 `@devassist` 追问修改意见时，消息找不到重启前的任务上下文，协作彻底中断。

### 事故 6：Agent 专属异常在日志里隐身

- **尝试**：通用监控只盯着 CPU、内存和 HTTP 5xx，没有采集 Agent 层的任务与策略指标。

  ```yaml
  # alerts.yaml
  - alert: WorkerHttpErrors
    expr: rate(http_5xx_total[5m]) > 0.05
  ```

- **结果**：直到两天后团队才发现任务成功率悄然跌破 80%，更没能及时察觉某角色短时间内策略拒绝次数暴增的异常信号。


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

### 3.1 配置多级意图路由、原子分派与弹性扩缩容（防止事故 1、事故 2、事故 3）

在常驻服务里，最先出问题的地方往往是入口分发。**事故 1** 中硬编码的 `if/else` 只要碰上没打标签或同时带多个标签的 Issue，就会悄无声息地把请求丢掉。Plugness 用 `Intent Router` 把路由拆成四层递进规则：先匹配确定性的 `task_types` 和关键词，未命中时再交给受 `choices` 枚举约束的轻量分类模型，连模型也归不了类的请求则统一落入 `human_review` 审核队列，绝不静默丢单。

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

把低成本的确定性规则放在最前面，既能省下大部分分类模型调用，又能保证带明确标签的请求走固定路径；而把分类模型的输出严格限制在 `choices` 枚举内，则避免了模型编造不存在的角色名。

入口分发之后，调度与保活环节必须同时堵住**事故 2**和**事故 3**。通用消息队列的固定可见性超时不理解长耗时 Agent 任务，很容易把同一个 Issue 重复派给两个 Worker；而只查进程是否存活的 `pgrep` 又发现不了卡在模型响应上的僵死 Worker。下面这份 `Operations` 配置把认领、租约、心跳与基于事件的扩缩容统一交给了内核：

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

这里有三个字段直接决定线上稳定性。第一，`dispatch` 通过 Task Ledger 上的原子 `claim` 分配任务，配合 20 分钟 `lease` 与每 30 秒一次的心跳续租，同一时刻只允许一个 Worker 持有该任务，多余认领会被直接拒绝（解决**事故 2**）。第二，`scale` 每 30 秒按队列长度与 `k: 4` 计算目标 Worker 数，上限锁在 12 个，并用 `keep-one-bugfixer` 保证队列里还有缺陷任务时至少保留一个修复席位。第三，`idle_timeout: 10m` 监测的是工具调用与 turn 完成等业务事件，而非进程 PID；一旦某个 Worker 连续 10 分钟没有新事件，Scaler 会主动中止它，并按 1 分钟起步、最高 10 分钟、带 20% 随机抖动的退避策略重新入队（解决**事故 3**）。

### 3.2 设定三层费用硬上限与 Agent 指标告警（防止事故 4、事故 6）

靠次日查看云账单控制开销（**事故 4**）本质上是事后追责，根本拦不住夜里陷入死循环的单个任务。Plugness 在执行路径上直接挂接 `Budget Guard`，每完成一轮 turn 就按版本化价目表实时累计费用：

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

三层上限各司其职：`task_usd: "4"` 防止单个死循环 Issue 烧光额度，`day_usd: "250"` 控制工作日高峰期的单日开销，`domain_usd: "6000"` 则直接落实裴秀珍提出的 6,000 美元累计预算红线。任意一层触顶时，`on_exhausted: waiting` 会立即停止新 turn 与新派发并将任务转入等待状态，配合 `waiting_timeout: 12h` 防止队列无限积压。

监控侧同样不能只盯 CPU、内存和 HTTP 5xx（**事故 6**）。Agent 出问题时基础设施指标往往一片绿灯，真正会先发出信号的其实是任务成功率、小时费用与策略拒绝次数：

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

这里用 `Agent Watch` 定义了三条针对 Agent 语义的告警：1 小时成功率跌破 85%、1 小时开销超过 40 美元，或 15 分钟内策略拒绝次数突破 50 次时立即触发，并每 30 秒通过 OTLP 推送到公司现有监控平台，确保系统比用户更早发现异常。

### 3.3 接入 Postgres Backend、稳定 Handle 与 Webhook 库入口（防止事故 5）

**事故 5** 中 Worker 重启后上下文断裂，是因为会话身份绑在了临时随机生成的 ID 上。要让常驻服务经得起部署与崩溃重启，必须把任务账本和队列沉淀到持久数据库，并给每个 Worker 固定不变的 `Agent Handle`。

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

通过 `backends` 替换默认的本地 SQLite 后，公司 Postgres 成为 Task Ledger 与队列的唯一事实来源，数据库连接串仍通过 `secret://ledger_pg` 隔离；`retention` 同时规定了账本保留 180 天、审计记录保留 400 天且负载脱敏保存。

接着在 Worker 的 Blueprint 中绑定固定的逻辑 Handle，例如 `bugfixer@devassist`：

```yaml
# .plugness/blueprints/bugfixer.yaml（节选）— doc-answerer、dep-bumper 格式相同
spec:
  handle: bugfixer@devassist
  class: worker
  budget: devassist-budget
  check: bugfix-check
```

当 Worker 重启后，内核通过 compare-and-set 把这个稳定的 Handle 绑定到新活跃会话，PR 评论区里 `@devassist` 的追问就能无缝接回原来的任务上下文。

接入公司现有 Issue 追踪系统时，也不必另写一套独立逻辑，直接在 Webhook 服务里通过 `Plugness.open` 连接运行中的常驻进程即可：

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

Webhook 收到事件后只负责调用 `tasks.submit`，Intent Router 选定角色并写入 `queued` 状态后立即返回，不会阻塞 Webhook 响应。真正的派发、扩缩容、预算控制与监控都由常驻进程统一承载：

```sh
plugness --root /srv/devassist serve
```

这样一来，Webhook 库入口与运维人员使用的 CLI 共用同一套路由、校验与状态机，不会出现双套逻辑口径不一致的问题。

### 3.4 运行与结果

下面按周一早高峰涌入、查看任务账本、周四日预算触顶三个典型场景，检验常驻服务在实际负载下的运转细节。

#### 第 1 步：周一早高峰的路由、扩缩容与告警

周一 09:00~09:40 请求集中涌入（以下任务 ID 为便于阅读已作简化）。

**并发前提**：`bugfixer@devassist` 仅代表一个席位。要组建 12 席位池，需要像 `bugfixer-01@devassist`、`bugfixer-02@devassist` 这样为每个席位分别声明 Blueprint 和 Handle。只要其余内容相同，分派器就会挑选空闲席位。仅靠上面展示的单个 Blueprint 无法启动 12 个并发会话。下方日志中的 `w-07` 等名称即指代这些彼此独立的席位。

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

这段日志里四项机制同时得到了印证：
- **四层路由全路径命中**：`iss-4410` 走 `task_type`，`iss-4411` 命中关键词，`iss-4412` 由模型分类，而超出业务范围的 `iss-4413` 落入 `human_review`，没有一条静默丢失。
- **原子认领与弹性扩容**：队列积压到 37 条时 Scaler 自动把 Worker 从 3 个拉到 10 个；`w-07` 拿到 `iss-4410` 的 20 分钟租约后，`w-09` 的并发认领被立刻拒绝。
- **卡死自动回收**：`w-04` 连续 10 分钟无事件即被中止并按 1 分钟退避重排。
- **语义告警提前预警**：`watch` 捕获到 `dep-bumper` 在 15 分钟内触发 63 次策略拒绝后立即发出 `deny-burst` 告警。俊浩顺着告警很快查明原因：`dep-bumper` 一直在尝试访问未授权的包仓库。由于策略已将其拦住，线上没有产生任何损失，俊浩只需修正该 Blueprint 的提示说明即可。

#### 第 2 步：查询 Task Ledger 与待审核队列

运维人员随时可以用 `ledger ls` 查看每个任务的归属席位、状态、尝试次数与累计费用：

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

从账本里可以看到被重排的 `iss-4398` 正在第 2 次尝试中运行，校验失败的 `iss-4401` 与等待补充复现步骤的 `iss-4405` 状态也一目了然。至于未被分类的 `iss-4413`，它尚未写入 Ledger，而是停在审批队列里等待指定负责人（可通过 `plugness approve --list` 查看）；只有等俊浩选定负责的 Blueprint 或将其驳回后，才会正式创建或结束任务。

#### 第 3 步：周四日预算耗尽与暂停派发

周四下午 4 点，服务触及 250 美元单日预算上限，日志立即记录了熔断动作：

```text
16:05:41 budget   day_usd 250.00 reached → new claims paused, 9 tasks waiting (timeout 12h)
16:05:41 scaler   target 0 new workers (budget exhausted)
```

此时运行中的任务不会开启下一轮 turn，Scaler 也将新增目标压到 0，把 9 个待处理任务转入 `waiting`（等待上限 12 小时）。日累计额度会在 UTC 00:00（韩国时间 09:00）进入新周期；之后只有在 task、session 与 Domain 累计上限同样允许的情况下，系统才会恢复新的认领。已经处于 `waiting` 状态的任务仍受等待时限与恢复条件约束，并不会因为跨天就自动完成或必然恢复。

## 4. 事故与防护方案一览

| 事故 | 防护配置 | 效果 |
| --- | --- | --- |
| 事故 1（未匹配标签 Issue 丢失） | `Intent Router`（规则 → 模型 → `human_review`） | 无法归类的请求转入人工审核队列，绝不静默丢单 |
| 事故 2（同一 Issue 重复派发） | `Work Dispatcher`（原子 `claim` + 20 分钟 `lease`） | 立即拒绝重复认领，租约过期后安全退回队列 |
| 事故 3（卡死 Worker 骗过检查） | `Agent Scaler`（事件驱动 + `idle_timeout: 10m`） | 依据工具/turn 事件判活，停滞 10 分钟自动中止重排 |
| 事故 4（费用失控隔天才发现） | `Budget Guard`（`task`/`day`/`domain` 三层上限） | 每轮 turn 实时计费，触达上限立即暂停新派发 |
| 事故 5（重启后会话上下文断裂） | Postgres Ledger + 稳定 `Agent Handle` | 跨重启通过 CAS 绑定活跃会话，外部路由不断链 |
| 事故 6（Agent 专属异常隐身） | `Agent Watch`（OTLP + `deny-burst` 等告警） | 实时监控成功率、费用峰值与拒绝飙升，秒级告警 |

---

**下一案例**：[CS-E 在为期三天的迁移任务中进行实时干预](cs-e-live-intervention.md)介绍 Steering、Live Config、审批升级 Class 以及任务取消与恢复。
