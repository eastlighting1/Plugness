# Claude model changes at the managed turn boundary

The admitted Claude driver uses the shared pinned configuration, turn planning, input checks, usage accounting, and progress limits. A model change requires a matching successful `set_model` control response. The driver then commits `config_applied` and the checked turn before sending user input. A stale, malformed, failed, or missing acknowledgement does not authorize input. A failed audit commit also prevents input. A Live revision change during preparation or acknowledgement invalidates the pending turn.

The initial model must agree with the observed initialization model. This implementation does not guess model alias equivalence. It does not claim an effort setter or infer a Claude permission mode from a Plugness fence. Unobserved initial effort and unsupported effort or permission changes are refused.

The local native Claude fixture reads the database when receiving input, so the success test checks the actual audit-before-input order. Negative fixtures cover rejected/stale/missing responses and a real SQLite audit insertion failure. These are protocol and runtime integration tests, not vendor-host certification. The real vendor's pre-user inventory/admission behavior and full streaming/resume lifecycle require their own evidence.

Codex has a different protocol boundary: `turn/start` carries options and input together, then returns its acknowledgement. Its audit ordering must be checked against that protocol; the Claude setter sequence must not be imposed on Codex tests.
