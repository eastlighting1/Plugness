# Turn plan composition

WBS 3.7: `plugness_ir::turn_plan::plan_turn` composes snapshot-bound turn
configuration, ordered progress gates, P2 changes and directive-prefixed input.
It verifies both observations belong to the same catalog and that the current
observation matches the supplied configuration. Revisions cannot regress or
describe conflicting P2 values at the same revision.

Stop, pause and max-turn gates precede Budget usage and no-progress evidence.
A failing gate returns the evaluated prefix and intended transition, with no
apply operations or rendered input. A configured later gate requires its
evidence only when earlier gates pass. Missing evidence is an error.

Changes compare materialized P2 values, including restoration after override
removal. Only the selected Project class, Blueprint, referenced Budget and
session controls enter the plan. Unrelated resources cannot demand an apply
strategy or change this session's turn limit. Every changed selected key needs
an explicit compatible strategy. A strategy is a caller declaration, not proof
that a host implements it. Approval-pending observations remain visible.

`Pinned::plan_turn` captures actual Live state and reads the pinned task's stored
turn count, plus recorded usage when required. It returns the plan and captured
observation. These reads are not an atomic admission transaction. The previous
observation must represent acknowledged and audited application; simply
returning a current observation does not make it applied.

This boundary does not send host input, persist transitions, grant execution,
run Input Shield, restore no-progress history, or persist host acknowledgements.
Only schema P2 fields are diffed; host-dependent promotion of P1 fields remains
unfinished. Production dispatch and actual-host acceptance remain required.

Tests cover directive composition, ordered missing-evidence handling, snapshot
mismatch, unrelated class isolation and actual SQLite task counts with Live
max-turn tightening ahead of unknown Budget usage.
