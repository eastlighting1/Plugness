# SC-limits-deny-rules
 · Y+O · M2
- *Intent.* Project-level deny rules (the `starter` pack protects operator sub-commands) run before every Policy and cannot be removed by a lower layer.
- *Exercises.* POL, CTL (self-approval defense). FR-YML-11, NFR-SEC-07, RS-PROJECT-37, RS-POLICY-29.
- *Input.* `Project.limits.deny_rules` with `Bash argv [plugness, approve, "**"]`, `[plugness, deny, "**"]`, `[plugness, live, "**"]`, `[plugness, control, "**"]`, `[plugness, apply, "**"]`, `[plugness, serve, "**"]`, `[plugness, task, accept, "**"]`; a Policy that tries to allow `plugness approve`.
- *Expected.* The seven deny rules in `limits.deny_rules`; the Policy rule is present in its Policy (the runtime test `ET-POL` proves the deny wins, because the deny rules are evaluated first).


The attempted Policy allow is shadowed by the preceding immutable Project limits deny rule; PLG-6003 for Policy/try-allow is required. This is the intended safety ordering, not a reason to change the rule.
