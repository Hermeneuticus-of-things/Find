$ErrorActionPreference='Stop'
foreach($p in 'Find.ps1','find-controls.ps1','desktop.ps1'){
 $errors=$null
 $ast=[Management.Automation.Language.Parser]::ParseFile((Join-Path $PSScriptRoot "../$p"),[ref]$null,[ref]$errors)
 if($errors){throw $errors[0]}
 foreach($fn in $ast.FindAll({param($n) $n -is [Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -in 'Get-FindOption','Convert-FindExclusions','Initialize-FindJobs','Save-FindSummary','Format-FindRatio','Get-FindProgress','Read-FindIndexJobs','Get-FindStorage','Initialize-FindStoreDirectory'},$true)){
  . ([scriptblock]::Create($fn.Extent.Text))
 }
}
function Resize-HavisHud{}
$fixed=@('C:\','D:\')
$homeDir='default'
if((Get-FindStorage '') -ne 'default'){throw 'default'}
foreach($bad in '\\remote\','..\','D:\folder','D:','Z:\'){
 try{Get-FindStorage $bad;throw 'accepted'}catch{if($_.Exception.Message -eq 'accepted'){throw}}
}
$lines=@('{"state":"progress","visited":4,"attempts":2,"nonempty":1}', '{"full":true,"changed":3,"reused":1,"outstanding":1,"visited":4,"extracted":2,"text_files":1,"attempts":2,"nonempty":1}', '{"state":"offline"}','{"full":false,"visited":1,"attempts":0}','broken','{"full":true,"indexed":12,"visited":14,"changed":1,"reused":10,"outstanding":3}')
$stream=[IO.StringReader]::new(($lines -join [Environment]::NewLine))
$job=@{disk='D:';watch=$true;next=$stream.ReadLineAsync();process=@{StandardOutput=$stream}}
$VolumeJobs=@($job)
$state=@{};$status=@{};$box=@{Text=''};$SelfTest=$true
$env:FIND_OCR='auto'
Read-FindIndexJobs
if(!$state.busy -or $state.details -notmatch '1/2 \(50'){throw 'progress'}
Read-FindIndexJobs
if(!$job.ready -or !$job.last -or $job.coverage -notmatch '3/4 \(75'){throw "summary $($state.details)"}
$state.nextProgress=0
Read-FindIndexJobs
if(!$job.offline){throw 'offline'}
Read-FindIndexJobs
if(!$job.done -or $job.offline -or !$job.lastFull){throw 'reconnect'}
Read-FindIndexJobs
if(!$job.error){throw 'bad frame'}
Read-FindIndexJobs
if($job.error -or $job.previous -ne 14 -or $job.coverage -notmatch '9/12'){throw 'recovery / SQL count'}
$prior=@{'C:'=@{previous=55}}
function Save-FindJson($path,$value){$script:savedStatus=$value|ConvertTo-Json -Depth 6|ConvertFrom-Json -AsHashtable}
Save-FindSummary
$prior=$savedStatus.volumes
$job.previous=0
Initialize-FindJobs
if($prior['C:'].previous -ne 55 -or $job.previous -ne 14){throw 'history merge'}
$mock=@{stats=@{full=$true;visited=100;elapsed_ms=10000};previous=300}
if((Get-FindProgress $mock).detail -notmatch '20 s '){throw 'eta'}
foreach($phase in 'error','paused','offline','done'){
 $mock[$phase]=$true
 if((Get-FindProgress $mock).detail -match '20 s '){throw "eta $phase"}
 $mock[$phase]=$false
}
$mock.previous=0
if((Get-FindProgress $mock).detail -match 'Estimare'){throw 'first pass'}
foreach($key in 'images','maxMb','pages'){
 if((Get-FindOption @{} $key) -ne (Get-FindOption @{images=$true;maxMb=8;pages=4} $key)){throw "default $key"}
}
if((Convert-FindExclusions ' .pdf; txt ') -ne 'pdf,txt'){throw 'valid'}
foreach($bad in 'a,,b','.tar.gz','*.tmp'){if($null -ne (Convert-FindExclusions $bad)){throw $bad}}
'PASS frame recovery, SQL count, history merge, ETA guards, defaults and exclusions'
$env:FIND_OCR='off'
if((Get-FindProgress $job).short -notmatch 'oprit' -or (Format-FindRatio 0 0) -match '%'){throw 'off'}
'PASS storage input, live counts, 75% file coverage, 50% OCR yield, offline, reconnect, malformed frame, disabled OCR'

$testDir=Join-Path $PSScriptRoot ('../fixtures/run-status-'+[guid]::NewGuid().ToString('N'))
try{
 $saved=Initialize-FindStoreDirectory $testDir
 if($saved -ne $testDir -or !(Get-Acl -LiteralPath $testDir).AreAccessRulesProtected){throw 'ACL'}
 if((Initialize-FindStoreDirectory $testDir) -ne $testDir){throw 'reopen'}
 'PASS protected test directory and reopen'
}finally{
 if(Test-Path -LiteralPath $testDir){[IO.Directory]::Delete($testDir,$false)}
}
