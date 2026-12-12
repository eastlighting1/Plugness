# M6 invariants and SPARQL implementation evidence

2026-12-02. Scope: WBS 5.7; OF-INV-01–07 and OF-QRY-01–11. All changes are under Implement.

## Invariants

`onto-shacl` separates PostShapes (S5a) from Invariants (S5b); the frontend stops
before S5b when an earlier stage fails. Only typed Projects enable invariants.
The embedded thirteen-shape library is opt-in; complete enabled shape trees are
checked for unsupported components even when they have no target or a branch
would short-circuit. User checks return reports only and cannot mutate the graph.
Warning/Info severity stays warning even alongside error violations, with reports
ordered by invariant name/focus and first authored focus file/line. Blank focus
nodes report their owner IRI. Disabled user-defined invariants have a pure name
report API for the frontend's informational stderr output.

The shell invariant recognizes match, matchArgv and matchPath, so authoring
shorthands do not incorrectly become unconditional shell allows. Canonical
invariant names/messages are retained without a preceding focus prefix that
would change sort order.

Evidence: ten onto-shacl tests, including 26 valid/invalid corpus fixtures,
unknown/disabled/unsupported shapes, actual inference of secret/egress facts,
shell argv guards, mixed error/warning ordering and focus file/line provenance.
Test names: `corpus_tests::thirteen_shipped_invariants_have_positive_and_negative_cases`,
`exact_cases::tc146_enabled_unknown_and_inactive_project_shapes`,
`exact_cases::tc147_derived_facts_and_tc150_shell_shorthand`,
`exact_cases::tc152_error_and_warning_reports_keep_all_positions_and_order`.

## Query engine and surfaces

`onto-query` uses pinned Rust-1.85-compatible spargebra 0.3.4 / spareval 0.1.2 /
oxrdf 0.2.4. Parsing/evaluation uses no network handler or filesystem capability.
Both lexical and parsed-algebra guards reject updates, SERVICE/GRAPH/dataset
clauses and nondeterministic functions. SELECT/ASK support full SPARQL expression,
path, union, negation and aggregate evaluation. Ordering has N-Triples tie-breaks;
GROUP_CONCAT inputs are independently sorted for each aggregate. Parameter values
are typed bindings, not string substitution. Query text size, row bounds, deadline
and property-path dataset work are bounded. Blank-node internal file identifiers
are encoded injectively to valid RDF blank labels before passing into the engine.

CLI reads through S5a and skips S5b so invariant violations can be audited.
CLI graph `inferred` contains only derived triples; FEP `inferred` is `both`, per
OF-QRY-11. FEP capability `query` is advertised and returns IF-FEP-34 typed terms.
The frontend also now exposes curated `explain` responses for 1xxx–5xxx codes.
CLI table/JSON/CSV/TSV and twelve named questions are implemented. CLI supervises
a local worker process, including parsing, pure VALUES cross products and sorting,
so queries can be killed within the requested deadline even if the upstream
Rust-1.85-compatible evaluator has not reached its next dataset callback.

Evidence: eight onto-query tests cover the exact twelve FX-ACME named expected-row
files (hand authored from TC-ONT-166–170), eleven source/both equalities, shell-rule
removal, all forbidden keyword classes, literal/variable non-false-positives,
16,384/65,536 byte boundaries, original syntax positions, ordering, multiple
GROUP_CONCAT aggregates, row truncation and limits. Five real CLI/FEP integration
tests cover typed rows, capability and RPC error contract, all four formats,
parameters, file/compile stability and a 15,625,000-row VALUES cross product killed
with timeout=1 within two seconds. The same integration suite executes all twelve
FX-ACME named queries on both and eleven again on source (23 actual CLI calls),
and checks S5a-error/S5b-audit separation. The five tests passed in 8.26 seconds.
Strict all-target Clippy passed for the owned
crates and frontend. Root consolidated final platform logs supersede focused runs.

## Explicit boundaries

The property-path budget counts matching dataset visits across the full query when
it contains a path; it is conservative for mixed BGP/path queries, and does not
claim an upstream evaluator-internal path-step counter. The CLI worker provides
the hard timeout; direct library callers must supervise pathological pure VALUES
algebra, while the FEP caller uses the core frontend timeout. No external service,
credentials or vendor-host measurements are inferred from these tests.

TC-ONT-163 spells a term type `uri`; normative IF-FEP-34 and OF-QRY-11 specify
`iri`, which is implemented. The equivalent YAML/IR audit forms and their missing
class-information limits are documented in `plugness-onto/docs/audit-queries.md`.
Catalogue mapping does not turn all 230 ONT cases or host gates into PASS rows.
