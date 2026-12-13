# Plugness

**A Declarative Execution Harness, Policy Runtime, and Hash-Chained Audit Trail for AI Coding Agents.**

[![PyPI version](https://img.shields.io/pypi/v/plugness)](https://pypi.org/project/plugness/) [![npm version](https://img.shields.io/npm/v/plugness)](https://www.npmjs.com/package/plugness) ![alpha](https://img.shields.io/badge/status-alpha-D97706) ![rust-engine](https://img.shields.io/badge/engine-Rust-CE412B) ![local-first](https://img.shields.io/badge/focus-local--first-0F766E) [![MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT_OR_Apache--2.0-4B5563)](https://github.com/eastlighting1/Plugness/blob/v0.1.5/LICENSE.md)

[![CI](https://github.com/eastlighting1/plugness/actions/workflows/ci.yml/badge.svg)](https://github.com/eastlighting1/plugness/actions/workflows/ci.yml) [![Release](https://github.com/eastlighting1/plugness/actions/workflows/release.yml/badge.svg)](https://github.com/eastlighting1/plugness/actions/workflows/release.yml)

[Why Plugness](https://github.com/eastlighting1/Plugness/blob/v0.1.5/README.md#why-plugness) | [Quickstart](https://github.com/eastlighting1/Plugness/blob/v0.1.5/README.md#quickstart) | [API Overview](https://github.com/eastlighting1/Plugness/blob/v0.1.5/README.md#api-overview) | [Architecture](https://github.com/eastlighting1/Plugness/blob/v0.1.5/README.md#architecture) | [Docs Map](https://github.com/eastlighting1/Plugness/blob/v0.1.5/README.md#documentation-map)

**English** | [한국어](https://github.com/eastlighting1/Plugness/blob/v0.1.5/README.ko.md)

`Plugness` is a local-first execution harness and policy runtime for AI coding agents (Claude Code, Codex). Unlike prompt-based guardrails that ask models to behave politely, **Plugness compiles declarative YAML or RDF/Turtle configurations into a canonical IR, evaluates every tool call through a Rust policy core, default-denies unknown actions, and records every decision to a hash-chained audit trail before execution**.

## Quickstart

### Install

Prebuilt packages currently target **Windows x64** and bundle `plugness`, `plugness-frontend-yaml`, `plugness-frontend-onto`, `plugness-onto`, `frontends.lock`, and host manifests. Host CLIs (`claude`, `codex`) and model credentials are configured separately.

```bash
pip install plugness
```

or with `uv`:

```bash
uv add plugness
```

On Windows x64 with Python 3.11+, `plugness` installs `plugness-core[all]`. Core owns the CLI and Python module. Each frontend owns its binary and lock. To migrate from the bundled 0.1.4 wheel, use a fresh environment or run `python -m pip uninstall plugness` before installing the new packages.

| Installation | Input formats |
| --- | --- |
| `uv add plugness-core` | JSON IR |
| `uv add "plugness-core[iac]"` | JSON IR and YAML |
| `uv add "plugness-core[onto]"` | JSON IR and Turtle |
| `uv add "plugness-core[all]"` | All three |

Replace `uv add` with `pip install` for pip. See the [direct IR example](https://github.com/eastlighting1/Plugness/blob/v0.1.5/examples/direct-ir/README.md) for validation, plan inspection, apply and run requirements.

or via npm (Node.js 20+):

```bash
npm install -g plugness
```

Choose one local installation per project. Run the local CLI with `npx plugness`.

```bash
npm i plugness                         # JSON IR + YAML + Turtle
npm i plugness-core                    # JSON IR
npm i plugness-core plugness-iac       # JSON IR + YAML
npm i plugness-core plugness-onto      # JSON IR + Turtle
```

Standalone Windows x64 archives (`plugness-<version>-windows-x64.zip` + `SHA256SUMS.txt`) are published on [GitHub Releases](https://github.com/eastlighting1/plugness/releases). For Linux and source builds from a repository checkout, see [Building from Source](https://github.com/eastlighting1/Plugness/blob/v0.1.5/README.md#building-from-source) and [BUILD-PACKAGES.md](https://github.com/eastlighting1/Plugness/blob/v0.1.5/BUILD-PACKAGES.md).

## 30-Second Quickstart

### CLI

```bash
# Scaffold a read-only agent project from a built-in preset
plugness --root my-project init --preset readonly
cd my-project

# Pin bundled pack hashes and validate against the canonical IR
plugness pack lock
plugness validate

# Inspect host enforcement capabilities and preview an execution plan
plugness doctor
plugness plan --host codex
```

Or author the minimal two-file YAML project directly:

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

### Python Client

```python
import plugness

with plugness.open_sync("examples/harness-code-project") as pg:
    result = pg.validate()
    print(result["snapshot_id"])
```

Async usage (`async with await plugness.open(root) as pg:`) and a matching Node.js ESM client (`Plugness.open(root, options)`) expose the same IPC contract. All validation and policy decisions remain inside the Rust binary.

## Start Here

- Documentation index (Korean): [`docs/README.md`](https://github.com/eastlighting1/Plugness/blob/v0.1.5/docs/README.md)
- Agent Ecosystem user guide: [`docs/user/ecosystem/README.md`](https://github.com/eastlighting1/Plugness/blob/v0.1.5/docs/user/ecosystem/README.md)
- Case studies (6 scenarios): [`docs/user/case-studies/README.md`](https://github.com/eastlighting1/Plugness/blob/v0.1.5/docs/user/case-studies/README.md)
- Authoring guides: [`docs/user/yaml.md`](https://github.com/eastlighting1/Plugness/blob/v0.1.5/docs/user/yaml.md) · [`docs/user/ontology.md`](https://github.com/eastlighting1/Plugness/blob/v0.1.5/docs/user/ontology.md) · [`docs/user/presets.md`](https://github.com/eastlighting1/Plugness/blob/v0.1.5/docs/user/presets.md)
- CLI & schema reference: [`docs/reference/cli-and-schema.md`](https://github.com/eastlighting1/Plugness/blob/v0.1.5/docs/reference/cli-and-schema.md)
- Runnable sample project: [`examples/harness-code-project/README.md`](https://github.com/eastlighting1/Plugness/blob/v0.1.5/examples/harness-code-project/README.md)
- Release & packaging guide: [`BUILD-PACKAGES.md`](https://github.com/eastlighting1/Plugness/blob/v0.1.5/BUILD-PACKAGES.md)

## Why Plugness

Plugness is built around explicit declaration, enforcement, and audit boundaries:

```mermaid
flowchart LR
    A["YAML (plugness-iac)<br/>or Turtle (plugness-onto)"] --> B["Hash-pinned FEP<br/>frontend process"]
    B --> C["Canonical IR<br/>& immutable snapshot"]
    C --> D["Policy Core<br/>Fence · Policy · Shield · Broker"]
    D --> E["Hash-chained<br/>Action Trail"]
    E --> F["Host Execution<br/>Claude Code · Codex"]
    G["CLI · Python · Node<br/>IPC Clients"] --> D
    D --> H["Task Ledger · Live Config<br/>Control · Watch"]
```

- **Models propose; Plugness decides.** Every tool request is judged `allow`, `deny`, or `approval-required` by the policy core — prompt instructions are never treated as security boundaries.
- **Default deny.** Unmatched requests, check failures, and timed-out extensions fail closed rather than silently permitting execution.
- **Record before acting.** Every decision and action is appended to the hash-chained Action Trail before execution proceeds; if logging fails, execution stops.
- **Declaration vs. enforcement.** Writing a restriction in config does not mean a host enforces it. `plugness doctor` measures real host capabilities (L0–L3), and unmet requirements fail instead of weakening guarantees.
- **Format-neutral canonical IR.** YAML ([`plugness-iac`](https://github.com/eastlighting1/plugness-iac)) and RDF/Turtle ([`plugness-onto`](https://github.com/eastlighting1/plugness-onto)) compile to the exact same IR and convert bidirectionally without shortcuts.

## CLI

All commands share `--root DIR`, `--domain ID`, and `--json` (emitting a uniform `{schema, status, data, diagnostics}` envelope):

```bash
# Authoring, formatting, schema export, and format conversion
plugness init --preset code-worker
plugness fmt --check
plugness schema export
plugness convert --to onto --out converted-onto

# Verification, snapshotting, and host inspection
plugness validate
plugness freeze --out snapshot-bundle
plugness golden verify <golden-id>
plugness doctor --host codex --probe

# Planning, applying, drift checks, and trail verification
plugness plan --host codex
plugness drift --host codex
plugness trail verify
plugness explain PLG-3104
```

## API Overview

### CLI Surface

| Group | Commands | Role |
| --- | --- | --- |
| Authoring | `init`, `fmt`, `migrate`, `schema export`, `pack lock\|list\|show\|eject`, `convert` | Project scaffolding, formatting, pack pinning, IR conversion |
| Verification | `validate`, `freeze`, `golden verify`, `diff`, `explain`, `doctor` | IR validation, reproducible snapshots, diagnostics, host capability checks |
| Deployment | `plan`, `apply`, `drift`, `shell-env`, `run` | Declarative host planning, activation, drift detection, managed runs |
| Runtime & Ops | `serve`, `mcp`, `live`, `control`, `approve`, `deny`, `ledger`, `task`, `hub` | IPC daemon, live config changes, session control, approvals, delegation |
| Audit & Data | `trail verify\|query`, `read`, `knowledge`, `cache`, `watch`, `backend`, `ext` | Hash-chained trail audit, effective config reader, FTS index, telemetry |

### Python & Node Client (`Plugness`)

| Surface | Description |
| --- | --- |
| `Plugness.open(root, ...)` / `open_sync(root, ...)` | Connect to or launch the local `plugness serve` IPC daemon |
| `.validate()` / `.plan()` / `.apply()` / `.drift()` | Compile, inspect, apply, and diff project configuration |
| `.run(blueprint, ...)` / `.session(id)` | Start or attach to a managed session with approval callbacks and `.control` |
| `.freeze()` / `.golden_verify()` / `.convert()` / `.doctor()` | Snapshot pinning, frontend conversion, and host capability inspection |
| `.reader` / `.ir` / `.live` / `.control` / `.approvals` | Namespaced operations for runtime state, live config, and approvals |
| `.ledger` / `.tasks` / `.hub` / `.trail` / `.knowledge` / `.cache` / `.watch` | Delegation ledger, inter-agent hub, audit trail, FTS, cache, and watch |
| `.extensions.rule\|scanner\|classifier(...)` / `.backends.use(...)` | Register in-process extension callbacks and custom backend adapters |

## Architecture

Plugness is a 22-crate Rust workspace split across three coordinated repositories, with thin Python and Node.js IPC layers on top:

```text
bindings/
  python/                 ← Python package (`plugness`, async + sync IPC client)
  node/                   ← Node.js ESM package (`plugness`, TypeScript definitions)

crates/                   ← Core crates in this repository (6 of 22 workspace crates)
  plugness-types/         ← Dependency-free value types (Duration, Level, UsdAmount, error codes)
  plugness-platform/      ← Narrow native OS file-security boundary (directory pinning, no reparse)
  plugness-ir/            ← Pure IR parsing, normalization, validation, and policy evaluation (no I/O)
  plugness-conformance/   ← Pure conformance output normalization
  plugness-core/          ← Effectful runtime services, trail/ledger/IPC daemon, `plugness` CLI
  test-hosts/             ← Scripted host simulators (testing only; not real host enforcement)

spec/                     ← Machine-readable IR schemas, API specs, error catalog, report schemas
conformance/              ← Implementation-independent golden vectors and shared test scenarios
hosts/                    ← Host capability manifests (`claude.yaml`, `codex.yaml`) & compat tables
examples/                 ← Runnable project configurations (`harness-code-project`)
tools/                    ← Spec, conformance, compat, audit, benchmark, and release utilities
docs/                     ← User guides, reference, operations, SRS/RFCs, verification history
```

### Execution Pipeline

```text
YAML / Turtle project files
    │
    ▼
FEP Frontend (plugness-frontend-yaml / plugness-frontend-onto, hash-verified by frontends.lock)
    │
    ▼
plugness-ir (pure validation, canonical normalization, snapshot ID)
    │
    ▼
plugness-core ──── Policy Engine (Fence · Action Policy · Shield · Credential Broker)
                ── Action Trail (append-only hash chain, written before execution)
                ── Operations (Task Ledger · Live Config · Control · Approvals · Budget)
    │
    ▼
Host Boundary (Claude Code / Codex) ◄── measured by `plugness doctor` (L0–L3)
```

### Crate Dependency Graph (Core)

```text
plugness-core ──┬──► plugness-conformance ──► plugness-ir ──► plugness-types
                ├──► plugness-ir ───────────────────────────► plugness-types
                ├──► plugness-platform
                └──► plugness-types

test-hosts      (standalone test fixture binary)
```

## Repositories

| Repository | Role | Primary Artifacts |
| --- | --- | --- |
| [`eastlighting1/plugness`](https://github.com/eastlighting1/plugness) | Core runtime, CLI, IR, Python & Node bindings, docs, release packaging | `plugness`, PyPI `plugness`, npm `plugness`, Windows x64 bundle |
| [`eastlighting1/plugness-iac`](https://github.com/eastlighting1/plugness-iac) | Strict YAML declarative frontend, JSON schemas, packs & presets | `plugness-frontend-yaml` |
| [`eastlighting1/plugness-onto`](https://github.com/eastlighting1/plugness-onto) | RDF/Turtle ontology frontend, vocabulary, SHACL shapes & audit queries | `plugness-frontend-onto`, `plugness-onto` |

## Building from Source

For Core alone, run `cargo build -p plugness-core --bin plugness` from this repository. Copy `hosts/claude.yaml` and `hosts/codex.yaml` to `target/debug/hosts/` for host-aware commands. Cargo may prune frontend dependencies from the shared lockfile. Use a separate fresh checkout for the full locked build below.

For npm and ZIP snapshots, run `assemble.py` to fetch pinned frontend sources. Python frontends have independent builds and releases.

**Prerequisites:** Python 3.11+, Rust 1.85+ (edition 2024), Git.

```bash
git clone https://github.com/eastlighting1/plugness.git plugness-build
cd plugness-build
python assemble.py

# Build the core CLI
cargo build --release --locked -p plugness-core --bin plugness

# Or build the core and both frontends together
cargo build --release --locked \
  -p plugness-core -p iac-protocol -p plugness-frontend-onto \
  --bin plugness --bin plugness-frontend-yaml --bin plugness-frontend-onto --bin plugness-onto
```

For code changes, CI checks Core and shared contracts, splitting Windows unit and integration tests across runners. Packaging-only changes check installations. Documentation-only changes check README rendering. The following full workspace suite runs nightly, on manual CI dispatch and before new release builds.

```bash
cargo build --locked -p plugness-core --features test-fixtures --bin plugness-test-codex
cargo build --locked -p plugness-test-hosts --bins
PLUGNESS_TEST_CODEX_EXE="$PWD/target/debug/plugness-test-codex" \
  cargo test --locked --workspace --features plugness-core/test-fixtures,plugness-platform/test-fixtures
```

For Windows x64 bundle creation, Python wheel, and npm packaging, see [`BUILD-PACKAGES.md`](https://github.com/eastlighting1/Plugness/blob/v0.1.5/BUILD-PACKAGES.md).

## Project Status

Plugness is at `0.1.5` (early alpha; breaking changes may occur in `0.x` releases and are tracked in [`CHANGELOG.md`](https://github.com/eastlighting1/Plugness/blob/v0.1.5/CHANGELOG.md)). Configuration compilation across both frontends, canonical IR validation, policy evaluation, hash-chained Action Trail, Task Ledger, and Python/Node IPC clients are implemented and tested locally. Real host managed execution has been verified through the single-implementer Codex flow; public `serve` auto-worker scheduling, Router submission API, and public session resume remain under active integration.

## Non-goals

Plugness is deliberately scoped against patterns that weaken deterministic control:

- **No prompt-only guardrails.** System prompts guide tasks; they never substitute for policy evaluation or OS/tool fences.
- **No silent enforcement downgrade.** If a configuration requires an enforcement level that the host cannot provide, Plugness fails explicitly instead of silently falling back.
- **No implicit network I/O during compilation.** Frontends read only project-local files and bundled packs/vocabularies — never remote URLs or ambient environment interpolation.
- **No direct filesystem writes from frontends.** Frontends are read-only JSON-RPC processes that return file plans; the core owns path containment, backups, and writes.
- **No replacement for the Main Agent.** Plugness enforces boundaries and records evidence; task decomposition and result acceptance remain with the Main Agent and human operators.

## Documentation Map

Detailed documentation lives under [`docs/`](https://github.com/eastlighting1/Plugness/blob/v0.1.5/docs/README.md) *(currently written in Korean)*:

- [`docs/README.md`](https://github.com/eastlighting1/Plugness/blob/v0.1.5/docs/README.md) — full documentation index by reader role
- [`docs/user/ecosystem/README.md`](https://github.com/eastlighting1/Plugness/blob/v0.1.5/docs/user/ecosystem/README.md) — 8-chapter Agent Ecosystem guide
- [`docs/user/case-studies/README.md`](https://github.com/eastlighting1/Plugness/blob/v0.1.5/docs/user/case-studies/README.md) — 6 end-to-end operational case studies
- [`docs/user/yaml.md`](https://github.com/eastlighting1/Plugness/blob/v0.1.5/docs/user/yaml.md), [`docs/user/ontology.md`](https://github.com/eastlighting1/Plugness/blob/v0.1.5/docs/user/ontology.md), [`docs/user/ontology-advanced.md`](https://github.com/eastlighting1/Plugness/blob/v0.1.5/docs/user/ontology-advanced.md), [`docs/user/presets.md`](https://github.com/eastlighting1/Plugness/blob/v0.1.5/docs/user/presets.md) — authoring guides
- [`docs/reference/cli-and-schema.md`](https://github.com/eastlighting1/Plugness/blob/v0.1.5/docs/reference/cli-and-schema.md) — generated CLI & IR schema reference
- [`docs/operations/runtime-operations.md`](https://github.com/eastlighting1/Plugness/blob/v0.1.5/docs/operations/runtime-operations.md) — runtime operations, secrets, and recovery
- [`docs/design/SRS.md`](https://github.com/eastlighting1/Plugness/blob/v0.1.5/docs/design/SRS.md), [`docs/design/Philosophy.md`](https://github.com/eastlighting1/Plugness/blob/v0.1.5/docs/design/Philosophy.md), [`docs/design/Glossary.md`](https://github.com/eastlighting1/Plugness/blob/v0.1.5/docs/design/Glossary.md) — specifications and design principles
- [`CONTRIBUTING.md`](https://github.com/eastlighting1/Plugness/blob/v0.1.5/CONTRIBUTING.md), [`SECURITY.md`](https://github.com/eastlighting1/Plugness/blob/v0.1.5/SECURITY.md), [`CODE_OF_CONDUCT.md`](https://github.com/eastlighting1/Plugness/blob/v0.1.5/CODE_OF_CONDUCT.md), [`CHANGELOG.md`](https://github.com/eastlighting1/Plugness/blob/v0.1.5/CHANGELOG.md)

## Contributing

Read [`CONTRIBUTING.md`](https://github.com/eastlighting1/Plugness/blob/v0.1.5/CONTRIBUTING.md) and [`docs/design/Philosophy.md`](https://github.com/eastlighting1/Plugness/blob/v0.1.5/docs/design/Philosophy.md) before opening a PR (Conventional Commits + DCO sign-off). Core constraints that are non-negotiable:

1. **Pure IR stays pure** — `plugness-ir` and `plugness-types` perform zero filesystem, clock, or network I/O.
2. **Default deny everywhere** — Unhandled branches, check failures, and timeouts fail closed.
3. **Record before acting** — Never execute a gated action if appending to the Action Trail fails.
4. **No fake host evidence** — Synthetic `test-hosts` fixtures never count as real Claude Code / Codex enforcement proof.
5. **Spec before wire changes** — IR and protocol changes go through RFCs before implementation.

Security vulnerabilities must be reported privately via GitHub Security Advisories — see [`SECURITY.md`](https://github.com/eastlighting1/Plugness/blob/v0.1.5/SECURITY.md).

## License

Dual-licensed under either the [MIT License](https://github.com/eastlighting1/Plugness/blob/v0.1.5/LICENSE-MIT) or the [Apache License, Version 2.0](https://github.com/eastlighting1/Plugness/blob/v0.1.5/LICENSE-APACHE), at your option. See [LICENSE.md](https://github.com/eastlighting1/Plugness/blob/v0.1.5/LICENSE.md).
