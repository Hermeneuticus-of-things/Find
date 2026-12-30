#requires -Version 7.0
param([ValidateSet('ro','en','fr','de','es')][string]$Language=$(if($env:HAVIS_UI_LANG){$env:HAVIS_UI_LANG}else{'ro'}),[switch]$CheckList,[switch]$SelfTest,[switch]$Demo,[switch]$Hud,[switch]$Resident,[switch]$Background,[string]$FindRoot,[object[]]$VolumeJobs=@())
$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
$exe=Join-Path $PSScriptRoot 'target/debug/havis-search-core.exe'
$store=$env:HAVIS_DATA
if($SelfTest){
 $base=Join-Path $PSScriptRoot ('fixtures/run-'+[guid]::NewGuid())
 $docs=New-Item -ItemType Directory (Join-Path $base docs)
 $store=Join-Path $base store
 Set-Content (Join-Path $docs.FullName 'nebula.txt') 'Zăpadă la munte'
 $previous=$env:HAVIS_DATA
 $model=$env:HAVIS_MODEL
 try{
 $env:HAVIS_DATA=$store
 $env:HAVIS_MODEL=$null
 & $exe index $docs.FullName|Out-Null
 if($LASTEXITCODE){throw 'fixture index'}
 }finally{$env:HAVIS_DATA=$previous;$env:HAVIS_MODEL=$model}
}
if(!$store -or ![IO.Path]::IsPathFullyQualified($store)){throw 'HAVIS_DATA'}
$words=@{
 ro='Nume|Text exact|Hibrid|Semantic|Filtre|Aproximativ|Cale|Tip|Scor|Rezultate|Căutare indisponibilă|Caută'
 en='Names|Exact text|Hybrid|Semantic|Filters|Fuzzy|Path|Type|Score|Results|Search unavailable|Search'
 fr='Noms|Texte exact|Hybride|Sémantique|Filtres|Approximatif|Chemin|Type|Score|Résultats|Recherche indisponible|Chercher'
 de='Namen|Exakter Text|Hybrid|Semantik|Filter|Unscharf|Pfad|Typ|Wertung|Treffer|Suche nicht verfügbar|Suchen'
 es='Nombres|Texto exacto|Híbrido|Semántico|Filtros|Aproximado|Ruta|Tipo|Puntos|Resultados|Búsqueda no disponible|Buscar'
}

