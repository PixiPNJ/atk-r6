# Crea icono.ico (16 a 256 px) a partir del icono de la app.
Add-Type -AssemblyName System.Drawing
$o = [Drawing.Image]::FromFile((Resolve-Path "$PSScriptRoot\..\..\datos\io.github.PixiPNJ.AtkR6.png"))
$partes = foreach ($n in 16, 20, 24, 32, 48, 64, 256) {
    $b = New-Object Drawing.Bitmap $n, $n
    $g = [Drawing.Graphics]::FromImage($b)
    $g.InterpolationMode = 'HighQualityBicubic'; $g.PixelOffsetMode = 'HighQuality'
    # El dibujo tiene margen; en tamaños pequeños se recorta para que se vea mayor.
    $m = if ($n -lt 64) { 14 } else { 0 }
    $g.DrawImage($o, (New-Object Drawing.Rectangle 0, 0, $n, $n), $m, $m, (256 - 2 * $m), (256 - 2 * $m), 'Pixel')
    $s = New-Object IO.MemoryStream; $b.Save($s, 'Png')
    , @($n, $s.ToArray())
}
$f = New-Object IO.BinaryWriter ([IO.File]::Create("$PSScriptRoot\icono.ico"))
$f.Write([uint16]0); $f.Write([uint16]1); $f.Write([uint16]$partes.Count)
$pos = 6 + 16 * $partes.Count
foreach ($p in $partes) {
    $f.Write([byte]($p[0] % 256)); $f.Write([byte]($p[0] % 256)); $f.Write([uint16]0)
    $f.Write([uint16]1); $f.Write([uint16]32); $f.Write([uint32]$p[1].Length); $f.Write([uint32]$pos)
    $pos += $p[1].Length
}
foreach ($p in $partes) { $f.Write([byte[]]$p[1]) }
$f.Close()
