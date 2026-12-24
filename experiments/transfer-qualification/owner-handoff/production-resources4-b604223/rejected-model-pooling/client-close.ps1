param([string]$Source,[int]$Port,[string]$Mode)
$ErrorActionPreference='Stop'
Set-StrictMode -Version 2.0
$api='http://127.0.0.1:'+$Port
$script:modelReadClient=$null
$script:modelStatusClient=$null
$script:Action=if($Mode -eq "short"){"List"}else{"Watch"}
$script:completionRecords=New-Object 'System.Collections.Generic.List[string]'
function Write-ConsoleCompletion($admission,[byte[]]$bytes){
 $script:completionRecords.Add([Convert]::ToBase64String($bytes))
}
. $Source
function One-Get([string]$path){
 $obj=Api 'GET' $path $null 5
 if($obj.models.Count -ne 2 -or $obj.models[0].name -cne 'owned:one' -or $obj.models[1].name -cne 'owned:two'){
  throw 'Unexpected inventory payload'
 }
}
function Measure-Read([int]$count){
 $process=[Diagnostics.Process]::GetCurrentProcess()
 $allocated=[GC]::GetTotalAllocatedBytes($true)
 $cpu=$process.TotalProcessorTime.TotalMilliseconds
 $sw=[Diagnostics.Stopwatch]::StartNew()
 for($i=0;$i -lt $count;$i++){
  One-Get '/api/ps'
 }
 $sw.Stop()
 $process.Refresh()
 return [ordered]@{requests=$count;wall_ms=$sw.Elapsed.TotalMilliseconds;cpu_ms=$process.TotalProcessorTime.TotalMilliseconds-$cpu;allocated_bytes=[GC]::GetTotalAllocatedBytes($true)-$allocated}
}
function Expect-Failure([string]$path,[int]$seconds){
 $sw=[Diagnostics.Stopwatch]::StartNew()
 try{[void](Api 'GET' $path $null $seconds);throw 'unexpected successful fixture'}
 catch{
  if($_.Exception.Message -like '*unexpected successful fixture*'){throw}
  $sw.Stop()
  return [ordered]@{failed=$true;elapsed_ms=$sw.Elapsed.TotalMilliseconds;message=$_.Exception.Message}
 }
}
try{
 if($Mode -eq 'swap'){
  $a=Api 'GET' '/api/ps' $null 5
  $b=Api 'GET' '/api/ps' $null 5
  ConvertTo-Json -InputObject @([string]$a.models[0].name,[string]$b.models[0].name) -Compress
 }elseif($Mode -eq 'short'){
  One-Get '/api/tags';One-Get '/api/ps';'short-ok'
 }elseif($Mode -eq 'bench'){
  # Assembly available equally before first measured GET; the original function
  # still calls Add-Type on every request.
  Add-Type -AssemblyName System.Net.Http
  $cold=Measure-Read 2
  $warm=Measure-Read 80
  ConvertTo-Json -InputObject ([ordered]@{cold=$cold;warm=$warm}) -Depth 6 -Compress
 }else{
  One-Get '/api/tags';One-Get '/api/ps'
  $redirect=Expect-Failure '/api/tags' 5
  $oversize=Expect-Failure '/api/tags' 5
  $chunked=Expect-Failure '/api/ps' 5
  $delay=Expect-Failure '/api/ps' 5
  One-Get '/api/tags'
  $slowbody=Expect-Failure '/api/ps' 5
  One-Get '/api/tags'
  $body=[ordered]@{model='owned:one';prompt='';stream=$false;keep_alive=0}
  $first=Api 'POST' '/api/generate' $body 5 ([object]::new())
  $second=Api 'POST' '/api/generate' $body 5 ([object]::new())
  One-Get '/api/ps'
  if(!$first.done -or !$second.done -or $script:completionRecords.Count -ne 2 -or
      $script:completionRecords[0] -cne $script:completionRecords[1]){throw 'Completion witness mismatch'}
  ConvertTo-Json -InputObject ([ordered]@{redirect=$redirect;oversize=$oversize;chunked=$chunked;delay=$delay;slowbody=$slowbody;witness=$script:completionRecords[0]}) -Depth 6 -Compress
 }
}finally{if($script:modelReadClient){$script:modelReadClient.Dispose();$script:modelReadClient=$null
$script:modelStatusClient=$null
$script:Action=if($Mode -eq "short"){"List"}else{"Watch"}}}
