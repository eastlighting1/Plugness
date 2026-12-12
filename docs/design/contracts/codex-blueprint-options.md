# Blueprint requests for Codex

`codex_options::assess` is pure extraction from normalized, semantically valid
IR, with validation of consumed Blueprint and Egress shapes. It selects one
Blueprint or all Blueprints in lexical order. Missing normalized fence fields
are errors, not permission to fall back to host defaults.

Fence is an inline Blueprint object, not a resource reference. Core schema
normalization supplies `workcell`, `off`, `off` for fs/net/shell; Project limits
are ceilings, not a separate default Fence. The normative Annex B/schema net
vocabulary is `off|egress`; Annex A1's earlier `on|off` prose is not accepted.
Egress references are resolved and retained. All fence members, including paths,
and the exact sorted tool set remain visible in the returned request.

`read_only` maps to a `read-only` sandbox candidate. `workcell` maps to a
`workspace-write` candidate with unresolved workcell-root binding. `paths` has
no candidate until an exact writable-roots mapping is implemented. The function
never chooses `danger-full-access`. Network, shell and tool enforcement remain
pending, and no approval policy is invented.

`shared` means only that all selected Fence/tool/Egress requests are equal.
It is false for differing paths, network policies, shell settings or tool sets,
even when the sandbox-mode candidate matches. It does not prove other settings,
classes or session state can share one configuration. Real-host acceptance and
enforcement probes remain necessary under DR-BPT-04/05, DR-FNC-01 and VT-PRB-03.
