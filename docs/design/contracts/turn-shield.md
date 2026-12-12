# Assembled turn input checks

WBS 3.6.2.3 / 3.7: `turn_shield::CheckedInput::prepare` verifies the captured
catalog against Config, selects Blueprint Shields, assembles captured steering
before user input and evaluates that complete text as source `user`. Every
selected Shield inspects the same bytes. Aggregate severity is block, then flag,
then pass; no selected Shield is an explicit pass with an empty assessment list.
The digest and byte count identify the exact assembled bytes. Classifier results
are supplied data and do not attest backend execution or its timeout.

`Pinned::check_turn_input` captures Live once for steering, Shield projection and
the Project approvals timeout. It derives Domain/task/session and retention from
its explicit pin, then invokes the transactional input gate. Stop/pause refuse
this boundary. A block persists waiting(input) with the captured timeout and
retains the lease; the host attempt is not inferred to have ended.

The checked text is not a dispatch capability. This adapter does not apply host
options, verify config_applied order, run other progress gates, execute the
classifier, propagate flags into subsequent tool decisions or send host input.
Input wrappers are available from individual assessments; final host rendering
must preserve trusted directive structure and must not bypass the checked bytes.
Reads and eventual host delivery are not one atomic operation. Input-wait expiry
is implemented separately in input_wait_store; resumption remains Ledger work.

The pinned integration uses actual snapshot/Live files and SQLite: an otherwise
safe user request with blocked steering becomes waiting(input), with the Live
timeout and revision recorded and no raw body under default redacted retention.
