# Puts real motion on the desktop without touching the mouse pointer, so DXGI
# has something to capture. Shows a small window with an animated bar.
param([int]$Seconds = 20)
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing

$form = New-Object System.Windows.Forms.Form
$form.Text = "hareket"
$form.Width = 420
$form.Height = 260
$form.StartPosition = "CenterScreen"
$form.TopMost = $true

$label = New-Object System.Windows.Forms.Label
$label.Dock = "fill"
$label.TextAlign = "middlecenter"
$label.Font = New-Object System.Drawing.Font("Consolas", 22)
$form.Controls.Add($label)

$i = 0
$timer = New-Object System.Windows.Forms.Timer
$timer.Interval = 16
$timer.Add_Tick({
    $script:i++
    $bar = ("#" * ($script:i % 30)).PadRight(30, ".")
    $label.Text = "$bar`n$($script:i)"
    $label.BackColor = [System.Drawing.Color]::FromArgb(255,
        [Math]::Abs(($script:i * 7) % 256), [Math]::Abs((200 - $script:i * 5) % 256), 200)
})
$timer.Start()

$close = New-Object System.Windows.Forms.Timer
$close.Interval = $Seconds * 1000
$close.Add_Tick({ $close.Stop(); $form.Close() })
$close.Start()

[void]$form.ShowDialog()
$form.Dispose()
"bitti"
