# Turn configuration from normalized resources

`TurnConfiguration` binds the selected Blueprint to its Project Class and optional
Check. It is pure configuration projection, not a host option update, turn grant
or task transition. `Config::turn()` exposes the selection from the already
validated normalized document.

`compile(project_name, project, blueprint_name, blueprint, check)` requires exact
resource names and references. Blueprint class defaults to `standard` through
schema normalization. The selected Class supplies model, optional effort and
max_turns. The optional Check supplies no-progress limits; absence of a bound
Check yields no no-progress policy instead of inventing false/zero thresholds.
Missing Class/Check references are rejected. Project.limits.max_turns applies to
all configured Classes, including a Class not selected by this Blueprint;
exceeding the ceiling is rejected rather than silently repairing configuration.

The compiled object exposes class_name, model, effort, max_turns, check_name and
optional no_progress. `effective(prepared_values)` consumes already validated
Live merge outcomes. Resource selection uses exact kind/name prefixes so another
Project, Check or Blueprint cannot alter the selected configuration or inject an
approval-pending flag.

Max turns and Check no-progress thresholds can only tighten against their start
values. Max turns is P2; no-progress thresholds are P1. A prepared pending
class/model/effort replacement keeps the original effective value and records
approval_pending; the flag alone never makes a raw changed value acceptable.
Actual identity replacements are refused here because authorized host option
application and change-class orchestration remain separate work. The function
cannot convert an arbitrary supplied map into proof of approval.

The parent no_progress object is immutable under Annex B's schema; all parent
Live writes are refused, including complete valid objects. Only its declared
tightening leaves are supported. Overlapping parent/leaf inputs and attempts to
change immutable selection/configuration are also refused. No automatic counter
reset occurs: existing tracker evidence can become
exhausted when its limit tightens. The caller must still read actual Live state,
validate its scope/history, apply the result at the appropriate boundary and
coordinate host lifecycle before starting a turn.

Tests use real schema-normalized Project/Blueprint/Check values and cover default
selection, optional Check, reference/cap failures, effective decreases, prevention
of expansion, pending identity preservation, unrelated resource exclusion and
immutable/overlapping input rejection. They do not claim physical host execution
or complete progress-gate admission.

The core pin exposes `Pinned::turn_configuration()` from its explicitly selected
compiled snapshot. `Pinned::read_turn_configuration()` captures actual Live once
and returns a private view of its revision, controls and `EffectiveTurn`.
The returned pending indication includes both resource approval_pending and
`controls.class_pending`. Stop/pause are preserved for the ordered progress gates
rather than discarded by this configuration reader.

A forged `control.class` object with `approved:true` remains pending and does not
change the selected model. Neither a view nor its pending flag is proof of approval,
permission to change class, or authorization to dispatch a host turn. Live
capture is not an atomic transaction with later SQLite usage/lease observations;
the eventual owner must enforce ordering and freshness at its dispatch boundary.
