$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
$out = Join-Path (Split-Path -Parent $PSScriptRoot) 'src-tauri\icons'
New-Item -ItemType Directory -Force -Path $out | Out-Null

function New-HuanIcon([int]$size) {
    $bmp = New-Object System.Drawing.Bitmap $size, $size, ([System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
    $g.Clear([System.Drawing.Color]::Transparent)
    $rect = [System.Drawing.RectangleF]::new([single](0.02 * $size), [single](0.02 * $size), [single](0.96 * $size), [single](0.96 * $size))
    $radius = 0.23 * $size
    $path = New-Object System.Drawing.Drawing2D.GraphicsPath
    $d = $radius * 2
    $path.AddArc($rect.X, $rect.Y, $d, $d, 180, 90)
    $path.AddArc($rect.Right - $d, $rect.Y, $d, $d, 270, 90)
    $path.AddArc($rect.Right - $d, $rect.Bottom - $d, $d, $d, 0, 90)
    $path.AddArc($rect.X, $rect.Bottom - $d, $d, $d, 90, 90)
    $path.CloseFigure()
    $brush = New-Object System.Drawing.Drawing2D.LinearGradientBrush $rect, ([System.Drawing.Color]::FromArgb(255, 9, 34, 31)), ([System.Drawing.Color]::FromArgb(255, 21, 74, 64)), 45
    $g.FillPath($brush, $path)

    # Stylized wing / H monogram drawn with rounded strokes.
    $mint = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(255, 75, 229, 196))
    $white = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(255, 245, 252, 249))
    $gold = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(255, 240, 196, 104))
    $g.FillRectangle($white, 0.27 * $size, 0.25 * $size, 0.105 * $size, 0.50 * $size)
    $g.FillRectangle($mint, 0.625 * $size, 0.25 * $size, 0.105 * $size, 0.50 * $size)
    $g.FillRectangle($mint, 0.34 * $size, 0.445 * $size, 0.32 * $size, 0.11 * $size)
    $pts = @(
        ([System.Drawing.PointF]::new([single](0.13 * $size), [single](0.34 * $size))),
        ([System.Drawing.PointF]::new([single](0.265 * $size), [single](0.255 * $size))),
        ([System.Drawing.PointF]::new([single](0.265 * $size), [single](0.43 * $size)))
    )
    $g.FillPolygon($gold, $pts)
    $pts2 = @(
        ([System.Drawing.PointF]::new([single](0.87 * $size), [single](0.34 * $size))),
        ([System.Drawing.PointF]::new([single](0.735 * $size), [single](0.255 * $size))),
        ([System.Drawing.PointF]::new([single](0.735 * $size), [single](0.43 * $size)))
    )
    $g.FillPolygon($gold, $pts2)
    $g.Dispose()
    return $bmp
}

$pngBytes = @{}
foreach ($size in 32, 128, 256, 512) {
    $bmp = New-HuanIcon $size
    $ms = New-Object System.IO.MemoryStream
    $bmp.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png)
    $pngBytes[$size] = $ms.ToArray()
    if ($size -eq 32) { [IO.File]::WriteAllBytes((Join-Path $out '32x32.png'), $pngBytes[$size]) }
    if ($size -eq 128) { [IO.File]::WriteAllBytes((Join-Path $out '128x128.png'), $pngBytes[$size]) }
    if ($size -eq 256) {
        [IO.File]::WriteAllBytes((Join-Path $out '128x128@2x.png'), $pngBytes[$size])
        [IO.File]::WriteAllBytes((Join-Path $out 'icon.png'), $pngBytes[$size])
    }
    $bmp.Dispose()
    $ms.Dispose()
}

# ICO container with a single 256x256 PNG-compressed entry.
$ico = New-Object System.IO.MemoryStream
$bw = New-Object System.IO.BinaryWriter $ico
$bw.Write([uint16]0)
$bw.Write([uint16]1)
$bw.Write([uint16]1)
$bw.Write([byte]0)
$bw.Write([byte]0)
$bw.Write([byte]0)
$bw.Write([byte]0)
$bw.Write([uint16]1)
$bw.Write([uint16]32)
$png = $pngBytes[256]
$bw.Write([uint32]$png.Length)
$bw.Write([uint32]22)
$bw.Write($png)
$bw.Flush()
[IO.File]::WriteAllBytes((Join-Path $out 'icon.ico'), $ico.ToArray())
$bw.Dispose()
$ico.Dispose()
Write-Host "Generated icons in $out"
