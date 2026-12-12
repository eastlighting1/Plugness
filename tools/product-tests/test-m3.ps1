[CmdletBinding()]
param([switch]$Online)
$ErrorActionPreference = 'Stop'
$implement = (Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
$env:CARGO_INCREMENTAL = '0'
$env:CARGO_BUILD_JOBS = '1'
$env:CARGO_PROFILE_DEV_DEBUG = '0'
$env:CARGO_PROFILE_TEST_DEBUG = '0'
$flags = @('--locked')
if (-not $Online) { $flags += '--offline' }
$manifest = Join-Path $implement 'Cargo.toml'
$packages = [ordered]@{
    'test-hosts' = @('-p','plugness-test-hosts')
    'plugness-iac' = @('-p','iac-syntax','-p','iac-loader','-p','iac-model','-p','iac-packs','-p','iac-merge','-p','iac-rules','-p','iac-tools','-p','iac-diagnostics','-p','iac-protocol')
    'plugness-onto' = @('-p','onto-graph','-p','onto-infer','-p','onto-project','-p','onto-shacl','-p','onto-ground','-p','onto-query','-p','plugness-frontend-onto')
    'plugness' = @('-p','plugness-types','-p','plugness-ir','-p','plugness-core','-p','plugness-platform','-p','plugness-conformance')
}
foreach ($workspace in $packages.Keys) {
    $selected = $packages[$workspace]
    $prior = $env:CARGO_TARGET_DIR
    try {
        $env:CARGO_TARGET_DIR = Join-Path $implement 'target'
        if ($workspace -eq 'test-hosts') {
            & cargo build --manifest-path $manifest @selected --bins @flags
            if ($LASTEXITCODE -ne 0) { throw 'Native host fixtures failed to build.' }
        }
        if ($workspace -eq 'plugness') {
            & cargo build --manifest-path $manifest -p plugness-core --features test-fixtures --bin plugness-test-codex @flags
            if ($LASTEXITCODE -ne 0) { throw 'Protocol fixture failed to build.' }
            $suffix = if ($IsWindows) { '.exe' } else { '' }
            $env:PLUGNESS_TEST_CODEX_EXE = Join-Path $implement "target/debug/plugness-test-codex$suffix"
        }
        & cargo test --manifest-path $manifest @selected --all-features @flags
        if ($LASTEXITCODE -ne 0) { throw "Tests failed: $workspace" }
        & cargo clippy --manifest-path $manifest @selected --all-targets --all-features @flags -- -D warnings
        if ($LASTEXITCODE -ne 0) { throw "Clippy failed: $workspace" }
        & cargo fmt --manifest-path $manifest @selected -- --check
        if ($LASTEXITCODE -ne 0) { throw "Formatting differs: $workspace" }
    } finally { $env:CARGO_TARGET_DIR = $prior }
}
& cargo run --manifest-path (Join-Path $implement 'Cargo.toml') -p iac-tools --example schema @flags -- --check
if ($LASTEXITCODE -ne 0) { throw 'Authoring schema drift.' }
Write-Output 'M3 local workspace checks passed. Real-host verdicts require separate measured evidence.'
