# Codex approval parsing and reply construction

`codex_approval::Parsed::parse(&Message)` accepts only request envelopes for
`item/commandExecution/requestApproval` and `item/fileChange/requestApproval`.
It validates the bounded wire envelope and known parameter shapes against the
stored 0.118.0 CommandExecution/FileChange approval schemas, preserving the entire
params value. Required thread/turn/item identities are nonempty, control-free
strings capped locally at 4096 UTF-8 bytes; these extra identity restrictions
are adapter defensive limits, not claims about protocol string maxima.

Command and cwd may be absent or null. A non-null, valid
`networkApprovalContext` selects `ManagedNetwork`, separately from `Command`;
null/absence selects Command. `commandActions` are best-effort display hints and
never substitute for the actual command. Proposed exec/network policy amendments
are shape-checked and retained but never accepted or applied by this module.
Known fields follow their stored shapes; schema-open extra fields are preserved.

The private parsed value exposes immutable identifiers, original params, kind,
command/cwd and evidence availability. File-change parameters in this pinned
schema carry no actual changed-path list: `evidence.file_paths` is always false,
even if an unrecognized extra `paths` field or `grantRoot` exists. A grant root
is not a changed-path inventory. Command presence likewise does not establish
path completeness, host enforcement, or safe shell interpretation.

`answer(Level)` is a mechanical, pure mapping: Allow produces only one-time
`accept`, Deny only `decline`, and Ask returns `AwaitApproval` without a response.
Response IDs preserve the exact original signed integer or string. This API
never emits `acceptForSession`, execpolicy amendments or persistent network rules.
An unstable host grantRoot request is not evidence that host behavior is bounded;
the caller must gate unsupported request kinds and mechanisms separately.

No decision authentication, identity/session binding, operator approval wait,
deadline, duplicate-request consumption, Trail persistence or send occurs here.
The runtime bridge must obtain sufficient evidence, commit its decision before
sending, and fail closed for unsupported kinds; constructing a reply is not a
permission to send it.

`decision_input()` binds the RPC ID, method and original params for decision hashing and Trail recording. The ID is represented as `{type: integer|string, value: string}` so full-range signed i64 IDs remain distinguishable from string IDs without violating the IR safe-integer canonicalization rule. The response still carries the original wire ID type. Adapter extractors must explicitly address `/params/...`; no unbound field guessing is added. Stored 0.118.0 schemas do not declare availableDecisions; reply construction alone does not certify method evidence or permissions.
