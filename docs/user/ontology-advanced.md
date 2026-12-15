# Ontology inference, Policy grounding and audit queries

> Languages: **English** ([docs/en](../en/ontology-advanced.md)) | [한국어](../ko/ontology-advanced.md) | [简体中文](../zh-CN/ontology-advanced.md)

Use the current core/frontend bundle with its matching `frontends.lock`. `plugness-onto` is a read-only
inspection executable; `plugness-frontend-onto` also accepts the commands and
continues to serve FEP on stdin/stdout when invoked without arguments.

## Explain the effective value

```
plugness-onto explain Blueprint/coder:fence.net --root PROJECT
plugness-onto explain Blueprint/coder:fence.net --root PROJECT --json
```

The report includes origins and the inferred chain down to asserted triples with
file/line evidence. Generated Policy rules expose their five ordering components.
Explicit Policy lists keep their order; class targets expand to concrete tools.
Generated rules deduplicate semantically identical entries while keeping their
combined premise evidence. An inferred enforcement requirement strengthens an
asserted requirement only when it is higher in `plg:levelBelow`.

Compilation writes one inference metrics line to stderr. Protocol results remain
JSON on stdout. The fixed embedded inference rules cannot be changed by a project.

## Run an audit without changing configuration

```
plugness-onto query --list
plugness-onto query --root PROJECT --name reach-egress --json
plugness-onto query --root PROJECT --sparql "PREFIX plg: <https://plugness.dev/onto/core#> SELECT ?b WHERE { ?b a plg:Blueprint }" --graph both --format csv
```

The CLI graphs are `source`, `inferred` (only derived triples), and `both` (default).
`--file`, `--sparql` and `--name` select the query; `--param ?var=<iri>` or a quoted
literal supplies a binding. `--timeout` is bounded to 1–60 seconds and includes a
supervised worker deadline. SELECT/ASK are allowed; updates, remote datasets,
SERVICE and nondeterministic functions are rejected before evaluation.

Node/Python callers use `ir.query` with `sparql`, `graph` and `limit`. Its FEP
`inferred` graph means `both`, as required by the protocol. Results contain
`variables`, typed `rows`, `boolean`, `truncated` and `diagnostics`. The frontend
must advertise `query`; YAML does not acquire a SPARQL engine implicitly.
Historical source graphs are not archived by this implementation: explicit pinned
SPARQL snapshot requests return `historical_source_graph_unavailable` instead of
answering from current project files. Ordinary IR snapshot filters remain available.

## Enable invariants deliberately

```turtle
@prefix plg: <https://plugness.dev/onto/core#> .
@prefix inv: <https://plugness.dev/onto/invariant/> .
<https://example.org/demo#demo> plg:enableInvariant inv:secret-no-web .
```

Only Project-enabled invariants run, after the source and inferred shape checks.
An error stops compilation; warnings remain visible. Audit queries stop after the
shape checks so they can inspect a graph that violates an enabled invariant.
Invariants never alter the graph or grant Policy authority.

## Explicit command grammars

Host adapter extractor formats now include `posix_command`, `powershell_command`
and `cmd_command`. They are declarations in the checked host manifest, not an
OS-based guess. These pure parsers accept bounded literal simple commands without
execution. Expansion, unsupported expressions or command composition remain
unsupported and retain the runtime's deny/ask floor. cmd caret/variable expansion
and ambiguous native quoting are rejected. These parsers do not constitute a
vendor-hook enforcement measurement.

See `tracking/M6-ACCEPTANCE.md` for exact verification and carried judgments, and
`plugness-onto/docs/audit-queries.md` for named query questions and IR equivalents.
