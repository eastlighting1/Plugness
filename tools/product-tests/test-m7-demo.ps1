param([Parameter(Mandatory=$true)][string]$Bundle)
$ErrorActionPreference='Stop'
$implement=Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$env:CARGO_INCREMENTAL='0'
$env:CARGO_BUILD_JOBS='1'
$env:CARGO_PROFILE_TEST_DEBUG='0'
$env:CARGO_PROFILE_DEV_DEBUG='0'
$env:PLUGNESS_M7_BUNDLE=(Resolve-Path -LiteralPath $Bundle).Path
$env:PLUGNESS_M7_DEMO_OUT=Join-Path $implement 'tracking/M7-demo-evidence'
cargo test --offline --locked --manifest-path (Join-Path $implement 'Cargo.toml') -p plugness-core --all-features --test session_e2e m7_document_review -- --ignored --nocapture
if ($LASTEXITCODE -ne 0) {exit $LASTEXITCODE}
$yaml=Get-Content -Raw -LiteralPath (Join-Path $env:PLUGNESS_M7_DEMO_OUT 'yaml.json') | ConvertFrom-Json
$onto=Get-Content -Raw -LiteralPath (Join-Path $env:PLUGNESS_M7_DEMO_OUT 'onto.json') | ConvertFrom-Json
if ($yaml.snapshot -ne $onto.snapshot) {throw 'Frontend snapshot mismatch'}
Write-Output "Both notations accepted and reconstructed at snapshot $($yaml.snapshot)"
