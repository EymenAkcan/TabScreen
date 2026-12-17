# Inject touch at the primary monitor while a window waits there.
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
Add-Type -TypeDefinition 'using System;using System.Runtime.InteropServices;public class Dpi2{[DllImport("user32.dll")]public static extern bool SetProcessDpiAwarenessContext(IntPtr c);}'
[Dpi2]::SetProcessDpiAwarenessContext([IntPtr](-4)) | Out-Null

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
public static class TP8 {
    [DllImport("user32.dll", SetLastError = true)]
    public static extern IntPtr CreateSyntheticPointerDevice(int pointerType, uint maxCount, int mode);
    [DllImport("user32.dll", SetLastError = true)]
    public static extern bool InjectSyntheticPointerInput(IntPtr device, [In] POINTER_TYPE_INFO[] info, uint count);
}
'@
Add-Type -TypeDefinition $src

$form = New-Object System.Windows.Forms.Form
$form.Text = "primary touch"
$form.Width = 500
$form.Height = 400
$form.StartPosition = "Manual"
$form.Location = New-Object System.Drawing.Point(300, 300)
$form.TopMost = $true
$form.BackColor = [System.Drawing.Color]::FromArgb(20, 30, 20)

$script:hits = New-Object System.Collections.ArrayList
$form.Add_MouseDown({ param($s, $e) [void]$script:hits.Add("dn $($e.X),$($e.Y) $($e.Button)") })
$form.Add_MouseUp({ param($s, $e) [void]$script:hits.Add("up $($e.X),$($e.Y)") })
$form.Show()
[System.Windows.Forms.Application]::DoEvents()
"form=" + $form.Bounds

$dev = [TP8]::CreateSyntheticPointerDevice(2, 2, 1)
$cursor0 = [System.Windows.Forms.Cursor]::Position

$x = 400; $y = 400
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
"down=" + [TP8]::InjectSyntheticPointerInput($dev, $arr, 1)
for ($i = 0; $i -lt 6; $i++) {
    [System.Windows.Forms.Application]::DoEvents()
    Start-Sleep -Milliseconds 40
}
$ti.touchInfo.pointerInfo.pointerFlags = 0x40000
$arr[0] = $ti
"up=" + [TP8]::InjectSyntheticPointerInput($dev, $arr, 1)
for ($i = 0; $i -lt 10; $i++) {
    [System.Windows.Forms.Application]::DoEvents()
    Start-Sleep -Milliseconds 40
}
$cursor1 = [System.Windows.Forms.Cursor]::Position
"imlec: $($cursor0.X),$($cursor0.Y) -> $($cursor1.X),$($cursor1.Y)"
"olay_sayisi=$($script:hits.Count)"
$script:hits | Select-Object -First 10
$form.Close()
$form.Dispose()
