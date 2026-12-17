# Host manifest internal format, version 1

This is the implementation's versioned serialization contract. Annex B §7.4
lists the required capability facts but does not define their complete YAML
serialization. This document does not claim to be a verified host protocol or
replace the SRS. Host field names remain adapter data until their G0 gates pass.

The loader reads `hosts/<host>.yaml` from an explicitly supplied bundle root;
`<host>` is `claude` or `codex`. Bundling real manifests and verifying their
contents are separate release work. No real-host manifests or measured host
values are supplied by the synthetic tests.

## Encoding and bounds

Use UTF-8 YAML with exactly one document. The implementation uses
[`yaml-rust2`](https://github.com/Ethiraric/yaml-rust2), version 0.13.2 as resolved
in `Implement/Cargo.lock`, rather than a custom YAML grammar.

Internal manifest limits are 1 MiB of input, nesting depth 32, and 10,000 value
nodes. These are loader policy, not newly asserted IR requirements. Anchors,
aliases, explicit tags, merge keys, non-string mapping keys, duplicate mapping
keys, and floating-point values are rejected. Integers must be within the JSON
safe integer range. Quoting is required where YAML would otherwise interpret a
desired string as a different scalar type. Decoder errors expose safe reasons
and positions, never arbitrary input excerpts.

## Required top-level members

The root is a closed mapping; all five members are required.

| Member | Type and contract |
| --- | --- |
| `formatVersion` | Integer `1`. Other versions are rejected. |
| `profile` | Existing `host_manifest::ProfileFields` mapping described below. |
| `input_extractors` | Sequence of closed mappings `{tool, matcher, pointer}`. |
| `payload_fields` | Mapping of event name to a mapping of semantic field name to JSON pointer. |
| `controlled_options` | Sequence of distinct, nonempty strings identifying host CLI options controlled by Plugness. |

The last three collections may explicitly be empty. Empty configuration is not
evidence that an integration is complete. Missing collections are rejected, so
an omitted table cannot silently be treated as a deliberate empty table.

### Profile

Required members are `host`, `manifest_version`, `version_range`, `achievable`,
`hook_timeout`, `tools`, and `instruction_limit`. Optional members are
`mechanisms`, `extractors`, `class_support`, `hook_bindings`, and
`permission_bindings`, and `codex_settings`; unknown members are rejected.

- `host` is `claude` or `codex` and must match the loader's requested host.
- `manifest_version` is an explicit nonempty declaration identifier.
- `version_range` is `{min, max}` with both members present. A bound is a
  supported version string or explicit `null` for an unbounded end.
- `achievable` maps three-uppercase-letter component codes to `L0`–`L3`.
  `EGR`, `FNC`, and `POL` declarations are required by the current assessor.
- `hook_timeout` is a duration or `none`. `none` is preserved; it is not zero
  milliseconds and is not a measured absence of host capability.
- `tools` is a sequence of distinct nonempty tool names.
- `instruction_limit` is a positive safe integer.
- `hook_bindings`, only for host `claude`, is an optional sequence of closed
  objects `{event, matcher?, timeout_seconds}`. `event` is an ASCII letter
  followed by ASCII letters or digits, and each event occurs at most once.
  `matcher`, when present, is a nonempty string without control characters.
  `timeout_seconds` is an integer from 1 through 9007199254740991. Strings are
  retained exactly, and bindings retain declaration order. Omission means the
  recipe is unknown; an explicit empty sequence declares zero generated hooks.
  No event name, matcher, timeout or session/compaction binding is inferred.
  This is an internal declarative file-generation recipe, not proof that a
  host version recognizes the events or enforces the hooks. Consumers must
  separately check the complete handling requirements and timeout compatibility.
- `permission_bindings`, only for host `claude`, is an optional sequence of
  closed objects `{category, rule}`. Both strings are required. `category` is
  exactly `allow`, `ask`, or `deny`; `rule` is nonempty, has no control
  characters, and occupies at most 4096 UTF-8 bytes. This bound is local input
  policy, not a verified host limit. Duplicate `(category, rule)` pairs are
  rejected. Strings and declaration order are retained exactly. Omission means
  an unknown recipe; an explicit empty sequence declares no generated permission
  rules. No rule, default policy, precedence, or policy-to-rule translation is
  inferred. This internal file-generation recipe does not establish that a host
  recognizes or enforces a rule, or that the rules implement the IR policy.
- `codex_settings`, only for host `codex`, is an optional closed object with
  required string members `sandbox_mode` and `approval_policy`. The accepted
  sandbox values are `read-only`, `workspace-write`, and `danger-full-access`;
  approval values are `untrusted`, `on-failure`, `on-request`, and `never`.
  These spellings reflect the installed Codex 0.118.0 help declaration, not
  measured enforcement or policy defaults. Values are retained exactly.
  Omission means an unknown recipe; null, empty objects, missing members,
  unknown members, and other values are rejected. No sandbox, approval policy,
  or mapping from IR policy is inferred. Decoding this file-generation recipe
  does not certify installed-host behavior or authorize configuration activation.
- `class_support`, when supplied, is a closed mapping with both `models` and
  `efforts` present as sequences of distinct, nonempty strings, with the Class
  field bounds of 128 Unicode characters per model and 32 per effort. Values are exact
  host vocabulary: no case conversion, whitespace trimming, alias resolution,
  or model-name substitution occurs. These are independent vocabularies, not
  a claim that specific model/effort combinations have been measured. Omission
  means unknown inventory; `{models: [], efforts: []}` declares that neither
  vocabulary contains a supported value. `null`, missing members, duplicate
  values, and unknown members are rejected. This optional internal field supplies
  declaration evidence for DR-CLS-01 / PLG-7011 at plan; decoding it does not
  certify an installed host or invent an omitted Class effort/default.
- `mechanisms`, when supplied, maps declared component codes to distinct
  mechanism names. Omission means unknown; an empty map means an explicitly
  empty declaration. Mechanism names are not passing probe results.
- Legacy `extractors`, when supplied, is `{argv, path, url}`, each a set of
  declared tool names. It must exactly equal the inventory derived from
  `input_extractors`. The actual binding table is authoritative; declarations
  cannot advertise support without a configured implementation.

No measured host version, measured enforcement level, or probe result is read
from this declaration format. Those are separate runtime evidence.

### Input extractors

Each entry has exactly three string members:

| Member | Meaning |
| --- | --- |
| `tool` | Exact tool name, which must be in `profile.tools`. |
| `matcher` | `argv`, `path`, or `url`. |
| `pointer` | Valid RFC 6901 JSON pointer into normalized tool input. Empty string selects the input root. |

Duplicate `(tool, matcher)` entries are rejected. `~0` and `~1` are the only
pointer escapes. An argv extractor requires an array of strings; path and URL
extractors require strings. No extractor guesses a field name, coerces values,
splits shell text, resolves a filesystem path, or normalizes a URL. Missing
bindings, missing values, and wrong value types remain distinct unknown results.

### Payload fields and controlled options

`payload_fields` keeps unverified host field paths in one table, as required by
IF-HOST-02. Both event names and semantic field names must be nonempty and have
no control characters. Every value is a valid JSON pointer; root pointers are
allowed. Field vocabulary and event interpretation belong to the consuming
adapter. This map alone does not claim support for an event or required-field
validation, and it does not fabricate a host payload contract.

`controlled_options` similarly records declarations used by the eventual
launcher. The decoder does not invoke a host, parse command lines, or establish
that the options work on an installed host version.

## Normative links and remaining verification

- FR-HST-08: versioned bundled capability manifests.
- Annex B §7.4: manifest facts, extractor reassessment, and plan inputs.
- RS-POLICY-27 / CHK-6013: per-tool extractor support and unknown handling.
  Rules on shell or write tools that the selected host does not list in
  `profile.tools` are not reported: such calls are refused before Policy runs.
- DR-CLS-01 / PLG-7011 / ADR-086: explicit model and effort support at plan.
- Annex C IF-HOST-02: host payload field names centralized in manifest data.
- Annex C host launcher contract: controlled CLI options come from the manifest.
- G0-01 through G0-08: actual host capability and payload verification.

Successful decoding proves conformance to this internal data contract only.
It does not prove actual host behavior, complete plan evidence, runtime policy
execution, or configuration activation authorization.

### Optional argument grammar

The five required top-level members remain required; the closed root additionally
accepts optional `argument_options`, a map from canonical option spelling to
`flag` or `value`. Absence means unknown grammar, not an empty accepted grammar.
When supplied, every controlled option must occur in the grammar, including each
explicit alias. Unknown names/arities and null are rejected. `value` consumes the
next argv token verbatim or an attached value; `flag` does not consume a value.

The manifest wrapper's parsed argument inspection returns overrides and unknown
indices without rebuilding argv or exposing values. Short bundles are interpreted
according to declared arities. Unknown options stop parsing because the remaining
argument boundaries cannot be known. This declaration is not a real-host parser
probe; subcommand-specific grammar, optional-value forms and host-specific escape
semantics require further adapter evidence before complete launcher acceptance.
