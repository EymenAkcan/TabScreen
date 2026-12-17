# Removes the logon autostart shortcut created by install-autostart.ps1.
#   powershell -ExecutionPolicy Bypass -File tools\remove-autostart.ps1
$ErrorActionPreference = 'Stop'

$startup = [Environment]::GetFolderPath('Startup')
$links = @(
    (Join-Path $startup 'TabScreen.lnk'),
    (Join-Path $startup 'screen ikinci ekran.lnk')   # pre-rename name
)

$removed = $false
foreach ($lnk in $links) {
    if (Test-Path $lnk) {
        Remove-Item -Force $lnk
        Write-Host "autostart kaldirildi: $lnk"
        $removed = $true
    }
}
if (-not $removed) {
    Write-Host "autostart zaten yok."
}
