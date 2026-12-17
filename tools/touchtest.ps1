# Touch end-to-end test: sends real swipes/taps through the tablet app and
# checks that the PC received them (Paint gets ink, no stuck button).
param([string]$Adb = "C:\Android\sdk\platform-tools\adb.exe")
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public class T {
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr a, int x, int y, int w, int t, uint f);
  [DllImport("user32.dll")] public static extern short GetAsyncKeyState(int k);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern int GetWindowTextW(IntPtr h, System.Text.StringBuilder s, int n);
}
'@

# Restart the app in touch mode.
& $Adb shell am force-stop com.eymen.tabscreen | Out-Null
Start-Sleep -Milliseconds 300
& $Adb shell am start -n com.eymen.tabscreen/.DisplayActivity --es ip 127.0.0.1 --ez touch true | Out-Null
Start-Sleep -Seconds 5
"monitors=$([System.Windows.Forms.SystemInformation]::MonitorCount)"

# Paint on the virtual screen, plain white canvas.
$p = Get-Process mspaint -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not $p) { Start-Process mspaint | Out-Null; Start-Sleep -Seconds 3; $p = Get-Process mspaint | Select-Object -First 1 }
$h = $p.MainWindowHandle
[T]::SetWindowPos($h, [IntPtr]::Zero, -1240, 300, 980, 500, 0x0004) | Out-Null
[T]::SetWindowPos($h, [IntPtr]::Zero, 0, 0, 0, 0, 0x0003) | Out-Null  # SWP_NOMOVE|SWP_NOSIZE|SWP_NOZORDER|SHOW
Start-Sleep -Milliseconds 600
$sb = New-Object System.Text.StringBuilder 256
[T]::GetWindowTextW([T]::GetForegroundWindow(), $sb, 256) | Out-Null
"foreground before: $($sb.ToString())"

function Grab([int]$x, [int]$y, [int]$w, [int]$hh, [string]$path) {
    $bmp = New-Object System.Drawing.Bitmap $w, $hh
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($x, $y, 0, 0, (New-Object System.Drawing.Size $w, $hh))
    $bmp.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
    $g.Dispose(); $bmp.Dispose()
}

Grab -1240 300 980 500 "touch_before.png"

# Tablet coords map 1:1 onto the virtual screen: PC = (x - 1280, y + 278).
# Swipe inside the Paint canvas.
& $Adb shell input swipe 300 500 700 700 900 | Out-Null
Start-Sleep -Milliseconds 400
& $Adb shell input swipe 700 300 350 620 900 | Out-Null
Start-Sleep -Milliseconds 400
& $Adb shell input tap 500 450 | Out-Null
Start-Sleep -Milliseconds 800

Grab -1240 300 980 500 "touch_after.png"

$sb.Clear() | Out-Null
[T]::GetWindowTextW([T]::GetForegroundWindow(), $sb, 256) | Out-Null
"foreground after: $($sb.ToString())"
"left button still down: $((([T]::GetAsyncKeyState(0x01) -band 0x8000) -ne 0))"

# Count dark pixels inside the canvas area (Paint white background).
$a = [System.Drawing.Bitmap]::FromFile((Resolve-Path touch_before.png))
$b = [System.Drawing.Bitmap]::FromFile((Resolve-Path touch_after.png))
$dark = 0
for ($y = 60; $y -lt 480; $y += 3) {
  for ($x = 20; $x -lt 960; $x += 3) {
    $pb = $b.GetPixel($x, $y); $pa = $a.GetPixel($x, $y)
    if (($pb.R + $pb.G + $pb.B) -lt 200 -and ($pa.R + $pa.G + $pa.B) -gt 500) { $dark++ }
  }
}
"new dark pixels: $dark"
$a.Dispose(); $b.Dispose()
