#requires -Version 5.1
$ErrorActionPreference='Stop'
$root=Split-Path $PSScriptRoot -Parent
$temp=[IO.Path]::GetFullPath([IO.Path]::GetTempPath()).TrimEnd('\')
$token=[guid]::NewGuid().ToString('N')
$fixture=Join-Path $temp ('ReflexCoreLobbyService-'+$token)
[void][IO.Directory]::CreateDirectory($fixture)
# The service opens this file before starting the owned child.
$settings=Join-Path $fixture 'data/settings'
[void][IO.Directory]::CreateDirectory($settings)
[IO.File]::WriteAllText((Join-Path $settings 'cs16-practice.json'),'{}')
$engine=Join-Path $fixture 'InlineLobbyService.ps1'
$source=[IO.File]::ReadAllText((Join-Path $root 'tools/ReflexCore-CS16LobbyService.ps1'))
$original='Local\ReflexCoreTeamPlay'
if(!$source.Contains($original)){throw 'Inline lobby mutex no longer found.'}
[IO.File]::WriteAllText($engine,$source.Replace($original,('Local\ReflexCoreLobbyFixture-'+$token)))
$helper=Join-Path $fixture 'Fixture.ps1'
[IO.File]::WriteAllText($helper,@'
param([string]$Base,[string]$ServiceRoot,[int]$OwnerProcessId,[long]$OwnerCreationFileTime)
$ErrorActionPreference='Stop'
$private=$Base
$root=$Base
$port=27164
. (Join-Path $Base 'InlineLobbyService.ps1')
function Start-Lobby {
    $script:lobbyAddonRoot=Join-Path $Base 'addons'
    [void][IO.Directory]::CreateDirectory($lobbyAddonRoot)
    [IO.File]::WriteAllLines((Join-Path $lobbyAddonRoot 'status.txt'),@(
        'schema=reflexcore.cs16.actor.v1','team=ct','goal=regroup','round=2','life=1'))
    $mock=Start-Process -FilePath (Join-Path $PSHOME 'powershell.exe') -ArgumentList @(
        '-NoProfile','-NonInteractive','-Command','Start-Sleep -Seconds 30') -WindowStyle Hidden -PassThru
    $script:lobbyWitness=@{server_pid=$mock.Id;server_created=$mock.StartTime.ToUniversalTime().ToFileTimeUtc()}
    [IO.File]::WriteAllText((Join-Path $Base 'owned.pid'),"$($mock.Id) $($lobbyWitness.server_created)")
    return $mock
}
function Open-LobbyClient { [IO.File]::WriteAllText((Join-Path $Base 'join.observed'),'join') }
Invoke-InlineLobby
'@)
$workers=@()
$sessions=@()
$owner=[Diagnostics.Process]::GetCurrentProcess()
function New-Session([switch]$AlreadyCancelled){
    $session=Join-Path $fixture ('runtime/cs16-lobby/'+[guid]::NewGuid().ToString('N'))
    [void][IO.Directory]::CreateDirectory($session)
    if($AlreadyCancelled){[IO.File]::WriteAllText((Join-Path $session 'stop.signal'),'stop')}
    $cmd='-NoProfile -NonInteractive -ExecutionPolicy Bypass -File "'+$helper+'" -Base "'+$fixture+
        '" -ServiceRoot "'+$session+'" -OwnerProcessId '+$owner.Id+
        ' -OwnerCreationFileTime '+$owner.StartTime.ToUniversalTime().ToFileTimeUtc()
    $proc=Start-Process -FilePath (Join-Path $PSHOME 'powershell.exe') -ArgumentList $cmd -WindowStyle Hidden -PassThru
    $script:workers+=@($proc)
    $script:sessions+=@($session)
    return $session
}
function Wait-Result([scriptblock]$Condition,[string]$Reason){
    $clock=[Diagnostics.Stopwatch]::StartNew()
    do{
        if(& $Condition){return}
        Start-Sleep -Milliseconds 50
    }while($clock.Elapsed.TotalSeconds -lt 8)
    throw $Reason
}
function Read-State([string]$Session){
    try{[IO.File]::ReadAllText((Join-Path $Session 'status.json')) | ConvertFrom-Json}
    catch{return $null}
}
try{
    $cancelled=New-Session -AlreadyCancelled
    Wait-Result {(Read-State $cancelled).state -eq 'stopped'} 'Pre-start cancellation did not yield stopped.'
    if(Test-Path (Join-Path $fixture 'owned.pid')){throw 'Pre-start cancellation created an owned child.'}

    $live=New-Session
    Wait-Result { (Read-State $live).state -eq 'running' -and (Read-State $live).actor.goal -eq 'regroup' } 'The owned process and actor status were not published.'
    $liveProcess=[Diagnostics.Process]::GetProcessById((Read-State $live).server.server_pid)
    $other=New-Session
    Wait-Result {(Read-State $other).state -eq 'failed'} 'A competing service was not refused.'
    if($liveProcess.HasExited){throw 'Competing service stopped the existing server.'}

    [IO.File]::WriteAllText((Join-Path $live 'goal.request'),'follow')
    [IO.File]::WriteAllText((Join-Path $live 'aim.request'),'precision')
    [IO.File]::WriteAllText((Join-Path $live 'join.request'),'join')
    $order=Join-Path $fixture 'addons/order.txt'
    Wait-Result { [IO.File]::Exists($order) } 'No teammate order reached the owned server.'
    $first=[IO.File]::ReadAllText($order).Trim()
    [IO.File]::Delete($order)
    Wait-Result { [IO.File]::Exists($order) } 'The second request overwrote the first.'
    $second=[IO.File]::ReadAllText($order).Trim()
    if($first -eq $second -or @($first,$second) -notcontains 'follow' -or
       @($first,$second) -notcontains 'precision'){throw 'Unexpected request enum or missing command.'}
    Wait-Result { Test-Path -LiteralPath (Join-Path $fixture 'join.observed') } 'Join was not passed to the owned service.'

    $bridge=Join-Path $fixture 'data/bridge'
    [void][IO.Directory]::CreateDirectory($bridge)
    [IO.File]::WriteAllText((Join-Path $bridge 'global-stop.signal'),'stop')
    Wait-Result { (Read-State $live).state -eq 'stopped' } 'The service did not acknowledge global stop.'
    if(!$liveProcess.HasExited){throw 'The owned child remained alive after terminal stop.'}
    $liveProcess.Dispose()
    'PASS: inline lobby ownership, pre-start cancellation, distinct pending orders, actor status and global stop.'
}finally{
    try{
        foreach($session in $sessions){[IO.File]::WriteAllText((Join-Path $session 'stop.signal'),'stop')}
        foreach($worker in $workers){
            try{if(!$worker.WaitForExit(3500)){$worker.Kill();$worker.WaitForExit()}}
            finally{$worker.Dispose()}
        }
        $stamp=Join-Path $fixture 'owned.pid'
        if([IO.File]::Exists($stamp)){
            $identity=[IO.File]::ReadAllText($stamp).Split()
            try{
                $child=[Diagnostics.Process]::GetProcessById([int]$identity[0])
                try{
                    if(!$child.HasExited -and $child.StartTime.ToUniversalTime().ToFileTimeUtc() -eq [long]$identity[1]){
                        $child.Kill();$child.WaitForExit()
                    }
                }finally{$child.Dispose()}
            }catch [ArgumentException]{}
        }
    }finally{
        $resolved=(Resolve-Path -LiteralPath $fixture).ProviderPath
        if($resolved -eq $fixture -and (Split-Path -Parent $resolved) -eq $temp -and
           (Split-Path -Leaf $resolved) -ceq ('ReflexCoreLobbyService-'+$token)){
            Remove-Item -LiteralPath $resolved -Recurse -Force
        }
    }
}
