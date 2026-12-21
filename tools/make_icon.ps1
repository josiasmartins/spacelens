Add-Type -AssemblyName System.Drawing
$s = 256
$bmp = New-Object System.Drawing.Bitmap $s, $s
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.SmoothingMode = 'AntiAlias'
$g.Clear([System.Drawing.Color]::Transparent)
# fundo arredondado com gradiente
$path = New-Object System.Drawing.Drawing2D.GraphicsPath
$r = 56; $d = $r * 2
$path.AddArc(8, 8, $d, $d, 180, 90); $path.AddArc($s - 8 - $d, 8, $d, $d, 270, 90)
$path.AddArc($s - 8 - $d, $s - 8 - $d, $d, $d, 0, 90); $path.AddArc(8, $s - 8 - $d, $d, $d, 90, 90); $path.CloseFigure()
$br = New-Object System.Drawing.Drawing2D.LinearGradientBrush ([System.Drawing.Point]::new(0,0)), ([System.Drawing.Point]::new($s,$s)), ([System.Drawing.Color]::FromArgb(255,124,108,255)), ([System.Drawing.Color]::FromArgb(255,34,211,238))
$g.FillPath($br, $path)
# barras (uso de disco) dentro da lente
$white = [System.Drawing.Color]::White
$pen = New-Object System.Drawing.Pen $white, 20
$pen.StartCap = 'Round'; $pen.EndCap = 'Round'
$g.DrawEllipse($pen, 52, 48, 110, 110)
$pen2 = New-Object System.Drawing.Pen $white, 24
$pen2.StartCap = 'Round'; $pen2.EndCap = 'Round'
$g.DrawLine($pen2, 146, 142, 202, 198)
$fill = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(235,255,255,255))
$g.FillRectangle($fill, 82, 110, 14, 28); $g.FillRectangle($fill, 104, 90, 14, 48); $g.FillRectangle($fill, 126, 76, 14, 62)
$g.Dispose()
$bmp.Save("$PSScriptRoot\..\assets\icon.png", [System.Drawing.Imaging.ImageFormat]::Png)
# ICO com PNG embutido
$png = [System.IO.File]::ReadAllBytes("$PSScriptRoot\..\assets\icon.png")
$ms = New-Object System.IO.MemoryStream
$w = New-Object System.IO.BinaryWriter $ms
$w.Write([uint16]0); $w.Write([uint16]1); $w.Write([uint16]1)
$w.Write([byte]0); $w.Write([byte]0); $w.Write([byte]0); $w.Write([byte]0)
$w.Write([uint16]1); $w.Write([uint16]32); $w.Write([uint32]$png.Length); $w.Write([uint32]22)
$w.Write($png)
[System.IO.File]::WriteAllBytes("$PSScriptRoot\..\assets\icon.ico", $ms.ToArray())
