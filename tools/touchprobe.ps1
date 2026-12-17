# Probe InjectTouchInput argument combinations to find why E_INVALIDARG.
param([int]$X = -880, [int]$Y = 578)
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
public static class TP {
    [DllImport("user32.dll", SetLastError = true)]
    public static extern bool InitializeTouchInjection(uint max, uint mode);
    [DllImport("user32.dll", SetLastError = true)]
    public static extern bool InjectTouchInput(uint count, [In] POINTER_TOUCH_INFO[] contacts);
}
'@
Add-Type -TypeDefinition $src

$PT_TOUCH = 2
$INRANGE = 0x2
$INCONTACT = 0x4
$PRIMARY = 0x2000
$DOWN = 0x10000
$UP = 0x40000

"init=" + [TP]::InitializeTouchInjection(2, 1)

function New-Touch([int]$x, [int]$y, [uint32]$flags, [uint32]$hist, [bool]$contact, [bool]$primary) {
    $ti = New-Object POINTER_TOUCH_INFO
    $ti.pointerInfo.pointerType = $PT_TOUCH
    $ti.pointerInfo.pointerId = 0
    $ti.pointerInfo.frameId = 0
    $ti.pointerInfo.pointerFlags = $flags
    if ($primary) { $ti.pointerInfo.pointerFlags = $ti.pointerInfo.pointerFlags -bor $PRIMARY }
    $ti.pointerInfo.ptPixelLocation = New-Object TPOINT
    $ti.pointerInfo.ptPixelLocation.X = $x
    $ti.pointerInfo.ptPixelLocation.Y = $y
    $ti.pointerInfo.ptPixelLocationRaw = $ti.pointerInfo.ptPixelLocation
    $ti.pointerInfo.historyCount = $hist
    $ti.touchMask = 1
    $ti.pressure = 512
    if ($contact) {
        $ti.rcContact = New-Object TRECT
        $ti.rcContact.Left = $x - 4
        $ti.rcContact.Top = $y - 4
        $ti.rcContact.Right = $x + 4
        $ti.rcContact.Bottom = $y + 4
        $ti.rcContactRaw = $ti.rcContact
    }
    return $ti
}

$cases = @(
    @{ n = "hist1 contact primary";  h = 1; c = $true;  p = $true },
    @{ n = "hist0 contact primary";  h = 0; c = $true;  p = $true },
    @{ n = "hist1 contact noprim";   h = 1; c = $true;  p = $false },
    @{ n = "hist1 nocontact primary";h = 1; c = $false; p = $true },
    @{ n = "hist0 nocontact primary";h = 0; c = $false; p = $true }
)

foreach ($k in $cases) {
    $arr = New-Object 'POINTER_TOUCH_INFO[]' 1
    $arr[0] = New-Touch $X $Y ($DOWN -bor $INRANGE -bor $INCONTACT) $k.h $k.c $k.p
    $ok = [TP]::InjectTouchInput(1, $arr)
    $err = [Runtime.InteropServices.Marshal]::GetLastWin32Error()
    "$($k.n): down=$ok err=$err"
    if ($ok) {
        $up = New-Object 'POINTER_TOUCH_INFO[]' 1
        $up[0] = New-Touch $X $Y $UP $k.h $k.c $k.p
        $ok2 = [TP]::InjectTouchInput(1, $up)
        "   up=$ok2 err=$([Runtime.InteropServices.Marshal]::GetLastWin32Error())"
    }
}
