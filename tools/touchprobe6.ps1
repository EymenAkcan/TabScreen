# Sixth probe: inject from inside a real GUI message loop.
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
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
public static class TP6 {
    [DllImport("user32.dll", SetLastError = true)]
    public static extern bool InitializeTouchInjection(uint max, uint mode);
    [DllImport("user32.dll", SetLastError = true)]
    public static extern bool InjectTouchInput(uint count, [In] POINTER_TOUCH_INFO[] contacts);
}
'@
Add-Type -TypeDefinition $src

$form = New-Object System.Windows.Forms.Form
$form.Text = "inject probe"
$form.Width = 500
$form.Height = 300
$form.StartPosition = "Manual"
$form.Location = New-Object System.Drawing.Point(-1200, 350)
$form.TopMost = $true
$form.Show()
[System.Windows.Forms.Application]::DoEvents()

"init=" + [TP6]::InitializeTouchInjection(10, 1)
Start-Sleep -Milliseconds 200

# inject over this very form
$f = $form.Bounds
$x = $f.Left + 100
$y = $f.Top + 100

$ti = New-Object POINTER_TOUCH_INFO
$ti.pointerInfo.pointerType = 2
$ti.pointerInfo.pointerId = 0
$ti.pointerInfo.pointerFlags = 0x2 -bor 0x4 -bor 0x10000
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
$ok = [TP6]::InjectTouchInput(1, $arr)
"down=$ok err=$([Runtime.InteropServices.Marshal]::GetLastWin32Error())"
Start-Sleep -Milliseconds 200

$ti.pointerInfo.pointerFlags = 0x40000
$arr[0] = $ti
"up=" + [TP6]::InjectTouchInput(1, $arr) + " err=" + [Runtime.InteropServices.Marshal]::GetLastWin32Error()

$form.Close()
$form.Dispose()
