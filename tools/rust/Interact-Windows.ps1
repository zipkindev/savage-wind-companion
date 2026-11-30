param([Parameter(Mandatory=$true)][string]$Executable,[Parameter(Mandatory=$true)][string]$DataRoot)
$ErrorActionPreference='Stop'
if (!$env:CODEX_TEST_RESULTS_DIR) {throw 'Run through the approved project launcher.'}
$report=Join-Path $env:CODEX_TEST_RESULTS_DIR 'interaction.json'
$picture=Join-Path $env:CODEX_OUTPUT_DIR 'interaction.png'
$start=New-Object Diagnostics.ProcessStartInfo
$start.FileName=$Executable;$start.UseShellExecute=$false
$start.Arguments='--data-dir "'+$DataRoot+'" --preview-page home --interaction-test --capture "'+$picture+'" --smoke-report "'+$report+'"'
$process=[Diagnostics.Process]::Start($start)
try {
 if(!$process.WaitForExit(30000)){throw 'Interaction check timed out.'}
 $result=Get-Content -LiteralPath $report -Raw | ConvertFrom-Json
 if($process.ExitCode -ne 0 -or !$result.completed -or $result.visited -ne 31){throw ('Navigation or Add build did not respond; visited mask '+$result.visited)}
 'Actual navigation widgets and Add build opened all five pages through pointer input. Framebuffer and page-visit evidence retained.'
} finally {if(!$process.HasExited){$process.Kill()}}
