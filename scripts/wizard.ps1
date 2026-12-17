# Compose the NSIS welcome panel from the same pixel sprites as the app.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
$panel = [System.Drawing.Bitmap]::new(164, 314, [System.Drawing.Imaging.PixelFormat]::Format24bppRgb)
$graphics = [System.Drawing.Graphics]::FromImage($panel)
$graphics.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::NearestNeighbor
$graphics.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::Half
$sky = [System.Drawing.Drawing2D.LinearGradientBrush]::new(
    [System.Drawing.Rectangle]::new(0, 0, 164, 314),
    [System.Drawing.Color]::FromArgb(15, 20, 47),
    [System.Drawing.Color]::FromArgb(137, 96, 182), 90.0)
$graphics.FillRectangle($sky, 0, 0, 164, 314)
$sky.Dispose()
$random = [Random]::new(47)
foreach ($n in 0..95) {
    $x = $random.Next(82) * 2
    $y = $random.Next(140) * 2
    if ($y -gt 30 -and $y -lt 84) { continue }
    $graphics.FillRectangle([System.Drawing.Brushes]::LightSteelBlue, $x, $y, 2, 2)
    if ($n % 13 -eq 0) {
        $graphics.FillRectangle([System.Drawing.Brushes]::Moccasin, ($x-2), $y, 6, 2)
        $graphics.FillRectangle([System.Drawing.Brushes]::Moccasin, $x, ($y-4), 2, 10)
    }
}
foreach ($y in -15..15) {
    $radius = [int][Math]::Sqrt(235-$y*$y)
    $graphics.FillRectangle([System.Drawing.Brushes]::LemonChiffon, (82-2*$radius), (146+2*$y), (4*$radius), 2)
}
foreach ($line in @(@(20,156,56),@(10,162,44),@(98,140,52),@(114,146,49),@(36,182,88))) {
    $graphics.FillRectangle([System.Drawing.Brushes]::PeachPuff,$line[0],$line[1],$line[2],2)
}
$word = [System.Drawing.Image]::FromFile((Resolve-Path 'assets/word.png').Path)
$camp = [System.Drawing.Image]::FromFile((Resolve-Path 'assets/camp.png').Path)
$graphics.DrawImage($word, 12, 40, 140, 29)
$graphics.DrawImage($camp, -12, 216, 188, 98)
$word.Dispose()
$camp.Dispose()
$graphics.Dispose()
$panel.Save((Join-Path (Resolve-Path dist) 'wizard.bmp'), [System.Drawing.Imaging.ImageFormat]::Bmp)
$panel.Dispose()
