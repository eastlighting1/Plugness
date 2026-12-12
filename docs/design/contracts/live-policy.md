# Live Policy candidate

`live_policy::compile(project, blueprint, policies, domain, session)` returns a
`PolicySet` candidate. Inputs are captured Project/Blueprint specs, complete start
Policy resource objects, and two already captured Live value maps. The function
is pure and leaves all start inputs untouched.

Every start Policy is validated through `live_binding::Catalog`, including
resources not selected by the Blueprint. Policy-prefixed Live keys must be exact
`Policy/<Name>:spec.rules` entries targeting an existing resource. Other resource
and control keys are left to their respective binders; ignoring them here does
not certify them. Both scope proposals are separately Catalog-bound and checked,
so an invalid Domain entry is rejected even when a Session value shadows it.
Session rules replace the entire Domain rule list for the same Policy. This is
scope selection, not a rule union or first-match result merge.

The existing PolicySet compiler preserves Project deny limits, Blueprint policy
order, rule order, qualified identities and extensions. The returned set MUST be
evaluated alongside the original start PolicySet. Supply their independent
matches to `decision::Evidence.start_rule` and `live_rule`; the decision reducer
combines them conservatively. A Live no-match is neutral, and a Live allow cannot
relax a start deny. A caller must never replace start evidence with this candidate.

This helper does not load files, authenticate scopes, authorize approvals, infer
host extraction facts, execute extensions, apply timing boundaries or certify
the resulting runtime decision. Tests exercise scope replacement/order, unchanged
start inputs, malformed/shadowed/unselected entries, and selection plus decision
reduction for no-match and tightening.
