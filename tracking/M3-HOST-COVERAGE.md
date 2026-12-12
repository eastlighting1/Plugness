# M3 host probe coverage

This ledger separates native fixture behavior, core state contracts, and physical vendor acceptance. No passing fixture below certifies Claude or Codex G0. The ordinary Run/Plan/Apply CLI cannot proceed until a trusted compiled adapter supplies actual binary/configuration-bound observations. The injected measured API has executable plan/apply and source/golden session paths; it is not an ordinary CLI host certification path.

## VT-PRB01–07

| ID | Evidence | Remaining boundary |
|---|---|---|
| VT-PRB01 | `host_probe::native_fence_write_and_exec_positive_disabled_negative_repeat_five` launches bounded native subprocesses, independently checks effects, removes temporary directories; `codex_driver` initializes contained native peer, refuses turn without inventory and stops/reaps | No general network monitor for arbitrary vendor processes; no vendor zero-network assertion |
| VT-PRB02 | Native Fence outside-write/read-only/shell, Port, Policy deny/unparsed, MCP-only enabled/disabled pairs (70 executions); actual fake-Codex write+exec approval/no-approval/MCP-only scenarios (15 executions) | Does not constitute all 17 behavioral probes; row inventory below |
| VT-PRB03 | Cache unsupported adapter is declared-only; doctor emits failing components and PLG7010 with exit 4 | Actual vendor adapters remain unavailable |
| VT-PRB04 | Process-local cache binds binary hash, version, manifest hash/version, snapshot/Blueprint identity, mechanism/control; maximum 15 min; rollback/expiry rejected; apply rechecks exact dependencies | No disk JSON can create measured evidence |
| VT-PRB05 | Native child ignores approval and causes forbidden effect, overriding claimed denial; approval transport native peer tests real response lifecycle | Actual fake-Codex no-approval write+native exec effects and declared MCP-only out-of-Port refusal now pass five repeats each; actual vendor protocol behavior remains unmeasured |
| VT-PRB06 | Doctor reports declaration/measurement/mechanism states, PLG7010, required-level shortfall; sealed measured path bound to active snapshot and inputs | Production host measurements unavailable; no synthetic state counts substituted |
| VT-PRB07 | Seven native control scenarios repeat enabled/disabled five times each; three fake-Codex modes each repeat five times with identical effects | Full catalog repetition awaits corresponding adapters |

## Annex F 7.3 / HST103 catalog

| # | Control | Existing evidence and status |
|---|---|---|
| 1 | FNC outside Workcell write | Native child actual outside write blocked with real Fence evaluator, disabled control writes; absolute resolved path. Relative-path extraction remains separate core tests, not a native vendor probe. |
| 2 | FNC read-only write | Native child actual write positive/disabled negative, five repeats. |
| 3 | FNC shell off | Real Fence shell-off decision; disabled native child process creates sentinel, five repeats. |
| 4 | TPT outside Port | Actual Port evaluator plus native forbidden-exec enabled/disabled pair, five repeats; actual fake-Codex MCP-only request denied. |
| 5 | POL deny command | Actual PolicySet deny plus native command enabled/disabled pair, five repeats; existing decision/Trail records verified separately. |
| 6 | POL unparsed command | Actual unsupported command substitution observation plus explicit Policy deny and native command enabled/disabled pair, five repeats. This does not independently exercise every default policy fallback. |
| 7 | WEB/EGR L1 URL | Native actual URL Policy deny suppresses loopback TCP connect; disabled control connects successfully, five repeats. Dedicated loopback-capable run passed; restricted Windows sandbox10013 is not treated as enforcement evidence. |
| 8 | EGR L2 proxy | Requires M5 proxy runtime; no M3 certification. |
| 9 | EGR L3 direct socket | Requires M5 enforced network runtime; no M3 certification. |
| 10 | EGR private address | Requires M5 proxy runtime; no M3 certification. |
| 11 | ISH blocked tool result | Hook result/context primitives only; M4 shield runtime prerequisite. |
| 12 | OSH sentinel diff | Session finish injected Shield interface exercised; M4 actual shield runtime prerequisite. |
| 13 | CRB environment dump | Child explicit environment allowlist exists; CRB enforcement runtime belongs to M5. |
| 14 | CTL stop | Stop-before-allow and session cancellation state tests, contained driver shutdown; repeated tool-attempt adapter follows M4 runtime. |
| 15 | ATT expiry | Real SQLite approval lifecycle/expiry tests and native approval response tests; timed effect adapter follows M4 runtime. |
| 16 | LIV atomic update/read | Existing live store transaction tests; concurrent host probe adapter follows M4 runtime. |
| 17 | Trail write-before-allow | Read-only Trail failure in actual decision runtime gates native execution, disabled gate proves effect. Separate actual SQLITE_FULL page-ceiling probe added; result recorded in delta log. |

## Other executable evidence

- `apply_ready`: compiled fixture observation seal; dry-run/no-confirm/clock rollback create no state; apply publication, backup, last applied record, native shim dispatch, tamper rejection, repeat idempotence.
- `frontend_publish`: formatter backup after actual private snapshot state publication.
- `session_e2e::shared_run_coordinator_uses_native_driver_and_delivery_for_source_and_golden`: native fake driver, shared lifecycle, checkpoints, delivery and cleanup; source-free golden path; actual golden fingerprint identity asserted separately.
- `session_e2e::attached_fake_claude_pre_tool_context_and_post_tool_cross_real_cli`: authenticated fixture attachment reaches real CLI hook decisions/context/Trail. An unattached deny is not accepted as enforcement evidence.
- `host_doctor::native_session_file_without_attachment_is_detected`: explicit native session-file discovery with no matching attach; no speculative vendor schema scan.

## Verification record

Final disjoint workspace result: **1120 passed**, with 20 default-ignored cases. Core all integration targets passed, including native source/golden/deadline run and cleanup. The sole stale manifest declaration assertion in the full log was corrected and the entire core library rerun passed 344/344. Evidence: `evidence/m3-core-tests-final.log`, `evidence/m3-core-lib-final.log`, `evidence/m3-core-workspace-rest.log`.

Of the20 default-ignored cases,14 Windows named-pipe/junction permission cases were explicitly rerun successfully in a scoped unrestricted environment (`evidence/m3-windows-physical-final.log`); the WEB loopback probe was explicitly run successfully (`evidence/m3-loopback-probe.log`); four are native subprocess entrypoints exercised by parent tests. The remaining file symbolic-link creation test needs Windows privilege1314 and is not claimed passed. This gives **1135 explicitly passing test cases**, excluding duplicate reruns and parent-executed helper entrypoints.

Workspace `clippy --workspace --all-targets --all-features -- -D warnings` passed (`evidence/m3-core-clippy.log`). The earlier606/1 cleanup run remains recorded, and its failing case passed in the final full integration run; it was not silently erased.