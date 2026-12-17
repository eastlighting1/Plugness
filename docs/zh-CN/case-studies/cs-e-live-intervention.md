# CS-E 在为期三天的迁移任务中进行实时干预

> 语言: [English](../../en/case-studies/cs-e-live-intervention.md) | [한국어](../../user/case-studies/cs-e-live-intervention.md) | **简体中文**

> **核心问题：** 能否在不停止运行中 Agent 的情况下，调整其方向与权限？
> **主角：** Agent Control · Live Config（分级、生效时机、收紧合并） · Working Context · Session Volume · 终止请求与迟到结果 · Main 重启与所有权 · 两种宿主一致的生效时机
> **配角：** Human Attach（→ [CS-B](cs-b-customer-data.md)） · Budget Guard（→ [CS-D](cs-d-resident-service.md)） · Agent Class（→ [CS-C](cs-c-web-research.md)） · Output Check 的无进展检测（→ [CS-A](cs-a-first-agent-team.md)） · Agent Handle（→ [CS-D](cs-d-resident-service.md)） · Action Trail（→ [CS-F](cs-f-shared-platform-audit.md)）
> **验证状态：** `模拟模型运行`。我们用本文的配置在 Codex 和 Claude Code 上运行了完整流程。模型响应和公司系统由测试服务器代替。三天的时间已压缩。

## 1. 人物与场景

**韩智敏**是一家在线支付服务商的支付平台技术负责人。她负责把订单服务的 40 个模块从自研 ORM 迁移到 SQLAlchemy 2.0：纯人工需要两周，交给 Agent 团队预计三天即可完成。

团队配置如下：由 Main Agent（Claude）编排模块顺序并委派任务，三四名实现 Agent（Codex）各自认领一个模块进行改造并运行测试。智敏不可能三天三夜一直盯着屏幕，但必须能在**需要时随时介入**。

本案例按时间顺序记录这三天里发生的事情。除智敏外还有两位同事出场：安全团队的**姜泰晤**通报预发数据库上正在进行的数据迁移，同组开发者**文成民**则险些误把权限放宽回去。

## 2. 如果没有 Plugness

上个季度，智敏曾直接用几个 Claude Code 和 Codex 会话做过类似的事情。任务本身能跑起来，但在为期三天的长周期执行中尝试人工干预时，七类事故接连冒了出来。

首先是方向调整与权限变更难以安全落地。在会话中发消息补充指令后，长会话一发生上下文压缩，两天前加上的“金额字段必须保持 Decimal”就被压缩掉了，随后三个模块被改成了 `float`（**事故 1**）。为响应安全团队的紧急通知而改配置并重启全部会话时，正在推进的五个模块丢掉了全部工作上下文（**事故 2**）。协作中另一名成员以“测试被拦住了”为由把权限又放了回去，事后无从查证谁在什么时候改过配置（**事故 3**）。遇到难题直接切换会话模型，不仅绕过了费用审批，事后也无法追踪哪个会话用过哪个模型（**事故 4**）。

中止、恢复与巡检环节同样漏洞百出。用 Ctrl+C 取消移出范围的模块时，中断前就已启动的测试跑完后仍把结果发给了 Main，Main 顺手就把已取消模块的改动集成进去了（**事故 5**）。用 `--resume` 恢复会话虽然找回了对话，却没有“哪些模块已完成、哪些待审查”的状态，重启后的新 Main 还和以为已经死掉的旧 Main 同时下发指令（**事故 6**）。再加上靠人偶尔巡检，一名实现者把同一个失败测试连夜重复跑了 40 遍也没人发现（**事故 7**）。

恢复会话、切换模型、中断执行这些零散能力，宿主工具本身就已经提供；真正缺失的是**变更的规则**：什么能改、何时能改、谁来审批，以及变更在什么时点生效。

## 3. 最佳实践

下面的时序图展示了在不停止运行中会话的前提下，`steer`、`live set`、`change-class` 以及 `pause`/`cancel` 如何分别在 `P1`~`P4` 生效时点落地。

