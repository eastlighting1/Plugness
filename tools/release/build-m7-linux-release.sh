#!/bin/sh
set -eu
export CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 CARGO_TARGET_DIR=/target
rustc --version
cargo build --release --locked --offline --manifest-path /work/Cargo.toml -p plugness-core --bin plugness
cargo build --release --locked --offline --manifest-path /work/Cargo.toml -p iac-protocol --bin plugness-frontend-yaml
cargo build --release --locked --offline --manifest-path /work/Cargo.toml -p plugness-frontend-onto --bins
for binary in plugness plugness-frontend-yaml plugness-frontend-onto plugness-onto; do
 sha256sum "/target/release/$binary"
done
/target/release/plugness --version
