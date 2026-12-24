# Puts pictures of screens beside each other: montage.ps1 out.png columns a.png b.png ...
param([string]$Out,[int]$Columns,[string[]]$Files,[double]$Zoom=0.6)
Add-Type -AssemblyName System.Drawing
$pics=$Files | ForEach-Object { [Drawing.Image]::FromFile((Resolve-Path $_)) }
$w=[int](($pics | Measure-Object Width -Maximum).Maximum*$Zoom); $h=[int](($pics | Measure-Object Height -Maximum).Maximum*$Zoom)
$rows=[math]::Ceiling($pics.Count/$Columns)
$b=New-Object Drawing.Bitmap ($w*$Columns+4*$Columns),($h*$rows+4*$rows)
$g=[Drawing.Graphics]::FromImage($b); $g.InterpolationMode='HighQualityBicubic'; $g.Clear([Drawing.Color]::FromArgb(90,90,120))
for($i=0;$i -lt $pics.Count;$i++){ $p=$pics[$i]; $g.DrawImage($p,($i%$Columns)*($w+4),[math]::Floor($i/$Columns)*($h+4),[int]($p.Width*$Zoom),[int]($p.Height*$Zoom)) }
$b.Save($Out); $g.Dispose(); $b.Dispose(); $pics | ForEach-Object { $_.Dispose() }
