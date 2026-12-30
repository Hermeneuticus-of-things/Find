# Exercise the exact callback without starting the launcher, UI or indexer.
$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.Windows.Forms
$errors=$null
$ast=[Management.Automation.Language.Parser]::ParseFile((Join-Path $PSScriptRoot '../desktop.ps1'),[ref]$null,[ref]$errors)
if($errors){throw $errors[0]}
$fn=$ast.Find({param($n) $n -is [Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -eq 'Get-FindVirtualItem'},$true)
. ([scriptblock]::Create($fn.Extent.Text))
$list=[Windows.Forms.ListView]::new()
try{
 foreach($name in 'Name','Folder','Ext','Size','Modified'){[void]$list.Columns.Add($name)}
 $list.Columns[2].Width=0
 $list.VirtualMode=$true
 $app=[Windows.Forms.ListViewItem]::new('App')
 $app.Name='program';$app.Tag='test-id';[void]$app.SubItems.Add('App')
 $file=[Windows.Forms.ListViewItem]::new([string[]]@('sample','folder','.txt','1 B','date'))
 $state=@{apps=@($app);rows=@{0=$file;1=$null};waiting=@{};pages=[Collections.Generic.Queue[int]]::new()}
 $list.add_RetrieveVirtualItem({param($sender,$event) Get-FindVirtualItem $sender $event})
 $list.VirtualListSize=1000000
 foreach($i in 0,1,2,33,34,999999,0,999999){
  $row=$list.Items[$i]
  if($row.SubItems.Count -ne 5){throw "Missing fields at $i"}
  if($i -eq 0 -and ($row.Tag -ne 'test-id' -or $row.SubItems[4].Text)){throw 'App'}
  if($i -eq 1 -and $row.SubItems[4].Text -ne 'date'){throw 'File'}
 }
 if(($state.pages.ToArray() -join ',') -ne '32,999968'){throw 'Page queue'}
 'PASS 5 columns, hidden column, application, file, null, repeated page, row 1000000'
}finally{$list.Dispose()}
