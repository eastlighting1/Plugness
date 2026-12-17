# 8. 记录·审计·恢复

> 语言: [English](../../en/ecosystem/08-audit-and-recover.md) | [한국어](../../user/ecosystem/08-audit-and-recover.md) | **简体中文**

本章介绍如何举证历史行为、定位失败原因，以及在进程中断后安全接续工作。

Action Trail 与 Run Fingerprint 证明运行历史与配置完整性，运行时快照查询与故障排查顺序可快速隔离根因，保留策略与中断恢复流程则保障合规与容错能力。

## 8.1 Action Trail

**Action Trail 是记录所有主体行为的仅追加审计日志**，是合规审计与故障恢复的根本依据。

### 记录原则

Action Trail 遵循四项硬性原则：

1. **先记录，后执行。** 所有判定与行为先落盘 Trail 再执行，写入失败以 `PLG-9005` 拒绝执行。
2. **仅允许追加。** 已写入记录不可修改或删除。
3. **哈希链串联。** 每条记录包含前一条记录的哈希，篡改或删减中间记录会导致断链。
4. **按 Domain 隔离。** 所有记录均绑定 Domain ID。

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

会话中的每类关键事件均以结构化记录写入 Trail（默认不存输入原文，仅保留哈希与脱敏值）：

- **判定与外部通信**
  - 判定记录：Domain、会话、角色、宿主、工具、输入哈希、快照 ID、Live revision、命中规则、扩展返回、判定结果与原因。
  - 写入与网络：Connector 写入的 `write_intent` 与 `write_result`，以及所有放行与拒绝的外部 Egress 请求。
- **配置、控制与协作**
  - 配置变更：`config_change`（revision、作用域、键、变更前后哈希、审批 ID）与 `config_applied`（会话已应用的 Live revision）。
  - 控制、审批与委派：`control` 命令与签发者、审批请求/裁决/理由/审批人、委派契约与 Intent Router 路由依据。

### 完整性校验

```sh
plugness trail verify --domain payments
```

```text
trail payments: 49 records, seq 1..49, head sha256:77eb6b67c0f3f56d992324c233f99cd5b112173f893e5f32679d6686447a8bd7
chain: ok
```

检测到断链会报 `PLG-9037`。由于链条本身无法发现整库重写式篡改，应定期将 head 哈希同步至外部系统，并用 `--head` 核对：

```sh
plugness trail verify --domain payments --head sha256:77eb6b67…8bd7
```

切勿手动修补损坏记录以通过校验，请先封存原始证据再恢复；如需防篡改（WORM）存储，可通过 `Project.backends.trail` 接入适配器。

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

查询时必须通过 `--domain` 指定目标 Domain，并可配合 `--task`、`--session`、`--type`、`--from-seq` 与 `--limit` 筛选。

`trail replay` 根据快照 ID、Live revision 与输入重算判定并与日志比对。仅当 `retention.payload: full` 时可做完整重算（`full`）；其余模式下仅核对规则 ID 与输入哈希（`digest_only`），并将每条标为 `skipped`。

**运行时变更：** 不可变。

## 8.2 Run Fingerprint

**Run Fingerprint 是复现单次会话所需的全量输入指纹**，在每个会话启动时计算并记录。

Fingerprint 汇总决定运行环境的全部要素：

- **运行器与配置**：Plugness 版本（如 `0.1.0`）、宿主 SDK/CLI 版本（如 `codex 0.175.2`）、Blueprint 哈希、合并配置哈希、Extension `code_sha256` 哈希及启动时的 Live Config revision。
- **任务与外部依赖**：Brief 指纹、Workcell 模式、Knowledge 索引版本、Budget 单价表版本与外部扫描器版本。

无法计算 Fingerprint 时以 `PLG-9060` 拒绝启动，任务留在 `queued`。相同 Fingerprint 代表相同边界与输入，不代表模型输出一致；运行期修改启动值（Domain、Blueprint、Brief、Workcell 路径、基线提交、索引版本、快照 ID）报 `PLG-9023` 拒绝。

## 8.3 查询运行时配置

审计中若要回答“当时允许这个 Agent 做什么”，必须查看**运行当时绑定的快照**而非当前配置：

