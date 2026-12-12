#!/bin/sh
set -eu
# Developer verification only; container source/dependencies are mounted read-only.
rustc --version
cargo --version
cargo test --manifest-path /work/Cargo.toml --offline --locked -p plugness-types -p plugness-ir
cargo test --manifest-path /work/Cargo.toml --offline --locked -p plugness-platform --lib
cargo test --manifest-path /work/Cargo.toml --offline --locked -p plugness-core --features test-fixtures --test frontend_process --test frontend_publish
cargo build --manifest-path /work/Cargo.toml --offline --locked -p plugness-ir --example m0-conformance
python3 /work/tools/conformance/m0-conformance.py /target/debug/examples/m0-conformance
