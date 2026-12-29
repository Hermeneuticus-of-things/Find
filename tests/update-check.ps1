$ErrorActionPreference='Stop'
$SelfTest=$true
. "$PSScriptRoot/../find-controls.ps1"
$r=Invoke-RestMethod https://api.github.com/repos/Hermeneuticus-of-things/Find/releases -TimeoutSec 15
$i=Get-FindRelease $r
"GitHub $($i.version) $($i.hash)"
$path=(Resolve-Path "$PSScriptRoot/../target/Find-Setup.exe").Path
$hash=(Get-FileHash $path).Hash
if(!(Test-FindPackage $path $hash ([version]'0.3.1.0')) -or (Test-FindPackage $path ('0'*64) ([version]'0.3.1.0')) -or (Test-FindPackage $path $hash ([version][Diagnostics.FileVersionInfo]::GetVersionInfo($path).FileVersion))){throw 'package check'}
foreach($release in $r){foreach($asset in $release.assets){$asset.browser_download_url='https://invalid.example/'}}
try{Get-FindRelease $r;throw 'accepted foreign URL'}catch{if($_.Exception.Message -ne 'Invalid GitHub release'){throw}}
'PASS update checks'
