# Plugness 架构说明

> 语言: [English](../en/architecture.md) | [한국어](../ko/architecture.md) | **简体中文**

Plugness 通过统一的规范中间表示（IR）与单一 Rust 核心，将**声明式配置编写**与**运行时强制执行**清晰解耦。

## 整体流水线

```text
  YAML (.plugness/ + plugness.yaml)      Ontology (.plugness/onto/ + plugness.onto.ttl)
                 │                                             │
                 ▼                                             ▼
       plugness-frontend-yaml                        plugness-frontend-onto
     (Strict YAML、Pack、合并、                     (Turtle、SHACL、固定推理、
      rules 简写、Brief 模板)                        类级规则落地、SPARQL 审计)
                 │                                             │
                 └──────► 前端协议 (JSON-RPC/stdio) ◄───────────┘
                                       │
                                       ▼
                           规范中间表示 IR（15 种资源）
                                       │
                                       ▼
                        plugness 核心（Rust Workspace）
          ┌────────────────────────────┼────────────────────────────┐
          ▼                            ▼                            ▼
    IR 与校验                   裁决与运行时                  宿主驱动与 IPC
  - Schema 与 limits 校验     - 策略引擎、Input/Output Shield - Claude Code (Hook)
  - 语义检查 (PLG-6xxx)       - Credential Broker、Budget     - Codex (App Server)
  - 快照与 Golden Image       - Workcell、Task Ledger         - Node / Python / MCP
  - Reader 与来源溯源         - Live Config 与 Action Trail   - 守护进程 (`serve`)
```

## 核心架构边界

1. **运行热路径绝不解析 YAML 或 Turtle。** Hook、会话与守护进程仅读取已编译的内容寻址快照；前端仅在 `validate`、`plan`、`apply`、`freeze`、`convert` 及会话启动阶段运行。
2. **核心不盲信前端输出。** 前端产出的每份 IR 在计算快照 ID 前，都会由核心再次执行 `spec/ir/*.schema.json`、`Project.limits` 与语义规则（`PLG-6xxx`）校验。
3. **来源溯源与配置标识解耦。** 快照 ID 是去除 `origin` 后的规范化资源 JSON 的 SHA-256，因此语义等价的 YAML 与本体项目会产出完全相同的快照 ID。
4. **模型外部的默认拒绝（fail-closed）裁决。** 工具调用、输入输出、任务委派与网络出站均由 Rust 核心确定性裁决，并在执行前写入哈希链 Action Trail。
5. **所有入口共享同一核心。** CLI、Node.js（`bindings/node`）、Python（`bindings/python`）、MCP 与守护进程 IPC 均调用同一 Rust 核心并返回统一响应信封。

## 各仓库 Workspace Crates 分布

Plugness 核心与两个前端分别位于三个独立的 Rust workspace 仓库中：

| 仓库 | 路径 | 层级 | Crates | 职责 |
| --- | --- | --- | --- | --- |
| `Plugness` | `crates/` | 核心与类型 | `plugness-types`、`plugness-ir`、`plugness-platform`、`plugness-core` | 标识符、错误码目录、规范 JSON/IR、OS 原语、策略/Shield/Ledger/Trail/运行时、宿主驱动、CLI |
| `Plugness` | `crates/` | 一致性与测试 | `plugness-conformance`、`test-hosts` | 跨入口一致性执行器与确定性宿主模拟器 |
| [`Plugness-IaC`](https://github.com/eastlighting1/Plugness-IaC) | `crates/` | YAML 前端 | `iac-syntax`、`iac-loader`、`iac-model`、`iac-packs`、`iac-merge`、`iac-rules`、`iac-tools`、`iac-diagnostics`、`iac-protocol` | Strict YAML 解析器/CST、安全加载器、Pack/预设、分层合并、`rules:` 简写、FEP 可执行文件 |
| [`Plugness-Onto`](https://github.com/eastlighting1/Plugness-Onto) | `crates/` | 本体前端 | `onto-graph`、`onto-shacl`、`onto-infer`、`onto-ground`、`onto-project`、`onto-query`、`plugness-frontend-onto` | Turtle/RDF 图、SHACL 校验、固定推理、类级规则落地、IR 投影、有界 SPARQL、FEP 可执行文件 |

## 延伸阅读

- [设计原则](../design/Philosophy.md) · [术语表](../design/Glossary.md) · [需求规范 (SRS)](../design/SRS.md)
- [实现契约索引](../design/contracts/README.md)
- [错误码参考](errors.md) · [发布与验证](release.md)
