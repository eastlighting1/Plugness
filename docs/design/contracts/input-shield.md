# Pure Input Shield evaluation

`input_shield::Shield::compile` accepts a normalized Shield specification and
builds the linear-time regex checks. Evaluation accepts original bytes, a typed
source, a reference, declared MIME, and an optional classifier result. It returns
a pass/flag/block assessment, rule IDs, optional classifier score, digest, byte
count, and optional wrapped delivery. It does not execute a classifier or deliver
anything to a host.

Size is checked before MIME, patterns, and classifier. Over-size input is blocked
without truncation. Declared JSON must parse as JSON; text declarations are
checked conservatively against binary signatures and controls. This is a limited
content check, not a universal MIME detector. Invalid UTF-8 fails closed; no
binary-allowed exception is implemented because the normalized schema provides
no such explicit rule. UTF-8 BOM and CRLF are normalized for matching. The digest
and byte count use the original bytes: the encoding-specific DR-ISH-11 rule takes
precedence over DR-ISH-01's decoded-body wording.

Patterns honor `applies_to`; tool and connector results share `tool_result`.
Flags accumulate until the first block. A configured classifier requires a valid
integer score in 0..1000. Missing, errored, or out-of-range scores block with
`classifier_error`; block threshold is checked before flag threshold, inclusively.
Without a classifier configuration only rules run. Enforcing the proposed 500 ms
backend deadline remains the caller's responsibility.

Delivered data uses the fixed untrusted wrapper with source, reference, result,
and digest. Both opening and closing delimiter injections are escaped. Blocked
user input has no delivery; blocked non-user input contains only a wrapped block
notice, never the original body. A returned delivery string is not authorization
to send it: DR-ISH-07 still requires an atomic successful Trail write before
delivery, and a write failure must prevent delivery.

`Config::input_shields(&ObservedP2)` implements selected Shield/Live binding:
the observed catalog must exactly match the compiled configuration, selected
resource references are exact, and effective fields pass schema projection.
This binding does not turn the observation into a host acknowledgement.

This layer does not implement the full DR-ISH-01..11 end-to-end controls.
Turn orchestration, real classifier execution, per-turn flag
propagation into decisions, built-in-tool containment, doctor coverage, and host
delivery are separate boundaries. In particular it does not prove that a Codex
turn was stopped or that a built-in tool result was intercepted. Tests exercise
normalized rules, encoding and MIME checks, threshold failures, source coverage,
original-byte hashes, and replacement/escaping entirely in memory.

No waiting-state or other Ledger mutation occurs here. Checking the complete
assembled turn input, including steering directives, before host dispatch remains
a separate integration step. A supplied classifier result is data, not evidence
that a trusted backend ran or met its deadline.
