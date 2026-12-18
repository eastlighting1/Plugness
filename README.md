<h1 align="center">Plugness</h1>

<p align="center">
  <strong>A Declarative Execution Harness, Policy Runtime, and Hash-Chained Audit Trail for AI Coding Agents.</strong>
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
  <a href="#core-principles">Core Principles</a> |
  <a href="#quick-start">Quick Start</a> |
  <a href="#architecture--components">Architecture &amp; Components</a> |
  <a href="#documentation">Documentation</a> |
  <a href="#repository-layout--packaging">Repository Layout &amp; Packaging</a>
</p>

<p align="center">
  <strong>English</strong> · <a href="https://github.com/eastlighting1/Plugness/blob/main/README.ko.md">한국어</a> · <a href="https://github.com/eastlighting1/Plugness/blob/main/README.zh-CN.md">简体中文</a>
</p>

**Plugness** is a declarative harness for running AI agents such as Claude Code and Codex inside deterministic boundaries. Instead of relying on prompt instructions to keep an agent in check, a Rust core outside the model enforces tool policies, isolated workcells, live runtime controls, and hash-chained audit trails.

Models propose actions, and Plugness decides whether each action runs. You write all rules as version-controlled configuration in Strict YAML or RDF/OWL Ontology. Both frontends compile to the same canonical Intermediate Representation (IR) and produce identical snapshot IDs for equivalent semantics, so teams can choose the format that fits them and convert between the two with `plugness convert`.

## Core Principles

Every boundary in Plugness follows three rules:

1. **Models propose; Plugness decides.** Every tool call, input, output, delegation, and network request is evaluated outside the model as `allow`, `ask`, or `deny`.
2. **Fail closed by default.** Unmatched requests, scanner errors, missing secrets, or unavailable enforcement levels are denied rather than silently downgraded.
3. **Record before executing.** Every decision and action is appended to a hash-chained Action Trail before execution proceeds; a trail write failure blocks the action.

## Architecture & Components

Plugness separates configuration authoring from runtime enforcement around a canonical IR. Frontends run during validation, planning, freezing, and session startup, while the runtime executes directly against immutable compiled snapshots.

```mermaid
flowchart TD
    Y["YAML Project (plugness.yaml)"] --> IAC["plugness-iac (YAML Frontend)"]
    O["Ontology Project (plugness.onto.ttl)"] --> ONTO["plugness-onto (Ontology Frontend)"]
    IAC --> IR["Canonical IR (15 Resource Kinds)"]
    ONTO --> IR
    IR --> CORE["plugness Core & CLI (Rust)"]
    CORE --> VAL["Validation · Snapshots · Golden Images"]
    CORE --> RT["Policy Engine · Shields · Workcell · Action Trail"]
    CORE --> HOST["Claude Code · Codex Drivers & Node/Python Bindings"]
```

The project is organized into three repositories:

