# Ontology Inference, Policy Grounding and Audit Queries

> Languages: **English** ([docs/en](../en/ontology-advanced.md)) | [한국어](../ko/ontology-advanced.md) | [简体中文](../zh-CN/ontology-advanced.md)

Use the current core/frontend bundle with its matching `frontends.lock`. `plugness-onto` is a read-only inspection executable; `plugness-frontend-onto` accepts the same commands and continues to serve FEP on stdin/stdout when invoked without arguments.

## Explain the Effective Value

```sh
plugness-onto explain Blueprint/coder:fence.net --root PROJECT
plugness-onto explain Blueprint/coder:fence.net --root PROJECT --json
```

The report includes origins and the inferred chain down to asserted triples with file and line evidence. Generated Policy rules expose their five ordering components. Explicit Policy lists keep their order, while class targets expand to concrete tools. Generated rules deduplicate semantically identical entries while keeping their combined premise evidence. An inferred enforcement requirement strengthens an asserted requirement only when it is higher in `plg:levelBelow`.

Compilation writes one inference metrics line to stderr, keeping protocol results clean as JSON on stdout. The fixed embedded inference rules cannot be changed by a project.

## Run an Audit Without Changing Configuration

```sh
plugness-onto query --list
plugness-onto query --root PROJECT --name reach-egress --json
plugness-onto query --root PROJECT --sparql "PREFIX plg: <https://plugness.dev/onto/core#> SELECT ?b WHERE { ?b a plg:Blueprint }" --graph both --format csv
```

The CLI graphs are `source`, `inferred` (derived triples only), and `both` (default). Use `--file`, `--sparql`, or `--name` to select the query, and pass bindings with `--param ?var=<iri>` or a quoted literal. `--timeout` is bounded to 1–60 seconds and includes a supervised worker deadline. Only `SELECT` and `ASK` are allowed; updates, remote datasets, `SERVICE`, and nondeterministic functions are rejected before evaluation.

Node and Python callers use `ir.query` with `sparql`, `graph`, and `limit`. Its FEP `inferred` graph maps to CLI `both`, as required by the protocol. Results contain `variables`, typed `rows`, `boolean`, `truncated`, and `diagnostics`. The frontend must advertise `query`; YAML does not acquire a SPARQL engine implicitly. Historical source graphs are not archived by this implementation: explicit pinned SPARQL snapshot requests return `historical_source_graph_unavailable` instead of answering from current project files. Ordinary IR snapshot filters remain available.

## Enable Invariants Deliberately

```turtle
@prefix plg: <https://plugness.dev/onto/core#> .
@prefix inv: <https://plugness.dev/onto/invariant/> .
<https://example.org/demo#demo> plg:enableInvariant inv:secret-no-web .
```

Only Project-enabled invariants run, after the source and inferred shape checks. An error stops compilation, while warnings remain visible. Audit queries stop after the shape checks so you can still inspect a graph that violates an enabled invariant. Invariants never alter the graph or grant Policy authority.

## Explicit Command Grammars

Host adapter extractor formats include `posix_command`, `powershell_command`, and `cmd_command`. They are declared in the checked host manifest rather than guessed from the OS. These pure parsers accept bounded literal simple commands without execution. Expansion, unsupported expressions, or command composition remain unsupported and retain the runtime's deny/ask floor. `cmd` caret/variable expansion and ambiguous native quoting are rejected. These parsers do not constitute a vendor-hook enforcement measurement.

See [`plugness-onto/docs/en/audit-queries.md`](https://github.com/eastlighting1/Plugness-Onto/blob/main/docs/en/audit-queries.md) for the named audit queries and their IR equivalents.
