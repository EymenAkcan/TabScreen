# Turns the TabScreen logo design into docs/logo.png and the Android launcher
# icon mipmaps.
#
#   powershell -ExecutionPolicy Bypass -File tools\make-logo.ps1 [-Source path]
#
# The design is drawn as a rounded dark tile on a white canvas; the white
# corners are flood-filled with the tile colour so the icon looks right on any
# launcher background. Small sizes are resampled from the same source.
param([string]$Source)
Add-Type -AssemblyName System.Drawing

if (-not $Source) {
    # Picked by ASCII prefix: the file name has Turkish characters and does not
    # survive the console encoding when passed on the command line.
    $Source = (Get-ChildItem "$env:USERPROFILE\Downloads" -Filter *.png -ErrorAction SilentlyContinue |
        Where-Object { $_.Name -match '^Tasar|^Ads' } |
        Sort-Object LastWriteTime -Descending | Select-Object -First 1).FullName
}
if (-not $Source -or -not (Test-Path $Source)) {
    throw "logo tasarimi bulunamadi (Downloads icinde 'Tasar...png' bekleniyor)"
}

$root = Split-Path -Parent $PSScriptRoot
$src = [System.Drawing.Bitmap]::FromFile($Source)
$w = $src.Width
$h = $src.Height

$cleaned = New-Object System.Drawing.Bitmap $w, $h
for ($y = 0; $y -lt $h; $y++) {
    for ($x = 0; $x -lt $w; $x++) {
        $cleaned.SetPixel($x, $y, $src.GetPixel($x, $y))
    }
}
$src.Dispose()

# Flood fill from the border over near-white pixels: only the outside of the
# rounded tile is connected to the border, white elements inside are kept.
$tile = [System.Drawing.Color]::FromArgb(255, 13, 17, 22)
$visited = New-Object 'bool[,]' $w, $h
$stack = New-Object System.Collections.Stack
$lastX = $w - 1
$lastY = $h - 1
$stack.Push(@(0, 0))
$stack.Push(@($lastX, 0))
$stack.Push(@(0, $lastY))
$stack.Push(@($lastX, $lastY))
while ($stack.Count -gt 0) {
    $pt = $stack.Pop()
    $x = [int]$pt[0]
    $y = [int]$pt[1]
    if ($x -lt 0 -or $y -lt 0 -or $x -ge $w -or $y -ge $h -or $visited[$x, $y]) {
        continue
    }
    $visited[$x, $y] = $true
    $c = $cleaned.GetPixel($x, $y)
    if (-not ($c.R -gt 235 -and $c.G -gt 235 -and $c.B -gt 235)) {
        continue
    }
    $cleaned.SetPixel($x, $y, $tile)
    $stack.Push(@(($x + 1), $y))
    $stack.Push(@(($x - 1), $y))
    $stack.Push(@($x, ($y + 1)))
    $stack.Push(@($x, ($y - 1)))
}

function Save-Sized([System.Drawing.Bitmap]$bitmap, [int]$size, [string]$path) {
    $target = New-Object System.Drawing.Bitmap $size, $size
    $g = [System.Drawing.Graphics]::FromImage($target)
    $g.InterpolationMode = if ($size -gt $bitmap.Width) { 'NearestNeighbor' } else { 'HighQualityBicubic' }
    $g.PixelOffsetMode = 'HighQuality'
    $g.DrawImage($bitmap, 0, 0, $size, $size)
    $g.Dispose()
    $target.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
    $target.Dispose()
}

New-Item -ItemType Directory -Force (Join-Path $root 'docs') | Out-Null
Save-Sized $cleaned 256 (Join-Path $root 'docs\logo.png')
$densities = @{ 'mdpi' = 48; 'hdpi' = 72; 'xhdpi' = 96; 'xxhdpi' = 144 }
foreach ($d in $densities.Keys) {
    $dir = Join-Path $root "android\res\mipmap-$d"
    New-Item -ItemType Directory -Force $dir | Out-Null
    Save-Sized $cleaned $densities[$d] (Join-Path $dir 'ic_launcher.png')
}
$cleaned.Dispose()
Write-Host "docs/logo.png ve mipmap ikonlari yazildi ($w x $h kaynaktan)"
