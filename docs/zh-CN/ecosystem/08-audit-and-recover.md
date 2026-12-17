# 8. 记录·审计·恢复

> 语言: [English](../../en/ecosystem/08-audit-and-recover.md) | [한국어](../../user/ecosystem/08-audit-and-recover.md) | **简体中文**

本章介绍如何举证历史行为、定位失败原因，以及在进程中断后安全接续工作。

审计与恢复中的核心问题由六项能力分别回答：[Action Trail](#81-action-trail) 证明谁在何时做了什么、得到了什么判定以及记录是否被篡改，[Run Fingerprint](#82-run-fingerprint) 锁定那次运行究竟基于哪一套精确配置，[查询运行时配置](#83-查询运行时配置) 用于还原当时生效的配置与 Live 变更，[故障排查顺序](#84-故障排查顺序) 帮助区分失败源于配置问题还是 Agent 问题，[保留期限](#85-保留期限) 规定各类记录的留存时长与形态，而 [从中断中继续](#86-从中断中继续) 说明进程崩溃后如何安全恢复。

## 8.1 Action Trail

**Action Trail 是记录所有主体行为的仅追加审计日志**，是合规审计与故障恢复的根本依据。

### 记录原则

Action Trail 遵循四项硬性原则：一是**先记录，后执行**，所有判定与行为必须先落盘 Trail 再执行，写入 Trail 失败则直接拒绝执行（PLG-9005）；二是**仅允许追加**，已写入的记录不可修改、不可删除；三是**哈希链串联**，每条记录都包含前一条记录的哈希，篡改或删减中间任意记录都会导致断链；四是所有记录均绑定 Domain ID。

```mermaid
flowchart LR
  Act["产生判定或行为"] --> Wr["先写入 Action Trail"]
  Wr -->|"写入失败"| Stop["拒绝执行 (PLG-9005)"]
  Wr -->|"写入成功"| Exec["执行行为"]
  Wr --> R1["记录 seq 1 (prev: genesis)"]
  R1 --> R2["记录 seq 2 (prev: hash 1)"]
  R2 --> RN["记录 seq N (head 哈希)"]
  RN -.->|"定期比对 (--head)"| Ext["外部审计系统 (留存的 head)"]
```

### 记录内容

会话中的每类关键事件都以结构化记录写入 Trail。判定记录包含 Domain、会话、角色、宿主、工具、输入哈希、快照 ID、Live revision、命中规则、扩展返回、判定结果与原因。配置变更与生效分别记录为 `config_change`（revision、作用域、键、变更前后哈希、审批 ID）和 `config_applied`（会话已应用的 Live revision）。此外，Agent Control 命令与签发者记为 `control`，审批请求、裁决、理由与审批人记为审批记录，委派契约与 Intent Router 路由依据记为委派记录，Connector 写入意图与执行结果记为 `write_intent` 与 `write_result`，所有放行与拒绝的外部网络请求也会记入 Egress 请求记录。默认不保存输入原文，仅保留哈希与脱敏值（见 [8.5](#85-保留期限)）。

### 完整性校验

```sh
plugness trail verify --domain payments
```

```text
trail payments: 49 records, seq 1..49, head sha256:77eb6b67c0f3f56d992324c233f99cd5b112173f893e5f32679d6686447a8bd7
chain: ok
```

检测到断链会报 PLG-9037（`TRAIL_CHAIN_BROKEN`）。由于仅凭链条本身无法发现整库重写式篡改，因此需要**与外部留存的 head 锚点比对**：定期将 head 哈希同步到工单或审计平台等外部系统，校验时通过 `--head` 进行核对：

```sh
plugness trail verify --domain payments --head sha256:77eb6b67…8bd7
```

切勿通过手动修补损坏记录来“通过校验”，应先封存原始证据再执行恢复。如需防篡改存储（WORM），可通过 `Project.backends.trail` 接入对应适配器。

### 查询与回放

```sh
plugness trail query --domain payments --task sup-77120 --limit 50
plugness trail query --domain payments --session s-settle-0921 --type control
plugness trail replay s-settle-0921
```

```text
seq 14  2026-12-16T11:43:10.622Z  decision           Write   ask        live_rev 0  rule rules/edit
seq 15  2026-12-16T11:43:10.665Z  approval_request   apr-15  requested  live_rev 0  Review Write request: rule:rules/edit
seq 16  2026-12-16T11:43:10.668Z  state_transition   running → waiting  live_rev 0  approval
seq 17  2026-12-16T11:43:35.733Z  approval_decision  apr-15  timeout    live_rev 0  by plugness
```

查询时必须通过 `--domain` 指定目标 Domain，并可配合 `--task` 或 `--session` 按任务或会话筛选、用 `--type` 过滤记录类型，以及通过 `--from-seq` 和 `--limit` 控制序号范围与条数。

`trail replay` 会依据记录中的快照 ID、Live revision 与输入重新计算该会话的所有判定，并与历史记录逐一比对，返回重算条数、差异清单与完整度（`full`·`digest_only`）。仅当 `retention.payload: full` 时才能基于原文做完整重算；其余模式下仅校验规则 ID 与输入哈希的一致性，并将各条判定标为 `skipped` 且附上原因。

**运行时变更：** 不可变。

## 8.2 Run Fingerprint

**Run Fingerprint 是复现单次会话所需的全量输入指纹**，在每个会话启动时计算并记录。

Fingerprint 将决定运行环境的全部要素汇总在一起，包括 Plugness 版本（如 `0.1.0`）、宿主 SDK 与 CLI 版本（如 `codex 0.175.2`）、角色定义的 Blueprint 哈希、默认值·Project·Blueprint·运行参数合并后的配置哈希、所用 Extension 的 `code_sha256` 哈希，以及会话启动时刻的 Live Config revision；同时还囊括 Brief 指纹、Workcell 模式、索引版本、单价表版本与外部扫描器版本。

无法计算 Fingerprint 时系统拒绝启动会话，任务留在 `queued`（PLG-9060）。相同的 Fingerprint 表示“相同的边界与相同的输入”，并不意味着模型输出完全一致。会话启动值（Domain、Blueprint、Brief、Workcell 路径、基线提交、索引版本、快照 ID）在运行期发生变动会直接拒绝（PLG-9023）。

## 8.3 查询运行时配置

审计中若要回答“当时究竟允许这个 Agent 做什么？”，必须查看**运行当时绑定的快照**，而非当前仓库里的最新配置。

```sh
plugness trail query --domain payments --type session_start     # 查看会话的快照 ID
plugness read run_config --snapshot sha256:aa19…3e07
plugness read effective_config --role settlement --snapshot sha256:aa19…3e07
plugness live history --scope domain --id payments
```

`run_config` 返回以该快照运行的会话列表（`runs`），以及最近一次会话的 Fingerprint、启动时的 Live revision、Workcell 和宿主。`effective_config --snapshot` 返回基于该快照的最终合并结果，事后修改 YAML 不会改变此查询结果。Live 变更通过 `live history` 查看 revision、操作人、变更前后值与审批 ID，单条判定的命中原因则通过 `explain` 查询：

```sh
plugness explain --rule refund-needs-human --session s-support-0412
```

## 8.4 故障排查顺序

一条规则没有按预期触发，原因无外乎三种：**目标不同**、**条件不匹配**或**能力不可用**。分清这三类，才能判断是 YAML 配置问题还是 Agent 行为问题。

| 顺序 | 命令 | 排查重点 |
|---|---|---|
| 1 | `plugness ledger show TASK` | 当前状态、等待原因、尝试历史 |
| 2 | `plugness trail query --domain D --task TASK` | 判定与行为时序、命中的规则 |
| 3 | `plugness trail verify --domain D` | 审计记录是否完好 |
| 4 | `plugness explain --rule RULE --session S` | 规则为何命中或未命中 |
| 5 | `plugness explain PLG-nnnn` | 错误码的成因与修复方案 |
| 6 | `plugness read run_config --snapshot ID` | 当时的配置与应用状态 |
| 7 | `plugness doctor --json` | 构建信息、工具、宿主状态与最近 Trail 写入状态 |

### 常见情形处置

| 情形 | 处置方式 |
|---|---|
| `waiting(budget_exhausted)` | 提高预算上限并批准后继续执行 |
| `queued` 且带有 `host_lost` 或 `lease_lost` | 进程已终止，或计算机休眠时间过长。由 `serve` 重新执行，或用 `plugness run --resume SESSION` 继续 |
| `waiting(approval)` | 核对请求 ID 与事由后执行 `approve` 或 `deny` |
| `reconcile` | 凭原幂等键与状态接口核实；**切勿换新键重发** |
| Output Check 失败 | 连同未检查项查看结果，在重试上限内要求修改 |
| `on_unavailable` 拒绝分配 | 属正常行为；修复实测失败的控制，不要降低要求级别 |
| `measured` 为 `failed` 或 `unknown` | 修复失效的控制，切勿降级绕过 |
| 同一安全失败反复出现 | 反复重试不能替代修复故障依赖 |

## 8.5 保留期限

```yaml
# plugness.yaml（节选）
spec:
  retention: {trail: 1825d, ledger: 1825d, sessions: 90d, payload: redacted}
```

保留策略在 `spec.retention` 中通过四个字段配置：`trail`（Action Trail 保留天数，默认 `365d`）、`ledger`（Task Ledger 保留天数，默认 `365d`）、`sessions`（会话记录与工作文件保留天数，默认 `30d`），以及决定输入与结果原文留存形态的 `payload`（默认 `redacted` 脱敏，可选 `full` 原文或 `hash_only` 仅哈希）。

若受监管合规期限约束，请按合规要求配置。`payload: full` 会留存原文，可能包含隐私或敏感数据，仅在确有必要时开启。

## 8.6 从中断中继续

### 恢复会话

```sh
plugness ledger show orm-mig.11      # 查看会话 ID 与状态
plugness run --resume s-mig-11       # 从之前的对话和 Workcell 继续
```

`plugness serve` 会自行重新执行中断的任务，因此不需要此命令。它用于由 `plugness run` 启动的任务发生中断时，并可用 `--timeout` 指定时限。

```mermaid
flowchart TD
  Int["进程中断"] --> Mode{"运行模式"}
  Mode -->|"plugness serve"| Auto["自动放回队列并重新执行"]
  Mode -->|"plugness run"| Cmd["plugness run --resume SESSION"]
  Cmd --> Check{"校验会话 ID 与 Blueprint 哈希"}
  Check -->|"无会话 ID"| E1["拒绝恢复 (PLG-9066)"]
  Check -->|"Blueprint 已变更"| E2["拒绝恢复 (PLG-9067)"]
  Check -->|"校验通过"| Write{"存在结果不确定的外部写入?"}
  Write -->|"是"| Rec["进入 reconcile (通过状态接口核对)"]
  Write -->|"否"| Cont{"宿主能否接续对话?"}
  Cont -->|"能"| Same["在同一 Workcell 接续之前对话"]
  Cont -->|"不能"| Fresh["用 Brief 与 Ledger 摘要开启新对话"]
```

`run` 启动时会查找断开的会话，将任务放回队列并继续；如果之前的进程仍在运行，则以 `resume_not_queued` 拒绝。恢复只能使用 **Ledger 中保存的会话 ID**：没有会话 ID 的 `queued` 任务无法恢复（PLG-9066），重新计算 Blueprint 哈希若不一致也会拒绝恢复（PLG-9067），此时应发起新的尝试。

新的尝试会在同一 Workcell 中接续之前的对话，如果宿主无法接续对话，则用 Brief 和 Ledger 摘要开始新对话。恢复成功后，Handle 映射会通过 compare-and-set 原子指向新会话，若已被其他进程抢先更新则失败。若中断前存在结果不确定的外部写入，任务会进入 `reconcile`，通过声明的状态查询接口核对。

### Main Agent 异常退出时

子任务状态保存在 Ledger 中，不会随之丢失，恢复后的 Main Agent 可通过 `plugness_status` 重新查看名下所有子任务。在等待人工审批或其他 Agent 回答时进程终止的任务会变为 `failed(host_lost)`，因为等待中的调用无法恢复。旧 Main Agent 延迟到达的请求会因 epoch 不一致被拒绝（PLG-9059），避免两个 Main 同时操纵同一任务。

### 守护进程与存储

守护进程启动时最先执行恢复流程，恢复失败则拒绝启动（PLG-9065）。强制终止后残留的 Knowledge 版本锁定会被保守保留。切勿手动删除使用中的快照、Workcell、SQLite 数据库或锁文件，应确认进程退出与归属后交由保留策略自动清理。Workcell 只有在 diff 成功写入 Artifact Store 后才会被清理，保存失败则保留现场（PLG-9063）。
