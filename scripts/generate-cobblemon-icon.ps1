Add-Type -AssemblyName System.Drawing
$root = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
$bitmap = New-Object System.Drawing.Bitmap 256,256
$g = [System.Drawing.Graphics]::FromImage($bitmap)
$g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
$g.Clear([System.Drawing.Color]::FromArgb(7,19,28))

$gold = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(232,185,96))
$goldLight = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(255,226,157))
$red = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(190,31,62))
$redLight = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(255,89,108))
$steel = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(210,224,231))
$dark = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(16,34,46))
$green = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(41,150,90))
$teal = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(34,190,164))
$ink = New-Object System.Drawing.Pen ([System.Drawing.Color]::FromArgb(7,19,28)),7
$outline = New-Object System.Drawing.Pen ([System.Drawing.Color]::FromArgb(232,185,96)),8

$outer = [System.Drawing.Point[]]@(
  (New-Object System.Drawing.Point 128,7),(New-Object System.Drawing.Point 207,43),
  (New-Object System.Drawing.Point 229,128),(New-Object System.Drawing.Point 180,211),
  (New-Object System.Drawing.Point 128,247),(New-Object System.Drawing.Point 76,211),
  (New-Object System.Drawing.Point 27,128),(New-Object System.Drawing.Point 49,43)
)
$g.FillPolygon($dark,$outer)
$g.DrawPolygon($outline,$outer)

$horns = [System.Drawing.Point[]]@(
  (New-Object System.Drawing.Point 34,105),(New-Object System.Drawing.Point 20,55),
  (New-Object System.Drawing.Point 72,72),(New-Object System.Drawing.Point 91,43),
  (New-Object System.Drawing.Point 112,72),(New-Object System.Drawing.Point 128,22),
  (New-Object System.Drawing.Point 144,72),(New-Object System.Drawing.Point 165,43),
  (New-Object System.Drawing.Point 184,72),(New-Object System.Drawing.Point 236,55),
  (New-Object System.Drawing.Point 222,105),(New-Object System.Drawing.Point 188,128),
  (New-Object System.Drawing.Point 68,128)
)
$g.FillPolygon($red,$horns)
$g.DrawPolygon((New-Object System.Drawing.Pen ([System.Drawing.Color]::FromArgb(255,207,124)),4),$horns)

$face = [System.Drawing.Point[]]@(
  (New-Object System.Drawing.Point 58,119),(New-Object System.Drawing.Point 89,98),
  (New-Object System.Drawing.Point 111,113),(New-Object System.Drawing.Point 128,137),
  (New-Object System.Drawing.Point 145,113),(New-Object System.Drawing.Point 167,98),
  (New-Object System.Drawing.Point 198,119),(New-Object System.Drawing.Point 174,174),
  (New-Object System.Drawing.Point 128,208),(New-Object System.Drawing.Point 82,174)
)
$g.FillPolygon($dark,$face)
$g.DrawPolygon($outline,$face)

$leftEye = [System.Drawing.Point[]]@((New-Object System.Drawing.Point 76,126),(New-Object System.Drawing.Point 103,116),(New-Object System.Drawing.Point 108,135),(New-Object System.Drawing.Point 88,151))
$rightEye = [System.Drawing.Point[]]@((New-Object System.Drawing.Point 180,126),(New-Object System.Drawing.Point 153,116),(New-Object System.Drawing.Point 148,135),(New-Object System.Drawing.Point 168,151))
$g.FillPolygon($steel,$leftEye); $g.FillPolygon($steel,$rightEye)
$g.FillPolygon($redLight,[System.Drawing.Point[]]@((New-Object System.Drawing.Point 86,130),(New-Object System.Drawing.Point 102,125),(New-Object System.Drawing.Point 98,139)))
$g.FillPolygon($redLight,[System.Drawing.Point[]]@((New-Object System.Drawing.Point 170,130),(New-Object System.Drawing.Point 154,125),(New-Object System.Drawing.Point 158,139)))
$g.FillPolygon($green,[System.Drawing.Point[]]@((New-Object System.Drawing.Point 48,169),(New-Object System.Drawing.Point 18,190),(New-Object System.Drawing.Point 65,195),(New-Object System.Drawing.Point 83,222),(New-Object System.Drawing.Point 105,195),(New-Object System.Drawing.Point 128,215),(New-Object System.Drawing.Point 151,195),(New-Object System.Drawing.Point 173,222),(New-Object System.Drawing.Point 191,195),(New-Object System.Drawing.Point 238,190),(New-Object System.Drawing.Point 208,169),(New-Object System.Drawing.Point 128,224)))
$g.DrawEllipse((New-Object System.Drawing.Pen ([System.Drawing.Color]::FromArgb(255,225,160)),4),116,119,24,24)
$g.FillEllipse($goldLight,122,125,12,12)
$g.FillPolygon($teal,[System.Drawing.Point[]]@((New-Object System.Drawing.Point 38,137),(New-Object System.Drawing.Point 54,145),(New-Object System.Drawing.Point 43,158)))
$g.FillPolygon($teal,[System.Drawing.Point[]]@((New-Object System.Drawing.Point 218,137),(New-Object System.Drawing.Point 202,145),(New-Object System.Drawing.Point 213,158)))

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
