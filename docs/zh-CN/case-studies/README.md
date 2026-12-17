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
| [CS-F 多团队共享的 Agent 平台与合规审计](cs-f-shared-platform-audit.md) | 吴贤宇，金融科技平台治理工程师 | 如何用统一标准约束多个团队的 Agent，并在事后加以证明？ |

A 是最小的起点。B 和 C 扩展了边界（数据、外部输入）。D 和 E 探讨运维（常驻服务、实时干预）。F 则扩展至组织级治理。你无需严格按顺序阅读，但后续案例对于前面已详细解释的功能，只会一笔带过并附上链接。

## 每个案例的固定结构

全部六个案例均按照相同的五个部分展开。

1. **人物与场景：** 介绍主角是谁，以及当下正准备解决什么问题。
2. **如果没有 Plugness：** 剖析依靠手工脚本或替代方案时会发生的具体事故。
3. **最佳实践：** 给出实际可用的配置文件、执行命令与具有代表性的输出。
4. **这套配置如何防止上述事故：** 按编号提炼核心机制，直接对应每一场事故。
5. **本案例的边界：** 明确划出 Plugness 不会代劳的范围。

## 功能编排原则

每个案例只聚焦**一个核心问题**。功能分为在本案例中深入讲解的**主要功能**（每个案例 5~8 个）和一笔带过并链接到代表案例的**关联功能**。每个功能都有**且仅有一个主要讲解案例**，因此读完全部六篇，就能系统理解所有能力。

同时，第 2 节中的每一场事故都在第 3 节中至少对应一个配置片段，没有对应场景的功能不会被强行塞入。

## 各功能的主要案例索引

下面按领域列出各功能的主要讲解案例，括号内标注可供参考的关联案例。

- **空间与关系**
  - Agent Domain（**F**）、Agent Link（**F**）、Agent Hub（**F**，关联 D）
  - Workcell（**A**，关联 E）、Tool Port（**A**）、Dispatch Table（**A**）
  - Private Connector（**B**）、Agent Handle（**D**，关联 E）
  - Web Gate（**C**）、Egress Proxy（**C**，关联 F）
- **边界与权限**
  - Tool Fence（**A**，关联 E）、Action Policy（**B**，关联 E、F）
  - Input Shield（**C**，关联 B）、Output Shield（**B**，关联 A）
  - Credential Broker（**B**，关联 F）
- **执行**
  - Agent Blueprint（**A**）、Boot Brief（**A**，关联 E）、Agent Instance（**A**）、Output Check（**A**，关联 C、E）
  - Agent Class（**C**，关联 E）、Result Cache（**C**）
  - Intent Router（**D**）、Work Dispatcher（**D**）、Agent Scaler（**D**）
- **信息**
  - Artifact Store（**A**，关联 F）、Shared Workspace（**C**）、Knowledge Index（**C**）
  - Task Ledger（**D**，关联 B、E）、Working Context（**E**）、Session Volume（**E**）
- **观测与干预**
  - Human Attach（**B**，关联 E）、Agent Watch（**D**）、Budget Guard（**D**，关联 C、E）
  - Agent Control（**E**）、Action Trail（**F**，关联 B、E）
- **配置与原则**
  - YAML 规则构建器与冲突诊断（**A**）、Reader（**A**，关联 F）
  - 默认拒绝（**B**）、强制执行级别测量与 `doctor`（**C**，关联 A）
  - Backend 替换与库入口（**D**）、Live Config 分级与生效时机（**E**）
  - 配置合并顺序与 `Project.limits`（**F**）、扩展代码（**F**，关联 B）、Run Fingerprint（**F**，关联 A）
- **Ecosystem 概念**
  - 角色·任务·实例·尝试（**A**）、提交与验收（**A**）、SDK 选择（**A**，关联 E）
  - 无响应的外部写入（**B**）、数据与指令的区分（**C**，关联 B）、并行化与单一作者（**C**）
  - 失败原因区分（**D**）、终止请求与迟到结果（**E**）、Main 重启与所有权（**E**）

## 关于配置与输出的约定

- 配置文件遵循 `plugness/v1alpha1` schema（`spec/ir/*.schema.json`）。Blueprint 的 `tools` 中仅填写宿主内置工具和 `<connector>.<tool>`；`plugness_*` 工具由 Plugness 根据角色自动附加。
- 命令使用当前 CLI（`plugness --help`）和 Node 绑定（`plugness` 包）的名称。自行指定负责角色时使用 `tasks.delegate`，由 Plugness 自动路由时使用 `tasks.submit`。
- **输出均为示例。** 由于 Agent 具有非确定性，措辞和顺序会有所不同；保持不变的是判定结果（允许、拒绝、请求审批）和状态流转。
- 初始配置块已通过 2026-12-11 构建的 CLI 执行 `validate` 校验。CS-E 中的 Command Connector 写入工具会保留 `PLG-6014` 警告（详见 CS-E 正文）。
- 每个案例开头均标明验证状态。2026-12-16 我们在 Codex 和 Claude Code 上用模拟模型运行了全部六个流程，其中 CS-A 的单一实现者流程也已用真实模型验证（[运行记录](../../development/case-studies/codex-native-managed-run.md)）。
- `plugness-core` 0.1.5 及更早的发布版不包含团队执行、`serve` 的自动分派、`run --resume` 和 Claude Code 执行。本系列以其后的版本为准。

## 与现有资料的关系

[CS01–CS08](../../development/case-studies/feature-coverage.md) 是记录各功能验证计划与结果的验证矩阵；[HC01–HC04](../../development/case-studies/README.md) 是按功能组合顺序搭建 Harness 的构建指南。本系列并非用于替代这两份文档。当你需要从用户视角理解系统时，请先阅读本系列；如需查看实际验证证据，请查阅验证矩阵。
