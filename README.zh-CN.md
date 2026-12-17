# Plugness

> 语言: [English](README.md) | [한국어](README.ko.md) | **简体中文**

**Plugness** 是一个面向 AI Agent（Claude Code、Codex）的声明式、默认拒绝（fail-closed）运行框架（Harness），提供确定性策略裁决、隔离工作单元（Workcell）、运行时干预控制以及哈希链审计日志（Action Trail）。

模型负责提出操作建议，Plugness 负责做出最终裁决。所有边界与策略均以可版本控制的配置编写——支持 **Strict YAML**（`plugness-iac`）或 **RDF/OWL 本体**（`plugness-onto`）两种前端——并编译为统一的规范中间表示（IR），由单一 Rust 核心一致执行。

## 核心原则

1. **模型提议，Plugness 裁决。** 每一次工具调用、输入、输出、任务委派与网络访问都由模型外部的策略核心裁定为 `allow` / `ask` / `deny`。提示词中的禁止语句不是安全控制。
2. **默认拒绝（Fail Closed）。** 未匹配规则的请求、扫描器报错、缺失密钥或宿主无法满足所需强制级别时，一律拒绝执行，绝不静默降级。
3. **先记录，后执行。** 所有裁决与操作必须先写入只追加的哈希链 Action Trail，写入失败则不予执行。

## 架构与组件

```text
  YAML 项目 (plugness.yaml)               Ontology 项目 (plugness.onto.ttl)
        │                                          │
        ▼                                          ▼
  plugness-iac (YAML 前端)              plugness-onto (本体前端)
  - Strict YAML、Pack、合并、            - RDF/Turtle、SHACL 校验、
    rules 简写、Brief 模板                 固定推理规则、SPARQL 审计查询
        │                                          │
        └──────────────► 规范中间表示 (IR) ◄────────┘
                              │
                              ▼
                   plugness (Rust 核心与 CLI)
                   - Schema 与语义校验、快照、Golden Image
                   - 策略引擎、Shield、Credential Broker、Budget Guard
                   - Workcell、Task Ledger、Live Config、Action Trail
                   - 宿主驱动 (Claude Code / Codex) 与 Node/Python 绑定
```

