# Observed M4 multiagent regression

Date: 2026-12-02. Windows workspace. These summaries transcribe completed tool process results, not a generated assertion of case coverage. Environment: CARGO_INCREMENTAL=0, CARGO_BUILD_JOBS=1, CARGO_PROFILE_DEV_DEBUG=0, CARGO_PROFILE_TEST_DEBUG=0.

| Command suffix after cargo test --manifest-path Implement/plugness/Cargo.toml -p plugness-core | Observed result |
| --- | --- |
| --lib multiagent::tests -- --test-threads=1 | 20 passed; 0 failed; 2.11s |
| --features test-support,test-fixtures --test session_e2e m4_ -- --nocapture | 3 passed; 0 failed; 0.38s |
| --test resume_migration --test session_store --test session_resume --test budget_gate --test budget_wait --test input_wait_store | 43 passed across six binaries; 0 failed |

The native run proves the actual fixture executable and production Driver/factory integration, not externally installed Claude/Codex measurements. Final workspace-wide run remains the parent agent’s responsibility.

Authenticated facade rejection regression: cargo test --manifest-path Implement/plugness/Cargo.toml -p plugness-core --lib authenticated_policy_denial_precedes_note_file_and_ledger_mutation -- --nocapture: 1 passed, 0 failed (0.08s). Uses persisted Registry, actual Gate hello, published Policy and Service.call(note.append). Confirms policy_denied before filesystem/notes/Ledger mutation and a session/task-bound decision Trail digest. This is TC-INT110 runtime facade evidence, not just a pure evaluator test.
