# Draws the pictures of the Setup's window, one set for every scale of the screen.
# They lie on the color of the window, so that the edges are smooth without transparency.
param([Parameter(Mandatory)][string]$Out)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
$root = Split-Path -Parent $PSScriptRoot
New-Item -ItemType Directory -Force $Out | Out-Null
$back = [Drawing.ColorTranslator]::FromHtml('#0b0b0e')
$accent = [Drawing.ColorTranslator]::FromHtml('#ff590d')
$quiet = [Drawing.ColorTranslator]::FromHtml('#26262b')
$edge = [Drawing.ColorTranslator]::FromHtml('#5a5a62')
$logo = [Drawing.Image]::FromFile("$root\emblem\motter.png")

function Save-Picture([string]$Name, [int]$Scale, [int]$Width, [int]$Height, [scriptblock]$Draw) {
    $k = $Scale / 100
    $picture = New-Object Drawing.Bitmap ([int][math]::Round($Width * $k)), ([int][math]::Round($Height * $k)), ([Drawing.Imaging.PixelFormat]::Format24bppRgb)
    $g = [Drawing.Graphics]::FromImage($picture)
    $g.SmoothingMode = 'AntiAlias'
    $g.InterpolationMode = 'HighQualityBicubic'
    $g.PixelOffsetMode = 'HighQuality'
    $g.Clear($back)
    & $Draw $g $picture.Width $picture.Height $k
    $g.Dispose()
    $picture.Save("$Out\$Name-$Scale.bmp", [Drawing.Imaging.ImageFormat]::Bmp)
    $picture.Dispose()
}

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

foreach ($scale in 100, 125, 150, 175, 200, 225, 250, 300) {
    Save-Picture 'emblem' $scale 128 128 { param($g, $w, $h) $g.DrawImage($logo, 0, 0, $w, $h) }
    Save-Picture 'button' $scale 240 44 { param($g, $w, $h) $g.FillPath((New-Object Drawing.SolidBrush $accent), (New-Round 0 0 $w $h ($h / 2))) }
    Save-Picture 'track' $scale 240 4 { param($g, $w, $h) $g.FillPath((New-Object Drawing.SolidBrush $quiet), (New-Round 0 0 $w $h ($h / 2))) }
    Save-Picture 'line' $scale 240 4 { param($g, $w, $h) $g.FillPath((New-Object Drawing.SolidBrush $accent), (New-Round 0 0 $w $h ($h / 2))) }
    # The box to tick has room for its text on the right.
    Save-Picture 'off' $scale 360 24 {
        param($g, $w, $h, $k)
        $g.DrawPath((New-Object Drawing.Pen $edge, ([single](1.5 * $k))), (New-Round $k (3 * $k) (18 * $k) (18 * $k) (5 * $k)))
    }
    Save-Picture 'on' $scale 360 24 {
        param($g, $w, $h, $k)
        $g.FillPath((New-Object Drawing.SolidBrush $accent), (New-Round 0 (2 * $k) (20 * $k) (20 * $k) (6 * $k)))
        $pen = New-Object Drawing.Pen $back, ([single](2.2 * $k))
        $pen.StartCap = $pen.EndCap = 'Round'
        $pen.LineJoin = 'Round'
        $points = foreach ($p in (5.6, 12.4), (8.7, 15.4), (14.4, 9)) { New-Object Drawing.PointF ([single]($p[0] * $k)), ([single]($p[1] * $k)) }
        $g.DrawLines($pen, [Drawing.PointF[]]$points)
    }
}
$logo.Dispose()
