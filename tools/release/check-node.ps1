param(
    [Parameter(Mandatory)][string]$Packages,
    [Parameter(Mandatory)][string]$Plugins
)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
New-Item -ItemType Directory -Path $Plugins -Force | Out-Null
# Exercise the minimum supported plugin releases, independently of npm publication.
$expected = @{
    'Plugness-IaC' = '757d38d47821e657b7a1cb654ac5d08caf3e0640c11a583266899b02450d1a6e'
    'Plugness-Onto' = '6bc1af4fd82fc9cf9060d7458377c7ee6795970964d364ef3c3254243f6fe110'
}
foreach ($repo in 'Plugness-IaC', 'Plugness-Onto') {
    $file = "$($repo.ToLowerInvariant())-0.1.6.tgz"
    $path = Join-Path $Plugins $file
    $uri = "https://github.com/eastlighting1/$repo/releases/download/v0.1.6/$file"
    Invoke-WebRequest -Uri $uri -OutFile $path
    if ((Get-FileHash $path -Algorithm SHA256).Hash -ne $expected[$repo]) {
        throw "Unexpected npm fixture digest for $repo"
    }
}
python "$PSScriptRoot/test-node-packages.py" $Packages $Plugins
