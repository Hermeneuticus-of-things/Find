$ErrorActionPreference='Stop'
[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false)
Add-Type -AssemblyName System.Runtime.WindowsRuntime
$null=[Windows.Storage.StorageFile,Windows.Storage,ContentType=WindowsRuntime]
$null=[Windows.Storage.Streams.IRandomAccessStream,Windows.Storage.Streams,ContentType=WindowsRuntime]
$null=[Windows.Graphics.Imaging.BitmapDecoder,Windows.Graphics.Imaging,ContentType=WindowsRuntime]
$null=[Windows.Media.Ocr.OcrEngine,Windows.Foundation,ContentType=WindowsRuntime]
$method=[System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object {$_.Name -eq 'AsTask' -and $_.IsGenericMethod -and $_.GetParameters().Count -eq 1 -and $_.GetGenericArguments().Count -eq 1} | Select-Object -First 1
function Get-WinResult($op,[type]$type){
 $method.MakeGenericMethod($type).Invoke($null,@($op)).GetAwaiter().GetResult()
}
$file=Get-WinResult ([Windows.Storage.StorageFile]::GetFileFromPathAsync($env:HAVIS_IMAGE.Replace('\\?\',''))) ([Windows.Storage.StorageFile])
if($env:HAVIS_PDF_PAGE){
 $null=[Windows.Data.Pdf.PdfDocument,Windows.Data.Pdf,ContentType=WindowsRuntime]
 $pdf=Get-WinResult ([Windows.Data.Pdf.PdfDocument]::LoadFromFileAsync($file)) ([Windows.Data.Pdf.PdfDocument])
 $page=$pdf.GetPage([uint32]$env:HAVIS_PDF_PAGE-1)
 $stream=[Windows.Storage.Streams.InMemoryRandomAccessStream,Windows.Storage.Streams,ContentType=WindowsRuntime]::new()
 $options=[Windows.Data.Pdf.PdfPageRenderOptions]::new()
 $ratio=[Math]::Min(2.0,2048.0/[Math]::Max($page.Size.Width,$page.Size.Height))
 $options.DestinationWidth=[uint32]($page.Size.Width*$ratio)
 $options.DestinationHeight=[uint32]($page.Size.Height*$ratio)
 $action=$page.RenderToStreamAsync($stream,$options)
  $wait=[System.WindowsRuntimeSystemExtensions].GetMethods()|Where-Object {$_.Name -eq 'AsTask' -and !$_.IsGenericMethod -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncAction'}|Select-Object -First 1
 $wait.Invoke($null,@($action)).GetAwaiter().GetResult() | Out-Null
 $stream.Seek(0)
}else{
 $stream=Get-WinResult ($file.OpenAsync([Windows.Storage.FileAccessMode]::Read)) ([Windows.Storage.Streams.IRandomAccessStream])
}
if($env:FIND_OCR -eq "multi6"){
 $null=[Reflection.Assembly]::LoadFrom($env:FIND_OCR_BRIDGE)
 $native=[System.IO.WindowsRuntimeStreamExtensions]::AsStreamForRead($stream)
 try{[FindOcr]::Read($native)}finally{$native.Dispose()}
 exit 0
}
$decoder=Get-WinResult ([Windows.Graphics.Imaging.BitmapDecoder]::CreateAsync($stream)) ([Windows.Graphics.Imaging.BitmapDecoder])
if($decoder.PixelWidth -gt 4096 -or $decoder.PixelHeight -gt 4096){throw 'Image too large'}
$bmp=Get-WinResult ($decoder.GetSoftwareBitmapAsync()) ([Windows.Graphics.Imaging.SoftwareBitmap])
if($env:FIND_OCR -like "win-*"){
 $lang=[Windows.Media.Ocr.OcrEngine]::AvailableRecognizerLanguages | Where-Object LanguageTag -eq $env:FIND_OCR.Substring(4) | Select-Object -First 1
 if(!$lang){throw "Missing selected OCR language"}
 $engine=[Windows.Media.Ocr.OcrEngine]::TryCreateFromLanguage($lang)
}else{$engine=[Windows.Media.Ocr.OcrEngine]::TryCreateFromUserProfileLanguages()}
if(!$engine){throw 'Missing Windows OCR language pack'}
$result=Get-WinResult ($engine.RecognizeAsync($bmp)) ([Windows.Media.Ocr.OcrResult])
$result.Text
