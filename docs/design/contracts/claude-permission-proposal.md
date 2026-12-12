# Claude permission byte proposal

`claude_permission_edit::propose(bytes, previous_ids, desired)` is a pure proposal operation. It performs no filesystem writes and does not prove host execution, host rule acceptance, enforcement, isolation, or policy compliance.

`Rule { category, rule }` is an explicit desired declaration. Categories are exactly `allow`, `ask`, and `deny`; rule strings must be nonempty, contain no Unicode control characters, and occupy at most 4096 UTF-8 bytes. This is a proposal input bound, not a claim about host syntax. No default permission rule is inferred.

Ownership identities are exactly `permission:<category>:<rule>`, split at the first two colons only. Duplicate desired identities and duplicate prior ownership identities are rejected. Returned `permission_ids` are lexically sorted and contain exactly the desired identities.

Only rule values matching prior recorded identities are owned. Duplicate occurrences of an owned identity are rejected even when removing that identity. A desired identity already present without prior ownership is an `OwnershipConflict`. A missing desired owned rule is restored; missing obsolete ownership is dropped. Missing rules are never silently adopted into a new baseline without repair.

Existing wanted owned values remain in place. Obsolete owned values and necessary comma tokens are removed; missing desired values are appended deterministically. All unowned value tokens, whitespace, unknown permission members, other categories, and other root members remain byte-for-byte intact. Missing objects/categories are inserted with the shared JSON member editor. Known permission categories must contain arrays of strings; malformed JSON, duplicate keys, wrong containers, and oversized input are rejected. Unowned rule strings are not subjected to recipe syntax validation.

An already satisfied proposal returns identical bytes. `changed` describes bytes only: dropping stale missing ownership can return `changed = false` with a new identity list. Empty bytes denote an absent file and remain empty when there are no additions. Whitespace-only input is malformed. The caller must capture and record the returned ownership identities with the proposed document as part of its transaction protocol.
