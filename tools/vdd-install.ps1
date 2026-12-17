# Installs the signed IddCx virtual display driver (VDD, MIT) with a single
# 1280x800 @ 60 Hz mode, so Windows gains a second monitor for the tablet.
# Run elevated: powershell -ExecutionPolicy Bypass -File tools\vdd-install.ps1
$ErrorActionPreference = 'Stop'
$src = "$env:TEMP\vdd\x"
$dst = 'C:\ProgramData\screen-vdd'
$log = "$dst\install.log"

function Say($m) { $line = "$(Get-Date -Format HH:mm:ss) $m"; $line | Tee-Object -FilePath $log -Append }

New-Item -ItemType Directory -Force -Path $dst | Out-Null
Say "copy driver files"
Copy-Item "$src\SignedDrivers\x86\VDD\*" $dst -Force
Copy-Item "$src\Dependencies\devcon.exe" $dst -Force

Say "write vdd_settings.xml (1280x800@60 only)"
@"
<?xml version='1.0' encoding='utf-8'?>
<vdd_settings>
    <monitors>
        <count>1</count>
    </monitors>
    <gpu>
        <friendlyname>default</friendlyname>
    </gpu>
    <global>
        <g_refresh_rate>60</g_refresh_rate>
    </global>
    <resolutions>
        <resolution>
            <width>1280</width>
            <height>800</height>
            <refresh_rate>60</refresh_rate>
        </resolution>
    </resolutions>
    <options>
        <CustomEdid>false</CustomEdid>
        <PreventSpoof>false</PreventSpoof>
        <EdidCeaOverride>false</EdidCeaOverride>
        <HardwareCursor>true</HardwareCursor>
        <SDR10bit>false</SDR10bit>
        <HDRPlus>false</HDRPlus>
        <logging>false</logging>
        <debuglogging>false</debuglogging>
    </options>
</vdd_settings>
"@ | Set-Content -Path "$dst\vdd_settings.xml" -Encoding UTF8

Say "devcon install"
& "$dst\devcon.exe" install "$dst\MttVDD.inf" Root\MttVDD 2>&1 | Tee-Object -FilePath $log -Append | Out-Null

Start-Sleep -Seconds 4
Say "devcon status"
& "$dst\devcon.exe" status *MttVDD* 2>&1 | Tee-Object -FilePath $log -Append | Out-Null
Say "monitors"
Add-Type -AssemblyName System.Windows.Forms
[System.Windows.Forms.Screen]::AllScreens | ForEach-Object {
    Say ("  " + $_.DeviceName + " " + $_.Bounds.Width + "x" + $_.Bounds.Height +
        " primary=" + $_.Primary)
}
Say "done"
