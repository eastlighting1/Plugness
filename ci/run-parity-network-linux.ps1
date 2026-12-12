param(
    [string]$EvidenceDirectory,
    [string]$Image = 'rust@sha256:e51d0265072d2d9d5d320f6a44dde6b9ef13653b035098febd68cce8fa7c0bc4'
)
$ErrorActionPreference='Stop'
$implement=(Resolve-Path (Join-Path $PSScriptRoot '..')).Path
if(-not $EvidenceDirectory){$EvidenceDirectory=Join-Path $implement ('tracking/parity-network-linux-'+[guid]::NewGuid().ToString('N'))}
if(Test-Path -LiteralPath $EvidenceDirectory){throw 'Evidence directory must be new; preserve earlier results.'}
$evidence=[IO.Path]::GetFullPath($EvidenceDirectory)
if(-not $evidence.StartsWith($implement+[IO.Path]::DirectorySeparatorChar,[StringComparison]::OrdinalIgnoreCase)){throw 'Evidence must stay under Implement.'}
New-Item -ItemType Directory -Path $evidence | Out-Null
$target=Join-Path $implement 'target-linux'
New-Item -ItemType Directory -Force -Path $target | Out-Null
$registry=Join-Path $env:USERPROFILE '.cargo/registry'
if($env:CARGO_HOME){$registry=Join-Path $env:CARGO_HOME 'registry'}
if(-not(Test-Path -LiteralPath $registry)){throw 'Locked Cargo registry must already be cached.'}
$mounts=@('--mount',"type=bind,source=$implement,target=/work,readonly",'--mount',"type=bind,source=$target,target=/target",'--mount',"type=bind,source=$evidence,target=/evidence")
$build=@('run','--rm','--network','none','--memory','2g','--cpus','2')+$mounts+@('--mount',"type=bind,source=$registry,target=/usr/local/cargo/registry,readonly",'-e','CARGO_TARGET_DIR=/target','-e','CARGO_BUILD_JOBS=1','-e','CARGO_INCREMENTAL=0','-e','CARGO_PROFILE_DEV_DEBUG=0','-e','CARGO_PROFILE_TEST_DEBUG=0','-w','/work',$Image,'cargo','test','--offline','--locked','--manifest-path','Cargo.toml' -p plugness-types -p plugness-ir -p plugness-core -p plugness-platform -p plugness-conformance,'-p','plugness-core','--features','test-fixtures','--test','frontend_process','--no-run','--message-format=json')
& docker @build > (Join-Path $evidence 'build.jsonl') 2> (Join-Path $evidence 'build.stderr')
if($LASTEXITCODE -ne 0){throw 'Linux frontend harness build failed; see preserved evidence.'}
$artifacts=Get-Content -LiteralPath (Join-Path $evidence 'build.jsonl') | Where-Object {$_ -match '^\{'} | ForEach-Object {$_ | ConvertFrom-Json} | Where-Object {$_.reason -eq 'compiler-artifact' -and $_.target.name -eq 'frontend_process' -and $_.executable}
$test=($artifacts | Select-Object -Last 1).executable
if(-not $test -or -not $test.StartsWith('/target/debug/deps/frontend_process-')){throw 'Cargo did not report the expected native test executable.'}
$network='plugness-parity-'+[guid]::NewGuid().ToString('N');$server=$null;$created=$false
try {
    & docker network create $network > (Join-Path $evidence 'network-create.txt')
    if($LASTEXITCODE -ne 0){throw 'Cannot create isolated fixture bridge.'};$created=$true
    $server=(& docker run -d --network $network --mount "type=bind,source=$target,target=/target,readonly" $Image /target/debug/plugness-test-frontend --network-control-server).Trim()
    if($LASTEXITCODE -ne 0 -or $server -notmatch '^[0-9a-f]{64}$'){throw 'Endpoint container did not start.'}
    $ready=$false
    for($attempt=0;$attempt -lt 40;$attempt++){
        $log=& docker logs $server 2>&1
        if($log -match 'NETWORK_CONTROL_READY'){$ready=$true;break}
        Start-Sleep -Milliseconds 250
    }
    if(-not $ready){throw 'Endpoint never became ready.'}
    $inspection=& docker inspect $server
    $inspection | Set-Content -LiteralPath (Join-Path $evidence 'endpoint-container.json') -Encoding utf8
    $record=($inspection | ConvertFrom-Json)[0]
    $address=$record.NetworkSettings.Networks.$network.IPAddress+':39871'
    $envArgs=@('-e',"PLUGNESS_FRONTEND_NETWORK_ENDPOINT=$address",'-e','PLUGNESS_NETWORK_CONTROL_PROOF=/evidence/control.json','-e','PLUGNESS_PARITY_NETWORK_REPORT=/evidence/network.json')
    $positive=@('run','--rm','--network',$network)+$mounts+$envArgs+@($Image,$test,'--ignored','--exact','parity_frontend_faults::network_control_endpoint_is_reachable','--nocapture')
    & docker @positive *> (Join-Path $evidence 'control-before.log')
    if($LASTEXITCODE -ne 0){throw 'Positive control failed; a refused connection cannot qualify isolation.'}
    $isolated=@('run','--rm','--network','none')+$mounts+$envArgs+@($Image,$test,'--ignored','--exact','parity_frontend_faults::frontend_network_attempt_is_blocked_by_no_network_job','--nocapture')
    & docker @isolated *> (Join-Path $evidence 'network-none.log')
    if($LASTEXITCODE -ne 0){throw 'No-network child probe failed.'}
    # Confirm the endpoint remained healthy, excluding endpoint outage as cause.
    & docker @positive *> (Join-Path $evidence 'control-after.log')
    if($LASTEXITCODE -ne 0){throw 'Post-control failed; isolation result is inconclusive.'}
    $result=@{schema=1;passed=$true;mode='network';image=$Image;isolation='Docker --network none';endpoint=$address;testExecutable=$test;beforeAndAfterControl=$true;observation=(Get-Content -LiteralPath (Join-Path $evidence 'network.json') -Raw | ConvertFrom-Json)}
    $result | ConvertTo-Json -Depth 20 | Set-Content -LiteralPath (Join-Path $evidence 'result.json') -Encoding utf8
} finally {
    if($server -and $server -match '^[0-9a-f]{64}$'){& docker rm -f $server *> (Join-Path $evidence 'endpoint-cleanup.log')}
    if($created){& docker network rm $network *> (Join-Path $evidence 'network-cleanup.log')}
}
