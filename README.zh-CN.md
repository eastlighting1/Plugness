# Plugness

> 语言: [English](README.md) | [한국어](README.ko.md) | **简体中文**

**Plugness** 是一个面向 Claude Code、Codex 等 AI Agent 的声明式、默认拒绝（fail-closed）运行框架。与依赖提示词约束模型不同，Plugness 在模型外部通过单一 Rust 核心统一执行策略裁决、工作空间隔离（Workcell）、运行时控制以及哈希链审计日志（Action Trail）。

模型只提出操作建议，是否允许执行由 Plugness 裁决。所有规则都以可版本控制的配置编写，支持 **Strict YAML**（`plugness-iac`）或 **RDF/OWL 本体**（`plugness-onto`）。两种前端面向相同的 15 种资源类型，语义等价的配置会编译出完全一致的规范中间表示（IR）与快照 ID，并可通过 `plugness convert` 双向转换。

## 核心原则

Plugness 的边界控制建立在三条固定规则之上。第一，**模型提议，Plugness 裁决**：每一次工具调用、输入、输出、任务委派与网络访问都由模型外部的策略核心判为 `allow`、`ask` 或 `deny`。第二，**默认拒绝（Fail Closed）**：未匹配规则的请求、扫描器异常、密钥缺失或宿主无法达到所需强制级别时一律拒绝，绝不静默降级。第三，**先记录，后执行**：所有裁决与操作必须先追加写入哈希链 Action Trail，写入失败即阻断执行。

## 架构与组件

Plugness 以规范 IR 为界，将配置编写与运行时执行解耦。配置前端仅在校验、规划、固化与会话启动阶段运行；实际运行时直接读取不可变快照，无需解析 YAML 或 Turtle。

```mermaid
flowchart TD
    Y["YAML 项目 (plugness.yaml)"] --> IAC["plugness-iac (Strict YAML、Pack、合并、rules)"]
    O["Ontology 项目 (plugness.onto.ttl)"] --> ONTO["plugness-onto (Turtle、SHACL、推理、SPARQL)"]
    IAC --> IR["规范中间表示 IR (15 种资源)"]
    ONTO --> IR
    IR --> CORE["plugness 核心与 CLI (Rust)"]
    CORE --> VAL["Schema 与语义校验、快照、Golden Image"]
    CORE --> RT["策略引擎、Shield、Broker、Budget、Workcell、Action Trail"]
    CORE --> HOST["宿主驱动 (Claude Code、Codex) 与 Node/Python 绑定"]
```