```mermaid
sequenceDiagram
    participant Op as 运维人员 (韩智敏)
    participant Core as Plugness Core + Live Config
    participant Attach as Human Attach
    participant Agent as 运行中会话 (Codex / Claude)

    Op->>Core: control steer (rev 12)
    Core-->>Agent: P2 下一轮 turn: 注入指令 (压缩后自动重注)

    Op->>Core: live set 收紧策略 (rev 13: staging -> deny)
    Core-->>Agent: P1 下一次判定: 同一 turn 内立即 DENY

    Op->>Core: control change-class (worker -> worker-strong)
    Core->>Attach: 进入审批队列 (需审批等级)
    Attach-->>Core: 团队负责人批准
    Core-->>Agent: P2 下一轮 turn: 以 effort=high 恢复

    Op->>Core: control pause / task cancel
    Core-->>Agent: P2 暂停或 stop_grace 30 秒 (扣留迟到结果)
    Note over Core,Agent: P3 会话外下一周期 · P4 不可变项与放宽须待下一次会话
```

### 3.1 配置文件

```yaml
# plugness.yaml（节选）
spec:
  domains:
    - id: orders
  classes:
    lead:          {model: claude-opus-5-5, max_turns: 400}
    worker:        {model: gpt-6.2-sol, effort: medium, max_turns: 60}
    worker-strong: {model: gpt-6.2-sol, effort: high,   max_turns: 60}
  control:
    allow: [stop, pause, resume, steer, change-class]
    issuers: [operator, main_agent]
    stop_grace: 30s
  approvals: {timeout: 2h, notify: webhook, notify_target: https://chat.internal.example/hooks/orders-lead}
```

```yaml
# .plugness/blueprints/migrator-01.yaml
apiVersion: plugness/v1alpha1
kind: Blueprint
metadata: {name: migrator-01}
spec:
  purpose: 将单个模块迁移至 SQLAlchemy 2.0 并通过测试。
  instructions: |-
    Migrate only the module in your brief. Keep public interfaces unchanged.
    Run tests only through the devtools.run_tests tool.
  handle: migrator-01@orders
  class: worker
  domains: [orders]
  tools: [Read, apply_patch, devtools.run_tests, devtools.migrate_staging]
  fence: {fs: workcell, net: off, shell: off}
  policy: [migrator-policy]
  shield: [migrator-shield]
  check: module-check
  budget: migration-budget
```

上述配置对应一个实现者席位。如需四个席位并行，应分别声明 Blueprint `migrator-01`~`migrator-04` 与 Handle `migrator-01@orders`~`migrator-04@orders`，并在 Main 的委派表中列出全部四个目标。Policy、Check、Budget 可以共用，但活跃 Handle 不能共用；待某个席位的任务结束后，该 Handle 才可复用。

```yaml
# .plugness/connectors/devtools.yaml — 不开放 Shell，仅暴露必要命令
apiVersion: plugness/v1alpha1
kind: Connector
metadata: {name: devtools}
spec:
  type: command
  timeout: 15m
  tools:
    - name: run_tests
      description: 运行指定路径的测试。
      argv: [python, -m, pytest, "{path}", -q]
      input: {type: object, properties: {path: {type: string, pattern: '^tests/[a-z_/]+$'}},
              required: [path], additionalProperties: false}
      output: lines
      returns: [output]
      ok_exit: [0, 1]
    - name: migrate_staging
      description: 在预发数据库上执行 Alembic 迁移。
      argv: [alembic, -x, env=staging, upgrade, head]
      input: {type: object, properties: {}, additionalProperties: false}
      output: lines
      returns: [output]
      write: true
```

`devtools.run_tests` 和 `devtools.migrate_staging` 是 Blueprint 调用上述 Connector 工具时使用的名称。修改预发数据库的迁移操作从一开始就设为 `ask`，要求人工确认。

> **Command 工具的限制。** Command Connector 的工具没有 `idempotency` 和 `status` 字段，因此标记了 `write: true` 的 `migrate_staging` 会保留 `PLG-6014` 警告。该警告不会阻止生成快照，但意味着执行结果不明时缺少状态核对（reconcile）依据。因此如下方那样配置 `ask` 规则，由人工确认。本案例的配置在保留这一条警告的前提下通过校验。

```yaml
# .plugness/policies/migrator-policy.yaml
apiVersion: plugness/v1alpha1
kind: Policy
metadata: {name: migrator-policy}
spec:
  rules:
    - {id: read,         tool: Read,                     decide: allow}
    - {id: patch,        tool: apply_patch,              decide: allow}
    - {id: tests,        tool: devtools.run_tests,       decide: allow}
    - {id: staging-ask,  tool: devtools.migrate_staging, decide: ask, reason: 预发数据库变更需由负责人确认}
```

`module-check` 配置了 `no_progress: {same_call: 3, idle_turns: 2}`。

### 3.2 三天内发生的事情

以下日志为示例（会话 ID 已作简化）。

#### Day 1 14:10 — 调整方向：Steering

