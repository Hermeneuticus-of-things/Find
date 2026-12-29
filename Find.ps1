#requires -Version 7.0
param([switch]$CheckSettings,[switch]$Setup,[switch]$Background,[switch]$UseProject,[switch]$Window)
$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
$exe=Join-Path $PSScriptRoot 'target\debug\havis-search-core.exe'
$env:HAVIS_DEMO=$env:HAVIS_HASH=$env:HAVIS_MODEL=$env:HAVIS_NAMES_ONLY=$env:FIND_OCR=$null
$env:FIND_INCLUDE=$env:FIND_VOLUMES=$env:FIND_CONFIGURE=$null
. (Join-Path $PSScriptRoot find-style.ps1)
if($CheckSettings){$Setup=$true;$UseProject=$true}
$fixed=@([IO.DriveInfo]::GetDrives() | Where-Object {$_.DriveType -eq 'Fixed' -and $_.IsReady} | ForEach-Object Name)
$allLabel="Toate discurile locale  ($($fixed -join ', '))"
$homeDir=Join-Path $PSScriptRoot '.havis-search'
[void][IO.Directory]::CreateDirectory($homeDir)
$configPath=Join-Path $homeDir 'source.json'
if($env:FIND_INSTALLED -eq '1'){
 if($env:FIND_LAUNCHER -match '^[0-9]+$'){
  $findShutdown=[Threading.EventWaitHandle]::new($false,[Threading.EventResetMode]::AutoReset,('Local\Find.Windows.Stop.'+$env:FIND_LAUNCHER))
 }
 $lease=[IO.File]::Open((Join-Path $homeDir 'running.lock'),'OpenOrCreate','ReadWrite','None')
}
$cfg=$null
if(!$UseProject -and (Test-Path -LiteralPath $configPath)){
 try{
  $cfg=Get-Content -LiteralPath $configPath -Raw|ConvertFrom-Json
  if(!$cfg.root -or $cfg.catalog -notmatch '^(source|[a-f0-9]{32})$' -or ($cfg.root -eq 'selected' -and !$cfg.locations)){throw 'Invalid source'}
 }catch{$cfg=$null;$Setup=$true;$Background=$false}
}
if($UseProject){$cfg=@{root=(Join-Path $PSScriptRoot src);catalog='source';text=$true;ocr='off';watch=$false}}
if(!$cfg -and !$Setup -and $fixed.Count){
 $cfg=@{root='*';catalog=[guid]::NewGuid().ToString('N');text=$false;ocr='off';watch=$true}
}
if(!$cfg -or $Setup){
 if($Background -and !$cfg){return}
 $Language='ro'
 . (Join-Path $PSScriptRoot find-controls.ps1)
 Resolve-FindColors
 $w=[FindWindow]::new()
 Set-FindWindowIcon $w
 $w.Text='Find · Configurare'
 $w.StartPosition='CenterScreen'
 $w.FormBorderStyle='Sizable';$w.MinimumSize=[Drawing.Size]::new(610,420)
 $w.AutoScroll=$true;$w.MaximizeBox=$false
 $w.ClientSize=[Drawing.Size]::new([Math]::Min(954,[Windows.Forms.Screen]::PrimaryScreen.WorkingArea.Width-40),[Math]::Min(625,[Windows.Forms.Screen]::PrimaryScreen.WorkingArea.Height-80))
 $w.Font=[Drawing.Font]::new('Segoe UI Variable Text',10)
 $w.BackColor=$overlay
 $w.ForeColor=$ink
 function New-FindField($type,$label,$x,$y,$width,$height){
 $c=New-Object ('Windows.Forms.'+$type)
 if($right){$x+=350;$y-=65}
 $c.SetBounds($x,$y,$width,$height)
 $c.Text=$label;$c.BackColor=$w.BackColor;$c.ForeColor=$w.ForeColor
 if($type -in 'Button','TextBox','ComboBox','NumericUpDown'){$c.BackColor=$surface}
 if($type -in 'Button','ComboBox'){$c.FlatStyle='Flat'}
 $w.Controls.Add($c);return $c
 }
 $right=$false
 $header=New-FindField Label 'Discuri și foldere' 22 17 320 38
 $header.Font=[Drawing.Font]::new('Segoe UI Variable Text',16)
 $auto=New-FindField CheckBox 'Toate discurile fixe, automat' 24 61 320 32
 $auto.Checked=(!$cfg -or $cfg.root -eq '*')
 $rootBox=New-FindField CheckedListBox '' 24 104 314 298
 $rootBox.CheckOnClick=$true
 $rootBox.HorizontalScrollbar=$true
 $rootBox.IntegralHeight=$false
 $rootBox.BackColor=$surface
 $rootBox.BorderStyle='FixedSingle'
 $before=if($cfg.root -eq 'selected'){@($cfg.locations)}elseif($auto.Checked){$fixed}else{@($cfg.root)}
 foreach($path in @($fixed)+@($before)){
  if($path -and !$rootBox.Items.Contains($path)){[void]$rootBox.Items.Add($path,($path -in $before))}
 }
 $choose=New-FindField Button '+ Adaugă folder' 24 413 180 38
 $remove=New-FindField Button 'Elimină' 212 413 126 38
 $note=New-FindField Label 'Bifează orice combinație. Dacă adaugi un folder, discul care îl conține se debifează. Folderele includ subfolderele.' 24 467 314 125
 $auto.add_CheckedChanged({
  if($auto.Checked){
   $rootBox.Tag='changing'
   try{for($i=0;$i -lt $rootBox.Items.Count;$i++){$rootBox.SetItemChecked($i,($rootBox.Items[$i] -in $fixed))}}finally{$rootBox.Tag=$null}
  }
 })
 $rootBox.add_ItemCheck({
  param($sender,$event)
  if($sender.Tag -eq 'changing'){return}
  $auto.Checked=$false
  if($event.NewValue -eq 'Checked'){
   $current=$sender.Items[$event.Index].TrimEnd('\')+'\'
   $sender.Tag='changing'
   try{
    for($i=0;$i -lt $sender.Items.Count;$i++){
     if($i -eq $event.Index){continue}
     $other=$sender.Items[$i].TrimEnd('\')+'\'
     if($other.StartsWith($current,[StringComparison]::OrdinalIgnoreCase) -or $current.StartsWith($other,[StringComparison]::OrdinalIgnoreCase)){$sender.SetItemChecked($i,$false)}
    }
   }finally{$sender.Tag=$null}
  }
 })
 function Add-FindLocation([string]$path){
  if(!$rootBox.Items.Contains($path)){[void]$rootBox.Items.Add($path)}
  $rootBox.SelectedIndex=$rootBox.Items.IndexOf($path)
  $rootBox.SetItemChecked($rootBox.SelectedIndex,$true)
 }
 $choose.add_Click({
  $d=[Windows.Forms.FolderBrowserDialog]::new()
  $d.ShowNewFolderButton=$false
  if($d.PSObject.Properties['Multiselect']){$d.Multiselect=$true}
  try{if($d.ShowDialog($w) -eq 'OK'){
   if($d.Multiselect){foreach($path in $d.SelectedPaths){Add-FindLocation $path}}else{Add-FindLocation $d.SelectedPath}
  }}finally{$d.Dispose()}
 })
 $remove.add_Click({
  $i=$rootBox.SelectedIndex
  if($i -ge 0){if($rootBox.Items[$i] -in $fixed){$rootBox.SetItemChecked($i,$false)}else{$rootBox.Items.RemoveAt($i)}}
 })
 $head=New-FindField Label 'Indexare' 375 17 412 40
 $head.Font=$header.Font
 $right=$true
 $text=New-FindField CheckBox 'Caută și în conținutul documentelor' 24 125 540 30
 $text.Checked=[bool]$cfg.text
 $watch=New-FindField CheckBox 'Actualizează indexul când se modifică fișierele' 24 160 550 30
 $watch.Checked=if($cfg){[bool]$cfg.watch}else{$true}
 $null=New-FindField Label 'Recunoaștere text în imagini și PDF-uri scanate' 24 206 552 26
 $ocr=New-FindField ComboBox '' 24 235 554 36
 $ocr.DropDownStyle='DropDownList'
 $profiles=@('off','auto')
 $ocr.Items.AddRange([object[]]@('Oprit','Windows OCR · automat după profilul Windows'))
 if((Test-Path (Join-Path $PSScriptRoot target/debug/FindOcr.exe)) -and (Test-Path (Join-Path $PSScriptRoot models/ocr-lab/ron.traineddata))){
 $profiles+="multi6";[void]$ocr.Items.Add("Tesseract · multilingv automat · RO EN FR DE ES IT")
 }
 $tags=& "$env:WINDIR\System32\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -Command '[Windows.Media.Ocr.OcrEngine,Windows.Foundation,ContentType=WindowsRuntime]::AvailableRecognizerLanguages | ForEach-Object {$_.LanguageTag}'
 foreach($tag in $tags){if($tag -match '^[a-zA-Z0-9-]+$'){$profiles+="win-$tag";[void]$ocr.Items.Add("Windows OCR · $tag")}}
 foreach($lang in 'ron','eng'){
 if((Test-Path "C:\Program Files\Tesseract-OCR\tesseract.exe") -and (Test-Path "C:\Program Files\Tesseract-OCR\tessdata\$lang.traineddata")){
 $profiles+="tess-$lang";[void]$ocr.Items.Add("Tesseract · $lang (imagini) + Windows OCR (PDF)")
 }
 }
 $ocr.SelectedIndex=[Math]::Max(0,[array]::IndexOf($profiles,$cfg.ocr))
 $ocr.Enabled=$text.Checked
 $text.add_CheckedChanged({$ocr.Enabled=$text.Checked})
 $images=New-FindField CheckBox 'OCR și pentru imagini' 24 274 230 32
 $images.Checked=$cfg.images -ne $false
 $null=New-FindField Label 'Pagini PDF fără text' 283 280 185 27
 $pages=New-FindField NumericUpDown '' 475 276 80 28
 $pages.Maximum=4;$pages.Value=if($null -eq $cfg.pages){4}else{$cfg.pages}
 $null=New-FindField Label 'Limită fișier (MiB)' 24 322 215 27
 $maxMb=New-FindField NumericUpDown '' 250 319 75 28
 $maxMb.Minimum=1;$maxMb.Maximum=8;$maxMb.Value=if($cfg.maxMb){$cfg.maxMb}else{8}
 $null=New-FindField Label 'Exclude foldere (nume separate prin virgulă)' 24 360 550 27
 $skipDirs=New-FindField TextBox ([string]$cfg.skipDirs) 24 387 550 29
 $null=New-FindField Label 'Exclude extensii (de exemplu tmp, log)' 24 425 550 27
 $skipExt=New-FindField TextBox ([string]$cfg.skipExt) 24 451 550 29
 $null=New-FindField Label 'Foldere în care se caută doar după nume' 24 487 550 27
 $nameDirs=New-FindField TextBox ([string]$cfg.nameDirs) 24 515 550 29
 $null=New-FindField Label 'Text simplu până la 2 MiB. OCR local, fără încărcare online.' 24 558 547 32
 $start=New-FindField Button 'Salvează și indexează' 355 598 222 42
 $w.add_Shown({$w.Activate();$w.BringToFront()})
 function Update-FindIndexOptions{
 $images.Enabled=$pages.Enabled=$text.Checked -and $ocr.SelectedIndex -gt 0
 $maxMb.Enabled=$nameDirs.Enabled=$text.Checked
 }
 $text.add_CheckedChanged({Update-FindIndexOptions})
 $ocr.add_SelectedIndexChanged({Update-FindIndexOptions})
 Update-FindIndexOptions
 $start.ForeColor=$signal
 $cancel=New-FindField Button 'Anulează' 198 598 140 42
 $cancel.DialogResult='Cancel';$w.CancelButton=$cancel
 $start.add_Click({
  $selected=@($rootBox.CheckedItems|Sort-Object -Unique)
  if(!$selected.Count){[void][Windows.Forms.MessageBox]::Show('Bifează cel puțin un disc sau folder.');return}
  foreach($location in $selected){
   if($location -notmatch '^[A-Za-z]:\\' -or $location.Substring(0,3) -notin $fixed){[void][Windows.Forms.MessageBox]::Show('Selectează un disc fix local sau un folder de pe el.');return}
   $valid=& $exe check-root $location 2>$null
   if($LASTEXITCODE -ne 0 -or !$valid){[void][Windows.Forms.MessageBox]::Show("Locație inaccesibilă sau exclusă — $location");return}
  }
  if($skipDirs.Text -match '[:\\/]' -or $nameDirs.Text -match '[:\\/]' -or $skipExt.Text -match '[^.,; \p{L}\d_-]'){[void][Windows.Forms.MessageBox]::Show('Folosește nume de foldere și extensii, separate prin virgulă.');return}
  $w.Tag=$selected;$w.DialogResult='OK'
 })
 if($CheckSettings){
  $auto.Checked=$true
  if($rootBox.CheckedItems.Count -ne $fixed.Count){throw 'fixed drives'}
  Add-FindLocation (Join-Path $PSScriptRoot src)
  Add-FindLocation (Join-Path $PSScriptRoot packaging)
  if($auto.Checked -or $rootBox.CheckedItems.Contains([IO.Path]::GetPathRoot($PSScriptRoot)) -or $rootBox.CheckedItems.Count -ne $fixed.Count+1){throw 'multiple folders'}
  $auto.Checked=$true
  if($rootBox.CheckedItems.Count -ne $fixed.Count){throw 'reset'}
  foreach($enabled in $false,$true){
   $text.Checked=$enabled
   for($i=0;$i -lt $profiles.Count;$i++){
    $ocr.SelectedIndex=$i
    if($ocr.Enabled -ne $enabled -or $maxMb.Enabled -ne $enabled -or $pages.Enabled -ne ($enabled -and $i -gt 0) -or $images.Enabled -ne $pages.Enabled){throw 'OCR settings'}
   }
  }
  "PASS selector $($fixed.Count) fixed, overlap, multiple folders, $($profiles.Count) OCR profiles and dependencies"
  $w.Dispose();return
 }
 if($w.ShowDialog() -eq 'OK'){
  $choice=if($auto.Checked){'*'}else{'selected'}
  $locations=if(!$auto.Checked){@($w.Tag)}
  $next=@{root=$choice;locations=@($locations);text=$text.Checked;ocr=$(if($text.Checked){$profiles[$ocr.SelectedIndex]}else{'off'});watch=$watch.Checked;skipDirs=$skipDirs.Text.Replace(';',',');skipExt=$skipExt.Text.Replace(';',',').Replace(".","");nameDirs=$nameDirs.Text.Replace(';',',');pages=[int]$pages.Value;images=$images.Checked;maxMb=[int]$maxMb.Value}
  $changed=!$cfg
  foreach($field in 'root','locations','text','skipDirs','skipExt','nameDirs','ocr','pages','images','maxMb'){
   if($cfg -and ($cfg.$field -join '|') -ne ($next.$field -join '|')){$changed=$true}
  }
  $next.catalog=if($changed){[guid]::NewGuid().ToString('N')}else{$cfg.catalog}
  $cfg=$next
 }elseif(!$cfg){$w.Dispose();return}
 $w.Dispose()
}
if($cfg.catalog -notmatch '^(source|[a-f0-9]{32})$'){throw 'Invalid catalog'}
$env:HAVIS_DATA=Join-Path $homeDir $cfg.catalog
if(!$cfg.text){$env:HAVIS_NAMES_ONLY='1'}
if($cfg.ocr -eq 'multi6' -and !(Test-Path -LiteralPath (Join-Path $PSScriptRoot 'target/debug/FindOcr.exe'))){$cfg.ocr='off'}
$env:FIND_OCR=$cfg.ocr
$env:FIND_SKIP_DIRS=$cfg.skipDirs
$env:FIND_SKIP_EXT=$cfg.skipExt
$env:FIND_NAME_DIRS=$cfg.nameDirs
$env:FIND_MAX_MB=if($cfg.maxMb){$cfg.maxMb}else{8}
$env:FIND_OCR_PAGES=if($null -eq $cfg.pages){4}else{$cfg.pages}
$env:FIND_OCR_IMAGES=if($cfg.images -eq $false){"0"}else{"1"}
$cmd=if($cfg.watch){'watch'}else{'index'}
$volumeJobs=@()
if($cfg.root -in '*','selected' -or $cfg.root -match '^[a-zA-Z]:[\\/]$'){
 $disks=if($cfg.root -eq '*'){$fixed}elseif($cfg.root -eq 'selected'){
  @($fixed|Where-Object {$letter=$_;@($cfg.locations|Where-Object {$_.StartsWith($letter,[StringComparison]::OrdinalIgnoreCase)}).Count})
 }else{@($cfg.root)}
 if(!$disks){throw 'Nu există discuri locale disponibile.'}
 $env:FIND_VOLUMES=($disks|ForEach-Object {$_.Substring(0,1).ToUpperInvariant()}) -join ''
 try{
  foreach($disk in $disks){
   $psi=[Diagnostics.ProcessStartInfo]::new($exe)
   $psi.UseShellExecute=$false
   $psi.CreateNoWindow=$true
   $psi.RedirectStandardOutput=$true
   $psi.Environment['HAVIS_DATA']=Join-Path $env:HAVIS_DATA $disk.Substring(0,1).ToUpperInvariant()
   if($cfg.root -eq 'selected'){
    $scope=@($cfg.locations|Where-Object {$_.StartsWith($disk,[StringComparison]::OrdinalIgnoreCase)})
    if(!$scope.Count){throw 'Empty source'}
    $psi.Environment['FIND_INCLUDE']=$scope -join '|'
   }
   $psi.ArgumentList.Add($cmd)
   $psi.ArgumentList.Add($disk)
   if($cfg.ocr -ne 'off'){$psi.ArgumentList.Add('--ocr')}
   $worker=[Diagnostics.Process]::Start($psi)
   $volumeJobs+=@{process=$worker;disk=$disk;first=$worker.StandardOutput.ReadLineAsync();done=$false;error=$false}
   try{$worker.PriorityClass='BelowNormal'}catch{}
  }
  Save-FindJson $configPath $cfg
  & (Join-Path $PSScriptRoot desktop.ps1) -Hud:(!$Window) -Resident:(!$Window) -Background:$Background -FindRoot '*' -VolumeJobs $volumeJobs
 }finally{
  foreach($job in $volumeJobs){
   if(!$job.process.HasExited){$job.process.Kill();$job.process.WaitForExit()}
   $job.process.Dispose()
  }
 }
}else{
$psi=[Diagnostics.ProcessStartInfo]::new($exe)
$psi.UseShellExecute=$false
$psi.CreateNoWindow=$true
$psi.RedirectStandardOutput=$true
$psi.ArgumentList.Add($cmd)
$psi.ArgumentList.Add($cfg.root)
if($cfg.ocr -ne 'off'){$psi.ArgumentList.Add('--ocr')}
$writer=[Diagnostics.Process]::Start($psi)
try{
 try{$writer.PriorityClass='BelowNormal'}catch{}
 $line=$writer.StandardOutput.ReadLine()
 if(!$line){throw 'Indexarea nu a reușit. Verifică folderul și permisiunile.'}
 $stats=ConvertFrom-Json $line
 if($stats.failed){[void][Windows.Forms.MessageBox]::Show("Find · Erori de extracție: $($stats.failed)")}
 if(!$UseProject){Save-FindJson $configPath $cfg}
 if($cfg.watch){$drain=$writer.StandardOutput.BaseStream.CopyToAsync([IO.Stream]::Null)}
 & (Join-Path $PSScriptRoot desktop.ps1) -Hud:(!$Window) -Resident:(!$Window) -Background:$Background -FindRoot $cfg.root
}finally{
 if(!$writer.HasExited -and !$writer.WaitForExit(600)){$writer.Kill();$writer.WaitForExit()}
 $writer.Dispose()
}
}
if($env:FIND_CONFIGURE -eq '1'){
 if($env:FIND_INSTALLED -eq '1'){exit 23}
 $env:FIND_CONFIGURE=$null

 $info=[Diagnostics.ProcessStartInfo]::new((Join-Path $PSHOME 'pwsh.exe'))
 $info.UseShellExecute=$false;$info.CreateNoWindow=$true
 foreach($a in '-NoProfile','-File',$PSCommandPath,'-Setup'){$info.ArgumentList.Add($a)}
 if($lease){$lease.Dispose()}
 [void][Diagnostics.Process]::Start($info)
}
