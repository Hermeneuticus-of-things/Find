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
function Get-FindDrives{
 foreach($drive in [IO.DriveInfo]::GetDrives()){
  try{if($drive.DriveType -eq 'Fixed' -and $drive.IsReady){$drive.Name}}catch{}
 }
}
$fixed=@(Get-FindDrives)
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
function Get-FindStorage([string]$drive){
 if(!$drive){return $homeDir}
 if($drive -notmatch '^[A-Za-z]:\\$' -or $drive -notin $fixed){throw 'Disc de index indisponibil.'}
 $info=[IO.DriveInfo]::new($drive)
 if($info.DriveFormat -ne 'NTFS' -or $info.DriveType -ne 'Fixed'){throw 'Indexul necesită NTFS local.'}
 $path=Join-Path $drive '.havis-search'
 return Initialize-FindStoreDirectory $path
}
function Initialize-FindStoreDirectory([string]$path){
 $dir=[IO.DirectoryInfo]::new($path)
 $ids=@([Security.Principal.WindowsIdentity]::GetCurrent().User.Value,'S-1-5-18','S-1-5-32-544')
 if(!$dir.Exists){
  $acl=[Security.AccessControl.DirectorySecurity]::new()
  $acl.SetAccessRuleProtection($true,$false)
  foreach($id in $ids){
   $acl.AddAccessRule([Security.AccessControl.FileSystemAccessRule]::new([Security.Principal.SecurityIdentifier]::new($id),'FullControl','ContainerInherit,ObjectInherit','None','Allow'))
  }
  [IO.FileSystemAclExtensions]::Create($dir,$acl)
 }
 $dir.Refresh()
 if(!$dir.Exists -or ($dir.Attributes -band [IO.FileAttributes]::ReparsePoint)){throw 'Director de index nesigur.'}
 $a=Get-Acl -LiteralPath $path
 if(!$a.AreAccessRulesProtected -or $a.GetOwner([Security.Principal.SecurityIdentifier]).Value -notin $ids){throw 'Proprietar sau permisiuni nesigure.'}
 $rules=$a.GetAccessRules($true,$true,[Security.Principal.SecurityIdentifier])
 if(!$rules.Count){throw 'ACL indisponibil.'}
 foreach($rule in $rules){
  if($rule.IdentityReference.Value -notin $ids){throw 'Acces extern la index.'}
 }
 return $path
}
function Test-FindMultiOcr([string]$base){
 foreach($file in @('target/debug/FindOcr.exe','models/ocr-lab/lib/tesserocr.libs/tesseract55-a353c6df28c139558755a8cce82db953.dll')+@('ron','eng','fra','deu','spa','ita'|ForEach-Object {"models/ocr-lab/$_.traineddata"})){
  if(!(Test-Path -LiteralPath (Join-Path $base $file) -PathType Leaf)){return $false}
 }
 return $true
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
function Convert-FindExclusions([string]$raw){
 if([string]::IsNullOrWhiteSpace($raw)){return ''}
 $items=[Collections.Generic.List[string]]::new()
 foreach($part in $raw.Split([char[]]',;')){
  $value=$part.Trim()
  if($value -notmatch '^\.?[\p{L}\d_-]+$'){return $null}
  $items.Add($value.TrimStart('.'))
 }
 return ($items -join ',')
}
function Get-FindRule($options,[string]$path){
 foreach($rule in $options.rules){
  if($rule.path -eq $path){
   if($rule.mode -notin 'names','text','inherit'){throw 'Regulă de indexare necunoscută.'}
   return $rule.mode
  }
 }
 return 'inherit'
}
function Get-FindOption($options,$field){
 $value=$options.$field
 if($null -eq $value){
  $value=@{pages=4;images=$true;maxMb=8;ocr='off';text=$false}[$field]
 }
 return ($value -join '|')
}
function Show-FindConfiguration($owner,$selection){
 if(!$owner){
 $Language='ro'
 . (Join-Path $PSScriptRoot find-controls.ps1)
 Resolve-FindColors
 }
 $fixed=@(Get-FindDrives)
 $w=[FindWindow]::new()
 $storageHint=$bodyFont=$headingFont=$null
 try{
 Set-FindWindowIcon $w
 $w.Text='Find · Configurare'
 $w.StartPosition='CenterScreen'
 $w.FormBorderStyle='Sizable';$w.MinimumSize=[Drawing.Size]::new(678,430)
 $w.AutoScroll=$false;$w.MaximizeBox=$false
 $w.ClientSize=[Drawing.Size]::new([Math]::Min(714,[Windows.Forms.Screen]::PrimaryScreen.WorkingArea.Width-40),[Math]::Min(612,[Windows.Forms.Screen]::PrimaryScreen.WorkingArea.Height-80))
 $w.Font=$bodyFont=[Drawing.Font]::new('Segoe UI Variable Text',10)
 if($owner){$w.StartPosition='CenterParent';$w.ShowInTaskbar=$false;$w.BackColor=$owner.BackColor}
 else{$w.BackColor=$overlay}
 $w.ForeColor=$ink
 function New-FindField($type,$label,$x,$y,$width,$height){
 $c=New-Object ('Windows.Forms.'+$type)

 $c.SetBounds($x,$y,$width,$height)
 $c.Text=$label;$c.BackColor=$w.BackColor;$c.ForeColor=$w.ForeColor
 if($type -in 'Button','TextBox','ComboBox','NumericUpDown'){$c.BackColor=$surface}
 if($type -in 'Button','ComboBox'){$c.FlatStyle='Flat'}
 $hostPanel.Controls.Add($c);return $c
 }
 $hostPanel=$w
 $sections=@();$tabs=@()
 foreach($caption in 'Surse','Conținut și OCR','Excluderi','Index și consum'){
  $panel=[Windows.Forms.Panel]::new()
  $panel.SetBounds(0,66,$w.ClientSize.Width,($w.ClientSize.Height-136))
  $panel.Anchor='Top,Bottom,Left,Right';$panel.AutoScroll=$true
  $panel.Visible=$false;$w.Controls.Add($panel)
  $tab=New-FindField Button $caption (16+158*$tabs.Count) 14 154 40
  $tab.Name="tab$($tabs.Count)"
  $tab.Tag=$tabs.Count;$tab.FlatAppearance.BorderSize=0
  $tab.add_Click({param($sender,$event) Switch-FindPage $sender.Tag})
  $tabs+=$tab;$sections+=$panel
 }
 function Switch-FindPage([int]$index){
  for($i=0;$i -lt $sections.Count;$i++){
   $sections[$i].Visible=$i -eq $index
   $tabs[$i].ForeColor=if($i -eq $index){$signal}else{$ink}
   $tabs[$i].FlatAppearance.BorderSize=[int]($i -eq $index)
  }
 }
 Switch-FindPage 0
 $hostPanel=$sections[0]
 $header=New-FindField Label 'Unde caută Find?' 24 6 590 42
 $header.Font=$headingFont=[Drawing.Font]::new('Segoe UI Variable Text',16)
 $auto=New-FindField CheckBox 'Toate discurile fixe, automat' 24 55 590 32
 $auto.Checked=(!$cfg -or $cfg.root -eq '*')
 $rootBox=New-FindField CheckedListBox '' 24 96 590 144
 $rootBox.CheckOnClick=$true
 $rootBox.HorizontalScrollbar=$true
 $rootBox.IntegralHeight=$false
 $rootBox.BackColor=$surface
 $rootBox.BorderStyle='FixedSingle'
 $before=if($cfg.root -eq 'selected'){@($cfg.locations)}elseif($auto.Checked){$fixed}else{@($cfg.root)}
 foreach($path in @($fixed)+@($before)){
  if($path -and !$rootBox.Items.Contains($path)){[void]$rootBox.Items.Add($path,($path -in $before))}
 }
 $choose=New-FindField Button '+ Adaugă folder' 24 250 190 36
 $remove=New-FindField Button 'Elimină' 224 250 145 36
 $null=New-FindField Label 'Alege un rând pentru a limita ce se indexează în acea sursă.' 24 300 600 30
 $sourceMode=New-FindField ComboBox '' 24 335 590 36
 $sourceMode.Name='sourceMode';$sourceMode.DropDownStyle='DropDownList'
 $sourceMode.Items.AddRange([object[]]@('Folosește setările din Conținut și OCR','Doar nume și căi','Nume și text, fără OCR'))
 $modes=@('inherit','names','text')
 $rules=@{}
 foreach($rule in $cfg.rules){if($rule.path){$rules[$rule.path]=Get-FindRule $cfg $rule.path}}
 $sourceMode.add_SelectionChangeCommitted({
  if($rootBox.SelectedIndex -ge 0){$rules[[string]$rootBox.SelectedItem]=$modes[$sourceMode.SelectedIndex]}
 })
 $rootBox.add_SelectedIndexChanged({
  $sourceMode.Enabled=$rootBox.SelectedIndex -ge 0
  $sourceMode.SelectedIndex=[math]::Max(0,[array]::IndexOf($modes,$rules[[string]$rootBox.SelectedItem]))
 })
 if($rootBox.Items.Count){$rootBox.SelectedIndex=0}else{$sourceMode.Enabled=$false}
 $null=New-FindField Label 'Bifa include sursa și subfolderele. Un folder ales separat înlocuiește discul care îl conține. Regulile locale pot doar restrânge opțiunile generale.' 24 384 586 74
 $hostPanel=$sections[3]
 $titleIndex=New-FindField Label 'Unde se păstrează indexul?' 24 6 595 42
 $titleIndex.Font=$headingFont
 $storage=New-FindField ComboBox '' 24 57 590 32
 $storage.DropDownStyle='DropDownList'
 $targets=@()
 foreach($drive in @('')+$fixed){
  try{
  if($drive -and [IO.DriveInfo]::new($drive).DriveFormat -ne 'NTFS'){continue}
  $path=if($drive){Join-Path $drive '.havis-search'}else{$homeDir}
  $free=[IO.DriveInfo]::new([IO.Path]::GetPathRoot($path)).AvailableFreeSpace/1GB
  $label=if($drive){$path}else{"Implicit ($([IO.Path]::GetPathRoot($path)))"}
  $targets+=$drive
  [void]$storage.Items.Add(('Index + OCR · {0} · {1:N1} GiB liberi' -f $label,$free))
  }catch{continue}
 }
 $storage.DropDownWidth=520
 $storage.SelectedIndex=[array]::IndexOf($targets,[string]$cfg.storage)
 $storageHint=[Windows.Forms.ToolTip]::new()
 $storageHint.SetToolTip($storage,'Discul pentru nume, text și OCR. Schimbarea lui reconstruiește indexul.')
 $history=New-FindField TextBox '' 24 289 590 153
 $history.Multiline=$true;$history.Height=153;$history.ReadOnly=$true;$history.ScrollBars='Vertical'
 $history.Text="Fără statistici salvate. OCR · $($cfg.ocr)"
 if($cfg.catalog){
  $summaryPath=Join-Path $homeDir "summary-$($cfg.catalog).json"
  if(Test-Path -LiteralPath $summaryPath){
   try{$history.Text=(Get-Content -LiteralPath $summaryPath -Raw|ConvertFrom-Json -ErrorAction Stop).text}catch{}
  }
 }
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
 $null=New-FindField Label 'Numele, textul și OCR-ul folosesc același index. Schimbarea discului creează un index nou. Cel vechi rămâne pe disc.' 24 98 600 50
 $watch=New-FindField CheckBox 'Actualizează automat când se schimbă fișierele' 24 150 596 32
 $watch.Checked=if($cfg){[bool]$cfg.watch}else{$true}
 $null=New-FindField Label 'Ritm de indexare' 24 193 181 30
 $power=New-FindField ComboBox '' 210 188 405 35
 $power.DropDownStyle='DropDownList';$power.Name='power'
 $power.Items.AddRange([object[]]@('Echilibrat · pentru uz zilnic','Economic · pauze mai lungi','Rapid · fără pauze suplimentare'))
 $powerKeys=@('balanced','eco','fast')
 $power.SelectedIndex=[Math]::Max(0,[array]::IndexOf($powerKeys,$cfg.power))
 $null=New-FindField Label 'Starea indexului pe discuri' 24 250 590 30
 $hostPanel=$sections[1]
 $head=New-FindField Label 'Ce vrei să găsești?' 24 6 590 42
 $head.Font=$header.Font
 $text=New-FindField CheckBox 'Caută și în conținutul documentelor' 24 56 590 32
 $text.Checked=[bool]$cfg.text
 $null=New-FindField Label 'Numele și căile sunt incluse întotdeauna. Textul extras rămâne pe laptop.' 24 96 590 54
 $null=New-FindField Label 'Recunoaștere text în imagini și PDF-uri scanate' 24 196 590 30
 $ocr=New-FindField ComboBox '' 24 230 590 36
 $ocr.DropDownStyle='DropDownList'
 $profiles=@('off','auto')
 $ocr.Items.AddRange([object[]]@('Oprit','Windows OCR · automat după profilul Windows'))
 if(Test-FindMultiOcr $PSScriptRoot){
 $profiles+="multi6";[void]$ocr.Items.Add("Tesseract · multilingv automat · RO EN FR DE ES IT")
 }
 $tags=& "$env:WINDIR\System32\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -Command '[Windows.Media.Ocr.OcrEngine,Windows.Foundation,ContentType=WindowsRuntime]::AvailableRecognizerLanguages | ForEach-Object {$_.LanguageTag}'
 foreach($tag in $tags){if($tag -match '^[a-zA-Z0-9-]+$'){$profiles+="win-$tag";[void]$ocr.Items.Add("Windows OCR · $tag")}}
 foreach($lang in 'ron','eng'){
 if((Test-Path "C:\Program Files\Tesseract-OCR\tesseract.exe") -and (Test-Path "C:\Program Files\Tesseract-OCR\tessdata\$lang.traineddata")){
 $profiles+="tess-$lang";[void]$ocr.Items.Add("Tesseract · $lang (imagini) + Windows OCR (PDF)")
 }
 }
 $ocr.SelectedIndex=if($cfg.ocr){[array]::IndexOf($profiles,$cfg.ocr)}else{0}
 if($ocr.SelectedIndex -lt 0){
  $ocrNotice=New-FindField Label 'OCR indisponibil · alege un profil sau Oprit' 24 299 545 25
  $ocrNotice.Top=$ocr.Top-29
  $ocrNotice.ForeColor=$signal
  $ocrNotice.BringToFront()
  $ocr.add_SelectedIndexChanged({$ocrNotice.Visible=$ocr.SelectedIndex -lt 0})
 }
 $ocr.Enabled=$text.Checked
 $text.add_CheckedChanged({$ocr.Enabled=$text.Checked})
 $images=New-FindField CheckBox 'OCR și pentru imagini' 24 274 230 32
 $images.Checked=$cfg.images -ne $false
 $null=New-FindField Label 'Pagini OCR / PDF' 283 280 185 27
 $pages=New-FindField NumericUpDown '' 508 276 92 30
 $pages.Maximum=4;$pages.Value=if($null -eq $cfg.pages){4}else{$cfg.pages}
 $null=New-FindField Label 'Limită fișier (MiB)' 24 151 215 30
 $maxMb=New-FindField NumericUpDown '' 250 148 80 30
 $maxMb.Minimum=1;$maxMb.Maximum=8;$maxMb.Value=if($cfg.maxMb){$cfg.maxMb}else{8}
 $null=New-FindField Label 'OCR citește text din imagini și din paginile scanate. Alege 0 pagini pentru a opri OCR-ul în PDF-uri. Fișierele peste limită rămân accesibile după nume. Text simplu până la 2 MiB.' 24 328 590 116
 $hostPanel=$sections[2]
 $exTitle=New-FindField Label 'Ce rămâne în afara indexului?' 24 6 596 42
 $exTitle.Font=$headingFont
 $null=New-FindField Label 'Folosește nume exacte, separate prin virgulă. Regulile se aplică tuturor surselor. Nu introduce căi sau caractere precum * și ?.' 24 54 590 65
 $null=New-FindField Label 'Ignoră complet folderele cu aceste nume' 24 128 600 30
 $skipDirs=New-FindField TextBox ([string]$cfg.skipDirs) 24 162 590 30
 $null=New-FindField Label 'Exclude extensii (de exemplu tmp, log)' 24 218 590 30
 $skipExt=New-FindField TextBox ([string]$cfg.skipExt) 24 253 590 30
 $null=New-FindField Label 'Foldere în care se caută doar după nume' 24 305 590 30
 $nameDirs=New-FindField TextBox ([string]$cfg.nameDirs) 24 340 590 30
 $null=New-FindField Label 'În ultima categorie, Find păstrează numele și calea, fără să citească textul sau să ruleze OCR.' 24 388 590 72
 $hostPanel=$w
 $start=New-FindField Button 'Salvează' ($w.ClientSize.Width-185) ($w.ClientSize.Height-56) 161 40
 $start.Anchor='Bottom,Right'
 $how=New-FindField Label 'Schimbarea surselor sau a conținutului reconstruiește indexul.' 18 ($w.ClientSize.Height-62) 286 60
 $how.Anchor='Bottom,Left'
 $w.add_Shown({$w.Activate();$w.BringToFront()})
 if($owner){
  $state.settingsHistory=$history
  if($state.details){$history.Text=$state.details}
  $w.add_FormClosed({$state.settingsHistory=$null})
 }
 function Update-FindIndexOptions{
 $images.Enabled=$pages.Enabled=$text.Checked -and $ocr.SelectedIndex -gt 0
 $maxMb.Enabled=$nameDirs.Enabled=$text.Checked
 }
 $text.add_CheckedChanged({Update-FindIndexOptions})
 $ocr.add_SelectedIndexChanged({Update-FindIndexOptions})
 Update-FindIndexOptions
 $start.ForeColor=$signal
 $cancel=New-FindField Button 'Anulează' ($w.ClientSize.Width-342) ($w.ClientSize.Height-56) 144 40
 $cancel.Anchor='Bottom,Right'
 $cancel.DialogResult='Cancel';$w.CancelButton=$cancel
 $start.add_Click({
  if($text.Checked -and $ocr.SelectedIndex -lt 0){Switch-FindPage 1;[void][Windows.Forms.MessageBox]::Show('Selectează un profil OCR disponibil sau Oprit.');return}
  $selected=@($rootBox.CheckedItems|Sort-Object -Unique)
  if(!$selected.Count){Switch-FindPage 0;[void][Windows.Forms.MessageBox]::Show('Bifează cel puțin un disc sau folder.');return}
  foreach($location in $selected){
   if($location -notmatch '^[A-Za-z]:\\' -or $location.Substring(0,3) -notin $fixed){[void][Windows.Forms.MessageBox]::Show('Selectează un disc fix local sau un folder de pe el.');return}
   $valid=& $exe check-root $location 2>$null
   if($LASTEXITCODE -ne 0 -or !$valid){[void][Windows.Forms.MessageBox]::Show("Locație inaccesibilă sau exclusă — $location");return}
  }
  $extensions=Convert-FindExclusions $skipExt.Text
  if($null -eq $extensions -or $skipDirs.Text -match '[:\\/*?<>|"]' -or $nameDirs.Text -match '[:\\/*?<>|"]' -or $skipExt.Text -match '[^.,; \p{L}\d_-]'){[void][Windows.Forms.MessageBox]::Show('Folosește nume de foldere și extensii, separate prin virgulă.');return}
  if($storage.SelectedIndex -lt 0){Switch-FindPage 3;[void][Windows.Forms.MessageBox]::Show('Alege discul pentru index.');return}
  if($targets[$storage.SelectedIndex] -ne [string]$cfg.storage -and $cfg.catalog){
   if([Windows.Forms.MessageBox]::Show('Se creează un index nou pe discul ales. Cel vechi rămâne pe disc. Continui?','Find','YesNo') -ne 'Yes'){return}
  }
  try{$null=Get-FindStorage $targets[$storage.SelectedIndex]}catch{[void][Windows.Forms.MessageBox]::Show($w,$_.Exception.Message,'Find');return}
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
  return
 }
 $result=if($owner){$w.ShowDialog($owner)}else{$w.ShowDialog()}
 if($result -eq 'OK'){
  $choice=if($auto.Checked){'*'}else{'selected'}
  $locations=if(!$auto.Checked){@($w.Tag)}
  $next=@{storage=$targets[$storage.SelectedIndex];root=$choice;locations=@($locations);text=$text.Checked;ocr=$(if($text.Checked){$profiles[$ocr.SelectedIndex]}else{'off'});watch=$watch.Checked;skipDirs=$skipDirs.Text.Replace(';',',');skipExt=(Convert-FindExclusions $skipExt.Text);nameDirs=$nameDirs.Text.Replace(';',',');pages=[int]$pages.Value;images=$images.Checked;maxMb=[int]$maxMb.Value}
  $next.power=$powerKeys[$power.SelectedIndex]
  $next.rules=@(foreach($path in @($w.Tag)){
   if($rules[$path] -in 'text','names'){@{path=$path;mode=$rules[$path]}}
  })
  if($choice -eq '*'){
   foreach($rule in $cfg.rules){if($rule.path -match '^[A-Za-z]:\\$' -and $rule.path -notin $fixed){$next.rules+=$rule}}
  }
  $changed=!$cfg
  foreach($path in @($w.Tag)){if((Get-FindRule $cfg $path) -ne (Get-FindRule $next $path)){$changed=$true}}
  foreach($field in 'storage','root','locations','text','skipDirs','skipExt','nameDirs','ocr','pages','images','maxMb'){
   if($cfg -and (Get-FindOption $cfg $field) -ne (Get-FindOption $next $field)){$changed=$true}
  }
  $next.catalog=if($changed){[guid]::NewGuid().ToString('N')}else{$cfg.catalog}
  if(!$owner -or $changed -or $cfg.watch -ne $next.watch -or ($cfg.power -and $cfg.power -ne $next.power) -or (!$cfg.power -and $next.power -ne "balanced")){$selection.next=$next}
 }
 }finally{
  if($owner){$state.settingsHistory=$null}
  foreach($resource in $storageHint,$w,$bodyFont,$headingFont){if($resource){$resource.Dispose()}}
 }
}
if(!$cfg -or $Setup){
 if($Background -and !$cfg){return}
 $selection=@{}
 Show-FindConfiguration $null $selection
 if($CheckSettings){return}
 if($selection.next){$cfg=$selection.next}elseif(!$cfg){return}
}
do{
$pendingConfig=@{}
$env:HAVIS_NAMES_ONLY=$env:FIND_VOLUMES=$env:FIND_INCLUDE=$null
if($cfg.catalog -notmatch '^(source|[a-f0-9]{32})$'){throw 'Invalid catalog'}
$fixed=@(Get-FindDrives)
try{$indexBase=Get-FindStorage $cfg.storage}catch{
 if($Background){throw}
 [void][Windows.Forms.MessageBox]::Show($_.Exception.Message,'Find')
 Show-FindConfiguration $null $pendingConfig
 if(!$pendingConfig.next){return}
 $cfg=$pendingConfig.next
 continue
}
$env:HAVIS_DATA=Join-Path $indexBase $cfg.catalog
$indexSummary=Join-Path $homeDir "summary-$($cfg.catalog).json"
if(!$cfg.text){$env:HAVIS_NAMES_ONLY='1'}
$env:FIND_OCR=if($cfg.text -and $cfg.ocr){$cfg.ocr}else{'off'}
$env:FIND_OCR_UNAVAILABLE=$null
$ocrWarning=''
if($env:FIND_OCR -eq 'multi6' -and !(Test-FindMultiOcr $PSScriptRoot)){
 $env:FIND_OCR_UNAVAILABLE='1'
 $ocrWarning='OCR multilingv indisponibil. Preferința este păstrată. Verifică profilul din Setări.'
}
$prior=@{}
if(Test-Path -LiteralPath $indexSummary){
 try{$prior=(Get-Content -LiteralPath $indexSummary -Raw | ConvertFrom-Json -AsHashtable -ErrorAction Stop).volumes}catch{}
}
function Initialize-FindJobs{
 foreach($job in $volumeJobs){
  $job.ocrWarning=$ocrWarning
  $key=if($job.disk){$job.disk}else{'folder'}
  if($prior -is [Collections.IDictionary] -and $prior[$key]){
   $saved=$prior[$key]
   if("$($saved.previous)" -match '^\d{1,12}$'){
    $job.previous=[long]$saved.previous
    $job.lastFull=$saved.lastFull
    $job.coverage=$saved.coverage
   }
  }
 }
}
$env:FIND_SKIP_DIRS=$cfg.skipDirs
$env:FIND_SKIP_EXT=$cfg.skipExt
$env:FIND_NAME_DIRS=$cfg.nameDirs
$env:FIND_MAX_MB=if($cfg.maxMb){$cfg.maxMb}else{8}
$env:FIND_OCR_PAGES=if($null -eq $cfg.pages){4}else{$cfg.pages}
$env:FIND_OCR_IMAGES=if($cfg.images -eq $false){"0"}else{"1"}
$env:FIND_MODES=$null
$env:FIND_POWER=if($cfg.power -in 'eco','fast'){$cfg.power}else{'balanced'}
$pauseFile=Join-Path $homeDir ('pause-'+[guid]::NewGuid().ToString('N'))
$env:FIND_PAUSE_FILE=$pauseFile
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
   $scope=@($disk)
   if($cfg.root -eq 'selected'){
    $scope=@($cfg.locations|Where-Object {$_.StartsWith($disk,[StringComparison]::OrdinalIgnoreCase)})
    if(!$scope.Count){throw 'Empty source'}
    $psi.Environment['FIND_INCLUDE']=$scope -join '|'
   }
   $psi.Environment['FIND_MODES']=@($scope|ForEach-Object {Get-FindRule $cfg $_}) -join '|'
   $psi.Environment['FIND_INDEX_PROGRESS']='1'
   $psi.ArgumentList.Add($cmd)
   $psi.ArgumentList.Add($disk)
   if($env:FIND_OCR -ne 'off'){$psi.ArgumentList.Add('--ocr')}
   $worker=[Diagnostics.Process]::Start($psi)
   $volumeJobs+=@{process=$worker;disk=$disk;next=$worker.StandardOutput.ReadLineAsync();done=$false;error=$false;watch=$cfg.watch;dir=$psi.Environment["HAVIS_DATA"]}
   try{$worker.PriorityClass=if($env:FIND_POWER -eq 'eco'){'Idle'}else{'BelowNormal'}}catch{}
  }
  Save-FindJson $configPath $cfg
  Initialize-FindJobs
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
$psi.Environment['FIND_INDEX_PROGRESS']='1'
   $psi.ArgumentList.Add($cmd)
$psi.ArgumentList.Add($cfg.root)
if($env:FIND_OCR -ne 'off'){$psi.ArgumentList.Add('--ocr')}
$writer=[Diagnostics.Process]::Start($psi)
try{
 try{$writer.PriorityClass=if($env:FIND_POWER -eq 'eco'){'Idle'}else{'BelowNormal'}}catch{}
 $volumeJobs=@(@{process=$writer;disk='';next=$writer.StandardOutput.ReadLineAsync();done=$false;error=$false;watch=$cfg.watch;dir=$env:HAVIS_DATA})
 if(!$UseProject){Save-FindJson $configPath $cfg}
 Initialize-FindJobs
 & (Join-Path $PSScriptRoot desktop.ps1) -Hud:(!$Window) -Resident:(!$Window) -Background:$Background -FindRoot $cfg.root -VolumeJobs $volumeJobs
}finally{
 if(!$writer.HasExited -and !$writer.WaitForExit(600)){$writer.Kill();$writer.WaitForExit()}
 $writer.Dispose()
}
}
if([IO.File]::Exists($pauseFile)){[IO.File]::Delete($pauseFile)}
if($pendingConfig.next){
 $cfg=$pendingConfig.next
 $Background=$false
}
}while($pendingConfig.next)
