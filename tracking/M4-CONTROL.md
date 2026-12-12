# M4 control, Live, approval and turn runtime

Date: 2026-12-02. Implementation and evidence are under `Implement/`.

## WBS scope

| WBS | Implemented integration |
| --- | --- |
| 3.6.5.3 Agent Control | Authenticated operator `control.send`; stop, pause, resume/clear-steer, bounded steering and approved class changes; durable intent before publication and accepted audit after success. Stop is monotonic and repeated operations do not create false applied revisions. |
| 3.6.5.4 Human Attach | Existing opaque operator capability and approval lifecycle integrated with exact Live-change subjects, expiry/one-use consumption, audit verification and approval listing. Console/IPC presentation is covered by the services workstream. |
| 3.6.5.5 Budget Guard | Consumed approval proofs can expand a Live limit only within Project caps; task assignment caps intersect session/task/day limits. Fresh gates precede dispatch; usage starts durably and unavailable usage is conservatively estimated rather than zeroed. |
| 3.6.6.3 Live Config | `live.get/set/history`, schema/start-bound validation, global revision plus per-scope CAS, approved effective reads, immutable-key rejection, verified history reconstruction and idempotent missing-audit recovery. |
| 3.7.2 Turn loop and steering | Production Codex transport now uses admitted immutable configuration and actual observed inventory. P2 checks controls, maximum turns, budget, no progress and Input Shield before `turn/start`; configured model/effort is sent to the host and changes are audited after a correlated ACK. Compaction reinjection uses checked `turn/steer` with the exact current turn ID. |
| 3.7.4 Recovery and idempotency | Files recovery/backfill, durable optional-Budget-independent turn reservations, actual host-thread binding persisted for resume, bounded terminal-history reconciliation, commit-before-response approval handling and confirmed owned-process shutdown. |

Main-agent amendments are read from persisted ordered messages, rendered with `source="main-agent"`, checked with the model input and acknowledged only after host acceptance. Delegated tool authority is rechecked at permission time. Configured shared roots are passed into admitted scope checks.

The default Notifier has durable notification-ID/payload idempotence, masking, stdout/private-file/injected transport delivery, failure isolation and a bounded delivery deadline. A timed-out or uncertain delivery is not retried. Notification delivery never resolves an approval. Actual private-file reopen and deadline tests exercise the platform rather than only an in-memory sink.

## Verification

- `cargo test -p plugness-core --features test-fixtures --lib codex_ --offline --locked`: **23 passed**. Includes native child transport, one-use human approval/recheck, lifecycle correlation, stale/blocked input rejection, audit failures and idle resume with completed historical turns. Evidence: `m4-control-owner-tests.log`.
- `backend_notifier::tests`: **3 passed**, including actual private-file delivery/reopen and a genuinely slow transport returning at its deadline.
- `live_runtime::tests`: five integration scenarios cover operator authorization, CAS/revisions, controls, exact class/budget approval consumption, Project caps, missing Trail backfill and corrupt-file reconstruction. Final regression also covers approved `live.get` effective values.
- `session_e2e` native M4 tests cover pause/steer/resume/stop and actual production `CodexDriver` inventory admission, checked first turn, compaction steer ACK, final JSON output and owned-process reap. The factory/coordinator delivery test is recorded by the multi-agent workstream.
- `m4_pinned_extension_process_final_decision_and_busy_timeout_restoration`: **8 scenarios passed** using a real pinned session record and executable or Rust callback. Allow, base denial, malformed/nonzero process, changed code hash, callback allow, callback non-relaxation and malformed callback all reach one final recorded decision; SQLite busy timeout is restored. Replay assertions are maintained by the root integration workstream.

Windows integration exposed separate canonical-prefix, inherited private-directory ACL and long-path issues. Platform fixes were made by the services/root workstreams and the actual native session and Notifier file tests then passed.

## Judgment boundaries

Synthetic native peers prove transport and storage effects, not commercial host-version capabilities. Real Codex/Claude loaded-tool and sandbox measurements remain the corresponding host-profile prerequisites; static manifest declarations do not satisfy them. Resume accepts only the stored actual server thread ID and an idle, terminal history. An active or contradictory resumed thread remains fail-closed pending authoritative reconciliation, rather than being treated as an empty new thread.

This report records implemented paths and executed tests. It does not mark every named ET/VT case or later deployment/real-host gate as passed solely because these tests passed. The consolidated M4 report owns those broader judgments.

## Final focused regression (2026-12-02)

- `m4-control-owner-final.log`: **24 passed**, including the added native `control_stop_requests_interrupt_refuses_new_approval_and_honors_grace`. The actual peer validates one interrupt and an immediate denied approval, then hangs; forced cleanup occurs only after the configured 150 ms test grace and reaps it. Production uses immutable Project `control.stop_grace` (default 10 s), while normal completion cleanup stays immediate.
- `m4-control-live-tests.log`: **23 passed**.
- `m4-control-budget-tests.log`: **15 passed**, including assigned task/session/day caps intersected before the headroom decision.
- `m4-control-final-native.log`: **3 passed**, including the production Coordinator/ManagedHosts factory test.
- Full TC-EXE inventory (109 cases, 20 scenarios) is mapped without blanket pass claims in `M4-EXE-COVERAGE.md`.

## Daemon-first CLI and cancellation audit

The CLI now attempts the selected private daemon endpoint using the protected Home operator token, a correlated protocol-1 hello, bounded JSONL framing and request deadlines. Root and Domain are included for daemon-side exact validation. Local execution is permitted only when the endpoint is unavailable before sending any bytes; authentication, write, timeout, EOF and response-correlation failures never replay a mutation locally. Windows validates the server pipe ACL and uses identification-only security context; Linux opens a private local socket nonblocking with a bounded connect deadline.

`m4-ipc-client-tests.log`: 2 actual native pipe tests passed under scoped unrestricted current-user pipe access (the default Windows sandbox blocks such connects; these tests are explicitly ignored in ordinary sandbox runs). They verify authenticated daemon routing, Domain mismatch rejection, absent-endpoint fallback eligibility, and one committed operation whose lost response remains an error rather than local retry.

Ledger Cancel and WaitExpired now settle task approvals through the verified approval lifecycle within the same transaction, including approval_decision Trail records. `m4-approval-cancel-tests.log`: 6 passed, including audit-write failure rolling back both cancellation and approval settlement, followed by one verifiable terminal record on retry.
