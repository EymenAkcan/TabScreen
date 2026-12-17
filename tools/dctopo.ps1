# Try Windows topology flags directly (what Win+P does).
# SDC_TOPOLOGY_INTERNAL = 0x1, SDC_TOPOLOGY_EXTEND = 0x4, SDC_APPLY = 0x80.
Add-Type -AssemblyName System.Windows.Forms
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public class Topo {
  [DllImport("user32.dll")] public static extern int SetDisplayConfig(uint paths, IntPtr p, uint modes, IntPtr m, uint flags);
  public static int Internal() { return SetDisplayConfig(0, IntPtr.Zero, 0, IntPtr.Zero, 0x1 | 0x80); }
  public static int Extend() { return SetDisplayConfig(0, IntPtr.Zero, 0, IntPtr.Zero, 0x4 | 0x80); }
}
'@
$r = [Topo]::Internal()
"internal=$r"
Start-Sleep -Seconds 3
"monitors=$([System.Windows.Forms.SystemInformation]::MonitorCount) virtual=$([System.Windows.Forms.SystemInformation]::VirtualScreen)"
$r2 = [Topo]::Extend()
"extend=$r2"
Start-Sleep -Seconds 3
"monitors=$([System.Windows.Forms.SystemInformation]::MonitorCount) virtual=$([System.Windows.Forms.SystemInformation]::VirtualScreen)"
[System.Windows.Forms.Screen]::AllScreens | ForEach-Object { "$($_.DeviceName) $($_.Bounds)" }
