#!/bin/sh
set -eu
export CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_TARGET_DIR=/target
export PLUGNESS_TEST_CODEX_EXE=/target/debug/plugness-test-codex
cargo test --locked --offline --manifest-path /work/Cargo.toml -p plugness-platform --test linux_files sqlite_permissions_preserve_posix_locks_and_reject_links -- --exact
cargo test --locked --offline --manifest-path /work/Cargo.toml -p plugness-core --all-features --lib sqlite_store::tests -- --test-threads=1
cargo test --locked --offline --manifest-path /work/Cargo.toml -p plugness-core --all-features --test session_e2e attached_fake_claude_pre_tool_context_and_post_tool_cross_real_cli -- --exact --nocapture
