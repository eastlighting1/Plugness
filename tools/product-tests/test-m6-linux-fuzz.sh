#!/bin/sh
set -eu
export CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_TARGET_DIR=/target
cargo build --locked --offline --manifest-path /work/fuzz/Cargo.toml --bin plugness-fuzz-checks
python3 /work/fuzz/tools/check-corpus.py
python3 /work/fuzz/tools/supervise.py /target/debug/plugness-fuzz-checks all --seconds 0 --timeout 30
python3 /work/fuzz/tools/shell-differential.py /target/debug/plugness-fuzz-checks --shell posix --count 100000
