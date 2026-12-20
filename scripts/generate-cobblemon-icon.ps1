Add-Type -AssemblyName System.Drawing
$root = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
$bitmap = New-Object System.Drawing.Bitmap 256,256
$g = [System.Drawing.Graphics]::FromImage($bitmap)
$g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
$g.Clear([System.Drawing.Color]::FromArgb(12,18,24))
$bg = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(25,36,42))

$g.FillRectangle($bg,12,12,232,232)
$outline = New-Object System.Drawing.Pen ([System.Drawing.Color]::FromArgb(245,158,11)),8
$soil = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(120,68,32))
$grass = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(101,190,52))
$darkGrass = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(49,95,34))
$white = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(248,250,252))
$red = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(239,68,68))
$ink = New-Object System.Drawing.Pen ([System.Drawing.Color]::FromArgb(20,28,34)),10
$g.FillRectangle($soil,48,42,160,172)
$g.FillRectangle($grass,48,42,160,40)
$g.FillRectangle($darkGrass,62,82,18,18)
$g.FillRectangle($darkGrass,110,82,16,28)
$g.FillRectangle($darkGrass,176,82,18,18)
$g.DrawRectangle($outline,48,42,160,172)
$g.FillRectangle($white,80,104,96,72)
$g.FillRectangle($red,80,104,96,34)
$g.DrawRectangle($ink,80,104,96,72)
$g.FillEllipse($white,111,125,34,34)
$g.DrawEllipse($ink,111,125,34,34)
$png = Join-Path $root 'public\icon.png'
$bitmap.Save($png,[System.Drawing.Imaging.ImageFormat]::Png)
$bitmap.Save((Join-Path $root 'public\favicon.png'),[System.Drawing.Imaging.ImageFormat]::Png)
$bytes = [IO.File]::ReadAllBytes($png)
$stream = New-Object IO.MemoryStream
$writer = New-Object IO.BinaryWriter($stream)
$writer.Write([UInt16]0); $writer.Write([UInt16]1); $writer.Write([UInt16]1)
$writer.Write([byte]0); $writer.Write([byte]0); $writer.Write([byte]0); $writer.Write([byte]0)
$writer.Write([UInt16]1); $writer.Write([UInt16]32); $writer.Write([UInt32]$bytes.Length); $writer.Write([UInt32]22)
$writer.Write([byte[]]$bytes)
[IO.File]::WriteAllBytes((Join-Path $root 'public\icon.ico'),$stream.ToArray())
$writer.Dispose(); $stream.Dispose(); $g.Dispose(); $bitmap.Dispose()