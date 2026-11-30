param([Parameter(Mandatory=$true)][string]$Executable)
$ErrorActionPreference = 'Stop'
if (!$env:CODEX_BUILD_DIR -or !$env:CODEX_TEST_RESULTS_DIR) {
    throw 'Run this development check through the approved project launcher.'
}
$manifest = Get-Content -LiteralPath (Join-Path $PSScriptRoot 'tests.json') -Raw -Encoding UTF8 | ConvertFrom-Json
foreach ($entry in $manifest.PSObject.Properties) {
    if ($entry.Name -notmatch '^[A-Za-z0-9_-]+\.exe$') { throw 'Invalid test filename.' }
    $path = Join-Path (Join-Path $PSScriptRoot 'tests') $entry.Name
    $file = Get-Item -LiteralPath $path
    if ($file.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'Linked test executable rejected.' }
    if ($file.Length -ne $entry.Value.size -or (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant() -ne $entry.Value.sha256) {
        throw 'Windows test executable failed verification.'
    }
}
foreach ($entry in $manifest.PSObject.Properties) {
    & (Join-Path (Join-Path $PSScriptRoot 'tests') $entry.Name) --test-threads=1
    if ($LASTEXITCODE -ne 0) { throw ('Windows test failed: ' + $entry.Name) }
}
& (Join-Path $PSScriptRoot 'Smoke-Windows.ps1') -Executable $Executable
if ($LASTEXITCODE -ne 0) { throw 'Windows GUI smoke failed.' }
'Cross-built synthetic tests and the Windows GUI smoke passed.'
