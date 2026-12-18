# Ontology Inference, Policy Grounding & Audit Queries

> Languages: **English** | [한국어](../ko/ontology-advanced.md) | [简体中文](../zh-CN/ontology-advanced.md)

This guide covers provenance tracing, read-only SPARQL audit queries, and project invariants in `plugness-onto`. `plugness-onto` is a read-only inspection binary; `plugness-frontend-onto` supports the same inspection commands and serves the Frontend Protocol (FEP) on stdin/stdout when invoked without arguments.

```mermaid
flowchart LR
  G["Source RDF Graph"] --> S["SHACL Shapes"]
  S --> I["Bounded Inference"]
  I --> V["Grounding & Invariants"]
  V --> IR["Canonical IR"]
  I --> Q["SPARQL Audit"]
```

Always pair the binary with the matching `frontends.lock` from your core and frontend bundle.

Python and npm packages do not put `plugness-onto` on `PATH`, so `uv run plugness-onto` and `npx plugness-onto` do not find it. Use the [Windows ZIP](https://github.com/eastlighting1/Plugness/releases), or call the file that the package installed: `.venv\Lib\site-packages\plugness\bin\plugness-onto.exe` (Python) or `node_modules\plugness-onto\bin\plugness-onto.exe` (npm).

## Explain Effective Values & Derivations (`explain`)

Use `explain` to trace where any effective value came from, including its file and line evidence:

```sh
plugness-onto explain Blueprint/coder:fence.net --root PROJECT
plugness-onto explain Blueprint/coder:fence.net --root PROJECT --json
```

`explain` walks the full provenance and inference chain down to asserted source triples.

- **Policy grounding**: Explicit Policy lists preserve author order, while class-targeted rules expand strictly over the concrete tools used by the Blueprint. Generated rules expose all five deterministic ordering components.
- **Deduplication and strengthening**: Semantically identical generated rules are deduplicated while retaining combined premise evidence. An inferred enforcement requirement strengthens an asserted one only when it sits strictly higher in `plg:levelBelow`.
- **Clean protocol output**: Compilation writes a single inference metrics line to `stderr` so protocol JSON on `stdout` stays clean. Embedded inference rules are fixed and cannot be altered by a project.

## Read-Only SPARQL Audit Queries (`query`)

Run read-only SPARQL queries to audit security boundaries and tool reachability across the compiled graph:

```sh
plugness-onto query --list
plugness-onto query --root PROJECT --name reach-egress --json
plugness-onto query --root PROJECT \
  --sparql "PREFIX plg: <https://plugness.dev/onto/core#> SELECT ?b WHERE { ?b a plg:Blueprint }" \
  --graph both --format csv
```

Select which graph to query using `--graph`:

- `source`: asserted triples from your project files only.
- `inferred`: triples derived by bounded inference only.
- `both`: combined asserted and inferred triples (the default).

Specify queries with `--file`, `--sparql`, or `--name`, and bind parameters via `--param ?var=<iri>` or a quoted literal. Execution enforces a `--timeout` between 1 and 60 seconds under a supervised worker deadline. Only `SELECT` and `ASK` queries are permitted; updates, remote datasets, `SERVICE`, and nondeterministic functions are rejected before evaluation.

Node and Python callers use `ir.query` (`sparql`, `graph`, `limit`), where FEP `inferred` maps to CLI `both`. Pinned SPARQL requests against historical snapshots return `historical_source_graph_unavailable` instead of silently reading current files.

## Enable Project Invariants

To activate built-in security invariants, declare `plg:enableInvariant` on your `Project` resource:

```turtle
@prefix plg: <https://plugness.dev/onto/core#> .
@prefix inv: <https://plugness.dev/onto/invariant/> .

<https://example.org/demo#demo> plg:enableInvariant inv:secret-no-web .
```

Only invariants explicitly enabled on `Project` run, executing right after source and inferred SHACL shape checks. Error-level invariants halt compilation, while warnings remain visible.

Audit queries stop right after shape checks so you can still inspect a graph that violates an invariant. Invariants are validation-only and never mutate the graph or grant Policy authority.

## Explicit Command Grammars

Host adapter extractors support three explicit shell grammars: `posix_command`, `powershell_command`, and `cmd_command`. The grammar is declared in the verified host manifest rather than guessed from the OS.

These pure parsers analyze bounded literal simple commands without executing them. Unsupported expansions, command composition, or ambiguous quoting fail closed to the runtime's `deny` or `ask` floor.

## Next Steps

- Authoring basics (Levels 0–3): [Ontology Authoring Guide](ontology.md)
- All 12 built-in audit queries and IR equivalents: [Audit Queries](https://github.com/eastlighting1/Plugness-Onto/blob/main/docs/en/audit-queries.md)
- Vocabulary, inference, and invariants reference: [Vocabulary & Invariants](https://github.com/eastlighting1/Plugness-Onto/blob/main/docs/en/vocabulary-and-invariants.md)
