# CS-E 在为期三天的迁移任务中进行实时干预

> 语言: [English](../../en/case-studies/cs-e-live-intervention.md) | [한국어](../../user/case-studies/cs-e-live-intervention.md) | **简体中文**

**核心问题：** 能否在不停止运行中 Agent 的情况下，调整其方向与权限？

- **涉及功能：** Agent Control · Live Config（分级·生效时机·收紧合并） · Working Context · Session Volume · 终止请求与迟到结果 · Main 重启与所有权 · 双宿主一致的生效时机
- **关联案例：** Human Attach（[CS-B](cs-b-customer-data.md)） · Budget Guard（[CS-D](cs-d-resident-service.md)） · Agent Class（[CS-C](cs-c-web-research.md)） · 无进展检测（[CS-A](cs-a-first-agent-team.md)） · Agent Handle（[CS-D](cs-d-resident-service.md)） · Action Trail（[CS-F](cs-f-shared-platform-audit.md)）
- **验证状态：** 已用模拟模型在 Codex 和 Claude Code 上运行完整流程；模型响应和公司系统由测试服务器代替，三天时间线已压缩。

## 1. 人物与场景

**韩智敏**是一家在线支付服务商的支付平台技术负责人。她负责把订单服务的 40 个模块从自研 ORM 迁移到 SQLAlchemy 2.0：纯人工需要两周，交给 Agent 团队预计三天即可完成。

团队配置如下：由 Main Agent（Claude）编排模块顺序并委派任务，三四名实现 Agent（Codex）各自认领一个模块进行改造并运行测试。智敏不可能三天三夜一直盯着屏幕，但必须能在**需要时随时介入**。

本案例按时间顺序记录这三天里发生的事情。除智敏外还有两位同事出场：安全团队的**姜泰晤**通报预发数据库上正在进行的数据迁移，同组开发者**文成民**则险些误把权限放宽回去。

## 2. 没有 Plugness 时会发生的 7 起事故

上个季度，智敏直接用几个 Claude Code 和 Codex 会话跑过类似迁移。在为期三天的长周期执行中尝试人工干预时，七起事故接连冒了出来。

### 事故 1：上下文压缩抹掉关键约束

- **尝试**：任务跑到一半，智敏在对话窗口里临时补发了一条金额类型约束。

  ```text
  从现在起，金额字段（amount、fee、vat）必须保持 Decimal，绝对不要改成 float。
  ```

- **结果**：第二天会话触发上下文压缩后，这条口头追加的约束被摘要抹掉，随后三个模块被改成了 `float`。

### 事故 2：修改权限必须重启全部会话

- **尝试**：安全团队通知紧急冻结预发数据库迁移，智敏只能修改配置文件并重启所有正在运行的会话。

  ```sh
  sed -i 's/allow/deny/' .claude/settings.json
  pkill -f "codex|claude" && ./restart-all-migrators.sh
  ```

- **结果**：正在推进的五个模块全部丢失运行上下文，不得不从头理解代码再跑一遍。

### 事故 3：权限被悄悄放宽却无迹可查

- **尝试**：同组同事见模块测试被拦，随手把本地配置文件里的拒绝规则改回了放行。

  ```json
  // .claude/settings.json（手工修改，无审计留痕）
  { "permissions": { "allow": ["Bash(alembic *)"] } }
  ```

- **结果**：预发冻结规则在无人察觉的情况下被绕过，事后也无从查证是谁在何时改回了放行。

### 事故 4：切换更强模型绕过预算审批

- **尝试**：遇到难啃的结算模块时，工程师直接用命令行参数切到了高阶模型重新跑。

  ```sh
  codex --model gpt-6.2-sol --effort high "继续迁移 settlement 模块"
  ```

- **结果**：既没有经过预算负责人审批，事后也无法从记录里还原哪个模块、哪几轮 turn 用过高价模型。

### 事故 5：取消任务后迟到结果仍被集成

- **尝试**：决定废弃旧报表模块后，智敏在终端里按下了 `Ctrl+C` 终止实现者会话。

  ```sh
  ^C
  # 此前已启动的 pytest 子进程仍在后台跑完，并把 diff 提交给了 Main
  ```

