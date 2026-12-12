[CmdletBinding()]
param()
$ErrorActionPreference='Stop'
$implement=(Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
$env:CARGO_INCREMENTAL='0'
$env:CARGO_BUILD_JOBS='1'
$env:CARGO_PROFILE_DEV_DEBUG='0'
$env:CARGO_PROFILE_TEST_DEBUG='0'
$manifest=Join-Path $implement 'Cargo.toml'
& cargo build --manifest-path (Join-Path $implement 'crates/test-hosts/Cargo.toml') -p plugness-test-hosts --bins --locked --offline
if($LASTEXITCODE -ne 0){throw 'Host fixture build failed'}
& cargo build --manifest-path $manifest -p plugness-core --features test-fixtures --bins --locked --offline
if($LASTEXITCODE -ne 0){throw 'Protocol fixture build failed'}
$suffix=if($IsWindows){'.exe'}else{''}
$env:PLUGNESS_TEST_CODEX_EXE=Join-Path $implement "target/debug/plugness-test-codex$suffix"
& cargo test --manifest-path $manifest -p plugness-types -p plugness-ir -p plugness-core -p plugness-platform -p plugness-conformance --all-features --no-fail-fast --locked --offline -- --test-threads=2
if($LASTEXITCODE -ne 0){throw 'Workspace regression failed'}
& cargo clippy --manifest-path $manifest -p plugness-types -p plugness-ir -p plugness-core -p plugness-platform -p plugness-conformance --all-targets --all-features --locked --offline -- -D warnings
if($LASTEXITCODE -ne 0){throw 'Clippy failed'}
& cargo fmt --manifest-path $manifest -p plugness-types -p plugness-ir -p plugness-core -p plugness-platform -p plugness-conformance -- --check
if($LASTEXITCODE -ne 0){throw 'Formatting differs'}
