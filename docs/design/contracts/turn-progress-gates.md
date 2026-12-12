# Ordered turn progress checks

`plugness_ir::turn_gates::evaluate` computes the progress-gate portion of
RT-TRN-03 from controls, task turn count, start/Live maximums, four-scope Budget
balances and optional no-progress observations. It does not accept precomputed
`budget_ok` or `progress_ok` flags. The order is stop, pause, max turns, Budget,
no progress; evaluation ends at the first failed gate. Its returned list contains
only the evaluated prefix, with that gate's reason and intended transition.

Stop requests cancelling/stopped, pause requests waiting/paused, and max turns
or no progress requests failed with the corresponding reason. Budget exhaustion
uses the explicit waiting/failed configuration (RS-BUDGET-14), consistent with
the storage gate. A missing optional Budget or Check contributes a passed gate;
it does not supply evidence of recorded usage or observed progress.

Max turns uses min(start, Live), each in the schema's range 1..10000. Reaching the
limit fails, including a Live decrease below the number already started. The
Budget stage calculates its result from balances with the shared integer checker;
invalid cost evidence returns an error, never permission. Later stages are not
evaluated after an earlier failure, so invalid later evidence cannot replace a
stop/pause outcome. The no-progress stage reads the tracker and typed thresholds
described in `no-progress.md`.

This is a pure calculation and does not mutate a task, count dispatched turns,
authenticate Live, persist counters, perform a host action or issue an execution
capability. It is not the complete `plan_turn`/`TurnPlan`: P2 change calculation,
directives/input assembly, config_applied evidence, Input Shield and driver
dispatch remain to be connected. Counter restoration and transactional storage
must bind these observations to the actual task before production admission.
