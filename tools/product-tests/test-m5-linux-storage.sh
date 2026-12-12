#!/bin/sh
set -eu
export CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_TARGET_DIR=/target
export PLUGNESS_TEST_CODEX_EXE=/target/debug/plugness-test-codex
rustc --version
git --version
cargo check --locked --offline --manifest-path /work/Cargo.toml -p plugness-types -p plugness-ir -p plugness-core -p plugness-platform -p plugness-conformance --all-targets --all-features
cargo test --locked --offline --manifest-path /work/Cargo.toml -p plugness-platform -- --test-threads=1
cargo test --locked --offline --manifest-path /work/Cargo.toml -p plugness-core --all-features --lib -- --test-threads=2
# The cached image has Git 2.39.5; the success test requires >=2.45.1.
# Preserve that test and report its unmet prerequisite instead of changing its oracle.
cargo test --locked --offline --manifest-path /work/Cargo.toml -p plugness-core --all-features --test pinned_decision --test extension_runtime --test output_check_process --test session_resume --test watch_cli --test session_e2e -- --test-threads=2 --skip git_auto_plan_resolves_head_then_real_session_finish_commits_delivers_and_cleans