```sh
plugness trail query --domain payments --type session_start     # 查看会话的快照 ID
plugness read run_config --snapshot sha256:aa19…3e07
plugness read effective_config --role settlement --snapshot sha256:aa19…3e07
plugness live history --scope domain --id payments
```

`run_config` 返回该快照下运行的会话列表（`runs`）与最近一次会话的 Fingerprint、起始 Live revision、Workcell 和宿主；`effective_config --snapshot` 返回当时合并配置，不受事后修改 YAML 影响。Live 变更用 `live history` 查看，单条判定原因用 `explain` 查询：

```sh
plugness explain --rule refund-needs-human --session s-support-0412
```

## 8.4 故障排查顺序

一条规则未按预期触发，原因无外乎三种：**目标不同**、**条件不匹配**或**能力不可用**。按以下七步依次排查，可迅速区分是 YAML 配置问题还是 Agent 行为问题：

```sh
# 1. 查看任务状态、等待原因与尝试历史
plugness ledger show TASK

# 2. 查询判定与行为时序及命中的规则
plugness trail query --domain D --task TASK

# 3. 校验 Action Trail 哈希链完整性
plugness trail verify --domain D

# 4. 解释某条规则为何命中或未命中
plugness explain --rule RULE --session S

# 5. 查询错误码成因与修复方案
plugness explain PLG-nnnn

# 6. 查看当时应用的快照配置与运行状态
plugness read run_config --snapshot ID

# 7. 检查构建信息、工具、宿主状态与最近 Trail 写入健康度
plugness doctor --json
```

### 常见情形处置

| 情形 | 处置方式 |
|---|---|
| `waiting(budget_exhausted)` | 提高预算上限并批准后继续执行 |
| `queued` 且带有 `host_lost` 或 `lease_lost` | 进程终止或休眠过久；由 `serve` 自动重跑，或用 `plugness run --resume SESSION` 继续 |
| `waiting(approval)` | 核对请求 ID 与事由后执行 `approve` 或 `deny` |
| `reconcile` | 凭原幂等键与状态接口核实（**切勿换新键重发**） |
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

保留策略在 `spec.retention` 中配置四项：`trail`（默认 `365d`）、`ledger`（默认 `365d`）、`sessions`（默认 `30d`）与 `payload`（默认 `redacted` 脱敏，可选 `full` 原文或 `hash_only` 仅哈希）。

若受合规要求约束请按要求配置；`payload: full` 可能包含敏感数据，仅在必要时开启。

## 8.6 从中断中继续

### 恢复会话

```sh
plugness ledger show orm-mig.11      # 查看会话 ID 与状态
plugness run --resume s-mig-11       # 从之前的对话和 Workcell 继续
```

`plugness serve` 会自动重跑中断任务，无需此命令；仅用于 `plugness run` 启动的任务中断时（可用 `--timeout` 指定时限）。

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

`run` 启动时会回队并接续断开的会话（旧进程仍在运行则报 `resume_not_queued`）。恢复只能使用 **Ledger 中保存的会话 ID**：无会话 ID 的 `queued` 任务报 `PLG-9066`，Blueprint 哈希变化报 `PLG-9067`（请发起新尝试）。

新尝试在同一 Workcell 接续之前对话（若宿主不支持接续，则基于 Brief 与 Ledger 摘要开启新对话），通过 compare-and-set 更新 Handle 映射，并在存在不确定外部写入时进入 `reconcile` 核对。

### Main Agent 异常退出时

子任务状态保留在 Ledger 中，恢复后的 Main 可通过 `plugness_status` 重新查看。在等待人工审批或其他 Agent 回答时崩溃的任务会变为 `failed(host_lost)`。旧 Main 延迟到达的请求因 epoch 不一致报 `PLG-9059` 拒绝。

### 守护进程与存储

守护进程启动时最先执行恢复，失败则报 `PLG-9065` 拒绝启动。崩溃残留的 Knowledge 版本锁定会被保守保留。切勿手动删除使用中的快照、Workcell、SQLite 数据库或锁文件，应交由保留策略清理；Workcell 仅在 diff 存入 Artifact Store 后删除（保存失败报 `PLG-9063` 并保留现场）。

---

**上一章：** [第 7 章 运行时干预](07-intervene-live.md) | **下一章：** [附录](09-appendix.md) 提供运行时变更等级总表、常见错误码、Agent 工具列表与文件布局速查。
