# Plugness 案例研究

> 语言: [English](../../en/case-studies/README.md) | [한국어](../../user/case-studies/README.md) | **简体中文**

本系列从**引入并运维 Plugness 的人员**视角介绍 Plugness。每个案例都从一个人真实经历的一天出发，而不是从功能列表出发。委派业务的人员（客服人员、团队负责人、审计负责人）则作为场景中的角色出场。

设计背景见 [Agent Ecosystem 设计](../../reference/agent-ecosystem.md)。各功能的配置与行为请查阅 [Agent Ecosystem 使用指南](../ecosystem/README.md)。

## 阅读顺序与结构

| 案例 | 主角 | 核心问题 |
|---|---|---|
| [CS-A 首次将 Bug 修复交给 Agent 团队](cs-a-first-agent-team.md) | 朴书妍，5 人电商初创公司后端负责人 | 要第一次放心地把工作交给 Agent 团队，必须固定哪些要素？ |
| [CS-B 处理客户数据的客服自动化](cs-b-customer-data.md) | 金道允，家居电商 CS 平台开发者 | 涉及客户数据和资金流转的操作，能交给 Agent 吗？ |
| [CS-C 结合公开网络与内部知识的周报生成](cs-c-web-research.md) | 崔夏恩，战略规划团队 AI 工程师 | 如何在允许读取开放互联网的同时，防止内容污染与成本失控？ |
| [CS-D 每日处理数百件请求的常驻开发支持服务](cs-d-resident-service.md) | 李俊浩，SaaS 公司开发者平台团队 SRE | 如何运维一个无人值守的常驻 Agent 服务？ |
| [CS-E 在为期三天的迁移任务中进行实时干预](cs-e-live-intervention.md) | 韩智敏，支付平台技术负责人 | 能否在不停止运行中 Agent 的情况下，调整其方向与权限？ |
| [CS-F 多团队共享的 Agent 平台与合规审计](cs-f-shared-platform-audit.md) | 吴贤宇，金融科技平台治理工程师 | 如何用统一标准约束多个团队的 Agent，并在事后证明一切合规？ |

A 是最小的起点。B 和 C 扩展了边界（数据、外部输入）。D 和 E 探讨运维（常驻服务、实时干预）。F 则扩展至组织级治理。你无需严格按顺序阅读，但后续案例对于前面已详细解释的功能，只会一笔带过并附上链接。

## 每个案例的固定结构

| 章节 | 内容 |
|---|---|
| 1. 人物与场景 | 主角是谁，当下正打算解决什么问题 |
| 2. 如果没有 Plugness | 若有替代方案，使用该方案会遇到什么困难；若无替代方案，会发生什么事故 |
| 3. 最佳实践 | 实际的配置文件、命令以及可能产生的运行结果 |
| 4. 深度拆解 | 按目的将配置拆分为若干片段，说明做了什么以及为什么需要 |
| 5. 本案例的边界 | Plugness 不会代劳的部分 |

## 功能编排原则

- 每个案例只聚焦**一个核心问题**。
- 功能分为**主角**（在“深度拆解”中深入讲解）和**配角**（一笔带过并链接到其主角案例）。每个案例的主角为 5~8 个。
- 每个功能都有**且仅有一个作为主角的案例**。读完全部六个案例，即可完整、深入地了解所有功能。
- 第 2 节中的每一场事故，都在第 3 节中至少有一个对应的配置片段。没有对应场景的功能不会强行塞入该案例。
- 如果对“能否告诉这个团队关闭此功能？”的回答是“可以”，则不予纳入——因为这里展示的是最佳实践。

## 各功能的主角案例索引

