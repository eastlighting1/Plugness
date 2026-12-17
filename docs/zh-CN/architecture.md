# Plugness 架构说明

> 语言: [English](../en/architecture.md) | [한국어](../ko/architecture.md) | **简体中文**

Plugness 以统一的规范中间表示（IR）与单一 Rust 核心为界，将**声明式配置编写**与**运行时强制执行**清晰解耦。配置前端把人类维护的项目文件编译为经过校验的 IR，运行时则只读取不可变快照完成裁决。

## 整体流水线

无论使用 Strict YAML 还是 RDF/Turtle，所有配置都通过前端协议（JSON-RPC / stdio）汇总为相同的 15 种资源规范 IR，再交给 Rust 核心处理。

```mermaid
flowchart TD
    YAML["YAML 项目 (.plugness/ + plugness.yaml)"] --> FY["plugness-frontend-yaml (Strict YAML、Pack、合并、rules、Brief)"]
    ONTO["Ontology 项目 (.plugness/onto/ + plugness.onto.ttl)"] --> FO["plugness-frontend-onto (Turtle、SHACL、固定推理、落地、SPARQL)"]
    FY --> FEP["前端协议 (JSON-RPC / stdio)"]
    FO --> FEP
    FEP --> IR["规范中间表示 IR (15 种资源)"]
    IR --> CORE["plugness 核心 (Rust)"]
    CORE --> VAL["IR 与校验 (Schema、limits、PLG-6xxx、快照、Golden Image、Reader)"]
    CORE --> RT["裁决与运行时 (策略引擎、Shield、Broker、Budget、Workcell、Ledger、Live Config、Trail)"]
    CORE --> DRV["宿主驱动与 IPC (Claude Code、Codex、Node、Python、MCP、serve)"]
```

## 核心架构边界

五条边界保证了系统的确定性与可审计性。第一，**运行热路径绝不解析 YAML 或 Turtle。** Hook、活跃会话与 `serve` 守护进程仅读取已编译的内容寻址快照（`snapshots/<id>`）；前端只在 `validate`、`plan`、`apply`、`freeze`、`convert` 及会话启动时执行。

第二，**核心不盲信前端输出。** 前端产出的每份 IR 在计算快照 ID 之前，都会由核心再次依据 `spec/ir/*.schema.json`、`Project.limits` 与语义规则（`PLG-6xxx`）进行校验。

第三，**来源溯源与配置标识解耦。** 快照 ID 是去除 `origin` 后的规范资源 JSON 的 SHA-256 哈希，因此语义等价的 YAML 与本体项目会产出完全一致的快照 ID。

第四，**裁决权限位于模型外部且默认拒绝（fail-closed）。** 工具调用、输入输出、任务委派与网络出站都由 Rust 核心确定性裁决，并在执行前追加写入哈希链 Action Trail。

第五，**所有入口共享同一核心。** CLI、Node.js（`bindings/node`）、Python（`bindings/python`）、MCP 与守护进程 IPC 均调用同一 Rust 核心并返回统一响应信封。

## 各仓库 Workspace Crates 分布

Plugness 核心与两个前端分别位于三个独立的 Rust workspace 仓库中：

| 仓库 | 层级 | Crates (`crates/`) | 职责 |
| --- | --- | --- | --- |
| `Plugness` | 核心与类型 | `plugness-types`、`plugness-ir`、`plugness-platform`、`plugness-core` | 标识符、错误码目录、规范 JSON/IR、OS 原语、策略/Shield/Ledger/Trail/运行时、宿主驱动、CLI |
| `Plugness` | 一致性与测试 | `plugness-conformance`、`test-hosts` | 跨入口一致性执行器与确定性宿主模拟器 |
| [`Plugness-IaC`](https://github.com/eastlighting1/Plugness-IaC) | YAML 前端 | `iac-syntax`、`iac-loader`、`iac-model`、`iac-packs`、`iac-merge`、`iac-rules`、`iac-tools`、`iac-diagnostics`、`iac-protocol` | Strict YAML 解析器/CST、安全加载器、Pack/预设、分层合并、`rules:` 简写、FEP 可执行文件 |
| [`Plugness-Onto`](https://github.com/eastlighting1/Plugness-Onto) | 本体前端 | `onto-graph`、`onto-shacl`、`onto-infer`、`onto-ground`、`onto-project`、`onto-query`、`plugness-frontend-onto` | Turtle/RDF 图、SHACL 校验、固定推理、类级规则落地、IR 投影、有界 SPARQL、FEP 可执行文件 |

## 延伸阅读

更多设计细节与规范可参阅 [设计原则](../design/Philosophy.md)、[术语表](../design/Glossary.md)、[需求规范 (SRS)](../design/SRS.md)、[实现契约索引](../design/contracts/README.md)、[错误码参考](errors.md) 以及 [发布与验证](release.md)。
