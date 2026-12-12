# Start resource binding for Live values

WBS 3.6.6.3, RS-LIVE-02/03/09 and RT-LIV-10 foundation.

`live_binding::Catalog` captures explicit kind/name/start-spec resources, checks resource schemas and refuses duplicates. The caller supplies normalized, authenticated start resources; this helper does not load or certify a snapshot and does not invent missing start defaults. `bind` resolves every proposed resource key to its actual descriptor, checks its own Live annotation and value constraints, then returns the captured start value and apply/merge metadata. Unknown resources, absent start values, immutable fields and invalid values fail with static reasons. Parent annotations do not grant mutability to children. Each proposal is also substituted into a copy of the start resource using descriptor-based selectors, and the whole resource descriptor is revalidated to preserve ancestor collection constraints.

Bindings are structural proposals, not authorized updates. `effective_values` binds both Domain and session documents even when a session value shadows a Domain value, then computes supported scalar/set merges using the start value. It returns only keys with overrides. Enum orders are explicitly mapped for Blueprint web and Shield on_flag; unknown `stricter` fields fail rather than guessing an order. Policy rule lists require the decision evaluator and return an error here. Budget min-grade USD caps use exact decimal direction: decreases apply without approval; increases retain start caps with pending status. Whole limit maps retain omitted caps and refuse newly introduced caps without start values. Directionless approval fields retain start with pending status. Authenticated approval application remains unfinished.

Reserved controls currently require their separate control schema and are explicitly refused here. Both each scope and the merged effective map undergo combined descriptor and resource-specific cross-field validation. Overlapping parent/child paths and equivalent selector aliases are rejected. Approval verification, cross-resource semantics, scope authorization and P1/P2/P3 application remain separate. This module is not yet wired into decision execution.