| 组件 | 路径 | 职责 | 文档 (EN / KO / ZH-CN) |
| --- | --- | --- | --- |
| **`plugness`**（核心） | `.`（`crates/plugness-*`、`bindings/`） | IR 规范、策略引擎、运行时、宿主驱动、CLI 及 Node/Python 绑定 | [EN](docs/en/README.md) · [KO](docs/ko/README.md) · [ZH-CN](docs/zh-CN/README.md) |
| **`plugness-iac`** | [plugness-iac/](https://github.com/eastlighting1/Plugness-IaC/blob/main/README.zh-CN.md) | Terraform 风格的 Strict YAML 配置前端、Pack 与预设 | [EN](https://github.com/eastlighting1/Plugness-IaC/blob/main/README.md) · [KO](https://github.com/eastlighting1/Plugness-IaC/blob/main/README.ko.md) · [ZH-CN](https://github.com/eastlighting1/Plugness-IaC/blob/main/README.zh-CN.md) |
| **`plugness-onto`** | [plugness-onto/](https://github.com/eastlighting1/Plugness-Onto/blob/main/README.zh-CN.md) | 支持有界推理、不变量与 SPARQL 审计查询的 RDF/Turtle 本体前端 | [EN](https://github.com/eastlighting1/Plugness-Onto/blob/main/README.md) · [KO](https://github.com/eastlighting1/Plugness-Onto/blob/main/README.ko.md) · [ZH-CN](https://github.com/eastlighting1/Plugness-Onto/blob/main/README.zh-CN.md) |

两种前端面向相同的 15 种资源类型；语义等价的配置会生成完全相同的快照 ID，并可通过 `plugness convert` 经由 IR 双向转换。

## 快速开始

Windows x64 需要 Python 3.11+ 或 Node.js 20+。请选择一种安装方式。

| 输入格式 | Python | Node.js |
| --- | --- | --- |
| JSON IR + YAML + Turtle | `uv add plugness` | `npm i plugness` |
| JSON IR | `uv add plugness-core` | `npm i plugness-core` |
| JSON IR + YAML | `uv add "plugness-core[iac]"` | `npm i plugness-core plugness-iac` |
| JSON IR + Turtle | `uv add "plugness-core[onto]"` | `npm i plugness-core plugness-onto` |

[JSON IR](examples/direct-ir/README.md) · [PyPI](https://pypi.org/project/plugness/) · [npm](https://www.npmjs.com/package/plugness) · [ZIP](https://github.com/eastlighting1/Plugness/releases)

本地安装后，请使用 `uv run plugness` 或 `npx plugness` 运行以下命令。

```powershell
# 1. 使用预设初始化项目（YAML 或 Ontology）
mkdir my-project
plugness --root my-project init --frontend yaml --preset readonly
# 或: plugness --root my-project init --frontend onto --preset readonly

# 2. 锁定内置 Pack 哈希并校验配置
plugness --root my-project pack lock
plugness --root my-project validate

```

使用 `plugness-core` 0.1.5 的 `readonly` 预设时，即使 `validate` 成功，`plan` 仍可能报告 `PLG-6013`。`limits/operator-deny-bash` 规则检查 Bash 未提供的 `argv`，因此无法通过该规则阻止 Bash 执行。后续版本已修复此问题。

```powershell
# 3. 查看宿主控制要求并实测强制执行级别
plugness --root my-project plan --host codex
plugness --root my-project doctor --probe --host codex
```

从源码构建与测试（Rust 1.85+ / edition 2024）：

```sh
python assemble.py
cargo test --locked --workspace --features plugness-core/test-fixtures,plugness-platform/test-fixtures
```

## 文档导航

- **文档中心**：[English](docs/en/README.md) | [한국어](docs/ko/README.md) | [简体中文](docs/zh-CN/README.md) | [完整目录](docs/README.md)
- **配置编写指南**：
  - YAML：[EN](docs/en/yaml.md) · [KO](docs/ko/yaml.md) · [ZH-CN](docs/zh-CN/yaml.md)
  - Ontology：[EN](docs/en/ontology.md) · [KO](docs/ko/ontology.md) · [ZH-CN](docs/zh-CN/ontology.md)
  - Ontology 推理与审计查询：[EN](docs/en/ontology-advanced.md) · [KO](docs/ko/ontology-advanced.md) · [ZH-CN](docs/zh-CN/ontology-advanced.md)
  - 预设说明：[EN](docs/en/presets.md) · [KO](docs/ko/presets.md) · [ZH-CN](docs/zh-CN/presets.md)
- **运维与恢复**：[EN](docs/en/operations.md) · [KO](docs/ko/operations.md) · [ZH-CN](docs/zh-CN/operations.md)
- **Agent Ecosystem 功能手册（01–09 章）**：[EN](docs/en/ecosystem/README.md) · [KO](docs/user/ecosystem/README.md) · [ZH-CN](docs/zh-CN/ecosystem/README.md)
- **案例研究（CS-A–F）**：[EN](docs/en/case-studies/README.md) · [KO](docs/user/case-studies/README.md) · [ZH-CN](docs/zh-CN/case-studies/README.md)
- **参考与规范**：[CLI 与 Schema 参考](docs/reference/cli-and-schema.md) · [需求规范 (SRS)](docs/design/SRS.md) · [术语表](docs/design/Glossary.md) · [设计原则](docs/design/Philosophy.md) · [实现契约索引](docs/design/contracts/README.md)
- **语言绑定**：[Node.js (`plugness`)](bindings/node/README.zh-CN.md) · [Python (`plugness`)](bindings/python/README.zh-CN.md)

## 仓库结构

| 路径 | 内容 |
| --- | --- |
| [docs/](docs/README.md) | 多语言（`en/`、`ko/`、`zh-CN/`）与按读者分类的文档（`user/`、`reference/`、`operations/`、`design/`、`development/`、`history/`） |
| `crates/` (`python assemble.py`) | 单一 Cargo workspace：核心（`plugness-*`）、YAML 前端（`iac-*`）、本体前端（`onto-*`、`plugness-frontend-onto`）、测试宿主（`test-hosts`） |
| `bindings/` | [Node.js](bindings/node/README.zh-CN.md) 与 [Python](bindings/python/README.zh-CN.md) 绑定 |
| [spec/](spec/README.md) | 机器可读契约：IR / YAML / Ontology Schema、API 与错误码目录 |
| [conformance/](conformance/README.md) | 与实现无关的一致性测试向量与共享场景 |
| [hosts/](hosts/README.md) | 宿主（Claude Code、Codex）能力声明与兼容性矩阵（`compat/`） |
| [plugness-iac/](https://github.com/eastlighting1/Plugness-IaC/blob/main/README.zh-CN.md) | YAML 前端 Pack、预设、语法语料与专用工具 |
| [plugness-onto/](https://github.com/eastlighting1/Plugness-Onto/blob/main/README.zh-CN.md) | 本体前端查询、推理规则、不变量、语料与专用工具 |
| `fuzz/`、`eval/`、`examples/` | Fuzz 测试套件（独立 Cargo 包）、模型评测任务与示例项目 |
| [tools/](tools/README.md) | 规范生成、一致性、兼容性、发布、审计、基准与回归测试工具 |
| `ci/`、`.github/` | CI 工作流、发布与兼容性模板、Issue/PR 模板、Dependabot |
| `vendor/` | 离线锁定构建所需的 vendored 依赖 |
| [tracking/](tracking/README.md) | 验收记录与结构目录（原始运行证据作为 Release 资产发布） |

## 打包边界

本目录为源码根目录。各包构建入口分别为 [Cargo.toml](Cargo.toml)（Rust workspace）、[bindings/node/package.json](bindings/node/package.json)（Node.js）和 [bindings/python/plugness/pyproject.toml](bindings/python/plugness/pyproject.toml)（Python）。可使用 `python tools/release/source-distribution.py --out dist/source.tar` 生成确定性源码归档。

## 参与与治理

- [贡献指南](CONTRIBUTING.md)（构建、测试、Conventional Commits、DCO）
- [安全策略](SECURITY.md)（私密漏洞报告流程）
- [行为准则](CODE_OF_CONDUCT.md)
- [变更日志](CHANGELOG.md)
- 许可证：[MIT](LICENSE-MIT) 或 [Apache-2.0](LICENSE-APACHE) 双许可（[LICENSE.md](LICENSE.md)）。
