# Plugness Architecture

> Languages: **English** | [한국어](../ko/architecture.md) | [简体中文](../zh-CN/architecture.md)

Plugness separates **declarative authoring** from **runtime enforcement** through a canonical Intermediate Representation (IR) and a single Rust core.

## High-Level Pipeline

```text
  YAML (.plugness/ + plugness.yaml)      Ontology (.plugness/onto/ + plugness.onto.ttl)
                 │                                             │
                 ▼                                             ▼
       plugness-frontend-yaml                        plugness-frontend-onto
     (Strict YAML, packs, merge,                   (Turtle, SHACL, fixed inference,
      rules shorthand, Brief)                       class-rule grounding, SPARQL)
                 │                                             │
                 └──────► Frontend Protocol (JSON-RPC/stdio) ◄─┘
                                       │
                                       ▼
                           Canonical IR (15 resource kinds)
                                       │
                                       ▼
                        plugness Core (Rust Workspace)
          ┌────────────────────────────┼────────────────────────────┐
          ▼                            ▼                            ▼
    IR & Validation            Decision & Runtime             Host Drivers & IPC
  - Schema & limits          - Policy engine, Shields       - Claude Code (hooks)
  - Semantic checks          - Credential Broker, Budget    - Codex (App Server)
  - Snapshots & Golden       - Workcells, Task Ledger       - Node / Python / MCP
  - Reader & provenance      - Live Config & Action Trail   - Daemon (`serve`)
```

## Architectural Boundaries

1. **Core never parses YAML or Turtle in runtime paths.** Hooks, sessions, and the daemon only read compiled, content-addressed snapshots (`snapshots/<id>`). Frontends run only during `validate`, `plan`, `apply`, `freeze`, `convert`, and session startup.
2. **Core never trusts frontend output.** Every IR document emitted by a frontend is re-validated against `spec/ir/*.schema.json`, `Project.limits`, and semantic rules (`PLG-6xxx`) before a snapshot ID is computed.
3. **Provenance is separate from configuration identity.** A snapshot ID is the SHA-256 of canonical resource JSON excluding `origin`. Equivalent YAML and Ontology projects produce the exact same snapshot ID.
4. **Fail-closed authority outside the model.** Tool calls, inputs, outputs, delegations, and egress requests are evaluated deterministically by the Rust core and appended to a hash-chained Action Trail before execution proceeds.
5. **Single decision engine across all interfaces.** CLI, Node.js (`bindings/node`), Python (`bindings/python`), MCP, and daemon IPC all call the same Rust core and return the same operation envelope.

## Workspace Crates Across Repositories

The Plugness core and the two frontends are maintained as three separate Rust workspace repositories:

| Repository | Path | Layer | Crates | Responsibility |
| --- | --- | --- | --- | --- |
| `Plugness` | `crates/` | Core & Types | `plugness-types`, `plugness-ir`, `plugness-platform`, `plugness-core` | Identifiers, error catalog, canonical JSON/IR, OS primitives, policy/shield/ledger/trail/runtime, host drivers, CLI |
| `Plugness` | `crates/` | Conformance & Test | `plugness-conformance`, `test-hosts` | Cross-surface conformance runner and deterministic host simulators |
| [`Plugness-IaC`](https://github.com/eastlighting1/Plugness-IaC) | `crates/` | YAML Frontend | `iac-syntax`, `iac-loader`, `iac-model`, `iac-packs`, `iac-merge`, `iac-rules`, `iac-tools`, `iac-diagnostics`, `iac-protocol` | Strict YAML parser/CST, secure loader, packs/presets, layered merge, `rules:` shorthand, FEP executable |
| [`Plugness-Onto`](https://github.com/eastlighting1/Plugness-Onto) | `crates/` | Ontology Frontend | `onto-graph`, `onto-shacl`, `onto-infer`, `onto-ground`, `onto-project`, `onto-query`, `plugness-frontend-onto` | Turtle/RDF graph, SHACL validation, fixed inference, class-rule grounding, IR projection, bounded SPARQL, FEP executable |

## Further Reading

- [Design Philosophy](../design/Philosophy.md) · [Glossary](../design/Glossary.md) · [SRS](../design/SRS.md)
- [Implementation Contracts Index](../design/contracts/README.md)
- [Error Code Reference](errors.md) · [Release & Verification](release.md)
