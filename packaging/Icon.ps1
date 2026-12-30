# Rebuild the original geometric glyph and Windows icon at multiple DPIs.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
$sizes = @(16, 20, 24, 32, 40, 48, 64, 128, 256)
$stream = [IO.MemoryStream]::new()
$writer = [IO.BinaryWriter]::new($stream)
$images = @()
$writer.Write([uint16]0)
$writer.Write([uint16]1)
$writer.Write([uint16]$sizes.Count)
$offset = 6 + 16 * $sizes.Count
foreach ($size in $sizes) {
    $bmp = [Drawing.Bitmap]::new($size,$size)
    $g = [Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = 'AntiAlias'
    $g.ScaleTransform($size/64, $size/64)
    $path = [Drawing.Drawing2D.GraphicsPath]::new()
    $path.AddArc(1,1,30,30,180,90)
    $path.AddArc(33,1,30,30,270,90)
    $path.AddArc(33,33,30,30,0,90)
    $path.AddArc(1,33,30,30,90,90)
    $path.CloseFigure()
    $brush = [Drawing.Drawing2D.LinearGradientBrush]::new([Drawing.Point]::new(12,1),[Drawing.Point]::new(48,63),[Drawing.Color]::FromArgb(59,169,255),[Drawing.Color]::FromArgb(0,75,199))
    $g.FillPath($brush,$path)
    $pen = [Drawing.Pen]::new([Drawing.Color]::White,4.3)
    $pen.StartCap='Round'
    $pen.EndCap='Round'
    $pen.LineJoin='Round'
    $g.DrawLine($pen,10,22,24,22)
    $g.DrawLines($pen,[Drawing.Point[]]@('18,12','18,51','13,51'))
    $g.DrawLine($pen,10,38,24,32)
    $g.DrawLine($pen,33,13,36,18)
    $g.DrawLine($pen,49,12,45,20)
    $g.DrawLine($pen,28,23,53,23)
    $g.DrawLine($pen,27,36,54,36)
    $g.DrawBezier($pen,35,24,35,40,35,45,28,51)
    $g.DrawLine($pen,47,24,47,52)
    $ms = [IO.MemoryStream]::new()
    $bmp.Save($ms,[Drawing.Imaging.ImageFormat]::Png)
    $images += ,$ms.ToArray()
    $writer.Write([byte]($size % 256))
    $writer.Write([byte]($size % 256))
    $writer.Write([uint16]0)
    $writer.Write([uint16]1)
    $writer.Write([uint16]32)
    $writer.Write([uint32]$ms.Length)
    $writer.Write([uint32]$offset)
    $offset += $ms.Length
    foreach ($obj in @($ms,$brush,$path,$pen,$g,$bmp)) { $obj.Dispose() }
}
foreach ($bytes in $images) { $writer.Write([byte[]]$bytes) }
[IO.File]::WriteAllBytes((Join-Path $PSScriptRoot 'SallosIME.ico'),$stream.ToArray())
$writer.Dispose()
$stream.Dispose()
