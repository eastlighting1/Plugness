# 7. 运行时干预

> 语言: [English](../../en/ecosystem/07-intervene-live.md) | [한국어](../../user/ecosystem/07-intervene-live.md) | **简体中文**

本章介绍如何在不停止、不重启会话的情况下动态调整 Agent 的方向、权限与能力等级。

Live Config 承载运行时允许变更的配置覆盖层，变更等级与生效时机分别规定允许方向与生效节点；直接控制会话通过 Agent Control 完成，人工审批与接管则通过 Human Attach 进行。

## 7.1 Live Config

**Live Config 是专门承载运行时可变项的变更存储。** 会话启动时的快照保持不变，受控变更以覆盖层叠加其上。

### 命令

```sh
plugness live get --scope domain --id shop
plugness live set "Egress/research-net:spec.allow" '["dart.fss.or.kr"]' --scope domain --id strategy
plugness live set "Check/code-check:spec.retries" 0 --scope session --id s-impl-0412
plugness live history --scope domain --id shop
```

使用 Live Config 命令遵循四条规则：

- **键名格式**：`<Kind>/<名称>:spec.<键路径>`（如 `Egress/research-net:spec.allow`、`Policy/migrator-policy:spec.rules`、`Budget/devassist-budget:spec.limits.day_usd`）；Agent Control 保留键为 `control.stop`、`control.pause`、`control.steer`、`control.class`。
- **值格式**：采用 JSON 格式，字符串需带引号（如 `'"300"'`）。
- **作用域**：`--scope domain --id <domain>` 或 `--scope session --id <session>`，同键冲突时会话级优先。
- **需审批放宽**：发起请求后会输出审批 ID，经 `plugness approve <请求 ID>` 批准后自动应用，无需重跑命令。

在库中调用 `plugness.live.set({...})` 与 `plugness.live.get({...})`。

### 存储与记录

Live Config 状态存放在 `.plugness/live/` 下三个位置（请勿纳入 Git）：

- `.plugness/live/domain/<domain>.yaml`：Domain 级覆盖值
- `.plugness/live/session/<session>.yaml`：会话级覆盖值
- `.plugness/live/history.jsonl`：全部变更历史（仅追加）

每接受一次变更，**revision** 全局递增 1 且永不复用，变更历史与 Action Trail（`config_change`）同步落盘。写入使用跨进程锁与原子重命名，2 秒内拿锁失败报 `PLG-9047`，替换失败报 `PLG-9048`。

### 判定如何读取 Live Config

Plugness 不依赖文件监听，而是**每次判定直接读取**。单次判定绑定唯一 revision 并记入日志，保证同 revision 同输入结果一致。Live 文件损坏时该作用域所有判定报 `PLG-9004` 拒绝，下次启动可从完整历史重建。

### 会被拒绝的变更

不合规请求立即拒绝且不消耗 revision：

- `PLG-9044`：修改不可变项或未定义等级的项
- `PLG-9045`：放宽至比启动基线更宽松（`relaxation_beyond_start`）
- `PLG-9046`：`--approval` 审批 ID 不存在、已使用或与本次变更不匹配
- `PLG-9050`：目标会话已结束

## 7.2 变更等级

