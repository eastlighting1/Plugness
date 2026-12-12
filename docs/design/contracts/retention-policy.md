# Project retention policy

`plugness_ir::retention_policy::Policy::from_spec` accepts a Project **spec**
object, not an entire resource or snapshot. It decodes only `retention`; the
ordinary resource schema remains responsible for other fields. Missing retention
or missing members use the generated parameter defaults: Trail 365d, Ledger
365d, sessions 30d, payload redacted. Explicit null, incorrect types, unknown
retention members, invalid Duration values and unknown modes fail with static
errors. Duration uses the existing exact millisecond parser (1ms through 3650d).

Sources: Annex B RS-PROJECT-43 through 46 and RS-PROJECT-52; Annex E RT-DAT-15,
RT-TRL-08 and RT-TRL-10. Trail shorter than the Project Ledger retention is
rejected. Additional Ledger resource retention constraints still require the
full resource graph validator; this decoder cannot infer them from Project alone.

`Policy::cutoffs(clock_ms)` returns Trail, Ledger and session thresholds using
checked subtraction. Input and outputs must fit the exact JSON integer range
used by Trail. Negative epoch-relative thresholds are valid. Callers select
records with `time < cutoff`: a record exactly at the threshold has reached,
but has not exceeded, the period. No wall clock is read and no duration rounds
to whole days. Invalid clocks or out-of-range thresholds never clamp or wrap.

PayloadMode describes the requested policy; decoding Redacted does not implement
summary/PII processing. This module performs no storage mutation, scheduling,
Ledger or session deletion. Trail callers must preserve atomic body redaction
plus audit append and retain chain digests. Core integration must supply the
correct normalized Project spec and Domain; this module does not establish
resource selection or authorization.
