[CmdletBinding()]
param([Parameter(Mandatory)][string]$Archive,[Parameter(Mandatory)][string]$Out)
$ErrorActionPreference='Stop'
$root=(Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
$destination=[IO.Path]::GetFullPath($Out)
if(-not $destination.StartsWith($root+[IO.Path]::DirectorySeparatorChar,[StringComparison]::OrdinalIgnoreCase)){throw 'Clean build must stay below Implement'}
if(Test-Path -LiteralPath $destination){throw 'Fresh build directory required'}
$source=(Resolve-Path -LiteralPath $Archive).Path
New-Item -ItemType Directory -Path $destination|Out-Null
# Archive is locally generated and immutable; extraction rejects unsafe member paths.
& python -c 'import sys,tarfile; tarfile.open(sys.argv[1]).extractall(sys.argv[2],filter="data")' $source $destination
if($LASTEXITCODE -ne 0){throw 'Safe archive extraction failed'}
$env:CARGO_INCREMENTAL='0';$env:CARGO_BUILD_JOBS='1';$env:CARGO_PROFILE_RELEASE_DEBUG='0'
$started=[DateTimeOffset]::UtcNow
$bundle=Join-Path $destination 'Implement/dist/cli'
& (Join-Path $destination 'Implement/tools/release/build-m3-bundle.ps1') -Release -Out $bundle
if(-not $?){throw 'Clean release build failed'}
$artifacts=Get-ChildItem -LiteralPath $bundle -File|ForEach-Object {@{file=$_.Name;sha256=(Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash.ToLowerInvariant();bytes=$_.Length}}
$record=@{schema=1;source_archive=$source;archive_sha256=(Get-FileHash -LiteralPath $source -Algorithm SHA256).Hash.ToLowerInvariant();started=$started.ToString('o');elapsed_seconds=([DateTimeOffset]::UtcNow-$started).TotalSeconds;compiler=(& rustc -Vv|Out-String);cargo=(& cargo -V|Out-String);platform=[Runtime.InteropServices.RuntimeInformation]::OSDescription;bundle=$bundle;artifacts=$artifacts;passed=$true}
New-Item -ItemType Directory -Force (Join-Path $root 'target')|Out-Null
$record|ConvertTo-Json -Depth 6|Set-Content -Encoding utf8 (Join-Path $root 'target/M7-windows-clean-build.json')
$record|ConvertTo-Json -Depth 6
