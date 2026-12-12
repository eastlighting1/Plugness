# Pure no-progress tracking

The pure IR `no_progress` module provides evidence counters for RT-TRN-09 and
Check no-progress configuration; it does not execute the T13 transition, stop a
host, persist usage or prove that callbacks represent actual executed calls.

`Limits::from_check(name, normalized_check)` reads schema-validated Check
configuration. `Limits::compile` accepts the exact normalized `no_progress`
object. This implementation follows Annex B RS-CHECK-08..10's two separate
thresholds: same_call defaults to 3 (range 2..1000), idle_turns defaults to 4
(range 1..1000). Annex E's generic `Check.no_progress.n`, default 5, conflicts
with those existing resource-schema fields and is not an alternative accepted
input. `tighten` takes the per-field minimum; increasing a Live threshold cannot
relax the start threshold.

There is no `disabled` boolean, `false` value or zero threshold in Annex B's
Check schema. A caller without a bound Check must handle absence explicitly;
this module does not invent a disabled configuration. Binding and Live read
integration remain separate from the pure threshold operation.

`Tracker::new(baseline)` requires an explicit SHA-256 diff baseline. Each accepted
`observe_call(tool, args)` hashes the tool and canonical JSON arguments and
increments the same-call run. The first call counts as one; a changed tool or
argument digest restarts the run at one. Object member order does not affect
identity, while array order and actual argument content do. Raw argument payloads
are not retained by the tracker. Completing a turn does not itself break the
consecutive call streak; an observed different tool/argument digest does.

`complete_turn(diff_digest)` compares a completed turn with the previous diff,
starting with the supplied baseline. The first unchanged completed turn counts
as one idle turn; an actual change resets idle to zero and replaces the baseline.
Therefore idle_turns=1 fires on the first completed unchanged turn, without an
extra uncounted baseline-establishment turn. The caller must supply the initial
Workcell digest before execution and deliver each completed turn once.

`check(limits)` returns independent same_call/idle_turns flags and `exhausted()`.
Equality reaches a threshold. Tightening can make existing evidence exhausted
without resetting counters. Invalid tool/arguments, unsafe canonical numbers,
NUL content, excessive depth or the conservative 1 MiB escaped-size bound are
rejected without partially changing either counter or the previous call digest.
Diff input is a typed SHA-256, so invalid raw digests are rejected before use.

The explicit baseline and first-call counting conventions resolve the otherwise
ambiguous off-by-one wording in RT-TRN-09; they are documented implementation
choices, not evidence of host lifecycle integration. Tests use normalized Check
defaults, canonical argument permutations, changed-call resets, first-turn idle
boundaries, invalid-input atomicity and per-field tightening.
