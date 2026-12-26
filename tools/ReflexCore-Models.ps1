# ReflexCore 0.6.2 local Ollama model lifecycle; NO external URLs, shell commands from models, or process kills.
# All output is bounded operational metadata (model names, not prompts or responses).
[CmdletBinding()]
param(
 [ValidateSet('List','Load','Stop','StopAll','Watch','SelfTest')][string]$Action='List',
 [string]$Model='',
 [ValidateRange(1,240)][int]$Minutes=15,
 [string]$LeaseId='',
 [switch]$SelfTest
)
$ErrorActionPreference='Stop'
Set-StrictMode -Version 2.0
$root=Split-Path $PSScriptRoot -Parent
$runtime=Join-Path $env:LOCALAPPDATA 'ReflexCore\runtime'
$globalStopPath=Join-Path $root 'data\bridge\global-stop.signal'
$startedUtc=[Diagnostics.Process]::GetCurrentProcess().StartTime.ToUniversalTime()
$leasePath=Join-Path $runtime 'model-lease.json'
$api='http://127.0.0.1:11434'
$utf8=[Text.UTF8Encoding]::new($false)
function Valid-Model([string]$name){return ($name.Length -ge 1 -and $name.Length -le 128 -and $name -cmatch '\A(?!.*:/)(?!.*//)(?!.*::)(?!.*\.\.)(?!.*[/:]\z)[A-Za-z0-9][A-Za-z0-9_.:/-]*\z')}
# Missing, unreadable and malformed state are different. Readers share atomic
# replacement, not in-place writers, and cap bytes before decoding any JSON.
function Read-ModelState([string]$path,[int]$limit) {
 try {$stream=[IO.File]::Open($path,[IO.FileMode]::Open,[IO.FileAccess]::Read,
          [IO.FileShare]::Read -bor [IO.FileShare]::Delete)}
 catch [IO.FileNotFoundException] {return $null}
 catch [IO.DirectoryNotFoundException] {return $null}
 try {
  $size=$stream.Length
  if($size -lt 2 -or $size -gt $limit){throw 'Invalid model state size.'}
  $bytes=New-Object byte[] ([int]$size)
  $n=0
  while($n -lt $bytes.Length){
   $got=$stream.Read($bytes,$n,$bytes.Length-$n)
   if(!$got){throw 'Incomplete model state.'}
   $n+=$got
  }
  if($stream.ReadByte() -ne -1){throw 'Model state changed during read.'}
  $offset=0
  if($n -ge 3 -and $bytes[0] -eq 239 -and $bytes[1] -eq 187 -and $bytes[2] -eq 191){$offset=3}
  $raw=[Text.UTF8Encoding]::new($false,$true).GetString($bytes,$offset,$n-$offset).Trim()
  if(!$raw.StartsWith('{') -or !$raw.EndsWith('}')){throw 'Expected model state object.'}
  return (ConvertFrom-Json -InputObject $raw -ErrorAction Stop)
 } catch {throw 'Invalid model state. The original record has been preserved.'}
 finally {$stream.Dispose()}
}
function Has-StateFields($state,[string[]]$names){
 $actual=@($state.PSObject.Properties.Name)
 if($actual.Count -ne $names.Count){return $false}
 foreach($name in $names){if($actual -cnotcontains $name){return $false}}
 return $true
}
function Read-Lease {
 $lease=Read-ModelState $leasePath 2048
 if($null -eq $lease){return $null}
 if(!(Has-StateFields $lease @('schema','id','model','until_utc')) -or
    $lease.schema -isnot [string] -or $lease.schema -cne 'reflexcore.model.lease.v1' -or $lease.id -isnot [string] -or
    $lease.id -cnotmatch '\A[a-f0-9]{32}\z' -or $lease.model -isnot [string] -or !(Valid-Model $lease.model)){
  throw 'Invalid model lease. The original record has been preserved.'
 }
 # PowerShell releases can return a JSON timestamp as a string or DateTime.
 $date=$lease.until_utc
 if($date -is [DateTime] -and $date.Kind -ne [DateTimeKind]::Unspecified){$end=$date.ToUniversalTime()}
 elseif($date -is [string] -and $date -cmatch '\A\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(\.\d{1,7})?(Z|[+-]\d{2}:\d{2})\z'){
  $instant=[DateTimeOffset]::MinValue
  if(![DateTimeOffset]::TryParse($date,[Globalization.CultureInfo]::InvariantCulture,
      [Globalization.DateTimeStyles]::None,[ref]$instant)){throw 'Invalid model lease expiration.'}
  $end=$instant.UtcDateTime
 }else{throw 'Invalid model lease expiration.'}
 $lease.until_utc=$end.ToString('o',[Globalization.CultureInfo]::InvariantCulture)
 return $lease
}
function Put-Json([string]$path,[object]$value){
 if(-not(Test-Path $runtime)){[void](New-Item -ItemType Directory -Path $runtime -Force)}
 $tmp=$path+'.reflex-tmp-'+[guid]::NewGuid().ToString('N')
 try{
  [IO.File]::WriteAllText($tmp,($value | ConvertTo-Json -Depth 5 -Compress),$utf8)
  if([IO.File]::Exists($path)){[IO.File]::Replace($tmp,$path,[NullString]::Value)}
  else{[IO.File]::Move($tmp,$path)}
 }finally{if(Test-Path $tmp){Remove-Item -LiteralPath $tmp -Force}}
}
. (Join-Path $PSScriptRoot 'ReflexCore-NeuralReservation.ps1')
function Api([string]$method,[string]$path,[object]$body=$null,[int]$seconds=30,$admission=$null){
 Add-Type -AssemblyName System.Net.Http
 $handler=New-Object System.Net.Http.HttpClientHandler
 $handler.UseProxy=$false
 $handler.AllowAutoRedirect=$false
 $client=[System.Net.Http.HttpClient]::new($handler)
 $client.Timeout=[TimeSpan]::FromSeconds($seconds)
 $client.MaxResponseContentBufferSize=if($admission){32768}else{524288}
 $response=$null
 try{
  $uri=$api+$path
  if($method -eq 'GET'){$response=$client.GetAsync($uri).GetAwaiter().GetResult()}
  else{
   $json=ConvertTo-Json -InputObject $body -Depth 8 -Compress
   $content=[System.Net.Http.StringContent]::new($json,[Text.Encoding]::UTF8,'application/json')
   try{$response=$client.PostAsync($uri,$content).GetAwaiter().GetResult()}finally{$content.Dispose()}
  }
  if(-not $response.IsSuccessStatusCode){throw ('Ollama HTTP '+[int]$response.StatusCode)}
  if($admission){
   if([int]$response.StatusCode -ne 200){throw 'Provider completion unavailable.'}
   $raw=$response.Content.ReadAsByteArrayAsync().GetAwaiter().GetResult()
   Write-ConsoleCompletion $admission $raw
  }
  $s=$response.Content.ReadAsStringAsync().GetAwaiter().GetResult()
  if($s.Length -gt 524288){throw 'Ollama metadata response exceeded limit'}
  $parsed=$s | ConvertFrom-Json -ErrorAction Stop
  return $parsed
 }finally{if($response){$response.Dispose()};$client.Dispose();$handler.Dispose()}
}
function Models([string]$kind,[int]$seconds=30){
 $o=Api 'GET' $kind $null $seconds
 if($null -eq $o.models){return @()}
 return @($o.models | ForEach-Object {
  $name=if($_.name){[string]$_.name}elseif($_.model){[string]$_.model}else{''}
  if(Valid-Model $name){$name}
 } | Where-Object{$_} | Select-Object -Unique)
}
# Private, bounded status events: no prompts, screenshots, window titles or file paths.
$eventDir=Join-Path $env:LOCALAPPDATA 'ReflexCore\diagnostics\models'
$eventPath=Join-Path $eventDir 'lease-events.jsonl'
function Lease-Event([string]$code,[string]$model=''){
 try{
  if(-not(Test-Path $eventDir)){[void](New-Item -ItemType Directory -Path $eventDir -Force)}
  if((Test-Path $eventPath) -and (Get-Item $eventPath).Length -gt 262144){
   Move-Item -LiteralPath $eventPath -Destination ($eventPath+'.previous') -Force
  }
  $value=[ordered]@{schema='reflexcore.model.lease.event.v1';at_utc=[DateTime]::UtcNow.ToString('o');code=$code;model=$model}
  [IO.File]::AppendAllText($eventPath,((ConvertTo-Json -InputObject $value -Compress)+[Environment]::NewLine),$utf8)
 }catch{}
}
function Lease-Refresh-Needed([DateTime]$expires,[DateTime]$deadline,[DateTime]$now){
 # Reassert only if another client shortened Ollama's independent keep_alive.
 return (($deadline-$now).TotalSeconds -gt 18 -and ($expires-$now).TotalSeconds -lt 16)
}
function Generate([string]$name,$keepAlive,[int]$seconds,$admission=$null){
 $reply=Api 'POST' '/api/generate' @{model=$name;prompt='';stream=$false;keep_alive=$keepAlive} $seconds $admission
 if($reply.done -isnot [bool] -or !$reply.done -or $reply.model -cne $name){
  throw 'Provider completion unconfirmed.'
 }
}
function Clear-Lease([string]$id){
 $prev=Read-Lease
 if($prev -and $prev.id -ceq $id){[IO.File]::Delete($leasePath)}
}
# The short state mutex orders cancellation, publication and owner handoff.
# The separate owner mutex fences endpoint mutations without blocking List or Stop.
$stopPath=Join-Path $runtime 'model-stop.json'
function Enter-Mutex($mutex,[int]$timeout){
 try{return $mutex.WaitOne($timeout)}catch [Threading.AbandonedMutexException]{return $true}
}
function Read-Stops {
 $state=Read-ModelState $stopPath 4096
 if($null -eq $state){return @{models=@();all=$false;unknown=$false}}
 if(!(Has-StateFields $state @('schema','models','all','unknown')) -or $state.schema -isnot [string] -or $state.schema -cne 'reflexcore.models.stop.v1' -or
    $state.all -isnot [bool] -or $state.unknown -isnot [bool] -or $state.models -isnot [array] -or
    $state.models.Count -gt 16 -or ($state.all -and $state.models.Count)){throw 'Invalid model cancellation state.'}
 $unique=[Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
 foreach($name in $state.models){
  if($name -isnot [string] -or !(Valid-Model $name) -or !$unique.Add($name)){throw 'Invalid model cancellation target.'}
 }
 return $state
}
function Write-Stops($state){
 if(!$state.all -and !@($state.models).Count){[IO.File]::Delete($stopPath);return}
 Put-Json $stopPath @{schema='reflexcore.models.stop.v1';models=@($state.models);all=$state.all;unknown=$state.unknown}
}
function Lock-State {
 if(!(Enter-Mutex $stateMutex 1500)){throw 'Model lifecycle state busy.'}
}
function Enter-Owner([string]$stop=''){
 Lock-State
 try{
  if($stop){
   $state=Read-Stops
   if($stop -ceq '*'){$state.all=$true;$state.models=@()}
   elseif(!$state.all -and $state.models -cnotcontains $stop){
    if(@($state.models).Count -ge 16){throw 'Model cancellation capacity reached.'}
    $state.models=@($state.models)+@($stop)
   }
   Write-Stops $state
  }
  return (Enter-Mutex $ownerMutex 0)
 }finally{$stateMutex.ReleaseMutex()}
}
function Finish-Owner([bool]$providerKnown,[bool]$explicitStop=$false){
 $stopwatch=[Diagnostics.Stopwatch]::StartNew()
 $owns=$true
 try{
  while($true){
   Lock-State
   try{
    $state=Read-Stops
    if(!$state.all -and !@($state.models).Count){
     $ownerMutex.ReleaseMutex();$owns=$false
     return 'confirmed'
    }
    if(!$providerKnown -or ($state.unknown -and !$explicitStop) -or $stopwatch.Elapsed.TotalSeconds -ge 50){
     $state.unknown=$true;Write-Stops $state
     $ownerMutex.ReleaseMutex();$owns=$false
     return 'unknown'
    }
   }finally{$stateMutex.ReleaseMutex()}
   # The owner alone can mutate the provider and complete pending requests.
   # Keep the request visible during the POST so matching Stop calls coalesce.
   $all=$state.all
   $target=''
   try{
    if($all){$targets=@(Models '/api/ps' 5)}
    else{$target=$state.models[0];$targets=@($target)}
    foreach($name in $targets){
     if($stopwatch.Elapsed.TotalSeconds -ge 50){throw 'Model cleanup deadline reached'}
     Generate $name 0 15
    }
    $previous=Read-Lease
    if($previous -and ($all -or $previous.model -ceq $target)){Clear-Lease $previous.id}
   }catch{
    $providerKnown=$false
    continue
   }
   Lock-State
   try{
    $state=Read-Stops
    if($all){$state.all=$false;$state.models=@()}
    elseif(!$state.all){$state.models=@($state.models | Where-Object {$_ -cne $target})}
    if($explicitStop){$state.unknown=$false}
    Write-Stops $state
   }finally{$stateMutex.ReleaseMutex()}
  }
 }finally{if($owns){$ownerMutex.ReleaseMutex()}}
}
function Assert-NotStopped([string]$name){
 if($Action -eq 'Load' -and [IO.File]::Exists($globalStopPath)){
  $stop=[DateTime]::MinValue
  $stamp=[IO.File]::ReadAllText($globalStopPath)
  if([DateTime]::TryParse($stamp,[Globalization.CultureInfo]::InvariantCulture,[Globalization.DateTimeStyles]::RoundtripKind,[ref]$stop) -and
     $stop.ToUniversalTime() -ge $startedUtc){throw 'Model load cancelled by Stop All.'}
 }
 $state=Read-Stops
 if($state.all -or $state.models -ccontains $name){throw 'Model operation cancelled by Stop.'}
}
function Watch-Once {
 if(!(Enter-Owner)){return 'busy'}
 $reservation=$null
 $providerKnown=$true
 try{
  $l=Read-Lease
  if(!$l -or $l.schema -cne 'reflexcore.model.lease.v1' -or $l.id -cne $LeaseId){return 'ended'}
  if(!(Valid-Model $l.model)){throw 'Invalid model lease'}
  $name=$l.model
  Assert-NotStopped $name
  $end=[DateTime]::Parse($l.until_utc,[Globalization.CultureInfo]::InvariantCulture,[Globalization.DateTimeStyles]::RoundtripKind)
  $now=[DateTime]::UtcNow
  if($end.ToUniversalTime() -gt $now.AddMinutes(240)){
   # A shifted clock or damaged lease is not authority for a longer TTL.
   throw 'Lease deadline exceeds the supported window.'
  }
  if($now -ge $end){$keepAlive=0}
  else{
   try{$ps=Api 'GET' '/api/ps' $null 5}catch{
    Lease-Event 'status_probe_failed' $name
    return 'waiting'
   }
   $loaded=@($ps.models | Where-Object {$_ -and ($_.name -ceq $name -or $_.model -ceq $name)}) | Select-Object -First 1
   if(!$loaded){
    Clear-Lease $LeaseId
    Lease-Event 'unloaded_before_deadline' $name
    return 'ended'
   }
   $expires=$now.AddSeconds(15)
   [void][DateTime]::TryParse([string]$loaded.expires_at,[Globalization.CultureInfo]::InvariantCulture,[Globalization.DateTimeStyles]::RoundtripKind,[ref]$expires)
   if(!(Lease-Refresh-Needed $expires.ToUniversalTime() $end $now)){return 'waiting'}
   $keepAlive=('{0}s' -f [Math]::Max(1,[Math]::Ceiling(($end-[DateTime]::UtcNow).TotalSeconds)))
  }
  $reservation=Start-NeuralReservation 'console' $name
  Assert-NotStopped $name
  $providerKnown=$false
  Generate $name $keepAlive 60 $reservation
  $providerKnown=$true
  if($keepAlive -eq 0){
   Clear-Lease $LeaseId
   Lease-Event 'lease_deadline_unloaded' $name
   return 'ended'
  }
  Lease-Event 'keep_alive_reasserted' $name
  return 'waiting'
 }finally{
  try{if($reservation){Close-NeuralReservation $reservation $providerKnown}}
  finally{[void](Finish-Owner $providerKnown)}
 }
}
# Keep both supported forms: -Action SelfTest (original public API) and
# -SelfTest (installer convention). Never allow a conflicting action to run.
if($SelfTest){
 if($PSBoundParameters.ContainsKey('Action') -and $Action -ne 'SelfTest'){throw 'Conflicting self-test and model action'}
 $Action='SelfTest'
}
if($Action -eq 'SelfTest'){
 foreach($bad in @('../cmd','foo bar','https://evil','http:/evil','foo//bar','foo/','/foo','foo:','foo::tag','foo..bar','foo\bar','a|b','foo`nbar')){if(Valid-Model $bad){throw ('Model id guard failed for invalid fixture: '+$bad)}}
 foreach($good in @('qwen3-vl:2b-instruct','namespace/model:tag','registry.example:5000/library/model:1.0','llama3.2:latest')){if(-not(Valid-Model $good)){throw ('Valid model rejected: '+$good)}}
 if($Minutes -lt 1 -or $Minutes -gt 240){throw 'Duration guard failed'}
 if(-not(Lease-Refresh-Needed ([DateTime]::UtcNow.AddSeconds(5)) ([DateTime]::UtcNow.AddMinutes(15)) ([DateTime]::UtcNow))){throw 'Lease shortening regression'}
 Write-Host '[ReflexCore] Model manager guard self-test passed; no Ollama request or process created.'
 exit 0
}
# Hash the per-user state directory so disposable test roots never share locks.
$hash=[Security.Cryptography.SHA256]::Create()
try{$key=[BitConverter]::ToString($hash.ComputeHash($utf8.GetBytes([IO.Path]::GetFullPath($runtime).ToUpperInvariant()))).Replace('-','')}
finally{$hash.Dispose()}
$stateMutex=[Threading.Mutex]::new($false,"Local\ReflexCoreModelState-$key")
$ownerMutex=[Threading.Mutex]::new($false,"Local\ReflexCoreModelOwner-$key")
if($Action -eq 'Watch'){
 if($LeaseId -cnotmatch '^[a-f0-9]{32}$'){throw 'Invalid lease id'}
 while($true){
  try{
   $result=Watch-Once
   if($result -eq 'ended'){exit 0}
   if($result -eq 'busy'){
    $current=Read-Lease
    if(!$current -or $current.id -cne $LeaseId -or [DateTime]::Parse($current.until_utc).ToUniversalTime() -le [DateTime]::UtcNow){exit 0}
   }
  }catch{
   # Keep the lease on admission or provider failure. Wait for Ollama's deadline.
   Lease-Event 'lease_watch_failed'
   exit 1
  }
  Start-Sleep -Seconds 4
 }
}
if($Action -eq 'List'){
 $installed=@(Models '/api/tags')
 $loaded=@(Models '/api/ps')
 $lease=Read-Lease
 $safeLease=$null
 if($lease -and $lease.schema -eq 'reflexcore.model.lease.v1' -and (Valid-Model ([string]$lease.model))){
  $safeLease=[ordered]@{model=[string]$lease.model;until_utc=[string]$lease.until_utc}
 }
 $state=Read-Stops
 $pending=$state.all -or @($state.models).Count -gt 0
 $cleanup=if($state.unknown){'unknown'}elseif($pending){'pending'}else{'none'}
 $result=[ordered]@{schema='reflexcore.models.status.v1';installed=@($installed);loaded=@($loaded);lease=$safeLease;cancellation_pending=$pending;cleanup=$cleanup}
 ConvertTo-Json -InputObject $result -Depth 5 -Compress
 exit 0
}
if($Action -eq 'Load'){
 if(-not (Valid-Model $Model)){throw 'Invalid model id'}
 if(!(Enter-Owner)){throw 'Another Model Console operation owns the provider.'}
 $reservation=$null
 $providerKnown=$true
 try{
  # Do not submit a replacement load when existing ownership is unreadable.
  [void](Read-Lease)
  Assert-NotStopped $Model
  $installed=@(Models '/api/tags')
  if($installed -cnotcontains $Model){throw 'Model is not installed locally; use Ollama to pull it first'}
  $reservation=Start-NeuralReservation 'console' $Model
  Assert-NotStopped $Model
  $providerKnown=$false
  Generate $Model ('{0}m' -f $Minutes) 180 $reservation
  $providerKnown=$true
  $confirmed=$false
  for($attempt=0;$attempt -lt 3;$attempt++){
   Assert-NotStopped $Model
   if(@(Models '/api/ps' 5) -ccontains $Model){$confirmed=$true;break}
   Start-Sleep -Seconds 1
  }
  if(!$confirmed){throw 'Ollama did not confirm model residency in /api/ps'}
  $id=[guid]::NewGuid().ToString('N')
  $expires=[DateTime]::UtcNow.AddMinutes($Minutes).ToString('o')
  Lock-State
  try{
   Assert-NotStopped $Model
   Put-Json $leasePath @{schema='reflexcore.model.lease.v1';id=$id;model=$Model;until_utc=$expires}
   $ps=Join-Path $env:SystemRoot 'System32\WindowsPowerShell\v1.0\powershell.exe'
   $args='-NoProfile -NonInteractive -ExecutionPolicy Bypass -File "'+$PSCommandPath+'" -Action Watch -LeaseId '+$id
   try{[void](Start-Process -FilePath $ps -ArgumentList $args -WorkingDirectory $root -WindowStyle Hidden -PassThru)}
   catch{
    Clear-Lease $id
    $state=Read-Stops
    if(!$state.all -and $state.models -cnotcontains $Model){$state.models=@($state.models)+@($Model);Write-Stops $state}
    throw 'Timed lease supervisor could not start.'
   }
   Lease-Event 'lease_started_confirmed' $Model
   ConvertTo-Json -InputObject ([ordered]@{schema='reflexcore.models.action.v1';ok=$true;action='load';model=$Model;verified_loaded=$true;until_utc=$expires}) -Compress
  }finally{$stateMutex.ReleaseMutex()}
 }finally{
  try{if($reservation){Close-NeuralReservation $reservation $providerKnown}}
  finally{[void](Finish-Owner $providerKnown)}
 }
 exit 0
}
if($Action -in @('Stop','StopAll')){
 $all=$Action -eq 'StopAll'
 if(!$all -and !(Valid-Model $Model)){throw 'Invalid model id'}
 $stop=if($all){'*'}else{$Model}
 $owned=$false
 $cleanup='pending'
 try{
  try{$owned=Enter-Owner $stop}
  finally{
   # The local task stop has its own authority. It must not be lost just
   # because the provider ledger is unreadable or its lock times out.
   if($all){
    $bridge=Join-Path $root 'data\bridge'
    if(!(Test-Path $bridge)){[void](New-Item -ItemType Directory -Path $bridge -Force)}
    [IO.File]::WriteAllText($globalStopPath,[DateTime]::UtcNow.ToString('o'),$utf8)
   }
  }
  if($all){try{[void](Api 'POST' '/api/agent/stop' @{} 2)}catch{}}
 }finally{if($owned){$cleanup=Finish-Owner $true $true}}
 $actionName=if($all){'stop-all'}else{'stop'}
 ConvertTo-Json -InputObject ([ordered]@{schema='reflexcore.models.action.v1';ok=($cleanup -eq 'confirmed');action=$actionName;cancellation_requested=$true;cleanup=$cleanup;tasks_stop_requested=$all}) -Compress
 if($cleanup -eq 'unknown'){exit 2}
 exit 0
}
throw 'Unsupported operation'
