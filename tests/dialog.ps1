# Exercise the real dialog and status panel without starting a worker or launcher.
$ErrorActionPreference='Stop'
$SelfTest=$true
. (Join-Path $PSScriptRoot '../Find.ps1') -CheckSettings
$CheckSettings=$false
$Language='ro'
. (Join-Path $PSScriptRoot '../find-controls.ps1')
$state=@{details='test summary'}
$store='test store'
$script:indexItem=@{Text='OCR'}
$form=[Windows.Forms.Form]::new()
$form.ShowInTaskbar=$false
$form.Opacity=0
$timer=[Windows.Forms.Timer]::new()
$timer.Interval=50
$probe=@{}
$timer.add_Tick({
 foreach($child in @([Windows.Forms.Application]::OpenForms)){
  if($child.Owner -eq $form -and $child -is [FindWindow]){
   $probe.pages=0
   foreach($n in 0..3){
    $child.Controls["tab$n"].PerformClick()
    $open=@($child.Controls|Where-Object {$_ -is [Windows.Forms.Panel] -and $_.Visible})
    if($open.Count -eq 1){$probe.pages++}
    if($n -eq 0){$probe.rules=$open[0].Controls['sourceMode'].Items.Count}
    if($n -eq 3){$probe.profiles=$open[0].Controls['power'].Items.Count}
   }
   $probe.theme=$child.BackColor.ToArgb() -eq $form.BackColor.ToArgb()
   $probe.history=$state.settingsHistory.Text -eq 'test summary'
   $child.DialogResult='Cancel'
   $timer.Stop()
  }
 }
})
try{
 $pauseFile=Join-Path $PSScriptRoot ('../fixtures/run-pause-'+[guid]::NewGuid().ToString('N'))
 $locale=@{SelectedIndex=0}
 $state.menuPause=@{Text=''}
 $state.trayPause=@{Text=''}
 Switch-FindPause
 if(!(Test-Path -LiteralPath $pauseFile) -or $state.menuPause.Text -ne 'Reia indexarea' -or $state.trayPause.Text -ne $state.menuPause.Text){throw 'pause'}
 Switch-FindPause
 if((Test-Path -LiteralPath $pauseFile) -or $state.menuPause.Text -notmatch 'Pauz'){throw 'resume'}
 'PASS pause and resume controls'
 $form.Show()
 foreach($theme in 'light','black'){
  $ui.theme=$theme
  Resolve-FindColors
  $form.BackColor=$overlay
  $pendingConfig=@{}
  $probe.Clear()
  $timer.Start()
  Open-FindConfiguration
  if($probe.pages -ne 4 -or $probe.profiles -ne 3 -or $probe.rules -ne 3 -or !$probe.theme -or !$probe.history -or $state.editing -or $pendingConfig.next -or $state.settingsHistory -or $form.IsDisposed){throw "dialog cancel $theme"}
  Show-FindIndexStatus
  $panel=$state.indexPanel
  Show-FindIndexStatus
  if($panel -ne $state.indexPanel -or $state.indexView.Text -notmatch 'test summary' -or $panel.BackColor.ToArgb() -ne $surface.ToArgb()){throw "status panel $theme"}
  $panel.Close()
 }
 'PASS owned light and dark settings, cancel, status reuse and reopen'
}finally{$timer.Dispose();$form.Dispose()}

$hud=[FindWindow]::new()
try{
 $hud.FormBorderStyle='None'
 $hud.Grip=$true
 $inputBox=[Windows.Forms.TextBox]::new()
 $inputBox.BorderStyle='None'
 $inputBox.SetBounds(76,18,480,32)
 $hud.Controls.Add($inputBox)
 foreach($theme in 'light','black','gray','pure','system'){
  $ui.theme=$theme
  Resolve-FindColors
  $hud.BackColor=$overlay;$hud.ForeColor=$ink
  [void]$hud.SearchFrame($inputBox,$surface,$signal)
  foreach($height in 68,380,68){
   $hud.ClientSize=[Drawing.Size]::new(720,$height)
   if($hud.Region.IsVisible(1,1) -or !$hud.Region.IsVisible(3,34) -or !$hud.Region.IsVisible(710,34)){throw 'outer corners'}
   $bmp=[Drawing.Bitmap]::new(720,$height)
   try{
    $hud.DrawToBitmap($bmp,$hud.ClientRectangle)
    if($bmp.GetPixel(100,14).ToArgb() -ne $surface.ToArgb() -or $bmp.GetPixel(59,10).ToArgb() -ne $overlay.ToArgb()){throw "capsule $theme"}
   }finally{$bmp.Dispose()}
  }
 }
 'PASS rounded region and inner field 5 themes, compact/expanded/compact'
}finally{$hud.Dispose()}
