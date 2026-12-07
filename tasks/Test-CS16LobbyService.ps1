#requires -Version 5.1
param([string]$Runtime)
$ErrorActionPreference='Stop'
$root=Split-Path $PSScriptRoot -Parent
$temp=[IO.Path]::GetFullPath([IO.Path]::GetTempPath()).TrimEnd('\')
$token=[guid]::NewGuid().ToString('N')
$fixture=Join-Path $temp ('ReflexCoreLobbyService-'+$token)
[void][IO.Directory]::CreateDirectory($fixture)
# The service opens this file before starting the owned child.
$settings=Join-Path $fixture 'data/settings'
[void][IO.Directory]::CreateDirectory($settings)
$configuration=@{}
if($Runtime){$configuration.runner_exe=(Get-Item -LiteralPath $Runtime -ErrorAction Stop).FullName}
[IO.File]::WriteAllText((Join-Path $settings 'cs16-practice.json'),($configuration|ConvertTo-Json -Compress))
$engine=Join-Path $fixture 'InlineLobbyService.ps1'
[IO.File]::Copy((Join-Path $root 'tools/CS16ClientBindings.ps1'),(Join-Path $fixture 'CS16ClientBindings.ps1'))
[IO.File]::Copy((Join-Path $root 'tools/CS16IntegrationProfile.ps1'),(Join-Path $fixture 'CS16IntegrationProfile.ps1'))
$assets=Join-Path $fixture 'assets'
[void][IO.Directory]::CreateDirectory($assets)
[IO.File]::Copy((Join-Path $root 'games/cs16-practice/reflexcore-lobby.cfg'),(Join-Path $assets 'reflexcore-lobby.cfg'))
$source=[IO.File]::ReadAllText((Join-Path $root 'tools/ReflexCore-CS16LobbyService.ps1'))
$original='Local\ReflexCoreTeamPlay'
if(!$source.Contains($original)){throw 'Inline lobby mutex no longer found.'}
[IO.File]::WriteAllText($engine,$source.Replace($original,('Local\ReflexCoreLobbyFixture-'+$token)))
$launcher=[Management.Automation.Language.Parser]::ParseFile((Join-Path $root 'tools/ReflexCore-CS16Lobby.ps1'),[ref]$null,[ref]$null)
$stopServer=$launcher.Find({param($n) $n -is [Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -ceq 'Stop-LobbyServer'},$true)
if(!$stopServer){throw 'Owned server stop function is missing.'}
[IO.File]::WriteAllText((Join-Path $fixture 'Stop-LobbyServer.ps1'),$stopServer.Extent.Text)
$helper=Join-Path $fixture 'Fixture.ps1'
[IO.File]::WriteAllText($helper,@'
param([string]$Base,[string]$ServiceRoot,[int]$OwnerProcessId,[long]$OwnerCreationFileTime,[switch]$ShowLan,[string]$LanTestMode,[switch]$CleanupUnconfirmed,[switch]$TicketBusy)
$ErrorActionPreference='Stop'
$private=$Base
$root=$Base
$port=27164
$assets=Join-Path $Base 'assets'
. (Join-Path $Base 'CS16IntegrationProfile.ps1')
. (Join-Path $Base 'InlineLobbyService.ps1')
. (Join-Path $Base 'Stop-LobbyServer.ps1')
function Start-Lobby {
    if($CleanupUnconfirmed){
        Write-InlineLobbyFile (Join-Path $ServiceRoot 'stop.signal') 'stop'
        $failure=[InvalidOperationException]::new('Fixture startup failure. Owned HLDS cleanup is unconfirmed.')
        $failure.Data['LobbyCleanupUnconfirmed']=$true
        throw $failure
    }
    $script:lobbyAddonRoot=Join-Path $Base 'cstrike/addons/reflex-lobby'
    [void][IO.Directory]::CreateDirectory($lobbyAddonRoot)
    [IO.File]::WriteAllText((Join-Path $lobbyAddonRoot 'learning-map.txt'),('a'*64))
    [IO.File]::WriteAllText((Join-Path $lobbyAddonRoot 'learning-session.txt'),(Split-Path $ServiceRoot -Leaf))
    [IO.File]::WriteAllLines((Join-Path $lobbyAddonRoot 'status.txt'),@(
        'schema=reflexcore.cs16.actor.v1','team=ct','goal=regroup','round=2','life=1',
        'learning_mode=off',('learning_session='+(Split-Path $ServiceRoot -Leaf)),'learning_memory_rejected=0'))
    $mock=Start-Process -FilePath (Join-Path $PSHOME 'powershell.exe') -ArgumentList @(
        '-NoProfile','-NonInteractive','-Command','Start-Sleep -Seconds 30') -WindowStyle Hidden -PassThru
    $script:lobbyWitness=@{server_pid=$mock.Id;server_created=$mock.StartTime.ToUniversalTime().ToFileTimeUtc()}
    if($TicketBusy){$script:devSpectator=@{ticket=(Join-Path $Base 'locked.ticket')}}
    [IO.File]::WriteAllText((Join-Path $Base 'owned.pid'),"$($mock.Id) $($lobbyWitness.server_created)")
    return $mock
}
function Open-LobbyClient($Kind,$DevPlayer) {
    if($Kind -ceq 'devtest'){
        [IO.File]::WriteAllText((Join-Path $ServiceRoot 'dev-start.observed'),'devtest')
        if($TicketBusy){return}
        if($DevPlayer){
            [IO.File]::AppendAllText((Join-Path $ServiceRoot 'spectator-attempts.fixture'),'1')
            if($DevPlayer.player_pid -ne $OwnerProcessId -or $DevPlayer.player_created -ne $OwnerCreationFileTime){
                throw 'Fixture admitted a different ordinary player.'
            }
            throw 'Fixture spectator refused.'
        }
        $script:devRunning=$true
        if([IO.File]::Exists((Join-Path $ServiceRoot 'refuse-primary.fixture'))){
            [IO.File]::AppendAllText((Join-Path $ServiceRoot 'primary-attempts.fixture'),'1')
            throw 'Fixture primary launch refused.'
        }
        return 'Fixture manual join.'
    }
    [IO.File]::WriteAllText((Join-Path $Base 'join.observed'),'join')
    'Fixture join status.'
}
function Get-LobbyLanAddress {
    if($LanTestMode){return '192.168.3.4'}
    throw 'No trusted LAN address in this fixture.'
}
if($LanTestMode -eq 'busy'){
    function Get-NetUDPEndpoint { 27015..27019 | ForEach-Object {[pscustomobject]@{LocalPort=$_}} }
}elseif($LanTestMode -eq 'unknown'){
    function Get-NetUDPEndpoint { throw 'Simulated UDP inventory failure.' }
}elseif($LanTestMode -eq 'selected'){
    function Get-NetUDPEndpoint { [pscustomobject]@{LocalPort=27015} }
}
# The fixture has a real Windows UDP endpoint and no game window. Only the
# initiating PowerShell process stands in for the ordinary game window.
function Get-OrdinaryPlayerImage($ClientProcess){ if($ClientProcess.Id -eq $OwnerProcessId){return (Join-Path $Base 'client/hl.exe')} }
Invoke-InlineLobby
'@)
$workers=@()
$sessions=@()
$owner=[Diagnostics.Process]::GetCurrentProcess()
function New-Session([switch]$AlreadyCancelled,[switch]$Lan,[ValidateSet('busy','unknown','selected')][string]$LanTestMode,[switch]$CleanupUnconfirmed,[switch]$TicketBusy){
    $session=Join-Path $fixture ('runtime/cs16-lobby/'+[guid]::NewGuid().ToString('N'))
    [void][IO.Directory]::CreateDirectory($session)
    if($AlreadyCancelled){[IO.File]::WriteAllText((Join-Path $session 'stop.signal'),'stop')}
    $cmd='-NoProfile -NonInteractive -ExecutionPolicy Bypass -File "'+$helper+'" -Base "'+$fixture+
        '" -ServiceRoot "'+$session+'" -OwnerProcessId '+$owner.Id+
        ' -OwnerCreationFileTime '+$owner.StartTime.ToUniversalTime().ToFileTimeUtc()
    if($Lan){$cmd+=' -ShowLan'}
    if($LanTestMode){$cmd+=' -LanTestMode '+$LanTestMode}
    if($CleanupUnconfirmed){$cmd+=' -CleanupUnconfirmed'}
    if($TicketBusy){$cmd+=' -TicketBusy'}
    $proc=Start-Process -FilePath (Join-Path $PSHOME 'powershell.exe') -ArgumentList $cmd -WindowStyle Hidden -PassThru
    $script:workers+=@($proc)
    $script:sessions+=@($session)
    return $session
}
function Wait-Result([scriptblock]$Condition,[string]$Reason){
    $clock=[Diagnostics.Stopwatch]::StartNew()
    do{
        try{if(& $Condition){return}}
        catch [IO.IOException]{if(($_.Exception.GetBaseException().HResult -band 0xffff) -notin 32,33){throw}}
        Start-Sleep -Milliseconds 50
    }while($clock.Elapsed.TotalSeconds -lt 8)
    throw $Reason
}
function Update-ActorFixture([scriptblock]$Write){
    # The service opens status.txt with read sharing while parsing its lines.
    # Retry only sharing collisions and keep all freshness checks intact.
    $clock=[Diagnostics.Stopwatch]::StartNew()
    do{
        try{& $Write;return}
        catch [IO.IOException]{
            if(($_.Exception.GetBaseException().HResult -band 0xffff) -notin 32,33 -or
                $clock.ElapsedMilliseconds -ge 500){throw}
        }
        Start-Sleep -Milliseconds 20
    }while($true)
}
function Read-PublishedFile([string]$Path){
    # Match the Studio reader: allow the writer to atomically replace a receipt
    # while we hold an open handle to its previous generation.
    $stream=[IO.File]::Open($Path,'Open','Read',([IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete))
    try{
        $reader=[IO.StreamReader]::new($stream)
        try{return $reader.ReadToEnd()}finally{$reader.Dispose()}
    }finally{$stream.Dispose()}
}
function Read-State([string]$Session){
    try{(Read-PublishedFile (Join-Path $Session 'status.json')) | ConvertFrom-Json}
    catch{return $null}
}
$ticket=$null
try{
    $lockFixture=Join-Path $fixture 'actor-lock-fixture.txt'
    [IO.File]::WriteAllLines($lockFixture,@('learning_mode=off','learning_memory_rejected=0'))
    $reader=[IO.File]::ReadLines($lockFixture).GetEnumerator()
    try{
        if(!$reader.MoveNext()){throw 'The fixture could not hold the same read handle as the service.'}
        $attempts=[int[]]@(0)
        $stamp=[DateTime]::UtcNow.AddSeconds(-10)
        Update-ActorFixture {
            $attempts[0]++
            if($attempts[0] -eq 2){$reader.Dispose()}
            [IO.File]::SetLastWriteTimeUtc($lockFixture,$stamp)
        }
    }finally{$reader.Dispose()}
    if($attempts[0] -ne 2 -or [IO.File]::GetLastWriteTimeUtc($lockFixture) -ne $stamp -or
        [IO.File]::ReadAllLines($lockFixture)[0] -cne 'learning_mode=off'){
        throw 'A read sharing collision did not retry the exact fixture update.'
    }

    $cancelled=New-Session -AlreadyCancelled
    Wait-Result {(Read-State $cancelled).state -eq 'stopped'} 'Pre-start cancellation did not yield stopped.'
    if(Test-Path (Join-Path $fixture 'owned.pid')){throw 'Pre-start cancellation created an owned child.'}
    $cleanup=New-Session -CleanupUnconfirmed
    Wait-Result {
        $s=Read-State $cleanup
        $s.state -ceq 'failed' -and $s.detail -ceq 'Fixture startup failure. Owned HLDS cleanup is unconfirmed.'
    } 'Stop erased the startup failure and its unconfirmed cleanup.'
    $lan=New-Session -Lan
    Wait-Result { $s=Read-State $lan; $s.state -ceq 'failed' -and $s.failure -ceq 'lan_unavailable' } 'LAN refusal did not offer a private restart.'
    $busyLan=New-Session -Lan -LanTestMode busy
    Wait-Result { $s=Read-State $busyLan; $s.state -ceq 'failed' -and $s.failure -ceq 'lan_ports_busy' } 'Busy LAN ports were reported as a network-profile problem.'
    $unknownLan=New-Session -Lan -LanTestMode unknown
    Wait-Result { $s=Read-State $unknownLan; $s.state -ceq 'failed' -and $s.failure -ceq 'lan_ports_unknown' } 'Unavailable UDP inventory was reported as free ports.'
    if(Test-Path (Join-Path $fixture 'owned.pid')){throw 'LAN refusal silently started a private server.'}
    $selectedLan=New-Session -Lan -LanTestMode selected -CleanupUnconfirmed
    Wait-Result {
        $s=Read-State $selectedLan
        $s.state -ceq 'failed' -and $s.configured_endpoint -ceq '192.168.3.4:27016' -and !$s.server
    } 'The LAN selection was lost after startup failed before a readiness witness.'

    $manual=New-Session
    Wait-Result { (Read-State $manual).state -ceq 'running' } 'The manual join fixture did not start.'
    [IO.File]::WriteAllText((Join-Path $manual 'dev-start.request'),'start')
    Wait-Result { (Read-State $manual).dev_camera.detail -ceq 'Fixture manual join.' } 'Dev test discarded the manual join instructions.'
    [IO.File]::WriteAllText((Join-Path $manual 'refuse-primary.fixture'),'yes')
    [IO.File]::WriteAllText((Join-Path $manual 'dev-start.request'),'start')
    Wait-Result { (Read-State $manual).dev_camera.detail -like 'Fixture primary launch refused.*' } 'Dev test lost the primary refusal reason.'
    $udp=[Net.Sockets.UdpClient]::new([Net.IPEndPoint]::new([Net.IPAddress]::Loopback,0))
    try{
        $playerPort=$udp.Client.LocalEndPoint.Port
        if((Get-NetUDPEndpoint -LocalPort $playerPort).OwningProcess -ne $owner.Id){throw 'Fixture endpoint owner mismatch.'}
        $manualActor=Join-Path $fixture 'cstrike/addons/reflex-lobby/status.txt'
        $manualActorLines=@('schema=reflexcore.cs16.actor.v1',('actor_session='+(Split-Path $manual -Leaf)),
            'learning_memory_rejected=0','host_userid=17',"host_port=$playerPort")
        Update-ActorFixture { [IO.File]::WriteAllLines($manualActor,($manualActorLines+'host_team=none')) }
        Wait-Result { (Read-State $manual).dev_camera.detail -like 'Ordinary client verified.*Choose T or CT*' } 'Dev test did not recognize the manually admitted player.'
        if([IO.File]::Exists((Join-Path $manual 'spectator-attempts.fixture'))){
            throw 'Dev test requested the spectator before team selection.'
        }
        Update-ActorFixture { [IO.File]::WriteAllLines($manualActor,($manualActorLines+@('host_team=ct','teammate_userid=18'))) }
        Wait-Result {
            $s=Read-State $manual
            $s.state -ceq 'running' -and $s.dev_camera.player_pid -eq $owner.Id -and $s.dev_camera.detail -ceq 'Fixture spectator refused.'
        } 'Dev test did not preserve the admitted player after the optional spectator failed.'
        if([IO.File]::ReadAllText((Join-Path $manual 'primary-attempts.fixture')) -cne '1' -or
           [IO.File]::ReadAllText((Join-Path $manual 'spectator-attempts.fixture')) -cne '1'){
            throw 'Manual admission after a refused launch repeated a client request.'
        }
    }finally{$udp.Dispose()}
    [IO.File]::WriteAllText((Join-Path $manual 'stop.signal'),'stop')
    Wait-Result { (Read-State $manual).state -ceq 'stopped' } 'The manual join fixture did not stop.'

    $ticket=[IO.File]::Open((Join-Path $fixture 'locked.ticket'),'CreateNew','Write','None')
    $live=New-Session -TicketBusy
    Wait-Result { (Read-State $live).state -eq 'running' -and (Read-State $live).actor.goal -eq 'regroup' } 'The owned process and actor status were not published.'
    $liveProcess=[Diagnostics.Process]::GetProcessById((Read-State $live).server.server_pid)
    $other=New-Session
    Wait-Result {(Read-State $other).state -eq 'failed'} 'A competing service was not refused.'
    if($liveProcess.HasExited){throw 'Competing service stopped the existing server.'}

    [IO.File]::WriteAllText((Join-Path $live 'goal.request'),'follow')
    [IO.File]::WriteAllText((Join-Path $live 'aim.request'),'precision')
    [IO.File]::WriteAllText((Join-Path $live 'join.request'),'join')
    $order=Join-Path $fixture 'cstrike/addons/reflex-lobby/order.txt'
    Wait-Result { [IO.File]::Exists($order) } 'No teammate order reached the owned server.'
    $first=[IO.File]::ReadAllText($order).Trim()
    [IO.File]::Delete($order)
    Wait-Result { [IO.File]::Exists($order) } 'The second request overwrote the first.'
    $second=[IO.File]::ReadAllText($order).Trim()
    if($first -eq $second -or @($first,$second) -notcontains 'follow' -or
       @($first,$second) -notcontains 'precision'){throw 'Unexpected request enum or missing command.'}
    Wait-Result { Test-Path -LiteralPath (Join-Path $fixture 'join.observed') } 'Join was not passed to the owned service.'
    [IO.File]::WriteAllText((Join-Path $live 'dev-start.request'),'start')
    Wait-Result { Test-Path -LiteralPath (Join-Path $live 'dev-start.observed') } 'The ordinary Join cooldown discarded Dev start.'
    Wait-Result {
        $reported=Read-State $live
        $reported.join_detail -ceq 'Fixture join status.' -and $reported.detail -like 'Requested teammate order:*'
    } 'Teammate order status and client join feedback were not kept separate.'

    $identity=Split-Path $live -Leaf
    $addon=Join-Path $fixture 'cstrike/addons/reflex-lobby'
    $link=Join-Path $addon 'pilot-link.txt'
    [IO.File]::WriteAllText((Join-Path $addon 'learning-hotkey.request'),$identity)
    foreach($mode in 'disconnected','connected'){
        [IO.File]::WriteAllText((Join-Path $live 'pilot-link.request'),$mode)
        Wait-Result { [IO.File]::Exists($link) -and (Read-PublishedFile $link) -ceq "$identity $mode" } 'Pilot request did not reach the exact server session.'
        $s=Read-State $live
        if($s.state -cne 'running' -or $s.actor.pilot_link -or $s.learning_request_id){
            throw "Pilot dispatch did not preserve running state. Status='$($s.state)' pilot=$([bool]$s.actor.pilot_link) learning=$([bool]$s.learning_request_id)."
        }
    }

    $firstId=[guid]::NewGuid().ToString('N')
    $secondId=[guid]::NewGuid().ToString('N')
    $learningPath=Join-Path $live 'learning.request'
    $actorFile=Join-Path $fixture 'cstrike/addons/reflex-lobby/status.txt'
    Update-ActorFixture { [IO.File]::SetLastWriteTimeUtc($actorFile,[DateTime]::UtcNow) }
    [IO.File]::WriteAllText($learningPath,"$firstId learn")
    Wait-Result { (Read-State $live).learning_request_id -ceq $firstId } 'First Learning dispatch was lost.'
    [IO.File]::WriteAllText($learningPath,"$secondId observe")
    # A live actor writes periodically. Keep its unchanged Off observation fresh
    # while the two real runtime requests run, then assert against one packet.
    $dispatchWatch=[Diagnostics.Stopwatch]::StartNew()
    do{
        Update-ActorFixture { [IO.File]::SetLastWriteTimeUtc($actorFile,[DateTime]::UtcNow) }
        $pending=Read-State $live
        if($pending.learning_request_id -ceq $secondId -and $pending.actor){break}
        Start-Sleep -Milliseconds 50
    }while($dispatchWatch.Elapsed.TotalSeconds -lt 8)
    if($pending.learning_request_id -cne $secondId){throw 'Second Learning dispatch was lost.'}
    if(!$pending.actor){throw 'No fresh actor accompanied the observed Learning dispatch.'}
    if($Runtime){
        $learning=Join-Path $fixture 'cstrike/addons/reflex-lobby/learning'
        $expectedStamp=(Split-Path $live -Leaf)+' '+$secondId+' observe'
        if($pending.learning_request){throw ('Unexpected dispatch error: '+($pending.learning_request|ConvertTo-Json -Compress))}
        if([IO.File]::ReadAllText((Join-Path $learning 'mode.txt')).Trim() -cne 'observe'){throw 'Rust persisted a different mode.'}
        if([IO.File]::ReadAllText((Join-Path $learning 'mode-request.txt')) -cne $expectedStamp){throw ('Unexpected stamp for '+$expectedStamp)}
    }elseif(!$pending.learning_request){throw 'Missing runtime did not produce a request-specific refusal.'}
    if($pending.actor.learning_mode -cne 'off' -or $pending.actor.learning_request){
        throw 'A dispatched Learning request was reported as an actor acknowledgement.'
    }
    $identity=Split-Path $live -Leaf
    $actorLines=@('schema=reflexcore.cs16.actor.v1',"actor_session=$identity","learning_session=$identity",
        'learning_memory_rejected=0')
    Update-ActorFixture { [IO.File]::WriteAllLines($actorFile,($actorLines+@('learning_mode=learn',"learning_request=$firstId"))) }
    Wait-Result { (Read-State $live).actor.learning_request -ceq $firstId } 'Delayed actor observation not received.'
    if((Read-State $live).learning_request_id -cne $secondId){throw 'A delayed actor report replaced the latest dispatch.'}
    Update-ActorFixture { [IO.File]::WriteAllLines($actorFile,($actorLines+@('learning_mode=observe',"learning_request=$secondId",'learning_admitted=1'))) }
    Wait-Result { $a=(Read-State $live).actor; $a.learning_mode -ceq 'observe' -and
        $a.learning_request -ceq $secondId -and $a.learning_session -ceq $identity -and $a.learning_admitted -ceq '1' } 'Exact actor acknowledgement and counter were lost.'
    $foreign=[guid]::NewGuid().ToString('N')
    Update-ActorFixture { [IO.File]::WriteAllLines($actorFile,@('schema=reflexcore.cs16.actor.v1',"learning_session=$foreign",
        "learning_request=$secondId",'learning_mode=observe','learning_memory_rejected=0')) }
    Wait-Result { $state=Read-State $live; $state.state -ceq 'running' -and !$state.actor } 'A foreign session supplied an acknowledgement for this request.'
    Update-ActorFixture { [IO.File]::WriteAllLines($actorFile,@('schema=reflexcore.cs16.actor.v1',"actor_session=$identity",
        'learning_mode=off','pilot_mode=manual','learning_memory_rejected=0')) }
    Wait-Result { $a=(Read-State $live).actor; $a.actor_session -ceq $identity -and
        $a.learning_mode -ceq 'off' -and $a.pilot_mode -ceq 'manual' -and !$a.learning_session -and !$a.learning_request } 'Player control depended on an available Learning dataset.'
    Update-ActorFixture { [IO.File]::WriteAllLines($actorFile,($actorLines+@('learning_mode=observe',"learning_request=$secondId"))) }
    Wait-Result { (Read-State $live).actor.learning_session -ceq $identity } 'The current actor did not recover after the foreign report.'
    Update-ActorFixture { [IO.File]::SetLastWriteTimeUtc($actorFile,[DateTime]::UtcNow.AddSeconds(-10)) }
    Wait-Result { $state=Read-State $live; $state.state -ceq 'running' -and !$state.actor } 'An expired observation remained live.'

    Update-ActorFixture { [IO.File]::WriteAllLines($actorFile,@('schema=reflexcore.cs16.actor.v1',"learning_session=$identity",
        "learning_request=$secondId",'learning_mode=observe')) }
    Start-Sleep -Milliseconds 400
    if((Read-State $live).actor){throw 'An incomplete actor write acknowledged the mode.'}

    $udp=[Net.Sockets.UdpClient]::new([Net.IPEndPoint]::new([Net.IPAddress]::Loopback,0))
    try{
        $playerFile=Join-Path $live 'player.request'
        $created=$owner.StartTime.ToUniversalTime().ToFileTimeUtc()
        $port=$udp.Client.LocalEndPoint.Port
        $gameStatus=$actorLines+@('learning_mode=off','pilot_link=disconnected','pilot_mode=manual','host_userid=17',"host_port=$port")
        $game=Join-Path $fixture 'client/cstrike'
        [void][IO.Directory]::CreateDirectory($game)
        [IO.File]::WriteAllText((Join-Path $fixture 'client/hl.exe'),'fixture executable identity')
        $binding=Join-Path $game 'reflexcore-lobby.cfg'
        [IO.File]::WriteAllText($binding,'bind "F9" "old_action"')
        $originalHash=(Get-FileHash -LiteralPath $binding).Hash
        $expectedHash=(Get-FileHash -LiteralPath (Join-Path $assets 'reflexcore-lobby.cfg')).Hash
        # Warm the Windows networking provider before publishing the fresh actor packet.
        if((Get-NetUDPEndpoint -LocalPort $port).OwningProcess -ne $owner.Id){throw 'Fixture endpoint owner mismatch.'}
        foreach($case in 'changed_user','reused_pid','foreign','stale','disconnected','preserve_bindings','restart_keys','connected','keys_unavailable'){
            if($case -eq 'connected'){
                # The next client launch reads the previously saved files at startup.
                foreach($name in 'userconfig.cfg','reflexcore-lobby.cfg'){
                    [IO.File]::SetLastWriteTimeUtc((Join-Path $game $name),$owner.StartTime.ToUniversalTime().AddSeconds(-1))
                }
            }
            if($case -eq 'keys_unavailable'){
                # A changed configuration with a damaged content-addressed backup must refuse repair.
                [IO.File]::WriteAllText($binding,'bind "F9" "old_action"')
                [IO.File]::WriteAllText(($binding+'.reflex-'+$originalHash+'.bak'),'damaged backup')
            }
            Update-ActorFixture { [IO.File]::WriteAllLines($actorFile,$gameStatus) }
            if($case -eq 'foreign'){Update-ActorFixture { [IO.File]::WriteAllLines($actorFile,($gameStatus -replace $identity,$foreign)) }}
            if($case -eq 'stale'){Update-ActorFixture { [IO.File]::SetLastWriteTimeUtc($actorFile,[DateTime]::UtcNow.AddSeconds(-12)) }}
            $request=[guid]::NewGuid().ToString('N')
            $mode=if($case -eq 'disconnected'){'disconnected'}else{'connected'}
            $user=if($case -eq 'changed_user'){18}elseif($case -eq 'connected'){0}else{17}
            $generation=if($case -eq 'reused_pid'){$created+1}else{$created}
            $before=[IO.File]::ReadAllText($link)
            $policy=if($case -ceq 'preserve_bindings'){' preserve_bindings'}else{''}
            [IO.File]::WriteAllText($playerFile,"$request $mode $($owner.Id) $generation $user$policy")
            Wait-Result { (Read-State $live).selected_player.id -ceq $request } "Missing player reply: $case"
            $observed=Read-State $live
            if($case -in 'connected','disconnected','preserve_bindings'){
                if($observed.selected_player.state -cne 'sent' -or $observed.selected_player.userid -cne '17' -or
                    [IO.File]::ReadAllText($link) -cne "$identity $mode" -or $observed.actor.pilot_mode -cne 'manual'){
                    throw "Selected UDP player resolution or manual control changed: $case"
                }
            }elseif($case -in 'restart_keys','keys_unavailable'){
                if($observed.selected_player.state -cne $case -or $observed.selected_player.userid -cne '17' -or
                    [IO.File]::ReadAllText($link) -cne $before){throw "An unresolved F9 binding changed the player link: $case"}
                if($case -ceq 'restart_keys' -and ((Get-FileHash $binding).Hash -cne $expectedHash -or
                    (Get-FileHash ($binding+'.reflex-'+$originalHash+'.bak')).Hash -cne $originalHash)){
                    throw 'The verified open client did not retain the original binding and save the current one.'
                }
            }elseif($observed.selected_player.state -cne 'unverified' -or [IO.File]::ReadAllText($link) -cne $before){
                throw "A stale or substituted player changed F9 permission: $case"
            }
            if($case -notin 'restart_keys','connected','keys_unavailable' -and
                ((Get-FileHash $binding).Hash -cne $originalHash -or @(Get-ChildItem -LiteralPath $game -File).Count -ne 1)){
                throw "A request that should preserve bindings modified client settings: $case"
            }
        }
    }finally{$udp.Dispose()}
    Update-ActorFixture { [IO.File]::WriteAllLines($actorFile,@('schema=reflexcore.cs16.actor.v1','team=ct','goal=regroup','learning_mode=off')) }
    Wait-Result { $a=(Read-State $live).actor; $a.team -ceq 'ct' -and !$a.learning_session -and !$a.learning_request } 'Legacy actor diagnostics disappeared.'
    [IO.File]::WriteAllText($learningPath,'off')
    Wait-Result { $id=(Read-State $live).learning_request_id; $id -cmatch '^[0-9a-f]{32}$' -and $id -cne $secondId } 'Legacy requests were not accepted.'

    $bridge=Join-Path $fixture 'data/bridge'
    [void][IO.Directory]::CreateDirectory($bridge)
    [IO.File]::WriteAllText((Join-Path $bridge 'global-stop.signal'),'stop')
    Wait-Result { (Read-State $live).state -eq 'stopped' } 'The service did not acknowledge global stop.'
    if(!$liveProcess.HasExited){throw 'The owned child remained alive after terminal stop.'}
    if((Read-State $live).detail -notlike '*spectator ticket could not be removed*'){
        throw 'The worker hid the locked-ticket cleanup error.'
    }
    $liveProcess.Dispose()
    'PASS: inline lobby ownership, LAN refusal without fallback, pre-start cancellation, staged manual Dev join, pending orders, actor publication sharing recovery, isolated F9 disconnect/reconnect, ignored legacy hotkey, correlated Learning requests, delayed actor acknowledgement, counter, expiry and global stop.'
}finally{
    if($ticket){$ticket.Dispose()}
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