- **结果**：`Ctrl+C` 没能拦住取消前已经启动的测试和回调，废弃模块的改动还是被 Main 合并了进去。

### 事故 6：恢复会话丢失任务进度且出现双 Main 冲突

- **尝试**：运行 Main 的虚拟机半夜重启，智敏次日用宿主的 `--resume` 恢复了对话。

  ```sh
  claude --resume s-lead-20261209
  ```

- **结果**：`--resume` 只找回了聊天记录，丢失了 40 个模块的真实完成状态；而且旧进程短暂复活后与新会话同时下发指令，造成双 Main 冲突。

### 事故 7：夜间死循环无人拦截

- **尝试**：团队靠人工偶尔巡检终端日志，夜间基本无人值守。

  ```text
  02:11 pytest tests/report_export → FAILED (attempt 38)
  02:14 pytest tests/report_export → FAILED (attempt 39)
  02:17 pytest tests/report_export → FAILED (attempt 40)
  ```

- **结果**：一名实现者对着同一个失败测试连夜空转了 40 遍，天亮时白白烧掉了一大笔预算。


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

### 3.1 声明运行时控制权、高阶 Class 与席位 Blueprint（防止事故 1、事故 4、事故 5、事故 6）

长达三天的迁移任务不可能靠一次启动就顺风顺水跑完。上个季度接连发生的四起事故，本质上都是把运行时干预交给了聊天窗口、命令行参数和 `Ctrl+C`：临时写在对话里的约束会在压缩时消失（**事故 1**），直接切高阶模型绕过了预算审批（**事故 4**），`Ctrl+C` 拦不住后台测试回传迟到结果（**事故 5**），宿主的 `--resume` 又丢掉了子任务状态并引发双 Main 冲突（**事故 6**）。

因此在项目配置 `plugness.yaml` 里，智敏先把允许的运行时控制动作、高阶 Class、终止宽限期和审批通知渠道全部显式声明出来：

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

这里的每项配置都对应着一项线上干预机制。`control.allow` 开放了 `steer` 和 `change-class` 等控制命令，其中 `steer` 把追加指令存放在 Working Context 之外，上下文压缩后会自动重新注入（解决**事故 1**）；从 `worker` 升级到 `worker-strong` 属于需要审批的等级，会通过 `approvals` 队列等待预算负责人批准并在下一轮 turn（`P2`）生效（解决**事故 4**）；`stop_grace: 30s` 则为取消任务预留了 `cancelling` 过渡期，确保在取消请求后才跑完的测试结果被内核扣留，绝不会误合并给 Main（解决**事故 5**）。

每个迁移实现者则有各自独立的 Blueprint、Handle 与 Workcell，关闭通用 Shell，只通过受控工具运行测试与预发迁移：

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

上述配置对应一个实现者席位。如需四个席位并行，应分别声明 Blueprint `migrator-01`~`migrator-04` 与 Handle `migrator-01@orders`~`migrator-04@orders`，并在 Main 的委派表中列出全部四个目标。Policy、Check、Budget 可以共用，但活跃 Handle 不能共用；待某个席位的任务结束后，该 Handle 才可复用。配合 Task Ledger、Session Volume 检查点与 Handle 的 compare-and-set 所有权机制，即便运行 Main 的虚拟机半夜重启，恢复后也能精确接续全部 40 个模块的真实进度并拒绝旧进程消息（解决**事故 6**）。

### 3.2 用 Command Connector 替代通用 Shell 并配置收紧策略与无进展检测（防止事故 2、事故 3、事故 7）

**事故 2** 里之所以一冻结预发迁移就得重启全部会话，是因为团队开放了通用 Shell，只能靠改配置文件加杀进程来止损；而**事故 3** 里同事随手把本地配置改回 `allow`，则是因为没有运行期权限边界与变更审计。Plugness 的做法是彻底关闭通用 Shell，用 Command Connector 把测试和预发迁移拆成两个独立工具：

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

`devtools.run_tests` 和 `devtools.migrate_staging` 是 Blueprint 调用上述 Connector 工具时使用的名称。`run_tests` 用正则把参数限定在 `tests/` 路径下并接受 `0`/`1` 两种测试退出码；而会修改预发数据库的 `migrate_staging` 则不接受任何自由参数，并标记 `write: true`。

