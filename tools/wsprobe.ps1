# Window station / desktop of this process.
$src = @'
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class WS {
    [DllImport("user32.dll")] public static extern IntPtr GetProcessWindowStation();
    [DllImport("user32.dll")] public static extern IntPtr GetThreadDesktop(uint id);
    [DllImport("kernel32.dll")] public static extern uint GetCurrentThreadId();
    [DllImport("user32.dll", SetLastError=true)]
    public static extern bool GetUserObjectInformation(IntPtr obj, int index, StringBuilder info, int len, out int needed);
    public static string Name(IntPtr h) {
        var sb = new StringBuilder(256);
        int needed;
        if (!GetUserObjectInformation(h, 2, sb, 512, out needed)) return "err=" + Marshal.GetLastWin32Error();
        return sb.ToString();
    }
}
'@
Add-Type -TypeDefinition $src
"winsta=" + [WS]::Name([WS]::GetProcessWindowStation())
"desktop=" + [WS]::Name([WS]::GetThreadDesktop([WS]::GetCurrentThreadId()))
"elevated=" + (New-Object Security.Principal.WindowsPrincipal([Security.Principal.WindowsIdentity]::GetCurrent())).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
"user=" + [Security.Principal.WindowsIdentity]::GetCurrent().Name + " mode=" + [Environment]::UserInteractive
