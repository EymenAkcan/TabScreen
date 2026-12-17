# Seventh probe: newer InjectSyntheticPointerInput API.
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
[StructLayout(LayoutKind.Sequential)]
public struct POINTER_TYPE_INFO {
    public int type;
    public POINTER_TOUCH_INFO touchInfo;
}
public static class TP7 {
    [DllImport("user32.dll", SetLastError = true)]
    public static extern IntPtr CreateSyntheticPointerDevice(int pointerType, uint maxCount, int mode);
    [DllImport("user32.dll", SetLastError = true)]
    public static extern bool InjectSyntheticPointerInput(IntPtr device, [In] POINTER_TYPE_INFO[] info, uint count);
    [DllImport("user32.dll")]
    public static extern void DestroySyntheticPointerDevice(IntPtr device);
    public static int SizeTypeInfo() { return Marshal.SizeOf(typeof(POINTER_TYPE_INFO)); }
}
'@
Add-Type -TypeDefinition $src

"typeInfoSize=" + [TP7]::SizeTypeInfo()
"touchInfoSize=" + [Runtime.InteropServices.Marshal]::SizeOf([type][POINTER_TOUCH_INFO])
$dev = [TP7]::CreateSyntheticPointerDevice(2, 2, 1)
"device=$dev err=$([Runtime.InteropServices.Marshal]::GetLastWin32Error())"
if ($dev -ne [IntPtr]::Zero) {
    $x = 600; $y = 400
    $ti = New-Object POINTER_TYPE_INFO
    $ti.type = 2
    $ti.touchInfo.pointerInfo.pointerType = 2
    $ti.touchInfo.pointerInfo.pointerId = 0
    $ti.touchInfo.pointerInfo.pointerFlags = 0x2 -bor 0x4 -bor 0x10000
    $ti.touchInfo.pointerInfo.ptPixelLocation = New-Object TPOINT
    $ti.touchInfo.pointerInfo.ptPixelLocation.X = $x
    $ti.touchInfo.pointerInfo.ptPixelLocation.Y = $y
    $ti.touchInfo.pointerInfo.ptPixelLocationRaw = $ti.touchInfo.pointerInfo.ptPixelLocation
    $ti.touchInfo.pointerInfo.historyCount = 1
    $ti.touchInfo.touchMask = 1
    $ti.touchInfo.pressure = 512
    $ti.touchInfo.rcContact = New-Object TRECT
    $ti.touchInfo.rcContact.Left = $x - 4
    $ti.touchInfo.rcContact.Top = $y - 4
    $ti.touchInfo.rcContact.Right = $x + 4
    $ti.touchInfo.rcContact.Bottom = $y + 4
    $ti.touchInfo.rcContactRaw = $ti.touchInfo.rcContact
    $arr = New-Object 'POINTER_TYPE_INFO[]' 1
    $arr[0] = $ti
    $ok = [TP7]::InjectSyntheticPointerInput($dev, $arr, 1)
    "down=$ok err=$([Runtime.InteropServices.Marshal]::GetLastWin32Error())"
    Start-Sleep -Milliseconds 150
    $ti.touchInfo.pointerInfo.pointerFlags = 0x2 -bor 0x4 -bor 0x20000
    $arr[0] = $ti
    "move=" + [TP7]::InjectSyntheticPointerInput($dev, $arr, 1) + " err=" + [Runtime.InteropServices.Marshal]::GetLastWin32Error()
    Start-Sleep -Milliseconds 150
    $ti.touchInfo.pointerInfo.pointerFlags = 0x40000
    $arr[0] = $ti
    "up=" + [TP7]::InjectSyntheticPointerInput($dev, $arr, 1) + " err=" + [Runtime.InteropServices.Marshal]::GetLastWin32Error()
    [TP7]::DestroySyntheticPointerDevice($dev)
}
