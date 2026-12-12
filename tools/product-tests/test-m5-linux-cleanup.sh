#!/bin/sh
set -eu
export CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_TARGET_DIR=/target
export PLUGNESS_TEST_CODEX_EXE=/target/debug/plugness-test-codex
cargo check --locked --offline --manifest-path /work/Cargo.toml -p plugness-types -p plugness-ir -p plugness-core -p plugness-platform -p plugness-conformance --all-targets --all-features
cargo test --locked --offline --manifest-path /work/Cargo.toml -p plugness-core --all-features --test output_check_process --test session_e2e -- --test-threads=2
