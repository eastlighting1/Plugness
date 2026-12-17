# Error Code Reference (`PLG-nnnn`)

> Languages: **English** | [한국어](../ko/errors.md) | [简体中文](../zh-CN/errors.md)

All user-facing diagnostics carry a stable `PLG-nnnn` code defined in [`spec/errors/error-catalog.json`](../../spec/errors/error-catalog.json) (221 codes across 9 stages). The first digit tells you which stage of the pipeline rejected the configuration or runtime action, and you can inspect any code directly from the CLI:

```sh
plugness explain PLG-3104
```

```mermaid
flowchart LR
  A["Frontend Load & Parse (PLG-1xxx–2xxx)"] --> B["Schema, Refs & Merge (PLG-3xxx–5xxx)"]
  B --> C["Semantics & Host Admission (PLG-6xxx–7xxx)"]
  C --> D["Canonicalize & Lock (PLG-8xxx)"]
  D --> E["Runtime & Ops (PLG-9xxx)"]
```

## Compile-Time Diagnostics (`PLG-1xxx`–`PLG-6xxx`)

Early compile-time failures are owned by the frontends during project discovery and surface parsing. **`PLG-1xxx`** (14 codes, Frontend) covers discovery and loading failures such as a missing entry file (`PLG-1001`), a path escaping outside the project root (`PLG-1002`), a forbidden subdirectory inside a kind folder (`PLG-1007`), or symlink and containment violations. **`PLG-2xxx`** (12 codes, Frontend) reports surface syntax violations, including duplicate keys (`PLG-2001`), forbidden YAML anchors, aliases, merges, or custom tags (`PLG-2002`), invalid Turtle syntax, and parser size, nesting, or fuel limits.

Once files parse cleanly, the frontends and core validate structure, references, and layered composition. **`PLG-3xxx`** (34 codes, Core & Frontend) handles schema and shape validation, catching unsupported `irVersion` values (`PLG-3001`), unknown keys, type, enum, or range mismatches, and SHACL shape violations. **`PLG-4xxx`** (7 codes, Frontend & Core) reports reference resolution errors such as a missing referenced resource (`PLG-4001`), duplicate resource definitions (`PLG-4002`), or unresolved imports and packs. **`PLG-5xxx`** (16 codes, Frontend & Core) governs merge, limits, and derivation checks, including incompatible layer merge types (`PLG-5001`), `$append` or `$prepend` applied to a non-list (`PLG-5002`), `Project.limits` violations, and ontology inference conflicts.

Finally, **`PLG-6xxx`** (30 codes, Core) enforces cross-resource semantic invariants after compilation into IR. Typical failures include combining `fence.fs: read_only` with a write tool (`PLG-6001`), wildcard tool names (`PLG-6002`), delegation or link cycles, and missing idempotency or status declarations on mutating connector tools.

## Host Admission, Canonicalization & Lock (`PLG-7xxx`–`PLG-8xxx`)

Before a compiled configuration can run on a host, Core verifies both host capabilities and frontend integrity. **`PLG-7xxx`** (12 codes, Core) covers host capability and probing failures: a required enforcement level exceeding what the host can achieve (`PLG-7001`), a measured probe level falling below the required level (`PLG-7002`), or an unsupported host version.

**`PLG-8xxx`** (21 codes, Core) protects canonicalization, frontend lock verification, and the Frontend Execution Protocol (FEP). It triggers on non-canonicalizable values (`PLG-8001`), oversized frontend output (`PLG-8002`), `frontends.lock` hash mismatches, and Golden Image drift.

## Runtime Enforcement & Operations (`PLG-9xxx`)

The largest range, **`PLG-9xxx`** (75 codes, Core), covers live execution and operational safeguards. These diagnostics surface fail-closed hook denials (`PLG-9001`), missing or invalid execution snapshots (`PLG-9002`), Input or Output Shield blocks, budget exhaustion, approval timeouts, Action Trail integrity failures, and IPC errors.

## Troubleshooting Workflow

1. **Compile-time (`PLG-1xxx`–`PLG-6xxx`)**: Fix the file and line reported in the diagnostic, then re-run `plugness validate`. Use `plugness explain --compile` to inspect expanded `rules:` shorthand or ontology grounding results.
2. **Host admission (`PLG-7xxx`)**: Run `plugness plan --host <host>` and `plugness doctor --probe --host <host>` to distinguish declared controls from measured ones. Never weaken `requires` to bypass a failed probe.
3. **Runtime (`PLG-9xxx`)**: Trace execution with `plugness ledger show TASK`, `plugness trail query --domain DOMAIN --task TASK`, and `plugness explain --rule RULE --session SESSION`. See [Operations & Recovery](operations.md) for full recovery procedures.
