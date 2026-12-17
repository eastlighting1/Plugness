# Ontology Inference, Policy Grounding & Audit Queries

> Languages: **English** | [한국어](../ko/ontology-advanced.md) | [简体中文](../zh-CN/ontology-advanced.md)

Use the current core and frontend bundle with its matching `frontends.lock`. `plugness-onto` is a read-only inspection executable; `plugness-frontend-onto` accepts the same inspection commands and continues to serve the Frontend Protocol (FEP) on stdin/stdout when invoked without arguments.

```mermaid
flowchart LR
  G["Source RDF Graph"] --> S["SHACL Shapes"]
  S --> I["Bounded Inference"]
  I --> V["Grounding & Invariants"]
  V --> IR["Canonical IR"]
  I --> Q["SPARQL Audit (source, inferred, both)"]
```

## Explain Effective Values & Derivations

```sh
plugness-onto explain Blueprint/coder:fence.net --root PROJECT
plugness-onto explain Blueprint/coder:fence.net --root PROJECT --json
```

`explain` traces any effective value back through its provenance origin and complete inference chain down to asserted triples with file and line evidence. Generated Policy rules expose all five deterministic ordering components; explicit Policy lists preserve author order, while class-targeted rules expand strictly over the concrete tools used by the Blueprint.

When multiple inference paths yield semantically identical rules, `plugness-onto` deduplicates them while retaining the combined premise evidence. An inferred enforcement requirement strengthens an asserted requirement only when it sits strictly higher in `plg:levelBelow`. During compilation, a single inference metrics line is written to stderr so JSON protocol output on stdout stays clean, and the fixed embedded inference rules cannot be modified by a project.

## Run Read-Only SPARQL Audit Queries

```sh
plugness-onto query --list
plugness-onto query --root PROJECT --name reach-egress --json
plugness-onto query --root PROJECT --sparql "PREFIX plg: <https://plugness.dev/onto/core#> SELECT ?b WHERE { ?b a plg:Blueprint }" --graph both --format csv
```

Audit queries can target `source`, `inferred` (derived triples only), or `both` (the default). You can load a query via `--file`, `--sparql`, or `--name`, and pass parameter bindings with `--param ?var=<iri>` or a quoted literal. Execution is guarded by a `--timeout` bounded between 1 and 60 seconds under a supervised worker deadline; only `SELECT` and `ASK` queries are permitted, while updates, remote datasets, `SERVICE`, and nondeterministic functions are rejected before evaluation.

Node and Python callers issue queries through `ir.query` (`sparql`, `graph`, `limit`), where FEP `inferred` maps to CLI `both`. Explicit pinned SPARQL requests against archived historical snapshots return `historical_source_graph_unavailable` instead of silently reading current files. For all 12 built-in audit questions and their IR equivalents, see [`plugness-onto/docs/en/audit-queries.md`](https://github.com/eastlighting1/Plugness-Onto/blob/main/docs/en/audit-queries.md).

## Enable Project Invariants

```turtle
@prefix plg: <https://plugness.dev/onto/core#> .
@prefix inv: <https://plugness.dev/onto/invariant/> .

<https://example.org/demo#demo> plg:enableInvariant inv:secret-no-web .
```

Only invariants explicitly enabled on `Project` execute, running after both source and inferred SHACL shape checks. An error-level invariant halts compilation whereas warnings remain visible; audit queries stop right after shape checks so you can still inspect a graph that violates an enabled invariant. Invariants never mutate the graph or grant Policy authority.

## Explicit Command Grammars

Host adapter extractor formats include `posix_command`, `powershell_command`, and `cmd_command`, declared explicitly in the checked host manifest rather than guessed from the OS. These pure parsers accept bounded literal simple commands without executing them; unsupported expressions, command composition, or ambiguous quoting fail closed to the runtime's deny/ask floor.
