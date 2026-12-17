# Second probe: vary coordinates, masks, pointer ids and session facts.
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
public static class TP2 {
    [DllImport("user32.dll", SetLastError = true)]
    public static extern bool InitializeTouchInjection(uint max, uint mode);
    [DllImport("user32.dll", SetLastError = true)]
    public static extern bool InjectTouchInput(uint count, [In] POINTER_TOUCH_INFO[] contacts);
}
'@
Add-Type -TypeDefinition $src

"session=$env:SESSIONNAME ts=" + [System.Windows.Forms.SystemInformation]::TerminalServerSession
"screen=" + ([System.Windows.Forms.Screen]::PrimaryScreen.Bounds) + " virtual=" + [System.Windows.Forms.SystemInformation]::VirtualScreen

$INRANGE = 0x2; $INCONTACT = 0x4; $PRIMARY = 0x2000; $DOWN = 0x10000; $UP = 0x40000
"init=" + [TP2]::InitializeTouchInjection(2, 1)

function TryTouch([int]$id, [int]$x, [int]$y, [uint32]$mask, [uint32]$pressure, [uint32]$hist, [bool]$primary) {
    $ti = New-Object POINTER_TOUCH_INFO
    $ti.pointerInfo.pointerType = 2
    $ti.pointerInfo.pointerId = $id
    $ti.pointerInfo.frameId = 0
    $ti.pointerInfo.pointerFlags = $DOWN -bor $INRANGE -bor $INCONTACT
    if ($primary) { $ti.pointerInfo.pointerFlags = $ti.pointerInfo.pointerFlags -bor $PRIMARY }
    $ti.pointerInfo.ptPixelLocation = New-Object TPOINT
    $ti.pointerInfo.ptPixelLocation.X = $x
    $ti.pointerInfo.ptPixelLocation.Y = $y
    $ti.pointerInfo.ptPixelLocationRaw = $ti.pointerInfo.ptPixelLocation
    $ti.pointerInfo.historyCount = $hist
    $ti.touchMask = $mask
    $ti.pressure = $pressure
    if ($mask -ne 0) {
        $ti.rcContact = New-Object TRECT
        $ti.rcContact.Left = $x - 4
        $ti.rcContact.Top = $y - 4
        $ti.rcContact.Right = $x + 4
        $ti.rcContact.Bottom = $y + 4
        $ti.rcContactRaw = $ti.rcContact
    }
    $arr = New-Object 'POINTER_TOUCH_INFO[]' 1
    $arr[0] = $ti
    $ok = [TP2]::InjectTouchInput(1, $arr)
    $err = [Runtime.InteropServices.Marshal]::GetLastWin32Error()
    $line = "id=$id xy=$x,$y mask=$mask p=$pressure hist=$hist prim=$primary -> $ok err=$err"
    if ($ok) {
        $up = New-Object 'POINTER_TOUCH_INFO[]' 1
        $ti.pointerInfo.pointerFlags = $UP
        $up[0] = $ti
        $ok2 = [TP2]::InjectTouchInput(1, $up)
        $line += " (up=$ok2)"
    }
    $line
}

TryTouch 0 500 500 1 512 1 $true
TryTouch 1 500 500 1 512 1 $true
TryTouch 2 500 500 1 512 0 $false
TryTouch 3 500 500 0 0 0 $false
TryTouch 4 -880 578 1 512 1 $true
TryTouch 5 500 500 5 512 1 $true
TryTouch 6 500 500 1 0 1 $true
