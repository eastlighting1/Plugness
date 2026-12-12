# Plugness

[![CI](https://github.com/eastlighting1/plugness/actions/workflows/ci.yml/badge.svg)](https://github.com/eastlighting1/plugness/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/eastlighting1/plugness)](https://github.com/eastlighting1/plugness/releases)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](LICENSE.md)
[![Rust 1.85+](https://img.shields.io/badge/rust-1.85%2B-orange.svg)](Cargo.toml)

Declarative execution harness, policy runtime, and hash-chained audit trail for AI coding agents.

Plugness sits between declarative project configurations and AI agent hosts (such as Claude Code and Codex). Rather than relying on prompt instructions to restrict agent behavior, Plugness compiles configurations into a canonical Intermediate Representation (IR), evaluates every tool request through a Rust policy core, and records every decision before execution.

## Core Principles

1. **Models propose; Plugness decides.** Every tool invocation is evaluated by the policy core as allow, deny, or approval-required. Prompt text is not an access control.
2. **Default deny.** Unmatched requests, failed checks, and timed-out extensions fail closed.
3. **Record before acting.** Decisions and actions are written to an append-only, hash-chained Action Trail before execution proceeds; if logging fails, the action does not run.

## Key Features

- **Declarative Configuration & Shared IR** — Author policies and agent environments in strict YAML ([`plugness-iac`](https://github.com/eastlighting1/plugness-iac)) or RDF/Turtle Ontology ([`plugness-onto`](https://github.com/eastlighting1/plugness-onto)). Both frontends compile to the same canonical IR and support bidirectional conversion (`plugness convert`).
- **Agent Definitions & Boundaries** — Define `Project`, `Domain`, `Blueprint`, `Brief`, `Class`, `Workcell`, and `Tool Port` resources, enforced with `Tool Fence`, `Action Policy`, `Input`/`Output Shield`, `Credential Broker`, and `Project.limits`.
- **Controlled External Access** — Configure `Web Gate`, `Egress Proxy`, `Private Connector` (`sql`, `http`, `command`, `file`, `mcp`), `Knowledge Index`, `Result Cache`, and sandboxed `Extension` plugins.
- **Delegation & Live Intervention** — Manage multi-agent work with `Dispatch Table`, `Task Ledger`, `Output Check`, `Artifact Store`, `Live Config` (change grades and P1–P4 apply points), `Agent Control` (`stop`, `pause`, `resume`, `steer`, `change-class`), and `Human Attach`.
- **Auditability & Verification** — Inspect hash-chained trails (`plugness trail verify`, `query`, `replay`), pin snapshots (`plugness freeze`, `golden verify`), check host enforcement levels (`plugness doctor`), and review execution plans (`plugness plan`).
- **CLI & Language Bindings** — Ships the `plugness` CLI along with thin async IPC clients for Python (`3.11+`) and Node.js (`20+`). All policy evaluation and validation stay in Rust.

## Repositories

Plugness is split across three coordinated repositories that assemble into a single Cargo workspace for source builds:

| Repository | Role | Primary Artifacts |
| --- | --- | --- |
| [`eastlighting1/plugness`](https://github.com/eastlighting1/plugness) | Core runtime, CLI, IR, Python & Node bindings, docs, release packaging | `plugness`, PyPI `plugness`, npm `plugness`, Windows x64 bundle |
| [`eastlighting1/plugness-iac`](https://github.com/eastlighting1/plugness-iac) | Strict YAML frontend, JSON schemas, reusable packs & presets | `plugness-frontend-yaml` |
| [`eastlighting1/plugness-onto`](https://github.com/eastlighting1/plugness-onto) | RDF/Turtle ontology frontend, vocabulary, SHACL shapes & audit queries | `plugness-frontend-onto`, `plugness-onto` |

## Installation

Prebuilt packages currently target **Windows x64** and bundle `plugness`, `plugness-frontend-yaml`, `plugness-frontend-onto`, `plugness-onto`, `frontends.lock`, and host manifests together. Model host CLIs (`claude`, `codex`) and provider credentials are installed and configured separately.

### GitHub Releases (Windows x64 Bundle)

Download `plugness-<version>-windows-x64.zip` and verify `SHA256SUMS.txt` from the [Releases](https://github.com/eastlighting1/plugness/releases) page, then extract and add the directory to `PATH`.

### Python (Windows x64, Python 3.11+)

```sh
pip install plugness
plugness --help
```

### Node.js (Windows x64, Node.js 20+)

```sh
npm install -g plugness
plugness --help
```

> **Linux and other platforms:** Build from source using the instructions below.

## Quick Start

Initialize a new project using one of the built-in presets (`starter`, `readonly`, `code-worker`, `reviewer`, `net-closed`, `shield-basic`, `multi-agent`):

```sh
plugness --root my-project init --preset readonly
cd my-project
plugness pack lock
plugness validate
plugness doctor
```

Or author a minimal two-file YAML project directly:

`plugness.yaml`

```yaml
apiVersion: plugness/v1alpha1
kind: Project
metadata:
  name: guide
spec:
  use: [plugness:pack/starter@1]
```

`.plugness/blueprints/worker.yaml`

```yaml
apiVersion: plugness/v1alpha1
kind: Blueprint
metadata:
  name: worker
spec:
  use: [plugness:pack/readonly@1]
  instructions: Read the project and report findings.
```

Then validate, inspect the compiled policy, or review a host execution plan:

```sh
plugness validate
plugness explain --compile
plugness plan --host codex
```

See [examples/harness-code-project](examples/harness-code-project/README.md) for a fuller code-worker configuration example.

## Building from Source

Because the 22 Rust crates are split across three repositories that share a single root `Cargo.toml` and `Cargo.lock`, assemble the workspace in a **fresh disposable checkout** before building.

**Prerequisites:** Python 3.11+, Rust 1.85+ (edition 2024), Git.

```sh
git clone https://github.com/eastlighting1/plugness.git plugness-build
cd plugness-build
python assemble.py
cargo build --release --locked -p plugness-core --bin plugness
```

To build the core and both frontends together:

```sh
cargo build --release --locked \
  -p plugness-core -p iac-protocol -p plugness-frontend-onto \
  --bin plugness --bin plugness-frontend-yaml --bin plugness-frontend-onto --bin plugness-onto
```

To run the workspace test suite (matching CI):

```sh
cargo build --locked -p plugness-core --features test-fixtures --bin plugness-test-codex
cargo build --locked -p plugness-test-hosts --bins
PLUGNESS_TEST_CODEX_EXE="$PWD/target/debug/plugness-test-codex" \
  cargo test --locked --workspace --features plugness-core/test-fixtures,plugness-platform/test-fixtures
```

For Windows x64 bundle packaging, Python wheels, npm tarballs, and release automation, see [BUILD-PACKAGES.md](BUILD-PACKAGES.md).

## Repository Structure

| Path | Description |
| --- | --- |
| [`crates/`](crates/) | Core Rust crates (`plugness-core`, `plugness-ir`, `plugness-types`, `plugness-platform`, `plugness-conformance`, `test-hosts`) |
| `bindings/` | Language bindings: [Python](bindings/python/pyproject.toml) (`bindings/python/`) and [Node.js](bindings/node/package.json) (`bindings/node/`) |
| [`spec/`](spec/README.md) | Machine-readable contracts: IR schemas, API definitions, error catalog, and report schemas |
| [`conformance/`](conformance/README.md) | Implementation-independent golden vectors and shared test scenarios |
| [`hosts/`](hosts/README.md) | Host capability manifests (`claude.yaml`, `codex.yaml`) and compatibility matrices |
| [`docs/`](docs/README.md) | User guides, CLI & schema reference, operations, design specs (SRS/RFCs), and development docs |
| [`examples/`](examples/harness-code-project/README.md) | Sample Plugness project (`harness-code-project`) |
| [`tools/`](tools/README.md) | Development, conformance, compatibility, audit, benchmark, and release utilities |
| `ci/`, `.github/` | GitHub Actions CI & release workflows (`ci.yml`, `release.yml`), MSRV/deny configs, templates |
| `fuzz/`, `eval/` | Fuzz harnesses and model evaluation scripts |
| `vendor/` | Vendored source patches required for locked builds |
| `tracking/` | Development reviews, structural catalogs, and verification ledgers |

### Core Crates

| Crate | Purpose |
| --- | --- |
| `plugness-core` | Effectful runtime services, policy enforcement, trail/ledger/IPC daemon, and the `plugness` CLI |
| `plugness-ir` | Pure IR parsing, normalization, validation, and policy evaluation (no I/O) |
| `plugness-types` | Dependency-free core value types (`Duration`, `Level`, `Permille`, `UsdAmount`, error codes) |
| `plugness-platform` | Native OS file-security boundary (directory pinning, reparse-point rejection) |
| `plugness-conformance` | Pure conformance output normalization |
| `test-hosts` | Scripted test host simulators (for testing only; not evidence of real host enforcement) |

## Documentation

Detailed user and design documentation is available under [`docs/`](docs/README.md) *(currently written in Korean)*:

- [Documentation Index](docs/README.md)
- [Agent Ecosystem User Guide](docs/user/ecosystem/README.md) & [Case Studies](docs/user/case-studies/README.md)
- Authoring Guides: [YAML](docs/user/yaml.md) · [Ontology](docs/user/ontology.md) · [Ontology Inference & Audit Queries](docs/user/ontology-advanced.md) · [Presets](docs/user/presets.md)
- [CLI & Schema Reference](docs/reference/cli-and-schema.md)
- [Runtime Operations](docs/operations/runtime-operations.md)
- Design: [Requirements (SRS)](docs/design/SRS.md) · [Philosophy](docs/design/Philosophy.md) · [Glossary](docs/design/Glossary.md)

## Status

Plugness is in early pre-1.0 development (`0.1.0`). Configuration validation, policy evaluation, Action Trail, Task Ledger, and dual-frontend compilation are implemented and tested; actual host enforcement levels depend on the installed host and OS capabilities reported by `plugness doctor`. Breaking changes may occur in `0.x` releases and are tracked in [CHANGELOG.md](CHANGELOG.md).

## Contributing & Security

- **Contributing:** See [CONTRIBUTING.md](CONTRIBUTING.md) for build setup, testing, Conventional Commits, and DCO sign-off.
- **Security:** Please report security vulnerabilities privately via GitHub Security Advisories — see [SECURITY.md](SECURITY.md).
- **Code of Conduct:** [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md)
- **Changelog:** [CHANGELOG.md](CHANGELOG.md)

## License

Dual-licensed under either the [MIT License](LICENSE-MIT) or the [Apache License, Version 2.0](LICENSE-APACHE), at your option. See [LICENSE.md](LICENSE.md) for details.
