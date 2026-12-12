# Recorded task turn count

`Store::task_turn_count(domain, task, clock)` reads recorded starts across all
attempts for that task in one SQLite read snapshot. `Pinned::recorded_turn_count`
derives Domain and task from the explicit pin. A missing task is an error, while
an existing task with no usage rows has zero recorded starts.

Rows must have integer turn numbers exactly 1..N across attempts, valid linked
attempt/task/session identities and nonfuture start times. Duplicates, gaps,
malformed IDs/types or mismatched attempts refuse the observation. Incomplete
usage counts as started: no zero-cost or completed-turn assumption is made.
The operation does not mutate usage, task or Trail, and supports read-only Store.

This count is evidence of stored start records, not proof each input reached the
host. A crash between usage commit and transport send remains ambiguous. A
separate read is not an atomic admission check; the eventual writer transaction
must use the transaction-local reader before claiming a next turn. These values
do not restore no-progress observations or authenticate dispatched input.

The captured `TurnConfigurationView::render_input` binds directive assembly to
the same Live revision and controls as the configuration projection. It does not
refresh Live independently, run Input Shield, or turn the count/configuration
observations into execution permission. Full TurnPlan P2 change calculation and
host application records remain unfinished.
