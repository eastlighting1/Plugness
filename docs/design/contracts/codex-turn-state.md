# Typed Codex Thread/Turn/Item state

`codex_turn_state::Tracker` keeps thread identity, the current turn, and item
observations separately. Events are typed; host JSON parsing, connection
authentication, command sending, approval, Shield, Ledger and Trail I/O are
external. No capability or authorization is granted by a state getter.

`request_start` reserves a start only when idle or terminal. StartAccepted means
accepted, not completed. TurnStarted may arrive before its start response; the
later response never downgrades Running. Only TurnCompleted with Completed,
Interrupted or Failed ends a turn during normal event processing (IF-HOST-27).
The tracker does not ingest plan/diff item arrays or infer absence of effects.

`request_interrupt` marks Stopping; InterruptAcknowledged does not complete the
turn. Disconnect sets a separate reconciliation requirement and preserves the
stop status (IF-HOST-32/34). No new start or steer is ready until the owner reads
or resumes the thread and reconciles observed state with Ledger/Trail intents,
then explicitly calls reconcile. Reconcile takes caller-supplied authoritative
observations, not an authenticated receipt; it cannot drop/replace an active
turn and preserves Stopping when the same turn is observed nonterminal.
If a stopped turn instead reports Completed or Failed, its terminal status is
retained truthfully but stop_unconfirmed stays true and blocks start/steer. This
separates IF-HOST-27's turn terminal status from IF-HOST-32's stricter interrupted
confirmation for stopping presentation. Only an Interrupted terminal observation
clears that flag. Reconciliation cannot regress the same terminal turn to active.
For the same turn, previously completed Items survive omission from an observed
items array. Conflicting final values or provisional downgrades fail atomically.
Reconciliation to a different turn can replace the in-memory item view only
after the prior turn is terminal; archived results still require the external
Trail and must not be replayed merely because they are absent from this view.

ItemStarted/deltas are provisional. ItemCompleted stores its exact final Value
and discards prior provisional content and deltas, without ending the Turn.
Identical repeated final snapshots are idempotent; conflicting final or late
provisional updates fail. A final Item arriving after the terminal Turn is still
accepted for that same turn. Request/resolved is deliberately not an Item event.

can_steer means only Running and not awaiting reconciliation. The owner must
independently pass Input Shield and other gates before any next-turn or mid-turn
steering (IF-HOST-33). Start failure/transport ambiguity requires disconnect and
reconciliation; no method silently resets it for a blind retry.

Local bounds: IDs 4096 UTF-8 bytes, 4096 remembered turn IDs, 256 items per turn,
256 retained delta entries per item (later deltas join the last entry), each JSON payload/delta at most 1 MiB, total retained item
data 8 MiB. JSON payload traversal limits depth to 32 and nodes to 65,536 before
serialization. JSON numeric data is preserved; canonical configuration's
safe-integer subset is not imposed on host snapshots. Reconcile validates all
replacement data before changing state. Old-turn item history is discarded
only when reserving the next start and must be recorded separately by the owner.
