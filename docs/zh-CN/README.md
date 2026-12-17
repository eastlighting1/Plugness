# Plugness 文档中心

> 语言: [English](../en/README.md) | [한국어](../ko/README.md) | **简体中文** | [完整索引](../README.md)

Plugness 文档按使用场景分为快速入门、配置编写指南、运维与发布、以及架构与参考规范。首次接触建议从 [预设与示例](presets.md) 或 [Agent Ecosystem 功能手册](ecosystem/README.md) 开始。

## 快速入门与配置编写

- [预设与示例](presets.md)：7 种内置预设说明与 Codex 配置示例
- [YAML 用户指南](yaml.md)：使用 `plugness-iac` 编写配置（层级 0–3）
- [Ontology 用户指南](ontology.md)：使用 `plugness-onto` 编写配置（层级 0–3）
- [Ontology 推理、策略落地与审计查询](ontology-advanced.md)：`plugness-onto explain`、SPARQL 审计查询与不变量启用

## 运维与发布

- [运维、交接与恢复指南](operations.md)：计划与实测、Knowledge 版本、Watch 指标与告警、Egress 与 Connector、故障排查与恢复
- [发布与验证流程](release.md)：本地与 CI 检查、可运行 bundle 构建、源码归档与验证证据资产

## 前端专项文档

- **YAML 前端** (`plugness-iac`)
  - [Plugness-IaC README](https://github.com/eastlighting1/Plugness-IaC/blob/main/README.zh-CN.md)
  - [用户指南](https://github.com/eastlighting1/Plugness-IaC/blob/main/docs/zh-CN/guide.md)
  - [语法与合并](https://github.com/eastlighting1/Plugness-IaC/blob/main/docs/zh-CN/syntax-and-merge.md)
  - [Pack 与预设](https://github.com/eastlighting1/Plugness-IaC/blob/main/docs/zh-CN/packs-and-presets.md)
- **Ontology 前端** (`plugness-onto`)
  - [Plugness-Onto README](https://github.com/eastlighting1/Plugness-Onto/blob/main/README.zh-CN.md)
  - [用户指南](https://github.com/eastlighting1/Plugness-Onto/blob/main/docs/zh-CN/guide.md)
  - [词汇、推理与不变量](https://github.com/eastlighting1/Plugness-Onto/blob/main/docs/zh-CN/vocabulary-and-invariants.md)
  - [审计查询](https://github.com/eastlighting1/Plugness-Onto/blob/main/docs/zh-CN/audit-queries.md)
  - [等价性说明](https://github.com/eastlighting1/Plugness-Onto/blob/main/docs/zh-CN/parity.md)

## 手册、参考与设计规范

- **功能手册与案例**
  - [Agent Ecosystem 功能手册（01–09 章）](ecosystem/README.md)
  - [案例研究（CS-A–F）](case-studies/README.md)
- **参考与语言绑定**
  - [架构说明](architecture.md)
  - [错误码参考 (`PLG-nnnn`)](errors.md)
  - [CLI 与 Schema 参考](../reference/cli-and-schema.md)
  - [Node.js 绑定](../../bindings/node/README.zh-CN.md)
  - [Python 绑定](../../bindings/python/README.zh-CN.md)
- **设计与规范文档**
  - [软件需求规范 (SRS)](../design/SRS.md)
  - [设计原则](../design/Philosophy.md)
  - [术语表](../design/Glossary.md)
  - [实现契约索引](../design/contracts/README.md)
