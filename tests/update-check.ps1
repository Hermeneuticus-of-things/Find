param([string]$Controls="$PSScriptRoot/../find-controls.ps1")
$ErrorActionPreference='Stop'
$SelfTest=$true
. $Controls
if(Get-FindPublisherPins){throw 'Unexpected signer enrollment'}
if(Get-FindRelease @()){throw 'Empty feed'}
$asset=@{name='Find-Setup.exe';browser_download_url='https://github.com/Hermeneuticus-of-things/Find/releases/download/v0.4.2/Find-Setup.exe';digest=('sha256:'+'1'*64)}
$r=@(@{draft=$true;tag_name='v0.4.2';assets=@($asset)})
if(Get-FindRelease $r){throw 'Draft exposed'}
$r[0].draft=$false
if((Get-FindRelease $r).version -ne [version]'0.4.2.0'){throw 'metadata'}
$asset.browser_download_url='https://invalid.example/'
try{Get-FindRelease $r;throw 'accepted foreign URL'}catch{if($_.Exception.Message -ne 'Invalid GitHub release'){throw}}
$path=(Resolve-Path "$PSScriptRoot/../target/Find-Setup.exe").Path
$hash=(Get-FileHash $path).Hash
if(Test-FindPackage $path $hash ([version]'0.3.1.0')){throw 'Unsigned update accepted'}
function Show-FindUpdatePause{$script:blocked=$true}
Start-FindUpdate
if(!$script:blocked){throw 'Local update not blocked'}
'PASS empty feed, drafts, release URL, matching hash without trusted signature, local pause'
