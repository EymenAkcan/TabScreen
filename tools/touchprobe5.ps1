# Fifth probe: hwndTarget, POINTER_FLAG_NEW, pen vs touch, and a window at the point.
$src = @'
using System;
using System.Runtime.InteropServices;

[StructLayout(LayoutKind.Sequential)]
public struct TPOINT { public int X; public int Y; }
[StructLayout(LayoutKind.Sequential)]
public struct TRECT { public int Left; public int Top; public int Right; public int Bottom; }
[StructLayout(LayoutKind.Sequential)]
public struct POINTER_INFO {
    public int pointerType;
    public uint pointerId;
    public uint frameId;
    public uint pointerFlags;
    public IntPtr sourceDevice;
    public IntPtr hwndTarget;
    public TPOINT ptPixelLocation;
    public TPOINT ptHimetricLocation;
    public TPOINT ptPixelLocationRaw;
    public TPOINT ptHimetricLocationRaw;
    public uint dwTime;
    public uint historyCount;
    public int InputData;
    public uint dwKeyStates;
    public ulong PerformanceCount;
    public int ButtonChangeType;
}
[StructLayout(LayoutKind.Sequential)]
public struct POINTER_TOUCH_INFO {
    public POINTER_INFO pointerInfo;
    public uint touchFlags;
    public uint touchMask;
    public TRECT rcContact;
    public TRECT rcContactRaw;
    public uint orientation;
    public uint pressure;
}
public static class TP5 {
    [DllImport("user32.dll", SetLastError = true)]
    public static extern bool InitializeTouchInjection(uint max, uint mode);
    [DllImport("user32.dll", SetLastError = true)]
    public static extern bool InjectTouchInput(uint count, [In] POINTER_TOUCH_INFO[] contacts);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)]
    public static extern IntPtr FindWindow(string cls, string title);
    [DllImport("user32.dll")]
    public static extern IntPtr WindowFromPoint(TPOINT p);
}
'@
Add-Type -TypeDefinition $src

$tray = [TP5]::FindWindow("Shell_TrayWnd", $null)
"tray=" + $tray
$p = New-Object TPOINT
$p.X = -1100; $p.Y = 400
$hw = [TP5]::WindowFromPoint($p)
"hwnd at -1100,400 = $hw"
"init=" + [TP5]::InitializeTouchInjection(10, 3)

function Probe([string]$label, [int]$id, [uint32]$flags, [IntPtr]$target, [int]$x, [int]$y) {
    $ti = New-Object POINTER_TOUCH_INFO
    $ti.pointerInfo.pointerType = 2
    $ti.pointerInfo.pointerId = $id
    $ti.pointerInfo.pointerFlags = $flags
    $ti.pointerInfo.hwndTarget = $target
    $ti.pointerInfo.ptPixelLocation = New-Object TPOINT
    $ti.pointerInfo.ptPixelLocation.X = $x
    $ti.pointerInfo.ptPixelLocation.Y = $y
    $ti.pointerInfo.ptPixelLocationRaw = $ti.pointerInfo.ptPixelLocation
    $ti.pointerInfo.historyCount = 1
    $ti.touchMask = 1
    $ti.pressure = 512
    $ti.rcContact = New-Object TRECT
    $ti.rcContact.Left = $x - 4
    $ti.rcContact.Top = $y - 4
    $ti.rcContact.Right = $x + 4
    $ti.rcContact.Bottom = $y + 4
    $ti.rcContactRaw = $ti.rcContact
    $arr = New-Object 'POINTER_TOUCH_INFO[]' 1
    $arr[0] = $ti
    $ok = [TP5]::InjectTouchInput(1, $arr)
    "$label -> $ok err=$([Runtime.InteropServices.Marshal]::GetLastWin32Error())"
}

$down = 0x2 -bor 0x4 -bor 0x10000
$downNew = $down -bor 0x1
Probe "id0 plain" 0 $down ([IntPtr]::Zero) 600 400
Probe "id1 tray target" 1 $down $tray 600 400
Probe "id2 new flag" 2 $downNew ([IntPtr]::Zero) 600 400
Probe "id3 window target" 3 $down $hw (-1100) 400
Probe "id4 pen type" 4 $down ([IntPtr]::Zero) 600 400
