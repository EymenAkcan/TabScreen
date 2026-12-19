# Draws the TabScreen logo (System.Drawing, no external assets):
# docs/logo.png plus the Android launcher icon mipmaps.
Add-Type -AssemblyName System.Drawing

$root = Split-Path -Parent $PSScriptRoot
$accent = [System.Drawing.Color]::FromArgb(61, 220, 132)
$white = [System.Drawing.Color]::FromArgb(236, 239, 243)
$dark = [System.Drawing.Color]::FromArgb(11, 15, 20)
$field = [System.Drawing.Color]::FromArgb(22, 32, 42)
$border = [System.Drawing.Color]::FromArgb(35, 43, 54)

function RoundRect([System.Drawing.Drawing2D.GraphicsPath]$path, [int]$x, [int]$y, [int]$w, [int]$h, [int]$r) {
    $d = 2 * $r
    $path.AddArc($x, $y, $d, $d, 180, 90)
    $path.AddArc($x + $w - $d, $y, $d, $d, 270, 90)
    $path.AddArc($x + $w - $d, $y + $h - $d, $d, $d, 0, 90)
    $path.AddArc($x, $y + $h - $d, $d, $d, 90, 90)
    $path.CloseFigure()
}

function Draw-Logo([int]$size) {
    $bmp = New-Object System.Drawing.Bitmap($size, $size)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = 'AntiAlias'
    $g.Clear([System.Drawing.Color]::Transparent)

    $s = $size / 512.0
    function P([double]$v) { [int][Math]::Round($v * $s) }

    # background tile
    $bgPath = New-Object System.Drawing.Drawing2D.GraphicsPath
    RoundRect $bgPath (P 16) (P 16) (P 480) (P 480) (P 108)
    $bgBrush = New-Object System.Drawing.SolidBrush $dark
    $g.FillPath($bgBrush, $bgPath)
    $borderPen = New-Object System.Drawing.Pen $border, ([float](3 * $s))
    $g.DrawPath($borderPen, $bgPath)

    # tablet outline
    $tabPen = New-Object System.Drawing.Pen $white, ([float](10 * $s))
    $tabPath = New-Object System.Drawing.Drawing2D.GraphicsPath
    RoundRect $tabPath (P 74) (P 132) (P 176) (P 248) (P 26)
    $g.DrawPath($tabPen, $tabPath)
    # screen with two slices (the stream is decoded as two stacked halves)
    $scrPath = New-Object System.Drawing.Drawing2D.GraphicsPath
    RoundRect $scrPath (P 94) (P 152) (P 136) (P 208) (P 10)
    $g.FillPath((New-Object System.Drawing.SolidBrush $field), $scrPath)
    $top = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(150, $accent.R, $accent.G, $accent.B))
    $bottom = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(80, $accent.R, $accent.G, $accent.B))
    $g.SetClip($scrPath)
    $g.FillRectangle($top, (P 94), (P 152), (P 136), (P 104))
    $g.FillRectangle($bottom, (P 94), (P 256), (P 136), (P 104))
    $g.ResetClip()

    # monitor outline + stand
    $monPen = New-Object System.Drawing.Pen $white, ([float](10 * $s))
    $monPath = New-Object System.Drawing.Drawing2D.GraphicsPath
    RoundRect $monPath (P 306) (P 176) (P 132) (P 108) (P 14)
    $g.DrawPath($monPen, $monPath)
    $g.DrawLine($monPen, (P 372), (P 284), (P 372), (P 316))
    $g.DrawLine($monPen, (P 334), (P 316), (P 410), (P 316))

    # connection dots
    $dotBrush = New-Object System.Drawing.SolidBrush $accent
    foreach ($x in 262, 282, 302) {
        $g.FillEllipse($dotBrush, (P $x), (P 320), (P 14), (P 14))
    }

    $g.Dispose()
    return $bmp
}

New-Item -ItemType Directory -Force (Join-Path $root 'docs') | Out-Null
$big = Draw-Logo 512
$big.Save((Join-Path $root 'docs\logo.png'), [System.Drawing.Imaging.ImageFormat]::Png)
$big.Dispose()

$densities = @{ 'mdpi' = 48; 'hdpi' = 72; 'xhdpi' = 96; 'xxhdpi' = 144 }
foreach ($d in $densities.Keys) {
    $dir = Join-Path $root "android\res\mipmap-$d"
    New-Item -ItemType Directory -Force $dir | Out-Null
    $img = Draw-Logo $densities[$d]
    $img.Save((Join-Path $dir 'ic_launcher.png'), [System.Drawing.Imaging.ImageFormat]::Png)
    $img.Dispose()
}
Write-Host "docs/logo.png ve mipmap ikonlari yazildi"
