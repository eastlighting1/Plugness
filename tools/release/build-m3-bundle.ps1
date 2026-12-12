[CmdletBinding()]
param([string]$Out, [switch]$SkipBuild, [switch]$Release, [switch]$Online)
$ErrorActionPreference = 'Stop'
$implement = (Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
if (-not $Out) { $Out = Join-Path $implement ('dist/m3-' + [guid]::NewGuid().ToString('N')) }
$destination = [IO.Path]::GetFullPath($Out)
if (-not $destination.StartsWith($implement + [IO.Path]::DirectorySeparatorChar, [StringComparison]::OrdinalIgnoreCase)) { throw 'Bundle output must remain below Implement.' }
if (Test-Path -LiteralPath $destination) { throw 'Bundle destination already exists; choose a new directory.' }
$platform = if ($IsWindows) { 'windows-x64' } elseif ($IsLinux) { 'linux-x64' } else { throw 'Supported bundle platforms: Windows/Linux x64.' }
if ([Runtime.InteropServices.RuntimeInformation]::OSArchitecture -ne 'X64') { throw 'The bundle requires x64.' }
$suffix = if ($IsWindows) { '.exe' } else { '' }
$profile = if ($Release) { 'release' } else { 'debug' }
$env:CARGO_INCREMENTAL = '0'
$env:CARGO_BUILD_JOBS = '1'
$env:CARGO_PROFILE_DEV_DEBUG = '0'
$env:CARGO_PROFILE_TEST_DEBUG = '0'
$flags = @('--locked')
if (-not $Online) { $flags += '--offline' }
if ($Release) { $flags += '--release' }
function Invoke-Cargo([string]$Workspace, [string[]]$Arguments, [string]$Target) {
    $prior = $env:CARGO_TARGET_DIR
    try {
        $env:CARGO_TARGET_DIR = $Target
        & cargo @Arguments --manifest-path (Join-Path $Workspace 'Cargo.toml') @flags
        if ($LASTEXITCODE -ne 0) { throw "Cargo failed: $($Arguments -join ' ')" }
    } finally { $env:CARGO_TARGET_DIR = $prior }
}
$coreTarget = Join-Path $implement 'target'
$frontendTarget = Join-Path $implement 'target'
$ontologyTarget = Join-Path $implement 'target'
if (-not $SkipBuild) {
    # The shared contract is tested before either producer, then core consumes both.
    Invoke-Cargo $implement @('test','-p','plugness-ir','--lib') $coreTarget
    Invoke-Cargo $implement @('build','-p','iac-protocol','--bin','plugness-frontend-yaml') $frontendTarget
    Invoke-Cargo $implement @('build','-p','plugness-frontend-onto') $ontologyTarget
    Invoke-Cargo $implement @('build','-p','plugness-core','--bin','plugness') $coreTarget
}
$artifacts = @(
    @{name='plugness'; frontend=$null; source=(Join-Path $coreTarget "$profile/plugness$suffix")},
    @{name='plugness-frontend-yaml'; frontend='yaml'; source=(Join-Path $frontendTarget "$profile/plugness-frontend-yaml$suffix")},
    @{name='plugness-frontend-onto'; frontend='onto'; source=(Join-Path $ontologyTarget "$profile/plugness-frontend-onto$suffix")},
    @{name='plugness-onto'; frontend=$null; source=(Join-Path $ontologyTarget "$profile/plugness-onto$suffix")}
)
foreach ($artifact in $artifacts) { if (-not (Test-Path -LiteralPath $artifact.source -PathType Leaf)) { throw "Missing binary: $($artifact.source)" } }
$manifest = Get-Content -LiteralPath (Join-Path $implement 'Cargo.toml') -Raw
$match = [regex]::Match($manifest, '(?m)^version\s*=\s*"([^"]+)"')
if (-not $match.Success) { throw 'Core workspace version is absent.' }
$version = $match.Groups[1].Value
New-Item -ItemType Directory -Path $destination | Out-Null
foreach ($notice in @('LICENSE-MIT','LICENSE-APACHE')) { Copy-Item -LiteralPath (Join-Path $implement $notice) -Destination (Join-Path $destination $notice) }
Copy-Item -LiteralPath (Join-Path $implement 'ci/notices/THIRD-PARTY-NOTICES.json') -Destination (Join-Path $destination 'THIRD-PARTY-NOTICES.json')
$lock = @()
$inventory = @()
foreach ($artifact in $artifacts) {
    $path = Join-Path $destination ($artifact.name + $suffix)
    Copy-Item -LiteralPath $artifact.source -Destination $path
    $hash = (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($artifact.frontend) { $lock += [ordered]@{name=$artifact.frontend;version=$version;platform=$platform;sha256=$hash} }
    $inventory += [ordered]@{file=($artifact.name+$suffix);sha256=$hash}
}
$utf8 = [Text.UTF8Encoding]::new($false)
[IO.File]::WriteAllText((Join-Path $destination 'frontends.lock'), ([ordered]@{formatVersion=1;frontends=$lock}|ConvertTo-Json -Depth 6), $utf8)
New-Item -ItemType Directory -Path (Join-Path $destination 'hosts') | Out-Null
foreach ($hostName in @('claude','codex')) { Copy-Item -LiteralPath (Join-Path $implement "hosts/$hostName.yaml") -Destination (Join-Path $destination "hosts/$hostName.yaml") }
# Inspect the copied immutable core, not the mutable Cargo output. doctor may
# fail host probes, but its build flags must still be explicit booleans.
$coreBinary = Join-Path $destination ('plugness' + $suffix)
$null = & (Join-Path $PSScriptRoot 'verify-production-build.ps1') -Core $coreBinary -Root $implement
[IO.File]::WriteAllText((Join-Path $destination 'bundle.json'), ([ordered]@{schema=1;version=$version;platform=$platform;release_order=@('core-contract','yaml','ontology','core-bundle');artifacts=$inventory}|ConvertTo-Json -Depth 6), $utf8)
Write-Output $destination
