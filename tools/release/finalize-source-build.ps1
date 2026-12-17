[CmdletBinding()]
param([Parameter(Mandatory)][string]$Archive,[Parameter(Mandatory)][string]$BuildRoot,[Parameter(Mandatory)][string]$BaselineArchive,[string]$BundleName='cli-final-verified')
$ErrorActionPreference='Stop'
$root=(Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
$build=(Resolve-Path -LiteralPath $BuildRoot).Path
if(-not $build.StartsWith($root+[IO.Path]::DirectorySeparatorChar,[StringComparison]::OrdinalIgnoreCase)){throw 'Build root must be inside Implement'}
$archivePath=(Resolve-Path -LiteralPath $Archive).Path
& python -c 'import sys,tarfile; tarfile.open(sys.argv[1]).extractall(sys.argv[2],filter="data")' $archivePath $build
if($LASTEXITCODE -ne 0){throw 'Safe extraction failed'}
$source=Join-Path $build 'Implement'
$repacked=Join-Path $source ('dist/final-repacked-'+[guid]::NewGuid().ToString('N')+'.tar')
& python (Join-Path $source 'tools/release/source-distribution.py') --out $repacked
if($LASTEXITCODE -ne 0){throw 'Repacking failed'}
$archiveHash=(Get-FileHash -LiteralPath $archivePath -Algorithm SHA256).Hash.ToLowerInvariant()
if((Get-FileHash -LiteralPath $repacked -Algorithm SHA256).Hash.ToLowerInvariant() -ne $archiveHash){throw 'Staged source differs from final archive'}
New-Item -ItemType Directory -Force (Join-Path $root 'target')|Out-Null
& python (Join-Path $PSScriptRoot 'refresh-source-timestamps.py') $BaselineArchive $Archive $source --report (Join-Path $root 'target/M7-source-delta.json')
if($LASTEXITCODE -ne 0){throw 'Freshness metadata update failed'}
$started=[DateTimeOffset]::UtcNow
$env:CARGO_INCREMENTAL='0';$env:CARGO_BUILD_JOBS='1';$env:CARGO_PROFILE_RELEASE_DEBUG='0'
$prior=$env:CARGO_TARGET_DIR
try {
 foreach($entry in @(@{workspace='.';package='plugness-core';bin='plugness'},@{workspace='.';package='iac-protocol';bin='plugness-frontend-yaml'},@{workspace='.';package='plugness-frontend-onto';bin=$null})){
  $env:CARGO_TARGET_DIR=Join-Path $source ($entry.workspace+'/target')
  $arguments=@('build','--offline','--locked','--release','--manifest-path',(Join-Path $source ($entry.workspace+'/Cargo.toml')),'-p',$entry.package)
  if($entry.bin){$arguments+=@('--bin',$entry.bin)}else{$arguments+='--bins'}
  & cargo @arguments
  if($LASTEXITCODE -ne 0){throw 'Final default-feature build failed'}
 }
} finally {$env:CARGO_TARGET_DIR=$prior}
$bundle=Join-Path $source ('dist/'+$BundleName)
& (Join-Path $source 'tools/release/build-m3-bundle.ps1') -Release -SkipBuild -Out $bundle
if(-not $?){throw 'Final bundle guard failed'}
$files=Get-ChildItem -LiteralPath $bundle -Recurse -File|ForEach-Object {@{file=[IO.Path]::GetRelativePath($bundle,$_.FullName);sha256=(Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash.ToLowerInvariant();bytes=$_.Length}}
@{schema=1;scope='Initial fresh source build followed by verified final source update and default-feature rebuild in its isolated target; not a second cache-empty build';archive=$archivePath;archive_sha256=$archiveHash;staged_source_repack_sha256=$archiveHash;elapsed_seconds=([DateTimeOffset]::UtcNow-$started).TotalSeconds;bundle=$bundle;artifacts=$files;passed=$true}|ConvertTo-Json -Depth 6|Set-Content -Encoding utf8 (Join-Path $root 'target/M7-windows-final-source-build.json')
