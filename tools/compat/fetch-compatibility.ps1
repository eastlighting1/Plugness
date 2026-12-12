# CI artifact locations are explicit, hash-pinned repository variables, never inferred URLs.
$ErrorActionPreference='Stop'
$root=(Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
foreach($name in @('latest','pinned')){
 $url=[Environment]::GetEnvironmentVariable($name.ToUpperInvariant()+'_URL')
 $hash=[Environment]::GetEnvironmentVariable($name.ToUpperInvariant()+'_SHA256')
 if(-not $url -or $hash -notmatch '^[a-fA-F0-9]{64}$'){throw "Missing released $name artifact URL or SHA256; this is not a passing matrix"}
 $uri=[uri]$url;if($uri.Scheme -ne 'https'){throw 'HTTPS artifact URL required'}
 $destination=Join-Path $root ('dist/'+$name)
 if(Test-Path -LiteralPath $destination){throw 'Fresh artifact destination required'}
 New-Item -ItemType Directory -Force -Path (Join-Path $root 'dist')|Out-Null
 $archive=Join-Path $root ('dist/'+$name+'.zip')
 Invoke-WebRequest -Uri $uri -OutFile $archive
 if((Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash.ToLowerInvariant() -ne $hash.ToLowerInvariant()){throw 'Artifact hash mismatch'}
 Expand-Archive -LiteralPath $archive -DestinationPath $destination
 if($IsLinux){Get-ChildItem -LiteralPath $destination -File |Where-Object Name -Like 'plugness*'|ForEach-Object { & chmod +x $_.FullName }}
}