- **`plugness` (this repository)**: Rust core, IR schemas, policy engine, runtime, host drivers, CLI, and Node.js/Python bindings. Start with the [Documentation Hub](docs/en/README.md).
- **[`Plugness-IaC`](https://github.com/eastlighting1/Plugness-IaC/blob/main/README.md)**: Strict YAML configuration frontend with bundled packs, starter presets, and strict parser.
- **[`Plugness-Onto`](https://github.com/eastlighting1/Plugness-Onto/blob/main/README.md)**: RDF/Turtle ontology frontend with SHACL validation, bounded inference, invariants, and read-only SPARQL audit queries.

## Quick Start

Prebuilt packages currently support **Windows x64** with **Python 3.11+** or **Node.js 20+**. Install the package that matches the input formats you need:

| Input formats | Python | Node.js |
| --- | --- | --- |
| JSON IR + YAML + Turtle | `uv add plugness` | `npm i plugness` |
| JSON IR only | `uv add plugness-core` | `npm i plugness-core` |
| JSON IR + YAML | `uv add "plugness-core[iac]"` | `npm i plugness-core plugness-iac` |
| JSON IR + Turtle | `uv add "plugness-core[onto]"` | `npm i plugness-core plugness-onto` |

To run compiled JSON IR without a frontend, see the [Direct JSON IR example](examples/direct-ir/README.md). Packages are also available on [PyPI](https://pypi.org/project/plugness/), [npm](https://www.npmjs.com/package/plugness), and [GitHub Releases](https://github.com/eastlighting1/Plugness/releases).

For project-local installs, prefix the commands below with `uv run` or `npx`.

```sh
# 1. Initialize a project from a preset (YAML or Ontology)
mkdir my-project
plugness --root my-project init --frontend yaml --preset readonly
# Or with Ontology: plugness --root my-project init --frontend onto --preset readonly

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

New to Plugness? Start with the [10-Minute Hands-On Walkthrough](examples/quickstart-walkthrough/README.md), the [Documentation Hub](docs/en/README.md), or [Chapter 1: Getting Started](docs/en/ecosystem/01-getting-started.md). The full multilingual index is in [docs/README.md](docs/README.md).

- **Authoring**: [Presets](docs/en/presets.md), [YAML Guide](docs/en/yaml.md), [Ontology Guide](docs/en/ontology.md), [Ontology Inference & Audit Queries](docs/en/ontology-advanced.md)
- **Manual & Real-World Usage**: [Agent Ecosystem Manual (Chapters 01–09)](docs/en/ecosystem/README.md), [Case Studies (CS-A–F)](docs/en/case-studies/README.md), [Operations & Recovery](docs/en/operations.md)
- **Reference & Bindings**: [CLI & Schema Reference](docs/reference/cli-and-schema.md), [Error Codes](docs/en/errors.md), [Architecture](docs/en/architecture.md), [Node.js Binding](bindings/node/README.md), [Python Binding](bindings/python/README.md)
- **Specifications**: [SRS](docs/design/SRS.md), [Design Philosophy](docs/design/Philosophy.md), [Glossary](docs/design/Glossary.md), [Contracts Index](docs/design/contracts/README.md)

## Repository Layout & Packaging

The core repository is organized as follows:

- `crates/`: Rust core workspace
  - `plugness-types`: shared identifiers and error catalog
  - `plugness-ir`: canonical IR and schema validation
  - `plugness-platform`: OS isolation primitives
  - `plugness-core`: policy engine, runtime, host drivers, and CLI
  - `plugness-conformance`: cross-surface conformance runner
  - `test-hosts`: deterministic host simulators for testing
- `bindings/`: IPC clients sharing the same Rust core
  - [Node.js binding](bindings/node/README.md)
  - [Python binding](bindings/python/README.md)
- Contracts & verification
  - [`spec/`](spec/README.md): machine-readable IR schemas, API definitions, and error catalog
  - [`conformance/`](conformance/README.md): implementation-independent conformance vectors
  - [`hosts/`](hosts/README.md): versioned Claude Code and Codex capability declarations
- Docs & examples
  - [`docs/`](docs/README.md): multilingual user guides and design specifications
  - `examples/`: ready-to-run sample projects
- Tooling, CI & quality
  - [`tools/`](tools/README.md): spec generators, conformance checks, and release scripts
  - `ci/`, `.github/`: CI workflows and templates
  - `fuzz/`: parser fuzz harnesses
  - `eval/`: behavioral evaluation tasks
  - `vendor/`: vendored dependencies for offline locked builds

Package entry points are [Cargo.toml](Cargo.toml), [bindings/node/package.json](bindings/node/package.json), and [bindings/python/plugness/pyproject.toml](bindings/python/plugness/pyproject.toml). See [BUILD-PACKAGES.md](BUILD-PACKAGES.md) for release packaging steps, or build a deterministic source archive:

```sh
python tools/release/source-distribution.py --out dist/source.tar
```

## Contributing & Governance

Read the [Contributing Guide](CONTRIBUTING.md) for build setup, tests, Conventional Commits, and DCO requirements. Report vulnerabilities privately via the [Security Policy](SECURITY.md), review the [Code of Conduct](CODE_OF_CONDUCT.md), and track user-visible changes in [CHANGELOG.md](CHANGELOG.md). Plugness is dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE) ([LICENSE.md](LICENSE.md)).
