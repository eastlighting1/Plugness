# 5. 委派与收集

> 语言: [English](../../en/ecosystem/05-delegate-and-collect.md) | [한국어](../../user/ecosystem/05-delegate-and-collect.md) | **简体中文**

本章介绍八项核心机制，支撑 Main Agent 拆解委派工作、追踪进度、检验并验收结果，同时保证关键信息在上下文压缩与会话中断后不丢失。

```mermaid
sequenceDiagram
  participant M as Main Agent
  participant P as Plugness
  participant S as Sub-agent
  M->>P: plugness_delegate
  Note over P: 校验 Dispatch Table, Ledger 记为 queued
  P->>S: 渲染 Brief 并创建 Workcell, 执行任务
  S->>P: plugness_report_done
  Note over P: Ledger 记为 checking, 运行 Output Check 与 Output Shield, 存入 Artifact Store
  P->>M: plugness_collect (提交物, 检查结果, 未检查项)
  M->>P: plugness_accept (Ledger done) 或 plugness_request_changes (契约 +1)
```

委派与检验的主线由 Dispatch Table、Task Ledger、Output Check 与结果验收构成；Artifact Store、Working Context、Session Volume 与 Shared Workspace 则负责全程保护产物与上下文。

## 5.1 Dispatch Table

**Dispatch Table 是 Main Agent 的委派白名单**，规定可向哪个 Sub-agent Blueprint 委派哪类任务以及开放哪些工具。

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

每个委派目标都必须有对应的 Blueprint。`implementer` 沿用第 2 章的定义，再添加只读的 `reviewer`：

```yaml
# .plugness/blueprints/reviewer.yaml
apiVersion: plugness/v1alpha1
kind: Blueprint
metadata: {name: reviewer}
spec:
  purpose: 审查实现结果并报告阻断性问题。
  instructions: |-
    Review the submitted change against the done criteria.
    Report blocking issues first. Do not modify files.
  handle: reviewer@shop
  domains: [shop]
  tools: [Read]
  fence: {fs: read_only, net: off, shell: off}
  shield: [code-shield]
```

`delegate` 列表每项包含三个字段：

- `to`：允许委派的目标 Sub-agent Blueprint。
- `task_types`：允许委派的任务类型列表。非空时请求必须携带匹配的顶层 `task_type`；省略或为空时仅允许无类型委派。
- `tools`：委派时可授予的工具范围，必须为目标 Blueprint `tools` 的子集（越界报 `PLG-6023`）。

### 运行行为

- 配置了 `delegate` 表的 Blueprint 成为 Main Agent，自动获得 `plugness_delegate`、`plugness_collect`、`plugness_accept`、`plugness_request_changes`、`plugness_cancel` 与 `plugness_control`；无 `delegate` 表却手写委派工具报 `PLG-6028`。
- 每次委派均核对委派表，不在表中的目标报 `PLG-9019` 拒绝。
- **委派不得超越自身权限。** 超出自身范围、工具或预算以 `PLG-9027` 或 `PLG-9052` 拒绝。
- **Sub-agent 不可二次委派。** 尝试二次委派以 `depth_limit` 拒绝；如需 Agent 间直接调用，请使用第 6 章的 Agent Link。
- 委派请求渲染为 Brief 并写入 Ledger（`queued`）。由 `plugness run` 启动的 Main 的子任务由该 `run` 执行，其余由 `plugness serve` 执行。
- Main 在等待子任务期间不消耗 turn，子任务状态变化时 Plugness 注入通知使其继续。
- 把前序产物传给后续任务时，在 `inputs` 中填写产物键（如 `shop/shop-412.1/workcell.diff`）。Plugness 检查内容后交给 Sub-agent。通过 `plugness_request_changes` 追加的键在下一轮送达。任务存在但键不正确时，以 `artifact_not_found` 拒绝。

### 委派请求内容

Main Agent 调用 `plugness_delegate` 时传入委派契约：

```json
{"blueprint": "implementer", "task_type": "bugfix",
 "task": {"goal": "Charge the shipping fee once per order.",
          "done_criteria": ["All regression tests pass", "Only src files change"],
          "base_commit": "3f9c2e1d8b7a6c5e4f3021a9b8c7d6e5f4a3b2c1"},
 "budget": {"task_usd": 2.0}}
```

`base_commit` 须为完整的 40 位提交哈希或 `HEAD`。人工也可通过 CLI 发起：

```sh
plugness task delegate --blueprint implementer --task-type bugfix --goal "Charge the shipping fee once per order." --done "All regression tests pass" --base-commit HEAD
```

**运行时变更：** 委派表目标与 `tools` 仅限收紧，P1 生效（每次委派读取 Live Config）；任务类型定义不可变。

