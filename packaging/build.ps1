#requires -Version 7.0
param([switch]$Release)
$ErrorActionPreference='Stop'
Push-Location (Split-Path $PSScriptRoot)
try{
 $compiler=Join-Path $env:WINDIR Microsoft.NET\Framework64\v4.0.30319\csc.exe
 $opts=@('/nologo','/target:winexe','/win32icon:Find.ico','/platform:x64','/optimize+','/codepage:65001','/r:System.Windows.Forms.dll','/r:System.Drawing.dll','/r:System.Management.dll','/r:Microsoft.CSharp.dll','/r:System.IO.Compression.dll')
 [void][IO.Directory]::CreateDirectory((Join-Path (Get-Location) target/find))
 & $compiler @opts /define:BOOT /out:target\find\FindLogin.exe packaging\FindWindows.cs
 if($LASTEXITCODE){throw 'Login launcher'}
 & $compiler @opts /win32manifest:packaging\admin.manifest /out:target\find\Find.exe packaging\FindWindows.cs
 if($LASTEXITCODE){throw 'Launcher'}
 $engine=if($Release){"release"}else{"debug"}
 $assets=@('/resource:target\find\Find.exe,Find.exe','/resource:target\find\FindLogin.exe,FindLogin.exe',"/resource:target\$engine\havis-search-core.exe,engine")
 if(!$Release){
 & $compiler /nologo /target:exe /platform:x64 /optimize+ /r:System.Drawing.dll /out:target\debug\FindOcr.exe packaging\FindOcr.cs
 if($LASTEXITCODE){throw 'OCR bridge'}
 $wheel='models\ocr-lab\tesserocr-2.13.0-cp312-cp312-win_amd64.whl'
 if((Get-FileHash $wheel).Hash -ne '2659f0ebd5b203e976a738140e1f9ccb25bb22cb672aa6a6efb809ae348551fd'){throw 'OCR runtime digest'}
 $assets+="/resource:$wheel,runtime"
 $assets+='/resource:target\debug\FindOcr.exe,FindOcr.exe'
 foreach($lang in 'ron','eng','fra','deu','spa','ita'){$assets+="/resource:models\ocr-lab\$lang.traineddata,$lang.traineddata"}
 $assets+='/resource:models\ocr-lab\LICENSE,Tesseract-LICENSE.txt'
 }
 foreach($file in 'LICENSE','THIRD-PARTY-NOTICES.txt','Find.ico','FindWindow.cs','find-style.ps1','desktop.ps1','Find.ps1','FindKey.cs','find-controls.ps1','DEPENDENCIES.txt','LICENSE-Anything.txt'){$assets+="/resource:$file,$file"}
 & $compiler @opts @assets /define:SETUP /win32manifest:packaging\admin.manifest /out:target\Find-Setup.exe packaging\FindWindows.cs
 if($LASTEXITCODE){throw 'Installer'}
 Get-FileHash target\Find-Setup.exe|Select-Object Hash
}finally{Pop-Location}
