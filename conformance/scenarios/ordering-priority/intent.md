# SC-ordering-priority
 · O (source), Y (expanded source) · M6
- *Intent.* Ontology rules have no order; the compiler orders them deterministically: `plg:priority`, then strictness (`deny`, `ask`, `allow`), then target specificity (individual tool, subclass, superclass), then rule IRI.
- *Exercises.* POL. FR-ONT-10, FR-ONT-13, ADR-015, VT-PAR-05.
- *Input.* Eight O rules covering every tie-break level, listed in two shuffled Turtle files; Y source: the list in the resulting order.
- *Expected.* `rules` in the order of the four keys; compiling the O source twice, with the triples in different file order and with different blank-node labels, gives equal snapshot IDs.

