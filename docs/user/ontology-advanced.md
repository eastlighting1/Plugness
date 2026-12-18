# Ontology Inference, Policy Grounding and Audit Queries

> Languages: **English** | [한국어](../ko/ontology-advanced.md) | [简体中文](../zh-CN/ontology-advanced.md)

Use the current core and frontend bundle with its matching `frontends.lock`. `plugness-onto` is a read-only inspection executable; `plugness-frontend-onto` accepts the same commands and continues to serve FEP on stdin/stdout when invoked without arguments.

Python and npm packages do not put `plugness-onto` on `PATH`, so `uv run plugness-onto` and `npx plugness-onto` do not find it. Use the [Windows ZIP](https://github.com/eastlighting1/Plugness/releases), or call the file that the package installed: `.venv\Lib\site-packages\plugness\bin\plugness-onto.exe` (Python) or `node_modules\plugness-onto\bin\plugness-onto.exe` (npm).

## Explain the Effective Value

```sh
plugness-onto explain Blueprint/coder:fence.net --root PROJECT
plugness-onto explain Blueprint/coder:fence.net --root PROJECT --json
```

`explain` traces origins and the inferred chain down to asserted triples with file and line evidence.

- **Policy grounding**: Explicit Policy lists keep author order, while class targets expand strictly over concrete tools used by the Blueprint. Generated Policy rules expose their five deterministic ordering components.
- **Deduplication and strengthening**: Generated rules deduplicate semantically identical entries while keeping combined premise evidence. An inferred enforcement requirement strengthens an asserted requirement only when it sits strictly higher in `plg:levelBelow`.
- **Clean protocol output**: Compilation writes one inference metrics line to `stderr`, keeping protocol JSON on `stdout` clean. The fixed embedded inference rules cannot be changed by a project.

## Run an Audit Without Changing Configuration

```sh
plugness-onto query --list
plugness-onto query --root PROJECT --name reach-egress --json
plugness-onto query --root PROJECT \
  --sparql "PREFIX plg: <https://plugness.dev/onto/core#> SELECT ?b WHERE { ?b a plg:Blueprint }" \
  --graph both --format csv
```

Select which graph to query with `--graph`:

- `source`: asserted triples from project files only.
- `inferred`: derived triples only.
- `both`: combined asserted and derived triples (the default).

Use `--file`, `--sparql`, or `--name` to select the query, and pass bindings with `--param ?var=<iri>` or a quoted literal. `--timeout` is bounded to 1–60 seconds with a supervised worker deadline. Only `SELECT` and `ASK` are allowed; updates, remote datasets, `SERVICE`, and nondeterministic functions are rejected before evaluation.

Node and Python callers use `ir.query` with `sparql`, `graph`, and `limit`, where FEP `inferred` maps to CLI `both`. Results contain `variables`, typed `rows`, `boolean`, `truncated`, and `diagnostics`. Pinned SPARQL requests against historical snapshots return `historical_source_graph_unavailable` instead of answering from current project files, while ordinary IR snapshot filters remain available.

## Enable Invariants Deliberately

```turtle
@prefix plg: <https://plugness.dev/onto/core#> .
@prefix inv: <https://plugness.dev/onto/invariant/> .
<https://example.org/demo#demo> plg:enableInvariant inv:secret-no-web .
```

Only Project-enabled invariants run, executing after source and inferred shape checks. An error stops compilation, while warnings remain visible.

Audit queries stop after shape checks so you can still inspect a graph that violates an enabled invariant. Invariants never alter the graph or grant Policy authority.

## Explicit Command Grammars

Host adapter extractor formats include `posix_command`, `powershell_command`, and `cmd_command`, declared in the checked host manifest rather than guessed from the OS.

These pure parsers accept bounded literal simple commands without execution. Expansion, unsupported expressions, command composition, `cmd` caret/variable expansion, and ambiguous native quoting are rejected and retain the runtime's deny/ask floor. These parsers do not constitute a vendor-hook enforcement measurement.

## Next Steps

- Named audit queries and IR equivalents: [Audit Queries](https://github.com/eastlighting1/Plugness-Onto/blob/main/docs/en/audit-queries.md)
- Authoring basics (Levels 0–3): [Ontology Authoring Guide](../en/ontology.md)
