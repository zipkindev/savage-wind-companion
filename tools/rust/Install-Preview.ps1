# Install an independently packaged preview without replacing an existing application.
param(
    [Parameter(Mandatory=$true)][string]$Package,
    [Parameter(Mandatory=$true)][string]$ExpectedSha256,
    [Parameter(Mandatory=$true)][string]$Destination,
    [string]$Library,
    [string]$Shortcut
)
$ErrorActionPreference = 'Stop'
if ((Get-FileHash -LiteralPath $Package -Algorithm SHA256).Hash -ne $ExpectedSha256) { throw 'Preview package checksum mismatch.' }
if (Test-Path -LiteralPath $Destination) { throw 'Existing preview folder preserved. Choose another destination.' }
$partial = $Destination + '.partial'
if (Test-Path -LiteralPath $partial) { throw 'Existing partial folder preserved.' }
Expand-Archive -LiteralPath $Package -DestinationPath $partial
$executable = Join-Path $partial 'Savage Wind Companion.exe'
if (!(Test-Path -LiteralPath $executable -PathType Leaf)) { throw 'Preview executable is missing.' }
$review = Get-Content -LiteralPath (Join-Path $partial 'dependency-licenses\review-required.json') -Raw | ConvertFrom-Json
if (@($review).Count -gt 0) { throw 'Dependency notice review is incomplete.' }
if ($Library) {
    if (!(Test-Path -LiteralPath (Join-Path $Library 'versions') -PathType Container)) { throw 'Selected library is not a companion installation.' }
    $pointer = Get-Content -LiteralPath (Join-Path $Library 'current.json') -Raw | ConvertFrom-Json
    $channel = if ([string]$pointer.current -match '-(alpha|beta|rc)') { 'Preview' } else { 'Stable' }
    $settings = @{ schema=1; library=$Library; selected=[string]$pointer.current; game_channel=$channel; launcher_channel='Stable' }
    $localData = Join-Path $partial 'companion-data'
    [void][IO.Directory]::CreateDirectory($localData)
    $settings | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $localData 'settings.json') -Encoding UTF8
}
Move-Item -LiteralPath $partial -Destination $Destination
if ($Shortcut) {
    if (Test-Path -LiteralPath $Shortcut) { throw 'Existing shortcut preserved. Preview was installed.' }
    $shell = New-Object -ComObject WScript.Shell
    $link = $shell.CreateShortcut($Shortcut)
    $link.TargetPath = Join-Path $Destination 'Savage Wind Companion.exe'
    $link.WorkingDirectory = $Destination
    $link.Save()
}
'Preview installed separately. Existing runtimes and launchers were preserved.'
