# Plugness

> Languages: **English** | [한국어](README.ko.md) | [简体中文](README.zh-CN.md)

**Plugness** is a declarative, fail-closed harness for running AI agents (Claude Code, Codex) inside deterministic boundaries: policy enforcement, isolated workcells, live runtime controls, and hash-chained audit trails.

Models propose actions, and Plugness decides whether they run. Rules are stored as version-controlled configuration in **Strict YAML** (`plugness-iac`) or **RDF/OWL Ontology** (`plugness-onto`), compiled into one canonical Intermediate Representation (IR), and enforced by a single Rust core.

## Core Principles

1. **Models propose; Plugness decides.** Every tool call, input, output, delegation, and network request is evaluated outside the model as `allow`, `ask`, or `deny`. Prompt instructions are not security controls.
2. **Fail closed by default.** Unmatched requests, scanner failures, missing secrets, or unavailable enforcement levels are denied instead of silently downgraded.
3. **Record before executing.** Every decision and action is appended to a hash-chained Action Trail before execution proceeds.

## Architecture & Components

```text
  YAML project (plugness.yaml)           Ontology project (plugness.onto.ttl)
        │                                          │
        ▼                                          ▼
  plugness-iac (YAML Frontend)          plugness-onto (Ontology Frontend)
  - Strict YAML, packs, merge,          - RDF/Turtle, SHACL shapes,
    rules shorthand, Brief templates      fixed inference, SPARQL audit queries
        │                                          │
        └──────────────► Canonical IR ◄────────────┘
                              │
                              ▼
                   plugness (Rust Core & CLI)
                   - Schema & semantic validation, snapshots, golden images
                   - Policy engine, Shields, Credential Broker, Budget Guard
                   - Workcells, Task Ledger, Live Config, Action Trail
                   - Host drivers (Claude Code, Codex) & Node/Python bindings
```

