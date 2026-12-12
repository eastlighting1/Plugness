[CmdletBinding()]
param([Parameter(Mandatory)][string]$ProductionCore,[Parameter(Mandatory)][string]$TestCore)
$ErrorActionPreference='Stop'
$root=(Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
$guard=Join-Path $PSScriptRoot 'verify-production-build.ps1'
# The guard must observe each child result locally, not inherit, suppress or
# overwrite the caller's last native result. This is deliberately nonzero.
$global:LASTEXITCODE=37
$message=& $guard -Core $ProductionCore -Root $root
if($LASTEXITCODE -ne 37){throw 'Flag probe leaked its native exit into the caller.'}
if($message -notmatch 'test_support=false, failpoints=false; doctor_exit_code='){throw 'Production evidence absent.'}
$rejected=$false
try {& $guard -Core $TestCore -Root $root|Out-Null} catch {$rejected=$true}
if(-not $rejected){throw 'Test-feature bundle was accepted.'}
if($LASTEXITCODE -ne 37){throw 'Rejected probe changed caller native status.'}
$rejected=$false
try {& $guard -Core (Join-Path $root 'missing-test-executable.exe') -Root $root|Out-Null} catch {$rejected=$true}
if(-not $rejected){throw 'Missing executable was accepted.'}
Write-Output $message
Write-Output '3 wrapper assertions passed: production flags accepted; test features rejected; missing executable rejected. Caller native status preserved.'