> **Command 工具的限制。** Command Connector 的工具没有 `idempotency` 和 `status` 字段，因此标记了 `write: true` 的 `migrate_staging` 会保留 `PLG-6014` 警告。该警告不会阻止生成快照，但意味着执行结果不明时缺少状态核对（reconcile）依据。因此如下方那样配置 `ask` 规则，由人工确认。本案例的配置在保留这一条警告的前提下通过校验。

把两个命令拆开后，Policy 就可以对它们分别定级：读代码、打补丁和跑测试直接 `allow`，但 `devtools.migrate_staging` 从启动时就固定为 `ask`。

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

这个启动基线非常关键。遇到紧急冻结时，智敏可以通过 Live Config 把 `devtools.migrate_staging` 热收紧为 `deny`，双宿主都会在同一轮 turn 内的下一次工具判定（`P1`）立刻拦截，不需要重启任何正在迁移的会话（解决**事故 2**）。更进一步，Live Config 严格遵守单调收紧原则：运行中绝不允许把规则放宽到超出启动值（此处启动值为 `ask`，试图改成 `allow` 会直接报 `PLG-9045` 拒绝），且每次修改都会记入 `live history`（解决**事故 3**）。

至于夜间无人值守时可能出现的死循环（**事故 7**），则由 `module-check` 中的 `no_progress: {same_call: 3, idle_turns: 2}` 兜底：只要连续 3 次重复相同调用或连续 2 轮 diff 毫无变化，内核就会自动叫停并退避重排，不等天亮就已经止住预算流失。

### 3.3 三天内发生的事情

以下按时间顺序还原这三天里的六次真实干预与自动保护（会话 ID 已作简化）。

#### Day 1 14:10：调整方向（Steering）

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

注意看最后两行：第二天上下文从 182k 压缩到 61k 时，内核自动把 `directive rev 12` 与 Brief、Ledger 摘要一起重新注入了固定块，没有被摘要抹掉。此后 Main 创建的新实现者 Brief 中也一并带上了这一约束。

#### Day 1 18:30：收紧权限（Live Config）

姜泰晤联系智敏：“另一个团队正在对预发数据库做数据迁移。从现在起到明天上午，绝对不要执行预发迁移。”

智敏无需停止任何会话，直接收紧了策略。Live Config 的键采用 `<Kind>/<名称>:spec.<键路径>` 格式，值为 JSON。提交完整的策略规则列表，仅将预发迁移规则改为 `deny`：

请在 PowerShell 7.3 及以上（`pwsh`）中执行；Windows PowerShell 5.1 会去掉 JSON 参数内的引号。此外须已有由 `serve` 或一次运行激活的配置，否则返回 `snapshot_absent`。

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

这里最值得留意的是 `s-mig-08` 甚至没有中断当前 turn，就在下一次工具判定（`P1`）直接命中 `live rev 13` 并被 `DENY`，五个正在迁移的模块上下文完整保留。

20 分钟后，文成民以“模块测试需要执行预发迁移”为由，试图把同一条规则改为 `allow`：

```text
PLG-9045 LIVE_RELAXATION_REJECTED
{reason: relaxation_beyond_start, key: "Policy/migrator-policy:spec.rules", rule: staging-ask,
 requested: allow, start: ask, effective: deny}
```

输出里的 `start: ask` 与 `requested: allow` 直接点明了被拒原因：启动基线是 `ask`，Live Config 允许的最宽松状态也只能回调回 `ask`，绝不能越界放宽成 `allow`。即便文成民回调回 `ask`，每次迁移依然要走负责人审批，而且 `live history` 会清楚留下修改人与时间戳。

#### Day 2 10:30：扩大能力与预算（审批）

结算模块 `settlement` 连续三次尝试仍未通过测试。智敏决定提升该实现者的 Class 并增加任务预算：

```sh
plugness control change-class s-mig-11 worker-strong
```

```text
[control]  change-class s-mig-11 worker → worker-strong  requires approval (model/effort: approval)
[approval] apr-9031 queued (expires 2h)
```

因为 `worker-strong` 提高了推理强度与费用，智敏无法独自拍板，请求自动进入了 2 小时有效的审批队列 `apr-9031`。负责平台预算的团队负责人收到通知后予以批准：

