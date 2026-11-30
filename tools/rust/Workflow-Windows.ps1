param(
 [Parameter(Mandatory=$true)][string]$Executable,
 [Parameter(Mandatory=$true)][string]$DataRoot,
 [ValidateSet('storage','storage-refresh','channel','save-confirm','save-confirm-cancel','build-navigation','build-progress','build-home','build-select','build-update','companion-check','companion-ready','companion-available','build-nightly')][string]$Mode='storage'
)
$ErrorActionPreference='Stop'
if (!$env:CODEX_OUTPUT_DIR) {throw 'Run through the approved project launcher.'}
$picture=Join-Path $env:CODEX_OUTPUT_DIR ($Mode+'.png')
$start=New-Object Diagnostics.ProcessStartInfo
$start.FileName=$Executable
$start.UseShellExecute=$false
$page=if($Mode.StartsWith('save-confirm')){'saves'}else{'home'}
$start.Arguments='--data-dir "'+$DataRoot+'" --preview-page '+$page+' --workflow-test '+$Mode+' --capture "'+$picture+'"'
if ($Mode -in @('build-select','build-update','build-nightly')) {$start.Arguments += ' --window-size 1120x1100'}
$process=[Diagnostics.Process]::Start($start)
try {
 if (!$process.WaitForExit(90000)) {throw 'Workflow interaction check timed out.'}
 if ($process.ExitCode -ne 0) {throw 'Workflow interaction check failed.'}
 $result=Get-Content -LiteralPath ([IO.Path]::ChangeExtension($picture,'json')) -Raw -Encoding UTF8 | ConvertFrom-Json
 if ($Mode -eq 'channel') {
  if ($result.game_channel -ne 'Preview' -or !$result.release_checked -or $result.release_error) {throw 'Channel selector did not choose Preview after checking releases.'}
  $settings=Get-Content (Join-Path $DataRoot 'settings.json') -Raw -Encoding UTF8 | ConvertFrom-Json
  if ($settings.game_channel -ne 'Preview') {throw 'Selected channel was not saved.'}
 } elseif ($Mode.StartsWith('companion-')) {
  if ($Mode -eq 'companion-check' -and (!$result.companion_checked -or !$result.companion_error -or $result.release_checked)) {throw 'Header did not check Companion independently of game releases.'}
  if ($Mode -eq 'companion-ready' -and !$result.companion_confirmation) {throw 'Header update did not open native restart confirmation.'}
  if ($Mode -eq 'companion-available' -and ($result.companion_status -ne '1.0.0 update available' -or $result.companion_confirmation)) {throw 'Update availability did not remain a passive notice.'}
 } elseif ($Mode -eq 'build-nightly') {
  if ($result.game_build_type -ne 'nightly' -or $result.game_update_target -ne 'nightly' -or $result.update_confirmation.from -ne '0.7.0-beta.1-0123456789ab' -or $result.update_confirmation.to -ne 'nightly' -or $result.build_progress_running) {throw 'Build-type filtering did not select nightly and wait for native confirmation from the existing release.'}
 } elseif ($Mode.StartsWith('build-')) {
  if (@($result.home_card_sizes).Count -eq 2) {
   if ([Math]::Abs($result.home_card_sizes[0][0]-$result.home_card_sizes[1][0]) -gt 1 -or [Math]::Abs($result.home_card_sizes[0][1]-$result.home_card_sizes[1][1]) -gt 1) {throw 'Selected build and Updates cards do not match in size.'}
  }
  if ($Mode -eq 'build-navigation' -and ($result.build_navigation_checks -ne 31 -or $result.build_progress_expanded)) {throw 'Sidebar navigation did not collapse and reopen build progress.'}
  if ($Mode -eq 'build-progress' -and (!$result.build_progress_expanded -or !$result.build_progress_running)) {throw 'Running build progress did not remain expanded.'}
  if (@($result.updatable_builds).Count -ne 1 -or $result.updatable_builds[0] -ne '0.6.0-alpha.6-abcdef012345') {throw 'Update eligibility did not exclude the current release.'}
  if ($Mode -eq 'build-select') {
   if ($result.selected_build -ne '0.6.0-alpha.6-abcdef012345' -or $result.default_build -ne '0.7.0-beta.1-0123456789ab') {throw 'Build selection did not change independently of the default.'}
   $settings=Get-Content (Join-Path $DataRoot 'settings.json') -Raw -Encoding UTF8 | ConvertFrom-Json
   if ($settings.selected -ne $result.selected_build) {throw 'Build selection was not saved.'}
  } elseif ($result.selected_build -ne '0.7.0-beta.1-0123456789ab') {throw 'Build selection was changed by navigation.'}
  if ($Mode -eq 'build-update') {
   if ($result.update_confirmation.from -ne '0.6.0-alpha.6-abcdef012345' -or $result.update_confirmation.to -ne 'v0.7.0-beta.1' -or $result.build_progress_running) {throw 'Update did not wait for native confirmation of the selected target.'}
  }
 } elseif ($Mode.StartsWith('save-confirm')) {
  $expected=$Mode -eq 'save-confirm'
  if ($result.save_import_confirmation -ne $expected) {throw 'Inline save confirmation or cancellation did not respond.'}
 } else {
  $expected=if ($Mode -eq 'storage-refresh') {2} else {1}
  if ($result.storage_scan_count -ne $expected -or !$result.storage_rows) {throw 'Storage navigation caching or explicit refresh failed.'}
 }
 'Passed '+$Mode+' through actual launcher widgets.'
} finally {if (!$process.HasExited) {$process.Kill()}}