| 领域 | 功能 → 主角案例（括号内为配角出场） |
|---|---|
| 空间与关系 | Agent Domain **F** · Workcell **A** (E) · Tool Port **A** · Agent Handle **D** (E) · Dispatch Table **A** · Web Gate **C** · Egress Proxy **C** (F) · Private Connector **B** · Agent Link **F** · Agent Hub **F** (D) |
| 边界与权限 | Tool Fence **A** (E) · Action Policy **B** (E, F) · Input Shield **C** (B) · Output Shield **B** (A) · Credential Broker **B** (F) |
| 执行 | Agent Blueprint **A** · Boot Brief **A** (E) · Agent Class **C** (E) · Agent Instance **A** · Intent Router **D** · Work Dispatcher **D** · Result Cache **C** · Agent Scaler **D** · Output Check **A** (C, E) |
| 信息 | Working Context **E** · Session Volume **E** · Shared Workspace **C** · Artifact Store **A** (F) · Task Ledger **D** (B, E) · Knowledge Index **C** |
| 观测与干预 | Agent Watch **D** · Action Trail **F** (B, E) · Agent Control **E** · Human Attach **B** (E) · Budget Guard **D** (C, E) |
| 配置与原则 | YAML 规则构建器与冲突诊断 **A** · Reader **A** (F) · 强制执行级别测量与 `doctor` **C** (A) · 配置合并顺序（D8）与 `Project.limits` **F** · 扩展代码（D9） **F** (B) · Backend 替换（D10）与库入口 **D** · Live Config 分级与生效时机 **E** · Run Fingerprint **F** (A) · 默认拒绝（D2） **B** |
| Ecosystem 概念 | 角色·任务·实例·尝试 **A** · 提交与验收 **A** · 数据与指令的区分 **C** (B) · 无响应的外部写入 **B** · 并行化与单一作者 **C** · 失败原因区分 **D** · 终止请求与迟到结果 **E** · Main 重启与所有权 **E** · SDK 选择 **A** (E) |

## 关于配置与输出的约定

- 配置文件遵循 `plugness/v1alpha1` schema（`spec/ir/*.schema.json`），不使用 schema 中不存在的字段。Blueprint 的 `tools` 中仅填写宿主内置工具和 `<connector>.<tool>`；`plugness_*` 工具由 Plugness 根据角色自动附加。
- 命令使用当前 CLI（`plugness --help`）和 Node 绑定（`plugness` 包）的名称。`live set` 使用实际格式（`live set "<Kind>/<名称>:spec.<键路径>" <JSON 值>`）。公开的任务创建通过 `tasks.delegate` 显式指定 Blueprint，不支持自动路由的 `tasks.submit`。`read` 响应以及 Connector 路径、`argv` 中的 `{变量}` 替换均作简化展示以方便理解。
- **输出均为示例。** 由于 Agent 具有非确定性，即使使用相同配置，措辞和顺序也会有所不同。示例用于展示“会产生何种形态的结果”。JSON 仅保留核心字段并作了精简。保持不变的是判定结果（允许、拒绝、请求审批）和状态流转。
- 初始配置块已通过 2026-12-11 构建的 CLI（`dist/m7-windows-x64-validated`）执行 `validate` 校验。文档中省略的引用目标（部分 Policy、Check 等）已用临时文件补全。后续修改的 CS-A/C 也按同样方式重新校验。正文中的 digest 可能是配置变更前的示例。例外情况：CS-E 中的 Command Connector 写入工具由于当前构建的限制，会保留 `PLG-6014` 警告（详见 CS-E 正文）。
- 每个案例开头均标明验证状态，分为 `实际运行` 与 `设计`。截至 2026-12-11，已确认实际受控运行的范围仅为 CS-A 的单一实现者流程（[运行记录](../../development/case-studies/codex-native-managed-run.md)），其余叙述均基于设计。
- 后续实现核对中确认了以下现状：公开 `serve` 与 resume 连接尚有空缺、固定 Handle 存在并行冲突、任务类型强制执行有所遗漏。当前文档已明确标出执行边界，任务类型限制也在后续源码中补充了强制执行，但不会自动反映到旧版发布二进制文件中。

## 与现有资料的关系

在 2026-12-11 的真实模型复验中，我们重新执行了单一 Codex 修复流程，并在修复实际调用中发现的 Dispatch/Link 混淆问题后，验证了 Main 的 typed 委派直至成功创建处于 queued 状态的子任务。自动子任务执行、团队审查与验收的完整流程目前仍处于设计阶段。

[CS01–CS08](../../development/case-studies/feature-coverage.md) 是记录各功能验证计划与结果的验证矩阵；[HC01–HC04](../../development/case-studies/README.md) 是按功能组合顺序搭建 Harness 的构建指南。本系列并非用于替代这两份文档。当你需要从用户视角理解系统时，请先阅读本系列；如需查看实际验证证据，请查阅验证矩阵。
