# Генерирует assets/icon.ico (16..256 px) и assets/icon.png (256 px).
# Каждый размер рисуется векторно, поэтому мелкие иконки остаются чёткими.
# Запуск: powershell -ExecutionPolicy Bypass -File tools/make_icon.ps1

Add-Type -AssemblyName System.Drawing
$ErrorActionPreference = 'Stop'

$root = Split-Path -Parent $PSScriptRoot
$assets = Join-Path $root 'assets'
New-Item -ItemType Directory -Force $assets | Out-Null

function New-RoundRect([float]$x, [float]$y, [float]$w, [float]$h, [float]$r) {
    $p = New-Object System.Drawing.Drawing2D.GraphicsPath
    $d = [Math]::Max(0.1, [Math]::Min($r * 2, [Math]::Min($w, $h)))
    $p.AddArc($x, $y, $d, $d, 180, 90)
    $p.AddArc($x + $w - $d, $y, $d, $d, 270, 90)
    $p.AddArc($x + $w - $d, $y + $h - $d, $d, $d, 0, 90)
    $p.AddArc($x, $y + $h - $d, $d, $d, 90, 90)
    $p.CloseFigure()
    return $p
}

# Силуэт термометра: скруглённая трубка + колба. $inset сужает его равномерно.
function New-Thermometer([float]$s, [float]$inset, [float]$topY) {
    $cx = $s * 0.5
    $stemW = [Math]::Max(1.0, $s * 0.24 - 2 * $inset)
    $bulbR = [Math]::Max(1.0, $s * 0.175 - $inset)
    $bulbY = $s * 0.70
    $top = $topY + $inset
    $p = New-Object System.Drawing.Drawing2D.GraphicsPath
    $p.AddPath((New-RoundRect ($cx - $stemW / 2) $top $stemW ($bulbY - $top) ($stemW / 2)), $false)
    $p.AddEllipse($cx - $bulbR, $bulbY - $bulbR, 2 * $bulbR, 2 * $bulbR)
    $p.FillMode = [System.Drawing.Drawing2D.FillMode]::Winding
    return $p
}

function New-IconBitmap([int]$s) {
    $bmp = New-Object System.Drawing.Bitmap $s, $s, ([System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = 'AntiAlias'
    $g.PixelOffsetMode = 'HighQuality'
    $g.Clear([System.Drawing.Color]::Transparent)

    # Плитка-фон
    $m = [Math]::Max(0.5, $s * 0.03)
    $tile = New-RoundRect $m $m ($s - 2 * $m) ($s - 2 * $m) ($s * 0.22)
    $bg = New-Object System.Drawing.Drawing2D.LinearGradientBrush(
        (New-Object System.Drawing.PointF 0, 0), (New-Object System.Drawing.PointF 0, $s),
        [System.Drawing.Color]::FromArgb(255, 0x14, 0x16, 0x5a), [System.Drawing.Color]::FromArgb(255, 0x00, 0x01, 0x2b))
    $g.FillPath($bg, $tile)
    if ($s -ge 32) {
        $g.DrawPath((New-Object System.Drawing.Pen ([System.Drawing.Color]::FromArgb(255, 0x2a, 0x2d, 0x7a)), ([float]([Math]::Max(1.0, $s / 96)))), $tile)
    }

    $topY = $s * 0.13
    $border = [Math]::Max(1.0, $s * 0.045)
    $gap = if ($s -ge 32) { $s * 0.03 } else { 0.0 }

    # Обводка (светлый оттенок акцента приложения) -> тёмная полость -> столбик
    $g.FillPath((New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(255, 0xd6, 0xdc, 0xff))), (New-Thermometer $s 0 $topY))
    $g.FillPath((New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(255, 0x05, 0x06, 0x31))), (New-Thermometer $s $border $topY))

    $level = $s * 0.34
    $mercury = New-Thermometer $s ($border + $gap) $level
    $hot = New-Object System.Drawing.Drawing2D.LinearGradientBrush(
        (New-Object System.Drawing.PointF 0, ($s * 0.86)), (New-Object System.Drawing.PointF 0, $level),
        [System.Drawing.Color]::Red, [System.Drawing.Color]::Red)
    # Та же шкала, что у температур в приложении (theme.rs: STOPS), снизу горячо -> сверху холодно
    $blend = New-Object System.Drawing.Drawing2D.ColorBlend 5
    $blend.Colors = @(
        [System.Drawing.Color]::FromArgb(255, 0xf0, 0x1e, 0x32),
        [System.Drawing.Color]::FromArgb(255, 0xff, 0x9f, 0x43),
        [System.Drawing.Color]::FromArgb(255, 0xf5, 0xd5, 0x47),
        [System.Drawing.Color]::FromArgb(255, 0x3d, 0xdc, 0x97),
        [System.Drawing.Color]::FromArgb(255, 0x4c, 0xc9, 0xf0))
    $blend.Positions = @([float]0, [float]0.3, [float]0.55, [float]0.8, [float]1)
    $hot.InterpolationColors = $blend
    $g.FillPath($hot, $mercury)

    # Деления шкалы — только там, где их видно
    if ($s -ge 48) {
        $tick = New-Object System.Drawing.Pen ([System.Drawing.Color]::FromArgb(255, 0x6c, 0x8c, 0xff)), ([float]($s * 0.03))
        $tick.StartCap = 'Round'; $tick.EndCap = 'Round'
        $x0 = $s * 0.5 + $s * 0.12 + $s * 0.07
        foreach ($k in 0..3) {
            $y = $s * (0.22 + $k * 0.1)
            $len = if ($k % 2 -eq 0) { $s * 0.13 } else { $s * 0.08 }
            $g.DrawLine($tick, $x0, $y, $x0 + $len, $y)
        }
    }

    $g.Dispose()
    return $bmp
}

