param([Parameter(Mandatory=$true)][string]$Work, [int]$WorkerId = 0)
$ErrorActionPreference = 'Stop'
if (!$env:CODEX_TEST_RESULTS_DIR) { throw 'Run through the verified project launcher.' }
if (!$WorkerId) {
    try { $WorkerId = [int]([IO.File]::ReadAllText((Join-Path $Work '.workflow.lock'))) }
    catch { throw 'The active lock cannot be read on this filesystem. Pass the setup Python process ID with -WorkerId.' }
}
$runtimeInfo = $null
while (!$runtimeInfo) {
    if (!(Get-Process -Id $workerId -ErrorAction SilentlyContinue)) { throw 'Setup exited before starting its runtime.' }
    $runtimeInfo = Get-CimInstance Win32_Process -Filter "ParentProcessId=$workerId AND Name='savagewind.exe'"
    if (!$runtimeInfo) { Start-Sleep -Milliseconds 500 }
}
$runtime = Get-Process -Id $runtimeInfo.ProcessId
$heldHandle = $runtime.Handle
$started = $runtime.StartTime.ToUniversalTime()
$observed = [DateTime]::UtcNow
$hadLibrary = Test-Path -LiteralPath (Join-Path $Work 'built\extracted\swgame.dll')
$hadCache = Test-Path -LiteralPath (Join-Path $Work 'built\cache\gamecode')
$objectCount = @(Get-ChildItem -LiteralPath (Join-Path $Work 'built\cache\gamecode') -Filter '*.o' -File -ErrorAction SilentlyContinue).Count
$runtime.WaitForExit()
$ended = $runtime.ExitTime.ToUniversalTime()
$report = [ordered]@{
    kind = 'upstream-headless-prepare'; started_utc = $started.ToString('o')
    finished_utc = $ended.ToString('o'); seconds = ($ended - $started).TotalSeconds
    exit_code = $runtime.ExitCode; game_library_at_discovery = $hadLibrary
    gamecode_cache_at_discovery = $hadCache
    gamecode_objects_at_discovery = $objectCount
    observed_utc = $observed.ToString('o'); observation_delay_seconds = ($observed - $started).TotalSeconds
    cache_observation = 'Snapshot at process discovery; an observer attached later may see work already in progress.'
    scope = 'Entire upstream headless prepare, including checks, game build, shader preparation and optional dependency fetches; companion staging and final verification excluded.'
}
$output = Join-Path $env:CODEX_TEST_RESULTS_DIR 'prepare-process.json'
$report | ConvertTo-Json | Set-Content -LiteralPath $output -Encoding UTF8
"Prepare measurement: $output"
"Seconds: $($report.seconds); exit: $($report.exit_code)"
