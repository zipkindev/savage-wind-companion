param([Parameter(Mandatory=$true)][string]$Config, [switch]$DoNotRestart)
$ErrorActionPreference = 'Stop'
$job = Get-Content -LiteralPath $Config -Raw -Encoding UTF8 | ConvertFrom-Json
$parentProcess = Get-Process -Id $job.parent -ErrorAction SilentlyContinue
if ($parentProcess -and !$parentProcess.WaitForExit(120000)) { throw 'Launcher did not close; update preserved for retry.' }
$backup = Join-Path $job.source 'previous-launcher'
[void][IO.Directory]::CreateDirectory($backup)
$changed = New-Object System.Collections.Generic.List[string]
try {
    foreach ($entry in $job.files.PSObject.Properties) {
        $relative = $entry.Name
        $source = Join-Path $job.source $relative
        $target = Join-Path $job.destination $relative
        if ((Get-FileHash -LiteralPath $source -Algorithm SHA256).Hash -ne $entry.Value[1]) { throw 'Staged launcher file changed.' }
        $saved = Join-Path $backup $relative
        [void][IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($target))
        [void][IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($saved))
        if (Test-Path -LiteralPath $target) { Move-Item -LiteralPath $target -Destination $saved }
        $changed.Add($relative)
        Copy-Item -LiteralPath $source -Destination $target
        if ((Get-Item -LiteralPath $target).Length -ne $entry.Value[0] -or
            (Get-FileHash -LiteralPath $target -Algorithm SHA256).Hash -ne $entry.Value[1]) {
            throw 'Installed launcher file failed verification.'
        }
    }
    'Applied' | Set-Content -LiteralPath (Join-Path $job.source 'result.txt')
} catch {
    for ($index=$changed.Count-1; $index -ge 0; $index--) {
        $target = Join-Path $job.destination $changed[$index]
        $saved = Join-Path $backup $changed[$index]
        if (Test-Path -LiteralPath $target) { Remove-Item -LiteralPath $target }
        if (Test-Path -LiteralPath $saved) { Move-Item -LiteralPath $saved -Destination $target }
    }
    'Failed; previous launcher restored' | Set-Content -LiteralPath (Join-Path $job.source 'result.txt')
    throw
}
if ($DoNotRestart) { return }
$start = New-Object System.Diagnostics.ProcessStartInfo
$start.FileName = Join-Path $job.destination 'Savage Wind Companion.exe'
$start.UseShellExecute = $false
$start.Arguments = '--data-dir "' + $job.data + '"'
[void][System.Diagnostics.Process]::Start($start)
