# Plugness

> Languages: **English** | [한국어](README.ko.md) | [简体中文](README.zh-CN.md)

**Plugness** is a declarative, fail-closed harness for running AI agents such as Claude Code and Codex inside deterministic boundaries. Instead of relying on prompt instructions to keep an agent in check, Plugness enforces tool policies, isolated workcells, live runtime controls, and hash-chained audit trails from a single Rust core outside the model.

Models propose actions, and Plugness decides whether each action runs. You write all rules as version-controlled configuration in either **Strict YAML** (`plugness-iac`) or **RDF/OWL Ontology** (`plugness-onto`). Both frontends compile to the same canonical Intermediate Representation (IR) and produce identical snapshot IDs for equivalent semantics, so teams can choose the authoring style that fits them and even convert projects back and forth with `plugness convert`.

## Core Principles

Every boundary in Plugness follows three non-negotiable rules. First, **models propose and Plugness decides**: every tool call, input, output, delegation, and network request is evaluated outside the model as `allow`, `ask`, or `deny`. Second, **everything fails closed by default**: unmatched requests, scanner errors, missing secrets, or unavailable enforcement levels are denied rather than silently weakened. Third, **Plugness records before executing**: each decision and action is appended to a hash-chained Action Trail before execution proceeds, and a trail write failure blocks the action.

## Architecture & Components

Plugness separates configuration authoring from runtime enforcement around a canonical IR. Configuration frontends run during validation, planning, freezing, and session startup, while the runtime core executes directly against immutable compiled snapshots.

```mermaid
flowchart TD
    Y["YAML Project (plugness.yaml)"] --> IAC["plugness-iac (Strict YAML, Packs, Merge, Rules)"]
    O["Ontology Project (plugness.onto.ttl)"] --> ONTO["plugness-onto (Turtle, SHACL, Inference, SPARQL)"]
    IAC --> IR["Canonical IR (15 Resource Kinds)"]
    ONTO --> IR
    IR --> CORE["plugness Core & CLI (Rust)"]
    CORE --> VAL["Validation, Snapshots & Golden Images"]
    CORE --> RT["Policy Engine, Shields, Broker, Budget, Workcell, Action Trail"]
    CORE --> HOST["Host Drivers (Claude Code, Codex) & Node/Python Bindings"]
```

