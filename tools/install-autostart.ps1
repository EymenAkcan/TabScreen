# Registers tabscreen.exe to start automatically at Windows logon.
# Per-user, no admin rights: a shortcut in the Startup folder. The server runs
# hidden (--hidden) and attaches the second screen only while a tablet/browser
# client is connected.
#
#   powershell -ExecutionPolicy Bypass -File tools\install-autostart.ps1
#
# Remove it with tools\remove-autostart.ps1.
$ErrorActionPreference = 'Stop'

$root = Split-Path -Parent $PSScriptRoot
$exe = Join-Path $root 'tabscreen.exe'
if (-not (Test-Path $exe)) {
    throw "tabscreen.exe not found: $exe (build it first: build.bat or cargo build --release)"
}

$startup = [Environment]::GetFolderPath('Startup')
$lnk = Join-Path $startup 'TabScreen.lnk'

# Drop the pre-rename shortcut so two servers do not fight over the port.
$old = Join-Path $startup 'screen ikinci ekran.lnk'
if (Test-Path $old) {
    Remove-Item -Force $old
    Write-Host "eski kisayol kaldirildi: $old"
}

$shell = New-Object -ComObject WScript.Shell
$shortcut = $shell.CreateShortcut($lnk)
$shortcut.TargetPath = $exe
$shortcut.Arguments = '--hidden'
$shortcut.WorkingDirectory = $root
$shortcut.WindowStyle = 7          # minimised; --hidden removes the window
$shortcut.Description = 'TabScreen: tablet ikinci ekran sunucusu'
$shortcut.Save()

Write-Host "autostart: $lnk"
Write-Host "target   : $exe --hidden"
