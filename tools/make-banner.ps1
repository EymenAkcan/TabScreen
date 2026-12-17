# Draws docs/banner.png: the repository cover image. Pure System.Drawing so it
# needs nothing but Windows itself.
Add-Type -AssemblyName System.Drawing

$w = 1280
$h = 640
$bmp = New-Object System.Drawing.Bitmap($w, $h)
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.SmoothingMode = 'AntiAlias'
$g.TextRenderingHint = 'AntiAliasGridFit'

$bg = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(11, 15, 20))
$g.FillRectangle($bg, 0, 0, $w, $h)

$accent = [System.Drawing.Color]::FromArgb(61, 220, 132)
$accentBrush = New-Object System.Drawing.SolidBrush $accent
$white = [System.Drawing.Brushes]::White
$gray = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(201, 209, 217))
$dim = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(139, 148, 158))
$screenBrush = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(24, 32, 42))
$borderPen = New-Object System.Drawing.Pen ([System.Drawing.Color]::FromArgb(30, 38, 48)), 2
$g.DrawRectangle($borderPen, 1, 1, $w - 3, $h - 3)

$fmt = New-Object System.Drawing.StringFormat
$fmt.Alignment = 'Center'

$g.FillRectangle($accentBrush, ([int]($w / 2) - 150), 132, 300, 6)

$fontTitle = New-Object System.Drawing.Font('Segoe UI', 104, [System.Drawing.FontStyle]::Bold, [System.Drawing.GraphicsUnit]::Pixel)
$g.DrawString('TabScreen', $fontTitle, $white, [float]($w / 2), 150, $fmt)

$fontEn = New-Object System.Drawing.Font('Segoe UI', 30, [System.Drawing.FontStyle]::Regular, [System.Drawing.GraphicsUnit]::Pixel)
$g.DrawString('Turn an old Android tablet into a second screen for Windows', $fontEn, $gray, [float]($w / 2), 330, $fmt)

$fontTr = New-Object System.Drawing.Font('Segoe UI', 24, [System.Drawing.FontStyle]::Regular, [System.Drawing.GraphicsUnit]::Pixel)
$g.DrawString('Eski Android tabletini Windows icin ikinci ekrana cevir', $fontTr, $dim, [float]($w / 2), 382, $fmt)

function RoundRect($g, $pen, $x, $y, $ww, $hh, $r) {
    $path = New-Object System.Drawing.Drawing2D.GraphicsPath
    $d = 2 * $r
    $path.AddArc($x, $y, $d, $d, 180, 90)
    $path.AddArc($x + $ww - $d, $y, $d, $d, 270, 90)
    $path.AddArc($x + $ww - $d, $y + $hh - $d, $d, $d, 0, 90)
    $path.AddArc($x, $y + $hh - $d, $d, $d, 90, 90)
    $path.CloseFigure()
    $g.DrawPath($pen, $path)
}

$devPen = New-Object System.Drawing.Pen ([System.Drawing.Color]::FromArgb(88, 98, 112)), 3
# monitor
RoundRect $g $devPen 300 440 300 190 14
$g.FillRectangle($screenBrush, 316, 456, 268, 140)
$g.DrawLine($devPen, 450, 630, 450, 640) | Out-Null
# tablet
RoundRect $g $devPen 760 460 240 170 18
$g.FillRectangle($screenBrush, 778, 478, 204, 134)
# connection dots
foreach ($x in 630, 665, 700) {
    $g.FillEllipse($accentBrush, $x, 535, 10, 10)
}
$fontSmall = New-Object System.Drawing.Font('Segoe UI', 18, [System.Drawing.FontStyle]::Regular, [System.Drawing.GraphicsUnit]::Pixel)
$g.DrawString('Wi-Fi / USB', $fontSmall, $dim, 612, 575)

$g.Dispose()
$bmp.Save((Join-Path $PSScriptRoot '..\docs\banner.png'), [System.Drawing.Imaging.ImageFormat]::Png)
$bmp.Dispose()
Write-Host 'docs/banner.png yazildi'
