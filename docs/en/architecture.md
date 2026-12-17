# Plugness Architecture

> Languages: **English** | [한국어](../ko/architecture.md) | [简体中文](../zh-CN/architecture.md)

Plugness separates **declarative authoring** from **runtime enforcement** through a canonical Intermediate Representation (IR) and a single Rust core. Authoring frontends translate human-maintained project files into validated IR, and the runtime executes strictly against immutable compiled snapshots.

## High-Level Pipeline

Every configuration—whether written in Strict YAML or RDF/Turtle—flows through the Frontend Protocol (JSON-RPC over stdio) into the same 15-resource canonical IR before reaching the Rust core.

```mermaid
flowchart TD
    YAML["YAML Project (.plugness/ + plugness.yaml)"] --> FY["plugness-frontend-yaml (Strict YAML, Packs, Merge, Rules, Brief)"]
    ONTO["Ontology Project (.plugness/onto/ + plugness.onto.ttl)"] --> FO["plugness-frontend-onto (Turtle, SHACL, Fixed Inference, Grounding, SPARQL)"]
    FY --> FEP["Frontend Protocol (JSON-RPC / stdio)"]
    FO --> FEP
    FEP --> IR["Canonical IR (15 Resource Kinds)"]
    IR --> CORE["plugness Core (Rust)"]
    CORE --> VAL["IR & Validation (Schema, Limits, PLG-6xxx, Snapshots, Golden Image, Reader)"]
    CORE --> RT["Decision & Runtime (Policy, Shields, Broker, Budget, Workcell, Ledger, Live Config, Trail)"]
    CORE --> DRV["Host Drivers & IPC (Claude Code, Codex, Node, Python, MCP, serve)"]
```

## Architectural Boundaries

Five boundaries keep the system predictable and auditable. First, **the runtime hot path never parses YAML or Turtle.** Hooks, active sessions, and the `serve` daemon only read compiled, content-addressed snapshots (`snapshots/<id>`). Frontends run solely during `validate`, `plan`, `apply`, `freeze`, `convert`, and session startup.

Second, **the core never trusts frontend output blindly.** Every IR document emitted by a frontend is re-validated by the core against `spec/ir/*.schema.json`, `Project.limits`, and semantic rules (`PLG-6xxx`) before a snapshot ID is computed.

Third, **provenance is kept separate from configuration identity.** A snapshot ID is the SHA-256 hash of canonical resource JSON with `origin` metadata stripped, so semantically equivalent YAML and Ontology projects produce the exact same snapshot ID.

Fourth, **authority stays outside the model and fails closed.** Tool calls, inputs, outputs, delegations, and egress requests are evaluated deterministically in Rust and appended to a hash-chained Action Trail before execution proceeds.

Fifth, **every surface shares one decision engine.** The CLI, Node.js (`bindings/node`), Python (`bindings/python`), MCP server, and daemon IPC all invoke the same Rust core and return the same response envelope.

## Workspace Crates Across Repositories

The core and the two configuration frontends are maintained as three separate Rust workspace repositories:

| Repository | Layer | Crates (`crates/`) | Responsibility |
| --- | --- | --- | --- |
| `Plugness` | Core & Types | `plugness-types`, `plugness-ir`, `plugness-platform`, `plugness-core` | Identifiers, error catalog, canonical JSON/IR, OS primitives, policy/shield/ledger/trail/runtime, host drivers, CLI |
| `Plugness` | Conformance & Test | `plugness-conformance`, `test-hosts` | Cross-surface conformance runner and deterministic host simulators |
| [`Plugness-IaC`](https://github.com/eastlighting1/Plugness-IaC) | YAML Frontend | `iac-syntax`, `iac-loader`, `iac-model`, `iac-packs`, `iac-merge`, `iac-rules`, `iac-tools`, `iac-diagnostics`, `iac-protocol` | Strict YAML parser/CST, secure loader, packs/presets, layered merge, `rules:` shorthand, FEP executable |
| [`Plugness-Onto`](https://github.com/eastlighting1/Plugness-Onto) | Ontology Frontend | `onto-graph`, `onto-shacl`, `onto-infer`, `onto-ground`, `onto-project`, `onto-query`, `plugness-frontend-onto` | Turtle/RDF graph, SHACL validation, fixed inference, class-rule grounding, IR projection, bounded SPARQL, FEP executable |

## Further Reading

Continue with [Design Philosophy](../design/Philosophy.md), the [Glossary](../design/Glossary.md), the [SRS](../design/SRS.md), the [Implementation Contracts Index](../design/contracts/README.md), the [Error Code Reference](errors.md), or [Release & Verification](release.md).