```sh
plugness approve apr-9031 --reason "仅限 settlement 模块，批准提升至 effort high"
```

```text
[control]  change-class applied at next turn (P2): s-mig-11 resumed with effort=high
```

获批后，`s-mig-11` 在下一轮 turn（`P2`）直接以 `effort=high` 接续执行，审批记录也完整留存在 Action Trail 中。上调预算上限同样遵循这套审批流程，在获批前不会改变任何配额。

#### Day 2 15:00：取消任务与迟到结果

团队决定下个季度直接废弃 `legacy-report` 模块，智敏随即取消了该任务：

```sh
plugness task cancel orm-mig.17
```

```text
[core]  orm-mig.17 running → cancelling (stop requested, grace 30s)
[core]  orm-mig.17 devtools.run_tests finished after stop request → result held, not delivered to lead
[core]  orm-mig.17 cancelling → cancelled (session stop confirmed)
```

重点看中间一行：在取消请求发出前就已经启动的 `devtools.run_tests` 随后跑完了，但内核识别出它完成于 `cancelling` 阶段，直接把结果扣留（`result held`），没有交付给 Main，废弃模块的改动也就绝不会混入主线。

#### Day 2 23:10：Main 意外宕机

运行 Main 的虚拟机因例行补丁重启，智敏次日早晨先用 `ledger show` 核对了整体进度：

```sh
plugness ledger show orm-mig
```

```text
task       orm-mig   lead@orders   running (owner session s-lead, last event Day 2 23:09)
children   31 done · 3 running · 2 submitted (awaiting acceptance) · 1 cancelled · 3 queued
```

40 个子模块的真实状态全都完好保存在 Task Ledger 里。接着发起恢复：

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

恢复日志里有两处关键保障：内核先与运行时对账，发现 `s-mig-12` 其实在宕机期间已经完成并自动更新为 `submitted`；随后通过 compare-and-set 把 `lead@orders` 切换到新会话 `s-lead'`，当旧进程（pid 4410）短暂复活发来消息时被直接拒绝，彻底消除了双 Main 冲突。

#### Day 3 02:15：原地打转的实现者

到了第三天凌晨，一名实现者在 `report_export` 测试上陷入了循环：

```text
[s-mig-15] devtools.run_tests {path: tests/report_export}  (3rd identical call, diff unchanged for 2 turns)
[core]     no_progress detected → stop, orm-mig.22 requeued (retry 1/2)
```

`module-check` 的 `no_progress` 捕获到连续第 3 次相同调用且 2 轮无 diff 变化后，在智敏熟睡期间便自动叫停并重新入队，没有让它像上个季度那样连夜空转 40 遍。

## 4. 事故与防护方案一览

| 事故 | 防护配置 | 效果 |
| --- | --- | --- |
| 事故 1（压缩抹掉追加约束） | `control steer` + Working Context 外固定块 | 下一轮 turn 注入，上下文压缩后自动重注 |
| 事故 2（收紧权限须全员重启） | Live Config 收紧 + Command Connector | 同一轮 turn 内 `P1` 即时拦截，无需重启会话 |
| 事故 3（权限被悄悄放宽无留痕） | Live Config 仅收紧分级 + `live history` | 超出启动值报 `PLG-9045` 拒绝，回调全留痕 |
| 事故 4（切强模型绕过预算审批） | `change-class` 需审批分级 + Human Attach | 获批后于 `P2` 生效，审批人写入 Action Trail |
| 事故 5（取消后迟到结果被集成） | `task cancel`（`cancelling` + `stop_grace: 30s`） | 扣留取消后才完成的工具输出，不交付 Main |
| 事故 6（恢复丢进度且双 Main 冲突） | Task Ledger + Session Volume + Handle CAS | 接续检查点与任务状态，拒绝旧进程消息 |
| 事故 7（夜间死循环空转烧钱） | `module-check` 的 `no_progress` 检测 | 连续重复无进展自动中止并退避重排 |

---

**下一案例**：[CS-F 多团队共享的 Agent 平台与合规审计](cs-f-shared-platform-audit.md)介绍 Agent Domain、`Project.limits`、Agent Link 与 Hub、Action Trail 及 Run Fingerprint。
