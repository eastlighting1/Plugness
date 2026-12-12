# Live field descriptor validation

`plugness_ir::schema::Schema` exposes `live_field_at_path(start, path)` and
`validate_live_value(start, path, proposed)`. Both return `LiveField` with the
descriptor's explicit `grade`, `apply`, and optional `merge`. Input paths begin
with `spec`; the caller supplies the already validated, normalized start spec.
No defaults are inserted and exported JSON Schema is never reinterpreted.

The implementation follows Annex B RS-LIVE-02/03: missing annotations mean
immutable, and parent annotations are not inherited. Immutable targets return
`Immutable`. A declared field absent from the start returns `MissingStart`;
an undeclared descriptor path returns `UnknownPath`; invalid path grammar or
root returns `InvalidPath`. Connector branch selection uses the start's actual
type discriminator; an absent discriminator is not guessed. Opaque JSON
subtrees have no addressable field descriptor.

Value validation uses the existing descriptor engine, including scalar syntax,
bounds, closed objects, required children and collection uniqueness. Errors are
reported relative to the requested field path. Selector lookup uses the engine's
existing index/set identity semantics.

Explicitly mutable collection descendants are supported, including Blueprint
`spec.delegate[child].tools`. After field validation, the proposal is replaced in
a private clone of the start spec using the engine's descriptor-aware selectors.
The entire reconstructed root is descriptor-validated, preserving ancestor list
uniqueness, bounds and object rules. `AncestorConstraint` means reconstruction
could not be performed using the actual descriptor. Metadata lookup alone does
not validate a proposal. Immutable descendants still return `Immutable`; parent
metadata never grants child mutability. Budget limit leaves remain addressable.

`apply_live_values(start, &BTreeMap<String, Value>)` returns a combined candidate
spec. Every field's explicit annotation, descriptor and target location are
resolved against the same start. Each proposed subtree is shape-checked before
replacement; the entire combined candidate is then descriptor-validated. This
allows simultaneous valid identity swaps and catches combined uniqueness
violations without relying on intermediate partial proposals.

All locations are frozen as typed object keys or array indices obtained from the
actual descriptor selector. Numeric identity selectors remain identities, not
positions. Equal locations (including escaped selector aliases) and parent/child
overlaps return `ConflictingPaths { first, second }`. Replacements occur only in
a private clone; no partial mutation escapes on failure. An empty map returns a
clone after root descriptor validation. The returned candidate permits the
caller to run `validate_spec(kind, name, &candidate)` for resource-level semantic
and name-dependent checks beyond the descriptor engine.

This is a field binding and value-shape boundary only. Success does not authorize
approval, establish a tighten relation, compute effective values, validate an
approval ledger, prove whole-resource cross-field semantics after merging, or
certify YAML, scope history or atomic application. Whole-root descriptor checking
does not prove semantic relations. Combined overrides receive descriptor checks
through `apply_live_values`, but resource semantic checks remain separate
runtime contracts. In particular, a shape-valid replacement may still violate
the field's tighten/approval policy and must not be applied based on this result.

Focused tests cover real Egress metadata/bounds/uniqueness, immutable fields,
missing versus unknown paths, noninheritance, ancestor uniqueness rejection,
Blueprint identity selectors and explicit Budget child annotations. Combined
tests cover uniqueness collisions, simultaneous identity swaps, numeric identity
versus position, untouched start values, ancestor overlaps and selector aliases.
