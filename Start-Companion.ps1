param(
    [Parameter(Mandatory=$true)][string]$Python,
    [string]$Config,
    [ValidateSet('gui','setup','inspect','about')][string]$Command = 'gui'
)
$ErrorActionPreference = 'Stop'
if (!(Test-Path -LiteralPath $Python)) { throw 'Select a Python 3.12+ executable with tkinter and cryptography.' }
$entry = Join-Path $PSScriptRoot 'tools\start.py'
$arguments = @($entry, $Command)
if ($Config) { $arguments += @('--config', $Config) }
& $Python @arguments
exit $LASTEXITCODE
