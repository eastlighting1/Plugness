# Claude managed settings identity

This internal projection defines how this adapter records managed units of
`.claude/settings.json` for IF-HOST-46/54/55. It is not an upstream settings
schema, a host acceptance test, or proof of G0 enforcement.

The adapter applies only to host `claude`, this exact project-relative path,
and `json_entries` records with nonempty explicit entry metadata. Unknown IDs,
duplicate IDs, or missing metadata are unsupported rather than inferred.

## Hook events

An ID `hook:<event>` owns the projection of every handler whose `command`
string starts with the literal prefix `plugness hook`. This follows the
ownership rule, not a shell parser or a guessed host event allowlist.

The projected entry is `{event, groups}`. `event` is the exact event name.
`groups` retains original group order, every group field (including matcher
and unknown fields), and a `hooks` array containing only owned handlers in
their original order. Every field of each owned handler is included. Groups
without owned handlers are omitted. Thus an unrelated user handler is not
managed merely because it shares a matcher group with Plugness.

Event changes, matcher changes, owned handler deletion/addition/reordering and
unknown owned-field changes affect the hash. Every actually owned hook event
is captured even if its ID was not recorded: unexpected owned events are
`modified`, not ignored. Loss of all handlers for a recorded event is `missing`
unless another changed or newly owned entry also makes the file `modified`.

## Permission rules

An ID `permission:<category>:<rule>` identifies one exact string in `allow`,
`ask`, or `deny` under the `permissions` object. Only the first two colons are
separators; colons inside the rule remain part of it. Empty rules are invalid.
Only identities supplied by the applied record are owned. Other permission
rules remain user-owned.

The projected entry is `{category, rule}`. Moving a rule to another category
does not satisfy the recorded identity. A missing rule is `missing`; multiple
copies of an owned rule are malformed and `modified` rather than silently
deduplicated. Unknown user permission fields are not projected.

## Hashes and failures

Each entry hash covers RFC 8785 canonical JSON of its projection. The managed
file hash covers the canonical JSON array of projected entries in lexical ID
order. This contextual representation is an internal adapter convention;
upstream documentation does not define Plugness entry IDs or their hashes.
Both entry and aggregate hashes must match for `ok`.

Malformed JSON, duplicate JSON keys, wrong known container types, or malformed
handler shapes are `modified` with no trustworthy actual hash. Capturing
permission ownership reports missing permission IDs explicitly; a future
record writer must not discard that evidence when creating a baseline.

The declared hierarchy follows the official [hooks reference](https://code.claude.com/docs/en/hooks#configuration)
and [permissions reference](https://code.claude.com/docs/en/permissions), as
recorded in `tracking/host-probes/host-json-format.md` (in the [verification evidence asset](https://github.com/eastlighting1/Plugness/blob/v0.1.6/docs/history/verification/0.1.0.md)) on 2026-11-30. Those live
documents are not version-pinned to locally installed Claude Code 2.1.186.
File comparison does not certify host parsing, precedence, execution or isolation.
