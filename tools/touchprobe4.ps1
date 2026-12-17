# Fourth probe: system facts and a few more injection variants.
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
public static class TP4 {
    [DllImport("user32.dll", SetLastError = true)]
    public static extern bool InitializeTouchInjection(uint max, uint mode);
    [DllImport("user32.dll", SetLastError = true)]
    public static extern bool InjectTouchInput(uint count, [In] POINTER_TOUCH_INFO[] contacts);
    [DllImport("user32.dll")]
    public static extern int GetSystemMetrics(int index);
    [DllImport("user32.dll")]
    public static extern bool SetCursorPos(int x, int y);
}
'@
Add-Type -TypeDefinition $src

"SM_MAXIMUMTOUCHES=" + [TP4]::GetSystemMetrics(95)
"SM_DIGITIZER=" + [TP4]::GetSystemMetrics(94)
"SM_MOUSEPRESENT=" + [TP4]::GetSystemMetrics(19)
"SM_XVIRTUALSCREEN=" + [TP4]::GetSystemMetrics(76) + " y=" + [TP4]::GetSystemMetrics(77) + " w=" + [TP4]::GetSystemMetrics(78) + " h=" + [TP4]::GetSystemMetrics(79)
"SetCursorPos=" + [TP4]::SetCursorPos(600, 400)
"os=" + [Environment]::OSVersion.VersionString

foreach ($mode in 1, 3) {
    "init mode=$mode -> " + [TP4]::InitializeTouchInjection(10, $mode)
}

$flags = 0x2 -bor 0x4 -bor 0x10000
$X = 600; $Y = 400

# plain: no contact area, no pressure, no masks
$ti = New-Object POINTER_TOUCH_INFO
$ti.pointerInfo.pointerType = 2
$ti.pointerInfo.pointerId = 0
$ti.pointerInfo.pointerFlags = $flags
$ti.pointerInfo.ptPixelLocation = New-Object TPOINT
$ti.pointerInfo.ptPixelLocation.X = $X
$ti.pointerInfo.ptPixelLocation.Y = $Y
$ti.pointerInfo.ptPixelLocationRaw = $ti.pointerInfo.ptPixelLocation
$ti.pointerInfo.historyCount = 1
$arr = New-Object 'POINTER_TOUCH_INFO[]' 1
$arr[0] = $ti
"plain down=" + [TP4]::InjectTouchInput(1, $arr) + " err=" + [Runtime.InteropServices.Marshal]::GetLastWin32Error()

# contact area only
$ti2 = $ti
$ti2.touchMask = 1
$ti2.rcContact = New-Object TRECT
$ti2.rcContact.Left = $X - 5
$ti2.rcContact.Top = $Y - 5
$ti2.rcContact.Right = $X + 5
$ti2.rcContact.Bottom = $Y + 5
$ti2.rcContactRaw = $ti2.rcContact
$arr[0] = $ti2
"area down=" + [TP4]::InjectTouchInput(1, $arr) + " err=" + [Runtime.InteropServices.Marshal]::GetLastWin32Error()

# two contacts
$ti3 = $ti2
$ti3.pointerInfo.pointerId = 1
$arr2 = New-Object 'POINTER_TOUCH_INFO[]' 2
$arr[0] = $ti2
$arr2[0] = $ti2
$arr2[1] = $ti3
"two down=" + [TP4]::InjectTouchInput(2, $arr2) + " err=" + [Runtime.InteropServices.Marshal]::GetLastWin32Error()
