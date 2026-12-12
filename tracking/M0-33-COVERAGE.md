# M0 / WBS 3.3 frontend client coverage checkpoint

Date: 2026-11-30. Scope: the existing core frontend client and a real spawned **fake** frontend process. This document does not mark WBS 3.3 complete. WBS.md:385 additionally requires both real frontends to pass every method; neither frontend's full protocol implementation is established by this fixture.

Only these files changed in this checkpoint:

- `plugness/crates/plugness-core/tests/frontend_process.rs`
- `plugness/crates/plugness-core/tests/support/frontend.rs`
- this coverage record

No production source change was necessary for the added regressions. WBS 4.1 expansion remains stopped.

## Executed verification

`cargo test --manifest-path Implement/plugness/Cargo.toml -p plugness-core --features test-fixtures --test frontend_process`

Result: **17/17 passed**, including 8 newly added test functions (prior suite: 9). Each test may exercise multiple independent child processes/modes. No child error is treated as permission to reuse a failed session.

`cargo clippy --manifest-path Implement/plugness/Cargo.toml -p plugness-core --features test-fixtures --test frontend_process --bin plugness-test-frontend -- -D warnings`

Result: passed. OneDrive incremental-cache hard-link fallback warnings are infrastructure messages, not Rust lint failures. This is a targeted run, not the unified checker or all-platform certification.

## Requirement / evidence mapping

| Normative area | Current production boundary | Actual fake-process evidence |
|---|---|---|
| IF-FEP-01/02/04 JSON-RPC, stdout discipline, same ID | frontend_wire / frontend_session / frontend_process | Added malformed_real_responses_close_without_reuse: banner, wrong ID, duplicate JSON member, batch, missing jsonrpc, notification, invalid UTF-8, partial EOF and immediate EOF all fail and subsequent call is Closed. Existing wire units additionally cover fragmented frames. |
| IF-FEP-03 environment and cwd | frontend_launch | Existing real_child_handshake_environment_stderr_and_clean_eof verifies actual child cwd and every exposed environment name against the allow-list; stderr capped at 4096 bytes. |
| IF-FEP-05 shutdown | frontend_process | Existing clean EOF and hang-exit timeout; added nonzero_exit_is_not_clean_shutdown validates exit 7 is not successful shutdown and session stays closed. |
| IF-FEP-06 binary hash and lock | frontend_lock / frontend_launch / frontend_discovery | Existing disk-lock/search-order tests include shadowing mismatch, missing lock, malformed duplicate lock fields, oversized lock and unsupported platform. Added wrong_locked_hash_prevents_any_child_request checks spawn rejection and absent child method log. |
| IF-FEP-07 call deadlines / output bound | frontend_process / frontend_wire | Existing compile timeout, line overflow and shutdown timeout. Added light_deadline_and_independent_response_limit_close_child tests detect's light deadline and max_output below max_line independently. Tests use short caller-configured limits, not wall-clock waits of normative default duration. |
| IF-FEP-09 first handshake | frontend_session | Added local_request_gates_do_not_send_or_poison_a_healthy_child: pre-handshake compile, repeated handshake and unsupported call are rejected locally; real log contains only handshake and subsequent valid detect. |
| IF-FEP-10 identity/version | frontend_handshake / frontend_session | Added handshake_identity_versions_and_capabilities_are_bound_to_lock: wrong producer name, locked version, protocol, IR version, and unknown capability close the session. |
| IF-FEP-11 optional capability gating | frontend_handshake | Added every_optional_method_refuses_unadvertised_and_malformed_results: all ten optional methods refuse without transmission; all ten malformed result variants close the actual process session. |
| IF-FEP-14/15/16 errors / schema / diagnostics | frontend_result / config_inspection | Existing unknown spec rejection and producing binary hash replacement. Added remote_errors_and_compile_diagnostics_never_become_ir: typed RPC error remains error, valid error diagnostics produce no IR and producer annotation, forbidden PLG-6001 is protocol failure. Remote application error alone does not poison a healthy transport. |
| IF-FEP-17..28/34 method catalog | typed process wrappers + frontend_files/frontend_inspect | Handshake, detect and compile plus schema, explain, packs.list, packs.show, query, init, fmt, migrate, packs.eject and export all have successful actual fake-child exchanges. File-result and inspection-result tests assert typed parsing. Added negative coverage for every optional method. |
| IF-FEP-29 returned content vs writes | frontend_files / CLI write boundary elsewhere | Existing optional_file_results test confirms returned file content does not itself create config.yaml. This does not prove an untrusted binary lacks filesystem write capability. |
| IF-FEP-30 reproducibility | frontend_reproduce | Existing separate-process runs accept deterministic IR and reject PID-dependent resource changes with PLG-8101. |
| IF-FEP-32 discovery | frontend_discovery | Existing explicit selection, no candidate entry and candidate process failures. Full dual-real-frontend ambiguity acceptance remains dependent on real frontend delivery. |
| IF-FEP-33 direct IR | config_inspection/config_load | Existing direct IR follows the same validation pipeline; direct hash derived from actual source bytes; no frontend selected. |
| IF-FEP-35 query capability/read-only result | frontend_inspect / frontend_handshake | Fake query succeeds only when advertised; missing capability rejects before transmission; malformed query result closes. Real ontology query semantics are not established. |
| Source stale/missing evidence (FR-FEP / WBS 3.3) | config_inspection/source verification | Existing fake mutates/deletes reported input after compile; inspection returns SourceRejected and no activation state is written. |

## Remaining evidence and implementation dependencies

1. **Both real frontends / all protocol methods:** WBS 3.3's stated acceptance cannot be completed using only the fake child. The deferred YAML parser checkpoint is not a frontend executable/server; ontology frontend delivery likewise remains separate.
2. **Network restriction (IF-FEP-08):** allow-listed environment is verified; no physical network-blocked sandbox test was added. This suite does not prove arbitrary frontend binaries cannot open network sockets or write files. Real frontend source review and sandbox/end-to-end evidence remain necessary.
3. **Runtime no-frontend guarantee (IF-FEP-31):** this suite does not perform the specified process-monitor experiment over 1000 hook calls. No claim that a compile transport test proves runtime-path exclusion.
4. **Process tree cleanup / inherited pipe lifetime:** tests confirm direct-child deadline behavior. They do not certify descendant termination or inherited pipe cleanup. Existing production cleanup code records failure separately; this checkpoint does not strengthen those guarantees.
5. **Platform matrix:** this run occurred on the current Windows host. Linux/macOS release verification and exact default-limit boundary sweeps are not claimed.
6. **CLI exit mapping / full write workflows:** core typed errors and no-write result parsing are tested here; all CLI exit-code and confirmation/backup behaviors are outside this test file's proof. Other repository tests may cover subsets, but their results were not re-run or inferred here.

The next M0 decision should therefore distinguish completed fake-client transport regressions from real-frontend and runtime-monitor evidence, rather than advancing WBS 4.1 or claiming all 47 WBS 3.3 requirements complete.
