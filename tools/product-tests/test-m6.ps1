$ErrorActionPreference='Stop'
$implement=(Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
$env:CARGO_INCREMENTAL='0'
$env:CARGO_BUILD_JOBS='1'
$env:CARGO_PROFILE_DEV_DEBUG='0'
$env:CARGO_PROFILE_TEST_DEBUG='0'
# Retain the existing complete core campaign (fixture hosts, tests, lint, format).
& (Join-Path $PSScriptRoot 'test-m5.ps1')
if($LASTEXITCODE -ne 0){throw 'Core campaign failed'}
$prior=$env:CARGO_TARGET_DIR
try {
 $env:CARGO_TARGET_DIR=Join-Path $implement 'target'
 & cargo build --manifest-path (Join-Path $implement 'Cargo.toml') -p iac-protocol --bin plugness-frontend-yaml --locked --offline
 if($LASTEXITCODE -ne 0){throw 'YAML process prerequisite failed'}
 $manifest=Join-Path $implement 'Cargo.toml'
 & cargo test --manifest-path $manifest -p onto-graph -p onto-infer -p onto-project -p onto-shacl -p onto-ground -p onto-query -p plugness-frontend-onto --all-features --locked --offline -- --test-threads=2
 if($LASTEXITCODE -ne 0){throw 'Ontology regression failed'}
 & cargo clippy --manifest-path $manifest -p onto-graph -p onto-infer -p onto-project -p onto-shacl -p onto-ground -p onto-query -p plugness-frontend-onto --all-targets --all-features --locked --offline -- -D warnings
 if($LASTEXITCODE -ne 0){throw 'Ontology Clippy failed'}
 & cargo fmt --manifest-path $manifest -p onto-graph -p onto-infer -p onto-project -p onto-shacl -p onto-ground -p onto-query -p plugness-frontend-onto -- --check
 if($LASTEXITCODE -ne 0){throw 'Ontology formatting differs'}
}finally{$env:CARGO_TARGET_DIR=$prior}
& node (Join-Path $PSScriptRoot '../audit/licenses.mjs') (Join-Path $implement 'Cargo.toml')
if($LASTEXITCODE -ne 0){throw 'Ontology dependency declarations failed'}
