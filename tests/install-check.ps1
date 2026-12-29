#requires -Version 7.0
# Compile only the file transaction. Never execute Setup, the launcher or the registry writer.
$ErrorActionPreference='Stop'
Push-Location (Split-Path $PSScriptRoot)
try {
 $path=(Resolve-Path target/Find-Setup.exe).Path
 $hash=(Get-FileHash $path).Hash
 $repo=(Get-Location).Path
 foreach($dir in 'fixtures','target'){
  if((Get-Item -LiteralPath $dir).Attributes -band [IO.FileAttributes]::ReparsePoint){throw 'Redirected folder'}
 }
 $base=(New-Item -ItemType Directory -Path ('fixtures/run-install-'+[guid]::NewGuid())).FullName
 if(!$base.StartsWith($repo+'\fixtures\run-install-')){throw 'Unexpected sandbox'}
 $source=Get-Content packaging/FindWindows.cs -Raw
 function Slice([string]$a,[string]$b){
  $i=$source.IndexOf($a);$j=$source.IndexOf($b,$i)
  if($i -lt 0 -or $j -le $i){throw "Missing boundary $a"}
  $source.Substring($i,$j-$i)
 }
 $body=Slice ' static void Install(' '  using(var k=Registry.CurrentUser.CreateSubKey(run))'
 $body=$body.Replace('StopInstalled();','stopRequests++;').Replace('Assembly.GetExecutingAssembly()', 'payload').Replace('Environment.GetFolderPath(Environment.SpecialFolder.Programs)','programs')
 $body=$body.Replace('Directory.Move(saved,incoming);','if(fault==1)throw new IOException("before"); Directory.Move(saved,incoming); if(fault==2)throw new IOException("after");')
 $login=Slice 'k.SetValue("Find.Search.Desktop",' ');'
 $command=$login.Substring($login.IndexOf(',')+1)
 $boot=Slice 'new ProcessStartInfo(exe,"--background")' ');'
 $test=(Slice 'using System;' ' static string programs=')+@"
 static string programs=AppDomain.CurrentDomain.BaseDirectory;
 static string root=Path.Combine(programs,"Find"),exe=Path.Combine(root,"Find.exe");
 static Assembly payload;
 static int fault,stopRequests;
 static string login;
 $body
 login=boot ? $command : null;
 }
 static void Check(bool ok,string msg){if(!ok)throw new Exception(msg);}
 [STAThread] static void Main(string[] args){
  payload=Assembly.Load(File.ReadAllBytes(args[0]));
  Check(!Directory.Exists(root),"dirty fixture");
  Install(true,false);
  string data=Path.Combine(root,".havis-search");
  Check(Directory.GetAccessControl(data).AreAccessRulesProtected,"ACL");
  Check(!File.Exists(Path.Combine(root,@"target\debug\FindOcr.exe")),"optional OCR");
  dynamic shell=Activator.CreateInstance(Type.GetTypeFromProgID("WScript.Shell"));
  dynamic link=shell.CreateShortcut(Path.Combine(programs,"Find.lnk"));
  Check(link.TargetPath==exe && link.WorkingDirectory==root,"link");
  Check(login=="\""+Path.Combine(root,"FindLogin.exe")+"\"","login path");
  var start=$boot;
  Check(start.FileName==exe && start.Arguments=="--background" && start.UseShellExecute && start.Verb=="runas","login");
  Console.WriteLine("PASS fresh, ACL, Start link, login command, background UAC intent");
  string ui=Path.Combine(data,"find-ui.json"),cfg=Path.Combine(data,"source.json"),db=Path.Combine(data,"catalog.sqlite3");
  File.WriteAllText(ui,"{\"key\":\"Ctrl+Shift+K\",\"opacity\":85}");
  File.WriteAllText(cfg,"{\"watch\":true,\"ocr\":\"auto\"}");
  File.WriteAllBytes(db,new byte[]{0,255,1,2});
  string flag=Path.Combine(root,"old-version");
  File.WriteAllText(flag,"old");
  using(File.Open(Path.Combine(data,"running.lock"),FileMode.OpenOrCreate,FileAccess.ReadWrite,FileShare.None)){
   try{Install(false,false);throw new Exception("accepted busy");}catch(IOException){Check(File.Exists(flag),"busy");}
  }
  for(fault=1;fault<=3;fault++){
   try{Install(false,fault==3);Check(fault==3,"fault ignored");}
   catch(IOException e){Check(e.Message==(fault==1?"before":"after") && fault<3,"unexpected IO");}
   Check(File.Exists(flag)==(fault<3),"rollback");
   Check(File.ReadAllText(ui)=="{\"key\":\"Ctrl+Shift+K\",\"opacity\":85}" && File.ReadAllText(cfg)=="{\"watch\":true,\"ocr\":\"auto\"}" && Convert.ToBase64String(File.ReadAllBytes(db))=="AP8BAg==","data");
   Check(Directory.GetAccessControl(data).AreAccessRulesProtected,"lost ACL");
   Console.WriteLine("PASS step "+fault+" settings, sentinel, ACL");
  }
  Check(stopRequests==4 && login==null && File.Exists(Path.Combine(root,@"target\debug\FindOcr.exe"))==(Array.IndexOf(payload.GetManifestResourceNames(),"runtime")>=0),"upgrade choices");
  Install(true,false);
  Check(login!=null && !File.Exists(Path.Combine(root,@"target\debug\FindOcr.exe")),"reverse choices");
  Console.WriteLine("PASS both upgrade choices on and off");
  File.WriteAllText(Path.Combine(root,"Find.product"),"other");
  try{Install(false,false);throw new Exception("accepted unknown");}catch(IOException){}
  Console.WriteLine("PASS locked and unrecognized installations rejected");
 }
}
"@
 if($test -match 'Process\.Start\(|Registry\.|ProgramFiles|CurrentUser|SpecialFolder'){throw 'System integration leaked into fixture'}
 $test|Set-Content "$base\transaction.cs" -Encoding utf8
 $compiler=Join-Path $env:WINDIR Microsoft.NET\Framework64\v4.0.30319\csc.exe
 & $compiler /nologo /target:exe /platform:x64 /codepage:65001 /r:System.Windows.Forms.dll /r:System.Drawing.dll /r:Microsoft.CSharp.dll /r:System.IO.Compression.dll "/out:$base\transaction.exe" "$base\transaction.cs"
 if($LASTEXITCODE){throw 'compile'}
 & "$base\transaction.exe" $path
 if($LASTEXITCODE){throw 'transaction'}
 # Reserve an uncommon chord briefly. Send no keyboard input and touch no user shortcut.
 Add-Type -Path FindKey.cs -ReferencedAssemblies System.Windows.Forms,System.Windows.Forms.Primitives,System.ComponentModel.Primitives
 Add-Type 'using System;using System.Runtime.InteropServices;public class FindTestMessage{[DllImport("user32.dll")]public static extern IntPtr SendMessage(IntPtr h,int m,int w,int l);}'
 $hook=[FindKey]::new(6,135)
 try{
  if(!$hook.Registered){throw 'Ctrl+Shift+F24 unavailable'}
  $conflict=[FindKey]::new(6,135)
  try{if($conflict.Registered){throw 'conflict not detected'}}finally{$conflict.Dispose()}
  [void][FindTestMessage]::SendMessage($hook.Handle,0x312,92,0x870006)
  if($hook.Take()){throw 'wrong hotkey id'}
  [void][FindTestMessage]::SendMessage($hook.Handle,0x312,93,0x870006)
  if(!$hook.Take() -or $hook.Take()){throw 'hotkey delivery'}
 }finally{$hook.Dispose()}
 $again=[FindKey]::new(6,135)
 try{if(!$again.Registered){throw 'key not released'}}finally{$again.Dispose()}
 "PASS shortcut conflict, message routing and release"
 "Verified payload $hash"
 if((Resolve-Path -LiteralPath $base).Path -ne $base -or (Get-Item -LiteralPath $base).Attributes -band [IO.FileAttributes]::ReparsePoint){throw 'Unsafe fixture cleanup'}
 if(Get-ChildItem -LiteralPath $base -Force -Recurse -Attributes ReparsePoint){throw 'Unexpected link'}
 Remove-Item -LiteralPath $base -Recurse -Force
}finally{Pop-Location}
