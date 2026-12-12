#!/usr/bin/env bash
set -euo pipefail
cd /work
export CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0
export CARGO_TARGET_DIR=/work/target-linux
cargo test --offline --locked --manifest-path Cargo.toml -p plugness-core --all-features --lib --test session_e2e --test session_preflight --test apply_ready --no-run --message-format=json > tracking/evidence/m3-linux-runtime-artifacts.jsonl