`task_type` 完整保留在契约、Brief 与审计记录中；非法或缺失类型在创建任务前被拒绝，且不可通过契约修改更改。人工 CLI 调用以运维权限直接入队，不检查 Main Agent 委派表，由 `plugness serve` 执行。

## 5.2 Task Ledger

**Ledger 是任务状态的唯一事实来源。** 谁在做什么、在等什么、已尝试几次，一律以 Ledger 为准。

### 状态流转

```mermaid
stateDiagram-v2
  [*] --> queued
  queued --> claimed
  claimed --> running
  running --> checking
  running --> waiting: 等待输入 / 审批 / 预算
  waiting --> running
  running --> reconcile: 外部写入结果不确定
  reconcile --> running
  running --> cancelling
  cancelling --> cancelled
  checking --> done
  checking --> failed
  done --> [*]
  failed --> [*]
  cancelled --> [*]
```

| 状态 | 含义 |
|---|---|
| `queued` | 等待分配 |
| `claimed` | 已被分配器认领（lease 开始计时） |
| `running` | Agent 正在执行 |
| `checking` | 上报完成后正在执行 Output Check，或已通过检查并等待验收 |
| `waiting` | 等待审批、输入、预算或暂停（如 `waiting(approval)`） |
| `reconcile` | 正在核对 Connector 写入是否已实际生效 |
| `cancelling` | 已发出取消请求，尚未确认宿主进程退出 |
| `done` / `failed` / `cancelled` | 终态 |

### 规则

- **Agent 不能直接修改状态。** Agent 只能调用 `plugness_report_done` 上报完成，`checking` 到 `done`/`failed` 由 Plugness 按检查结果迁移。
- 所有状态迁移均在事务中执行，非法迁移报 `PLG-9058` 拒绝。
- 状态机定义固化在 Plugness 内核中，不可篡改。

### 查询

```sh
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

Agent 通过 `plugness_status` 仅可查询自身任务及其委派的子任务。

**运行时变更：** 状态机不可变；行数据仅由 Plugness 按迁移规则更新。

## 5.3 Output Check

**Output Check 校验结果是否满足完成条件**，格式由 JSON Schema 判定，功能由检查命令退出码判定。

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

Check 声明分为检查项与重试控制两组：

- 检查项
  - `schema`：完成报告的 JSON Schema。
  - `commands[]`（默认 `[]`）：功能检查命令，每项含 `id`、`run`、`cwd`（默认 `.`）、`ok_exit`（默认 `[0]`）与 `timeout`（默认 `5m`）。
  - `extensions`（默认 `[]`）：挂载 `type: check` 类型的 Extension。
- 重试与验收控制
  - `retries`（默认 `2`）：失败时允许要求返工的最大次数。
  - `no_progress`：通过 `same_call`（默认 `3`，重复相同调用上限）与 `idle_turns`（默认 `4`，无 diff 变化 turn 上限）检测无进展中止。
  - `auto_accept`（默认 `false`）：为 `true` 时通过检查即自动验收。

### 运行行为

- 检查命令由 Plugness 在 Agent 的 Workcell 内带固定超时执行，不受 Agent 自称“测试通过”影响。
- 失败时附详情退回返工，耗尽 `retries` 后转为 `failed`。
- **无进展检测**：重复相同调用或 diff 停滞的 Agent 直接中止，防止费用悄悄流失。
- 在审查 Schema 中保留 `unchecked_items`，便于 Main Agent 掌握检查覆盖边界。

**运行时变更：** 完成条件与检查命令不可变；`retries` 与 `no_progress` 仅限收紧，P1（下一次检查）生效。

## 5.4 结果验收

**通过 Output Check 与验收结果是两回事。** Check 检验格式与功能门槛，结果是否契合目标由 Main Agent 通过 `plugness_accept` 拍板。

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
| 条件变更后送达的旧契约结果 | 标记 `stale: true`，不自动合并并拒绝验收（`stale_attempt`） |
| 发出取消请求后送达的结果 | 标记 `late: true`，不自动合并 |
| 产物版本发生变化 | 拒绝验收（`artifact_version_mismatch`） |

### 要求修改

```text
plugness_request_changes(shop-412, mode: add, changes: {done_criteria: ["Add a regression test for 3+ items"]})
→ {contract_version: 3}
```

- `mode: add` 追加条件，`mode: replace` 替换条件。
- 每次修改使契约版本号加 1，旧版本产出自动变为 `stale`。
- 修改请求同样不得超越委派者自身权限。

CLI 中通过以下四条命令执行收集、验收、修改与取消（`ATTEMPT` 来自 `task collect` 返回的 `attempt_id`，尚无尝试时返回 `no_attempt`）：

```sh
# 1. 收集提交物与检查结果
plugness task collect TASK

