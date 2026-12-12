[CmdletBinding()]
param(
    [string]$Core,
    [string]$Yaml,
    [string]$Ontology,
    [string]$Version = '0.1.0'
)
$ErrorActionPreference = 'Stop'
$suffix = if ($IsWindows) { '.exe' } else { '' }
$platform = if ($IsWindows) { 'windows-x64' } elseif ($IsLinux) { 'linux-x64' } else { throw 'Only Windows/Linux x64 are supported' }
$implement = (Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
if (-not $Core) { $Core = Join-Path $implement "target/debug/plugness$suffix" }
if (-not $Yaml) { $Yaml = Join-Path $implement "target/debug/plugness-frontend-yaml$suffix" }
if (-not $Ontology) { $Ontology = Join-Path $implement "target/debug/plugness-frontend-onto$suffix" }
foreach ($file in @($Core, $Yaml, $Ontology)) {
    if (-not (Test-Path -LiteralPath $file -PathType Leaf)) { throw "Build the actual product first: $file" }
}
$runRoot = Join-Path $implement ('tracking/m3-product-' + [guid]::NewGuid().ToString('N'))
$bundle = Join-Path $runRoot 'bundle'
$project = Join-Path $runRoot 'yaml-project'
New-Item -ItemType Directory -Path $bundle, $project | Out-Null
# Same-volume hard links preserve actual binary bytes without duplicate build artifacts.
foreach ($entry in @(@($Core, "plugness$suffix"), @($Yaml, "plugness-frontend-yaml$suffix"), @($Ontology, "plugness-frontend-onto$suffix"))) {
    $target = (Resolve-Path -LiteralPath $entry[0]).Path
    $destination = Join-Path $bundle $entry[1]
    try { New-Item -ItemType HardLink -Path $destination -Target $target -ErrorAction Stop | Out-Null }
    catch { Copy-Item -LiteralPath $target -Destination $destination -ErrorAction Stop }
}
$entries = @(
    [ordered]@{ name='yaml'; version=$Version; platform=$platform; sha256=(Get-FileHash -LiteralPath $Yaml -Algorithm SHA256).Hash.ToLowerInvariant() },
    [ordered]@{ name='onto'; version=$Version; platform=$platform; sha256=(Get-FileHash -LiteralPath $Ontology -Algorithm SHA256).Hash.ToLowerInvariant() }
)
[ordered]@{formatVersion=1;frontends=$entries} | ConvertTo-Json -Depth 5 | Set-Content -Encoding utf8 (Join-Path $bundle 'frontends.lock')
$hosts = Join-Path $bundle 'hosts'
New-Item -ItemType Directory -Path $hosts | Out-Null
foreach ($hostName in @('claude', 'codex')) {
    Copy-Item -LiteralPath (Join-Path $implement "hosts/$hostName.yaml") -Destination (Join-Path $hosts "$hostName.yaml")
}
@"
apiVersion: plugness/v1alpha1
kind: Project
metadata: {name: parity-demo}
spec:
  domains: [default]
  default_domain: default
  classes:
    standard: {model: m, max_turns: 20}
"@ | Set-Content -Encoding utf8 (Join-Path $project 'plugness.yaml')
$script:sequence = 0
function Invoke-Product([string]$Root, [string[]]$Arguments, [int]$Expected = 0) {
    $script:sequence++
    $prefix = Join-Path $runRoot ('{0:D2}' -f $script:sequence)
    $stdout = & (Join-Path $bundle "plugness$suffix") --root $Root --json @Arguments 2> ($prefix + '.stderr.txt')
    $exit = $LASTEXITCODE
    $stdout | Set-Content -Encoding utf8 ($prefix + '.stdout.json')
    if ($exit -ne $Expected) { throw "Exit $exit (expected $Expected): $($Arguments -join ' '); evidence: $prefix" }
    $parsed = ($stdout -join "`n") | ConvertFrom-Json
    return $parsed
}
$ambiguousInit = Join-Path $runRoot 'init-ambiguous'
New-Item -ItemType Directory -Path $ambiguousInit | Out-Null
$null = Invoke-Product $ambiguousInit @('init') 2
if ((Get-ChildItem -LiteralPath $ambiguousInit -Force).Count -ne 0) { throw 'Ambiguous init wrote project files' }
foreach ($frontendName in @('yaml', 'onto')) {
    $initRoot = Join-Path $runRoot ('init-' + $frontendName)
    New-Item -ItemType Directory -Path $initRoot | Out-Null
    $null = Invoke-Product $initRoot @('init', '--frontend', $frontendName, '--preset', 'starter')
    $null = Invoke-Product $initRoot @('validate', '--frontend', $frontendName)
    $missingLock = Invoke-Product $initRoot @('freeze') 3
    if ($missingLock.data.reason -ne 'pack_lock_required') { throw 'Missing effective packs.lock was not rejected explicitly' }
    $null = Invoke-Product $initRoot @('pack', 'lock')
    $null = Invoke-Product $initRoot @('freeze')
    $lockPath = Join-Path $initRoot '.plugness/packs.lock'
    $originalLock = Get-Content -Raw -LiteralPath $lockPath
    $tamperedLock = [regex]::Replace($originalLock, '(?m)(contentSha256:\s*["'']?)[0-9a-f]{64}', ('${1}' + ('0' * 64)))
    if ($tamperedLock -eq $originalLock) { throw 'Pack lock mutation did not change the fixture' }
    Set-Content -LiteralPath $lockPath -Encoding utf8 $tamperedLock
    $null = Invoke-Product $initRoot @('freeze') 3
    Set-Content -LiteralPath $lockPath -Encoding utf8 $originalLock
}
$validated = Invoke-Product $project @('validate')
$null = Invoke-Product $project @('fmt', '--yes')
$unchangedFormat = Invoke-Product $project @('fmt')
if ($unchangedFormat.data.written -ne $false) { throw 'Canonical fmt unexpectedly wrote files' }
$freeze = Invoke-Product $project @('freeze')
$id = $freeze.data.golden_id
if (-not $id) { throw 'freeze did not return a golden ID' }
$null = Invoke-Product $project @('golden', 'verify', $id)
$diff = Invoke-Product $project @('diff', $id, $id)
if (-not $diff.data.equal) { throw 'An image differs from itself' }
$converted = Invoke-Product $project @('convert', '--to', 'onto', '--out', 'onto-output')
if (-not $converted.data.roundtrip_verified) { throw 'YAML to ontology was not verified by the destination compiler' }
$ontoRoot = Join-Path $project 'onto-output'
$onto = Invoke-Product $ontoRoot @('validate')
$reverse = Invoke-Product $ontoRoot @('convert', '--to', 'yaml', '--out', 'yaml-output')
if (-not $reverse.data.roundtrip_verified) { throw 'Ontology to YAML was not verified by the destination compiler' }
$null = Invoke-Product $ontoRoot @('freeze')
$path = Join-Path $project 'plugness.yaml'
$content = (Get-Content -Raw -LiteralPath $path).Replace('max_turns: 20', 'max_turns: 21')
Set-Content -LiteralPath $path -Encoding utf8 $content
$null = Invoke-Product $project @('golden', 'verify', $id) 10
[ordered]@{ status='pass'; golden_id=$id; yaml_to_onto=$converted.data; onto_to_yaml=$reverse.data; evidence=$runRoot; host_execution='not exercised; this is configuration product parity' } | ConvertTo-Json -Depth 10 | Set-Content -Encoding utf8 (Join-Path $runRoot 'result.json')
Write-Output "Product configuration parity passed: $runRoot"


