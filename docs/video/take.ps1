param([string]$Name, [int]$Seconds, [string]$App)
# One take: hide the Claude window, record the whole screen for $Seconds, start the app, restore.
Add-Type @'
using System; using System.Runtime.InteropServices;
public class WinT { [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int c); [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h); }
'@
$out = $PSScriptRoot
$ff = "C:\Users\ASUS\AppData\Local\Microsoft\WinGet\Packages\Gyan.FFmpeg_Microsoft.Winget.Source_8wekyb3d8bbwe\ffmpeg-9.1-full_build\bin\ffmpeg.exe"
$claude = (Get-Process claude | Where-Object { $_.MainWindowTitle -eq 'Claude' } | Select-Object -First 1).MainWindowHandle
[WinT]::ShowWindow($claude, 6) | Out-Null
$rec = Start-Process $ff -ArgumentList '-y','-f','gdigrab','-framerate','30','-t',"$Seconds",'-i','desktop','-c:v','libx264','-preset','ultrafast','-pix_fmt','yuv420p',"$out\$Name.mp4" -PassThru -WindowStyle Hidden
Start-Sleep 1
$t0 = Get-Date
if ($App -eq 'cuba') {
    Remove-Item "$env:LOCALAPPDATA\Cuba\autosave.cuba" -ErrorAction SilentlyContinue
    $p = Start-Process "C:\Users\ASUS\Desktop\cuba-pro\studio\target\fast\cuba.exe" -ArgumentList 'play','"C:\Users\ASUS\Desktop\cuba-pro\tests\showcase\v16.cuba.json"','--cold' -PassThru
    for ($i = 0; $i -lt 40; $i++) { Start-Sleep -Milliseconds 50; $p.Refresh(); if ($p.MainWindowHandle -ne 0) { break } }
    $h = $p.MainWindowHandle
} else {
    $h = (Get-Process solidcraft | Where-Object { $_.MainWindowHandle -ne 0 } | Select-Object -First 1).MainWindowHandle
}
[WinT]::ShowWindow($h, 3) | Out-Null; [WinT]::SetForegroundWindow($h) | Out-Null
"started $($t0.ToString('HH:mm:ss.fff'))"
if ($App -eq 'cuba') { $rec.WaitForExit(($Seconds + 10) * 1000) | Out-Null; [WinT]::ShowWindow($claude, 9) | Out-Null }
