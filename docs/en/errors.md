# Error Code Reference (`PLG-nnnn`)

> Languages: **English** | [한국어](../ko/errors.md) | [简体中文](../zh-CN/errors.md)

All user-facing diagnostics carry a stable `PLG-nnnn` code defined in [`spec/errors/error-catalog.json`](../../spec/errors/error-catalog.json) (221 codes across 9 stages). Look up any code from the CLI with:

```powershell
plugness explain PLG-3104
```

## Error Ranges by Stage

| Range | Count | Owner | Stage & Typical Causes |
| --- | ---: | --- | --- |
| `PLG-1xxx` | 14 | Frontend | **Discovery & Loading**: missing entry file (`PLG-1001`), path escape outside project root (`PLG-1002`), subdirectory in kind folder (`PLG-1007`), symlink/containment violations |
| `PLG-2xxx` | 12 | Frontend | **Surface Syntax**: duplicate keys (`PLG-2001`), forbidden YAML anchors/aliases/merge/tags (`PLG-2002`), invalid Turtle syntax, parser size/nesting/fuel limits |
| `PLG-3xxx` | 34 | Core & Frontend | **Schema & Shape Validation**: unsupported `irVersion` (`PLG-3001`), unknown keys, type/enum/range violations, SHACL shape violations |
| `PLG-4xxx` | 7 | Frontend & Core | **Reference Resolution**: missing referenced resource (`PLG-4001`), duplicate resource definitions (`PLG-4002`), unresolved imports/packs |
| `PLG-5xxx` | 16 | Frontend & Core | **Merge, Limits & Derivation**: incompatible layer merge types (`PLG-5001`), `$append`/`$prepend` on non-list (`PLG-5002`), `Project.limits` violations, inference derivation conflicts |
| `PLG-6xxx` | 30 | Core | **Semantic Validation**: `fence.fs: read_only` combined with a write tool (`PLG-6001`), wildcard tool names (`PLG-6002`), delegation/link cycles, missing idempotency/status declarations |
| `PLG-7xxx` | 12 | Core | **Host Capability & Probing**: required enforcement exceeds host achievable level (`PLG-7001`), measured probe level below required (`PLG-7002`), unsupported host version |
| `PLG-8xxx` | 21 | Core | **Canonicalization, Lock & FEP**: non-canonicalizable value (`PLG-8001`), oversized frontend output (`PLG-8002`), `frontends.lock` hash mismatch, golden image drift |
| `PLG-9xxx` | 75 | Core | **Runtime Enforcement & Operations**: fail-closed hook denial (`PLG-9001`), missing/invalid snapshot (`PLG-9002`), Shield blocks, budget exhaustion, approval timeouts, Trail integrity failures, IPC errors |

## Troubleshooting Workflow

1. **Compile-time (`PLG-1xxx`–`PLG-6xxx`)**: Fix the file and line reported in the diagnostic, then re-run `plugness validate`. Use `plugness explain --compile` to inspect expanded `rules:` or ontology grounding.
2. **Host admission (`PLG-7xxx`)**: Run `plugness plan --host <host>` and `plugness doctor --probe --host <host>` to distinguish declared vs. measured controls. Do not weaken `requires` to bypass a failed probe.
3. **Runtime (`PLG-9xxx`)**: Inspect `plugness ledger show TASK`, `plugness trail query --domain DOMAIN --task TASK`, and `plugness explain --rule RULE --session SESSION`. See [Operations & Recovery](operations.md).
