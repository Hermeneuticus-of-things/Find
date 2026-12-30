# Find controls, shared by the desktop and compact views.
$uiFile=Join-Path $PSScriptRoot '.havis-search/find-ui.json'
$ui=[ordered]@{height=0;columns=@($true,$true,$true,$true,$true);colWidths=@(195,230,76,90,145);theme='system';key='Ctrl+Alt+F';manager='Arke';width=720;opacity=100;limit=8;delay=75;apps=$true;language=$Language;top=$true}
if(!$SelfTest -and (Test-Path -LiteralPath $uiFile)){
 try{
 $saved=Get-Content -LiteralPath $uiFile -Raw|ConvertFrom-Json -AsHashtable
 foreach($k in @($ui.Keys)){if($saved.Contains($k)){$ui[$k]=$saved[$k]}}
 }catch{}
}
if($ui.columns.Count -ne 5 -or $ui.columns -notcontains $true){$ui.columns=@($true,$true,$true,$true,$true)}
if($ui.colWidths.Count -ne 5){$ui.colWidths=@(195,230,76,90,145)}
if($ui.language -notin 'ro','en','fr','de','es'){$ui.language='ro'}
foreach($pair in @(@('width',540,4096,720),@('height',0,2160,0),@('opacity',65,100,100),@('delay',0,1000,75),@('limit',3,20,8))){
 $key=$pair[0]
 if($ui[$key] -isnot [int] -and $ui[$key] -isnot [long] -or $ui[$key] -lt $pair[1] -or $ui[$key] -gt $pair[2]){$ui[$key]=$pair[3]}
}
function Set-FindScopes{
 foreach($toggle in $appsButton,$names,$inside){
  $toggle.UseVisualStyleBackColor=$false
  $toggle.BackColor=$surface
  $toggle.ForeColor=if($toggle.Checked){$overlay}else{$ink}
  $toggle.FlatAppearance.CheckedBackColor=$signal
  $toggle.FlatAppearance.MouseOverBackColor=if($toggle.Checked){$signal}else{$ground}
  $toggle.FlatAppearance.BorderColor=if($toggle.Checked){$signal}else{$surface}
 }
}
function Set-FindColors{
 Resolve-FindColors
 foreach($strip in $menu,$trayMenu,$actions,$columnMenu){Set-FindMenuStyle $strip}
 $form.BackColor=if($Hud){$overlay}else{$ground}
 $form.ForeColor=$ink
 foreach($c in $box,$list,$locale,$preview,$extension,$sortBy,$age){if($c){$c.BackColor=$surface;$c.ForeColor=$ink}}
 if($state.indexView -and !$state.indexView.IsDisposed){
  $state.indexView.BackColor=$state.indexPanel.BackColor=$surface
  $state.indexView.ForeColor=$ink
 }
 if($Hud){$title.ForeColor=$signal;[void]$form.SearchFrame($box,$surface,$signal)}
 if($list -is [FindResults]){$list.RefreshHeader()}
 Set-FindScopes
 $form.Opacity=[double]$ui.opacity/100
}
function Save-FindUI{
 if(!$SelfTest -and !$CheckList){
 [void][IO.Directory]::CreateDirectory((Split-Path $uiFile))
 Save-FindJson $uiFile $ui
 }
}
function Set-FindKey($combo){
 if(!$Resident){return $true}
 if($combo -notmatch '^Ctrl\+(Alt|Shift)\+([A-Z])$'){return $false}
 if($script:keyHook -and $ui.key -eq $combo){return $true}
 $hook=[FindKey]::new($(if($Matches[1] -eq 'Alt'){3}else{6}),[uint32][char]$Matches[2])
 if(!$hook.Registered){$hook.Dispose();return $false}
 if($script:keyHook){$script:keyHook.Dispose()}
 $script:keyHook=$hook
 return $true
}
function Switch-Find{
 if($form.Visible -and $form.WindowState -ne "Minimized"){$form.Hide();return}
 Show-FindBar
}
function Open-FindParent{
 if(!$list.SelectedIndices.Count){return}
 $row=$list.Items[$list.SelectedIndices[0]]
 if($row.Name -eq "program"){
 $id=$row.Tag
 if($id -and !$id.Contains('"') -and !$id.Contains("..") -and !$id.StartsWith("\") -and $id -notmatch "[\r\n]"){
 [void][Diagnostics.Process]::Start((Join-Path $env:WINDIR "explorer.exe"),('"shell:AppsFolder\'+$id+'"'))
 }
 return
 }
 if(!$FindRoot -or !$row.Name){return}
 if($FindRoot -eq '*'){
  if($row.Name -notmatch '^([A-Z]):/' -or !$env:FIND_VOLUMES.Contains($Matches[1])){return}
  $base=$Matches[1]+':\'
 }else{$base=[IO.Path]::GetFullPath($FindRoot).TrimEnd('\')+'\'}
 $file=[IO.Path]::GetFullPath([IO.Path]::Combine($base,$row.Name))
 if(!$file.StartsWith($base,[StringComparison]::OrdinalIgnoreCase) -or ![IO.File]::Exists($file)){return}
 $parent=[IO.Path]::GetDirectoryName($file)
 $arke=Join-Path $env:LOCALAPPDATA 'Programs\Arke\arke.exe'
 $admin=([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
 if(!$admin -and $ui.manager -eq 'Arke' -and [IO.File]::Exists($arke)){
 $launch=[Diagnostics.ProcessStartInfo]::new($arke)
 $launch.ArgumentList.Add($parent)
 [void][Diagnostics.Process]::Start($launch)
 }else{[void][Diagnostics.Process]::Start((Join-Path $env:WINDIR 'explorer.exe'),('/select,"'+$file+'"'))}
}
function Add-FindMenu($label,$key,$values){
 $group=$menu.Items.Add($label)
 foreach($v in $values){
 $caption=switch($key){
 'width'{"$v px"}
 'opacity'{"$v %"}
 'delay'{"$v ms"}
 'language'{@{ro='Română';en='English';fr='Français';de='Deutsch';es='Español'}[$v]}
 'theme'{if($locale.SelectedIndex -eq 0){@{system='Sistem';light='Luminoasă';black='Închisă';gray='Gri';pure='Negru pur'}[$v]}else{[string]$v}}
 default{if($v -is [bool]){if($v){@('Activat','On','Activé','Ein','Activado')[$locale.SelectedIndex]}else{@('Dezactivat','Off','Désactivé','Aus','Desactivado')[$locale.SelectedIndex]}}else{[string]$v}}
 }
 $item=$group.DropDownItems.Add([string]$caption)
 $item.Tag=@($key,$v)
 $item.Checked=($ui[$key] -eq $v)
 $item.add_Click({
 param($sender,$event)
 $k,$value=$sender.Tag
 if($k -eq 'key' -and !(Set-FindKey $value)){[void][Windows.Forms.MessageBox]::Show("Shortcut unavailable: $value");return}
 $ui[$k]=$value
 if($k -eq "apps"){if(!$value -and !$inside.Checked){$names.Checked=$true};$appsButton.Checked=$value}
 if($k -eq "limit"){$ui.height=0}
 if($k -eq "key" -and $tray){$tray.Text="Find · $value";$reveal.Text="Find    $value"}
 foreach($peer in $sender.Owner.Items){$peer.Checked=$peer -eq $sender}
 if($k -eq 'language'){$locale.SelectedIndex=[array]::IndexOf(@('ro','en','fr','de','es'),$value)}
 Set-FindColors
 Save-FindUI
 if($Hud){$form.TopMost=$ui.top}
 if($k -eq 'language'){$state.rebuildMenu=$true}
 Request-HavisSearch
 })
 }
}
function Set-FindWidth{
 $script:width=[Math]::Min([int]$ui.width,$area.Width-32)
 $form.Left=$area.Left+($area.Width-$width)/2
 $form.Width=$width
 $box.Width=$width-240
 $exitHud.Left=$width-54
 $settingsButton.Left=$width-96
 $expand.Left=$width-134
 $list.Width=$width-16
 $form.TopMost=$ui.top
}
function Get-FindPublisherPins {
 # SHA-256 fingerprints of independently verified Authenticode signing certificates.
 # Empty until a publisher certificate has been enrolled in a reviewed build.
 return @()
}
function Test-FindPublisher([string]$path){
 $pins=@(Get-FindPublisherPins)
 if(!$pins.Count){return $false}
 try{
  $signature=Microsoft.PowerShell.Security\Get-AuthenticodeSignature -LiteralPath $path -ErrorAction Stop
  if($signature.Status -ne 'Valid' -or $signature.SignatureType -ne 'Authenticode' -or !$signature.SignerCertificate){return $false}
  $fingerprint=$signature.SignerCertificate.GetCertHashString([Security.Cryptography.HashAlgorithmName]::SHA256)
  return $fingerprint -in $pins
 }catch{return $false}
}
function Show-FindUpdatePause{
 [void][Windows.Forms.MessageBox]::Show($form,'Instalarea actualizărilor este suspendată până la verificarea editorului. / Updates paused pending publisher verification.','Find')
}
function Test-FindPackage([string]$path,[string]$digest,[version]$current){
 if($digest -notmatch '^[a-fA-F0-9]{64}$' -or $path -notmatch '^[A-Za-z]:\\' -or
  [IO.DriveInfo]::new($path.Substring(0,3)).DriveType -ne 'Fixed' -or
  [IO.Path]::GetFileName($path) -ne 'Find-Setup.exe'){return $false}
 if((Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash -ne $digest){return $false}
 if(!(Test-FindPublisher $path)){return $false}
 $info=[Diagnostics.FileVersionInfo]::GetVersionInfo($path)
 return $info.ProductName -eq 'Find Setup' -and [version]$info.FileVersion -gt $current
}
function Get-FindRelease($releases){
 $r=$releases|Where-Object {!$_.draft -and $_.tag_name -cmatch '^v\d+\.\d+\.\d+$'}|Sort-Object {[version]$_.tag_name.Substring(1)} -Descending|Select-Object -First 1
 if(!$r){return $null}
 $a=@($r.assets|Where-Object name -ceq 'Find-Setup.exe')
 $url="https://github.com/Hermeneuticus-of-things/Find/releases/download/$($r.tag_name)/Find-Setup.exe"
 if($a.Count -ne 1 -or $a[0].browser_download_url -cne $url -or $a[0].digest -notmatch '^sha256:[a-f0-9]{64}$'){throw 'Invalid GitHub release'}
 @{version=[version]($r.tag_name.Substring(1)+'.0');url=$url;hash=$a[0].digest.Substring(7);preview=$r.prerelease}
}
function Start-FindOnline{
 if($script:findHttp){return}
 $script:findHttp=[Net.Http.HttpClient]::new()
 $script:findHttp.Timeout=[TimeSpan]::FromSeconds(60)
 $script:findHttp.MaxResponseContentBufferSize=64MB
 $script:findHttp.DefaultRequestHeaders.UserAgent.ParseAdd('Find-Windows/0.4.2')
 $script:findInfo=$null
 $script:findRequest=$script:findHttp.GetStringAsync('https://api.github.com/repos/Hermeneuticus-of-things/Find/releases')
 $script:findPoll=[Windows.Forms.Timer]::new()
 $script:findPoll.Interval=200
 $script:findPoll.add_Tick({
  if(!$script:findRequest.IsCompleted){return}
  $script:findPoll.Stop()
  try{
   if(!$script:findInfo){
    $script:findInfo=Get-FindRelease ($script:findRequest.GetAwaiter().GetResult()|ConvertFrom-Json -ErrorAction Stop)
    if(!$script:findInfo -or !(Get-FindPublisherPins)){Show-FindUpdatePause;return}
    if($script:findInfo.version -le $script:installedVersion){
     [void][Windows.Forms.MessageBox]::Show($form,@('Find este la zi.','Find is up to date.','Find est à jour.','Find ist aktuell.','Find está actualizado.')[$locale.SelectedIndex],'Find')
     return
    }
    $label="Find $($script:findInfo.version.ToString(3))"+$(if($script:findInfo.preview){' (Preview)'})
    $prompt=@('Descarci și pornești instalarea?','Download and start setup?','Télécharger et installer ?','Herunterladen und installieren?','¿Descargar e instalar?')[$locale.SelectedIndex]
    if([Windows.Forms.MessageBox]::Show($form,"$label — $prompt",'GitHub','YesNo','Question') -ne 'Yes'){return}
    $script:findRequest=$script:findHttp.GetByteArrayAsync($script:findInfo.url)
    $script:findPoll.Start()
    return
   }
   $bytes=$script:findRequest.GetAwaiter().GetResult()
   if([Convert]::ToHexString([Security.Cryptography.SHA256]::HashData([byte[]]$bytes)) -ne $script:findInfo.hash){throw 'SHA-256 mismatch'}
   $stage=Join-Path ([Environment]::GetFolderPath('ProgramFiles')) ('Find-Update-'+[guid]::NewGuid().ToString('N'))
   [void][IO.Directory]::CreateDirectory($stage)
   $target=Join-Path $stage 'Find-Setup.exe'
   [IO.File]::WriteAllBytes($target,$bytes)
   if(!(Test-FindPackage $target $script:findInfo.hash $script:installedVersion) -or [version][Diagnostics.FileVersionInfo]::GetVersionInfo($target).FileVersion -ne $script:findInfo.version){throw 'Invalid Find installer'}
   [void][Diagnostics.Process]::Start($target)
   $state.quit=$true
   $form.Close()
  }catch{[void][Windows.Forms.MessageBox]::Show($_.Exception.Message,'Find - GitHub')}
  finally{
   if(!$script:findPoll.Enabled){
    $script:findPoll.Dispose()
    $script:findHttp.Dispose()
    $script:findHttp=$script:findRequest=$null
   }
  }
 })
 $script:findPoll.Start()
}
function Start-FindUpdate{
 if(!(Get-FindPublisherPins)){Show-FindUpdatePause;return}
 $pick=[Windows.Forms.OpenFileDialog]::new()
 $pick.Filter='Find|Find-Setup.exe'
 $pick.Title='Actualizare Find · Selectează un pachet local'
 try{
  if($pick.ShowDialog($form) -ne 'OK'){return}
  $path=$pick.FileName
  $digest=[Microsoft.VisualBasic.Interaction]::InputBox('Introdu SHA-256 primit separat de la autor. Nu folosi o valoare din același pachet.','Find · Verificare').Trim()
  if(!$digest){return}
  if(!(Test-FindPackage $path $digest $script:installedVersion)){throw 'Pachet invalid, amprentă incorectă sau versiune deja instalată.'}
  if([Windows.Forms.MessageBox]::Show($form,'Închizi Find și pornești actualizarea verificată?', 'Find','YesNo','Question') -ne 'Yes'){return}
  $stage=Join-Path ([Environment]::GetFolderPath('ProgramFiles')) ('Find-Update-'+[guid]::NewGuid().ToString('N'))
  [void][IO.Directory]::CreateDirectory($stage)
  $target=Join-Path $stage 'Find-Setup.exe'
  [IO.File]::Copy($path,$target,$false)
  if(!(Test-FindPackage $target $digest $script:installedVersion)){throw 'Verificarea copiei a eșuat.'}
  [void][Diagnostics.Process]::Start($target)
  $state.quit=$true
  $form.Close()
 }catch{[void][Windows.Forms.MessageBox]::Show($_.Exception.Message,'Find')}
 finally{$pick.Dispose()}
}
function Update-FindPause{
 $caption=if([IO.File]::Exists($pauseFile)){
  @('Reia indexarea','Resume indexing','Reprendre l''indexation','Indexierung fortsetzen','Reanudar indexación')[$locale.SelectedIndex]
 }else{
  @('Pauză indexare','Pause indexing','Suspendre l''indexation','Indexierung pausieren','Pausar indexación')[$locale.SelectedIndex]
 }
 foreach($item in $state.menuPause,$state.trayPause){if($item -and !$item.IsDisposed){$item.Text=$caption}}
}
function Switch-FindPause{
 try{
  if([IO.File]::Exists($pauseFile)){[IO.File]::Delete($pauseFile)}
  else{[IO.File]::Open($pauseFile,[IO.FileMode]::CreateNew).Dispose()}
  Update-FindPause
 }catch{[void][Windows.Forms.MessageBox]::Show($form,$_.Exception.Message,'Find')}
}
function New-FindMenus{
 $script:menu=[Windows.Forms.ContextMenuStrip]::new()
 $labels=@('Temă|Scurtătură|Manager de fișiere|Lățime|Opacitate|Rezultate|Întârziere (ms)|Programe|Limbă|Mereu deasupra|Închide Find','Theme|Shortcut|File manager|Width|Opacity|Results|Delay (ms)|Programs|Language|Always on top|Quit Find','Thème|Raccourci|Gestionnaire|Largeur|Opacité|Résultats|Délai (ms)|Applications|Langue|Toujours devant|Quitter Find','Design|Tastenkürzel|Dateimanager|Breite|Deckkraft|Treffer|Verzögerung (ms)|Programme|Sprache|Im Vordergrund|Find beenden','Tema|Atajo|Gestor de archivos|Ancho|Opacidad|Resultados|Espera (ms)|Programas|Idioma|Siempre visible|Cerrar Find')[$locale.SelectedIndex].Split('|')
 Add-FindMenu $labels[0] theme @('system','light','black','gray','pure')
 if($Resident){Add-FindMenu $labels[1] key @('Ctrl+Alt+F','Ctrl+Alt+H','Ctrl+Alt+K','Ctrl+Shift+F','Ctrl+Shift+K','Ctrl+Shift+J')}
 if($FindRoot){
  if(([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)){
   $infoManager=$menu.Items.Add($labels[2]+' · Explorer (administrator)');$infoManager.Enabled=$false
  }else{Add-FindMenu $labels[2] manager @('Arke','Explorer')}
 }

 Add-FindMenu $labels[4] opacity @(65,75,85,90,95,100)
 Add-FindMenu (@('Rânduri vizibile','Visible rows','Lignes visibles','Sichtbare Zeilen','Filas visibles')[$locale.SelectedIndex]) limit @(3,5,8,10)
 Add-FindMenu $labels[6] delay @(0,50,75,150,300)
 Add-FindMenu $labels[7] apps @($true,$false)
 Add-FindMenu $labels[8] language @('ro','en','fr','de','es')
 if($Hud){Add-FindMenu $labels[9] top @($true,$false)}
 if($FindRoot){
 $indexMenu=$menu.Items.Add(@('Surse, OCR și index…','Sources, OCR and index…','Dossier et indexation…','Ordner und Index…','Carpeta e índice…')[$locale.SelectedIndex])
 $indexMenu.add_Click({Open-FindConfiguration})
 }
 if($env:FIND_INSTALLED -eq '1'){
 $script:installedVersion=[version][Diagnostics.FileVersionInfo]::GetVersionInfo((Join-Path $PSScriptRoot Find.exe)).FileVersion
 $online=$menu.Items.Add(@('Verifică actualizările','Check for updates','Rechercher des mises à jour','Nach Updates suchen','Buscar actualizaciones')[$locale.SelectedIndex]+' (GitHub)')
 $online.add_Click({Start-FindOnline})
 $update=$menu.Items.Add((@('Actualizare locală','Local update','Mise à jour locale','Lokales Update','Actualización local')[$locale.SelectedIndex])+"…  ·  v$($script:installedVersion.ToString(3))")
 $update.add_Click({Start-FindUpdate})
 $script:runPath='HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
 $startup=$menu.Items.Add(@('Pornește la autentificare','Start at login','Au démarrage','Bei Anmeldung starten','Iniciar al entrar')[$locale.SelectedIndex])
 $startup.Checked=[bool](Get-ItemPropertyValue -Path $runPath -Name Find.Search.Desktop -ErrorAction SilentlyContinue)
 $startup.add_Click({
 param($sender,$event)
 if($sender.Checked){Remove-ItemProperty -LiteralPath $runPath -Name Find.Search.Desktop -ErrorAction Stop}
 else{if(!(Test-Path -LiteralPath $runPath)){[void](New-Item -Path $runPath)};Set-ItemProperty -LiteralPath $runPath -Name Find.Search.Desktop -Value ('"'+(Join-Path $PSScriptRoot FindLogin.exe)+'"')}
 $sender.Checked=!$sender.Checked
 })
 }
 if($VolumeJobs.Count){
  if($pauseFile){
   $state.menuPause=$menu.Items.Add('Pause')
   $state.menuPause.add_Click({Switch-FindPause})
   Update-FindPause
  }
  $script:indexItem=$menu.Items.Add(@('Starea indexării și OCR','Index and OCR status','Index et OCR','Index und OCR','Índice y OCR')[$locale.SelectedIndex])
  $script:indexItem.add_Click({Show-FindIndexStatus})
 }
 $quit=$menu.Items.Add($labels[10]);$quit.add_Click({$state.quit=$true;$form.Close()})
 $script:columnsGroup=$menu.Items.Add(@('Coloane','Columns','Colonnes','Spalten','Columnas')[$locale.SelectedIndex])
 Add-FindColumns $columnsGroup.DropDown
 if(!$state.menuBound){$settingsButton.add_Click({$menu.Show($settingsButton,0,$settingsButton.Height)});$state.menuBound=$true}
 Set-FindMenuStyle $menu
 $form.ContextMenuStrip=$menu
}
function Open-FindConfiguration{
 if($state.editing -or !$pendingConfig){return}
 $state.editing=$true
 try{
  if(!$form.Visible){Show-FindBar}
  Show-FindConfiguration $form $pendingConfig
  if($pendingConfig.next){$state.configure=$true;$form.Close()}
 }catch{[void][Windows.Forms.MessageBox]::Show($form,$_.Exception.Message,'Find')}
 finally{$state.editing=$false}
}
function Show-FindIndexStatus{
 if($state.indexPanel -and !$state.indexPanel.IsDisposed){$state.indexPanel.WindowState='Normal';$state.indexPanel.Activate();return}
 $panel=[Windows.Forms.Form]::new()
 $panel.Text="Find · $($script:indexItem.Text)"
 $panel.Icon=$form.Icon
 $panel.StartPosition='CenterScreen'
 $panel.MinimumSize=[Drawing.Size]::new(380,220)
 $panel.ClientSize=[Drawing.Size]::new(660,400)
 $panel.BackColor=$surface
 $panel.Padding=[Windows.Forms.Padding]::new(16)
 $view=[Windows.Forms.TextBox]::new()
 $view.Multiline=$true;$view.ReadOnly=$true;$view.ScrollBars='Vertical'
 $view.Dock='Fill';$view.BorderStyle='None';$view.Font=$form.Font
 $view.BackColor=$surface;$view.ForeColor=$ink
 $view.Text="$store$([Environment]::NewLine)$($state.details)"
 $panel.Controls.Add($view)
 $state.indexView=$view;$state.indexPanel=$panel
 $panel.Show($form)
}
function Show-FindBar{
 $form.WindowState='Normal'
 $form.Show()
 $form.Activate()
 [void]$box.Focus()
 $box.SelectAll()
}
function Register-FindTray{
 $script:tray=[Windows.Forms.NotifyIcon]::new()
 $script:trayMenu=[Windows.Forms.ContextMenuStrip]::new()
 $script:reveal=$trayMenu.Items.Add("Find    $($ui.key)")
 $reveal.add_Click({Show-FindBar})
 $prefs=$trayMenu.Items.Add(@('Setări','Settings','Paramètres','Einstellungen','Ajustes')[$locale.SelectedIndex])
 $prefs.add_Click({Show-FindBar;$menu.Show($settingsButton,0,$settingsButton.Height)})
 if($FindRoot){
 $folders=$trayMenu.Items.Add(@('Surse, OCR și index…','Sources, OCR and index…','Dossier et indexation…','Ordner und Index…','Carpeta e índice…')[$locale.SelectedIndex])
 $folders.add_Click({Open-FindConfiguration})
 if($VolumeJobs.Count -and $script:indexItem){
  if($pauseFile){
   $state.trayPause=$trayMenu.Items.Add('Pause')
   $state.trayPause.add_Click({Switch-FindPause})
   Update-FindPause
  }
  $trayStatus=$trayMenu.Items.Add($script:indexItem.Text)
  $trayStatus.add_Click({Show-FindBar;Show-FindIndexStatus})
 }
 }
 [void]$trayMenu.Items.Add([Windows.Forms.ToolStripSeparator]::new())
 $leave=$trayMenu.Items.Add(@('Închide Find','Quit Find','Quitter Find','Find beenden','Cerrar Find')[$locale.SelectedIndex])
 $leave.add_Click({$state.quit=$true;$form.Close()})
 $tray.Icon=$form.Icon
 Set-FindMenuStyle $trayMenu
 $tray.ContextMenuStrip=$trayMenu
 $tray.Text="Find · $($ui.key)"
 $tray.add_MouseClick({param($source,$event)if($event.Button -eq 'Left'){Show-FindBar}})
 $tray.Visible=$true
 $form.add_Resize({if($form.WindowState -eq 'Minimized'){$form.Hide()}})
 $form.add_FormClosing({
 param($source,$event)
 if($event.CloseReason -eq 'UserClosing' -and !$state.quit -and !$state.configure){
 $event.Cancel=$true;$form.Hide()
 }
 })
}
