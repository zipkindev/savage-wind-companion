param([Parameter(Mandatory=$true)][string]$Executable,[Parameter(Mandatory=$true)][string]$Shortcut)
$ErrorActionPreference='Stop'
if (Test-Path -LiteralPath $Shortcut) { throw 'Existing shortcut preserved.' }
$shell=New-Object -ComObject WScript.Shell
$link=$shell.CreateShortcut($Shortcut)
$link.TargetPath=$Executable
$link.WorkingDirectory=[IO.Path]::GetDirectoryName($Executable)
$link.IconLocation=$Executable+',0'
$link.Save()
