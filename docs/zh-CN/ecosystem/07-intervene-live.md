# 7. 运行时干预

> 语言: [English](../../en/ecosystem/07-intervene-live.md) | [한국어](../../user/ecosystem/07-intervene-live.md) | **简体中文**

本章介绍如何在不停止、不重启会话的情况下，动态调整 Agent 的方向、权限与能力等级。

运行时干预由五个核心机制组成：[Live Config](#71-live-config) 负责存放允许在运行期间变更的配置覆盖层，[变更等级](#72-变更等级) 定义每个配置项允许变更的方向，[生效时机](#73-生效时机) 说明变更何时起效；针对运行中会话的直接控制通过 [Agent Control](#74-agent-control)（停止、暂停、恢复、追加指令与切换 Class）完成，而人工确认、审批与介入则由 [Human Attach](#75-human-attach) 承载。

## 7.1 Live Config

**Live Config 是专门承载运行时可变项的变更存储。** 会话启动时的快照原封不动，所有受控变更以覆盖层形式叠加其上。

### 命令

```sh
plugness live get --scope domain --id shop
plugness live set "Egress/research-net:spec.allow" '["dart.fss.or.kr"]' --scope domain --id strategy
plugness live set "Check/code-check:spec.retries" 0 --scope session --id s-impl-0412
plugness live history --scope domain --id shop
```

键名采用 `<Kind>/<名称>:spec.<键路径>` 格式，例如 `Egress/research-net:spec.allow`、`Policy/migrator-policy:spec.rules`、`Budget/devassist-budget:spec.limits.day_usd`，供 Agent Control 使用的保留键为 `control.stop`、`control.pause`、`control.steer` 与 `control.class`。值为 JSON 格式，字符串需带双引号（如 `'"300"'`）。作用域支持 `--scope domain --id <domain>` 与 `--scope session --id <session>`，同一键同时存在时会话级优先于 Domain 级。需审批等级的放宽类变更会创建审批请求并输出请求 ID，使用 `plugness approve <请求 ID>` 批准后该值随即应用，无需重新执行命令。

在库中调用 `plugness.live.set({...})` 与 `plugness.live.get({...})`。

### 存储与记录

Live Config 将状态保存在三个位置：Domain 级覆盖值存于 `.plugness/live/domain/<domain>.yaml`，会话级覆盖值存于 `.plugness/live/session/<session>.yaml`，全部变更历史以仅追加方式写入 `.plugness/live/history.jsonl`。请勿将 `.plugness/live/` 纳入 git 版本控制。

每接受一次变更，**revision** 递增 1；整个项目共用一个全局计数器，永不复用。变更历史记录 revision、时间戳、作用域、操作人、各键变更前后值及审批 ID，并同步以 `config_change` 写入 Action Trail。所有写入均采用原子操作（先写临时文件再重命名，配合跨进程锁）；2 秒内获取锁失败报 PLG-9047，替换失败报 PLG-9048。

### 判定如何读取 Live Config

Plugness 不依赖文件监听（file watcher），而是**每次判定时直接读取**。单次判定只使用唯一一个 revision，并将该 revision 记入判定日志，因此同一 revision 与同一输入必然得出相同判定。若 Live 文件损坏（哈希不匹配或解析失败），该作用域下的所有判定一律拒绝（PLG-9004）；只要历史日志完整，下次启动会自动从历史重建。

### 会被拒绝的变更

不合规的变更请求会被拒绝且不消耗 revision。试图修改不可变项或未定义变更等级的项报 PLG-9044；试图放宽至比启动基线更宽松（`relaxation_beyond_start`）报 PLG-9045；通过 `--approval` 传入的审批 ID 不存在、已被使用或属于其他变更的审批报 PLG-9046；目标会话已结束则报 PLG-9050。

## 7.2 变更等级

每个配置项都归属以下四个等级之一，各字段的等级固化在 Schema 中（见 [附录 A](09-appendix.md#a-运行时变更总表)）。

**不可变**项在会话期间不可修改，仅能在下一次会话生效，包括 Blueprint 的工具、Fence 与指令、Brief、Domain、Workcell、Connector Schema 以及 Knowledge。**仅限收紧**项向更严格方向变更可立即生效，也允许回退到启动值，但绝不允许比启动值更宽松，典型项有 Policy 规则、Egress 白名单、Shield 规则、`web: on → off`、委派表、Link、`max_turns` 与 Check 重试次数。**需审批**项向放宽方向变更时必须附带 Human Attach 审批记录，涵盖 Class 的模型与 `effort` 以及 Budget 上限。**自由**项与安全边界无关且双向可调，包括路由表、告警阈值、缓存 TTL、分配与扩缩容参数、审批超时以及密钥值（轮换）。

### 仅限收紧项的计算方式

Plugness 同时持有启动值与 Live 值，因此无论在 Live 中写入什么，最终生效值都不会比启动值更宽松。白名单类集合取 `启动值 ∩ Live 值`，拒绝模式列表取 `启动值 ∪ Live 值`；体积或次数类上限取 `min(启动值, Live 值)`，阈值类下限取 `max(启动值, Live 值)`；判定规则会同时评估启动策略与 Live 策略并取更严者（`deny > ask > allow`）。

例如：启动策略对预发环境迁移设为 `ask`，运行中可通过 Live 收紧为 `deny`，也可再回退回 `ask`，但绝不能改成 `allow`。回退操作同样连同操作人一起记入历史。

## 7.3 生效时机

| 时机 | 含义 | 典型项 |
|---|---|---|
| **P1** 下一次判定 | 自下一次工具判定、代理请求或检查起生效，当前 turn 内即可生效 | Policy 收紧、Egress 收紧、Shield、委派表、Link、`control.stop`、审批超时、密钥轮换 |
| **P2** 下一个 turn | 当前 turn 结束、发送下一条输入之前生效 | Steering、pause、Class 切换、`max_turns`、Budget 上限 |
| **P3** 下一个周期 | 会话外部组件（分配器、Scaler、Hub、Watch）下一次执行时生效 | 路由表、分配与扩缩容参数、告警阈值、缓存 TTL |
| **P4** 下一次会话 | 从新启动的会话开始生效 | 所有不可变项、比启动值更宽松的修改 |

### 宿主差异

Claude Code 与 Codex 两种宿主的生效时机相同，只是生效方式不同。在 P1 层面，Claude Code 由 hook 在每次工具调用时读取 Live Config，而 Codex 由 Plugness 直接提供文件、Shell、网页与 Connector 工具并在每次调用时读取 Live Config。在 P2 层面，Claude Code 保持会话不变，在下一条输入之前切换模型与 effort；Codex 则在启动下一个 turn 时传入新的模型与 effort。在两种宿主中，Steering 都以 `<plugness-directive rev="r">` 区块附加在下一条输入之前。

**设计建议。** 对于需要重点进行运行时控制的操作（数据库迁移、发布），请用 Command Connector 代替 Shell 暴露。要执行的命令和参数形式固定在配置中，因此策略规则更简单，遗漏也会减少。

### Turn 循环

Plugness 在每个 turn 都会先读取 Live Config 并应用 P2 变更，在 turn 内逐次判定时落实 P1，结束后更新 Budget Guard 并在完成上报时执行 Output Check。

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

**Agent Control 是干预运行中 Agent 的五个固定命令**，也是修改 Live Config 的主要入口。

| 命令 | 效果 | 生效 | 示例 |
|---|---|---|---|
| `stop` | 拒绝后续所有工具判定并终止会话 | P1 | `plugness control stop s-mig-07` |
| `pause` | 不再启动下一个 turn，任务进入 `waiting(paused)` | P2 | `plugness control pause s-mig-07` |
| `resume` | 解除暂停状态 | P2 | `plugness control resume s-mig-07` |
| `steer` | 将指令前置拼接到下一条输入，并加入压缩重注入区块 | P2 | `plugness control steer s-lead "金额字段保持使用 Decimal"` |
| `change-class` | 切换 Class；升级需审批 | P2 | `plugness control change-class s-mig-11 worker-strong` |

### Steering

Steering **不会修改 Brief**，而是作为独立区块附加；若要更改任务目标本身，请开启新会话。如果 Agent 在读到指令之前就完成了工作，它会在交付结果之前多运行一个 turn 来读取指令，`max_turns` 已用完时则直接结束。单条指令上限 4096 字节，单个会话最多保留 8 条生效指令，超出报 PLG-9068 拒绝。

撤回指令时可在 `resume` 中指定指令 ID，下一条输入与下一次重注入区块将移除该指令；不存在的 ID 报 PLG-9040。

```sh
plugness control resume s-lead --clear-steer steer-3
```

Main 可以把发给它的指令反映到之后生成的 Brief 中。如需同时应用于已在运行的 Sub-agent，请单独向该会话发送。

### 处理顺序

控制命令严格按四步处理：先校验签发者权限（未授权报 PLG-9039），再向 Action Trail 写入 `control` 记录，随后写入会话级 Live Config（`config_change`），最后应用到目标会话。任一步骤失败则不应用任何变更。

### 配置

```yaml
# plugness.yaml（节选）
spec:
  control:
    allow: [stop, pause, resume, steer, change-class]
    issuers: [operator, main_agent]
    stop_grace: 30s
```

`allow` 定义允许执行的控制命令，默认包含全部五个命令；`issuers` 定义允许签发命令的主体（默认 `[operator]`），加入 `main_agent` 后，Main Agent 可用 `plugness_control` 工具向其名下 Sub-agent 下达命令；`stop_grace`（默认 `10s`）为执行 `stop` 后强杀宿主进程前的宽限时间。五个命令之外的指令报 PLG-9038，当前状态不允许的命令（如对已停止会话执行 `pause`）报 PLG-9040。

### 库调用

```ts
const session = plugness.session("s-mig-07");
await session.control.steer("金额字段保持使用 Decimal");
await session.control.changeClass("worker-strong");
await session.control.pause();
```

## 7.5 Human Attach

**Human Attach 是人工介入运行中任务以执行确认、审批与接管的通道。**

需要审批的场景来自六个来源：Policy 判定为 `ask`（[3.3](03-boundaries.md#33-action-policy)）、Input Shield 触发 `on_flag: ask`（[3.4](03-boundaries.md#34-input-shield)）、通过 `change-class` 升级 Class（[7.4](#74-agent-control)）、上调 Budget 上限（[6.6](06-run-many-agents.md#66-budget-guard)）、Intent Router 无法确定负责 Blueprint（[6.1](06-run-many-agents.md#61-intent-router)），以及结果不确定的 Connector 写入核对（[4.3](04-connect-outside.md#43-private-connector)）。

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

等待审批期间，Agent 会停在该次调用处，任务状态变为 `waiting(approval)`。批准后停住的调用原样执行，拒绝后拒绝理由作为工具结果返回，两种宿主表现一致。列表中显示的参数已遮盖机密值，如果设置 `retention.payload: hash_only` 则不显示参数。

设置 `notify: webhook` 时，每产生一个请求就向 `notify_target` POST 一份 JSON，而 `stdout` 会输出到运行 `run` 或 `serve` 的终端。**超时一律按拒绝处理**（PLG-9014），无人回应的请求绝不会自动放行。批准、拒绝及理由均写入 Action Trail。无审批权限的主体无法做出决定（PLG-9043），运维操作需要运维人员令牌（PLG-9049），Agent 不会获得任何审批工具。不存在的请求报 PLG-9041，已裁决的请求报 PLG-9042。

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

`timeout`（默认 `15m`）控制审批等待超时，运行时为自由变更并在 P1（下一次请求）生效。`grant_ttl`（默认 `10m`，自由，P1）是一次性授权的有效期，用于需要重新尝试已获批调用的宿主，不过目前支持的两种宿主会由调用直接等待审批，因此该值不影响行为。通知方式 `notify`（默认 `stdout`，可选 `file` 或 `webhook`）以及文件路径或 Webhook 地址 `notify_target` 均为不可变。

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