整个体系拆分为三个独立仓库。当前仓库 **`plugness`** 维护 Rust 核心、IR Schema、策略引擎、运行时、宿主驱动、CLI 以及 Node.js/Python 绑定（[EN](docs/en/README.md) · [KO](docs/ko/README.md) · [ZH-CN](docs/zh-CN/README.md)）。YAML 前端位于 [**`Plugness-IaC`**](https://github.com/eastlighting1/Plugness-IaC/blob/main/README.zh-CN.md)，包含内置 Pack、预设与严格解析器（[EN](https://github.com/eastlighting1/Plugness-IaC/blob/main/README.md) · [KO](https://github.com/eastlighting1/Plugness-IaC/blob/main/README.ko.md) · [ZH-CN](https://github.com/eastlighting1/Plugness-IaC/blob/main/README.zh-CN.md)）。本体前端位于 [**`Plugness-Onto`**](https://github.com/eastlighting1/Plugness-Onto/blob/main/README.zh-CN.md)，提供 SHACL 校验、有界推理、不变量与只读 SPARQL 审计查询（[EN](https://github.com/eastlighting1/Plugness-Onto/blob/main/README.md) · [KO](https://github.com/eastlighting1/Plugness-Onto/blob/main/README.ko.md) · [ZH-CN](https://github.com/eastlighting1/Plugness-Onto/blob/main/README.zh-CN.md)）。

## 快速开始

预编译包目前支持 **Windows x64**，需 **Python 3.11+** 或 **Node.js 20+**。请按所需配置格式选择安装方式：

| 输入格式 | Python | Node.js |
| --- | --- | --- |
| JSON IR + YAML + Turtle | `uv add plugness` | `npm i plugness` |
| 仅 JSON IR | `uv add plugness-core` | `npm i plugness-core` |
| JSON IR + YAML | `uv add "plugness-core[iac]"` | `npm i plugness-core plugness-iac` |
| JSON IR + Turtle | `uv add "plugness-core[onto]"` | `npm i plugness-core plugness-onto` |

直接运行 JSON IR 可参考 [Direct JSON IR 示例](examples/direct-ir/README.md)，也可以从 [PyPI](https://pypi.org/project/plugness/)、[npm](https://www.npmjs.com/package/plugness) 或 [GitHub Releases（Windows ZIP）](https://github.com/eastlighting1/Plugness/releases)获取安装包。本地项目安装后，请在下方命令前加上 `uv run` 或 `npx`。

```sh
# 1. 使用预设初始化项目（YAML 或 Ontology）
mkdir my-project
plugness --root my-project init --frontend yaml --preset readonly
# 或: plugness --root my-project init --frontend onto --preset readonly

# 2. 锁定内置 Pack 哈希并校验配置
plugness --root my-project pack lock
plugness --root my-project validate

# 3. 查看宿主控制要求并实测强制执行级别
plugness --root my-project plan --host codex
plugness --root my-project doctor --probe --host codex
```

如需从源码构建与测试（Rust 1.85+ / edition 2024），请先运行 `assemble.py` 准备 Cargo workspace：

```sh
python assemble.py
cargo test --locked --workspace --features plugness-core/test-fixtures,plugness-platform/test-fixtures
```

## 文档导航

可以从 [简体中文文档中心](docs/zh-CN/README.md)开始浏览（[English](docs/en/README.md) · [한국어](docs/ko/README.md) · [完整目录](docs/README.md)）。

编写配置请参阅 YAML 指南（[EN](docs/en/yaml.md) · [KO](docs/ko/yaml.md) · [ZH-CN](docs/zh-CN/yaml.md)）、Ontology 指南（[EN](docs/en/ontology.md) · [KO](docs/ko/ontology.md) · [ZH-CN](docs/zh-CN/ontology.md)）、Ontology 推理与审计查询（[EN](docs/en/ontology-advanced.md) · [KO](docs/ko/ontology-advanced.md) · [ZH-CN](docs/zh-CN/ontology-advanced.md)）以及预设说明（[EN](docs/en/presets.md) · [KO](docs/ko/presets.md) · [ZH-CN](docs/zh-CN/presets.md)）。

生产运维与完整场景可阅读运维与恢复指南（[EN](docs/en/operations.md) · [KO](docs/ko/operations.md) · [ZH-CN](docs/zh-CN/operations.md)）、Agent Ecosystem 功能手册 01–09 章（[EN](docs/en/ecosystem/README.md) · [KO](docs/user/ecosystem/README.md) · [ZH-CN](docs/zh-CN/ecosystem/README.md)）以及案例研究 CS-A–F（[EN](docs/en/case-studies/README.md) · [KO](docs/user/case-studies/README.md) · [ZH-CN](docs/zh-CN/case-studies/README.md)）。

如需查询精确命令、字段契约或语言 API，请参阅 [CLI 与 Schema 参考](docs/reference/cli-and-schema.md)、[需求规范 (SRS)](docs/design/SRS.md)、[术语表](docs/design/Glossary.md)、[设计原则](docs/design/Philosophy.md)、[实现契约索引](docs/design/contracts/README.md)，以及 [Node.js](bindings/node/README.zh-CN.md) 和 [Python](bindings/python/README.zh-CN.md) 绑定文档。

## 仓库结构与打包

核心仓库中，`crates/` 包含 Rust workspace（`plugness-types`、`plugness-ir`、`plugness-platform`、`plugness-core`、`plugness-conformance`、`test-hosts`），`bindings/` 提供 [Node.js](bindings/node/README.zh-CN.md) 与 [Python](bindings/python/README.zh-CN.md) IPC 绑定。机器可读契约（IR Schema、API 定义与错误码目录）位于 [spec/](spec/README.md)，跨实现一致性向量位于 [conformance/](conformance/README.md)，Claude Code 与 Codex 的版本化能力声明位于 [hosts/](hosts/README.md)。

其余目录包括 [docs/](docs/README.md)（多语言指南、规范与研发文档）、`fuzz/`、`eval/`、`examples/`、[tools/](tools/README.md)、`ci/`、`.github/`、`vendor/`（离线锁定构建依赖）以及 [tracking/](tracking/README.md)（验收记录与结构目录；原始运行证据作为 Release 资产发布）。

构建入口分别为 [Cargo.toml](Cargo.toml)、[bindings/node/package.json](bindings/node/package.json) 和 [bindings/python/plugness/pyproject.toml](bindings/python/plugness/pyproject.toml)。发布打包步骤见 [BUILD-PACKAGES.md](BUILD-PACKAGES.md)，也可用 `python tools/release/source-distribution.py --out dist/source.tar` 生成确定性源码归档。

## 参与与治理

请先阅读 [贡献指南](CONTRIBUTING.md)（构建、测试、Conventional Commits 与 DCO）。安全漏洞请按 [安全策略](SECURITY.md)私密上报，参与协作请遵守 [行为准则](CODE_OF_CONDUCT.md)，版本变更记录在 [CHANGELOG.md](CHANGELOG.md)。本项目采用 [MIT](LICENSE-MIT) 或 [Apache-2.0](LICENSE-APACHE) 双许可（[LICENSE.md](LICENSE.md)）。
