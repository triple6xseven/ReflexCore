#Requires -Version 5.1
# One user preference for all worktrees. A fresh value on every enable prevents
# a late reply from surviving an off/on cycle. Only Studio changes this file.
function Open-UsageConsent([string]$Expected) {
    if(!$usageConsent){return}
    $file=$null
    try {
        $info=[IO.FileInfo]::new($usageConsent)
        if(!$info.Exists -or $info.Length -ne 32 -or
           ($info.Attributes -band [IO.FileAttributes]::ReparsePoint)){return}
        $file=[IO.File]::Open($usageConsent,'Open','Read','Read')
        $bytes=[byte[]]::new(32)
        if($file.Length -ne 32 -or $file.Read($bytes,0,32) -ne 32){return}
        $value=[Text.Encoding]::ASCII.GetString($bytes)
        if($value -cnotmatch '\A[a-f0-9]{32}\z' -or ($Expected -and $Expected -cne $value)){return}
        # Hold this handle only across a local publication, never a network wait.
        $proof=@{epoch=$value;file=$file}
        $file=$null
        $proof
    } catch { } finally { if($file){$file.Dispose()} }
}
function Get-UsageEpoch {
    $proof=Open-UsageConsent
    if($proof){$proof.file.Dispose();$proof.epoch}
}
function Request-UsageSlot([string]$Epoch) {
    if(!$Epoch -or (Get-UsageEpoch) -cne $Epoch){return}
    $lock=$null
    try {
        $lock=[Threading.Mutex]::new($false,"Local\ReflexCore.CodexUsage.$Epoch")
        try { $owned=$lock.WaitOne(0) } catch [Threading.AbandonedMutexException] { $owned=$true }
        if($owned){$permit=$lock;$lock=$null;return $permit}
    } catch { } finally { if($lock){$lock.Dispose()} }
}
function Get-UsageNumber($Value,[long]$Maximum) {
    if(($Value -is [int] -or $Value -is [long]) -and $Value -ge 0 -and $Value -le $Maximum){return $Value}
}
function Get-UsageWindow($Label,$Used,$Duration,$Reset,$Slot) {
    if(($Used -isnot [int] -and $Used -isnot [long] -and $Used -isnot [double]) -or
       !($Used -ge 0 -and $Used -le 100)){return}
    if($Label -isnot [string] -or $Label -cnotmatch '\A[a-zA-Z0-9_.-]{1,64}\z'){$Label=$null}
    if($Slot -isnot [string] -or $Slot -cnotin 'primary','secondary'){$Slot=$null}
    [ordered]@{
        limit=$Label;slot=$Slot;used_percent=$Used;remaining_percent=100-$Used
        window_minutes=(Get-UsageNumber $Duration 5256000)
        reset_unix=(Get-UsageNumber $Reset 253402300799)
    }
}
function Read-UsageCache {
    $cached=[ordered]@{v=1;source='local_snapshot';state='unavailable';windows=@();forecast=$null}
    $stream=$null
    try {
        if(!$usagePath){return $cached}
        $stream=[IO.File]::Open($usagePath,'Open','Read','Read')
        if($stream.Length -gt 8192){return $cached}
        $bytes=[byte[]]::new([int]$stream.Length)
        if($stream.Read($bytes,0,$bytes.Length) -ne $bytes.Length){return $cached}
        $snapshot=[Text.UTF8Encoding]::new($false,$true).GetString($bytes)|ConvertFrom-Json
        if($snapshot.v -ne 1 -or $snapshot.source -cne 'managed_app_server' -or
            $snapshot.state -cne 'observed' -or $snapshot.windows -isnot [array]){return $cached}
        # PowerShell can return an ISO timestamp as either a string or a DateTime.
        # Do not stringify the latter: that drops its offset and fractional seconds.
        $instant=if($snapshot.observed_utc -is [DateTime]){[DateTimeOffset]::new($snapshot.observed_utc)}
            elseif($snapshot.observed_utc -is [string]){[DateTimeOffset]::Parse($snapshot.observed_utc,[Globalization.CultureInfo]::InvariantCulture)}
            else{return $cached}
        $age=[DateTimeOffset]::UtcNow-$instant
        if($age.TotalSeconds -lt 0){return $cached}
        $windows=@(foreach($w in ($snapshot.windows|Select-Object -First 8)){
            Get-UsageWindow $w.limit $w.used_percent $w.window_minutes $w.reset_unix $w.slot
        })
        if(!$windows.Count){return $cached}
        $cached.account_identity='unverified'
        $cached.windows=$windows
        $cached.observed_utc=$instant.UtcDateTime.ToString('o')
        if($snapshot.sample -is [string] -and $snapshot.sample -cin 'explicit','after_turn'){
            $cached.sample=$snapshot.sample
            $cached.state=if($age.TotalSeconds -le 120){'recent_snapshot'}else{'stale_snapshot'}
            $cached.age_seconds=[long]$age.TotalSeconds
        }else{
            # Older builds sometimes recorded completion rather than receipt time.
            $cached.state='historical_timestamp_unverified'
        }
    } catch { } finally { if($stream){$stream.Dispose()} }
    $cached
}
function Read-UsageSample([string]$Kind,[int]$RequestId) {
    $proof=Open-UsageConsent $epoch
    if(!$proof){return}
    try {
        $child.StandardInput.WriteLine('{"id":'+$RequestId+',"method":"account/rateLimits/read","params":{}}')
    } finally { $proof.file.Dispose() }
    $reply=Receive $RequestId -Optional
    $received=[DateTime]::UtcNow.ToString('o')
    $buckets=@($reply.rateLimits)
    if($reply.rateLimitsByLimitId){$buckets=@($reply.rateLimitsByLimitId.psobject.Properties | ForEach-Object {$_.Value})}
    $windows=@(foreach($bucket in ($buckets|Select-Object -First 4)){
        foreach($slotName in 'primary','secondary'){
            $w=$bucket.$slotName
            Get-UsageWindow $bucket.limitId $w.usedPercent $w.windowDurationMins $w.resetsAt $slotName
        }
    })
    if(!$windows.Count){return}
    $result=[ordered]@{v=1;source='managed_app_server';state='observed';sample=$Kind
        account_identity='unverified';observed_utc=$received;windows=$windows;forecast=$null}
    $proof=Open-UsageConsent $epoch
    if(!$proof){return}
    try {
        if($usagePath){
            $temp=$usagePath+'.'+[guid]::NewGuid().ToString('N')
            try {
                [IO.File]::WriteAllText($temp,($result|ConvertTo-Json -Depth 4 -Compress))
                if([IO.File]::Exists($usagePath)){[IO.File]::Replace($temp,$usagePath,($usagePath+'.previous'))}
                else{[IO.File]::Move($temp,$usagePath)}
                $result.saved=$true
            } catch { $result.saved=$false } finally { if([IO.File]::Exists($temp)){[IO.File]::Delete($temp)} }
        }
        $result
    } finally { $proof.file.Dispose() }
}
