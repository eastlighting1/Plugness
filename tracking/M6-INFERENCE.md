# M6 inference, ordering and grounding evidence

Date: 2026-12-02. Scope: WBS 5.4 and 5.5; all changes under Implement.

## Implemented production changes

- Fixed R1–R23b engine retains semi-naive bounded closure, numeric rule priority and deterministic first derivations. Premise/index ordering now uses UTF-16 N-Triples keys with canonical blank-node comparison labels. Derivations record their actual round, have sorted premises, and expose a common N-Triples serializer for CLI trace consumers.
- R5/R6 kind protection now follows the complete subclass ancestry before the first inference round. This closes a real authority leak in which a multi-hop subclass could be inferred as a resource type before R2 closure revealed its kind ancestor.
- Unsupported OWL diagnostics cover the previously omitted equivalentProperty, propertyDisjointWith, hasKey and datatype restriction/complement forms. Authoritative positions fail; unused vocabulary positions warn.
- Grounding consumes R21 strictness keys, computes only Tool-related class ancestors, recognizes individual specificity even among multiple targets, and exports the five-component ordering key through an explain-only API rather than an invalid extra IR Origin member.
- Equal semantic effects merge into the smallest-key representative with all contributors' premises. Ordered lists preserve expansion placement. Generated rules carry per-leaf origins, sorted premises and the selected most-specific target; G2 includes only consuming Blueprints' uses, and G1 Blueprint policy binding provenance uses the selected uses triple.
- Shared G2 policies use the union of consuming Blueprint tools, warn PLG-5205 on unmatched classes, and preserve individual rules without consumers. G3 validates deny decisions even when no tools match and warns for ineffective priorities. Generated policies enforce 1024 rules after semantic deduplication.
- PLG-5207 names the overlapping rules and strictness winner for equal-priority rules. Static detection proves overlap through equal/unconditional matches, existing Annex B containment rules in either direction and disjunction members. It does not claim a complete symbolic satisfiability solver for every pair of arbitrary condition trees.

## Verification

`M6-inference-ground-targeted.log`: 12 grounding and 8 inference tests pass (20 total, zero failures). Strict all-target Clippy for onto-infer and onto-ground passes. Owned Rust files formatted with rustfmt edition 2024.

New tests exercise multi-hop authority rejection, omitted OWL diagnostics, real derivation rounds/premise ancestry, multi-target specificity, unrelated ancestors, equal-effect provenance merging, ordered representative selection, shared-policy unions, no-match warnings, non-deny empty expansions, 1025-rule rejection, conditional overlap, and precise G2 consumer provenance. Earlier existing tests cover fixed rule data, bounded cycles, repeatable effects/levels, scope and name collisions, and explicit author order.

Root integration owns the compile stderr metrics, inferred single-valued conflict checks, projection of derived levels, origin schema support, explain CLI, actual product checks and consolidated final regression. The fuzz/catalog owner owns broader property campaigns and case inventories. This focused ledger is not blanket acceptance of the 230 ONT catalogue rows, and does not supersede final root evidence.

## M6 integration follow-up (final owned source)

The root delegated `provenance.rs`, `cli.rs` and projection integration for a second audit. Closed executable gaps:

- Ordered class/multiple-target rules defer their expansion to G2/G3, including classes identified by subclass edges rather than explicit owl:Class declarations. Policy IRI lists now project as resource references instead of incorrectly demanding literal values.
- Derived enforcement levels choose the maximum in levelBelow, preserving asserted origin on a tie and R15 origin when strengthened. Inferred single-value conflicts are scoped to owning resource/value-object mappings and actual SHACL targets rather than globally banning a predicate on unrelated vocabulary subjects.
- Projected field bindings cover nested value objects, maps and scalar sets, preserve predicate-chain keyPath, and render quoted/keyed selectors using the IR key-path implementation. Root subjects remain named IRIs for blank-node value-object origins. Grounded rule leaf keyPaths use predicates rather than IR field paths.
- Explain checks paths with the actual core schema (keyed sets versus positional lists), obtains the concrete generated Tool from the rule value for its ordering key, and includes matching final inference rules and their asserted sources. Real executable tests verify ordered class expansion, the R15/R10/R1 chain, concrete ordering keys, valid set selectors and rejection of positional selectors on sets.
- Repeated grounding recognizes an identical previously generated G1 Policy without duplicating Policy references; declared name collisions still fail.
- `onto-infer/tests/m6_rule_matrix.rs` exercises all 27 forms with 27 positive and 27 missing-premise fixtures, and independently re-runs every target derivation from its premises. This found and fixed missing Class-side-condition evidence in R23a derivations.

Final owned checks: `M6-inference-ground-final.log` has 30 passing Rust tests across inference/grounding/projection and their integrations (the rule matrix is one Rust test containing 54 fixtures); `M6-provenance-final.log` has five passing tests; `M6-explain-final.log` has two real executable tests. A subsequent focused boundary run verifies both 1024 success and 1025 rejection. Strict Clippy for frontend plus owned crates/all targets passed. Final root regression remains authoritative if later integration changes occur.

## Exact catalogue conflicts and unclaimed campaigns

- TC-ONT-089 expects R17a for input whose linksTo produces reaches by R17b in round one, whereas delegatesTo only becomes available after R16 in that round. D2 6.3 semi-naive fixed-round semantics requires preserving the earlier R17b derivation. No fabricated PASS is recorded for that contradictory expected result.
- TC-ONT-106 says no frontend diagnostic for equal-priority overlapping different decisions; OF-ORD-10 and TC-ONT-112 require PLG-5207. Production follows the warning requirement.
- TC-ONT-108 retains semantically identical deny effects that OF-GRD-06 and TC-ONT-123 require merging. Production follows semantic deduplication with merged evidence.
- The full 1000-graph/ten-orders campaign against an independent 27-rule oracle, deliberate nonterminating injected rule at round 1024, million-inferred-triple boundary campaign, and specified mutation campaign are not certified by the 54 fixture matrix. Consult the root catalogue ledger and property-campaign results for their precise current scope.

Final full-regression follow-up: `rdf:nil` empty-set provenance no longer emits a fictitious `[nil]` member. A new Policy.policyExtension empty-set regression passes. `M6-dual-frontend-fix.log` records all four actual dual-frontend tests passing, including all fifteen resource kinds, six presets, scalar partitions and the user-guide starts. Production source frozen after this fix; root consolidated evidence supersedes earlier logs.
