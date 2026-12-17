param([string]$Script='test-m5-linux.sh',[string]$Log='M5-linux.log')
$ErrorActionPreference='Stop'
$implement=(Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
$registry=Join-Path $env:USERPROFILE '.cargo/registry'
if($env:CARGO_HOME){$registry=Join-Path $env:CARGO_HOME 'registry'}
$target=Join-Path $implement 'target-linux'
New-Item -ItemType Directory -Force -Path $target | Out-Null
$arguments=@('run','--rm','--network','none','--memory','2g','--cpus','2',
 '--mount',"type=bind,source=$implement,target=/work,readonly",
 '--mount',"type=bind,source=$target,target=/target",
 '--mount',"type=bind,source=$registry,target=/usr/local/cargo/registry,readonly",
 '-w','/work','rust@sha256:e51d0265072d2d9d5d320f6a44dde6b9ef13653b035098febd68cce8fa7c0bc4',
 'sh',"/work/tools/$Script")
& docker @arguments *> (Join-Path $implement "target-linux/$Log")
exit $LASTEXITCODE
