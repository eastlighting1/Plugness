# 7. 运行时干预

> 语言: [English](../../en/ecosystem/07-intervene-live.md) | [한국어](../../user/ecosystem/07-intervene-live.md) | **简体中文**

本章介绍如何在不停止、不重启会话的情况下，动态调整 Agent 的方向、权限与能力等级。

| 功能 | 职责 |
|---|---|
| [Live Config](#71-live-config) | 存放允许在运行期间变更的配置覆盖层 |
| [变更等级](#72-变更等级) | 定义每个配置项允许变更的方向 |
| [生效时机](#73-生效时机) | 说明变更在何时开始生效 |
| [Agent Control](#74-agent-control) | 停止、暂停、恢复、追加指令与切换 Class |
| [Human Attach](#75-human-attach) | 人工确认、审批与介入 |

## 7.1 Live Config

**Live Config 是专门承载运行时可变项的变更存储。** 会话启动时的快照原封不动，所有受控变更以覆盖层形式叠加其上。

### 命令

```powershell
plugness live get --scope domain --id shop
plugness live set "Egress/research-net:spec.allow" '["dart.fss.or.kr"]' --scope domain --id strategy
plugness live set "Check/code-check:spec.retries" 0 --scope session --id s-impl-0412
plugness live history --scope domain --id shop
```

- **键名**格式为 `<Kind>/<名称>:spec.<键路径>`，例如 `Egress/research-net:spec.allow`、`Policy/migrator-policy:spec.rules`、`Budget/devassist-budget:spec.limits.day_usd`。供 Agent Control 使用的保留键为 `control.stop`、`control.pause`、`control.steer`、`control.class`。
- **值**为 JSON 格式；字符串值需带双引号，例如 `'"300"'`。
- **作用域**为 `--scope domain --id <domain>` 或 `--scope session --id <session>`。同一键同时存在时，会话级优先于 Domain 级。
- 需审批等级的放宽类变更会创建审批请求并输出请求 ID。用 `plugness approve <请求 ID>` 批准后，该值随即应用，无需重新执行命令。

在库中调用 `plugness.live.set({...})` 与 `plugness.live.get({...})`。

### 存储与记录

| 位置 | 内容 |
|---|---|
| `.plugness/live/domain/<domain>.yaml` | Domain 级覆盖值 |
| `.plugness/live/session/<session>.yaml` | 会话级覆盖值 |
| `.plugness/live/history.jsonl` | 全部变更历史（仅追加） |

- 每接受一次变更，**revision** 递增 1；整个项目共用一个全局计数器，永不复用。
- 变更历史记录 revision、时间戳、作用域、操作人、各键变更前后值及审批 ID，并同步以 `config_change` 写入 Action Trail。
- 写入采用原子操作（写临时文件 → 重命名，配合跨进程锁）；2 秒内获取锁失败报 PLG-9047，替换失败报 PLG-9048。
- `.plugness/live/` 不纳入 git 版本控制。

### 判定如何读取 Live Config

- 不依赖文件监听（file watcher），而是**每次判定时直接读取**。
- 单次判定只使用唯一一个 revision，并将该 revision 记入判定日志；同一 revision 与同一输入必然得出相同判定。
- 若 Live 文件损坏（哈希不匹配或解析失败），该作用域下的所有判定一律拒绝（PLG-9004）；只要历史日志完整，下次启动会自动从历史重建。

### 会被拒绝的变更

| 错误码 | 场景 |
|---|---|
| PLG-9044 | 试图修改不可变项或未定义变更等级的项 |
| PLG-9045 | 试图放宽至比启动基线更宽松（`relaxation_beyond_start`） |
| PLG-9046 | 通过 `--approval` 传入的审批 ID 不存在、已被使用，或属于其他变更的审批 |
| PLG-9050 | 目标会话已结束 |

被拒绝的变更不会消耗 revision。

## 7.2 变更等级

每个配置项都归属以下四个等级之一，各字段的等级固化在 Schema 中（见 [附录 A](09-appendix.md#a-运行时变更总表)）。

| 等级 | 含义 | 典型项 |
|---|---|---|
| **不可变** | 会话期间不可修改，仅能在下一次会话生效 | Blueprint 的工具/Fence/指令、Brief、Domain、Workcell、Connector Schema、Knowledge |
| **仅限收紧** | 向更严格方向立即生效；允许回退到启动值；绝不允许比启动值更宽松 | Policy 规则、Egress 白名单、Shield 规则、`web: on → off`、委派表、Link、`max_turns`、Check 重试次数 |
| **需审批** | 向放宽方向变更必须附带 Human Attach 审批记录 | Class 的模型与 `effort`、Budget 上限 |
| **自由** | 双向可调，与安全边界无关 | 路由表、告警阈值、缓存 TTL、分配与扩缩容参数、审批超时、密钥值（轮换） |

### 仅限收紧项的计算方式

Plugness 同时持有启动值与 Live 值，因此无论在 Live 中写入什么，最终生效值都不会比启动值更宽松：

| 值类型 | 实际生效值 |
|---|---|
| 集合（白名单） | 启动值 ∩ Live 值 |
| 拒绝模式列表 | 启动值 ∪ Live 值 |
| 上限（体积、次数） | min(启动值, Live 值) |
| 下限（阈值） | max(启动值, Live 值) |
| 判定规则 | 同时评估启动策略与 Live 策略，取更严者（`deny > ask > allow`） |

例如：启动策略对预发环境迁移设为 `ask`，运行中可通过 Live 收紧为 `deny`，也可再回退回 `ask`，但绝不能改成 `allow`。回退操作同样连同操作人一起记入历史。

## 7.3 生效时机

| 时机 | 含义 | 典型项 |
|---|---|---|
| **P1** 下一次判定 | 自下一次工具判定、代理请求或检查起生效，当前 turn 内即可生效 | Policy 收紧、Egress 收紧、Shield、委派表、Link、`control.stop`、审批超时、密钥轮换 |
| **P2** 下一个 turn | 当前 turn 结束、发送下一条输入之前生效 | Steering、pause、Class 切换、`max_turns`、Budget 上限 |
| **P3** 下一个周期 | 会话外部组件（分配器、Scaler、Hub、Watch）下一次执行时生效 | 路由表、分配与扩缩容参数、告警阈值、缓存 TTL |
| **P4** 下一次会话 | 从新启动的会话开始生效 | 所有不可变项、比启动值更宽松的修改 |

### 宿主差异

两种宿主的生效时机相同，只是生效方式不同。

| | Claude Code | Codex |
|---|---|---|
| P1 | hook 在每次工具调用时读取 Live Config | Plugness 直接提供文件、Shell、网页与 Connector 工具，并在每次调用时读取 Live Config |
| P2 | 保持会话，在下一条输入之前切换模型与 effort | 启动下一个 turn 时传入新的模型与 effort |

在两种宿主中，Steering 都以 `<plugness-directive rev="r">` 区块附加在下一条输入之前。

**设计建议。** 对于需要重点进行运行时控制的操作（数据库迁移、发布），请用 Command Connector 代替 Shell 暴露。要执行的命令和参数形式固定在配置中，因此策略规则更简单，遗漏也会减少。

### Turn 循环

Plugness 在每个 turn 按以下顺序执行：

```text
1. 读取 Live Config（revision r）
2. 若 r 大于上次已应用 revision，计算 P2 项的变更差量
3. 按变更等级规则校验差量
4. 将变更应用到宿主
5. 向 Action Trail 写入 config_applied(r)
6. 组装下一条输入 = 用户输入 + 生效中的 Steering
7. 执行 turn（turn 内的每次判定都会实时读取 Live Config：P1）
8. turn 结束后按用量更新 Budget Guard
9. 若收到完成上报，执行 Output Check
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

- Steering **不会修改 Brief**，而是作为独立区块附加；若要更改任务目标本身，请开启新会话。
- 如果 Agent 在读到指令之前就完成了工作，它会在交付结果之前多运行一个 turn 来读取指令。`max_turns` 已用完时则直接结束。
- 单条指令上限 4096 字节，单个会话最多保留 8 条生效指令，超出报 PLG-9068 拒绝。
- 撤回指令时可在 `resume` 中指定指令 ID，下一条输入与下一次重注入区块将移除该指令；不存在的 ID 报 PLG-9040。

```powershell
plugness control resume s-lead --clear-steer steer-3
```

- Main 可以把发给它的指令反映到之后生成的 Brief 中。如需同时应用于已在运行的 Sub-agent，请单独向该会话发送。

### 处理顺序

控制命令严格按以下顺序处理，任一步骤失败则不应用任何变更：

1. 校验签发者权限（未授权报 PLG-9039）
2. 向 Action Trail 写入 `control` 记录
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

| 字段 | 默认值 | 含义 |
|---|---|---|
| `allow` | 全部五个命令 | 允许执行的控制命令 |
| `issuers` | `[operator]` | 允许签发命令的主体；加入 `main_agent` 后，Main Agent 可用 `plugness_control` 工具向其名下 Sub-agent 下达命令 |
| `stop_grace` | `10s` | 执行 `stop` 后强杀宿主进程前的宽限时间 |

五个命令之外的指令报 PLG-9038；当前状态不允许的命令（如对已停止会话执行 `pause`）报 PLG-9040。

### 库调用

```ts
const session = plugness.session("s-mig-07");
await session.control.steer("金额字段保持使用 Decimal");
await session.control.changeClass("worker-strong");
await session.control.pause();
```

## 7.5 Human Attach

**Human Attach 是人工介入运行中任务以执行确认、审批与接管的通道。**

### 需要审批的场景

| 场景 | 来源 |
|---|---|
| Policy 判定为 `ask` | [3.3](03-boundaries.md#33-action-policy) |
| Input Shield 触发 `on_flag: ask` | [3.4](03-boundaries.md#34-input-shield) |
| 升级 Class（`change-class`） | [7.4](#74-agent-control) |
| 上调 Budget 上限 | [6.6](06-run-many-agents.md#66-budget-guard) |
| Intent Router 无法确定负责 Blueprint | [6.1](06-run-many-agents.md#61-intent-router) |
| 结果不确定的 Connector 写入核对 | [4.3](04-connect-outside.md#43-private-connector) |

### 审批操作

```powershell
plugness approve --list
plugness approve apr-15 --reason "已核实错发照片，退款 39,000 韩元"
plugness deny apr-16
```

```text
apr-15  support@cs  orders.issue_refund {amount: 39000, order_id: ORD-20261203}  rule refund-policy/refund-needs-human  expires in 9m
```

- 等待审批期间，Agent 会停在该次调用处，任务状态变为 `waiting(approval)`。批准后，停住的调用原样执行；拒绝后，拒绝理由作为工具结果返回。两种宿主相同。
- 列表中显示的参数已遮盖机密值。如果设置 `retention.payload: hash_only`，则不显示参数。
- 设置 `notify: webhook` 时，每产生一个请求就向 `notify_target` POST 一份 JSON。`stdout` 会输出到运行 `run` 或 `serve` 的终端。
- **超时一律按拒绝处理**（PLG-9014），无人回应的请求绝不会自动放行。
- 批准、拒绝及理由均写入 Action Trail。
- 无审批权限的主体无法做出决定（PLG-9043）；运维操作需要运维人员令牌（PLG-9049）；Agent 不会获得任何审批工具。
- 不存在的请求报 PLG-9041，已裁决的请求报 PLG-9042。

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

| 字段 | 默认值 | 含义 | 运行时变更 |
|---|---|---|---|
| `timeout` | `15m` | 审批等待超时 | 自由，P1（下一次请求） |
| `grant_ttl` | `10m` | 一次性授权的有效期，用于需要重新尝试已获批调用的宿主。目前支持的两种宿主会由调用直接等待审批，因此该值不影响行为 | 自由，P1 |
| `notify` | `stdout` | 通知方式：`stdout`、`file`、`webhook` | 不可变 |
| `notify_target` | — | 文件路径或 Webhook 地址 | 不可变 |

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