结算负责人发来提醒：金额字段若改为 `float` 会引入舍入误差。智敏向 Main 和正在运行的三名实现者追加了同一条指令：

```sh
plugness control steer s-lead "金额列（amount、fee、vat）必须保持 Numeric/Decimal，禁止改为 float。"
plugness control steer s-mig-07 "金额列（amount、fee、vat）必须保持 Numeric/Decimal，禁止改为 float。"
# s-mig-08、s-mig-09 执行相同命令
```

```text
[control] steer s-lead     recorded rev 12 → applies at next turn (P2)
[s-lead]  turn 88 input = user input + <plugness-directive rev="12">…</plugness-directive>
…
Day 2 09:42 [s-lead] context compacted (tokens 182k → 61k)
Day 2 09:42 [core]   reinjected fixed block: brief, ledger summary, directive rev 12
```

第二天上下文发生压缩后，这条指令依然被自动重新注入。此后 Main 创建的新实现者 Brief 中也一并带上了这一约束。

#### Day 1 18:30 — 收紧权限：Live Config

姜泰晤联系智敏：“另一个团队正在对预发数据库做数据迁移。从现在起到明天上午，绝对不要执行预发迁移。”

智敏无需停止任何会话，直接收紧了策略。

Live Config 的键采用 `<Kind>/<名称>:spec.<键路径>` 格式，值为 JSON。提交完整的策略规则列表，仅将预发迁移规则改为 `deny`：

```powershell
plugness live set "Policy/migrator-policy:spec.rules" `
  ((@(
    @{id="read"; tool="Read"; decide="allow"},
    @{id="patch"; tool="apply_patch"; decide="allow"},
    @{id="tests"; tool="devtools.run_tests"; decide="allow"},
    @{id="freeze-staging"; tool="devtools.migrate_staging"; decide="deny";
      reason="预发数据迁移进行中（安全团队姜泰晤，~Day 2 10:00）"}
  ) | ConvertTo-Json -Compress)) --scope domain --id orders
```

```text
[live]    config_change rev 13 (domain orders, by jimin.han) Policy/migrator-policy:spec.rules tighten
[s-mig-08] devtools.migrate_staging  DENY  rule freeze-staging (live rev 13)   ← 就在同一轮 turn 内，自下次调用起生效
```

20 分钟后，文成民以“模块测试需要执行预发迁移”为由，试图把同一条规则改为 `allow`：

```text
PLG-9045 LIVE_RELAXATION_REJECTED
{reason: relaxation_beyond_start, key: "Policy/migrator-policy:spec.rules", rule: staging-ask,
 requested: allow, start: ask, effective: deny}
