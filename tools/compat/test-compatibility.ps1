[CmdletBinding()]
param(
 [Parameter(Mandatory)][string]$Artifacts,
 [Parameter(Mandatory)][string]$Parity,
 [Parameter(Mandatory)][string]$Out,
 [string]$Python='python'
)
$ErrorActionPreference='Stop'
$root=(Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '../..')).Path
# Every row supplies its own core. No latest-core substitution for pinned rows.
& $Python (Join-Path $PSScriptRoot 'run-compatibility.py') --matrix (Join-Path $root 'hosts/compat/matrix.yaml') --artifacts $Artifacts --parity $Parity --python $Python --out $Out
if($LASTEXITCODE -ne 0){throw "Compatibility execution incomplete; inspect $Out/result.json"}
