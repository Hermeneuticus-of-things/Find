if(!('FindWindow' -as [type])){
 $findRefs='System.Windows.Forms,System.Windows.Forms.Primitives,System.ComponentModel.Primitives,System.Drawing.Common,System.Drawing.Primitives,System.ComponentModel,System.ComponentModel.TypeConverter,System.Collections,System.Threading'.Split(',')
 foreach($lib in 'System.Private.Windows.GdiPlus','System.Private.Windows.Core'){
  if(Test-Path (Join-Path $PSHOME "$lib.dll")){$findRefs+=$lib}
 }
 Add-Type -Path (Join-Path $PSScriptRoot FindWindow.cs) -ReferencedAssemblies $findRefs
}
function Set-FindMenuStyle($strip){
 if(!$strip){return}
 $strip.BackColor=$surface;$strip.ForeColor=$ink
 $strip.Renderer=$script:findRenderer
 foreach($entry in $strip.Items){
  $entry.ForeColor=$ink;$entry.BackColor=$surface
  if($entry.HasDropDownItems){Set-FindMenuStyle $entry.DropDown}
 }
}
function Set-FindWindowIcon($window){
 $window.Icon=[Drawing.Icon]::new((Join-Path $PSScriptRoot 'Find.ico'),32,32)
}

$palettes=@{
 light='F3F3F3','FBFBFB','FFFFFF','1B1B1B','C2410C'
 black='101012','18191B','222326','CDD0D5','FB923C'
 gray='1C1C1C','272727','353535','F3F3F3','FB923C'
 pure='000000','000000','1A1B1E','CDD0D5','FB923C'
}
function Resolve-FindColors{
 $choice=$ui.theme
 if(!$palettes.ContainsKey($choice)){
 $choice=if((Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize' -ErrorAction SilentlyContinue).AppsUseLightTheme -eq 0){'black'}else{'light'}
 }
 $script:ground,$script:surface,$script:overlay,$script:ink,$script:signal=$palettes[$choice]|ForEach-Object {[Drawing.ColorTranslator]::FromHtml("#$_")}
 $script:findRenderer=[Windows.Forms.ToolStripProfessionalRenderer]::new([FindPalette]::new($surface,$overlay,$signal))
 $script:findRenderer.RoundedEdges=$false
}
function Save-FindJson($path,$value){
 $tmp=$path+'.'+[guid]::NewGuid().ToString('N')+'.tmp'
 [IO.File]::WriteAllText($tmp,($value|ConvertTo-Json -Depth 6))
 [IO.File]::Move($tmp,$path,$true)
}
