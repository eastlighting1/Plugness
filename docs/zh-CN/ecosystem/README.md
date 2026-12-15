# Plugness Agent Ecosystem 功能说明手册

> 语言: [English](../../en/ecosystem/README.md) | [한국어](../../user/ecosystem/README.md) | **简体中文**

本手册面向使用 Plugness **配置和运维** Agent 运行环境的人员，说明各项功能是什么、何时使用、如何配置，以及在运行时的具体行为。

- 设计的背景与原因见 [Agent Ecosystem 设计](../../reference/agent-ecosystem.md)。
- 如需结合实际场景理解功能，请阅读 [案例研究](../case-studies/README.md)。
- 所有 CLI 命令与 Schema 字段的完整机械清单见 [生成的参考文档](../../reference/cli-and-schema.md)。
- YAML 编写语法（`use`、`rules:` 简写、`$append`）见 [YAML 指南](../yaml.md)。

## 章节结构

| 章节 | 解决的问题 | 核心功能 |
|---|---|---|
| [1. 快速开始](01-getting-started.md) | 如何创建项目并完成首次运行？ | 文件布局、preset、`validate`·`plan`·`doctor`·`run`、配置合并、快照、Reader |
| [2. 定义 Agent](02-define-agents.md) | 如何为不同 Agent 配置工作空间与工具？ | Project、Agent Domain、Agent Blueprint、Boot Brief、Agent Class、Agent Instance、Workcell、Tool Port、Agent Handle |
| [3. 划定边界](03-boundaries.md) | 如何限制 Agent 能做什么、能看到什么？ | 执行级别 L0–L3、Tool Fence、Action Policy、Input Shield、Output Shield、Credential Broker、`Project.limits` |
| [4. 连接外部](04-connect-outside.md) | 如何接入公网、内部系统、内部知识库与项目代码？ | Web Gate、Egress Proxy、Private Connector、Knowledge Index、Result Cache、Extension |
| [5. 委派与收集](05-delegate-and-collect.md) | Main Agent 如何拆解任务、检验并验收结果？ | Dispatch Table、Task Ledger、Output Check、验收、Artifact Store、Working Context、Session Volume、Shared Workspace |
| [6. 运维多个 Agent](06-run-many-agents.md) | 请求激增及 Agent 间协作时需要使用哪些组件？ | Intent Router、Work Dispatcher、Agent Scaler、Agent Link、Agent Hub、Budget Guard、Agent Watch、Backend |
| [7. 运行时干预](07-intervene-live.md) | 如何在不中断运行的前提下调整方向与权限？ | Live Config、变更等级、生效时机、Agent Control、Human Attach |
| [8. 记录·审计·恢复](08-audit-and-recover.md) | 如何证明发生了什么，以及如何从中断中恢复？ | Action Trail、Run Fingerprint、查询运行时配置、故障排查顺序、恢复 |
| [附录](09-appendix.md) | 速查参考表 | 变更等级总表、常见错误码、Agent 工具列表、文件布局 |

## 先备概念

### Main Agent 与 Sub-agent

在 Plugness 环境中，**每项任务都有且仅有一个 Main Agent**。用户向 Main Agent 提供目标与约束；Main Agent 负责拆解工作并委派给 Sub-agent（被赋予特定角色的 Agent），审查并验收结果，对最终产出负责。Sub-agent 则在所承接的范围内自主选择实现方式。

Plugness 不会替代这两者中的任何一方。Plugness 是**负责强制执行 Agent 工作边界与审计记录的约束框架（harness）**。拆分工作的判断由 Main Agent 做出，划定边界的判断则由编写配置的人做出。

### 四个核心区分

Plugness 的绝大多数功能都建立在以下四个区分之上。若混淆这些概念，很容易误解功能的实际含义。

| 区分 | 前者 | 后者 | 为何要区分 |
|---|---|---|---|
| 角色 / 任务 | Blueprint：这是什么样的 Agent | Boot Brief：这一次要做什么 | 角色可复用，任务条件每次重新固化 |
| 声明 / 执行 | 配置中写明的限制 | 宿主中实际生效的拦截 | 写进配置不等于实际生效，需对执行级别进行实测 |
| 判定 / 验收 | 策略内核决定是否放行某次请求 | Main Agent 决定是否接受结果 | 通过格式与权限检查，不代表结果本身符合预期，需另行判断 |
| 请求 / 确认 | 请求终止、变更或写入 | 确认该操作已实际发生 | 发出终止请求后仍可能有结果到达；无响应的写入也可能已经生效 |

### 运行单位

| 单位 | 含义 | 查看位置 |
|---|---|---|
| 任务（task） | 本次要达成的目标，以 `task_id` 标识 | `plugness ledger show TASK` |
| 尝试（attempt） | 为完成同一任务而进行的一次执行，每次重试都会新增 | Ledger 的 `attempts` |
| 会话（Agent Instance） | 执行某次尝试的实际 Agent 运行实例（1 次） | Trail 的 `session`、Handle 映射 |
| 快照（snapshot） | 通过校验的不可变配置副本 | `validate` 输出、Run Fingerprint |
| revision | 运行时配置变更（Live Config）的版本号 | `plugness live history` |

### 三项核心原则

1. **模型提出建议，Plugness 做出决定。** 每一次工具调用都由策略内核判定为允许、拒绝或请求审批。写在提示词里的禁止语句不构成控制。
2. **无规则即拒绝。** 未命中任何规则的请求、检查器报错、扩展代码超时，一律按拒绝处理。
3. **先记录，后执行。** 所有判定与操作都必须先写入仅追加的审计日志（Action Trail）。写入失败则不予执行。

## 本手册的约定

- **运行时变更**指某项配置能否在会话运行期间修改，标注为等级（不可变、仅限收紧、需审批、自由）与生效时机（P1 下一次判定、P2 下一个 turn、P3 下一个周期、P4 下一次会话）。详见 [第 7 章](07-intervene-live.md#72-变更等级)。
- 字段表中的默认值与变更等级均取自 `spec/ir/*.schema.json`。
- 示例配置均已通过 2026-12-11 构建版 CLI 的 `validate` 校验。**输出示例**仅用于展示格式；由于 Agent 具有非确定性，具体语句与顺序每次运行都会有所不同。
- 当前实现状态：配置校验、策略判定、Trail、Ledger 等核心功能已在本地验证通过；真实宿主上的托管运行目前已验证至 Codex 单一实现者流程（见 [运行记录](../../development/case-studies/codex-native-managed-run.md)）。公开 `serve` 的自动 worker 分配、Router 提交 API、已中断会话的公开 resume 尚未接通。相关章节会明确区分当前公开 API 与内部集成契约，不会通过降低认证或执行要求来强行启用。