每个配置项归属 Schema 固化的四个等级之一（完整列表见 [附录 A](09-appendix.md#a-运行时变更总表)）：

- **不可变**：会话期间不可修改，仅下一次会话生效（Blueprint 工具/Fence/指令、Brief、Domain、Workcell、Connector Schema、Knowledge）。
- **仅限收紧**：向更严方向立即生效且允许回退到启动值，绝不允许比启动值更宽松（Policy 规则、Egress 白名单、Shield 规则、`web: on → off`、委派表、Link、`max_turns`、Check 重试次数）。
- **需审批**：放宽方向须附 Human Attach 审批记录（Class 模型/`effort`、Budget 上限）。
- **自由**：与安全边界无关、双向可调（路由表、告警阈值、缓存 TTL、分配与扩缩容参数、审批超时、密钥轮换）。

### 仅限收紧项的计算方式

Plugness 同时评估启动值与 Live 值，确保结果不比启动值宽松：

- 白名单集合取 `启动值 ∩ Live 值`，拒绝模式列表取 `启动值 ∪ Live 值`。
- 上限取 `min(启动值, Live 值)`，下限取 `max(启动值, Live 值)`。
- 策略规则并行评估启动与 Live 策略并取更严者（`deny > ask > allow`）。

例如启动策略将预发迁移设为 `ask` 时，Live 可收紧为 `deny` 或回退为 `ask`，但绝不可改为 `allow`；回退同样记录操作人。

## 7.3 生效时机

| 时机 | 含义 | 典型项 |
|---|---|---|
| **P1** 下一次判定 | 自下一次工具判定、代理请求或检查起生效（当前 turn 内亦可生效） | Policy 收紧、Egress 收紧、Shield、委派表、Link、`control.stop`、审批超时、密钥轮换 |
| **P2** 下一个 turn | 当前 turn 结束、发送下一条输入之前生效 | Steering、pause、Class 切换、`max_turns`、Budget 上限 |
| **P3** 下一个周期 | 会话外部组件（分配器、Scaler、Hub、Watch）下一次执行时生效 | 路由表、分配与扩缩容参数、告警阈值、缓存 TTL |
| **P4** 下一次会话 | 从新启动的会话开始生效 | 所有不可变项、比启动值更宽松的修改 |

### 宿主差异

Claude Code 与 Codex 的生效时机一致，仅落实方式不同：P1 层面 Claude Code 由 hook 读取 Live Config，Codex 由 Plugness 直接提供的工具读取；P2 层面 Claude Code 在保持会话时于下一输入前切换模型与 `effort`，Codex 在下一 turn 启动时传入。Steering 在两种宿主均以 `<plugness-directive rev="r">` 前置附加。

> **设计建议。** 数据库迁移、发布等需要重点实时管控的操作，请用 Command Connector 代替 Shell 暴露，使命令与参数形态固化在配置中。

### Turn 循环

Plugness 在每个 turn 先读取 Live Config 应用 P2 变更，turn 内逐次判定落实 P1，结束后更新 Budget Guard 并在上报完成时运行 Output Check。

```mermaid
flowchart TD
  R["读取 Live Config (revision r)"] --> C{"r > 上次已应用 revision?"}
  C -->|"是"| D["计算 P2 项变更差量并按变更等级校验"]
  D --> A["应用到宿主并在 Action Trail 写入 config_applied(r)"]
  C -->|"否"| I["组装下一条输入 (用户输入 + 生效中的 Steering)"]
  A --> I
  I --> T["执行 turn (每次判定实时读取 Live Config: P1)"]
  T --> B["turn 结束后按用量更新 Budget Guard"]
  B --> O{"收到完成上报?"}
  O -->|"是"| OC["执行 Output Check"]
  O -->|"否"| R
```

## 7.4 Agent Control

**Agent Control 是干预运行中 Agent 的五个固定命令**，也是修改 Live Config 的主入口。

| 命令 | 效果 | 生效 |
|---|---|---|
| `stop` | 拒绝后续所有工具判定并终止会话 | P1 |
| `pause` | 不启动下一 turn，任务进入 `waiting(paused)` | P2 |
| `resume` | 解除暂停状态 | P2 |
| `steer` | 将指令前置拼接到下一条输入并加入压缩重注入区块 | P2 |
| `change-class` | 切换 Class（升级需审批） | P2 |

```sh
plugness control stop s-mig-07
plugness control pause s-mig-07
plugness control resume s-mig-07
plugness control steer s-lead "金额字段保持使用 Decimal"
plugness control change-class s-mig-11 worker-strong
```

### Steering

Steering **不会修改 Brief**，而是作为独立区块附加；更改目标本身需启动新会话。若 Agent 在读到指令前完成工作，会在交付前多走一个 turn 读取指令（`max_turns` 用尽则直接结束）。单条上限 4096 字节、单会话最多 8 条生效指令，超限报 `PLG-9068`。

撤回指令时在 `resume` 中传入指令 ID（不存在报 `PLG-9040`）：

```sh
plugness control resume s-lead --clear-steer steer-3
```

Main 可将指令反映到后续新建的 Brief；如需作用于已在运行的 Sub-agent，请单独向其会话发送。

### 处理顺序

控制命令按四步严格执行，任一步失败则不生效：

1. 校验签发者权限（未授权报 `PLG-9039`）
2. 向 Action Trail 写入 `control`
3. 写入会话级 Live Config（`config_change`）
4. 应用到目标会话

### 配置

```yaml
# plugness.yaml（节选）
spec:
  control:
    allow: [stop, pause, resume, steer, change-class]
    issuers: [operator, main_agent]
    stop_grace: 30s
```

`allow` 默认允许全部五个命令；`issuers` 默认 `[operator]`（加入 `main_agent` 允许 Main 用 `plugness_control` 控制 Sub-agent）；`stop_grace`（默认 `10s`）为 `stop` 后强杀宽限时间。非法命令报 `PLG-9038`，当前状态不允许的命令报 `PLG-9040`。

### 库调用

```ts
const session = plugness.session("s-mig-07");
await session.control.steer("金额字段保持使用 Decimal");
await session.control.changeClass("worker-strong");
await session.control.pause();
```

## 7.5 Human Attach

**Human Attach 是人工介入运行中任务以执行确认、审批与接管的通道。**

需要审批的场景来自六个来源：

- Policy 判定为 `ask`
- Input Shield 触发 `on_flag: ask`
- 通过 `change-class` 升级 Class
- 上调 Budget 上限
- Intent Router 无法匹配 Blueprint（`human_review`）
- 结果不确定的 Connector 写入核对（`reconcile`）

```mermaid
sequenceDiagram
  participant Agent
  participant Plugness
  participant Human as 运维人员
  Agent->>Plugness: 发起需要审批的调用
  Plugness->>Plugness: 任务转入 waiting(approval)
  Plugness->>Human: 发送通知 (stdout, file, webhook)
  alt 超时前批准
    Human->>Plugness: plugness approve (记录理由)
    Plugness->>Agent: 原样执行暂停的调用
  else 超时前拒绝或超时 (PLG-9014)
    Human-->>Plugness: plugness deny (或等待超时)
    Plugness->>Agent: 将拒绝理由作为工具结果返回
  end
```

### 审批操作

```sh
plugness approve --list
plugness approve apr-15 --reason "已核实错发照片，退款 39,000 韩元"
plugness deny apr-16
```

```text
apr-15  support@cs  orders.issue_refund {amount: 39000, order_id: ORD-20261203}  rule refund-policy/refund-needs-human  expires in 9m
```

等待期间 Agent 暂停于该调用并处于 `waiting(approval)`；批准后原样执行，拒绝则将理由返回给模型（两种宿主一致）。列表参数已遮盖机密，`retention.payload: hash_only` 时不显示参数。

`notify: webhook` 向 `notify_target` POST JSON，`stdout` 输出至终端。**超时一律以 `PLG-9014` 拒绝**，绝不自动放行。所有裁决记入 Action Trail；无权审批报 `PLG-9043`，运维操作缺令牌报 `PLG-9049`，Agent 无审批工具，不存在或已裁决请求分别报 `PLG-9041` 与 `PLG-9042`。

### 配置

```yaml
# plugness.yaml（节选）
spec:
  approvals:
    timeout: 10m
    grant_ttl: 10m
    notify: webhook
    notify_target: https://chat.internal.example/hooks/cs-approvals
```

`timeout`（默认 `15m`）为自由变更、P1 生效；`grant_ttl`（默认 `10m`，自由、P1）用于需重放调用的宿主，对当前两种宿主无影响；`notify`（默认 `stdout`，可选 `file`/`webhook`）与 `notify_target` 均不可变。

### 在库中处理审批

```ts
const session = await plugness.run({
  blueprint: "support-agent",
  brief_file: "tasks/ticket-8812.yaml",
  host: "claude",
  onApproval: async (request) => {
    // request: requestId, tool, command, summary, expires
    if (await askHumanInChat(request.summary)) await request.allow();
    else await request.deny("客服人员已拒绝");
  },
});
```

---

**上一章：** [第 6 章 运维多个 Agent](06-run-many-agents.md) | **下一章：** [第 8 章 记录·审计·恢复](08-audit-and-recover.md) 介绍 Action Trail、Run Fingerprint、运行时配置查询、故障排查顺序与恢复。
