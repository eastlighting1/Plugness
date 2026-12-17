# Plugness Agent Ecosystem 功能说明手册

> 语言: [English](../../en/ecosystem/README.md) | [한국어](../../user/ecosystem/README.md) | **简体中文**

本手册面向使用 Plugness **配置和运维** Agent 运行环境的人员，说明各项功能是什么、何时使用、如何配置，以及在运行时的具体行为。

- 设计的背景与原因见 [Agent Ecosystem 设计](../../reference/agent-ecosystem.md)。
- 如需结合实际场景理解功能，请阅读 [案例研究](../case-studies/README.md)。
- 所有 CLI 命令与 Schema 字段的完整清单见 [生成的参考文档](../../reference/cli-and-schema.md)。
- YAML 编写语法见 [YAML 指南](../yaml.md)。

## 章节结构

搭建 Plugness 环境遵循循序渐进的路径：先创建项目并定义 Agent，再划定边界、连接外部系统，随后扩展至任务委派、多 Agent 协作、运行时干预与审计恢复。

```mermaid
flowchart LR
    C1["1. 快速开始 (项目与首次运行)"] --> C2["2. 定义 Agent (Blueprint 与 Workcell)"]
    C2 --> C3["3. 划定边界 (L0–L3 与策略)"]
    C3 --> C4["4. 连接外部 (公网与内部系统)"]
    C4 --> C5["5. 委派与收集 (账本与检验)"]
    C5 --> C6["6. 运维多个 Agent (路由与协作)"]
    C6 --> C7["7. 运行时干预 (Live Config 与控制)"]
    C7 --> C8["8. 记录·审计·恢复 (Action Trail 与恢复)"]
```

| 章节 | 解决的问题 | 核心功能 |
|---|---|---|
| [1. 快速开始](01-getting-started.md) | 如何创建项目并完成首次运行？ | 文件布局、preset、校验/规划/实测/运行、配置合并、快照、Reader |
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

在 Plugness 环境中，**每项任务都有且仅有一个 Main Agent**。用户向 Main Agent 提供目标与约束；Main Agent 负责拆解工作并委派给 Sub-agent，审查并验收结果，对最终产出负责。Sub-agent 则在所承接的范围内自主选择实现方式。

Plugness 不会替代这两者中的任何一方，而是**负责强制执行 Agent 工作边界与审计记录的约束框架**。拆分工作的判断由 Main Agent 做出，划定边界的判断则由编写配置的人做出。

### 四个核心区分

Plugness 的绝大多数功能都建立在四个核心区分之上：

- **角色与任务**：Blueprint 定义“这是什么样的 Agent”以便跨任务复用角色，Boot Brief 定义“这一次要做什么”以在每次运行时固化任务条件。
- **声明与执行**：把限制写进配置文件并不意味着宿主会自动拦截违规行为；Plugness 实测实际拦截能力，并以执行级别 L0–L3 呈现。
- **判定与验收**：策略内核判定单次工具调用是否放行，但通过格式与权限检查不代表产出符合目标；结果的验收由 Main Agent 另行判断。
- **请求与确认**：发出终止、变更配置或外部写入请求，不等同于确认操作已完成。终止请求后仍可能有延迟结果到达，超时的写入请求也可能已在远端生效。

### 运行单位

Plugness 通过五个单位追踪运行状态与配置版本：

- 运行追踪单位
  - **任务**：本次要达成的目标，以 `task_id` 标识，可通过 `plugness ledger show TASK` 查看。
  - **尝试**：为完成同一任务发起的单次执行，重试记录保存在 Ledger 的 `attempts` 中。
  - **会话（Agent Instance）**：实际执行某次尝试的 1 次 Agent 运行，可在 Action Trail 的 `session` 字段与 Handle 映射中追踪。
- 配置版本单位
  - **快照**：通过 `validate` 校验的不可变配置副本，体现在 `validate` 输出与 Run Fingerprint 中。
  - **revision**：会话运行期间通过 Live Config 修改配置时递增的版本号，可通过 `plugness live history` 查看历史。

### 三项核心原则

1. **模型提出建议，Plugness 做出决定。** 每一次工具调用都由策略内核判定为允许、拒绝或请求审批。写在提示词里的禁止语句不构成控制。
2. **无规则即拒绝。** 未命中任何规则的请求、检查器报错、扩展代码超时，一律按拒绝处理。
3. **先记录，后执行。** 所有判定与操作都必须先写入仅追加的 Action Trail。写入失败则不予执行。

## 本手册的约定

- **运行时变更**：标注某项配置能否在会话期间修改，以等级（不可变、仅限收紧、需审批、自由）与生效时机（P1 下一次判定、P2 下一个 turn、P3 下一个周期、P4 下一次会话）表示。详见 [第 7 章](07-intervene-live.md#72-变更等级)。
- **默认值与验证基准**：配置字段的默认值与变更等级取自 `spec/ir/*.schema.json`，示例配置均已通过 2026-12-11 构建版 CLI 的 `validate` 校验。输出示例仅用于展示格式，具体语句与顺序每次运行会有所不同。
- **宿主兼容性**：本手册功能在 Codex 与 Claude Code 上使用相同配置即可运行，宿主差异在相应章节说明。操作系统级隔离（L3）与 Shell 网络访问需要容器镜像。

---

**下一章：** [第 1 章 快速开始](01-getting-started.md) 介绍创建项目、校验配置并运行第一个 Agent 的完整流程。
