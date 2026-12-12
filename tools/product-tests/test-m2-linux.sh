#!/usr/bin/env bash
set -euo pipefail
export CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0
cd /work
rustc --version
cargo --version
cargo build --offline --locked --manifest-path crates/test-hosts/Cargo.toml -p plugness-test-hosts --target-dir target-linux
cp target-linux/debug/fake-codex target/debug/fake-codex
cp target-linux/debug/fake-claude target/debug/fake-claude
cargo test --offline --locked --no-fail-fast --manifest-path crates/test-hosts/Cargo.toml -p plugness-test-hosts --target-dir target-linux
export CARGO_TARGET_DIR=/work/target-linux
cargo build --offline --locked --manifest-path Cargo.toml -p plugness-types -p plugness-ir -p plugness-core -p plugness-platform -p plugness-conformance --all-features --bins --message-format=json > /work/tracking/evidence/m2/linux-build-artifacts.jsonl
export PLUGNESS_TEST_CODEX_EXE=/work/target-linux/debug/plugness-test-codex
test -x "$PLUGNESS_TEST_CODEX_EXE"
cargo test --offline --locked --no-fail-fast --manifest-path Cargo.toml -p plugness-types -p plugness-ir -p plugness-core -p plugness-platform -p plugness-conformance --all-features
