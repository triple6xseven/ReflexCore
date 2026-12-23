#Requires -Version 5.1
[CmdletBinding()]
param(
    [ValidateSet('Usage','Qualify','Resume','Cached','QualifyTurn','Develop')][string]$Action='Cached',
    [ValidatePattern('^[A-Za-z0-9-]{1,64}$')][string]$ThreadId,
    [ValidateLength(1,320)][string]$Objective,
    [ValidateLength(1,320)][string]$Next
)
if (($Action -eq 'Resume') -ne [bool]$ThreadId) { throw 'Resume requires one explicit thread ID' }
if($Action -eq 'Develop' -and (!$Objective -or !$Next -or $Objective -match '[\x00-\x1f]' -or $Next -match '[\x00-\x1f]')){throw 'Develop requires a bounded objective and next step'}
# Usage and resume actions send no model prompt.
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'ReflexCore-DevUsage.ps1')
$usageConsent=if($env:LOCALAPPDATA){Join-Path $env:LOCALAPPDATA 'ReflexCore\codex-usage.v1'}
$epoch=Get-UsageEpoch
$empty=[ordered]@{v=1;source='managed_app_server';state='unavailable';windows=@();forecast=$null}
if($Action -eq 'Usage' -and !$epoch){
    $empty.state='disabled'
    $empty|ConvertTo-Json -Compress
    return
}
$root=Split-Path $PSScriptRoot -Parent
Push-Location $root
try { $private=& git rev-parse --absolute-git-dir 2>$null } finally { Pop-Location }
$usagePath=if($private -and (Test-Path -LiteralPath $private -PathType Container)){Join-Path $private 'reflex-managed-usage-v1.json'}
if($Action -eq 'Cached'){
    Read-UsageCache|ConvertTo-Json -Depth 4 -Compress
    return
}
$command = Get-Command codex.exe -ErrorAction SilentlyContinue
if (!$command) {
    '{"v":1,"source":"managed_app_server","state":"unavailable","windows":[],"forecast":null}'
    return
}
$cli = $command.Source
$start = New-Object Diagnostics.ProcessStartInfo
$start.FileName = $cli
$start.WorkingDirectory = $root
$start.Arguments = 'app-server --listen stdio://'
$start.UseShellExecute = $false
$start.CreateNoWindow = $true
$start.RedirectStandardInput = $true
$start.RedirectStandardOutput = $true
$start.RedirectStandardError = $true
$child = New-Object Diagnostics.Process
$child.StartInfo = $start
$clock = [Diagnostics.Stopwatch]::StartNew()
. (Join-Path $PSScriptRoot 'ReflexCore-ManagedEvents.ps1')
$turnState=New-ReflexManagedTurn $null $null
# Only typed summaries survive an early event; never retain raw event bodies.
# Receive's existing 128-line budget bounds this temporary map and its kind lists.
$early=[Collections.Generic.Dictionary[string,object]]::new([StringComparer]::Ordinal)
$turnPath=if($private){Join-Path $private 'reflex-managed-turn-v1.json'}
function Clear-Usage {
    $turnState.total_tokens=$null
    $turnState.Remove('tokens_last')
    $turnState.Remove('tokens_total')
}
function Save-ManagedTurn {
    if(!$turnPath){return}
    $proof=$null
    if($null -ne $turnState.total_tokens){
        if($epoch){$proof=Open-UsageConsent $epoch}
        if(!$proof){Clear-Usage}
    }
    $tmp=$turnPath+'.'+[guid]::NewGuid().ToString('N')
    try {
        [IO.File]::WriteAllText($tmp,($turnState | ConvertTo-Json -Compress))
        if([IO.File]::Exists($turnPath)){[IO.File]::Replace($tmp,$turnPath,($turnPath+'.previous'))}
        else{[IO.File]::Move($tmp,$turnPath)}
    } finally {
        if($proof){$proof.file.Dispose()}
        if([IO.File]::Exists($tmp)){[IO.File]::Delete($tmp)}
    }
}
$notifications = New-Object 'System.Collections.Generic.List[object]'
function Observe($message,[bool]$AwaitingTurn=$false) {
    $measure=$message.method -ceq 'thread/tokenUsage/updated'
    if($measure -and (!$epoch -or (Get-UsageEpoch) -cne $epoch)){return}
    if($AwaitingTurn){
        $id=Get-ReflexManagedEventTurn $message $turnState.thread
        if($id){
            $candidate=$null
            if(!$early.TryGetValue($id,[ref]$candidate)){
                $candidate=@{state=(New-ReflexManagedTurn $turnState.thread $id);kinds=[Collections.Generic.List[string]]::new()}
            }
            if(Update-ReflexManagedTurn $candidate.state $message -RecordUsage:$measure){
                $candidate.kinds.Add($message.method)
                $early[$id]=$candidate
            }
        }
    }
    elseif($turnState.thread -and (Update-ReflexManagedTurn $turnState $message -RecordUsage:$measure)){
        $notifications.Add([ordered]@{kind=$message.method})
        Save-ManagedTurn
    }
    switch ($message.method) {
        'thread/started' {
            $id=$message.params.thread.id
            if($id -cmatch '^[a-zA-Z0-9-]{1,64}$') {
                $notifications.Add([ordered]@{kind='thread_started';thread=$id})
            }
        }
    }
}
function Receive([int]$id,[switch]$Optional) {
    $deadline=if($Optional -and $Action -ne 'Usage'){$clock.ElapsedMilliseconds+1600}
        elseif($Action -in 'QualifyTurn','Develop'){30000}else{12000}
    for ($i=0; $i -lt 128; $i++) {
        $line = $child.StandardOutput.ReadLineAsync()
        do {
            if(($Optional -or $Action -eq 'Usage') -and (Get-UsageEpoch) -cne $epoch){throw 'Disabled'}
            $remaining=[int]($deadline-$clock.ElapsedMilliseconds)
            if($remaining -le 0){throw 'Unavailable'}
            $wait=if($Optional -or $Action -eq 'Usage'){[Math]::Min(100,$remaining)}else{$remaining}
        } until($line.Wait($wait))
        if(!$line.Result -or $line.Result.Length -gt 65536){throw 'Unavailable'}
        $message=$line.Result|ConvertFrom-Json
        if($message.method -and !$Optional){Observe $message ($id -eq 5)}
        if($id -eq -1 -and $message.method -ceq "turn/completed" -and $message.params.threadId -ceq $turnState.thread -and $message.params.turn.id -ceq $turnState.turn){return}
        if ($message.id -eq $id) {
            if ($message.error -or !$message.result) { throw 'Unsupported' }
            return $message.result
        }
    }
    throw 'Unavailable'
}
$started=$false
$slot=$null
try {
    if($Action -eq 'Usage'){
        $slot=Request-UsageSlot $epoch
        if(!$slot){$empty.state='busy_or_disabled';$empty|ConvertTo-Json -Compress;return}
        if((Get-UsageEpoch) -cne $epoch){$empty.state='disabled';$empty|ConvertTo-Json -Compress;return}
    }
    $started = $child.Start()
    $child.BeginErrorReadLine()
    $child.StandardInput.WriteLine('{"id":1,"method":"initialize","params":{"clientInfo":{"name":"reflexcore","version":"0.3"}}}')
    $null = Receive 1
    $child.StandardInput.WriteLine('{"method":"initialized"}')
    $thread=$null
    if($Action -in 'Qualify','QualifyTurn','Develop'){
        $request=@{id=3;method='thread/start';params=@{ephemeral=($Action -ne 'Develop');cwd=$root}}
        $child.StandardInput.WriteLine(($request|ConvertTo-Json -Depth 4 -Compress))
        $thread=(Receive 3).thread.id
        # A following response drains messages sent immediately after thread creation.
        $child.StandardInput.WriteLine('{"id":4,"method":"thread/read","params":{"threadId":"'+$thread+'","includeTurns":false}}')
        if((Receive 4).thread.id -cne $thread){throw 'Thread identity mismatch'}
    }
    if ($Action -eq 'Resume') {
        $child.StandardInput.WriteLine('{"id":3,"method":"thread/read","params":{"threadId":"'+$ThreadId+'","includeTurns":false}}')
        $candidate=(Receive 3).thread
        $root=(Resolve-Path (Split-Path $PSScriptRoot -Parent)).Path
        if ($candidate.id -cne $ThreadId -or [IO.Path]::GetFullPath($candidate.cwd) -ne $root) { throw 'Thread outside the worktree' }
        $child.StandardInput.WriteLine('{"id":4,"method":"thread/resume","params":{"threadId":"'+$ThreadId+'","excludeTurns":true}}')
        if ((Receive 4).thread.id -cne $ThreadId) { throw 'Resume identity mismatch' }
        $thread=$ThreadId
    }
    if($Action -in 'QualifyTurn','Develop'){
        if($thread -cnotmatch '^[a-zA-Z0-9-]{1,64}$'){throw 'Invalid managed thread'}
        $turnState.thread=$thread
        $prompt='Reply with OK only. Do not use tools.'
        if($Action -eq 'Develop'){
            if(!$private){throw 'Managed development requires a worktree'}
            $store=Join-Path $private 'reflex-managed-turns'
            [void][IO.Directory]::CreateDirectory($store)
            $turnPath=Join-Path $store ((Get-ReflexManagedKey $thread)+'.json')
            & (Join-Path $PSScriptRoot 'Invoke-DevObserver.ps1') -ObserverArgs @('declare',$thread,'bridge',$Objective,$Next)|Out-Null
            $prompt=$Objective
        }
        Save-ManagedTurn
        $request=@{id=5;method='turn/start';params=@{threadId=$thread;approvalPolicy='never';sandboxPolicy=@{type='readOnly'};input=@(@{type='text';text=$prompt})}}
        $child.StandardInput.WriteLine(($request|ConvertTo-Json -Depth 6 -Compress))
        $issued=Receive 5
        if($issued.turn.id -isnot [string] -or $issued.turn.id -cnotmatch '\A[a-zA-Z0-9-]{1,64}\z'){throw 'Invalid managed turn'}
        $turnState.turn=$issued.turn.id
        # The response, not the first notification, establishes which turn belongs to this request.
        $owned=$null
        if($early.TryGetValue($turnState.turn,[ref]$owned)){
            $turnState=$owned.state
            foreach($kind in $owned.kinds){$notifications.Add([ordered]@{kind=$kind})}
        }
        $early.Clear()
        Save-ManagedTurn
        if($turnState.state -notin 'completed','interrupted','failed'){Receive -1}
    }
    # No account read on the path to a thread, resume or terminal receipt.
    # An explicit refresh or a bounded post-turn sample has its own outcome.
    $record=$empty
    if($Action -eq 'Usage'){
        $usage=Read-UsageSample 'explicit' 2
        if($usage){$record=$usage}
    }else{
        $record.state='not_requested'
        if($Action -in 'QualifyTurn','Develop' -and $epoch -and
           $turnState.state -in 'completed','failed','interrupted'){
            $slot=Request-UsageSlot $epoch
            if($slot){
                $record.state='unavailable'
                try {
                    $usage=Read-UsageSample 'after_turn' 6
                    if($usage){$record=$usage}
                } catch { }
            }
        }
        if($Action -in 'Qualify','QualifyTurn','Develop'){
            $record.thread_notification=@($notifications|Where-Object {$_.kind -eq 'thread_started' -and $_.thread -ceq $thread}).Count -gt 0
            $record.observed_notifications=@($notifications|ForEach-Object {$_.kind}|Select-Object -Unique)
        }
        if($Action -in 'QualifyTurn','Develop'){
            if(!$epoch -or (Get-UsageEpoch) -cne $epoch){Clear-Usage}
            $record.managed_turn=$turnState
        }
        if($Action -eq 'Resume'){$record.thread_resumed=$true}
    }
    $record | ConvertTo-Json -Depth 4 -Compress
} catch {
    if($Action -in 'QualifyTurn','Develop'){
        if(!$epoch -or (Get-UsageEpoch) -cne $epoch){Clear-Usage}
        [ordered]@{v=1;state='unavailable';managed_turn=$turnState;observed_notifications=@($notifications | ForEach-Object {$_.kind} | Select-Object -Unique)}|ConvertTo-Json -Depth 4 -Compress
    }else{
        '{"v":1,"source":"managed_app_server","state":"unavailable","windows":[],"forecast":null}'
    }
} finally {
    if($slot){$slot.ReleaseMutex();$slot.Dispose()}
    if ($started) {
        try {$child.StandardInput.Close()} catch {}
        if (!$child.WaitForExit(1000)) { $child.Kill(); $child.WaitForExit() }
    }
    $child.Dispose()
}
