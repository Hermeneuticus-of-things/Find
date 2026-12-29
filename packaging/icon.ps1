# Generate native Windows icon sizes from the geometric Find mark.
Add-Type -AssemblyName System.Drawing
$sizes=16,20,24,32,40,48,64,96,128,256
$stream=[IO.File]::Create((Join-Path (Split-Path $PSScriptRoot) 'Find.ico'))
$out=[IO.BinaryWriter]::new($stream)
try{
 $out.Write([int16]0);$out.Write([int16]1);$out.Write([int16]$sizes.Count)
 $offset=6+16*$sizes.Count
 $data=@()
 foreach($n in $sizes){
  $bmp=[Drawing.Bitmap]::new($n,$n)
  $g=[Drawing.Graphics]::FromImage($bmp)
  $g.SmoothingMode='AntiAlias';$g.PixelOffsetMode='HighQuality'
  $g.ScaleTransform(($n/128),($n/128))
  $p=[Drawing.Drawing2D.GraphicsPath]::new()
  $p.AddArc(0,0,44,44,180,90);$p.AddArc(84,0,44,44,270,90);$p.AddArc(84,84,44,44,0,90);$p.AddArc(0,84,44,44,90,90);$p.CloseFigure()
  $bg=[Drawing.SolidBrush]::new([Drawing.Color]::FromArgb(14,15,18))
  $g.FillPath($bg,$p)
  $pen=[Drawing.Pen]::new([Drawing.Color]::FromArgb(255,106,14),12)
  $pen.EndCap='Round'
  $g.DrawEllipse($pen,15,14,82,82)
  $g.DrawLine($pen,85,84,111,111)
  $pts=foreach($pair in '44,32','79,32','75,43','55,43','53,52','73,52','69,63','51,63','48,80','35,80'){$x,$y=$pair.Split(',');[Drawing.Point]::new([int]$x,[int]$y)}
  $g.FillPolygon([Drawing.Brushes]::White,[Drawing.Point[]]$pts)
  $ms=[IO.MemoryStream]::new();$bmp.Save($ms,[Drawing.Imaging.ImageFormat]::Png)
  $data+=,$ms.ToArray()
  $out.Write([byte]($n%256));$out.Write([byte]($n%256));$out.Write([int16]0);$out.Write([int16]1);$out.Write([int16]32)
  $out.Write([int]$ms.Length);$out.Write([int]$offset);$offset+=$ms.Length
  foreach($obj in $ms,$pen,$bg,$p,$g,$bmp){$obj.Dispose()}
 }
 foreach($chunk in $data){$out.Write([byte[]]$chunk)}
}finally{$out.Dispose()}
