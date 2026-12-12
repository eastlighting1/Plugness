# Deterministic next-turn input rendering

The pure IR `turn_input` module renders active directive blocks and the user's
next input. It supports RT-TRN-14 and Annex E section 12.3's block form; it does
not perform Input Shield scanning, authenticate directive issuers, send host
input or grant permission to execute a turn.

`render(user_input, captured_rev, directives)` accepts borrowed directives with
ID, raw text, revision and a typed Operator/MainAgent/Plugness source.
`from_controls(user_input, captured_rev, effective_controls)` adapts the already
captured active steering list as operator directives. `Rendered` exposes the
combined input, directive prefix, directive count and captured revision.

Blocks are prepended in ascending bytewise ID order: `steer-10` precedes
`steer-2`. The same active list yields the same prefix on every following turn;
withdrawal is represented by omission from the supplied active list. Rendering
has no retained state and does not consume a directive. IDs and revisions reuse
control validation: duplicate/invalid IDs, zero directive revision, a revision
newer than the captured view and unsafe captured revisions are refused.

Annex E's generic TurnPlan/step-7 text says user input then directives, whereas
RT-TRN-14 explicitly requires inputs to start with directives. This implementation
follows the explicit RT-TRN-14 prepend requirement and section 5.4. It does not
implement the separate compaction/re-injection delivery path.

Raw directive text is limited to 2,048 UTF-8 bytes, not characters. Body HTML
escaping covers ampersands, opening/closing angle brackets and both quote types,
so literal closing and opening `plugness-directive` markers cannot create extra
blocks. Source attributes are selected from the enum; caller text cannot supply
an arbitrary attribute. The combined rendered input is bounded to 1 MiB;
escaping expansion and block overhead count toward that bound. The bound is a
conservative wire safeguard, not a model-context limit or token estimate.

User input is appended unchanged. Preserving user text is not an Input Shield
verdict and does not exempt the eventual assembled input from scanning or host
wire validation. Stop/pause and class-pending control state also require their
own ordered gates; rendering does not authorize ignoring them.

Tests cover stable repeated rendering, ID sorting independent of input order,
omission withdrawal, marker injection escaping, UTF-8/raw versus rendered bounds,
invalid IDs/revisions and the effective-controls adapter. No test invokes a host.
