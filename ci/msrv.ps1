$ErrorActionPreference = 'Stop'
$implementRoot = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$env:RUSTUP_HOME = Join-Path $implementRoot '.toolchains/rustup'
$env:CARGO_INCREMENTAL = '0'
$env:CARGO_BUILD_JOBS = '1'
$env:CARGO_PROFILE_DEV_DEBUG = '0'
$env:CARGO_PROFILE_TEST_DEBUG = '0'
$env:CARGO_TARGET_DIR = Join-Path $implementRoot 'target-msrv'
$manifest = Join-Path $implementRoot 'Cargo.toml'
$build = & cargo +1.85.0 build --manifest-path $manifest --offline --locked -p plugness-core --features test-fixtures --bin plugness-test-codex --message-format=json
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
$fixture = $build | ForEach-Object { $_ | ConvertFrom-Json } | Where-Object { $_.reason -eq 'compiler-artifact' -and $_.target.name -eq 'plugness-test-codex' -and $_.executable } | Select-Object -First 1
if (-not $fixture) { throw 'Missing fixture build artifact.' }
$env:PLUGNESS_TEST_CODEX_EXE = $fixture.executable
& cargo +1.85.0 test --manifest-path $manifest --offline --locked -p plugness-types -p plugness-ir -p plugness-core -p plugness-platform -p plugness-conformance --features plugness-core/test-fixtures,plugness-platform/test-fixtures *> (Join-Path $implementRoot 'target-msrv/msrv-workspace-tests.log')
exit $LASTEXITCODE
