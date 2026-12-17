# Third probe: lookalike working sample, plus timestamp and session facts.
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
public static class TP3 {
    [DllImport("user32.dll", SetLastError = true)]
    public static extern bool InitializeTouchInjection(uint max, uint mode);
    [DllImport("user32.dll", SetLastError = true)]
    public static extern bool InjectTouchInput(uint count, [In] POINTER_TOUCH_INFO[] contacts);
    [DllImport("kernel32.dll")]
    public static extern uint GetTickCount();
    public static int Size() { return Marshal.SizeOf(typeof(POINTER_TOUCH_INFO)); }
}
'@
Add-Type -TypeDefinition $src

"size=" + [TP3]::Size()
"pid=$PID session=" + (Get-Process -Id $PID).SessionId + " explorer=" + ((Get-Process explorer -ErrorAction SilentlyContinue | Select-Object -First 1).SessionId)
"init=" + [TP3]::InitializeTouchInjection(256, 1)

$DOWN = 0x2 -bor 0x4 -bor 0x10000
$UP = 0x2 -bor 0x4 -bor 0x40000
$X = 600; $Y = 400

function Make([uint32]$flags, [uint32]$mask, [uint32]$time) {
    $ti = New-Object POINTER_TOUCH_INFO
    $ti.pointerInfo.pointerType = 2
    $ti.pointerInfo.pointerId = 1
    $ti.pointerInfo.pointerFlags = $flags
    $ti.pointerInfo.dwTime = $time
    $ti.pointerInfo.ptPixelLocation = New-Object TPOINT
    $ti.pointerInfo.ptPixelLocation.X = $X
    $ti.pointerInfo.ptPixelLocation.Y = $Y
    $ti.pointerInfo.ptPixelLocationRaw = $ti.pointerInfo.ptPixelLocation
    $ti.pointerInfo.historyCount = 1
    $ti.touchMask = $mask
    $ti.pressure = 512
    $ti.rcContact = New-Object TRECT
    $ti.rcContact.Left = $X - 5
    $ti.rcContact.Top = $Y - 5
    $ti.rcContact.Right = $X + 5
    $ti.rcContact.Bottom = $Y + 5
    $ti.rcContactRaw = $ti.rcContact
    $ti
}

foreach ($t in 0, [TP3]::GetTickCount()) {
    $arr = New-Object 'POINTER_TOUCH_INFO[]' 1
    $arr[0] = Make $DOWN 7 $t
    $ok = [TP3]::InjectTouchInput(1, $arr)
    "mask7 time=$t down=$ok err=$([Runtime.InteropServices.Marshal]::GetLastWin32Error())"
    if ($ok) {
        $u = New-Object 'POINTER_TOUCH_INFO[]' 1
        $u[0] = Make $UP 7 ($t + 50)
        $ok2 = [TP3]::InjectTouchInput(1, $u)
        "   up=$ok2 err=$([Runtime.InteropServices.Marshal]::GetLastWin32Error())"
    }
}
