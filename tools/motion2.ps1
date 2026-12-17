# Animates a window on the *virtual* second display, so the tablet stream has
# motion and small text to judge sharpness. Does not touch the mouse pointer.
param([int]$Seconds = 20, [int]$X = 2000, [int]$Y = 60)
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing

$form = New-Object System.Windows.Forms.Form
$form.Text = "sanal ekran testi"
$form.Width = 900
$form.Height = 600
$form.StartPosition = "Manual"
$form.Location = New-Object System.Drawing.Point($X, $Y)
$form.BackColor = [System.Drawing.Color]::FromArgb(18, 18, 20)

$label = New-Object System.Windows.Forms.Label
$label.Dock = "fill"
$label.TextAlign = "middlecenter"
$label.ForeColor = [System.Drawing.Color]::White
$label.Font = New-Object System.Drawing.Font("Consolas", 13)
$form.Controls.Add($label)

$i = 0
$timer = New-Object System.Windows.Forms.Timer
$timer.Interval = 16
$timer.Add_Tick({
    $script:i++
    $bar = ("#" * ($script:i % 40)).PadRight(40, ".")
    $label.Text = "SATIR 1: hizli kahverengi tilki`nSatir 2: 0123456789 |.,:;!?`nsmall: WgHhMmIiLl`n$bar`n$($script:i) kare / 1280x800"
})
$timer.Start()

$close = New-Object System.Windows.Forms.Timer
$close.Interval = $Seconds * 1000
$close.Add_Tick({ $close.Stop(); $form.Close() })
$close.Start()

[void]$form.ShowDialog()
$form.Dispose()
"bitti"
