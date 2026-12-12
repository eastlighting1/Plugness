#!/bin/sh
# Source and dependency cache are mounted read-only; fixtures use native /tmp.
set -eu
export CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0
export CARGO_TARGET_DIR=/target
rustc --version
cargo check --locked --offline --manifest-path /work/Cargo.toml -p plugness-types -p plugness-ir -p plugness-core -p plugness-platform -p plugness-conformance --all-targets --all-features
cargo build --locked --offline --manifest-path /work/Cargo.toml -p plugness-core --features test-fixtures --bins
export PLUGNESS_TEST_CODEX_EXE=/target/debug/plugness-test-codex
cargo test --locked --offline --manifest-path /work/Cargo.toml -p plugness-platform -- --test-threads=1
cargo test --locked --offline --manifest-path /work/Cargo.toml -p plugness-core --all-features --lib -- --test-threads=2
cargo test --locked --offline --manifest-path /work/Cargo.toml -p plugness-core --all-features --test pinned_decision --test extension_runtime -- --test-threads=2
cargo test --locked --offline --manifest-path /work/Cargo.toml -p plugness-core --all-features --test session_e2e m5_ -- --test-threads=1
