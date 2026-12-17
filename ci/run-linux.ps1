$ErrorActionPreference = 'Stop'
$implementRoot = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$registry = Join-Path $env:USERPROFILE '.cargo/registry'
if ($env:CARGO_HOME) { $registry = Join-Path $env:CARGO_HOME 'registry' }
if (-not (Test-Path -LiteralPath $registry)) { throw 'Populate the locked Cargo cache first.' }
$target = Join-Path $implementRoot 'target-linux'
New-Item -ItemType Directory -Force -Path $target | Out-Null
$arguments = @(
 'run', '--rm', '--network', 'none', '--memory', '2g', '--cpus', '2',
 '--mount', "type=bind,source=$implementRoot,target=/work,readonly",
 '--mount', "type=bind,source=$target,target=/target",
 '--mount', "type=bind,source=$registry,target=/usr/local/cargo/registry,readonly",
 '-e', 'CARGO_TARGET_DIR=/target', '-e', 'CARGO_BUILD_JOBS=1', '-e', 'CARGO_INCREMENTAL=0',
 '-e', 'CARGO_PROFILE_DEV_DEBUG=0', '-e', 'CARGO_PROFILE_TEST_DEBUG=0', '-w', '/work',
 'rust@sha256:e51d0265072d2d9d5d320f6a44dde6b9ef13653b035098febd68cce8fa7c0bc4',
 'sh', '/work/ci/local-linux.sh'
)
& docker @arguments *> (Join-Path $implementRoot 'target-linux/linux-msrv-latest.log')
exit $LASTEXITCODE
