#requires -Version 7.0
param([string]$Engine=(Join-Path $PSScriptRoot '../target/release/havis-search-core.exe'))
$ErrorActionPreference='Stop'
$Engine=(Resolve-Path $Engine).Path
$base=Join-Path $PSScriptRoot ('../fixtures/run-background-'+[guid]::NewGuid().ToString('N'))
$docs=(New-Item -ItemType Directory -Path (Join-Path $base 'docs')).FullName
$env:HAVIS_DATA=Join-Path $base 'store'
$env:HAVIS_NAMES_ONLY=$env:FIND_MODES=$env:FIND_INCLUDE=$env:FIND_VOLUMES=$env:FIND_OCR_UNAVAILABLE=$null
$env:FIND_OCR='auto';$env:FIND_OCR_IMAGES='1'
$info=[Diagnostics.ProcessStartInfo]::new($Engine)
$info.UseShellExecute=$false;$info.CreateNoWindow=$true;$info.RedirectStandardOutput=$true
foreach($arg in 'watch',$docs,'--ocr'){$info.ArgumentList.Add($arg)}
$worker=[Diagnostics.Process]::Start($info)
function Read-WorkerEvent{
 $read=$worker.StandardOutput.ReadLineAsync()
 if(!$read.Wait(15000) -or !$read.Result){throw 'No worker report'}
 $read.Result|ConvertFrom-Json
}
try{
 $first=Read-WorkerEvent
 if(!$first.full -or $first.indexed -ne 0){throw 'Initial state'}
 Add-Type -AssemblyName System.Drawing
 $bitmap=[Drawing.Bitmap]::new(900,150)
 $canvas=[Drawing.Graphics]::FromImage($bitmap)
 $font=[Drawing.Font]::new('Arial',48)
 $img=Join-Path $base 'incoming.png'
 try{
  $canvas.Clear([Drawing.Color]::White)
  $canvas.DrawString('ORBITAL SIGNAL',$font,[Drawing.Brushes]::Black,20,20)
  $bitmap.Save($img,[Drawing.Imaging.ImageFormat]::Png)
 }finally{$font.Dispose();$canvas.Dispose();$bitmap.Dispose()}
 $sw=[Diagnostics.Stopwatch]::StartNew()
 [IO.File]::Move($img,(Join-Path $docs 'scan.png'))
 $change=Read-WorkerEvent
 if($change.nonempty -ne 1 -or $worker.MainWindowHandle -ne 0){throw 'Background OCR'}
 $result=& $Engine search content ORBITAL |ConvertFrom-Json
 if($result.hits[0].path -ne 'scan.png'){throw 'OCR search failed'}
 "PASS hidden watcher, new image, searchable OCR in $($sw.ElapsedMilliseconds) ms"
 [IO.File]::WriteAllText((Join-Path $env:HAVIS_DATA 'STOP'),'')
 if(!$worker.WaitForExit(5000)){throw 'Watch did not stop'}
 [IO.File]::Delete((Join-Path $env:HAVIS_DATA 'STOP'))
 $again=& $Engine index $docs --ocr |ConvertFrom-Json
 if($again.reused -ne 1 -or $again.attempts -ne 0){throw 'Cache failure'}
 'PASS restart reused OCR without reprocessing'
}finally{
 if(!$worker.HasExited){$worker.Kill();$worker.WaitForExit()}
 $worker.Dispose()
}