The system is split across three repositories. This repository (**`plugness`**) contains the Rust core, IR schemas, policy engine, runtime, host drivers, CLI, and Node.js/Python bindings ([EN](docs/en/README.md) · [KO](docs/ko/README.md) · [ZH-CN](docs/zh-CN/README.md)). The YAML frontend lives in [**`Plugness-IaC`**](https://github.com/eastlighting1/Plugness-IaC/blob/main/README.md) with its bundled packs, starter presets, and strict parser ([EN](https://github.com/eastlighting1/Plugness-IaC/blob/main/README.md) · [KO](https://github.com/eastlighting1/Plugness-IaC/blob/main/README.ko.md) · [ZH-CN](https://github.com/eastlighting1/Plugness-IaC/blob/main/README.zh-CN.md)). The RDF/Turtle frontend lives in [**`Plugness-Onto`**](https://github.com/eastlighting1/Plugness-Onto/blob/main/README.md) with SHACL shapes, bounded inference, invariants, and read-only SPARQL audit queries ([EN](https://github.com/eastlighting1/Plugness-Onto/blob/main/README.md) · [KO](https://github.com/eastlighting1/Plugness-Onto/blob/main/README.ko.md) · [ZH-CN](https://github.com/eastlighting1/Plugness-Onto/blob/main/README.zh-CN.md)).

## Quick Start

Plugness currently ships prebuilt packages for **Windows x64** with **Python 3.11+** or **Node.js 20+**. Choose the package that matches the input formats you plan to use:

| Input formats | Python | Node.js |
| --- | --- | --- |
| JSON IR + YAML + Turtle | `uv add plugness` | `npm i plugness` |
| JSON IR only | `uv add plugness-core` | `npm i plugness-core` |
| JSON IR + YAML | `uv add "plugness-core[iac]"` | `npm i plugness-core plugness-iac` |
| JSON IR + Turtle | `uv add "plugness-core[onto]"` | `npm i plugness-core plugness-onto` |

You can also inspect the [Direct JSON IR example](examples/direct-ir/README.md) or download packages from [PyPI](https://pypi.org/project/plugness/), [npm](https://www.npmjs.com/package/plugness), or [GitHub Releases (Windows ZIP)](https://github.com/eastlighting1/Plugness/releases). For project-local installs, prefix the commands below with `uv run` or `npx`.

```sh
# 1. Initialize a project from a preset (YAML or Ontology)
mkdir my-project
plugness --root my-project init --frontend yaml --preset readonly
# or: plugness --root my-project init --frontend onto --preset readonly

# 2. Lock bundled pack hashes and validate configuration
plugness --root my-project pack lock
plugness --root my-project validate

# 3. Inspect host requirements and probe measured enforcement
plugness --root my-project plan --host codex
plugness --root my-project doctor --probe --host codex
```

To build and test from source (Rust 1.85+ / edition 2024), prepare the Cargo workspace with `assemble.py` first:

```sh
python assemble.py
cargo test --locked --workspace --features plugness-core/test-fixtures,plugness-platform/test-fixtures
```

## Documentation

Start at the [Documentation Hub](docs/en/README.md) ([한국어](docs/ko/README.md) · [简体中文](docs/zh-CN/README.md) · [Full Index](docs/README.md)).

For configuration authoring, see the YAML guide ([EN](docs/en/yaml.md) · [KO](docs/ko/yaml.md) · [ZH-CN](docs/zh-CN/yaml.md)), Ontology guide ([EN](docs/en/ontology.md) · [KO](docs/ko/ontology.md) · [ZH-CN](docs/zh-CN/ontology.md)), Ontology inference & audit queries ([EN](docs/en/ontology-advanced.md) · [KO](docs/ko/ontology-advanced.md) · [ZH-CN](docs/zh-CN/ontology-advanced.md)), and Presets overview ([EN](docs/en/presets.md) · [KO](docs/ko/presets.md) · [ZH-CN](docs/zh-CN/presets.md)).

For day-to-day operations, deeper walkthroughs, and real-world architectures, read the Operations & Recovery guide ([EN](docs/en/operations.md) · [KO](docs/ko/operations.md) · [ZH-CN](docs/zh-CN/operations.md)), the 9-chapter Agent Ecosystem Manual ([EN](docs/en/ecosystem/README.md) · [KO](docs/user/ecosystem/README.md) · [ZH-CN](docs/zh-CN/ecosystem/README.md)), and Case Studies CS-A through CS-F ([EN](docs/en/case-studies/README.md) · [KO](docs/user/case-studies/README.md) · [ZH-CN](docs/zh-CN/case-studies/README.md)).

For exact fields, contracts, and programmatic access, see the [CLI & Schema Reference](docs/reference/cli-and-schema.md), [SRS](docs/design/SRS.md), [Glossary](docs/design/Glossary.md), [Philosophy](docs/design/Philosophy.md), [Contracts Index](docs/design/contracts/README.md), and the [Node.js](bindings/node/README.md) and [Python](bindings/python/README.md) binding guides.

## Repository Layout & Packaging

Inside this core repository, `crates/` holds the Rust workspace (`plugness-types`, `plugness-ir`, `plugness-platform`, `plugness-core`, `plugness-conformance`, and `test-hosts`), and `bindings/` provides the thin [Node.js](bindings/node/README.md) and [Python](bindings/python/README.md) IPC clients. Machine-readable schemas, API definitions, and the error catalog live in [spec/](spec/README.md), while [conformance/](conformance/README.md) stores implementation-independent test vectors and [hosts/](hosts/README.md) declares versioned Claude Code and Codex capability profiles.

Supporting assets are grouped into [docs/](docs/README.md) (multilingual guides, specs, and development docs), `fuzz/`, `eval/`, `examples/`, [tools/](tools/README.md), `ci/`, `.github/`, `vendor/` (offline locked build dependencies), and [tracking/](tracking/README.md) (acceptance records and structural catalogs; raw run evidence ships as a release asset).

Package entry points are [Cargo.toml](Cargo.toml), [bindings/node/package.json](bindings/node/package.json), and [bindings/python/plugness/pyproject.toml](bindings/python/plugness/pyproject.toml). See [BUILD-PACKAGES.md](BUILD-PACKAGES.md) for release packaging steps, or build a deterministic source archive with `python tools/release/source-distribution.py --out dist/source.tar`.

## Contributing & Governance

Read the [Contributing Guide](CONTRIBUTING.md) for build setup, tests, Conventional Commits, and DCO requirements. Report vulnerabilities privately via the [Security Policy](SECURITY.md), review the [Code of Conduct](CODE_OF_CONDUCT.md), and track user-visible changes in [CHANGELOG.md](CHANGELOG.md). Plugness is dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE) ([LICENSE.md](LICENSE.md)).
