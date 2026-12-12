# Budget exhaustion persistence

`Store::apply_budget_gate(domain, &BudgetGate, secrets)` is a trusted core
persistence primitive. Its caller supplies already resolved effective limits and
exhaustion policy; this low-level method does not authenticate those inputs or
make a standalone passing result an execution grant. No IPC endpoint exposes it.

The request binds task, attempt, expected session, lease owner and epoch, plus
clock, observed Live revision, limits, exhaustion mode and waiting timeout.
In an IMMEDIATE transaction the method validates the running task, active matching
attempt and contract version, and exactly one matching open, unexpired lease.
Usage totals are read again in that transaction and evaluated by the shared
four-scope check. A previous read-only BudgetObservation cannot substitute for
this fresh transactional usage evidence.

Positive headroom returns a Running result with `changed=false`, no Trail event
and no task/lease mutation. It reserves no budget, does not claim a queued task,
and does not resume a waiting task. At a cap, including exact equality, the
binding scope is the minimum remaining headroom with session/task/domain/day tie
order.

Waiting exhaustion performs `running -> waiting` with reason `budget_exhausted`
and a checked `clock + waiting_timeout_ms` deadline, retaining the existing lease
for the driver's heartbeat (RT-LDG-08/32). Failed exhaustion follows the explicit
`Budget.on_exhausted:failed` option of RS-BUDGET-14/DR-BUD-06, despite the omitted
budget reason in Annex E's T13 enumeration: the task becomes failed, task lease
fields are cleared and the matching lease row is released as `budget_exhausted`.
The failed branch leaves attempt ended/outcome unset. It is an intermediate
persistence step, not complete T13 cleanup: DR-INS-04 still requires the trusted
driver to stop/observe the host and then classify and finish its attempt.

Each mutation and its masked `state_transition` audit commit together. An audit
failure rolls back task and lease changes. A repeated call after either
transition is a conflict with no second event and no deadline extension. Stale
epoch/session/contract, missing or ambiguous lease, expired/non-owner lease and
invalid usage evidence are refusals, not successful no-ops.
These primitive errors are not yet the Ledger's public `transition_rejected`
response. Mapping ownership failures to `lease_lost` and emitting the selected
rejected-transition evidence required by RT-LDG-29 remain driver/Ledger
integration work; the current primitive rolls back such refusals without audit.

`GateResult` exposes changed status, Running/Waiting/Failed state, the pure check,
optional waiting deadline and optional Trail sequence. Returning these values
does not pause or kill an OS process, write Live controls, send a host message,
restore a checkpoint or prove full usage capture. In particular the driver must
not send a new turn after exhaustion or persistence failure. Authenticated
policy/configuration admission, concurrent turn accounting and queued claim
transactions remain unfinished. DR-BUD-12 permits an already running turn to
overrun; it does not require advance cost reservations or interruption of that
turn. Currently incomplete usage anywhere in the Domain refuses this operation,
including another task's active turn; this conservative concurrency limitation
remains unresolved.
