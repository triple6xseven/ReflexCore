#requires -Version 5.1
# Only filesystem observations are real. No client, server or window is started.
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot '../tools/ReflexCore-CS16LobbyService.ps1')
$session=[guid]::NewGuid().ToString('N')
$script:lobbyAddonRoot=Join-Path ([IO.Path]::GetTempPath()) "ReflexSpectator-$session"
$client=[pscustomobject]@{Id=421;Path='fixture/hl.exe';MainWindowHandle=51;StartTime=[DateTime]::UtcNow.AddSeconds(-2);CloseCalls=0}
$client|Add-Member ScriptMethod Dispose {}
$client|Add-Member ScriptMethod CloseMainWindow {$this.CloseCalls++;return $true}
function Get-Process([int]$Id){if($Id -eq $script:client.Id){$script:client}}
function Get-NetUDPEndpoint([int]$LocalPort){if($LocalPort -eq 27166){foreach($owner in $script:owners){[pscustomobject]@{OwningProcess=$owner}}}}
function Get-LobbyModulePaths {'SbieDll.dll'}
$script:owners=@($client.Id)
$live=Join-Path $lobbyAddonRoot 'client-27166.live'
$status=Join-Path $lobbyAddonRoot 'status.txt'
$ticket=Join-Path $lobbyAddonRoot 'ticket.txt'
$launch=@{image=$client.Path;port=27166;ticket=$ticket;started=$client.StartTime.AddSeconds(-1)}
$script:devSpectator=$launch
$script:devPrimary=$null
$lines=@('schema=reflexcore.cs16.actor.v1',"actor_session=$session",'learning_memory_rejected=0','teammate_userid=18','dev_spectator_port=27166')
[void][IO.Directory]::CreateDirectory($lobbyAddonRoot)
try{
    [IO.File]::WriteAllLines($status,$lines)
    $actor=Read-InlineActor $lobbyAddonRoot $session
    if(!$actor){throw 'Missing actor fixture.'}
    [IO.File]::WriteAllText($live,'local-client')
    [void](Request-InlineDevClose $session)
    if($client.CloseCalls -or $launch.pid){throw 'Stop claimed an unseen process.'}
    $script:devSpectator=$launch
    [IO.File]::Delete($live)
    [void][IO.Directory]::CreateDirectory($live)
    try{
        if((Read-InlineDevState $actor $session).pid -or $launch.pid){throw 'A directory is not a heartbeat.'}
    }finally{[IO.Directory]::Delete($live)}
    [IO.File]::WriteAllText($live,'other-client')
    if((Read-InlineDevState $actor $session).pid -or $launch.pid){throw 'Wrong heartbeat content accepted.'}
    [IO.File]::WriteAllText($live,'local-client')
    foreach($age in -20,20){
        [IO.File]::SetLastWriteTimeUtc($live,[DateTime]::UtcNow.AddSeconds($age))
        if((Read-InlineDevState $actor $session).pid -or $launch.pid){throw 'Stale or future heartbeat accepted.'}
    }
    [IO.File]::SetLastWriteTimeUtc($live,[DateTime]::UtcNow)
    $camera=Read-InlineDevState $actor $session
    if($camera.pid -ne $client.Id -or $camera.created -ne $client.StartTime.ToFileTimeUtc()){throw 'Verified spectator was lost.'}
    foreach($fault in 'ambiguous','reused','foreign','missing','different-port','none'){
        $script:devSpectator=$launch
        $script:owners=if($fault -eq 'ambiguous'){@(421,422)}else{@(421)}
        $client.StartTime=[DateTime]::FromFileTimeUtc($launch.created).AddSeconds([int]($fault -eq 'reused'))
        [IO.File]::WriteAllText($live,'local-client')
        if($fault -eq 'missing'){[IO.File]::Delete($live)}
        [IO.File]::WriteAllLines($status,$lines)
        if($fault -eq 'different-port'){[IO.File]::WriteAllLines($status,($lines -replace '27166','27167'))}
        $scope=if($fault -eq 'foreign'){[guid]::NewGuid().ToString('N')}else{$session}
        [void](Request-InlineDevClose $scope)
        if($client.CloseCalls -ne [int]($fault -eq 'none')){throw "Wrong close decision for $fault."}
    }
    'PASS: spectator preview and Stop require the same live client, socket and actor session.'
}finally{
    foreach($path in $status,$ticket,$live){[IO.File]::Delete($path)}
    [IO.Directory]::Delete($lobbyAddonRoot)
}
