#!/usr/bin/env bash
# Offline M4 checks. Runtime fixtures use native /tmp, never Windows-bind state.
set -euo pipefail
cd /work
export CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0
rustc --version
cargo build --locked --offline --manifest-path crates/test-hosts/Cargo.toml -p plugness-test-hosts --target-dir target-linux
mkdir -p target/debug
cp target-linux/debug/fake-codex target/debug/fake-codex
cp target-linux/debug/fake-claude target/debug/fake-claude
export CARGO_TARGET_DIR=/work/target-linux
cargo build --locked --offline --manifest-path Cargo.toml -p plugness-core --features test-fixtures --bins
export PLUGNESS_TEST_CODEX_EXE=/work/target-linux/debug/plugness-test-codex
cargo check --locked --offline --manifest-path Cargo.toml -p plugness-types -p plugness-ir -p plugness-core -p plugness-platform -p plugness-conformance --all-targets --all-features
cargo test --locked --offline --manifest-path Cargo.toml -p plugness-platform -- --test-threads=1
cargo test --locked --offline --manifest-path Cargo.toml -p plugness-core --all-features --lib -- --test-threads=2
cargo test --locked --offline --manifest-path Cargo.toml -p plugness-core --all-features --test pinned_decision --test extension_runtime -- --test-threads=2
cargo test --locked --offline --manifest-path Cargo.toml -p plugness-core --all-features --test session_e2e m4_ -- --test-threads=1
