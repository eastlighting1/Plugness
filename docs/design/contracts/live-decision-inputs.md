# Prepared Live decision input projection

`live_decision_inputs::resolve(&Context)` accepts a selected Blueprint name and
captured normalized spec, Shield resource envelopes and prepared effective merge
outcomes. It returns explicit `web`, compiled delegation `Rules`, and optional
`on_flag`. Every applicable Blueprint/selected Shield candidate is reconstructed
using `Schema::apply_live_values` and checked with `validate_spec`; start values
are untouched. Delegation rules are compiled even when no override changed them.

Only exact selected resource prefixes are projected. Other outcomes remain the
responsibility of the complete binder. Outcomes must already have been bound,
scope-selected and merged: their public structure is not an authorization proof,
and this adapter does not verify tightening or approvals again.

`web` must explicitly contain `on` or `off`. For each selected Shield, its resource
must exist and its effective `on_flag` must explicitly be `mark`, `ask`, or `deny`.
The strictest action across references is returned. No Shield references produces
`None`, telling the caller to retain its start behavior. Missing fields are not
silently defaulted by this adapter; normalized capture is the caller's contract.

The caller still evaluates start and Live delegation rules together and preserves
start restrictions. This module does not perform Shield pattern matching,
classification, input/output inspection, host extraction, Policy selection or
decision reduction. It supplies configured behavior, not a claim that a Shield
actually flagged content or that a runtime action is safe.
