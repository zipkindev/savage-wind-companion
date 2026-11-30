param()
$ErrorActionPreference = 'Stop'
if (!$env:CODEX_BUILD_DIR) { throw 'Run this development check through the approved project launcher.' }
$base = Join-Path $env:CODEX_BUILD_DIR ('launcher update test '+[char]0x6E2C+[char]0xE9)
foreach ($failure in @('none','source','copy')) {
    $fail = $failure -ne 'none'
    $root = Join-Path $base $failure
    $source = Join-Path $root 'staged'
    $destination = Join-Path $root 'installed'
    [void][IO.Directory]::CreateDirectory($source)
    [void][IO.Directory]::CreateDirectory((Join-Path $destination 'companion-data'))
    $name = 'Savage Wind Companion.exe'
    [IO.File]::WriteAllText((Join-Path $source $name),'synthetic new launcher')
    [IO.File]::WriteAllText((Join-Path $destination $name),'synthetic previous launcher')
    [IO.File]::WriteAllText((Join-Path $destination 'companion-data\settings.json'),'private synthetic settings')
    [IO.File]::WriteAllText((Join-Path $source 'LICENSE'),'synthetic license')
    [IO.File]::WriteAllText((Join-Path $source 'launcher-package.json'),'new package metadata')
    [IO.File]::WriteAllText((Join-Path $destination 'launcher-package.json'),'previous package metadata')
    $hash = (Get-FileHash -LiteralPath (Join-Path $source $name) -Algorithm SHA256).Hash
    $license = (Get-FileHash -LiteralPath (Join-Path $source 'LICENSE') -Algorithm SHA256).Hash
    if ($failure -eq 'source') { $license = '0' * 64 }
    $files = [ordered]@{}
    $files[$name] = @(22,$hash)
    $files['launcher-package.json']=@(20,(Get-FileHash -LiteralPath (Join-Path $source 'launcher-package.json')).Hash)
    $files['LICENSE'] = @(17,$license)
    $job = @{ parent=2147483647; source=$source; destination=$destination; files=$files }
    $config = Join-Path $root 'apply.json'
    # Match Rust's BOM-free UTF-8 configuration, including non-ASCII locations.
    [IO.File]::WriteAllText($config, ($job | ConvertTo-Json -Depth 8))
    $failed = $false
    if ($failure -eq 'copy') {
        function Copy-Item {
            param([string]$LiteralPath,[string]$Destination)
            Microsoft.PowerShell.Management\Copy-Item -LiteralPath $LiteralPath -Destination $Destination
            if ([IO.Path]::GetFileName($Destination) -eq 'LICENSE') {
                [IO.File]::WriteAllText($Destination,'synthetic corrupted transfer')
            }
        }
    }
    try { & (Join-Path $PSScriptRoot 'Apply-Update.ps1') -Config $config -DoNotRestart }
    catch { $failed=$true }
    finally { if ($failure -eq 'copy') { Remove-Item Function:\Copy-Item } }
    if ($failed -ne $fail) { throw 'Unexpected updater result.' }
    $expected = if ($fail) { 'synthetic previous launcher' } else { 'synthetic new launcher' }
    if ([IO.File]::ReadAllText((Join-Path $destination $name)) -ne $expected) { throw 'Launcher replacement or rollback failed.' }
    if (!$fail -and [IO.File]::ReadAllText((Join-Path $source ('previous-launcher\'+$name))) -ne 'synthetic previous launcher') { throw 'Previous launcher was not retained.' }
    if ([IO.File]::ReadAllText((Join-Path $destination 'companion-data\settings.json')) -ne 'private synthetic settings') { throw 'Application data was changed.' }
    $expectedMetadata=if($fail){'previous package metadata'}else{'new package metadata'}
    if([IO.File]::ReadAllText((Join-Path $destination 'launcher-package.json')) -ne $expectedMetadata){throw 'Package metadata replacement or rollback failed.'}
}
'Unicode-path launcher replacement, failed-update rollback and application-data preservation passed.'
