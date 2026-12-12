# Codex approval command evidence

`codex_approval_evidence::assess(manifest, parsed, tool, cwd)` checks the explicit
evidence needed before a Codex command approval enters decision evaluation.
It returns only `Ok(())` or the static `enforcement_below_required` reason, never
source command/path text. It does not authorize execution or establish sandbox
enforcement, executable identity, session identity or the authenticity of the
caller-observed cwd.

Only command requests are supported. File changes and managed-network requests
fail closed. The manifest host must be `codex`, and the selected tool must carry
shell kind and exec effect metadata. The request needs a nonempty raw `command`
and an absolute `cwd` naming an existing directory. Both request and observed cwd
must be absolute, canonicalize successfully, name directories and match.

The configured argv extractor runs against `Parsed::decision_input()`. Its argv
must equal POSIX parsing of the raw command exactly. If raw parsing reports an
unsupported construct, only the same extractor `UnsupportedCommand` category
is accepted. This preserves the later runtime's unsupported-command ask floor;
it is not approval of that syntax. Missing/wrong-type/different extracted values
fail closed. Neither `commandActions` nor `grantRoot` replaces missing command
or cwd evidence. No PowerShell/cmd interpretation is inferred.

Canonicalization is a point-in-time filesystem comparison, not a directory
handle or protection against later replacement. Tests use temporary directories
and synthetic manifests/approval envelopes; they do not attest a real Codex host.
