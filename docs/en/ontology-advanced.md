# Ontology Inference, Policy Grounding & Audit Queries

> Languages: **English** | [한국어](../ko/ontology-advanced.md) | [简体中文](../zh-CN/ontology-advanced.md)

Use the current core/frontend bundle with its matching `frontends.lock`. `plugness-onto` is a read-only inspection executable; `plugness-frontend-onto` also accepts the same inspection commands and continues to serve the Frontend Protocol (FEP) on stdin/stdout when invoked without arguments.

## Explain Effective Values & Derivations

```powershell
plugness-onto explain Blueprint/coder:fence.net --root PROJECT
plugness-onto explain Blueprint/coder:fence.net --root PROJECT --json
```

- Reports provenance origins and the full inference chain down to asserted triples with file/line evidence.
- Generated Policy rules expose their five deterministic ordering components. Explicit Policy lists preserve author order; class targets expand to concrete tools used by the Blueprint.
- Semantically identical generated rules are deduplicated while retaining combined premise evidence. An inferred enforcement requirement strengthens an asserted requirement only when it is higher in `plg:levelBelow`.
- Compilation writes one inference metrics line to stderr while keeping JSON protocol results clean on stdout. The fixed embedded inference rules cannot be modified by a project.

## Run Read-Only SPARQL Audit Queries

```powershell
plugness-onto query --list
plugness-onto query --root PROJECT --name reach-egress --json
plugness-onto query --root PROJECT --sparql "PREFIX plg: <https://plugness.dev/onto/core#> SELECT ?b WHERE { ?b a plg:Blueprint }" --graph both --format csv
```

- CLI graphs: `source`, `inferred` (derived triples only), and `both` (default).
- Select queries with `--file`, `--sparql`, or `--name`; pass bindings with `--param ?var=<iri>` or a quoted literal.
- `--timeout` is bounded to 1–60 seconds with a supervised worker deadline. Only `SELECT` and `ASK` are allowed; updates, remote datasets, `SERVICE`, and nondeterministic functions are rejected before evaluation.
- Node/Python callers use `ir.query` (`sparql`, `graph`, `limit`), where FEP `inferred` maps to CLI `both`. Explicit pinned SPARQL requests against archived historical snapshots return `historical_source_graph_unavailable` instead of silently reading current files.

For all 12 built-in audit questions and their IR equivalents, see [`plugness-onto/docs/en/audit-queries.md`](https://github.com/eastlighting1/Plugness-Onto/blob/main/docs/en/audit-queries.md).

## Enable Project Invariants

```turtle
@prefix plg: <https://plugness.dev/onto/core#> .
@prefix inv: <https://plugness.dev/onto/invariant/> .

<https://example.org/demo#demo> plg:enableInvariant inv:secret-no-web .
```

- Only invariants explicitly enabled on `Project` execute, running after source and inferred SHACL shape checks.
- An error-level invariant stops compilation; warnings remain visible. Audit queries stop after shape checks so you can still inspect a graph that violates an enabled invariant.
- Invariants never modify the graph or grant Policy authority.

## Explicit Command Grammars

Host adapter extractor formats include `posix_command`, `powershell_command`, and `cmd_command`, declared explicitly in the checked host manifest rather than guessed from the OS. These pure parsers accept bounded literal simple commands without executing them; unsupported expressions, command composition, or ambiguous quoting fail closed to the runtime's deny/ask floor.
