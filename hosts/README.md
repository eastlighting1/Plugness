# Versioned host declarations

These bundled declarations derive from the locally captured help/version and
Codex protocol export under `tracking/host-probes` (in the [verification evidence asset](https://github.com/eastlighting1/Plugness/blob/v0.1.6/docs/history/verification/0.1.0.md)). They do not contain
measurements or pass G0 gates. The Codex range is bounded to prevent
extrapolation. The Claude range has no upper bound because every Claude launch
qualifies the installed binary first; only 2.1.186 has been tested.

L1 entries and mechanism names are adapter targets, not observed availability.
The 4096-byte instruction limit is a conservative Plugness generation budget,
not an observed vendor maximum. `profile.tools` declares the normative authoring
vocabulary from Annex D2/B and the shared scenarios; it is not a measured loaded
tool inventory. Runtime admission still requires an independent exact inventory
observation from the driver. Claude input extractors are declared
for tools with a required command, path or URL field; they let policy rules match
and are not enforcement evidence. Codex's declared
read-only/on-request recipe uses the audited option vocabulary; actual behavior
still requires probes. Optional or variadic argument semantics are not generally
supported; their controlled options are rejected, and unknown options fail closed.

Claude's hook and permission recipes are explicitly empty: Plugness writes nothing
to the project's `.claude/settings.json`. A launched session loads no settings
source and receives an inline `ask` rule for each tool, so every call reaches the
stdio permission callback (`permission_callback`). Before each launch the same
binary runs a scripted turn on a loopback endpoint with a dummy key. Every tool
must be refused without an effect, and permitted control calls must work. That result
is the L1 evidence for EGR and FNC and the L2 evidence for POL. It does not measure operating-system isolation.

The L3 entries for EGR and FNC apply only to the `container` mechanism: a Linux
container without a network, with a read-only root, started from the image in
`PLUGNESS_CLAUDE_IMAGE`. Before each launch a probe inside the container attempts
forbidden writes and connections, and Plugness checks the effects from outside. The
scripted turn then runs in a container with the same options. Without an image the
evidence for EGR and FNC stays L1. POL is L2 in both cases, because Plugness
decides every call from its arguments.

`doctor` reports declarations separately from the executable version observation.
Neither this file nor a user-written probe JSON can produce a measured plan.
The process-local probe cache binds binary bytes, version, manifest, configuration,
control and mechanism, and expires within 15 minutes.
