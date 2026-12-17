# Repairs the VDD virtual monitor's mode (1280x800 @ 60 Hz) when Windows fell
# back to a default after a display sleep, driver restart or a topology change.
#
# It never touches the arrangement: wherever the user dragged the second screen
# in Windows display settings stays. Position is only changed when -X / -Y are
# passed explicitly.
param(
    [string]$Device = '\\.\DISPLAY6',
    [int]$Width = 1280,
    [int]$Height = 800,
    [int]$Refresh = 60,
    [int]$X = [int]::MinValue,
    [int]$Y = [int]::MinValue
)
$ErrorActionPreference = 'Stop'

$wantPosition = $PSBoundParameters.ContainsKey('X') -or $PSBoundParameters.ContainsKey('Y')

Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;

public static class DisplayMode {
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Ansi)]
    public struct DEVMODE {
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string dmDeviceName;
        public short dmSpecVersion;
        public short dmDriverVersion;
        public short dmSize;
        public short dmDriverExtra;
        public int dmFields;
        public int dmPositionX;
        public int dmPositionY;
        public int dmDisplayOrientation;
        public int dmDisplayFixedOutput;
        public short dmColor;
        public short dmDuplex;
        public short dmYResolution;
        public short dmTTOption;
        public short dmCollate;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string dmFormName;
        public short dmLogPixels;
        public int dmBitsPerPel;
        public int dmPelsWidth;
        public int dmPelsHeight;
        public int dmDisplayFlags;
        public int dmDisplayFrequency;
        public int dmICMMethod;
        public int dmICMIntent;
        public int dmMediaType;
        public int dmDitherType;
        public int dmReserved1;
        public int dmReserved2;
        public int dmPanningWidth;
        public int dmPanningHeight;
    }

    [DllImport("user32.dll", CharSet = CharSet.Ansi)]
    public static extern bool EnumDisplaySettings(string device, int modeNum, ref DEVMODE mode);

    [DllImport("user32.dll", CharSet = CharSet.Ansi)]
    public static extern int ChangeDisplaySettingsEx(string device, ref DEVMODE mode,
        IntPtr hwnd, int flags, IntPtr param);

    public const int ENUM_CURRENT_SETTINGS = -1;
    public const int DM_POSITION = 0x20;
    public const int DM_PELSWIDTH = 0x80000;
    public const int DM_PELSHEIGHT = 0x100000;
    public const int DM_DISPLAYFREQUENCY = 0x400000;
    public const int CDS_UPDATEREGISTRY = 0x1;

    public static DEVMODE Current(string device) {
        DEVMODE mode = new DEVMODE();
        mode.dmSize = (short)Marshal.SizeOf(typeof(DEVMODE));
        EnumDisplaySettings(device, ENUM_CURRENT_SETTINGS, ref mode);
        return mode;
    }

    /// Switches to w x h @ refresh and leaves the desktop position alone unless
    /// setPosition is true.
    public static int Apply(string device, int w, int h, int refresh,
                            bool setPosition, int x, int y) {
        DEVMODE mode = Current(device);
        bool found = false;
        for (int i = 0; ; i++) {
            DEVMODE probe = new DEVMODE();
            probe.dmSize = (short)Marshal.SizeOf(typeof(DEVMODE));
            if (!EnumDisplaySettings(device, i, ref probe)) break;
            if (probe.dmPelsWidth == w && probe.dmPelsHeight == h
                && probe.dmDisplayFrequency == refresh) {
                mode.dmPelsWidth = w;
                mode.dmPelsHeight = h;
                mode.dmDisplayFrequency = refresh;
                mode.dmBitsPerPel = probe.dmBitsPerPel;
                found = true;
                break;
            }
        }
        if (!found) return -1;

        DEVMODE current = Current(device);
        if (current.dmPelsWidth == w && current.dmPelsHeight == h
            && current.dmDisplayFrequency == refresh && !setPosition) {
            return 1; // already correct: report "no change", touch nothing
        }

        mode.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYFREQUENCY;
        if (setPosition) {
            mode.dmPositionX = x;
            mode.dmPositionY = y;
            mode.dmFields |= DM_POSITION;
        } else {
            // Keep the user's arrangement even if the mode switch tries to
            // normalise it.
            mode.dmPositionX = current.dmPositionX;
            mode.dmPositionY = current.dmPositionY;
        }
        return ChangeDisplaySettingsEx(device, ref mode, IntPtr.Zero, CDS_UPDATEREGISTRY, IntPtr.Zero);
    }
}
"@

$before = [DisplayMode]::Current($Device)
"once   : $($before.dmPelsWidth)x$($before.dmPelsHeight) @ $($before.dmDisplayFrequency) Hz, konum $($before.dmPositionX),$($before.dmPositionY)"

if ($wantPosition) {
    if ($X -eq [int]::MinValue) { $X = $before.dmPositionX }
    if ($Y -eq [int]::MinValue) { $Y = $before.dmPositionY }
}
$result = [DisplayMode]::Apply($Device, $Width, $Height, $Refresh, $wantPosition, $X, $Y)
if ($result -eq 1) {
    "zaten dogru: konum ve moda dokunulmadi"
} elseif ($result -eq -1) {
    "mode ${Width}x${Height} @ ${Refresh} Hz not offered by $Device"
    exit 1
} elseif ($result -ne 0) {
    "ChangeDisplaySettingsEx failed: $result"
    exit 1
} else {
    Start-Sleep -Milliseconds 700
    $after = [DisplayMode]::Current($Device)
    "sonra  : $($after.dmPelsWidth)x$($after.dmPelsHeight) @ $($after.dmDisplayFrequency) Hz, konum $($after.dmPositionX),$($after.dmPositionY)"
}
