param(
    [Parameter(Mandatory=$true)][string]$Executable,
    [Parameter(Mandatory=$true)][string]$Job,
    [Parameter(Mandatory=$true)][string]$Command,
    [string]$DataRoot,
    [int]$TimeoutSeconds = 21600
)
$ErrorActionPreference = 'Stop'
if (!$env:CODEX_BUILD_DIR) { throw 'Run development integration checks through the approved project launcher.' }
if (!$DataRoot) { $DataRoot = Join-Path $env:CODEX_BUILD_DIR 'standalone-data' }
$stdout = Join-Path $env:CODEX_BUILD_DIR 'worker-stdout.log'
$stderr = Join-Path $env:CODEX_BUILD_DIR 'worker-stderr.log'
foreach ($value in @($Job,$DataRoot)) { if ($value.Contains('"')) { throw 'Unsupported quote in test path.' } }
$arguments = '--data-dir "' + $DataRoot + '" --worker-command ' + $Command + ' --job "' + $Job + '"'
$process = New-Object System.Diagnostics.Process
$process.StartInfo.FileName = $Executable
$process.StartInfo.Arguments = $arguments
$process.StartInfo.UseShellExecute = $false
$process.StartInfo.CreateNoWindow = $true
$process.StartInfo.RedirectStandardOutput = $true
$process.StartInfo.RedirectStandardError = $true
if (!$process.Start()) { throw 'Integration worker did not start.' }
$outputTask = $process.StandardOutput.ReadToEndAsync()
$errorTask = $process.StandardError.ReadToEndAsync()
if (!$process.WaitForExit($TimeoutSeconds*1000)) {
    & taskkill.exe /PID $process.Id /T /F | Out-Null
    throw 'Owned integration worker timed out and was stopped.'
}
[IO.File]::WriteAllText($stdout, $outputTask.GetAwaiter().GetResult())
[IO.File]::WriteAllText($stderr, $errorTask.GetAwaiter().GetResult())
if ($process.ExitCode -ne 0) { throw ('Worker failed; exit ' + $process.ExitCode + '. See the complete stdout/stderr logs in this run.') }
'Independent managed worker completed successfully.'
