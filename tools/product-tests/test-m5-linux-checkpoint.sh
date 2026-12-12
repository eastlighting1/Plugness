#!/bin/sh
set -eu
export CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_TARGET_DIR=/target
export PLUGNESS_TEST_CODEX_EXE=/target/debug/plugness-test-codex
cargo test --locked --offline --manifest-path /work/Cargo.toml -p plugness-platform --test linux_files -- --test-threads=1
cargo test --locked --offline --manifest-path /work/Cargo.toml -p plugness-core --all-features --lib file_lock::tests:: -- --nocapture
cargo test --locked --offline --manifest-path /work/Cargo.toml -p plugness-core --all-features --test session_e2e copy_git_three_steps_include_empty_commit_and_exclude_internal_repository -- --exact