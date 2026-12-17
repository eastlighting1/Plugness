# Codex generated configuration proposal

`codex_config_file::prepare` computes a read-only whole-file proposal for
`.plugness/generated/codex/config.toml`, as required by Annex C 7.5.1.
It never reads or changes user-home configuration and creates no directories.
Existing regular files are bounded observations; malformed old generated text
can be replaced because this is whole-file ownership. Symlink targets are
rejected, and the shared source reader checks containment for existing files.
Apply must revalidate observations and destination containment before writes.

Explicit manifest `codex_settings` supplies both sandbox mode and approval
policy, validated against the installed 0.118.0 help vocabulary. No defaults
are inferred. Fixed ASCII vocabularies prevent TOML injection. The deterministic
LF output includes the Plugness stdio MCP entry. Whole-file managed hashes use
LF normalization; plan hashes cover the exact output bytes.

This is a partial recipe, not completion of DR-BPT-04: Blueprint Fence and tool
mapping, all-write/execution approval evidence (G0-05), configuration-directory
isolation (G0-06), and launcher/config selection remain explicit pending items.
A declared sandbox or approval value is not proof of enforcement. In particular,
one static recipe cannot resolve different selected Blueprint fences.
Session-specific configuration under a session record is a separate deliverable.

Evidence: SRS Annex A2 DR-BPT-04; Annex C IF-HOST-28/30/38/40/46/47/54;
Annex F VT-PRB-03; local `tracking/host-probes/README.md` (in the [verification evidence asset](https://github.com/eastlighting1/Plugness/blob/v0.1.6/docs/history/verification/0.1.0.md)) and
`tracking/host-probes/host-json-format.md`. Current documentation differs from
installed help for some approval values, so no real-host gate is marked passed.
