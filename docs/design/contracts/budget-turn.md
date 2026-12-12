# Atomic Budget check and usage start

`Store::begin_budget_turn(domain, &BudgetGate, &StartUsage, secrets)` combines
the Budget persistence gate and usage-start persistence under one IMMEDIATE
SQLite transaction. The task, attempt, expected session, clock and applied
revision in both requests must match; a mismatch is refused before mutation.
These are trusted core requests, not authenticated host messages or caller-issued
permission tokens.

The gate validates the running task, epoch, contract and authoritative lease,
then rereads Domain usage and evaluates effective limits in that transaction.
If exhausted, it commits the waiting/failed persistence result and its audit,
returning `BeginBudgetTurn::Exhausted(GateResult)` without inserting a new usage
row. The existing Budget gate rules still apply: waiting retains the lease and
sets its deadline; failed releases the bound lease but does not manufacture a
host exit or attempt outcome.

If headroom is positive, the same transaction validates the accounting start and
inserts its incomplete usage row and `usage_start` event. It returns
`BeginBudgetTurn::Started(Box<PendingUsage>)` only after commit. A start validation or
audit failure rolls back the entire operation. No separate successful gate check
is carried across an unlocked interval before the usage start. Concurrent calls
for the same task therefore cannot both start the same next turn; one committed
incomplete row prevents another start until it is completed.

Finish and recovery retain the rules of [usage persistence](usage-persistence.md).
This operation does not reserve a maximum possible cost. Usage is known after
the turn, so one turn may overshoot the cap; its reported cost is still recorded,
and the next begin observes exhaustion. There is no mid-turn interruption or
negative-cost correction to conceal that overshoot. Incomplete or malformed
recorded usage refuses the next start rather than treating it as zero.
The current aggregate refuses incomplete usage anywhere in the Domain, including
another task's running turn even when no shared cap exists. Supporting concurrent
turns without losing recorded-cost enforcement remains unfinished; the tested
same-task single-start property does not establish that broader concurrency.

The low-level caller still supplies effective limits and pricing. This atomic
DB boundary does not make the preceding Live/configuration read atomic with the
transaction, authenticate a model/usage report, or establish complete capture.
It does not run Policy, Fence, tool admission, operator authorization or every
other turn gate, and it does not send a host input. A Started result means that
this Budget/accounting transaction committed, not that full host turn admission
or queued-task claim succeeded.

Real SQLite tests cover equality at the cap, positive headroom followed by a
reported overshoot and next-turn block, scope/time/revision mismatches, stale
state/lease/epoch, usage-audit rollback and concurrent single-start behavior.
