#!/bin/sh
set -eu
export CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_TARGET_DIR=/target
export PLUGNESS_TEST_CODEX_EXE=/target/debug/plugness-test-codex
rustc --version
cargo build --locked --offline --manifest-path /work/Cargo.toml -p iac-protocol --bin plugness-frontend-yaml
cargo test --locked --offline --manifest-path /work/Cargo.toml -p onto-graph -p onto-infer -p onto-project -p onto-shacl -p onto-ground -p onto-query -p plugness-frontend-onto --all-features -- --test-threads=2
cargo check --locked --offline --manifest-path /work/Cargo.toml -p plugness-types -p plugness-ir -p plugness-core -p plugness-platform -p plugness-conformance --all-targets --all-features
cargo test --locked --offline --manifest-path /work/Cargo.toml -p plugness-ir --lib -- --test-threads=2
cargo test --locked --offline --manifest-path /work/Cargo.toml -p plugness-core --lib --all-features -- --test-threads=2

cargo test --locked --offline --manifest-path /work/Cargo.toml -p plugness-ir --test m7_philosophy
cargo test --locked --offline --manifest-path /work/Cargo.toml -p plugness-core --test m7_mcp_semantics