```

变更被直接拒绝，也不会写入新的 revision。因为启动时的值是 `ask`，通过 Live Config 能达到的最宽松状态也只能是 `ask`。文成民最多只能把规则回调回 `ask`，即便如此，每次调用依然要经过负责人审批。回调属于启动范围内的变更，因而被允许，但 `live history` 会清楚记录谁在何时做了修改。

#### Day 2 10:30 — 扩大能力与预算：审批

结算模块 `settlement` 连续三次尝试仍未通过测试。智敏决定提升该实现者的 Class 并增加任务预算：

```sh
plugness control change-class s-mig-11 worker-strong
```

```text
[control]  change-class s-mig-11 worker → worker-strong  requires approval (model/effort: approval)
[approval] apr-9031 queued (expires 2h)
```

智敏无法独自拍板，需要由负责平台预算的团队负责人审批。团队负责人收到通知后予以批准：

```sh
plugness approve apr-9031 --reason "仅限 settlement 模块，批准提升至 effort high"
```

```text
[control]  change-class applied at next turn (P2): s-mig-11 resumed with effort=high
```

上调预算上限同样需要走审批流程；在获批之前，模型选项与预算都不会发生变化。

#### Day 2 15:00 — 取消任务与迟到结果

团队决定下个季度直接废弃 `legacy-report` 模块，智敏随即取消了该任务：

```sh
plugness task cancel orm-mig.17
```

```text
[core]  orm-mig.17 running → cancelling (stop requested, grace 30s)
[core]  orm-mig.17 devtools.run_tests finished after stop request → result held, not delivered to lead
[core]  orm-mig.17 cancelling → cancelled (session stop confirmed)
```

在取消请求发出前就已启动的测试随后跑完并产出了结果，但该结果被扣留，不会自动集成到 Main。

#### Day 2 23:10 — Main 意外宕机

运行 Main 的虚拟机因例行补丁重启，智敏次日早晨才发现。

```sh
plugness ledger show orm-mig
```

```text
task       orm-mig   lead@orders   running (owner session s-lead, last event Day 2 23:09)
children   31 done · 3 running · 2 submitted (awaiting acceptance) · 1 cancelled · 3 queued
```

```ts
// 对应的命令是 plugness run --resume s-lead
const session = await plugness.resume({ task_id: "orm-mig" });
```

Plugness 会确认已断开的会话，将任务退回队列，并从保存的对话和 Workcell 启动新的尝试。如果以常驻服务（`plugness serve`）方式运维，则无需此命令，系统会自行接续。

```text
[core]  resume orm-mig from ledger session s-lead (checkpoint Day 2 23:02, commit 8a1f3c0)
[core]  reconcile with runtime: s-mig-12 actually finished → submitted; s-mig-13, s-mig-14 alive
[core]  handle lead@orders → s-lead' (compare-and-set ok)
[core]  message from stale process (s-lead, pid 4410) rejected: not the current owner of lead@orders
```

#### Day 3 02:15 — 原地打转的实现者

```text
[s-mig-15] devtools.run_tests {path: tests/report_export}  (3rd identical call, diff unchanged for 2 turns)
[core]     no_progress detected → stop, orm-mig.22 requeued (retry 1/2)
```

这件事发生在智敏熟睡期间，系统在人介入之前就自动叫停了。

## 4. 深度拆解

### 片段 1：保持 Brief 不变，用 Steering 调整方向

```sh
plugness control steer s-lead "金额列（amount、fee、vat）必须保持 Numeric/Decimal……"
```

- **做了什么。** 通过 Steering 在运行中途追加指令。Steering 不会改写 Brief，而是以 `<plugness-directive rev="r">` 独立区块附加在下一轮输入之前。命令先记入 Action Trail 和 Live Config，随后在下一轮 turn 生效。
- **为什么需要。** Brief 记录的是“这项任务最初以什么条件启动”。如果直接改动 Brief，事后就无法判断之前的产出是在什么条件下生成的。Steering 将原始契约与追加指令清晰分离；若任务目标本身已彻底改变，则应另起新会话而非使用 Steering。

### 片段 2：压缩也不遗忘——把不可丢失的信息放在 Context 之外

```text
[core] reinjected fixed block: brief, ledger summary, directive rev 12
```

- **做了什么。** 每当宿主执行上下文压缩，Plugness 都会自动重新注入固定区块，内容包括 Boot Brief、Ledger 任务摘要以及当前生效的 Steering 指令。
- **为什么需要。** **事故 1** 是因为关键约束只存在于对话历史里。上下文压缩具有概率性，无法保证留下什么；因此必须把绝不能丢的信息存放在 Working Context 之外（Brief 文件、Ledger、Live Config），在压缩后再重新注入。

### 片段 3：收紧立即生效，放宽须待下一次会话

```text
启动   staging-ask:    ask
rev 13 freeze-staging: deny    → 自下次调用起 DENY
请求   freeze-staging: allow   → PLG-9045，比启动值（ask）更宽松，不生成 revision
允许   freeze-staging: ask     → 在启动范围内回调，记入 history
```

- **做了什么。** 通过 Live Config 在运行中途收紧策略。所有配置项都划分了明确等级：

  | 等级 | 含义 | 示例 |
  |---|---|---|
  | 不可变 | 会话期间禁止修改 | Blueprint、Brief、Workcell、工具列表 |
  | 仅收紧 | 往更严格方向立即生效；允许回调至启动值，但比启动值更宽松须待下一次会话 | Action Policy、Egress 白名单、最大 turn 数 |
  | 需审批 | 放宽或扩容需要审批记录 | 模型、reasoning effort、上调预算上限 |
  | 自由 | 双向可调，与安全边界无关的值 | 路由表、告警阈值、缓存 TTL |

- **如何强制执行。** Plugness 同时结合启动值与 Live 值进行合并：集合取交集，数值上限取最小值，下限取最大值，判定取两套策略中更严格的一方。比启动值更宽松的请求会被 `PLG-9045` 拒绝；启动范围内的回调虽被允许，但 `live history` 会记录操作人与时间。由此既杜绝了 **事故 3** 那种擅自突破启动权限的情况，又让每一次回调都有据可查。每次判定记录中都会附带当时使用的 revision。
- **为什么需要。** **事故 2** 是因为改权限必须重启会话。收紧属于安全方向，可以立即生效；放宽则伴随风险，只能通过新会话和新的 Fingerprint 实现。

### 片段 4：四种生效时机

- **做了什么。** 每一类变更都有确定的生效时点：
  - `P1` 下一次判定：从下一次工具调用判定起生效，即使在同一轮 turn 内也立即生效。策略收紧属于此类。
  - `P2` 下一轮 turn：当前 turn 结束后生效。Steering、变更 Class、`pause` 属于此类。
  - `P3` 下一个周期：分派器、Scaler 等会话外层级的下一次调度执行。
  - `P4` 下一次会话：所有不可变配置项。
- **宿主差异。** 生效时机相同。在 Claude Code 中由 hook、在 Codex 中由 Plugness 提供的工具，在每次调用时读取 Live Config。
- **本案例的巧思。** 实现者运行在 Codex 上，但 3.2 节中对预发迁移的拦截却在**同一轮 turn 内**就生效了，原因在于智敏没有给实现者开放 Shell，而是把必需的命令封装进了 Command Connector（`devtools`）。即使开放了 Shell，每条命令同样会接受判定；但如果一个工具只对应一条命令，就能按名称准确指定要拦截的对象。

### 片段 5：能力与费用扩容须经审批

```sh
plugness control change-class s-mig-11 worker-strong
plugness approve apr-9031 --reason "..."
```

- **做了什么。** 变更 Class 属于“需审批”等级。请求会进入 Human Attach 审批队列，获批后于下一轮 turn 生效，审批人、理由及生效 revision 均记入 Trail。上调预算上限同属此等级。
- **为什么需要。** **事故 4** 是因为会增加费用的变更在毫无记录的情况下就发生了。未经审批，选项不会改变；审批过期或被拒同样不会改变。由于 `control.issuers` 包含 `main_agent`，Main 也可以**发起**变更 Class 的请求，但最终审批权在人手中。

### 片段 6：停止有轻重之分，终止请求不等于终止确认

```text
running → cancelling → cancelled
devtools.run_tests finished after stop request → result held, not delivered
```

- **做了什么。** 不同控制命令语义分明：`pause` 是不再开启下一轮 turn；`stop` 是拒绝后续所有工具判定并中止执行；取消任务则先将状态置为 `cancelling`，确认会话真正停止后再转为 `cancelled`。
- **为什么需要。** **事故 5** 是把发出取消请求当成了“已经彻底结束”。取消前已经启动的工具调用仍可能在稍后返回结果；对处于取消条件下产生的结果，系统不会自动集成。已经发生的外部变更不会因终止而自动回滚，如需恢复，应另建恢复任务。

### 片段 7：宕机也能续跑——但协调者只能有一个

```text
resume orm-mig from ledger session s-lead (checkpoint …, commit 8a1f3c0)
handle lead@orders → s-lead' (compare-and-set ok)
message from stale process rejected: not the current owner
```

- **做了什么。** 恢复始终依据 Ledger 中记录的会话 ID 进行。Session Volume 会在每个阶段在 Workcell 中留下 git commit 检查点。恢复后的 Main 会把记录与实际运行时状态做一次核对；Handle 通过 compare-and-set 指向新会话，旧进程发来的消息会被直接拒绝。
- **为什么需要。** **事故 6** 混杂着两个问题：其一，只恢复对话会丢失任务进度，而 Ledger 清楚记录着“31 个已完成、2 个待验收”，Main 因此能接着做判断；其二，如果一个任务同时存在两个 Main，执行顺序与验收标准就会打架。一个任务只能有一个活跃 Main，由 Handle 的所有权机制强制保证。

### 片段 8：比人更早叫停原地打转

```yaml
no_progress: {same_call: 3, idle_turns: 2}   # module-check
```

- **做了什么。** 如果连续三次以相同参数调用同一工具，或连续两轮 turn 内 diff 没有任何变化，Output Check 会判定为无进展并中止当前会话，任务在重试限额内重新入队。
- **为什么需要。** **事故 7** 是因为只能靠人肉眼盯着。重试上限与无进展阈值在运行期间**只能往收紧的方向调整**：夜间调得更保守是可以的，调宽松则要等到下一次会话。

## 5. 本案例的边界

- 决定“要改什么”的是智敏；Plugness 负责保证该变更在何时、按何种规则生效。
- 取消或中止不会回滚已经发生的外部副作用；已应用到预发数据库的迁移需要另行处理回滚。
- 恢复只能回到已保存的检查点；检查点之后 Agent 思考过但尚未落盘的内容无法找回。
