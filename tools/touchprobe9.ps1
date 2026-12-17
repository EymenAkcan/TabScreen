# Ninth probe: log raw window messages while injecting touch.
$src = @'
using System;
using System.Collections.Generic;
using System.Drawing;
using System.Runtime.InteropServices;
using System.Windows.Forms;

[StructLayout(LayoutKind.Sequential)]
public struct PPOINT { public int X; public int Y; }
[StructLayout(LayoutKind.Sequential)]
public struct PRECT { public int Left; public int Top; public int Right; public int Bottom; }
[StructLayout(LayoutKind.Sequential)]
public struct POINTER_INFO {
    public int pointerType; public uint pointerId; public uint frameId; public uint pointerFlags;
    public IntPtr sourceDevice; public IntPtr hwndTarget;
    public PPOINT ptPixelLocation; public PPOINT ptHimetricLocation;
    public PPOINT ptPixelLocationRaw; public PPOINT ptHimetricLocationRaw;
    public uint dwTime; public uint historyCount; public int InputData; public uint dwKeyStates;
    public ulong PerformanceCount; public int ButtonChangeType;
}
[StructLayout(LayoutKind.Sequential)]
public struct POINTER_TOUCH_INFO {
    public POINTER_INFO pointerInfo; public uint touchFlags; public uint touchMask;
    public PRECT rcContact; public PRECT rcContactRaw; public uint orientation; public uint pressure;
}
[StructLayout(LayoutKind.Sequential)]
public struct POINTER_TYPE_INFO { public int type; public POINTER_TOUCH_INFO touchInfo; }

public static class P9 {
    [DllImport("user32.dll", SetLastError = true)]
    public static extern IntPtr CreateSyntheticPointerDevice(int pointerType, uint maxCount, int mode);
    [DllImport("user32.dll", SetLastError = true)]
    public static extern bool InjectSyntheticPointerInput(IntPtr device, [In] POINTER_TYPE_INFO[] info, uint count);
    [DllImport("user32.dll")]
    public static extern bool SetProcessDpiAwarenessContext(IntPtr ctx);
}

public class LogForm : Form {
    public List<string> log = new List<string>();
    protected override void WndProc(ref Message m) {
        int id = m.Msg;
        if (id == 0x0200 || id == 0x0201 || id == 0x0202 || id == 0x020A ||
            id == 0x0240 || id == 0x0241 || id == 0x0242 || id == 0x0243 ||
            id == 0x0244 || id == 0x0245 || id == 0x0246 || id == 0x0247 ||
            id == 0x0248 || id == 0x0249 || id == 0x024A || id == 0x024B || id == 0x024C) {
            log.Add("msg=0x" + id.ToString("X") + " w=0x" + m.WParam.ToInt64().ToString("X") + " l=0x" + m.LParam.ToInt64().ToString("X"));
        }
        base.WndProc(ref m);
    }
}

public static class Runner {
    public static string Run() {
        P9.SetProcessDpiAwarenessContext(new IntPtr(-4));
        var f = new LogForm();
        f.Text = "msg probe";
        f.Width = 500; f.Height = 400;
        f.StartPosition = FormStartPosition.Manual;
        f.Location = new Point(300, 300);
        f.TopMost = true;
        f.Show();
        f.Activate();
        Application.DoEvents();

        IntPtr dev = P9.CreateSyntheticPointerDevice(2, 2, 1);
        int x = 400, y = 400;
        var ti = new POINTER_TYPE_INFO();
        ti.type = 2;
        ti.touchInfo.pointerInfo.pointerType = 2;
        ti.touchInfo.pointerInfo.pointerId = 0;
        ti.touchInfo.pointerInfo.pointerFlags = 0x2 | 0x4 | 0x10000;
        ti.touchInfo.pointerInfo.ptPixelLocation = new PPOINT { X = x, Y = y };
        ti.touchInfo.pointerInfo.ptPixelLocationRaw = ti.touchInfo.pointerInfo.ptPixelLocation;
        ti.touchInfo.pointerInfo.historyCount = 1;
        ti.touchInfo.touchMask = 1;
        ti.touchInfo.pressure = 512;
        ti.touchInfo.rcContact = new PRECT { Left = x - 4, Top = y - 4, Right = x + 4, Bottom = y + 4 };
        ti.touchInfo.rcContactRaw = ti.touchInfo.rcContact;
        var arr = new POINTER_TYPE_INFO[] { ti };

        bool down = P9.InjectSyntheticPointerInput(dev, arr, 1);
        for (int i = 0; i < 10; i++) { Application.DoEvents(); System.Threading.Thread.Sleep(30); }
        ti.touchInfo.pointerInfo.pointerFlags = 0x40000;
        arr[0] = ti;
        bool up = P9.InjectSyntheticPointerInput(dev, arr, 1);
        for (int i = 0; i < 10; i++) { Application.DoEvents(); System.Threading.Thread.Sleep(30); }

        var sb = new System.Text.StringBuilder();
        sb.AppendLine("down=" + down + " up=" + up + " msgs=" + f.log.Count);
        foreach (var l in f.log) sb.AppendLine("  " + l);
        f.Close();
        return sb.ToString();
    }
}
'@
Add-Type -TypeDefinition $src -ReferencedAssemblies System.Windows.Forms, System.Drawing
[Runner]::Run() | Out-File -Encoding utf8 probe9.txt
