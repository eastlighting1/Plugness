# Budget arithmetic and recorded usage

WBS 3.6.5.5, DR-BUD-01/05/07/10 and RT-CMP-13/15 are implemented as
arithmetic and recorded-usage primitives, not a completed Budget runtime.

`plugness_ir::budget` uses integer micro-USD prices per million tokens and
u128 products. It rounds each of input/output/cache-read/cache-write upward
independently before adding. Overflow or a final cost above the canonical safe
integer maximum returns an error; callers must close the Budget gate on errors.
USD decimal conversion uses the existing exact `UsdAmount` conversion.

Absent usage estimates input as ceil(UTF-8 byte count / 2), output as at least
16,384 tokens (or a larger configured maximum), and cache counts as zero.
Missing models use the componentwise highest prices and highest output maximum
from the provided table. The usage and selected-price `estimated` flags must be
combined by the future writer. Pricing tables are bounded to 1–256 entries;
optional output maxima must be 1–10,000,000. Token arithmetic accepts u64 inputs;
individual token counts still require database-range validation before storage.

Four-scope checks use signed headroom (limit minus used), with ties resolved in
session, task, Domain, day order. Equality exhausts a limit; absent limits skip
that scope. This pure calculation neither authenticates limits nor reserves
headroom against concurrent starts.

`Store::usage_totals` streams usage rows for one explicit Domain inside one
read transaction. It computes session, task across attempts, all-time Domain,
and Domain-local UTC day totals. The day is floor(clock milliseconds / 86400000),
and every row's stored day must equal the same calculation from `started`.
Rows must bind to an existing attempt with matching task and host session.
Missing costs, incomplete end times, invalid numeric storage classes, malformed
IDs, invalid estimated flags and inconsistent ownership/day data cause refusal.
An invalid row elsewhere in the same Domain is not silently skipped. Other
Domains are excluded. Checked Rust addition refuses totals above the canonical
safe integer maximum, and each scope preserves whether any contribution was
estimated. No SQLite floating-point coercion or nullable-cost-as-zero sum is used.

These totals describe recorded rows only. An empty table returns recorded zero,
not proof that the host spent nothing. A snapshot can become stale immediately
after the transaction ends. Turn writes, unknown-usage audits and recovery from
verified start evidence are provided separately by [usage persistence](usage-persistence.md).
Trusted host usage collection, price-table binding to the Fingerprint,
completeness checks, current Live limits and transactional claim/turn admission
remain to be connected. No task state, pause, lease, claim, approval or host is
changed here.
