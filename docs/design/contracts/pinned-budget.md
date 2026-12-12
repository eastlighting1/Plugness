# Budget configuration bound to an explicit snapshot

The decision configuration selects the Budget referenced by the chosen Blueprint
from validated normalized IR. `Pinned::budget()` exposes that immutable compiled
Budget, or none when the Blueprint has no Budget and Project budget caps do not
require one. It does not read an active/latest snapshot as a fallback.

`BudgetConfig` exposes its resource name, pricing version, per-model numeric
prices, four start limits, waiting timeout and exhaustion mode. USD amounts use
exact integer micro-USD conversion. Omitted cache prices inherit the input price.
The selected price table and version remain fixed when another snapshot is
published. This is snapshot configuration binding, not publication of a complete
Run Fingerprint or proof of actual host usage.

Project ceilings are `Project.spec.limits.budget.{session_usd,task_usd,domain_usd,
day_usd}`. A missing resource/scope bound or a bound above a Project ceiling is
rejected rather than silently clamped into a valid configuration. This implements
the restrictions of RS-PROJECT-31..34/50 and IR-47. A Blueprint's configured Class
model must exist in its bound pricing table; the runtime unknown-model fallback
remains separately marked estimated.

Pricing is P4 immutable. Budget limits are P2 approval-grade: reductions apply
through the prepared Live view; an unchecked increase cannot grant a value above
the start limit. Omitted Live values preserve the start value. Project ceilings
remain upper bounds. Reading a prepared Live revision for accounting is not by
itself a Budget headroom check, approved relaxation, turn authorization or claim.

`Pinned::start_budget_usage(store, &BudgetTurn, secrets)` derives Domain, task,
session and pricing from the pin and obtains the actual prepared Live revision itself. A
caller-provided revision or substitute price table cannot establish that binding.
`BudgetTurn` supplies only attempt ID, turn number, clock, observed model name and
input byte count. Disabled Budget, absent task identity, stop/pause controls,
unreadable/corrupt Live and mismatched stored attempt bindings refuse the start.
The successful call returns the usage store's pending handle; its existing
completion and recovery rules still apply. The wrapper does not compare costs
with effective Live limits or transition a task on exhaustion.
The low-level usage persistence API remains a trusted core primitive; it does
not replace this configuration adapter or an authenticated host driver.

This work supports Budget configuration and accounting integration. Dispatcher
claims, effective four-scope enforcement, host report authentication, complete
capture, task waiting/failure transitions, metrics and checkpoint orchestration
remain independent requirements. An accounting start is not a grant to execute
a host turn.

Real snapshot/SQLite tests cover explicit pin selection, price stability across
new snapshot publication, Project ceilings and missing bounds, configured model
coverage, actual Live revision capture, identity propagation and refusal without
usage/audit mutation for blocked wrapper calls.

`Pinned::observe_budget(store, clock)` now reads the actual prepared Live view,
rejects stop/pause or invalid evidence, derives effective limits and reads recorded
usage totals for the pinned Domain/task/session and the clock's UTC day. It then
runs the pure four-scope check. `BudgetObservation` exposes the observed revision,
effective limits, totals (including estimated flags), check result and whether
an unapproved Live expansion remains pending. Equal cost and cap is exhausted;
minimum headroom determines the binding scope, with session/task/domain/day tie
order. Parent-object and leaf decreases apply, while pending increases retain
start limits. A day-only exhausted balance may become positive at midnight UTC.

This method writes no usage, Trail, task state or reservation. Malformed or
incomplete recorded usage is an error, not zero spending. SQLite aggregation
validates all recorded rows in the pinned Domain, even for a scope
without a configured cap; an unrelated task's unknown cost therefore also refuses
this conservative observation. The Live read and SQLite
snapshot are observations, not a single atomic authorization transaction; both
may be stale immediately after return. A passing result is not a claim token,
reserved budget or proof that usage capture is complete. The accounting-start
wrapper does not automatically invoke or enforce this observation.

`Pinned::apply_budget_gate(store, owner, secrets)` binds exhaustion persistence
to the pinned task/session and Budget configuration. `BudgetGateOwner` supplies
the trusted driver's attempt, lease owner, epoch and clock. The wrapper reads
Live itself and derives effective limits, timeout, policy and audit revision;
it does not accept caller-selected prices, limits or a prior observation as
authorization. The store rechecks recorded costs and ownership inside its writer
transaction before persisting exhaustion and its audit record. Stop/pause or
invalid Live refuses before that transaction. Live and SQLite still do not share
an atomic transaction: a non-exhausted result never grants permission to execute
the next turn. The driver must enforce the other progress gates and handle
changes after this read. See `budget-gate.md` for persistence and host-lifecycle
boundaries.

`Pinned::begin_budget_turn(store, owner, turn, secrets)` uses one prepared Live
view to supply both the effective Budget gate and accounting start. Owner and
turn must agree on attempt and clock; Domain/task/session, limits, prices,
exhaustion policy, timeout and revision come from the pin/prepared view. The
storage operation checks running state, lease and current recorded costs and
starts accounting in the same writer transaction. Exhaustion commits the gate's
state transition without starting a usage row. This replaces a separate
observe-then-start sequence for the Budget portion of turn preparation.

The returned Started accounting handle still does not prove all progress gates
passed or that a host turn was dispatched. Live can change after preparation;
full driver admission and actual `turn/start` dispatch must enforce their own
ordering. The older `start_budget_usage` remains an accounting-only primitive,
not an alternative route to authorize execution. See `budget-turn.md`.