# 2. 验收结果
plugness task accept TASK --attempt ATTEMPT --rationale "回归测试通过"

# 3. 请求修改契约条件
plugness task changes TASK --mode add --changes '{"done_criteria":["Add regression test"]}'

# 4. 请求取消任务
plugness task cancel TASK
```

`auto_accept: true` 通过 Check 即转入 `done`，仅用于无需复核的机械任务。`plugness_cancel` 先进入 `cancelling`，确认宿主退出后才转为 `cancelled`，且不删除 Workcell。

## 5.5 Artifact Store

**Artifact Store 以对象形式持久化产物与长期文档**（Workcell diff、报告、检查日志），文件改动始终命名为 `workcell.diff`。

- 键名规范为 `{domain}/{task_id}/{name}`，不合规报 `PLG-9069` 拒绝。
- **写一次即不可覆盖**（覆盖报 `PLG-9071`），保障已验收产物不被篡改。
- 写入记录校验和并在读取时核对，不一致报 `PLG-9070` 拒绝返回。
- 上传由 Plugness 交付阶段执行而非 Agent，仅保存通过 Output Shield 的产物。
- 默认本地目录，可通过 `Project.backends.artifact` 接入对象存储适配器。

**运行时变更：** 不可变。

## 5.6 Working Context

**Working Context 是模型当前可见的上下文窗口。** 溢出时宿主会做概率性压缩，无法保证哪段内容留存。

Plugness 将不可丢失的信息保存在上下文之外（Brief、Ledger、Live Config），发生压缩后自动**重新注入固定区块**，包含渲染好的 Boot Brief、Ledger 当前状态与契约摘要，以及 `control.steer` 中正在生效的 Steering 指令。

```text
# 日志示例（仅用于展示格式）
[core] reinjected fixed block: brief, ledger summary, directive rev 12
```

关键约束请通过 Brief 或 Steering 传入，而不要仅靠口头对话。

**运行时变更：** 压缩策略不可变；重注入区块中的 Steering 遵循 Agent Control（P2）。

## 5.7 Session Volume

**Session Volume 保存单个会话的记录与工作文件**，使中断会话可以继续。

- 恢复始终依据 **Ledger 中记录的会话 ID**，切勿从记忆或日志拼凑。
- 每阶段结束在 Workcell 留下 git commit，断点清晰。
- 宿主 SDK 会话文件存放在 Plugness 指定的会话专属目录中。
- 无会话 ID 的 `queued` 任务报 `PLG-9066`，Blueprint 哈希变化报 `PLG-9067`，均拒绝恢复。

```sh
plugness ledger show shop-412        # 查看保存的会话 ID
plugness run --resume s-impl-0412     # 从之前的对话和 Workcell 继续
```

此命令与恢复暂停会话的 `plugness control resume` 不同，完整流程见 [8.6 从中断中继续](08-audit-and-recover.md#86-从中断中继续)。

**运行时变更：** 不可变。

## 5.8 Shared Workspace

**Shared Workspace 是供多个 Agent 共同读取的文件空间**，适合汇总多路调研结果撰写报告等场景。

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

该区域按 Domain 划分，会话启动时自动创建缺失目录：

```text
shared/weekly/<domain>/common/            共同读取的资料，由人工放入
shared/weekly/<domain>/agents/<名称>/     仅该 Agent 写入的目录，名称为 write_subdir
shared/weekly/<domain>/notes/log.md       共享笔记，每行一个 JSON 条目
```

Agent 在文件工具中直接使用这些路径（Workcell 或容器内相同），Shell 命令看不到该区域。

`spec.shared` 包含三个字段：

- `path`：共享区域根路径。
- `write_subdir`：允许该 Agent 写入的子目录名称（默认 Blueprint 名称，`fence.fs: read_only` 不可写）。
- `notes`：单段路径名的共享笔记文件，配置后自动挂载 `plugness_note_append`。

### 规则

- **公共区域对所有 Agent 只读**，各 Agent 仅写自身子目录，避免写入冲突。
- **共享笔记仅支持追加**并按哈希链串联，检测到断链时该 Agent 后续调用以 `PLG-9073` 拒绝。
- 其他 Agent 写入的内容视作数据，读取时经过 Input Shield。
- 内容随时可能更新，Agent 在下次读取时即可看到。

**运行时变更：** 访问权限不可变；内容属于数据而非配置变更。

---

**上一章：** [第 4 章 连接外部](04-connect-outside.md) | **下一章：** [第 6 章 运维多个 Agent](06-run-many-agents.md) 介绍 Intent Router、Work Dispatcher、Agent Scaler、Agent Link、Agent Hub 与 Budget Guard。
