# Versioned host declarations

These bundled declarations derive from the locally captured help/version and
Codex protocol export under `Implement/tracking/host-probes` (in the [verification evidence asset](../docs/history/verification/0.1.0.md)). They do not contain
measurements or pass G0 gates. Exact version bounds prevent extrapolation.

L1 entries and mechanism names are adapter targets, not observed availability.
The 4096-byte instruction limit is a conservative Plugness generation budget,
not an observed vendor maximum. `profile.tools` declares the normative authoring
vocabulary from Annex D2/B and the shared scenarios; it is not a measured loaded
tool inventory. Runtime admission still requires an independent exact inventory
observation from the driver. Unknown loaded tool/model inventories, extractors and
Claude hook/settings recipes remain unavailable. Claude help explicitly does
not establish those settings keys, so no recipe is fabricated. Codex's declared
read-only/on-request recipe uses the audited option vocabulary; actual behavior
still requires probes. Optional or variadic argument semantics are not generally
supported; their controlled options are rejected, and unknown options fail closed.

`doctor` reports declarations separately from the executable version observation.
Neither this file nor a user-written probe JSON can produce a measured plan.
The process-local probe cache binds binary bytes, version, manifest, configuration,
control and mechanism, and expires within 15 minutes.
