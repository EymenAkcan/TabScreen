# Precision probe: tap and swipe through the tablet app, then measure exactly
# where the PC put the ink and whether the user's cursor came back.
param([string]$Adb = "C:\Android\sdk\platform-tools\adb.exe")
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public class P {
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr a, int x, int y, int w, int t, uint f);
  [DllImport("user32.dll")] public static extern bool GetCursorPos(out PT p);
  [StructLayout(LayoutKind.Sequential)] public struct PT { public int X; public int Y; }
}
'@

function Cursor { $p = New-Object P+PT; [P]::GetCursorPos([ref]$p) | Out-Null; "$($p.X),$($p.Y)" }

& $Adb shell am force-stop com.eymen.tabscreen | Out-Null
Start-Sleep -Milliseconds 400
& $Adb shell am start -n com.eymen.tabscreen/.DisplayActivity --es ip 127.0.0.1 --ez touch true --ez w 1280 --ez h 800 | Out-Null
Start-Sleep -Seconds 5
"monitors=$([System.Windows.Forms.SystemInformation]::MonitorCount)"

# Fresh Paint so the canvas has no ink from earlier probes.
Get-Process mspaint -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep -Milliseconds 600
Start-Process mspaint | Out-Null
Start-Sleep -Seconds 3
$paint = Get-Process mspaint | Select-Object -First 1
[P]::SetWindowPos($paint.MainWindowHandle, [IntPtr]::Zero, -1240, 300, 980, 500, 0x0004) | Out-Null
Start-Sleep -Milliseconds 700

function Grab([string]$path) {
    $bmp = New-Object System.Drawing.Bitmap 980, 500
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen(-1240, 300, 0, 0, (New-Object System.Drawing.Size 980, 500))
    $bmp.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
    $g.Dispose(); $bmp.Dispose()
}
Grab "$PSScriptRoot\probe10_before.png"
$c0 = Cursor

# tablet (700,400) must land on screen (-580,678), i.e. shot (660,378)
& $Adb shell input tap 700 400 | Out-Null
Start-Sleep -Milliseconds 700
$c1 = Cursor
Grab "$PSScriptRoot\probe10_tap.png"

# swipe (400,350) -> (900,420) = screen (-880,628) -> (-380,698)
& $Adb shell input swipe 400 350 900 420 800 | Out-Null
Start-Sleep -Milliseconds 800
$c2 = Cursor
Grab "$PSScriptRoot\probe10_drag.png"
Start-Sleep -Seconds 1
$c3 = Cursor

"cursor before: $c0"
"cursor after tap: $c1   after drag: $c2   settled: $c3"

function InkCenter([string]$path) {
    $a = [System.Drawing.Bitmap]::FromFile("$PSScriptRoot\probe10_before.png")
    $b = [System.Drawing.Bitmap]::FromFile($path)
    $minx = 99999; $maxx = -1; $miny = 99999; $maxy = -1; $sumx = 0.0; $sumy = 0.0; $n = 0
    for ($y = 90; $y -lt 495; $y++) {
        for ($x = 5; $x -lt 970; $x++) {
            $pa = $a.GetPixel($x, $y)
            $px = $b.GetPixel($x, $y)
            if ((($pa.R + $pa.G + $pa.B) -gt 600) -and ([math]::Abs($px.R - $pa.R) + [math]::Abs($px.G - $pa.G) + [math]::Abs($px.B - $pa.B) -gt 40)) {
                if ($x -lt $minx) { $minx = $x }; if ($x -gt $maxx) { $maxx = $x }
                if ($y -lt $miny) { $miny = $y }; if ($y -gt $maxy) { $maxy = $y }
                $sumx += $x; $sumy += $y; $n++
            }
        }
    }
    $a.Dispose(); $b.Dispose()
    if ($n -eq 0) { return $null }
    [pscustomobject]@{ N = $n; MinX = $minx; MaxX = $maxx; MinY = $miny; MaxY = $maxy; CX = $sumx / $n; CY = $sumy / $n }
}

$tap = InkCenter "$PSScriptRoot\probe10_tap.png"
if ($tap) {
    "tap ink: box x=$($tap.MinX)..$($tap.MaxX) y=$($tap.MinY)..$($tap.MaxY) center=$([math]::Round($tap.CX,1)),$([math]::Round($tap.CY,1))  pixels=$($tap.N)"
    "  expected center 660,378  -> dx=$([math]::Round($tap.CX - 660,1)) dy=$([math]::Round($tap.CY - 378,1))"
} else { "tap ink: none" }

$drag = InkCenter "$PSScriptRoot\probe10_drag.png"
if ($drag) {
    "drag ink: box x=$($drag.MinX)..$($drag.MaxX) y=$($drag.MinY)..$($drag.MaxY)  pixels=$($drag.N)"
    "  expected box 360..860 x 328..398 -> dx=$($drag.MinX - 360)/$($drag.MaxX - 860) dy=$($drag.MinY - 328)/$($drag.MaxY - 398)"
} else { "drag ink: none" }
