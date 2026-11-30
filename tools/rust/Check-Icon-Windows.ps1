param([Parameter(Mandatory=$true)][string]$Executable)
$ErrorActionPreference='Stop'
if (!$env:CODEX_BUILD_DIR -or !$env:CODEX_TEST_RESULTS_DIR) {
    throw 'Run this development check through the approved project launcher.'
}
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class CompanionIconCheck {
 [DllImport("shell32.dll", CharSet=CharSet.Unicode)] public static extern uint ExtractIconEx(string path, int index, [Out] IntPtr[] large, [Out] IntPtr[] small, uint count);
 [DllImport("user32.dll")] public static extern bool DestroyIcon(IntPtr icon);
 [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr window, uint message, IntPtr wparam, IntPtr lparam);
}
'@
[IntPtr[]]$large=@([IntPtr]::Zero)
[IntPtr[]]$small=@([IntPtr]::Zero)
try {
    $count=[CompanionIconCheck]::ExtractIconEx($Executable,0,$large,$small,1)
    if($count -lt 1 -or $count -gt 2 -or $large[0] -eq [IntPtr]::Zero -or $small[0] -eq [IntPtr]::Zero) {
        throw ('Windows could not extract both application icon sizes (count='+$count+', large='+$large[0]+', small='+$small[0]+').')
    }
} finally {
    foreach($icon in @($large[0],$small[0])) {
        if($icon -ne [IntPtr]::Zero){[void][CompanionIconCheck]::DestroyIcon($icon)}
    }
}
$data=Join-Path $env:CODEX_BUILD_DIR ('icon-check-'+[guid]::NewGuid().ToString('N'))
$start=New-Object Diagnostics.ProcessStartInfo
$start.FileName=$Executable
$start.UseShellExecute=$false
$start.Arguments='--data-dir "'+$data+'" --preview-page home'
$process=[Diagnostics.Process]::Start($start)
try {
    $deadline=[DateTime]::UtcNow.AddSeconds(15)
    while(!$process.HasExited -and !$process.MainWindowHandle -and [DateTime]::UtcNow -lt $deadline){
        Start-Sleep -Milliseconds 100
        $process.Refresh()
    }
    if(!$process.MainWindowHandle){throw 'Launcher did not open its window.'}
    # WM_GETICON: big/task-switcher and small/title-bar images.
    foreach($size in @(0,1)) {
        do {
            $process.Refresh()
            $icon=[CompanionIconCheck]::SendMessage($process.MainWindowHandle,0x7F,[IntPtr]$size,[IntPtr]::Zero)
            if($icon -ne [IntPtr]::Zero){break}
            Start-Sleep -Milliseconds 100
        } while(!$process.HasExited -and [DateTime]::UtcNow -lt $deadline)
        if($icon -eq [IntPtr]::Zero){throw ('Launcher window is missing application icon size '+$size+'.')}
    }
    [void]$process.CloseMainWindow()
    if(!$process.WaitForExit(15000) -or $process.ExitCode -ne 0){throw 'Icon check launcher did not close normally.'}
} finally {
    if(!$process.HasExited){$process.Kill()}
}
@{executable_icons=$true;window_icons=$true}|ConvertTo-Json|Set-Content (Join-Path $env:CODEX_TEST_RESULTS_DIR 'application-icon.json') -Encoding UTF8
'Windows extracted the executable icons and the launcher supplied both window icon sizes.'
