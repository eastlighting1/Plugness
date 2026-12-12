#!/usr/bin/env bash
# Current-source delta after the complete no-fail-fast workspace baseline.
set -uo pipefail
export CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0
cd /work
status=0
cargo build --offline --locked --manifest-path crates/test-hosts/Cargo.toml -p plugness-test-hosts --target-dir target-linux || exit $?
cp target-linux/debug/fake-codex target/debug/fake-codex
cp target-linux/debug/fake-claude target/debug/fake-claude
cargo test --offline --locked --no-fail-fast --manifest-path crates/test-hosts/Cargo.toml -p plugness-test-hosts --target-dir target-linux || status=1
export CARGO_TARGET_DIR=/work/target-linux
cargo build --offline --locked --manifest-path Cargo.toml -p plugness-types -p plugness-ir -p plugness-core -p plugness-platform -p plugness-conformance --all-features --bins || exit $?
export PLUGNESS_TEST_CODEX_EXE=/work/target-linux/debug/plugness-test-codex
cargo test --offline --locked --no-fail-fast --manifest-path Cargo.toml -p plugness-core --all-features --lib --test session_e2e --test pinned_decision --test session_store --test session_preflight --test workcell_diff --test workcell_copy --test output_check_process --test brief_runtime || status=1
cargo test --offline --locked --no-fail-fast --manifest-path Cargo.toml -p plugness-platform --all-features || status=1
printf 'CORE_DELTA_EXIT=%s\n' "$status"
exit "$status"
