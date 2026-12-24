#Requires -Version 5.1
param([string]$Observer=(Join-Path $PSScriptRoot '../target/release/reflex-observer.exe'))
$ErrorActionPreference='Stop'
$root=Split-Path $PSScriptRoot -Parent
$base=Join-Path ([IO.Path]::GetTempPath()) ('reflex-usage-'+[guid]::NewGuid().ToString('N'))
$profile=Join-Path $base 'profile'
$bin=Join-Path $base 'bin'
$a=Join-Path $base 'alpha'
$b=Join-Path $base 'beta'
$oldPath=$env:PATH
$oldLocal=$env:LOCALAPPDATA
$child=$null
$git=(Get-Command git.exe -CommandType Application | Select-Object -First 1).Source
$windows=Join-Path $env:SystemRoot 'System32\WindowsPowerShell\v1.0\powershell.exe'
$tokenPath=Join-Path $profile 'ReflexCore/codex-usage.v1'
$runner=Join-Path $a 'tools/Read-DevUsage.ps1'
$peer=Join-Path $b 'tools/Read-DevUsage.ps1'
$cache=Join-Path $a '.git/reflex-managed-usage-v1.json'
function Require([bool]$ok,[string]$reason){if(!$ok){throw $reason}}
function Count-Wire($folder,$method){
    $path=Join-Path $folder 'events.txt'
    if(![IO.File]::Exists($path)){return 0}
    @([IO.File]::ReadAllLines($path)|Where-Object {$_ -ceq $method}).Count
}
function Run-Offline($script,$mode,$action) {
    $dir=Split-Path (Split-Path $script -Parent) -Parent
    [IO.File]::WriteAllText((Join-Path $dir 'offline.fixture'),$mode)
    $arguments=@{Action=$action}
    if($action -eq 'Resume'){$arguments.ThreadId='fixture-9'}
    if($action -eq 'Develop'){$arguments.Objective='Synthetic test';$arguments.Next='Review test result'}
    & $script @arguments|ConvertFrom-Json
}
function Read-OfflineMcp {
    $messages=@(
        '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}'
        '{"jsonrpc":"2.0","method":"notifications/initialized"}'
        '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"get_usage_status","arguments":{}}}'
        '{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"get_usage_status","arguments":{"refresh":"yes"}}}'
    )
    $reply=@($messages | & $windows -NoProfile -File (Join-Path $a 'tools/ReflexCore-Mcp.ps1') -DeveloperTools)
    Require ($LASTEXITCODE -eq 0 -and $reply.Count -eq 3) 'Offline MCP exchange did not complete'
    foreach($index in 1,2){
        $packet=($reply[$index]|ConvertFrom-Json).result
        Require (!$packet.isError -and $null -ne $packet.structuredContent.packet) 'Offline MCP usage read failed'
        $packet.structuredContent.packet
    }
}
function Check-OfflineInput([string]$program){
    # Exercise the first line from a UTF-8 parent even on an OEM console.
    $p=[Diagnostics.Process]::new()
    $p.StartInfo.FileName=$program
    $p.StartInfo.WorkingDirectory=$bin
    $p.StartInfo.CreateNoWindow=$true
    $p.StartInfo.UseShellExecute=$false
    $p.StartInfo.RedirectStandardInput=$true
    $p.StartInfo.RedirectStandardOutput=$true
    $p.StartInfo.RedirectStandardError=$true
    [IO.File]::WriteAllText((Join-Path $bin 'offline.fixture'),'wire')
    $started=$false
    try {
        $started=$p.Start()
        if(!$started){throw 'Could not start the wire fixture'}
        $p.BeginErrorReadLine()
        $line='{"method":"initialize","id":9}'+[Environment]::NewLine
        $bytes=[Text.Encoding]::UTF8.GetBytes($line)
        $stream=$p.StandardInput.BaseStream
        if(!$p.StandardInput.Encoding.GetPreamble().Length){
            $prefix=[Text.Encoding]::UTF8.GetPreamble()
            $stream.Write($prefix,0,$prefix.Length)
        }
        $stream.Write($bytes,0,$bytes.Length)
        $p.StandardInput.Close()
        Require ($p.WaitForExit(6000) -and $p.ExitCode -eq 0) 'UTF-8 wire initialization failed'
        $ack=$p.StandardOutput.ReadToEnd()|ConvertFrom-Json
        Require ($ack.id -eq 9 -and $ack.result.ready) 'No wire acknowledgement'
    } finally {
        if($started -and !$p.HasExited){$p.Kill();$p.WaitForExit()}
        $p.Dispose()
    }
}
function Set-Tracking([bool]$value){
    [ReflexCore.Studio.UsageFixture]::Set($profile,$value)
    Require ([ReflexCore.Studio.UsageFixture]::Enabled($profile) -eq $value) 'Preference readback failed'
}
try {
    foreach($d in $bin,$profile,$a,$b){[void][IO.Directory]::CreateDirectory($d)}
    $mock=Join-Path $bin 'codex.exe'
    Add-Type -Path (Join-Path $PSScriptRoot 'ManagedUsageFixture.cs') -OutputAssembly $mock -OutputType ConsoleApplication -ReferencedAssemblies 'System.Web.Extensions.dll'
    $source=[IO.File]::ReadAllText((Join-Path $root 'ui/CodexUsagePreference.cs'))
    Add-Type -TypeDefinition ($source+@'
namespace ReflexCore.Studio {
    public static class UsageFixture {
        public static void Set(string path, bool enabled) { CodexUsagePreference.Set(path, enabled); }
        public static bool Enabled(string path) { return CodexUsagePreference.Enabled(path); }
    }
}
'@)
    $env:LOCALAPPDATA=$profile
    $env:PATH=$bin+';'+(Split-Path $git -Parent)+';'+(Join-Path $env:SystemRoot 'System32')
    Require ((Get-Command codex.exe).Source -ceq $mock) 'The offline fixture is unavailable'
    Check-OfflineInput $mock
    $hash=(Get-FileHash -LiteralPath $Observer).Hash
    foreach($dir in $a,$b){
        & $git -C $dir init -q -b fixture
        if($LASTEXITCODE){throw 'Fixture Git init failed'}
        [IO.File]::WriteAllText((Join-Path $dir 'AGENTS.md'),'Offline fixture')
        & $git -C $dir add AGENTS.md
        if($LASTEXITCODE){throw 'Fixture staging failed'}
        & $git -C $dir -c user.name=Fixture -c user.email=fixture@example.invalid commit -qm 'Offline fixture'
        if($LASTEXITCODE){throw 'Fixture commit failed'}
        $private=[IO.Directory]::CreateDirectory((Join-Path $dir '.git/reflex-observer')).FullName
        [IO.File]::WriteAllText((Join-Path $private 'active-v2'),$hash)
        Copy-Item -LiteralPath $Observer -Destination (Join-Path $private "$hash.exe")
        $scripts=[IO.Directory]::CreateDirectory((Join-Path $dir 'tools')).FullName
        foreach($file in 'Read-DevUsage.ps1','ReflexCore-DevUsage.ps1','ReflexCore-ManagedEvents.ps1','Invoke-DevObserver.ps1'){
            Copy-Item -LiteralPath (Join-Path $root "tools/$file") -Destination $scripts
        }
    }
    foreach($part in 'ReflexCore-Mcp.ps1','ReflexCore-DevGuard.ps1','ReflexCore-DevCi.ps1','ReflexCore-Mcp.cs','ReflexCore-Queue.cs','ReflexCore-McpLab.cs','ReflexCore-OracleObservationProtocol.cs'){
        Copy-Item -LiteralPath (Join-Path $root "tools/$part") -Destination (Join-Path $a 'tools')
    }
    $settings=[IO.Directory]::CreateDirectory((Join-Path $a 'data/settings')).FullName
    [IO.File]::WriteAllText((Join-Path $settings 'mcp.enabled'),'')
    $usage='account/rateLimits/read'
    Require ((Run-Offline $runner 'error' 'Usage').state -ceq 'disabled') 'Missing preference enabled usage'
    [void][IO.Directory]::CreateDirectory((Split-Path $tokenPath -Parent))
    [IO.File]::WriteAllText($tokenPath,'not a valid epoch')
    Require ((Run-Offline $runner 'error' 'Usage').state -ceq 'disabled') 'Malformed preference enabled usage'
    Require ((Count-Wire $a 'start') -eq 0) 'Disabled usage started a process'
    $untracked=Run-Offline $runner 'error' 'Develop'
    if($untracked.managed_turn.state -cne 'completed'){
        $counts=foreach($step in 'start','initialize','thread/start','thread/read','turn/start'){
            "$step=$(Count-Wire $a $step)"
        }
        $declared=Test-Path -LiteralPath (Join-Path $a '.git/reflex-dev-context-v1.sqlite')
        throw "Unmetered turn incomplete. $($counts -join ', ') observer=$declared"
    }
    Require ($null -eq $untracked.managed_turn.total_tokens) 'Disabled tracking recorded tokens'
    Require ((Run-Offline $runner 'error' 'Resume').thread_resumed) 'Resume depended on account access'
    Require ((Count-Wire $a $usage) -eq 0 -and !(Test-Path $cache)) 'Disabled tracking persisted or requested an allowance'

    Set-Tracking $true
    $start=[DateTimeOffset]::UtcNow
    [IO.File]::WriteAllText((Join-Path $a 'offline.fixture'),'ok')
    $pair=@(Read-OfflineMcp)
    Require ($pair[0].state -ceq 'unavailable') 'MCP cached read started an implicit measurement'
    $prior=$pair[1]
    Require ($prior.saved -and $prior.sample -ceq 'explicit' -and $prior.windows.Count -eq 1 -and $prior.windows[0].remaining_percent -eq 70) 'Explicit sample was not measured'
    $priorTime=[DateTimeOffset]::Parse($prior.observed_utc)
    Require ($priorTime -ge $start -and $priorTime -le [DateTimeOffset]::UtcNow) 'Sample time is outside the actual read window'
    $observed=Run-Offline $runner 'ok' 'Develop'
    Require ($observed.managed_turn.state -ceq 'completed' -and $observed.managed_turn.total_tokens -eq 17 -and $observed.sample -ceq 'after_turn' -and
             [DateTimeOffset]::Parse($observed.observed_utc) -gt $priorTime -and (Count-Wire $a $usage) -eq 2) 'Missing post-turn measurement without notification'
    $latest=[IO.File]::ReadAllText($cache)
    Require ($latest -notmatch 'omit|managed_turn|tokens|Synthetic|fixture-9') 'Cache contains unrelated data'
    $failed=Run-Offline $runner 'error' 'Develop'
    Require ($failed.state -ceq 'unavailable' -and $failed.managed_turn.state -ceq 'completed' -and
             [IO.File]::ReadAllText($cache) -ceq $latest -and (Count-Wire $a $usage) -eq 3) 'Failed measurement changed the receipt or relabelled history'
    $receipt=Get-ChildItem (Join-Path $a '.git/reflex-managed-turns') -Filter '*.json'
    Require (@($receipt).Count -eq 1 -and ([IO.File]::ReadAllText($receipt.FullName)|ConvertFrom-Json).state -ceq 'completed') 'Essential receipt was not saved'
    Set-Tracking $false
    $cached=Run-Offline $runner 'error' 'Cached'
    Require ($cached.state -ceq 'recent_snapshot' -and $cached.observed_utc -ceq $observed.observed_utc) 'Cached read lost its actual observation time'
    $readback=@(Read-OfflineMcp)
    Require ($readback[0].state -ceq 'recent_snapshot' -and $readback[0].observed_utc -ceq $observed.observed_utc -and
             $readback[1].state -ceq 'disabled') 'MCP lost cached history or ignored default-off usage'
    $stamp=(Get-Content $cache -Raw|ConvertFrom-Json)
    $stamp.PSObject.Properties.Remove('sample')
    [IO.File]::WriteAllText($cache,($stamp|ConvertTo-Json -Depth 4 -Compress))
    Require ((Run-Offline $runner 'error' 'Cached').state -ceq 'historical_timestamp_unverified') 'Unverified legacy time became fresh'
    [IO.File]::WriteAllText($cache,$latest)
    Set-Tracking $true
    $oldEpoch=[IO.File]::ReadAllText($tokenPath)
    [IO.File]::WriteAllText((Join-Path $a 'offline.fixture'),'delay')
    $start=[Diagnostics.ProcessStartInfo]::new()
    $start.FileName=$windows
    $start.Arguments='-NoProfile -File "'+$runner+'" -Action Usage'
    $start.CreateNoWindow=$true
    $start.UseShellExecute=$false
    $start.RedirectStandardOutput=$true
    $child=[Diagnostics.Process]::Start($start)
    $watch=[Diagnostics.Stopwatch]::StartNew()
    while(!(Test-Path (Join-Path $a 'awaiting'))){
        if($watch.ElapsedMilliseconds -gt 12000 -or $child.HasExited){throw 'No request observed'}
        Start-Sleep -Milliseconds 25
    }
    Require ((Run-Offline $peer 'ok' 'Usage').state -ceq 'busy_or_disabled' -and (Count-Wire $b 'start') -eq 0) 'Concurrent collector started'
    Set-Tracking $false
    Set-Tracking $true
    Require ([IO.File]::ReadAllText($tokenPath) -cne $oldEpoch) 'Enabling reused a revoked epoch'
    [IO.File]::WriteAllText((Join-Path $a 'release'),'go')
    Require ($child.WaitForExit(6000) -and $child.ExitCode -eq 0) 'Optional collector did not retire'
    $late=$child.StandardOutput.ReadToEnd()|ConvertFrom-Json
    Require (!$late.observed_utc -and !$late.windows.Count -and [IO.File]::ReadAllText($cache) -ceq $latest) 'Revoked sample reached the cache'
    Set-Tracking $false
    Require ((Count-Wire $a 'start') -eq 6 -and (Count-Wire $a $usage) -eq 4) 'Unexpected process or measurement count'
    Set-Tracking $true
    $scoped=Run-Offline $runner 'slots' 'Usage'
    Set-Tracking $false
    $reopened=Run-Offline $runner 'slots' 'Cached'
    Require ($scoped.saved -and $reopened.state -ceq 'recent_snapshot' -and $scoped.observed_utc -ceq $reopened.observed_utc) 'Reopening changed the sample time'
    foreach($snapshot in @($scoped,$reopened)){
        Require ($snapshot.windows.Count -eq 3) 'Lost a valid window or accepted invalid usage'
        foreach($expected in 'pair/primary','pair/secondary','solo/secondary'){
            $matchesSlot=@($snapshot.windows|Where-Object {($_.limit+'/'+$_.slot) -ceq $expected})
            Require ($matchesSlot.Count -eq 1) 'Lost bucket/slot identity'
        }
    }
    $oldShape=Get-Content $cache -Raw|ConvertFrom-Json
    $oldShape.windows[0].PSObject.Properties.Remove('slot')
    $oldShape.windows[1].slot='unrecognized'
    [IO.File]::WriteAllText($cache,($oldShape|ConvertTo-Json -Depth 4 -Compress))
    $legacy=Run-Offline $runner 'slots' 'Cached'
    Require ($legacy.windows.Count -eq 3 -and $null -eq $legacy.windows[0].slot -and $null -eq $legacy.windows[1].slot -and
             $legacy.observed_utc -ceq $scoped.observed_utc) 'A legacy or invalid slot was guessed, or the timestamp changed'
    Require ((Count-Wire $a $usage) -eq 5) 'Reading window slots made an extra request'
    'PASS: offline CLI and MCP usage gate, two roots, zero implicit account reads, exact timestamps, late sample refusal and independent terminal receipts.'
} finally {
    $env:PATH=$oldPath
    $env:LOCALAPPDATA=$oldLocal
    if($child){
        if(!$child.HasExited){$child.WaitForExit(15000)|Out-Null}
        $child.Dispose()
    }
    if(Test-Path -LiteralPath $base){
        $owned=(Resolve-Path -LiteralPath $base).ProviderPath
        if($owned -ne $base -or [IO.Path]::GetDirectoryName($owned) -ne [IO.Path]::GetTempPath().TrimEnd('\') -or
           [IO.Path]::GetFileName($owned) -cnotmatch '^reflex-usage-[0-9a-f]{32}$'){throw 'Unexpected usage fixture'}
        Remove-Item -LiteralPath $owned -Recurse -Force
    }
}
