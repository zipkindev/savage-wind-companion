param([Parameter(Mandatory=$true)][string]$Executable,[Parameter(Mandatory=$true)][string]$DataRoot,[switch]$Offline)
$ErrorActionPreference='Stop'
if(!$env:CODEX_TEST_RESULTS_DIR -or !$env:CODEX_OUTPUT_DIR){throw 'Run through the approved project launcher.'}
$name=if($Offline){'update-check-offline'}else{'update-check'}
$picture=Join-Path $env:CODEX_OUTPUT_DIR ($name+'.png')
$report=[IO.Path]::ChangeExtension($picture,'json')
$start=New-Object Diagnostics.ProcessStartInfo
$start.FileName=$Executable
$start.UseShellExecute=$false
$start.Arguments='--data-dir "'+$DataRoot+'" --preview-page home --update-check-test --capture "'+$picture+'"'
if($Offline){
 foreach($key in @('HTTP_PROXY','HTTPS_PROXY','ALL_PROXY')){$start.EnvironmentVariables[$key]='http://127.0.0.1:1'}
 $start.EnvironmentVariables['NO_PROXY']=''
}
$process=[Diagnostics.Process]::Start($start)
try {
 if(!$process.WaitForExit(60000)){throw 'Update-check interaction timed out.'}
 if($process.ExitCode -ne 0 -or !(Test-Path -LiteralPath $report)){throw 'Update-check evidence is missing.'}
 $result=Get-Content -LiteralPath $report -Raw -Encoding UTF8|ConvertFrom-Json
 if(!$result.release_checked -or $result.release_pending -or !$result.game_update_result){throw 'The update button did not produce a completed response.'}
 if($Offline -and !$result.release_error){throw 'The unavailable network did not produce a visible error.'}
 if(!$Offline -and $result.release_error){throw 'The live release check failed; inspect the retained result.'}
 Copy-Item -LiteralPath $report -Destination (Join-Path $env:CODEX_TEST_RESULTS_DIR ($name+'.json'))
 'Update button produced a visible result: '+$result.game_update_result
}finally{if(!$process.HasExited){$process.Kill()}}
