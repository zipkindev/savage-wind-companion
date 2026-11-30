param([Parameter(Mandatory=$true)][string]$Executable,[Parameter(Mandatory=$true)][string]$DataRoot,[string]$Page='home',
 [int]$Width=1120,[int]$Height=760,[int]$ResizeWidth=0,[int]$ResizeHeight=0)
$ErrorActionPreference='Stop'
if (!$env:CODEX_OUTPUT_DIR) {throw 'Run through the approved project launcher.'}
$suffix=if($ResizeWidth){'-resized-'+$ResizeWidth+'x'+$ResizeHeight}else{'-'+$Width+'x'+$Height}
$path=Join-Path $env:CODEX_OUTPUT_DIR ($Page+$suffix+'.png')
$start=New-Object System.Diagnostics.ProcessStartInfo
$start.FileName=$Executable
$start.UseShellExecute=$false
$start.Arguments='--data-dir "'+$DataRoot+'" --preview-page '+$Page+' --window-size '+$Width+'x'+$Height+' --capture "'+$path+'"'
$process=[Diagnostics.Process]::Start($start)
try {
 if($ResizeWidth -gt 0 -and $ResizeHeight -gt 0) {
  if(-not ('CompanionResize' -as [type])) {
   Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class CompanionResize {
 [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left,Top,Right,Bottom; }
 [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
 [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, out RECT r);
 [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x,int y,int w,int height,uint flags);
}
'@
  }
  $deadline=[DateTime]::UtcNow.AddSeconds(10)
  while(!$process.HasExited -and $process.MainWindowHandle -eq [IntPtr]::Zero -and [DateTime]::UtcNow -lt $deadline) {Start-Sleep -Milliseconds 50;$process.Refresh()}
  Start-Sleep -Milliseconds 900
  $process.Refresh()
  $outer=New-Object CompanionResize+RECT;$client=New-Object CompanionResize+RECT
  if(!$process.MainWindowHandle -or ![CompanionResize]::GetWindowRect($process.MainWindowHandle,[ref]$outer) -or ![CompanionResize]::GetClientRect($process.MainWindowHandle,[ref]$client)){throw 'Cannot measure the launcher window.'}
  $chromeW=($outer.Right-$outer.Left)-$client.Right
  $chromeH=($outer.Bottom-$outer.Top)-$client.Bottom
  if(![CompanionResize]::SetWindowPos($process.MainWindowHandle,[IntPtr]::Zero,0,0,($ResizeWidth+$chromeW),($ResizeHeight+$chromeH),0x16)){throw 'Window resize failed.'}
 }
 if (!$process.WaitForExit(30000)) {throw 'Launcher framebuffer capture timed out.'}
 if ($process.ExitCode -ne 0 -or !(Test-Path -LiteralPath $path -PathType Leaf)) {throw 'Launcher did not produce its framebuffer capture.'}
 Add-Type -AssemblyName System.Drawing
 $picture=[Drawing.Image]::FromFile($path)
 try {
  $expectedW=if($ResizeWidth){$ResizeWidth}else{$Width}
  $expectedH=if($ResizeHeight){$ResizeHeight}else{$Height}
  if($picture.Width -ne $expectedW -or $picture.Height -ne $expectedH){throw ('Unexpected framebuffer size: '+$picture.Width+'x'+$picture.Height)}
 } finally {$picture.Dispose()}
 'Captured '+$Page+' at '+$expectedW+'x'+$expectedH+' from the launcher framebuffer.'
} finally {
 if (!$process.HasExited) {$process.Kill()}
}
