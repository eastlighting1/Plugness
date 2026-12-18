<h1 align="center">Plugness</h1>

<p align="center">
  <strong>面向 AI 编程智能体的声明式执行框架、策略运行时与哈希链审计日志</strong>
</p>

<p align="center">
  <a href="https://pypi.org/project/plugness/"><img src="https://img.shields.io/pypi/v/plugness" alt="PyPI version"></a>
  <a href="https://www.npmjs.com/package/plugness"><img src="https://img.shields.io/npm/v/plugness" alt="npm version"></a>
  <img src="https://img.shields.io/badge/status-alpha-D97706" alt="Alpha">
  <img src="https://img.shields.io/badge/engine-Rust-CE412B" alt="Rust">
  <img src="https://img.shields.io/badge/focus-local--first-0F766E" alt="Local-first">
  <a href="https://github.com/eastlighting1/Plugness/blob/main/LICENSE.md"><img src="https://img.shields.io/badge/license-MIT_OR_Apache--2.0-4B5563" alt="MIT OR Apache-2.0"></a>
</p>

<p align="center">
  <a href="https://github.com/eastlighting1/Plugness/actions/workflows/ci.yml"><img src="https://github.com/eastlighting1/Plugness/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://github.com/eastlighting1/Plugness/actions/workflows/release.yml"><img src="https://github.com/eastlighting1/Plugness/actions/workflows/release.yml/badge.svg" alt="Release"></a>
</p>

<p align="center">
  <a href="#核心原则">核心原则</a> |
  <a href="#快速开始">快速开始</a> |
  <a href="#架构与组件">架构与组件</a> |
  <a href="#文档导航">文档导航</a> |
  <a href="#仓库结构与打包">仓库结构与打包</a>
</p>

<p align="center">
  <a href="https://github.com/eastlighting1/Plugness/blob/main/README.md">English</a> · <a href="https://github.com/eastlighting1/Plugness/blob/main/README.ko.md">한국어</a> · <strong>简体中文</strong>
</p>

**Plugness** 是一个面向 Claude Code、Codex 等 AI Agent 的声明式运行框架。与依赖提示词约束模型不同，模型外部的单一 Rust 核心会直接执行工具策略裁决、工作空间隔离、运行时控制和哈希链审计记录。

模型只提出操作建议，是否允许执行由 Plugness 裁决。所有规则都以可版本控制的 Strict YAML 或 RDF/OWL 本体编写，并编译为统一的规范中间表示（IR）。语义等价的两种配置会生成完全相同的快照 ID，并可通过 `plugness convert` 互相转换。

## 核心原则

Plugness 的安全边界建立在三条原则之上：

1. **模型提议，Plugness 裁决。** 每一次工具调用、输入、输出、任务委派与网络访问都由模型外部的策略核心判为 `allow`、`ask` 或 `deny`。
2. **默认拒绝。** 未匹配规则的请求、扫描器异常、密钥缺失或宿主无法达到所需强制级别时一律拒绝，绝不静默降级。
3. **先记录，后执行。** 所有裁决与操作必须先追加写入哈希链 Action Trail，写入失败则阻断执行。

## 架构与组件

Plugness 以规范 IR 为界，将配置编写与运行时执行分离。配置前端只在校验、规划、固化与会话启动阶段运行，运行时核心直接读取不可变快照完成裁决。

```mermaid
flowchart TD
    Y["YAML 项目 (plugness.yaml)"] --> IAC["plugness-iac (YAML 前端)"]
    O["Ontology 项目 (plugness.onto.ttl)"] --> ONTO["plugness-onto (本体前端)"]
    IAC --> IR["规范中间表示 IR (15 种资源)"]
    ONTO --> IR
    IR --> CORE["plugness 核心与 CLI (Rust)"]
    CORE --> VAL["配置校验 · 快照 · Golden Image"]
    CORE --> RT["策略引擎 · Shield · Workcell · Action Trail"]
    CORE --> HOST["Claude Code · Codex 驱动与 Node/Python 绑定"]
```

整个项目拆分为三个独立仓库：