| Component | Repository | Role | Docs (EN / KO / ZH-CN) |
| --- | --- | --- | --- |
| **`plugness`** (Core) | This repo (`crates/plugness-*`, `bindings/`) | IR schema, policy engine, runtime, host drivers, CLI, Node & Python bindings | [EN](docs/en/README.md) · [KO](docs/ko/README.md) · [ZH-CN](docs/zh-CN/README.md) |
| **`plugness-iac`** | [Plugness-IaC](https://github.com/eastlighting1/Plugness-IaC/blob/main/README.md) | Terraform-style Strict YAML configuration frontend, packs, and presets | [EN](https://github.com/eastlighting1/Plugness-IaC/blob/main/README.md) · [KO](https://github.com/eastlighting1/Plugness-IaC/blob/main/README.ko.md) · [ZH-CN](https://github.com/eastlighting1/Plugness-IaC/blob/main/README.zh-CN.md) |
| **`plugness-onto`** | [Plugness-Onto](https://github.com/eastlighting1/Plugness-Onto/blob/main/README.md) | RDF/Turtle ontology frontend with bounded inference, invariants, and SPARQL audit queries | [EN](https://github.com/eastlighting1/Plugness-Onto/blob/main/README.md) · [KO](https://github.com/eastlighting1/Plugness-Onto/blob/main/README.ko.md) · [ZH-CN](https://github.com/eastlighting1/Plugness-Onto/blob/main/README.zh-CN.md) |

Both configuration frontends target the same 15 resource kinds and produce the same snapshot ID for equivalent semantics. You can convert projects between YAML and Ontology with `plugness convert`.

## Quick Start

Supported platform: **Windows x64** with **Python 3.11+** or **Node.js 20+**. Pick the package that matches the input formats you need:

| Input formats | Python | Node.js |
| --- | --- | --- |
| JSON IR + YAML + Turtle | `uv add plugness` | `npm i plugness` |
| JSON IR only | `uv add plugness-core` | `npm i plugness-core` |
| JSON IR + YAML | `uv add "plugness-core[iac]"` | `npm i plugness-core plugness-iac` |
| JSON IR + Turtle | `uv add "plugness-core[onto]"` | `npm i plugness-core plugness-onto` |

Links: [Direct JSON IR example](examples/direct-ir/README.md) · [PyPI](https://pypi.org/project/plugness/) · [npm](https://www.npmjs.com/package/plugness) · [Windows ZIP](https://github.com/eastlighting1/Plugness/releases)

For project-local installs, prefix the commands below with `uv run` or `npx`.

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

To build and test from source (Rust 1.85+ / edition 2024):

```sh
python assemble.py
cargo test --locked --workspace --features plugness-core/test-fixtures,plugness-platform/test-fixtures
```

> `assemble.py` prepares the Cargo workspace dependencies before building or running tests.

## Documentation

- **Documentation Hub**: [English](docs/en/README.md) | [한국어](docs/ko/README.md) | [简体中文](docs/zh-CN/README.md) | [Full Index](docs/README.md)
- **Authoring Guides**:
  - YAML: [EN](docs/en/yaml.md) · [KO](docs/ko/yaml.md) · [ZH-CN](docs/zh-CN/yaml.md)
  - Ontology: [EN](docs/en/ontology.md) · [KO](docs/ko/ontology.md) · [ZH-CN](docs/zh-CN/ontology.md)
  - Ontology Inference & Audit Queries: [EN](docs/en/ontology-advanced.md) · [KO](docs/ko/ontology-advanced.md) · [ZH-CN](docs/zh-CN/ontology-advanced.md)
  - Presets: [EN](docs/en/presets.md) · [KO](docs/ko/presets.md) · [ZH-CN](docs/zh-CN/presets.md)
- **Operations & Recovery**: [EN](docs/en/operations.md) · [KO](docs/ko/operations.md) · [ZH-CN](docs/zh-CN/operations.md)
- **Agent Ecosystem Manual (Chapters 01–09)**: [EN](docs/en/ecosystem/README.md) · [KO](docs/user/ecosystem/README.md) · [ZH-CN](docs/zh-CN/ecosystem/README.md)
- **Case Studies (CS-A–F)**: [EN](docs/en/case-studies/README.md) · [KO](docs/user/case-studies/README.md) · [ZH-CN](docs/zh-CN/case-studies/README.md)
- **Reference & Specifications**: [CLI & Schema Reference](docs/reference/cli-and-schema.md) · [SRS](docs/design/SRS.md) · [Glossary](docs/design/Glossary.md) · [Philosophy](docs/design/Philosophy.md) · [Contracts Index](docs/design/contracts/README.md)
- **Language Bindings**: [Node.js (`plugness`)](bindings/node/README.md) · [Python (`plugness`)](bindings/python/README.md)

## Repository Layout

| Path | Contents |
| --- | --- |
| [docs/](docs/README.md) | Multilingual guides (`en/`, `ko/`, `zh-CN/`) and audience-specific docs (`user/`, `reference/`, `operations/`, `design/`, `development/`, `history/`) |
| `crates/` | Core Cargo workspace: `plugness-types`, `plugness-ir`, `plugness-platform`, `plugness-core`, `plugness-conformance`, and `test-hosts` |
| `bindings/` | Thin [Node.js](bindings/node/README.md) and [Python](bindings/python/README.md) IPC bindings |
| [spec/](spec/README.md) | Machine-readable contracts: IR schemas, API definitions, and error catalog |
| [conformance/](conformance/README.md) | Implementation-independent conformance vectors and shared scenarios |
| [hosts/](hosts/README.md) | Versioned host capability declarations (Claude Code, Codex) and compatibility matrix (`compat/`) |
| `fuzz/`, `eval/`, `examples/` | Fuzz harnesses (separate Cargo package), evaluation tasks, and example projects |
| [tools/](tools/README.md) | Spec generation, conformance, compatibility, release, audit, benchmark, and product-test tools |
| `ci/`, `.github/` | CI workflows, release/compatibility templates, issue/PR templates, Dependabot |
| `vendor/` | Vendored dependencies for offline locked builds |
| [tracking/](tracking/README.md) | Acceptance records and structural catalogs (raw run evidence is published as a release asset) |

Frontend repositories live separately at [Plugness-IaC](https://github.com/eastlighting1/Plugness-IaC) (YAML packs, presets, parser, and tools) and [Plugness-Onto](https://github.com/eastlighting1/Plugness-Onto) (Turtle/SHACL, bounded inference, invariants, and SPARQL queries).

## Packaging Boundaries

This repository is the core source root. Package entry points are [Cargo.toml](Cargo.toml) (Rust workspace), [bindings/node/package.json](bindings/node/package.json) (Node.js), and [bindings/python/plugness/pyproject.toml](bindings/python/plugness/pyproject.toml) (Python). See [BUILD-PACKAGES.md](BUILD-PACKAGES.md) for release packaging instructions, or run `python tools/release/source-distribution.py --out dist/source.tar` to create a deterministic source archive.

## Contributing & Governance

- [Contributing Guide](CONTRIBUTING.md) (build, tests, Conventional Commits, DCO)
- [Security Policy](SECURITY.md) (private vulnerability reporting)
- [Code of Conduct](CODE_OF_CONDUCT.md)
- [Changelog](CHANGELOG.md)
- License: dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE) ([LICENSE.md](LICENSE.md)).
