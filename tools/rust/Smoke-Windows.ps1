param([Parameter(Mandatory=$true)][string]$Executable, [string]$ServiceTests, [string]$StorageRoot)
$ErrorActionPreference = 'Stop'
if (!$env:CODEX_BUILD_DIR -or !$env:CODEX_TEST_RESULTS_DIR) {
    throw 'Run this development check through the approved project launcher.'
}
if ($ServiceTests) {
    if ($StorageRoot) {
        $fixtures=Join-Path $StorageRoot ('service-fixtures-'+[guid]::NewGuid().ToString('N'))
        [void][IO.Directory]::CreateDirectory($fixtures)
        $env:TEMP=$fixtures
        $env:TMP=$fixtures
    }
    & $ServiceTests --test-threads=1
    if ($LASTEXITCODE -ne 0) { throw 'Windows service regression tests failed.' }
}
if (!(Test-Path -LiteralPath $Executable -PathType Leaf)) { throw 'Executable is unavailable.' }
$data = Join-Path $env:CODEX_BUILD_DIR ('launcher-smoke-' + [guid]::NewGuid().ToString('N'))
$report = Join-Path $env:CODEX_TEST_RESULTS_DIR 'launcher-smoke.json'
foreach ($value in @($data, $report)) { if ($value.Contains('"')) { throw 'Unsupported quote in test path.' } }
$start = New-Object System.Diagnostics.ProcessStartInfo
$start.FileName = $Executable
$start.UseShellExecute = $false
$start.Arguments = '--smoke-test --data-dir "' + $data + '" --smoke-report "' + $report + '"'
$process = New-Object System.Diagnostics.Process
$process.StartInfo = $start
[void]$process.Start()
if (!$process.WaitForExit(45000)) { $process.Kill(); throw 'Launcher GUI smoke test timed out.' }
if ($process.ExitCode -ne 0) { throw ('Launcher exited with code ' + $process.ExitCode) }
if (!(Test-Path -LiteralPath $report)) { throw 'Launcher did not write its completion report.' }
$result = Get-Content -LiteralPath $report -Raw | ConvertFrom-Json
if (!$result.completed -or $result.pages -ne 5) { throw 'Not all launcher pages rendered.' }
'Windows launcher opened, rendered five pages, and closed normally.'
