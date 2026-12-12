#!/bin/sh
set -eu
export CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_TARGET_DIR=/target
rustc --version
cargo check --locked --offline --manifest-path /work/Cargo.toml -p plugness-types -p plugness-ir -p plugness-core -p plugness-platform -p plugness-conformance --all-targets --all-features
cargo build --locked --offline --manifest-path /work/Cargo.toml -p plugness-core --all-features --bin plugness-test-codex --message-format=json > /target/m7-test-host-build.jsonl
PLUGNESS_TEST_CODEX_EXE=$(python3 -c 'import json; rows=[json.loads(line) for line in open("/target/m7-test-host-build.jsonl")]; paths=[r["executable"] for r in rows if r.get("reason")=="compiler-artifact" and r.get("target",{}).get("name")=="plugness-test-codex" and r.get("executable")]; assert len(paths)==1; print(paths[0])')
export PLUGNESS_TEST_CODEX_EXE
cargo test --locked --offline --manifest-path /work/Cargo.toml -p plugness-core --lib --all-features -- --test-threads=2
cargo test --locked --offline --manifest-path /work/Cargo.toml -p plugness-platform --lib --all-features -- --test-threads=2