- **`plugness`（当前仓库）**：包含 Rust 核心、IR Schema、策略引擎、运行时、宿主驱动、CLI 以及 Node.js/Python 绑定。请从 [简体中文文档中心](docs/zh-CN/README.md) 开始。
- **[`Plugness-IaC`](https://github.com/eastlighting1/Plugness-IaC/blob/main/README.zh-CN.md)**：Strict YAML 配置前端仓库，包含内置 Pack、起始预设与严格解析器。
- **[`Plugness-Onto`](https://github.com/eastlighting1/Plugness-Onto/blob/main/README.zh-CN.md)**：RDF/Turtle 本体前端仓库，包含 SHACL 校验、有界推理、不变量与只读 SPARQL 审计查询。

## 快速开始

预编译包目前支持 **Windows x64**，需 **Python 3.11+** 或 **Node.js 20+**。请按所需配置格式选择安装方式：

| 输入格式 | Python | Node.js |
| --- | --- | --- |
| JSON IR + YAML + Turtle | `uv add plugness` | `npm i plugness` |
| 仅 JSON IR | `uv add plugness-core` | `npm i plugness-core` |
| JSON IR + YAML | `uv add "plugness-core[iac]"` | `npm i plugness-core plugness-iac` |
| JSON IR + Turtle | `uv add "plugness-core[onto]"` | `npm i plugness-core plugness-onto` |

直接运行 JSON IR 可参考 [Direct JSON IR 示例](examples/direct-ir/README.md)，也可以从 [PyPI](https://pypi.org/project/plugness/)、[npm](https://www.npmjs.com/package/plugness) 或 [GitHub Releases](https://github.com/eastlighting1/Plugness/releases) 获取安装包。本地安装后，请在下方命令前加上 `uv run` 或 `npx`。

```sh
# 1. 使用预设初始化项目（YAML 或 Ontology）
mkdir my-project
plugness --root my-project init --frontend yaml --preset readonly
# 本体前端: plugness --root my-project init --frontend onto --preset readonly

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

初次使用可从 [10 分钟实战演练](examples/quickstart-walkthrough/README.zh-CN.md)、[简体中文文档中心](docs/zh-CN/README.md) 或 [第 1 章：快速上手](docs/zh-CN/ecosystem/01-getting-started.md) 开始。完整多语言目录见 [docs/README.md](docs/README.md)。

- **配置编写**：[预设说明](docs/zh-CN/presets.md)、[YAML 指南](docs/zh-CN/yaml.md)、[Ontology 指南](docs/zh-CN/ontology.md)、[Ontology 推理与审计查询](docs/zh-CN/ontology-advanced.md)
- **功能手册与实战案例**：[Agent Ecosystem 手册（01–09 章）](docs/zh-CN/ecosystem/README.md)、[案例研究（CS-A–F）](docs/zh-CN/case-studies/README.md)、[运维与恢复指南](docs/zh-CN/operations.md)
- **参考与语言绑定**：[CLI 与 Schema 参考](docs/reference/cli-and-schema.md)、[错误码参考](docs/zh-CN/errors.md)、[架构说明](docs/zh-CN/architecture.md)、[Node.js 绑定](bindings/node/README.zh-CN.md)、[Python 绑定](bindings/python/README.zh-CN.md)
- **设计规范**：[需求规范 (SRS)](docs/design/SRS.md)、[设计原则](docs/design/Philosophy.md)、[术语表](docs/design/Glossary.md)、[实现契约索引](docs/design/contracts/README.md)

## 仓库结构与打包

核心仓库的目录分工如下：

- `crates/`：Rust 核心 workspace
  - `plugness-types`：公共类型与错误码目录
  - `plugness-ir`：规范 IR 与 Schema 校验
  - `plugness-platform`：OS 隔离原语
  - `plugness-core`：策略引擎、运行时、宿主驱动与 CLI
  - `plugness-conformance`：跨入口一致性测试执行器
  - `test-hosts`：测试用确定性宿主模拟器
- `bindings/`：调用同一 Rust 核心的 IPC 客户端
  - [Node.js 绑定](bindings/node/README.zh-CN.md)
  - [Python 绑定](bindings/python/README.zh-CN.md)
- 契约与验证
  - [`spec/`](spec/README.md)：机器可读 IR Schema、API 定义与错误码目录
  - [`conformance/`](conformance/README.md)：跨实现一致性测试向量
  - [`hosts/`](hosts/README.md)：Claude Code 与 Codex 的版本化能力声明
- 文档与示例
  - [`docs/`](docs/README.md)：多语言用户文档与设计规范
  - `examples/`：可直接运行的示例项目
- 工具、CI 与质量保障
  - [`tools/`](tools/README.md)：规范生成、一致性检查与发布打包脚本
  - `ci/`、`.github/`：CI 工作流与模板
  - `fuzz/`：解析器模糊测试套件
  - `eval/`：模型行为评测任务
  - `vendor/`：离线锁定构建依赖

各包构建入口分别为 [Cargo.toml](Cargo.toml)、[bindings/node/package.json](bindings/node/package.json) 和 [bindings/python/plugness/pyproject.toml](bindings/python/plugness/pyproject.toml)。发布打包步骤见 [BUILD-PACKAGES.md](BUILD-PACKAGES.md)，确定性源码归档生成命令如下：

```sh
python tools/release/source-distribution.py --out dist/source.tar
```

## 参与与治理

请阅读 [贡献指南](CONTRIBUTING.md) 了解构建、测试、Conventional Commits 与 DCO 要求。安全漏洞请按 [安全策略](SECURITY.md) 私密上报，协作请遵守 [行为准则](CODE_OF_CONDUCT.md)，版本变更记录在 [CHANGELOG.md](CHANGELOG.md)。本项目采用 [MIT](LICENSE-MIT) 或 [Apache-2.0](LICENSE-APACHE) 双许可（[LICENSE.md](LICENSE.md)）。