function ConvertTo-Png($bmp) {
    $ms = New-Object System.IO.MemoryStream
    $bmp.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png)
    return , $ms.ToArray()
}

# Классический DIB-кадр ICO: BITMAPINFOHEADER + BGRA снизу вверх + пустая AND-маска.
# Его понимают все части Windows, в отличие от PNG-кадров малых размеров.
function ConvertTo-Dib($bmp) {
    $s = $bmp.Width
    $rect = New-Object System.Drawing.Rectangle 0, 0, $s, $s
    $data = $bmp.LockBits($rect, 'ReadOnly', [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $stride = $data.Stride
    $pixels = New-Object byte[] ($stride * $s)
    [System.Runtime.InteropServices.Marshal]::Copy($data.Scan0, $pixels, 0, $pixels.Length)
    $bmp.UnlockBits($data)

    $maskRow = [int]([Math]::Ceiling($s / 32.0) * 4)
    $ms = New-Object System.IO.MemoryStream
    $w = New-Object System.IO.BinaryWriter $ms
    $w.Write([uint32]40); $w.Write([int32]$s); $w.Write([int32]($s * 2))
    $w.Write([uint16]1); $w.Write([uint16]32); $w.Write([uint32]0)
    $w.Write([uint32]($s * $s * 4 + $maskRow * $s))
    $w.Write([int32]0); $w.Write([int32]0); $w.Write([uint32]0); $w.Write([uint32]0)
    for ($y = $s - 1; $y -ge 0; $y--) { $w.Write($pixels, $y * $stride, $s * 4) }
    $w.Write((New-Object byte[] ($maskRow * $s)))
    $w.Flush()
    return , $ms.ToArray()
}

$sizes = 16, 20, 24, 32, 40, 48, 64, 128, 256
$images = foreach ($s in $sizes) {
    $bmp = New-IconBitmap $s
    if ($s -ge 256) { , (ConvertTo-Png $bmp) } else { , (ConvertTo-Dib $bmp) }
    $bmp.Dispose()
}

# ICO: малые кадры — DIB, 256 px — PNG (так делает и сама Windows)
$out = New-Object System.IO.MemoryStream
$w = New-Object System.IO.BinaryWriter $out
$w.Write([uint16]0); $w.Write([uint16]1); $w.Write([uint16]$sizes.Count)
$offset = 6 + 16 * $sizes.Count
for ($i = 0; $i -lt $sizes.Count; $i++) {
    $s = $sizes[$i]; $len = $images[$i].Length
    $dim = if ($s -ge 256) { 0 } else { $s }
    $w.Write([byte]$dim); $w.Write([byte]$dim); $w.Write([byte]0); $w.Write([byte]0)
    $w.Write([uint16]1); $w.Write([uint16]32); $w.Write([uint32]$len); $w.Write([uint32]$offset)
    $offset += $len
}
foreach ($img in $images) { $w.Write($img) }
$w.Flush()

[System.IO.File]::WriteAllBytes((Join-Path $assets 'icon.ico'), $out.ToArray())
[System.IO.File]::WriteAllBytes((Join-Path $assets 'icon.png'), $images[-1])
"OK: $assets"
