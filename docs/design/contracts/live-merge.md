# Live merge primitives

`plugness_ir::live_merge::effective` implements the explicit directions of Annex
E 4.2 and RT-LIV-02..07. Its `MergeKind` descriptor must come from validated
schema metadata: no key name, data value, or naming convention infers a direction.
The annotation vocabulary is PROPOSED in Annex E and accepted by ADR-031/034.

The session override, if present, replaces the Domain override before merging
with start. JSON null counts as present. With neither override, start is validated
for canonical bounds and returned; the unused descriptor is not validated.
Intersect/union normalize arrays to canonical-JSON-byte sorted unique sets;
compound elements use canonical equality, not pattern containment. Min/max use
safe integers, free returns the override, enum_order requires a nonempty unique
list from loose to strict, and bool_strict requires the explicit strict boolean.
Byte ordering is deterministic canonical representation order, not locale or
numeric sorting. Inputs and result must satisfy the existing canonical subset.

Approval is deliberately incomplete: a differing override returns start and
`approval_pending=true`. There is no boolean authorization parameter or receipt
acceptance. This follows RT-LIV-07's conservative no-approval result; use a
non-approval directional descriptor for ordinary tightening where schema permits.
Approval authentication, single-use consumption, and schema grades/apply points
require separate integration. A pending result is not an authorization decision.

`ApprovalMinUsd` and `ApprovalMinUsdMap` are explicit directional descriptors
for Budget's approval-grade min metadata (B RS-BUDGET-01..05). They compare
`plugness_types::UsdAmount` exactly, including amounts beyond machine integer
range and six fractional digits, without floating point or micro-USD overflow.
Equal/decreased caps apply without pending approval. Increased caps retain the
start amount and mark approval_pending. Returned amount strings are normalized.
The map descriptor preserves omitted start keys, applies decreases per key, and
holds increases per key; a mixed map may therefore tighten some caps while
approval_pending is true. A new key fails NoStartValue: absence is not invented
as an infinite cap. Null is not a deletion operation. Every start cap is validated
when an override exists, including omitted keys. Key applicability remains a
schema-binding obligation. Existing no-override behavior is unchanged. These
descriptors do not accept authenticated approvals and cannot authorize raises.

StricterPolicy returns UnsupportedPolicy when an override exists: it requires
independent policy evaluation and stricter decision selection, not JSON merging.
Immutable rejects any override. No writes, schema generation, control command
validation, clock/apply-point scheduling, or policy execution are implemented.

Parser-independent resource bounds are 1 MiB canonical bytes per selected value
and result, 65,536 visited nodes, depth 32, and 4,096 set items or enum members.
A preliminary traversal bounds raw strings and nodes before canonical allocation.
Set inputs above the item limit are rejected even if deduplication would shrink
them. The caller remains responsible for schema validation of stored overrides,
including the Domain value shadowed by session.
