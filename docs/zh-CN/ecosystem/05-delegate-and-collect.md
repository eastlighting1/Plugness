# 5. 委派与收集

> 语言: [English](../../en/ecosystem/05-delegate-and-collect.md) | [한국어](../../user/ecosystem/05-delegate-and-collect.md) | **简体中文**

本章介绍 Main Agent 拆解并委派工作、追踪进度、检验并验收结果的完整流程，以及在这一过程中防止关键信息丢失的相关机制。

```text
 Main Agent                         Plugness                          Sub-agent
 ──────────                         ────────                          ─────────
 plugness_delegate ──────────→ 校验 Dispatch Table → Ledger: queued
                                     │ 渲染 Brief，创建 Workcell
                                     └──────────────────────────────→ 执行任务
                                                                      plugness_report_done
                               Ledger: checking ←───────────────────────┘
                               运行 Output Check（Schema、检查命令）
                               执行 Output Shield 检查，存入 Artifact Store
 plugness_collect ←─────────── 提交物 + 检查结果 + 未检查项
 plugness_accept ───────────→ Ledger: done
   或 plugness_request_changes → 契约版本 +1，重新执行
```

| 功能 | 职责 |
|---|---|
| [Dispatch Table](#51-dispatch-table) | 规定可向谁委派何种任务及授予哪些工具 |
| [Task Ledger](#52-task-ledger) | 任务状态的唯一事实来源 |
| [Output Check](#53-output-check) | 检验结果是否满足完成条件 |
| [结果验收](#54-结果验收) | 由 Main Agent 决定是否接受通过检验的结果 |
| [Artifact Store](#55-artifact-store) | 以不可变对象保存产物 |
| [Working Context](#56-working-context) | 在上下文压缩后重新注入不可丢失的关键信息 |
| [Session Volume](#57-session-volume) | 使中断的会话可以继续 |
| [Shared Workspace](#58-shared-workspace) | 供多个 Agent 共享读取的资料空间 |

## 5.1 Dispatch Table

**Dispatch Table 是 Main Agent 的委派白名单**，规定可以向哪个 Sub-agent Blueprint 委派哪类任务以及开放哪些工具。

```yaml
# .plugness/blueprints/lead.yaml
apiVersion: plugness/v1alpha1
kind: Blueprint
metadata: {name: lead}
spec:
  purpose: 将缺陷 Issue 拆分为实现与审查任务并验收最终结果。
  instructions: |-
    Split the issue into an implementation task and a review task.
    Accept a result only when its check passed and the reviewer found no blocking issue.
  handle: lead@shop
  class: lead
  domains: [shop]
  tools: [Read]
  fence: {fs: read_only, net: off, shell: off}
  shield: [code-shield]
  delegate:
    - {to: implementer, task_types: [bugfix], tools: [Read, apply_patch]}
    - {to: reviewer,    task_types: [review], tools: [Read]}
```

| 字段 | 含义 |
|---|---|
| `to` | 允许委派的目标 Sub-agent Blueprint |
| `task_types` | 允许委派给该 Blueprint 的任务类型；若非空，请求顶层必须携带 `task_type` 且位于该列表中；省略或为空列表时仅允许无类型委派 |
| `tools` | 委派时可授予的工具范围，必须是目标 Blueprint `tools` 的子集（PLG-6023） |

### 运行行为

- 配置了 `delegate` 表的 Blueprint 即成为 Main Agent，自动获得 `plugness_delegate`、`plugness_collect`、`plugness_accept`、`plugness_request_changes`、`plugness_cancel`、`plugness_control` 工具。未配置 `delegate` 表却在 `tools` 中手写委派工具会报错（PLG-6028）。
- 每次委派都会核对委派表，不在表中的目标报 PLG-9019 拒绝。
- **委派不得超越自身权限。** 若授予的范围、工具或预算超出委派者自身上限，直接拒绝（PLG-9027、PLG-9052）。
- **Sub-agent 不可二次委派。** 若 Sub-agent 试图继续委派，会以 `depth_limit` 拒绝。委派层级固定为 Main Agent 单层；若需要 Agent 间直接调用，请使用 [Agent Link](06-run-many-agents.md#64-agent-link)。
- 委派请求会渲染为 Brief，并在 Ledger 中创建一条 `queued` 状态的任务。由 `plugness run` 启动的 Main，其子任务由该 `run` 执行，其他任务由 `plugness serve` 执行。
- 委派之后，Main 在等待期间不消耗 turn。子任务状态变化时，Plugness 会注入通知，Main 继续工作。
- 如需把前一个任务的产物作为后一个任务的输入，请在 `inputs` 中填写产物键（例如 `shop/shop-412.1/workcell.diff`）。Plugness 会核对内容并传给下级 Agent。

### 委派请求内容

Main Agent 调用 `plugness_delegate` 时传入委派契约：

```json
{"blueprint": "implementer", "task_type": "bugfix",
 "task": {"goal": "Charge the shipping fee once per order.",
          "done_criteria": ["All regression tests pass", "Only src files change"],
          "base_commit": "3f9c2e1"},
 "budget": {"task_usd": 2.0}}
```

人工也可以通过 CLI 执行相同操作：

```powershell
plugness task delegate --blueprint implementer --task-type bugfix --goal "Charge the shipping fee once per order." --done "All regression tests pass" --base-commit HEAD
```

**运行时变更：** 委派表的目标与 `tools` 仅限收紧，P1 生效，每次委派都会读取 Live Config；任务类型定义不可变。

`task_type` 会完整保留在契约、Brief 与审计记录中。列表之外的类型、缺失类型或格式错误会在创建任务与查询缓存之前被拒绝，且无法通过修改契约变更类型。人工 CLI 调用是以运维人员权限直接创建待办任务的独立路径，不会代为检查 Main Agent 的委派表；委派表仅约束经认证的 Main Agent 调用。这样加入的任务由 [`plugness serve`](06-run-many-agents.md#60-启动常驻服务) 执行。

## 5.2 Task Ledger

**Ledger 是任务状态的唯一事实来源。** 谁在做什么、在等什么、已经尝试了几次，一律以 Ledger 为准，而非对话记录。

### 状态流转

```text
queued → claimed → running → checking → done
                      │          │
                      │          └→ failed
                      ├→ waiting      （等待输入、审批或预算）
                      ├→ reconcile    （外部写入结果不确定）
                      └→ cancelling → cancelled
```

| 状态 | 含义 |
|---|---|
| `queued` | 等待分配 |
| `claimed` | 已被分配器认领（lease 开始计时） |
| `running` | Agent 正在执行 |
| `checking` | 上报完成后正在执行 Output Check，或已通过检查并等待验收 |
| `waiting` | 等待人工审批、输入、预算或处于暂停状态。会同时记录等待原因（例如 `waiting(approval)`） |
| `reconcile` | 正在核对 Connector 写入是否已实际生效 |
| `cancelling` | 已发出取消请求，但尚未确认宿主进程终止 |
| `done` / `failed` / `cancelled` | 终态 |

### 规则

- **Agent 不能直接修改状态。** Agent 唯一能做的是调用 `plugness_report_done` 上报完成；从 `checking` 转入 `done` 或 `failed` 由接收 Output Check 结果的 Plugness 执行。
- 所有状态迁移均在事务中完成，非法迁移一律拒绝（PLG-9058）。
- 状态机定义固化在 Plugness 内核中，项目无法篡改。

### 查询

```powershell
plugness ledger ls --state waiting
plugness ledger show shop-412
```

```text
task       722235dc-e393-4bfa-9890-2afeb7f67d5b   settlement@payments
state      done (accepted by plugness)
attempts   1
           attempt-47269e7d8998d23d7ccc60b34c592d6b   submitted 2026-12-16T12:51:15.020Z   session s-9c34123f5592-54ab5684
check      pass
artifacts  payments/722235dc-e393-4bfa-9890-2afeb7f67d5b/workcell.diff
cost       $0.00
```

Agent 通过 `plugness_status` 只能查询自身任务及其委派的子任务。

**运行时变更：** 状态机不可变；行数据仅由 Plugness 按迁移规则更新。

## 5.3 Output Check

**Output Check 负责校验结果是否满足完成条件**，其中格式由 JSON Schema 判定，功能由检查命令的退出码判定。

```yaml
# .plugness/checks/code-check.yaml
apiVersion: plugness/v1alpha1
kind: Check
metadata: {name: code-check}
spec:
  schema:
    type: object
    properties: {summary: {type: string}}
    required: [summary]
    additionalProperties: false
  commands:
    - {id: regression, run: [python, -m, unittest, discover, -s, tests], timeout: 60s, ok_exit: [0]}
  retries: 1
  no_progress: {same_call: 3, idle_turns: 2}
  auto_accept: false
```

```yaml
# .plugness/checks/review-check.yaml — 审查结果格式
apiVersion: plugness/v1alpha1
kind: Check
metadata: {name: review-check}
spec:
  schema:
    type: object
    required: [verdict, findings, evidence, unchecked_items]
    properties:
      verdict: {enum: [approve, request_changes]}
      findings: {type: array, items: {type: string}}
      evidence: {type: array, items: {type: string}}
      unchecked_items: {type: array, items: {type: string}}
    additionalProperties: false
  auto_accept: false
```

| 字段 | 默认值 | 含义 |
|---|---|---|
| `schema` | — | 完成报告的 JSON Schema |
| `commands[]` | `[]` | `id`、`run`、`cwd`（`.`）、`ok_exit`（`[0]`）、`timeout`（`5m`） |
| `retries` | 2 | 检查失败时允许要求返工的最大次数 |
| `no_progress.same_call` | 3 | 以相同参数重复调用同一工具达到此次数时中止 |
| `no_progress.idle_turns` | 4 | 连续若干 turn 内 diff 无任何变化时中止 |
| `auto_accept` | `false` | 检查通过后是否自动验收 |
| `extensions` | `[]` | 附加检查 Extension（`type: check`） |

### 运行行为

- 检查命令在 Agent 的 Workcell 内带固定超时执行。执行方是 Plugness 而非 Agent，因此不受 Agent 自称“测试已通过”的影响。
- 检查失败时会将失败详情退回并要求修正；耗尽 `retries` 后任务转为 `failed`。
- **无进展检测。** 反复重复同一调用或 diff 停滞的 Agent 不受 `retries` 限制，会被直接中止，防止费用悄悄流失。
- 像审查结果那样在 Schema 中加入“未检查项（`unchecked_items`）”，可以让 Main Agent 清楚了解审查覆盖的边界。

**运行时变更。** 完成条件与检查命令不可变；`retries` 与 `no_progress` 仅限收紧，P1（下一次检查）生效。

## 5.4 结果验收

**通过 Output Check 与验收结果是两回事。** Check 只检验格式与功能门槛，结果是否真正契合任务目标由 Main Agent 审核并通过 `plugness_accept` 拍板。

```text
plugness_collect(shop-412)
→ {attempt_id: attempt-47269e7d…, state: checking, check: {result: pass}, stale: false, late: false,
   submission: {summary: "...", evidence: []},
   artifacts: [{key: shop/shop-412/workcell.diff, checksum: sha256:…, version: "1"}],
   unchecked: ["performance under load"]}

plugness_accept(shop-412, attempt_id: attempt-47269e7d…, rationale: "回归测试通过，审查者无阻塞性问题")
→ {state: done}
```

| 场景 | 结果 |
|---|---|
| 未通过 Check 的尝试 | 拒绝验收（`check_not_passed`） |
| 条件变更后才送达的旧契约结果 | 标记 `stale: true`，不自动合并并拒绝验收（`stale_attempt`） |
| 发出取消请求后才送达的结果 | 标记 `late: true`，不自动合并 |
| 产物版本发生变化 | 拒绝验收（`artifact_version_mismatch`） |

### 要求修改

```text
plugness_request_changes(shop-412, mode: add, changes: {done_criteria: ["Add a regression test for 3+ items"]})
→ {contract_version: 3}
```

- `mode: add` 在原有条件基础上追加，`mode: replace` 替换为新条件。
- 每次要求修改都会使契约版本号加 1，旧版本产出的结果自动变为 `stale`。
- 修改请求同样不得超越委派者自身权限。

CLI 对应命令为：`plugness task accept TASK --attempt ATTEMPT --rationale "..."`、`plugness task changes TASK --mode add --changes '{...}'`、`plugness task collect TASK`、`plugness task cancel TASK`。尝试 ID 即 `task collect` 返回的 `attempt_id`。对尚无尝试的任务执行 `collect` 时，会返回 `no_attempt` 和当前状态。

**自动验收。** 设为 `auto_accept: true` 时，通过 Check 后自动转入 `done`，仅适用于无需人工或 Main Agent 复核的机械性任务。

**取消。** `plugness_cancel` 只是发出取消请求，状态先变为 `cancelling`，确认宿主进程真正退出后才变为 `cancelled`。取消操作不会删除 Workcell。

## 5.5 Artifact Store

**Artifact Store 以对象形式持久化产物与长期文档**，包括 Workcell diff、报告与检查日志。文件改动始终以 `workcell.diff` 为名保存。

- 键名规范为 `{domain}/{task_id}/{name}`，不符合规范拒绝写入（PLG-9069）。
- **写一次即不可覆盖**（PLG-9071），确保已验收的结果事后无法被篡改。
- 写入时记录校验和，读取时重新核对，不一致则拒绝返回内容（PLG-9070）。
- 上传由结果交付阶段的 Plugness 代码执行而非 Agent，且仅保存通过 Output Shield 的产物。
- 默认存储为本地目录，可通过 `Project.backends.artifact` 接入对象存储适配器。

**运行时变更：** 不可变。

## 5.6 Working Context

**Working Context 是模型当前可见的上下文窗口。** 容量有限，溢出时由宿主触发压缩；压缩具有概率性，无法保证哪段内容会被保留。

**Plugness 的对策。** 将不可丢失的信息保存在上下文之外（Brief 文件、Ledger、Live Config），一旦发生压缩，自动**重新注入固定区块**。

| 重注入区块 | 来源 |
|---|---|
| Boot Brief | 会话启动时渲染并保存的 Brief |
| 任务摘要 | Ledger 中的当前状态与契约 |
| 生效中的 Steering 指令 | Live Config 中的 `control.steer` |

```text
# 日志示例（仅用于展示格式）
[core] reinjected fixed block: brief, ledger summary, directive rev 12
```

**使用建议。** 关键约束不要仅靠对话口头叮嘱，而应写入 Brief 或通过 Steering 下发。对话内容可能在压缩后遗失，但 Brief 与 Steering 会始终被重新注入。

**运行时变更：** 压缩策略不可变且不由 Plugness 修改；重注入区块中的 Steering 遵循 Agent Control（P2）。

## 5.7 Session Volume

**Session Volume 保存单个会话的记录与工作文件**，使中断的会话可以继续。

- 恢复必须始终依据 **Ledger 中记录的会话 ID**，切勿从记忆或日志中随意拼凑 ID。
- 每个阶段结束时都会在 Workcell 中留下 git commit，使断点清晰可辨。
- 宿主 SDK 的会话文件存放在 Plugness 指定的会话专属目录中。
- 拒绝恢复的条件：没有会话 ID 的 `queued` 任务（PLG-9066）、Blueprint 哈希已变化（PLG-9067）。

```powershell
plugness ledger show shop-412        # 查看保存的会话 ID
plugness run --resume s-impl-0412     # 从之前的对话和 Workcell 继续
```

这与让已暂停的会话重新运行的 `plugness control resume` 不同。完整的恢复流程见 [8.6](08-audit-and-recover.md#86-从中断中继续)。

**运行时变更：** 不可变。

## 5.8 Shared Workspace

**Shared Workspace 是供多个 Agent 共同读取的文件空间**，适用于汇总多路调研结果再撰写报告等协作场景。

```yaml
# 调研 Agent（节选）— 读取公共区，写入自身子目录与共享笔记
spec:
  shared: {path: shared/weekly, write_subdir: notes, notes: log.md}
```

```yaml
# 撰写 Agent（节选）— 读取笔记。自己的目录使用默认名称（Blueprint 名称）
spec:
  shared: {path: shared/weekly}
```

该区域按 Domain 划分，启动会话时会创建不存在的目录。

```text
shared/weekly/<domain>/common/            共同读取的资料，由人工放入
shared/weekly/<domain>/agents/<名称>/     仅该 Agent 写入的目录，名称为 write_subdir
shared/weekly/<domain>/notes/log.md       共享笔记，每行一个 JSON 条目
```

Agent 在文件工具中直接使用这些路径。在 Workcell 或容器内名称也相同。Shell 命令看不到该区域。

| 字段 | 含义 |
|---|---|
| `path` | 共享区域路径 |
| `write_subdir` | 允许该 Agent 写入的子目录。省略时使用 Blueprint 名称。`fence.fs: read_only` 的 Agent 不能写入 |
| `notes` | 共享笔记文件名（单段路径名），配置后自动挂载 `plugness_note_append` 工具 |

### 规则

- **公共区域对所有 Agent 只读。** 每个 Agent 只能写入各自专属子目录，从根本上避免写入冲突。
- **共享笔记仅支持追加**，不可修改或删除已有行。笔记按哈希链串联，一旦检测到断链，该 Agent 后续调用将被拒绝（PLG-9073）。
- 其他 Agent 写入的内容属于数据而非指令，读取后同样需要经过 Input Shield。
- 目录内容随时可能更新，Agent 在下一次读取时即可看到最新变化。

**运行时变更：** 访问权限不可变；内容本身属于数据而非配置变更。
