# Motion generator for latency tests.
#
# Slides a real Paint window 1 px per tick across the virtual screen. A WinForms
# form created with Show() (no message loop) never actually appears, and a static
# window only presents a frame once, so DWM has to be forced to composite: a real
# window that keeps moving does that.
param([int]$Seconds = 20, [int]$X = -1240, [int]$Y = 300)
Add-Type -TypeDefinition 'using System;using System.Runtime.InteropServices;public class MV{[DllImport("user32.dll")]public static extern bool SetWindowPos(IntPtr h,IntPtr a,int x,int y,int w,int t,uint f);}'

$started = $false
$p = Get-Process mspaint -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not $p) {
    Start-Process mspaint | Out-Null
    Start-Sleep -Seconds 2
    $p = Get-Process mspaint | Select-Object -First 1
    $started = $true
}
$h = $p.MainWindowHandle
# Size it to the virtual screen, not the primary one: without this the window is
# born on the primary display and never enters the stream.
[MV]::SetWindowPos($h, [IntPtr]::Zero, $X, $Y, 900, 520, 0x0004) | Out-Null

$sw = [System.Diagnostics.Stopwatch]::StartNew()
$i = 0
while ($sw.Elapsed.TotalSeconds -lt $Seconds) {
    $i++
    [MV]::SetWindowPos($h, [IntPtr]::Zero, ($X + ($i % 40)), $Y, 0, 0, 0x0005) | Out-Null
    Start-Sleep -Milliseconds 15
}

if ($started) { $p.CloseMainWindow() | Out-Null }
"bitti $i kare"