[Windows.Forms.Application]::EnableVisualStyles()
. (Join-Path $PSScriptRoot find-style.ps1)
$form=[FindWindow]::new()
Set-FindWindowIcon $form
$form.Text='Find'
$form.StartPosition='CenterScreen'
$form.ClientSize=[Drawing.Size]::new(900,510)
$form.MinimumSize=[Drawing.Size]::new(680,360)
$form.BackColor=[Drawing.Color]::FromArgb(246,248,251)
$form.ForeColor=[Drawing.Color]::FromArgb(23,43,65)
$form.Font=[Drawing.Font]::new('Segoe UI',10)
$form.KeyPreview=$true
function Add-HavisControl($control,$x,$y,$w,$h,$anchor){
 $control.SetBounds($x,$y,$w,$h)
 $control.Anchor=$anchor
 $form.Controls.Add($control)
 return $control
}
$title=Add-HavisControl ([Windows.Forms.Label]::new()) 18 12 330 34 'Top,Left'
$title.Text='Find'
$title.Font=[Drawing.Font]::new('Segoe UI Semibold',15)
$locale=Add-HavisControl ([Windows.Forms.ComboBox]::new()) 732 14 150 30 'Top,Right'
$locale.DropDownStyle='DropDownList'
$locale.Items.AddRange([object[]]@('Română','English','Français','Deutsch','Español'))
$locale.SelectedIndex=[array]::IndexOf(@('ro','en','fr','de','es'),$Language)
$box=Add-HavisControl ([Windows.Forms.TextBox]::new()) 20 55 862 34 'Top,Left,Right'
$box.Font=[Drawing.Font]::new('Segoe UI',12)
$box.MaxLength=512
$names=Add-HavisControl ([Windows.Forms.CheckBox]::new()) 20 94 204 30 'Top,Left'
$inside=Add-HavisControl ([Windows.Forms.CheckBox]::new()) 233 94 235 30 'Top,Left'
$appsButton=Add-HavisControl ([Windows.Forms.CheckBox]::new()) 470 94 160 30 'Top,Left'
foreach($toggle in $appsButton,$names,$inside){
 $toggle.Appearance='Button';$toggle.FlatStyle='Flat';$toggle.TextAlign='MiddleCenter'
 $toggle.Cursor=[Windows.Forms.Cursors]::Hand
}
$names.Checked=$inside.Checked=$true
$list=Add-HavisControl ([FindResults]::new()) 20 134 862 328 'Top,Bottom,Left,Right'
$list.View='Details'
$list.FullRowSelect=$true
$list.HideSelection=$false
foreach($colWidth in 195,230,76,90,145){[void]$list.Columns.Add('', $colWidth)}
$list.ShowItemToolTips=$true
$list.MultiSelect=$false
$list.HeaderStyle='Clickable'
$status=Add-HavisControl ([Windows.Forms.Label]::new()) 20 474 862 27 'Bottom,Left,Right'
$preview=Add-HavisControl ([Windows.Forms.RichTextBox]::new()) 20 355 862 106 'Bottom,Left,Right'
$preview.ReadOnly=$true
$preview.DetectUrls=$false
$preview.Visible=$false
function Show-HavisContext($row){
 $preview.Clear()
 foreach($s in $row.Tag){
 $preview.SelectionColor=$form.ForeColor
  $prefix=("$($s.line)   "+$s.before) -replace '[\r\n\t]',' '
 $preview.AppendText($prefix)
 $preview.SelectionColor=$signal
 $preview.AppendText($s.match)
 $preview.SelectionColor=$form.ForeColor
 $preview.AppendText(($s.after -replace '[\r\n\t]',' ')+[Environment]::NewLine)
 }
 $preview.Select(0,0)
 $preview.ScrollToCaret()
}
$list.add_SelectedIndexChanged({if($preview.Visible -and $list.SelectedIndices.Count){Show-HavisContext $list.Items[$list.SelectedIndices[0]]}})
$state=@{pending=$false;task=$null;seq=0;revision=0;sent=0;watch=[Diagnostics.Stopwatch]::StartNew();delay=[Diagnostics.Stopwatch]::StartNew()}
function Set-HavisLocale{
 $code=@('ro','en','fr','de','es')[$locale.SelectedIndex]
 $state.words=$words[$code].Split('|')
 $appsButton.Text=@('Programe','Apps','Applications','Programme','Programas')[$locale.SelectedIndex]
 $names.Text=@('Nume și căi','Names && paths','Noms et chemins','Namen und Pfade','Nombres y rutas')[$locale.SelectedIndex]
 $inside.Text=@('Conținut','Contents','Contenu','Inhalt','Contenido')[$locale.SelectedIndex]
 $box.PlaceholderText=@('Scrie un cuvânt…','Type a word…','Saisissez un mot…','Wort eingeben…','Escribe una palabra…')[$locale.SelectedIndex]
 $headers=@('Nume|Folder|Ext.|Mărime|Modificat','Name|Folder|Ext.|Size|Modified','Nom|Dossier|Ext.|Taille|Modifié','Name|Ordner|Typ|Größe|Geändert','Nombre|Carpeta|Ext.|Tamaño|Modificado')[$locale.SelectedIndex].Split('|')
 foreach($i in 0..4){$list.Columns[$i].Text=$headers[$i]}
 $status.Text='Ctrl+L   ·   Esc'
}
Set-HavisLocale
$locale.add_SelectedIndexChanged({Set-HavisLocale})
# Arke 0.15.2 system palette, independent WinForms rendering.
. (Join-Path $PSScriptRoot find-controls.ps1)
$form.Font=[Drawing.Font]::new('Segoe UI Variable Text',10)
$locale.SelectedIndex=[array]::IndexOf(@('ro','en','fr','de','es'),$ui.language)
$appsButton.Checked=[bool]$ui.apps
$inside.Enabled=$env:HAVIS_NAMES_ONLY -ne '1'
$inside.Checked=$inside.Enabled
if(!$inside.Enabled){
 $hint=[Windows.Forms.ToolTip]::new()
 $hint.SetToolTip($inside,'Activează conținutul din Folder și indexare.')
}
Set-FindColors
if($Hud){
 $form.SuspendLayout()
 $form.MinimumSize=[Drawing.Size]::Empty
 $form.FormBorderStyle='None'
 $form.TopMost=$true
 $form.StartPosition='Manual'
 $area=[Windows.Forms.Screen]::FromPoint([Windows.Forms.Cursor]::Position).WorkingArea
 $width=[Math]::Min(720,$area.Width-32)
 $form.ClientSize=[Drawing.Size]::new($width,68)
 $form.Location=[Drawing.Point]::new(($area.Left+($area.Width-$width)/2),($area.Top+$area.Height*0.23))
 $form.BackColor=$overlay
 foreach($c in $appsButton,$names,$inside,$locale,$preview,$status){$c.Hide()}
 foreach($c in $title,$box,$list,$status){$c.Anchor='Top,Left'}
 $title.SetBounds(18,18,34,32)
 $title.Text=[char]0xE721
 $title.Font=[Drawing.Font]::new('Segoe MDL2 Assets',17)
 $title.ForeColor=$signal
 $box.BorderStyle='None'
 $box.BackColor=$surface
 $box.Font=[Drawing.Font]::new('Segoe UI Variable Text',17)
 $box.SetBounds(76,([Math]::Max(10,[int]((68-$box.PreferredHeight)/2))),($width-240),36)
 $exitHud=Add-HavisControl ([Windows.Forms.Button]::new()) ($width-60) 16 48 34 'Top,Left'
 $exitHud.Text='Esc'
 $exitHud.FlatStyle='Flat'
 $exitHud.FlatAppearance.BorderSize=0
 $exitHud.add_Click({if($Resident){$form.Hide()}else{$form.Close()}})
 $list.SetBounds(8,68,($width-16),0)
 $list.HeaderStyle='Clickable'
 $list.BorderStyle='None'
 $list.MultiSelect=$false
 $list.Font=[Drawing.Font]::new('Segoe UI Variable Text',10)
 $list.Columns[1].Width=200


 $form.ResumeLayout()
}
$settingsButton=Add-HavisControl ([Windows.Forms.Button]::new()) 676 12 40 34 'Top,Right'
$settingsButton.Text=[char]0xE713
$settingsButton.Font=[Drawing.Font]::new('Segoe MDL2 Assets',13)
$settingsButton.FlatStyle='Flat';$settingsButton.FlatAppearance.BorderSize=0
$expand=Add-HavisControl ([Windows.Forms.Button]::new()) 630 12 38 34 'Top,Right'
$expand.Text=[char]0xE71C
$expand.Font=$settingsButton.Font
$expand.FlatStyle='Flat';$expand.FlatAppearance.BorderSize=0
$extension=Add-HavisControl ([Windows.Forms.TextBox]::new()) 18 105 145 28 'Top,Left'
$extension.PlaceholderText='pdf, docx, txt'
$sortBy=Add-HavisControl ([Windows.Forms.ComboBox]::new()) 175 104 172 30 'Top,Left'
$age=Add-HavisControl ([Windows.Forms.ComboBox]::new()) 358 104 150 30 'Top,Left'
foreach($c in $sortBy,$age){$c.DropDownStyle='DropDownList'}
$sortBy.Items.AddRange([object[]]@('A → Z','Z → A','📅 ↓','KB ↓','KB ↑','.ext'))
$age.Items.AddRange([object[]]@('∞','24 h','7 × 24 h','30 × 24 h','365 × 24 h'))
$age.SelectedIndex=$sortBy.SelectedIndex=0
$state.expanded=$false
$extension.Hide();$sortBy.Hide();$age.Hide()
if($Hud){
 $settingsButton.Anchor=$expand.Anchor='Top,Left'
 $settingsButton.Top=$expand.Top=16
 $appsButton.SetBounds(18,66,145,32)
 $names.SetBounds(172,66,170,32)
 $inside.SetBounds(351,66,155,32)
 Set-FindWidth
}
Set-FindColors
if($Resident){
 Add-Type -Path (Join-Path $PSScriptRoot FindKey.cs) -ReferencedAssemblies System.Windows.Forms,System.Windows.Forms.Primitives,System.ComponentModel.Primitives
 if(!(Set-FindKey $ui.key)){
 if($Background -and (Get-Process pwsh | Where-Object {$_.Id -ne $PID -and $_.MainWindowTitle -eq "Find"})){return}
 [void][Windows.Forms.MessageBox]::Show("Find · $($ui.key)","Find")
 }
}
function Add-FindColumns($strip){
 foreach($i in 0..4){
  $entry=$strip.Items.Add($list.Columns[$i].Text)
  $entry.Tag=$i;$entry.Checked=[bool]$ui.columns[$i]
  $entry.add_Click({
   param($sender,$event)
   $idx=[int]$sender.Tag
   if($ui.columns[$idx] -and @($ui.columns|Where-Object {$_}).Count -eq 1){return}
   $ui.columns[$idx]=!$ui.columns[$idx]
   Set-FindColumns
   Save-FindUI
  })
 }
}
function Set-FindColumns{
 $state.adjustColumns=$true
 try{
  $free=[Math]::Max(200,$list.Width-24)
  $sum=0
  foreach($i in 0..4){if($ui.columns[$i]){$sum+=[int]$ui.colWidths[$i]}}
  foreach($i in 0..4){
   $list.Columns[$i].Width=if(!$ui.columns[$i]){0}else{[Math]::Max(50,[int][Math]::Floor($free*$ui.colWidths[$i]/[Math]::Max(1,$sum)))}
   foreach($strip in $columnMenu,$columnsGroup.DropDown){if($strip -and $strip.Items.Count -ge 5){$strip.Items[$i].Checked=$ui.columns[$i]}}
  }
 }finally{$state.adjustColumns=$false}
}
function Add-FindHeaderMenu{
 Add-FindColumns $columnMenu
 $resetWidths=$columnMenu.Items.Add(@('Resetează lățimile','Reset widths','Réinitialiser les largeurs','Breiten zurücksetzen','Restablecer anchos')[$locale.SelectedIndex])
 $resetWidths.add_Click({$ui.colWidths=@(195,230,76,90,145);Set-FindColumns;Save-FindUI})
}
$columnMenu=[Windows.Forms.ContextMenuStrip]::new()
Add-FindHeaderMenu
New-FindMenus
$list.add_ColumnWidthChanged({param($source,$e)
 if(!$state.adjustColumns -and $ui.columns[$e.ColumnIndex] -and $list.Columns[$e.ColumnIndex].Width -ge 35){
  foreach($i in 0..4){if($ui.columns[$i]){$ui.colWidths[$i]=[Math]::Max(35,$list.Columns[$i].Width)}}
  Save-FindUI
 }
})
Set-FindColumns
if($Hud){
 $form.MinimumSize=[Drawing.Size]::new(540,68)
 $form.Grip=$true
 $form.add_Resize({
  if($form.WindowState -ne 'Normal' -or $state.layout){return}
  $script:width=$form.ClientSize.Width
  $box.Width=$width-240;$exitHud.Left=$width-54;$settingsButton.Left=$width-96;$expand.Left=$width-134
  $list.Width=$width-16
  $list.Height=[Math]::Max(0,$form.ClientSize.Height-$list.Top-32)
  $status.SetBounds(18,($list.Bottom+4),($width-32),24)
  Set-FindColumns
 })
 $form.add_ResizeEnd({
  $ui.width=$form.ClientSize.Width
  if($list.VirtualListSize -and $list.Height -ge 60){$ui.height=$list.Height}
  Save-FindUI
 })
}
$state.rows=@{}
$state.apps=@()
$state.sort='name'
$state.pages=[Collections.Generic.Queue[int]]::new()
$state.waiting=@{}
function Get-FindVirtualItem($sender,$event){
 $i=$event.ItemIndex
 $idx=$i-$state.apps.Count
 if($idx -lt 0){$item=$state.apps[$i]}
 elseif($state.rows.ContainsKey($idx)){$item=$state.rows[$idx]}
 else{
  $item=[Windows.Forms.ListViewItem]::new('.')
  $page=$idx-($idx%32)
  if(!$state.waiting.ContainsKey($page)){$state.waiting[$page]=$true;$state.pages.Enqueue($page)}
 }
 # Virtual ListView requests every subitem, including zero-width columns.
 if(!$item){$item=[Windows.Forms.ListViewItem]::new('-')}
 while($item.SubItems.Count -lt $sender.Columns.Count){[void]$item.SubItems.Add('')}
 $event.Item=$item
}
$list.add_RetrieveVirtualItem({param($sender,$event) Get-FindVirtualItem $sender $event})
$list.VirtualMode=$true
$list.add_ColumnClick({
 param($sender,$e)
 $key=@('name','path','ext','size','mtime')[$e.Column]
 $state.sort=if($state.sort -eq $key){"-$key"}else{$key}
 Request-HavisSearch
})
$list.add_DoubleClick({Open-FindParent})
$actions=[Windows.Forms.ContextMenuStrip]::new()
$openLocation=$actions.Items.Add(@('Arată în folder','Show in folder','Afficher dans le dossier','Im Ordner anzeigen','Mostrar en carpeta')[$locale.SelectedIndex])
$openLocation.add_Click({Open-FindParent})
$copyLocation=$actions.Items.Add(@('Copiază calea','Copy full path','Copier le chemin','Pfad kopieren','Copiar ruta')[$locale.SelectedIndex]+"    Ctrl+Shift+C")
$copyLocation.add_Click({Copy-FindPath})
$copyName=$actions.Items.Add('Name')
$copyFolder=$actions.Items.Add('Folder')
$copyDetails=$actions.Items.Add('Details')
function Copy-FindField($field){
 if(!$list.SelectedIndices.Count){return}
 $row=$list.Items[$list.SelectedIndices[0]]
 if(!$row.Name){return}
 if($field -eq 'name'){$text=$row.Text}
 elseif(!$row.ToolTipText){return}
 elseif($field -eq 'folder'){$text=[IO.Path]::GetDirectoryName($row.ToolTipText)}
 elseif($field -eq 'details'){$text=($row.SubItems|ForEach-Object {$_.Text}) -join [char]9}
 else{$text=$row.ToolTipText}
 if($text){try{[Windows.Forms.Clipboard]::SetText($text)}catch{$status.Text=$_.Exception.Message}}
}
$copyName.add_Click({Copy-FindField name})
$copyFolder.add_Click({Copy-FindField folder})
$copyDetails.add_Click({Copy-FindField details})
$list.ContextMenuStrip=$actions
$actions.add_Opening({param($sender,$e)
 $pt=$list.PointToClient([Windows.Forms.Cursor]::Position)
 if($pt.Y -ge 0 -and $pt.Y -lt ($list.Font.Height+12)){
  $e.Cancel=$true
  $columnMenu.Show($list,$pt)
  return
 }
 if(!$list.SelectedIndices.Count){$e.Cancel=$true;return}
 $selected=$list.Items[$list.SelectedIndices[0]]
 if(!$selected.Name){$e.Cancel=$true;return}
 $idx=$locale.SelectedIndex
 $copyName.Text=@('Copiază numele','Copy name','Copier le nom','Name kopieren','Copiar nombre')[$idx]
 $copyFolder.Text=@('Copiază calea folderului','Copy folder path','Copier le chemin du dossier','Ordnerpfad kopieren','Copiar ruta de carpeta')[$idx]
 $copyDetails.Text=@('Copiază detaliile rândului','Copy row details','Copier la ligne','Zeile kopieren','Copiar fila')[$idx]
 $file=[bool]$selected.ToolTipText
 $copyFolder.Available=$copyLocation.Available=$copyDetails.Available=$file
 $openLocation.Text=if($file){@('Arată în folder','Show in folder','Afficher dans le dossier','Im Ordner anzeigen','Mostrar en carpeta')[$idx]}else{@('Deschide aplicația','Open app','Ouvrir l''application','App öffnen','Abrir aplicación')[$idx]}
})
Set-FindColors
function Copy-FindPath{Copy-FindField path}
function New-FindResult($hit){
 if(!$hit){return [Windows.Forms.ListViewItem]::new('—')}
 $full=([string]$hit.path).Replace('/','\')
 if($FindRoot -and $FindRoot -ne '*'){$full=[IO.Path]::Combine($FindRoot,$full)}
 $row=[Windows.Forms.ListViewItem]::new([IO.Path]::GetFileName($full))
 $row.Name=[string]$hit.path
 $row.ToolTipText=$full
 $row.Tag=$hit.snippets
 [void]$row.SubItems.Add([IO.Path]::GetDirectoryName($full))
 [void]$row.SubItems.Add([IO.Path]::GetExtension($full))
 $bytes=[double]$hit.size
 $size=if($bytes -ge 1GB){'{0:N1} GB' -f ($bytes/1GB)}elseif($bytes -ge 1MB){'{0:N1} MB' -f ($bytes/1MB)}elseif($bytes -ge 1KB){'{0:N1} KB' -f ($bytes/1KB)}else{"$bytes B"}
 [void]$row.SubItems.Add([string]$size)
 try{$date=[DateTimeOffset]::FromUnixTimeSeconds([long]$hit.modified).LocalDateTime.ToString('dd.MM.yyyy HH:mm')}catch{$date='—'}
 [void]$row.SubItems.Add($date)
 return $row
}
function Resize-HavisHud{
 if(!$Hud){return}
 $count=[Math]::Min([int]$ui.limit,$list.VirtualListSize)
 $offset=if($state.expanded){146}else{68}
 $list.Top=$offset
 $state.layout=$true
 $desired=if($ui.height -ge 60){[int]$ui.height}else{27*$count+34}
 $list.Height=if($count){[Math]::Min($desired,[Math]::Max(80,$area.Bottom-$form.Top-$offset-40))}else{0}
 $status.SetBounds(18,($offset+4+$list.Height),($width-32),24)
 $status.Visible=$box.Text.Length -gt 0 -or $state.expanded -or $state.busy
 $form.ClientSize=[Drawing.Size]::new($width,$(if($box.Text.Length -or $state.expanded -or $state.busy){$offset+32+$list.Height}else{$offset}))
 $state.layout=$false
}
$expand.add_Click({
 $state.expanded=!$state.expanded
 foreach($c in $extension,$sortBy,$age){$c.Visible=$state.expanded}
 if($Hud){$appsButton.Visible=$names.Visible=$inside.Visible=$state.expanded}else{
 $list.Top=if($state.expanded){174}else{134}
 $extension.Top=$sortBy.Top=$age.Top=137
 }
 Request-HavisSearch
})
$extension.add_TextChanged({Request-HavisSearch})
$age.add_SelectedIndexChanged({Request-HavisSearch})
$sortBy.add_SelectedIndexChanged({$state.sort=@('name','-name','-mtime','-size','size','ext')[$sortBy.SelectedIndex];Request-HavisSearch})
$programs=@()
if(!$SelfTest -and (Get-Command Get-StartApps -ErrorAction SilentlyContinue)){
 $programs=@(Get-StartApps|Sort-Object Name -Unique)
}
$psi=[Diagnostics.ProcessStartInfo]::new($exe,"host desktop")
$psi.UseShellExecute=$false
$psi.CreateNoWindow=$true
$psi.RedirectStandardInput=$true
$psi.RedirectStandardOutput=$true
$psi.StandardInputEncoding=[Text.UTF8Encoding]::new($false)
$psi.StandardOutputEncoding=[Text.UTF8Encoding]::new($false)
$psi.Environment['HAVIS_DATA']=$store
if($SelfTest){[void]$psi.Environment.Remove('HAVIS_MODEL')}
$proc=if(!$VolumeJobs.Count -or $FindRoot -eq '*'){[Diagnostics.Process]::Start($psi)}
function Request-HavisSearch{
 $state.revision++
 $state.delay.Restart()
 $state.pending=$true
 $list.VirtualListSize=0
 $state.rows.Clear();$state.apps=@();$state.pages.Clear();$state.waiting.Clear()
 $preview.Clear()
 $preview.Visible=!$Hud -and !$state.expanded -and $inside.Checked -and !$names.Checked
 if($Hud){Resize-HavisHud}else{$list.Height=if(!$state.expanded -and $inside.Checked -and !$names.Checked){$preview.Top-$list.Top-8}else{$status.Top-$list.Top-12}}
 $status.Text='…'
}
function Reset-FindReader{
 $state.task=$null
 if($proc -and !$proc.HasExited){$proc.Kill()}
 $state.restartAt=[Environment]::TickCount64+1000
 $status.Text=$state.words[10]
}
function Convert-FindExtensions([string]$raw){
 if([string]::IsNullOrWhiteSpace($raw)){return ''}
 if($raw.Length -gt 1024){return $null}
 $parts=[Collections.Generic.List[string]]::new()
 foreach($part in $raw.Split(',')){
  $value=$part.Trim()
  if($value -notmatch '^\.[\p{L}\d_-]+$|^[\p{L}\d_-]+$'){return $null}
  $parts.Add($value.TrimStart('.'))
 }
 $result=$parts -join ','
 if([Text.Encoding]::UTF8.GetByteCount($result) -gt 256){return $null}
 return $result
}
function Format-FindRatio([long]$count,[long]$total){
 if($total -le 0){return '—'}
 return ('{0}/{1} ({2:N1}%)' -f $count,$total,(100.0*$count/$total))
}
function Get-FindProgress($job){
 $s=$job.stats
 $phase=if($job.error){'Eroare'}elseif($job.offline){'Offline'}elseif($job.paused){'Pauză'}elseif(!$job.done){'Indexare'}elseif($job.watch){'Monitorizare'}else{'Finalizat'}
 $ocr=if(!$env:FIND_OCR -or $env:FIND_OCR -eq 'off'){'oprit'}else{"$env:FIND_OCR · $(Format-FindRatio $s.nonempty $s.attempts)"}
 $short="$($job.disk) $phase · $([long]$s.visited) · OCR $ocr"
 $detail=@(
  $short
  if($job.ocrWarning){$job.ocrWarning}
  if($s.elapsed_ms -gt 0 -and $s.visited -gt 0){
   "Viteză medie · $([math]::Round(1000.0*$s.visited/$s.elapsed_ms,1)) fișiere/s"
  }
  if($job.coverage){"Indexate fără erori de extracție la ultima scanare completă · $($job.coverage)"}
  if($s){
   "Verificate $($s.visited) · reutilizate $($s.reused) · omise $($s.skipped)"
   "Fișiere cu text / extracții încercate $(Format-FindRatio $s.text_files $s.extracted)"
   "OCR cu text / imagini și pagini încercate · $ocr"
   "Erori totale $($s.failed) · durată $([math]::Round($s.elapsed_ms/1000,1)) s"
  }
  if($job.last){"Ultima actualizare $($job.last)"}
  if($job.lastFull){"Ultima scanare completă $($job.lastFull)"}
  if(!$job.done -and !$job.error -and !$job.offline -and !$job.paused){
   if($s.full -and $job.previous -gt $s.visited -and $s.visited -ge 100 -and $s.elapsed_ms -ge 5000){
    $seconds=[math]::Ceiling(($job.previous-$s.visited)*($s.elapsed_ms/1000.0)/$s.visited)
    "Estimare după ultima scanare · $(Format-FindRatio $s.visited $job.previous) · ~ $seconds s rămase"
   }else{'Total și timp rămas încă necunoscute'}
  }
 )
 @{short=$short;detail=($detail -join [Environment]::NewLine)}
}
function Save-FindSummary{
  $volumes=@{}
  if($prior -is [Collections.IDictionary]){foreach($key in $prior.Keys){$volumes[$key]=$prior[$key]}}
  foreach($entry in $VolumeJobs){
   $key=if($entry.disk){$entry.disk}else{'folder'}
   $volumes[$key]=@{previous=$entry.previous;lastFull=$entry.lastFull;coverage=$entry.coverage}
  }
  try{Save-FindJson $indexSummary @{text=$state.details;volumes=$volumes};$state.saveSummary=$false}catch{$state.details+=' · Statistici nesalvate'}
}
function Read-FindIndexJobs{
 $dirty=$false
 foreach($job in $VolumeJobs){
  if(!$job.next -or !$job.next.IsCompleted){continue}
  try{
   $line=$job.next.GetAwaiter().GetResult()
   if(!$line){
    $job.next=$null
    if(!$job.done -or $job.watch -or ($job.process.HasExited -and $job.process.ExitCode -ne 0)){$job.error=$true;$job.done=$true}
    continue
   }
   $job.next=$job.process.StandardOutput.ReadLineAsync()
   try{
    $msg=ConvertFrom-Json $line -ErrorAction Stop
    if($msg.state -eq 'resumed'){$job.paused=$false;$dirty=$true;continue}
    if($msg.state -notin 'progress','offline' -and $null -eq $msg.full -and !$msg.paused){throw 'Invalid status'}
   }catch{$job.error=$true;$dirty=$true;continue}
   $job.error=$false
   $wasOffline=$job.offline -or $job.paused
   $job.offline=$msg.state -eq 'offline'
   if($job.offline){$job.done=$false;continue}
   $job.paused=[bool]$msg.paused
   if($job.paused){$dirty=$true;continue}
   if($wasOffline){$state.retryAt=[Environment]::TickCount64+1000}
   $job.stats=$msg
   $job.done=$msg.state -ne 'progress'
   if($job.done){
    $job.last=[DateTime]::Now.ToString('yyyy-MM-dd HH:mm:ss')
    if($msg.full){
     $job.previous=[long]$msg.visited
     $total=if($null -ne $msg.indexed){[long]$msg.indexed}else{[long]$msg.changed+[long]$msg.reused}
     $job.coverage=Format-FindRatio ([math]::Max([long]0,($total-[long]$msg.outstanding))) $total
     $job.lastFull="$($job.last) · catalog $total · omise $($msg.skipped) · $([math]::Round($msg.elapsed_ms/1000,1)) s · text $(Format-FindRatio $msg.text_files $msg.extracted) · OCR $(Format-FindRatio $msg.nonempty $msg.attempts)"}
    $dirty=$true
    if(!$job.ready){$job.ready=$true;$state.restarts=0;if($box.Text.Length){$state.retryAt=1}}
   }
  }catch{$job.next=$null;$job.error=$true;$job.done=$true}
 }
 if($dirty){$state.saveSummary=$true}
 if(!$dirty -and [Environment]::TickCount64 -lt $state.nextProgress){return}
 $state.nextProgress=[Environment]::TickCount64+1000
 $items=@(foreach($job in $VolumeJobs){Get-FindProgress $job})
 $state.progress=$items.short -join '  '
 $state.details=$items.detail -join ([Environment]::NewLine*2)
 if($state.settingsHistory -and !$state.settingsHistory.IsDisposed -and !$state.settingsHistory.Focused -and $state.settingsHistory.Text -ne $state.details){
  $state.settingsHistory.Text=$state.details
 }
 if($state.indexView -and !$state.indexView.IsDisposed -and !$state.indexView.SelectionLength){
  $display="$store$([Environment]::NewLine)$($state.details)"
  if($state.indexView.Text -ne $display){$state.indexView.Text=$display}
 }
 if($tray){$tray.Text=$state.progress.Substring(0,[Math]::Min(63,$state.progress.Length))}
 if($script:indexItem){$script:indexItem.ToolTipText=$state.details}
 if($state.saveSummary -and $indexSummary -and !$SelfTest -and !$CheckList -and [Environment]::TickCount64 -ge $state.nextSave){
  $state.nextSave=[Environment]::TickCount64+10000
  Save-FindSummary
 }
 $busy=@($VolumeJobs|Where-Object {!$_.done -or $_.error}).Count -gt 0
 if($busy -ne $state.busy){$state.busy=$busy;Resize-HavisHud}
 if(!$box.Text.Length -and !$state.expanded){$status.Text=$state.progress}
}
function Update-HavisResults{
 if($VolumeJobs.Count){
  Read-FindIndexJobs
  $progress=$state.progress
  if($FindRoot -ne '*' -and !$VolumeJobs[0].ready){return}
 }
 if($state.rebuildMenu){
  $state.rebuildMenu=$false
  $menu.Dispose();$columnMenu.Items.Clear();Add-FindHeaderMenu;New-FindMenus;Set-FindColors
 }
 if(!$proc -or $proc.HasExited){
  if([Environment]::TickCount64 -lt $state.restartAt){return}
  $state.restartAt=[Environment]::TickCount64+5000
  if($state.restarts -ge 3){$status.Text=$state.words[10];return}
  if($proc){$proc.Dispose();$script:proc=$null}
  $state.restarts++
  $script:proc=[Diagnostics.Process]::Start($psi)
  Request-HavisSearch
  return
 }
 if($form.Visible -and $state.retryAt -and $state.retryAt -lt [Environment]::TickCount64 -and !$state.task){
  $state.retryAt=$null
  if($box.Text.Length -and !$list.ContainsFocus -and (!$list.TopItem -or $list.TopItem.Index -eq 0)){$state.pending=$true}
 }
 if($proc.HasExited){$status.Text=$state.words[10];return}
 if($null -ne $state.task){
 if(!$state.task.IsCompleted){
 if($state.watch.Elapsed.TotalSeconds -gt 30){Reset-FindReader}
 return
 }
 $response=ConvertFrom-Json $state.task.GetAwaiter().GetResult()
 if(!$response){Reset-FindReader;return}
 $state.restarts=0
 $state.task=$null
 if($state.sent -eq $state.revision -and $response.id -eq $state.seq){
 if($VolumeJobs.Count -and ($VolumeJobs | Where-Object {!$_.done -and !$_.offline -and !$_.paused -and !$_.error})){
  $state.retryAt=[Environment]::TickCount64+2000
 }
 if($response.error){$state.waiting.Clear();$status.Text=$state.words[10];return}
 $list.BeginUpdate()
 try{
  if(!$state.pageRequest){
   $list.VirtualListSize=0
   $state.rows.Clear();$state.pages.Clear();$state.waiting.Clear()
   $state.apps=@()
   if(!$response.result.extensionQuery -and $appsButton.Checked -and ($box.Text.Trim() -or $state.expanded) -and $box.Text -notmatch '(?:^|\s)\.[\p{L}\p{N}_+-]+(?:\.[\p{L}\p{N}_+-]+)*(?:\s|$)' -and !($state.expanded -and $extension.Text.Trim())){
    foreach($app in $programs){
     if($app.Name.IndexOf($box.Text.Trim(),[StringComparison]::OrdinalIgnoreCase) -ge 0){
      $appRow=[Windows.Forms.ListViewItem]::new([string]$app.Name)
      $appRow.Tag=$app.AppID;$appRow.Name='program';[void]$appRow.SubItems.Add('App')
      $state.apps+=@($appRow)
     }
    }
   }
  }
  $first=[int]$response.result.offset
  $index=$first
  if($state.rows.Count -gt 1024){$state.rows.Clear();$state.waiting.Clear()}
  foreach($hit in $response.result.hits){
   $row=New-FindResult $hit
   $state.rows[$index]=$row
   if($index -eq 0 -and $inside.Checked -and !$names.Checked){Show-HavisContext $row}
   $index++
  }
  $state.waiting.Remove($first)
  if(!$state.pageRequest){$list.VirtualListSize=[int]$response.result.total+$state.apps.Count}
  elseif($index -gt $first){$list.RedrawItems(($first+$state.apps.Count),($index-1+$state.apps.Count),$false)}
 }finally{$list.EndUpdate()}
 if(!$state.pageRequest){
  Resize-HavisHud
  $status.Text="$($state.words[9])  $($list.VirtualListSize)   ·   $($state.watch.ElapsedMilliseconds) ms  $progress"
 }
 }
 }
 if(!$state.pending -and !$state.pages.Count){return}
 $state.pageRequest=!$state.pending
 if(!$state.pageRequest -and $state.delay.ElapsedMilliseconds -lt $ui.delay){return}
 $state.pending=$false
 if(!$state.expanded -and [string]::IsNullOrWhiteSpace($box.Text)){$status.Text='Ctrl+L   ·   Esc';return}
 $state.seq++
 $state.sent=$state.revision
 $state.watch.Restart()
 if($state.pageRequest){
  $offset=$state.pages.Dequeue()
  while($state.pages.Count -gt 2){$state.waiting.Remove($offset);$offset=$state.pages.Dequeue()}
  $request=@{version=1;id=$state.seq;method='page';offset=$offset}
 }else{
  if(!$names.Checked -and !$inside.Checked){
   $list.VirtualListSize=0
   $state.apps=@()
   foreach($app in $programs){
    if($app.Name.IndexOf($box.Text.Trim(),[StringComparison]::OrdinalIgnoreCase) -ge 0){
     $row=[Windows.Forms.ListViewItem]::new([string]$app.Name)
     $row.Tag=$app.AppID;$row.Name='program';[void]$row.SubItems.Add('App')
     $state.apps+=@($row)
    }
   }
   $list.VirtualListSize=$state.apps.Count
   Resize-HavisHud
   $status.Text="$($appsButton.Text)  $($list.VirtualListSize)"
   return
  }
  $request=@{version=1;id=$state.seq;method='browse';mode=$(if($names.Checked -and $inside.Checked){"auto"}elseif($names.Checked){"names"}else{"preview"});query=$box.Text;sort=$state.sort}
  if($state.expanded){
   $ext=Convert-FindExtensions $extension.Text
   if($null -eq $ext){$status.Text='pdf, docx, txt';return}
   $request.ext=$ext
   if($age.SelectedIndex -gt 0){$request.since=[DateTimeOffset]::UtcNow.AddDays(-@(0,1,7,30,365)[$age.SelectedIndex]).ToUnixTimeSeconds()}
  }
 }
 $frame=$request|ConvertTo-Json -Compress
 if([Text.Encoding]::UTF8.GetByteCount($frame) -gt 8190){$status.Text=$state.words[10];return}
 $proc.StandardInput.WriteLine($frame)
 $proc.StandardInput.Flush()
 $state.task=$proc.StandardOutput.ReadLineAsync()
}
$timer=[Windows.Forms.Timer]::new()
$timer.Interval=40
$timer.add_Tick({try{if($findShutdown -and $findShutdown.WaitOne(0)){$state.quit=$true;$form.Close();return};if($Resident -and $script:keyHook -and $script:keyHook.Take() -and !$state.editing){Switch-Find};Update-HavisResults}catch{try{Reset-FindReader}catch{$status.Text=$state.words[10]}}})
$box.add_TextChanged({$state.restarts=0;Request-HavisSearch})
foreach($toggle in $appsButton,$names,$inside){
 $toggle.add_CheckedChanged({
  param($sender,$event)
  if(!$names.Checked -and !$inside.Checked -and !$appsButton.Checked){$sender.Checked=$true;return}
  Set-FindScopes
  Request-HavisSearch
 })
}
$form.add_KeyDown({param($source,$event)
 if($event.Control -and $event.Shift -and $event.KeyCode -eq 'C' -and $list.Focused){Copy-FindPath;$event.SuppressKeyPress=$true;return}
 if($event.KeyCode -eq "Enter"  -and $list.SelectedIndices.Count){Open-FindParent;$event.SuppressKeyPress=$true;return}
 if($Resident -and $event.KeyCode -eq "Escape"){$form.Hide();$event.SuppressKeyPress=$true;return}
 if($Hud -and $event.KeyCode -eq "Escape"){$event.SuppressKeyPress=$true;$form.Close();return}
 if($Hud -and $event.KeyCode -eq "Down" -and $box.Focused -and $list.Items.Count){$list.Focus();$list.Items[0].Selected=$true;$list.Items[0].Focused=$true;$event.SuppressKeyPress=$true}
 if($event.Control -and $event.KeyCode -eq 'L'){[void]$box.Focus();$box.SelectAll();$event.SuppressKeyPress=$true}
 if($event.KeyCode -eq 'Escape'){$box.Clear();[void]$box.Focus();$event.SuppressKeyPress=$true}
})
try{
 if($CheckList){
  $tested=0
  foreach($group in @($menu.Items)){
   foreach($entry in @($group.DropDownItems)){
    if(!$entry.Tag -or $entry.Tag.Count -ne 2){continue}
    $name,$option=$entry.Tag
    if($name -in 'key','manager'){continue}
    $entry.PerformClick()
    if($ui[$name] -ne $option -or !$entry.Checked){throw "Setting $name failed"}
    $tested++
   }
  }
  "Menu parameters exercised $tested"
  $state.expanded=$true
  $appsButton.Checked=$true;$inside.Checked=$false;$names.Checked=$false
  Request-HavisSearch
  Start-Sleep -Milliseconds 350
  Update-HavisResults
  if(!$programs.Count -or $list.VirtualListSize -ne $programs.Count){throw 'Apps only'}
  "PASS apps only $($programs.Count)"
  $names.Checked=$true;$appsButton.Checked=$false;$inside.Checked=$inside.Enabled
  $state.expanded=$false
  $ui.apps=$false
  $ui.columns=@($true,$true,$true,$true,$true)
  Set-FindColumns
  foreach($i in 0..4){
   $columnMenu.Items[$i].PerformClick()
   if($list.Columns[$i].Width -ne 0){throw "Hide column $i"}
   $columnsGroup.DropDownItems[$i].PerformClick()
   if($list.Columns[$i].Width -le 0){throw "Show column $i"}
  }
  foreach($theme in 'light','gray','black','pure','system'){
   $ui.theme=$theme;Set-FindColors
   foreach($strip in $menu,$columnMenu,$actions,$menu.Items[0].DropDown){
    if($strip.BackColor.ToArgb() -ne $surface.ToArgb() -or $strip.ForeColor.ToArgb() -ne $ink.ToArgb()){throw "Menu palette $theme"}
   }
  }
  $form.Width=810;$form.Width=820
  if($list.Width -ne 804){throw 'HUD resize'}
  "PASS five columns off/on, five themes and resize"
  [void]$form.Handle;[void]$list.Handle
  function Wait-FindList {
   $deadline=[DateTime]::UtcNow.AddSeconds(25)
   do{Update-HavisResults;[Windows.Forms.Application]::DoEvents();Start-Sleep -Milliseconds 20}while(($state.pending -or $state.task -or $state.pages.Count) -and [DateTime]::UtcNow -lt $deadline)
   if($state.pending -or $state.task -or $state.pages.Count){throw 'UI timeout'}
  }
  $box.Text='.'
  Wait-FindList
  $n=$list.VirtualListSize
  if($n -lt 51){throw "Missing results $n $($status.Text)"}
  foreach($i in 0,32,($n-1),0){
   $list.EnsureVisible($i)
   [void]$list.Items[$i]
   Wait-FindList
   $item=$list.Items[$i]
   if($item.SubItems.Count -ne 5 -or $item.Text -ne [IO.Path]::GetFileName($item.ToolTipText)){throw "Invalid row $i"}
   "Row $i of $n, five fields, full path valid"
  }
  $state.expanded=$true
  $extension.Text='rs'
  $sortBy.SelectedIndex=5
  $box.Text='D:'
  Wait-FindList
  if(!$list.VirtualListSize -or $list.Items[0].SubItems[2].Text -ne '.rs'){throw 'Extension filter'}
  "Extension filter $($list.VirtualListSize) results"
  $old=$proc.Id
  $proc.Kill();$proc.WaitForExit()
  Update-HavisResults
  Wait-FindList
  if($proc.Id -eq $old -or $proc.HasExited -or !$list.VirtualListSize){throw 'Reader restart failed'}
  'PASS reader restarted and restored results'
 }elseif($SelfTest){
 function Wait-HavisTest([int]$count){
 $deadline=[DateTime]::UtcNow.AddSeconds(5)
 do{Start-Sleep -Milliseconds 25;Update-HavisResults}while(($state.pending -or $null -ne $state.task) -and [DateTime]::UtcNow -lt $deadline)
 if($state.pending -or $state.task -or $list.Items.Count -ne $count){throw "Live search $($box.Text) $($status.Text)"}
 }
 foreach($i in 0..4){
 $locale.SelectedIndex=$i
 $box.Text='n'
 Wait-HavisTest 1
 $box.Text='nebula'
 Wait-HavisTest 1
 $box.Text='munte'
 Wait-HavisTest 1
 $inside.Checked=$false
 Wait-HavisTest 0
 $names.Checked=$false
 Wait-HavisTest 1
 if(!$preview.Text.Contains('Zăpadă la munte')){throw 'preview missing'}
 $names.Checked=$true
 Wait-HavisTest 1
 }
 $box.Text='old'
 Start-Sleep -Milliseconds 180
 Update-HavisResults
 $box.Text='nebula'
 Request-HavisSearch
 $deadline=[DateTime]::UtcNow.AddSeconds(5)
 do{Start-Sleep -Milliseconds 25;Update-HavisResults}while(($state.pending -or $null -ne $state.task) -and [DateTime]::UtcNow -lt $deadline)
 if($list.Items.Count -ne 1){throw 'stale response'}
 if($Hud){
 if($form.ClientSize.Height -le 100){throw "HUD expansion"}
 $box.Clear()
 Wait-HavisTest 0
 if($form.ClientSize.Height -ne 68){throw "HUD collapse"}
 }
 'WinForms self-test passed, 5 locales and superseded request'
 }else{
 if($Hud){$form.Text="Find"}elseif($Demo){$form.Text="Find - Demo";$box.Text="Havis";$box.SelectAll()}
 if($Resident){Register-FindTray}
 $timer.Start()
 $form.add_Shown({if($Background){$form.Hide()}else{[void]$box.Focus()}})
 [Windows.Forms.Application]::Run($form)
 }
}finally{

 if($state.saveSummary -and $indexSummary -and !$SelfTest -and !$CheckList){Save-FindSummary}
 if($tray){$tray.Visible=$false;$tray.Dispose();$trayMenu.Dispose()}
 $timer.Dispose()
 if($script:keyHook){$script:keyHook.Dispose()}
 if($proc){if(!$proc.HasExited){$proc.StandardInput.Close();if(!$proc.WaitForExit(1000)){$proc.Kill()}};$proc.Dispose()}
 $form.Dispose()
}
