# Plugness Architecture

> Languages: **English** | [한국어](../ko/architecture.md) | [简体中文](../zh-CN/architecture.md)

Plugness separates **declarative authoring** from **runtime enforcement** through a canonical Intermediate Representation (IR) and a single Rust core. Authoring frontends translate human-maintained project files into validated IR, and the runtime executes strictly against immutable compiled snapshots.

## High-Level Pipeline

Every configuration—whether written in Strict YAML or RDF/Turtle—flows through the Frontend Protocol (JSON-RPC over stdio) into the same 15-resource canonical IR before reaching the Rust core.

```mermaid
flowchart TD
    YAML["YAML Project (.plugness/ + plugness.yaml)"] --> FY["plugness-frontend-yaml"]
    ONTO["Ontology Project (.plugness/onto/ + plugness.onto.ttl)"] --> FO["plugness-frontend-onto"]
    FY --> FEP["Frontend Protocol (JSON-RPC / stdio)"]
    FO --> FEP
    FEP --> IR["Canonical IR (15 Resource Kinds)"]
    IR --> CORE["plugness Core (Rust)"]
    CORE --> VAL["IR Validation & Snapshots"]
    CORE --> RT["Policy Engine & Runtime"]
    CORE --> DRV["Host Drivers & IPC"]
```

## Architectural Boundaries

Five boundaries keep the system predictable and auditable:

1. **The runtime hot path never parses YAML or Turtle.** Hooks, active sessions, and the `serve` daemon only read compiled, content-addressed snapshots (`snapshots/<id>`). Frontends run solely during `validate`, `plan`, `apply`, `freeze`, `convert`, and session startup.
2. **The core never trusts frontend output blindly.** Every IR document emitted by a frontend is re-validated by the core against `spec/ir/*.schema.json`, `Project.limits`, and semantic rules (`PLG-6xxx`) before computing a snapshot ID.
3. **Provenance is separate from configuration identity.** A snapshot ID is the SHA-256 hash of canonical resource JSON with `origin` metadata stripped, so semantically equivalent YAML and Ontology projects produce the exact same snapshot ID.
4. **Authority stays outside the model and fails closed.** Tool calls, inputs, outputs, delegations, and egress requests are evaluated deterministically in Rust and appended to a hash-chained Action Trail before execution proceeds.
5. **Every surface shares one decision engine.** The CLI, Node.js (`bindings/node`), Python (`bindings/python`), MCP server, and daemon IPC all invoke the same Rust core and return the same response envelope.

## Workspace Crates Across Repositories

The core and the two configuration frontends live in three independent Rust workspace repositories:

- **`Plugness` repository**
  - Core & types (`plugness-types`, `plugness-ir`, `plugness-platform`, `plugness-core`): identifiers, error catalog, canonical JSON/IR, OS primitives, policy/shield/ledger/trail/runtime, host drivers, and CLI.
  - Conformance & testing (`plugness-conformance`, `test-hosts`): cross-surface conformance runner and deterministic host simulators.
- **[`Plugness-IaC`](https://github.com/eastlighting1/Plugness-IaC) repository** (YAML frontend)
  - Parser, loader & model (`iac-syntax`, `iac-loader`, `iac-model`): Strict YAML parser/CST, secure loader, and resource model.
  - Packs, merge & shorthand (`iac-packs`, `iac-merge`, `iac-rules`): packs, presets, layered merge, and `rules:` expansion.
  - Tools, diagnostics & protocol (`iac-tools`, `iac-diagnostics`, `iac-protocol`): formatter, diagnostics, and FEP executable.
- **[`Plugness-Onto`](https://github.com/eastlighting1/Plugness-Onto) repository** (Ontology frontend)
  - Graph, validation & inference (`onto-graph`, `onto-shacl`, `onto-infer`): Turtle/RDF graph loading, SHACL validation, and fixed inference.
  - Grounding, projection & query (`onto-ground`, `onto-project`, `onto-query`, `plugness-frontend-onto`): class-rule grounding, IR projection, bounded SPARQL, and FEP executable.

## Next Steps

- Error code bands and troubleshooting: [Error Code Reference (`PLG-nnnn`)](errors.md)
- Reproducible build and release workflow: [Release & Verification Process](release.md)
- Design specifications: [Design Philosophy](../design/Philosophy.md), [Glossary](../design/Glossary.md), [SRS](../design/SRS.md), and [Implementation Contracts](../design/contracts/README.md)
