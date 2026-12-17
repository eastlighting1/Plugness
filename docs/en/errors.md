# Error Code Reference (`PLG-nnnn`)

> Languages: **English** | [한국어](../ko/errors.md) | [简体中文](../zh-CN/errors.md)

All user-facing diagnostics carry a stable `PLG-nnnn` code defined in [`spec/errors/error-catalog.json`](../../spec/errors/error-catalog.json) (221 codes across 9 stages). The first digit tells you which stage of the pipeline rejected the configuration or runtime action, and you can inspect any code directly from the CLI:

```sh
plugness explain PLG-3104
```

```mermaid
flowchart LR
  A["Load & Parse (PLG-1xxx–2xxx)"] --> B["Schema, Refs & Merge (PLG-3xxx–5xxx)"]
  B --> C["Semantics & Admission (PLG-6xxx–7xxx)"]
  C --> D["Canonicalize & Lock (PLG-8xxx)"]
  D --> E["Runtime & Ops (PLG-9xxx)"]
```

## Compile-Time Diagnostics (`PLG-1xxx`–`PLG-6xxx`)

Compilation checks project discovery, surface syntax, schema, references, layered composition, and cross-resource semantic invariants in order:

- **Discovery and surface syntax (Frontend)**
  - `PLG-1xxx` (14 codes): missing entry file (`PLG-1001`), path escaping outside the project root (`PLG-1002`), forbidden subdirectory inside a kind folder (`PLG-1007`), and symlink or containment violations.
  - `PLG-2xxx` (12 codes): duplicate keys (`PLG-2001`), forbidden YAML anchors, aliases, merges, or custom tags (`PLG-2002`), invalid Turtle syntax, and parser size, nesting, or fuel limits.
- **Structure, references, and layered merge (Frontend & Core)**
  - `PLG-3xxx` (34 codes): unsupported `irVersion` (`PLG-3001`), unknown keys, type, enum, or range mismatches, and SHACL shape violations.
  - `PLG-4xxx` (7 codes): missing referenced resource (`PLG-4001`), duplicate resource definitions (`PLG-4002`), and unresolved imports or packs.
  - `PLG-5xxx` (16 codes): incompatible layer merge types (`PLG-5001`), `$append` or `$prepend` on a non-list (`PLG-5002`), `Project.limits` violations, and ontology inference conflicts.
- **Cross-resource semantic invariants (Core)**
  - `PLG-6xxx` (30 codes): combining `fence.fs: read_only` with a write tool (`PLG-6001`), wildcard tool names (`PLG-6002`), delegation or link cycles, and missing idempotency or status declarations on mutating connector tools.

## Host Admission, Canonicalization & Lock (`PLG-7xxx`–`PLG-8xxx`)

Before a compiled configuration runs on a host, Core verifies host capabilities and frontend integrity:

- `PLG-7xxx` (12 codes, Core): host capability and probe failures, including a required level exceeding host capability (`PLG-7001`), a measured probe level below required (`PLG-7002`), or an unsupported host version.
- `PLG-8xxx` (21 codes, Core): canonicalization, lock verification, and Frontend Execution Protocol (FEP) integrity, including non-canonicalizable values (`PLG-8001`), oversized frontend output (`PLG-8002`), `frontends.lock` hash mismatches, and Golden Image drift.

## Runtime Enforcement & Operations (`PLG-9xxx`)

The largest range, `PLG-9xxx` (75 codes, Core), covers live execution and operational safeguards:

- Fail-closed hook denials (`PLG-9001`) and missing or corrupted snapshots (`PLG-9002`)
- Input or Output Shield blocks, budget exhaustion, and approval timeouts
- Action Trail integrity failures, daemon IPC, and backend adapter errors

## Troubleshooting Workflow

1. **Compile-time (`PLG-1xxx`–`PLG-6xxx`)**: Fix the file and line reported in the diagnostic, then re-run `plugness validate`. Use `plugness explain --compile` to inspect expanded `rules:` shorthand or ontology grounding results.
2. **Host admission (`PLG-7xxx`)**: Run `plugness plan --host <host>` and `plugness doctor --probe --host <host>` to distinguish declared controls from measured ones. Never weaken `requires` to bypass a failed probe.
3. **Runtime (`PLG-9xxx`)**: Trace execution through the ledger, trail, and rule explainer:

```sh
plugness ledger show TASK
plugness trail query --domain DOMAIN --task TASK
plugness explain --rule RULE --session SESSION
```

## Next Steps

- Full incident investigation and recovery steps: [Operations, Handover & Recovery Guide](operations.md)
- Complete command and option lookup: [CLI & Schema Reference](../reference/cli-and-schema.md)
