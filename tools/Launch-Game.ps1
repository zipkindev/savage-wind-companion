# Savage Wind Companion — original offline launch helper. MIT; see Companion-LICENSE.txt.
# An unofficial companion for Savage Wind Recomp. Not affiliated with or endorsed
# by its maintainers or Nintendo. https://github.com/Revivedx/SavageWindRecomp
param([switch]$Configuration, [switch]$PrintCacheId, [switch]$ValidateOnly)
$ErrorActionPreference = 'Stop'

# Keep this canonical machine/driver identity equivalent to gpu_cache_identity().
[string[]]$adapters = @()
$registry = 'HKLM:\SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}'
Get-ChildItem -LiteralPath $registry -ErrorAction SilentlyContinue | ForEach-Object {
    if ($_.PSChildName -match '^\d+$') {
        try {
            $item = Get-ItemProperty -LiteralPath $_.PSPath -ErrorAction Stop
            if ($null -ne $item.DriverDesc -and $null -ne $item.DriverVersion -and $null -ne $item.MatchingDeviceId) {
                $adapters += ([string]$item.DriverDesc + '|' + [string]$item.DriverVersion + '|' + [string]$item.MatchingDeviceId).ToLowerInvariant()
            }
        } catch { }
    }
}
[Array]::Sort($adapters, [StringComparer]::Ordinal)
$parts = @([Environment]::MachineName.Split('.')[0].ToLowerInvariant()) + @($adapters)
$canonical = [string]::Join("`n", [string[]]$parts)
$hasher = [Security.Cryptography.SHA256]::Create()
try { $cacheId = (($hasher.ComputeHash([Text.Encoding]::UTF8.GetBytes($canonical)) | ForEach-Object { $_.ToString('x2') }) -join '').Substring(0,16) }
finally { $hasher.Dispose() }
if ($PrintCacheId) { $cacheId; exit 0 }

$build = $PSScriptRoot
$state = Get-Content -LiteralPath (Join-Path $build 'current.json') -Raw -Encoding UTF8 | ConvertFrom-Json
$version = [string]$state.current
if ($version -notmatch '^[A-Za-z0-9](?:[A-Za-z0-9.+-]*[A-Za-z0-9])?$') { throw 'Invalid active-version pointer. Use the companion to repair or roll back.' }
$versionRoot = Join-Path (Join-Path $build 'versions') $version
$runtime = Join-Path $versionRoot 'runtime'
$manifest = Get-Content -LiteralPath (Join-Path $versionRoot 'companion-manifest.json') -Raw -Encoding UTF8 | ConvertFrom-Json
# Deployment verified all assets. At play time verify the executable and matching
# game library; the upstream runtime still performs its normal compatibility checks.
foreach ($relative in @('savagewind.exe', 'extracted/swgame.dll', 'extracted/swgame.dll.id')) {
    $record = $manifest.files.PSObject.Properties[$relative].Value
    $path = Join-Path $runtime $relative
    if (!$record -or !(Test-Path -LiteralPath $path -PathType Leaf)) { throw "Missing verified runtime file: $relative. Resume setup in the companion." }
    if ((Get-Item -LiteralPath $path).Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'Runtime links are not accepted.' }
    if ((Get-Item -LiteralPath $path).Length -ne $record[0] -or
        (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant() -ne $record[1]) {
        throw "Runtime integrity check failed: $relative. Resume setup or roll back with the companion."
    }
}
if ($ValidateOnly) { 'Verified active runtime and game library'; exit 0 }
$userdata = Join-Path $build 'userdata'
$saveDir = Join-Path $userdata 'saves'
$cacheDir = Join-Path (Join-Path (Join-Path $userdata 'cache') $cacheId) $version
[void][IO.Directory]::CreateDirectory($saveDir)
[void][IO.Directory]::CreateDirectory($cacheDir)
Get-ChildItem Env:SAVAGEWIND_* | Remove-Item
Remove-Item Env:MNG_TITLE_KEYS -ErrorAction SilentlyContinue
$env:SAVAGEWIND_DATA_ROOT = $runtime
$env:SAVAGEWIND_SAVE_DIR = $saveDir
$env:SAVAGEWIND_SETTINGS = Join-Path $userdata 'savagewind.ini'
$env:SAVAGEWIND_CACHE_DIR = $cacheDir
$env:SAVAGEWIND_NO_UPDATE_CHECK = '1'
$options = if ($Configuration) { @('--config') } else { @('--play') }
if ($options.Count) { Start-Process -FilePath (Join-Path $runtime 'savagewind.exe') -WorkingDirectory $runtime -ArgumentList $options }
else { Start-Process -FilePath (Join-Path $runtime 'savagewind.exe') -WorkingDirectory $runtime }
