# Draws docs\pictures\social.png, the picture that chats show beside a link to the project.
# It is put in by hand: Settings of the project on GitHub, Social preview.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
$root = Split-Path -Parent $PSScriptRoot
$out = "$root\docs\pictures\social.png"
$back = [Drawing.ColorTranslator]::FromHtml('#0b0b0e')
$accent = [Drawing.ColorTranslator]::FromHtml('#ff590d')
$second = [Drawing.ColorTranslator]::FromHtml('#b4b4bb')

$picture = New-Object Drawing.Bitmap 1280, 640, ([Drawing.Imaging.PixelFormat]::Format24bppRgb)
$g = [Drawing.Graphics]::FromImage($picture)
$g.SmoothingMode = 'AntiAlias'
$g.InterpolationMode = 'HighQualityBicubic'
$g.PixelOffsetMode = 'HighQuality'
$g.TextRenderingHint = 'AntiAlias'
$g.Clear($back)

function New-Round([single]$X, [single]$Y, [single]$W, [single]$H, [single]$R) {
    $p = New-Object Drawing.Drawing2D.GraphicsPath
    $d = 2 * $R
    $p.AddArc($X, $Y, $d, $d, 180, 90)
    $p.AddArc($X + $W - $d, $Y, $d, $d, 270, 90)
    $p.AddArc($X + $W - $d, $Y + $H - $d, $d, $d, 0, 90)
    $p.AddArc($X, $Y + $H - $d, $d, $d, 90, 90)
    $p.CloseFigure()
    $p
}

# A soft orange light behind the window.
$light = New-Object Drawing.Drawing2D.GraphicsPath
$light.AddEllipse(420, -160, 1100, 960)
$glow = New-Object Drawing.Drawing2D.PathGradientBrush $light
$glow.CenterColor = [Drawing.Color]::FromArgb(110, $accent)
$glow.SurroundColors = @([Drawing.Color]::FromArgb(0, $accent))
$g.FillPath($glow, $light)

# The window of the program runs out of the picture on the right and below.
$window = [Drawing.Image]::FromFile("$root\docs\pictures\home.png")
$x = 624; $y = 104; $w = 940; $h = [int]($w * $window.Height / $window.Width)
for ($i = 18; $i -gt 0; $i--) {
    $shadow = New-Object Drawing.SolidBrush ([Drawing.Color]::FromArgb(9, 0, 0, 0))
    $g.FillPath($shadow, (New-Round ($x - $i) ($y - $i + 8) ($w + 2 * $i) ($h + 2 * $i) (16 + $i)))
}
$shape = New-Round $x $y $w $h 16
$g.SetClip($shape)
$g.DrawImage($window, $x, $y, $w, $h)
$g.ResetClip()
$g.DrawPath((New-Object Drawing.Pen ([Drawing.Color]::FromArgb(60, 255, 255, 255)), 1.5), $shape)
$window.Dispose()

$logo = [Drawing.Image]::FromFile("$root\emblem\motter.png")
$g.DrawImage($logo, 68, 104, 132, 132)
$logo.Dispose()

$plain = [Drawing.StringFormat]::GenericTypographic
function Write-Line([string]$Text, [string]$Family, [string]$Style, [single]$Size, $Color, [single]$X, [single]$Y) {
    $font = New-Object Drawing.Font $Family, $Size, ([Drawing.FontStyle]$Style), ([Drawing.GraphicsUnit]::Pixel)
    $g.DrawString($Text, $font, (New-Object Drawing.SolidBrush $Color), $X, $Y, $plain)
    $font.Dispose()
}
Write-Line 'MOTTER' 'Segoe UI Black' 'Italic' 96 ([Drawing.Color]::White) 70 246
Write-Line 'PLAYER' 'Segoe UI Black' 'Italic' 96 $accent 70 336
Write-Line 'A light Spotify player' 'Segoe UI Semibold' 'Regular' 32 ([Drawing.Color]::White) 74 466
Write-Line 'for Windows and Mac' 'Segoe UI Semibold' 'Regular' 32 ([Drawing.Color]::White) 74 506
Write-Line "Unofficial  $([char]0xB7)  Open source  $([char]0xB7)  Rust" 'Segoe UI' 'Regular' 22 $second 74 560

$g.Dispose()
$picture.Save($out, [Drawing.Imaging.ImageFormat]::Png)
$picture.Dispose()
"$out $((Get-Item $out).Length) bytes"
