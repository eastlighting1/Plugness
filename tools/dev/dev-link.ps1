[CmdletBinding()]
param([Parameter(Mandatory)][string]$Core,[Parameter(Mandatory)][string]$Yaml,[Parameter(Mandatory)][string]$Ontology,[Parameter(Mandatory)][string]$Out,[string]$Version='0.1.0')
$ErrorActionPreference='Stop'
$root=(Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
$destination=[IO.Path]::GetFullPath($Out)
if(-not $destination.StartsWith($root+[IO.Path]::DirectorySeparatorChar,[StringComparison]::OrdinalIgnoreCase)){throw 'Output must be below Implement'}
if(Test-Path -LiteralPath $destination){throw 'Choose a fresh output directory'}
$suffix=if($IsWindows){'.exe'}else{''}
$platform=if($IsWindows){'windows-x64'}elseif($IsLinux){'linux-x64'}else{throw 'Unsupported platform'}
$inputs=@(@{name='plugness';path=$Core},@{name='plugness-frontend-yaml';path=$Yaml;id='yaml'},@{name='plugness-frontend-onto';path=$Ontology;id='onto'})
foreach($input in $inputs){$input.path=(Resolve-Path -LiteralPath $input.path).Path;if(-not(Test-Path -LiteralPath $input.path -PathType Leaf)){throw 'Missing executable'}}
New-Item -ItemType Directory -Path $destination | Out-Null
$lock=@()
foreach($input in $inputs){
 # Copies intentionally freeze bytes: rebuilding a source must invalidate, not silently alter, the linked set.
 $target=Join-Path $destination ($input.name+$suffix)
 Copy-Item -LiteralPath $input.path -Destination $target
 if($input.id){$lock+=@{name=$input.id;version=$Version;platform=$platform;sha256=(Get-FileHash -LiteralPath $target -Algorithm SHA256).Hash.ToLowerInvariant()}}
}
@{formatVersion=1;frontends=$lock}|ConvertTo-Json -Depth 5|Set-Content -Encoding utf8 (Join-Path $destination 'frontends.lock')
Copy-Item -LiteralPath (Join-Path $root 'hosts') -Destination (Join-Path $destination 'hosts') -Recurse
Write-Output $destination
