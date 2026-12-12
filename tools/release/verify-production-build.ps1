[CmdletBinding()]
param([Parameter(Mandatory)][string]$Core,[Parameter(Mandatory)][string]$Root)
$ErrorActionPreference='Stop'
$start=[Diagnostics.ProcessStartInfo]::new()
$start.FileName=(Resolve-Path -LiteralPath $Core).Path
$start.UseShellExecute=$false
$start.CreateNoWindow=$true
$start.RedirectStandardOutput=$true
$start.RedirectStandardError=$true
foreach($argument in @('--root',$Root,'--json','doctor')){$start.ArgumentList.Add($argument)}
$process=[Diagnostics.Process]::new()
$process.StartInfo=$start
try {
    if(-not $process.Start()){throw 'Production flag probe did not start.'}
    $stdout=$process.StandardOutput.ReadToEndAsync()
    $stderr=$process.StandardError.ReadToEndAsync()
    if(-not $process.WaitForExit(30000)){
        $process.Kill($true)
        $process.WaitForExit()
        throw 'Production flag probe timed out; bundle rejected.'
    }
    $probeExit=$process.ExitCode
    $output=$stdout.GetAwaiter().GetResult()
    $null=$stderr.GetAwaiter().GetResult()
} finally {$process.Dispose()}
# doctor also checks project/host prerequisites. Its documented validation,
# capability and environment outcomes do not certify those prerequisites, but
# can carry the independent build flags. Unexpected process failures reject.
if($probeExit -notin @(0,3,4,5)){throw "Production flag probe failed with unexpected exit $probeExit; bundle rejected."}
try {$report=$output|ConvertFrom-Json} catch {throw 'Cannot verify production build flags; bundle rejected.'}
if($report.data.test_support -cne $false -or $report.data.failpoints -cne $false){throw 'Test-support/failpoint core is not distributable. Rebuild with default features. No bundle manifest may be published.'}
Write-Output "Production build flags verified: test_support=false, failpoints=false; doctor_exit_code=$probeExit (host/project qualification is separate)."
