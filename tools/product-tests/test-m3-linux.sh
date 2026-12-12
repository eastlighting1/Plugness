#!/usr/bin/env bash
# Offline M3 frontend and pure/core-operation verification in the pinned image.
set -euo pipefail
cd /work
export CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0
rustc --version
cargo build --offline --locked --manifest-path crates/test-hosts/Cargo.toml -p plugness-test-hosts --target-dir target-linux
mkdir -p target/debug
cp target-linux/debug/fake-codex target/debug/fake-codex
cp target-linux/debug/fake-claude target/debug/fake-claude
export CARGO_TARGET_DIR=/work/target-linux
cargo build --offline --locked --manifest-path Cargo.toml -p iac-protocol --bin plugness-frontend-yaml
cargo test --offline --locked --manifest-path Cargo.toml -p onto-graph -p onto-infer -p onto-project -p onto-shacl -p onto-ground -p onto-query -p plugness-frontend-onto
export CARGO_TARGET_DIR=/work/target-linux
cargo test --offline --locked --manifest-path Cargo.toml -p plugness-core --all-features --lib golden_image
cargo test --offline --locked --manifest-path Cargo.toml -p plugness-core --all-features --lib config_convert
cargo test --offline --locked --manifest-path Cargo.toml -p plugness-core --all-features --lib frontend_bundle
cargo test --offline --locked --manifest-path Cargo.toml -p plugness-core --all-features --lib host_
