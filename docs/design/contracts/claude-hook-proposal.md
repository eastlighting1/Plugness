# Claude hook proposal

`claude_hook_edit::propose` accepts an explicit sequence of event, optional
matcher, and timeout declarations. It does not choose events or claim that the
installed host accepts them. Session-start and compaction events must not be
inferred from this editor. No permission setting is generated or changed.

One command handler is proposed per unique event, in a group with the supplied
matcher when present. The command is exactly `plugness hook claude <event>`;
the handler has type `command` and the supplied positive safe-integer timeout.
Event spelling is restricted to an ASCII letter followed by ASCII letters or
digits, preventing shell syntax from entering the command. This syntax check is
not a host event allowlist or a G0 result.

Existing ownership follows [the managed-settings projection](claude-settings-managed.md).
Every handler whose command starts with `plugness hook` is replaced, including
obsolete events absent from the new recipe. A group containing only owned
handlers can be removed as one managed value. In a mixed group, only owned
handler values and the comma tokens required to keep the array valid are
removed. User handlers, group metadata, whitespace and permission settings remain
byte-identical. New managed groups are appended using canonical JSON. Empty old
event arrays remain rather than deleting unrelated surrounding bytes.

Before editing, the current managed-hook projection is compared with the
requested projection. Equal projections return the original bytes exactly,
including formatting. This makes repeated proposals idempotent even when the
existing desired handler shares a group with user handlers.

Duplicate JSON keys, invalid known container shapes, duplicate recipe events,
unsafe event text, and invalid timeout values are errors. Empty input denotes
an absent file; nonempty whitespace-only input is malformed. The result is only
an in-memory byte proposal. It neither writes settings nor establishes hook
enforcement, permission fallback, source isolation, or host acceptance.
