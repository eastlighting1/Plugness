# Captured Live preparation

WBS 3.6.6.3 and 3.4 integration foundation.

`core::live_preparation::read` performs bounded byte capture, envelope/history inspection, both-scope resource validation, reserved-control decoding, Live Policy candidate compilation and supported scalar/set effective merging. It returns one revision with the prepared data; there is no cached or previous-state fallback on failure. Read failures, structural corruption and files requiring recovery are distinct outcomes. It does not perform the required recovery itself.

`prepare` accepts an already captured Inspection and explicit start Context. All Catalog resources, project/Blueprint specs, Policy inventory and start controls must be supplied from the same authenticated start snapshot/session; this API does not authenticate them. Policy candidates must be evaluated alongside the start PolicySet, using the existing stricter decision reducer. Unselected or shadowed malformed resource overrides are not ignored. Resource values with pending approvals retain their unexpanded start limits; class control remains pending.

The prepared data is not a host-execution capability. Snapshot/session binding, approval ledger checks and consumption, Live writes/recovery, P1/P2/P3 driver application and the final decision-entrypoint wiring remain required. The read path has the capture module's path-race and uncached-read limitations.

Integration tests construct canonical scope envelopes and history, inspect them and prepare start/Live Policy candidates, stop controls, scalar caps and pending budget expansions. They check session precedence and malformed shadowed/unknown keys.
