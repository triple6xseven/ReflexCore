# Inline Studio worker. The launcher owns the client selection and server startup.
function Write-InlineLobbyFile([string]$Path,[string]$Value,[switch]$CreateOnly){
    $temp=Join-Path (Split-Path -Parent $Path) ('.lobby-'+[guid]::NewGuid().ToString('N')+'.tmp')
    try{
        [IO.File]::WriteAllText($temp,$Value,[Text.UTF8Encoding]::new($false))
        if(!$CreateOnly -and [IO.File]::Exists($Path)){[IO.File]::Replace($temp,$Path,[NullString]::Value)}
        else{[IO.File]::Move($temp,$Path)}
    }finally{if([IO.File]::Exists($temp)){[IO.File]::Delete($temp)}}
}

function Test-InlineLobbyCancelled {
    if([IO.File]::Exists((Join-Path $inlineSession 'stop.signal'))){return $true}
    if([IO.File]::GetLastWriteTimeUtc((Join-Path $root 'data/bridge/global-stop.signal')) -ge $inlineStarted){return $true}
    try{
        $owner=[Diagnostics.Process]::GetProcessById($OwnerProcessId)
        try{return $owner.HasExited -or ($owner.StartTime.ToUniversalTime().ToFileTimeUtc() -ne $OwnerCreationFileTime)}
        finally{$owner.Dispose()}
    }catch{return $true}
}

function Read-InlineLobbyRequest([string]$Name,[string[]]$Allowed,[string]$Directory=$inlineSession){
    $path=Join-Path $Directory ($Name+'.request')
    if(![IO.File]::Exists($path)){return $null}
    $taken=Join-Path $Directory ('.taken-'+[guid]::NewGuid().ToString('N'))
    try{
        [IO.File]::Move($path,$taken)
        $item=Get-Item -LiteralPath $taken
        $limit=if($Name -ceq 'player'){110}elseif($Name -ceq 'learning'){40}else{32}
        if(!($item.Attributes -band [IO.FileAttributes]::ReparsePoint) -and $item.Length -le $limit){
            $value=[IO.File]::ReadAllText($taken).Trim()
            if($Allowed -ccontains $value){return $value}
            if($Name -ceq 'player' -and $value -cmatch '^[a-f0-9]{32} (connected|disconnected) [1-9][0-9]{0,9} [1-9][0-9]{14,18} [0-9]{1,10}( preserve_bindings)?$' -and
                !($matches[1] -ceq 'disconnected' -and $matches[2])){
                $age=([DateTime]::UtcNow-$item.LastWriteTimeUtc).TotalSeconds
                if($age -ge 0 -and $age -le 5){return $value}
            }
            if($Name -ceq 'learning' -and $value -cmatch '^([0-9a-f]{32}) (off|observe|learn)$'){return $value}
        }
        return $null
    }catch [IO.IOException]{return $null}
    finally{if([IO.File]::Exists($taken)){[IO.File]::Delete($taken)}}
}

function Read-InlineActor([string]$Addons,[string]$SessionId){
    $path=Join-Path $Addons 'status.txt'
    try{
        $item=Get-Item -LiteralPath $path -ErrorAction Stop
        $age=[DateTime]::UtcNow-$item.LastWriteTimeUtc
        if(($item.Attributes -band [IO.FileAttributes]::ReparsePoint) -or $item.Length -gt 4096 -or
            $age.TotalSeconds -lt 0 -or $age.TotalSeconds -gt 4){return $null}
        $snapshot=@{}
        foreach($line in [IO.File]::ReadLines($path)){
            if($line -cmatch '^((?:schema|version|goal|aim|reason|team|round|life|bomb|last|camera))=([a-z0-9._-]{1,48})$'){
                $snapshot[$matches[1]]=$matches[2]
            }
            elseif($line -cmatch '^(learning_mode)=(off|observe|learn)$' -or
                   $line -cmatch '^(actor_session|learning_session|learning_request)=([a-f0-9]{32})$' -or
                   $line -cmatch '^(pilot_mode)=(manual|pending|active)$' -or
                   $line -cmatch '^(pilot_link)=(connected|disconnected)$' -or
                   $line -cmatch '^(pilot_reason)=([a-z0-9_]{1,48})$' -or
                   $line -cmatch '^(pilot_userid|pilot_life|pilot_applied|host_userid|host_life|host_port|practice_targets|teammate_userid|bomb_seconds|dev_spectator_port)=([0-9]{1,10})$' -or
                   $line -cmatch '^(host_team)=(t|ct|spectator|none)$' -or
                   $line -cmatch '^(practice)=(armed|active|finished|off)$' -or
                   $line -cmatch '^(learning_policy|learning_experience)=([a-f0-9]{64})$'){
                $snapshot[$matches[1]]=$matches[2]
            }
            elseif($line -cmatch '^((?:learning_(?:admitted|finished|direct|reached|contact|horizon|replanned|goal_changed|life_ended|mode_disabled|ineligible|no_route|no_alternative|cooldown|invalid|io_error|memory_rejected))|(?:move_start_ms|shot_ms|damage_reaction_ms))=(-?[0-9]{1,7})$'){
                $snapshot[$matches[1]]=$matches[2]
            }
        }
        if($snapshot.schema -ceq 'reflexcore.cs16.actor.v1'){
            if($snapshot.ContainsKey('actor_session') -and $snapshot.actor_session -cne $SessionId){return $null}
            if($snapshot.ContainsKey('learning_session') -and $snapshot.learning_session -cne $SessionId){return $null}
            if(($snapshot.ContainsKey('actor_session') -or $snapshot.ContainsKey('learning_session') -or
                $snapshot.ContainsKey('learning_request')) -and !$snapshot.ContainsKey('learning_memory_rejected')){return $null}
            $snapshot.observed_utc=$item.LastWriteTimeUtc.ToString('o')
            return $snapshot
        }
    }catch [IO.IOException]{}catch [System.Management.Automation.ItemNotFoundException]{}
    return $null
}

function Get-ConnectedLobbyPlayer($ClientProcess,[string]$Addons,[string]$SessionId){
    $actor=Read-InlineActor $Addons $SessionId
    if(!$actor -or ($actor.actor_session -cne $SessionId -and $actor.learning_session -cne $SessionId)){return}
    [int]$playerPort=0
    [int]$userId=0
    if(![int]::TryParse($actor.host_port,[ref]$playerPort) -or $playerPort -lt 1 -or $playerPort -gt 65535 -or
        ![int]::TryParse($actor.host_userid,[ref]$userId) -or $userId -le 0){return}
    $owners=@(Get-NetUDPEndpoint -LocalPort $playerPort -ErrorAction SilentlyContinue | Select-Object -ExpandProperty OwningProcess -Unique)
    if($owners.Count -ne 1 -or $owners[0] -ne $ClientProcess.Id -or $ClientProcess.HasExited){return}
    $current=Read-InlineActor $Addons $SessionId
    if($current -and ($current.actor_session -ceq $SessionId -or $current.learning_session -ceq $SessionId) -and
        $current.host_userid -ceq $actor.host_userid -and $current.host_port -ceq $actor.host_port){return $userId}
}

function Get-OrdinaryPlayerImage($ClientProcess){
    if($ClientProcess.ProcessName -ine 'hl' -or $ClientProcess.MainWindowHandle -eq 0 -or
        $ClientProcess.MainWindowTitle.StartsWith('[#]') -or
        @(Get-LobbyModulePaths $ClientProcess | Where-Object { [IO.Path]::GetFileName($_) -ieq 'SbieDll.dll' }).Count){return}
    return $ClientProcess.MainModule.FileName
}

# The client is already running. Changing its F9 permission must never join
# another server, spawn a teammate or write controls into a foreign game.
function Set-SelectedPlayerLink([string]$Request,[string]$Addons,[string]$SessionId){
    $id,$mode,$processId,$created,$expectedUser,$keyPolicy=$Request.Split(' ')
    $reply=@{id=$id;state='unverified';userid='';written=''}
    $client=$null
    try{
        $client=[Diagnostics.Process]::GetProcessById([int]$processId)
        $started=$client.StartTime.ToUniversalTime()
        if($started.ToFileTimeUtc() -ne [long]$created){return $reply}
        $image=Get-OrdinaryPlayerImage $client
        if(!$image){return $reply}
        $user=Get-ConnectedLobbyPlayer $client $Addons $SessionId
        if(!$user -or ($expectedUser -ne '0' -and [string]$user -cne $expectedUser)){return $reply}
        $actor=Read-InlineActor $Addons $SessionId
        if(!$actor -or $actor.host_userid -cne [string]$user -or $actor.pilot_link -cnotin 'connected','disconnected' -or
           (Test-InlineLobbyCancelled)){return $reply}
        $reply.userid=[string]$user
        if($mode -ceq 'connected'){
            if($keyPolicy -cne 'preserve_bindings'){
                try{
                    if(Set-LobbyKeysForRunningClient $image $started $assets){
                        $reply.state='restart_keys'
                        return $reply
                    }
                }catch{$reply.state='keys_unavailable';return $reply}
            }
            if((Get-ConnectedLobbyPlayer $client $Addons $SessionId) -ne $user -or (Test-InlineLobbyCancelled)){return $reply}
            # Attach the optional legacy tool only to this confirmed ordinary client.
            # Missing window details must not prevent a normal player connection.
            if(!$ShowLan){
                try{
                    $client.Refresh()
                    $reply.studio_pid=[string]$OwnerProcessId
                    $reply.studio_created=[string]$OwnerCreationFileTime
                    $reply.worker_pid=[string]$PID
                    $worker=[Diagnostics.Process]::GetCurrentProcess()
                    try{$reply.worker_created=[string]$worker.StartTime.ToUniversalTime().ToFileTimeUtc()}
                    finally{$worker.Dispose()}
                    $reply.client_pid=[string]$client.Id
                    $reply.client_created=[string]$started.ToFileTimeUtc()
                    $reply.client_window=[string]$client.MainWindowHandle.ToInt64()
                    $reply.client_port=[string]$actor.host_port
                    $reply.mode='connected'
                }catch{$reply.mode='unavailable'}
            }
        }
        $reply.written=[DateTime]::UtcNow.ToString('o')
        Write-InlineLobbyFile (Join-Path $Addons 'pilot-link.txt') "$SessionId $mode"
        $reply.state='sent'
    }catch{ $reply.state='unverified' }
    finally{if($client){$client.Dispose()}}
    return $reply
}

function Set-InlineLearningMode([string]$Mode,[string]$RequestId=[Guid]::NewGuid().ToString('N')){
    $learning=Join-Path $script:lobbyAddonRoot 'learning'
    $runner=@(
        (Join-Path $root 'target/release/reflexcore-cs16-learning.exe')
        (Join-Path $root 'target/release/reflexcore.exe')
        $settings.runner_exe
    ) | Where-Object {$_ -is [string] -and [IO.File]::Exists($_)} | Select-Object -First 1
    if(!$runner){return 'Learning runtime unavailable. Restore the complete Studio installation.'}
    if(Test-InlineLobbyCancelled){return 'Learning request cancelled.'}
    $start=[Diagnostics.ProcessStartInfo]::new()
    $start.FileName=$runner
    $identity=Split-Path $inlineSession -Leaf
    $start.Arguments='cs16 learning mode "'+$learning+'" '+$Mode+' '+$identity
    $start.WorkingDirectory=$root
    $start.UseShellExecute=$false
    $start.CreateNoWindow=$true
    try{
        $worker=[Diagnostics.Process]::Start($start)
        if(!$worker){return 'Learning runtime did not start.'}
        try{
            for($i=0;$i -lt 20;$i++){
                if($worker.WaitForExit(100)){
                    if($worker.ExitCode -eq 0){
                        if(Test-InlineLobbyCancelled){return 'The lobby stopped before the game acknowledged the mode.'}
                        Write-InlineLobbyFile (Join-Path $learning 'mode-request.txt') "$identity $RequestId $Mode"
                        return $null
                    }
                    return 'Learning runtime refused the mode for this session. Check the local lobby files or restart the lobby.'
                }
                if(Test-InlineLobbyCancelled){break}
            }
            if(!$worker.HasExited){$worker.Kill();$null=$worker.WaitForExit(1000)}
            return 'Learning runtime timed out or the lobby stopped. Check the actor status before retrying.'
        }finally{$worker.Dispose()}
    }catch{
        return 'Learning runtime could not apply the mode. Check the local installation.'
    }
}

function Write-InlineLobbyState([string]$State,[string]$Detail,$Actor,$Witness){
    $packet=@{schema='reflexcore.cs16.lobby-status.v1';session=(Split-Path $inlineSession -Leaf)
        configured_endpoint=$(if($ShowLan -and $lanAddress -and $port){"${lanAddress}:$port"}else{''})
        state=$State;detail=$Detail;failure=$failure;port=[int]$port;actor=$Actor;server=$Witness;learning_request=$learningRequest;learning_request_id=$learningRequestId
        selected_player=$selectedPlayer;join_detail=$joinDetail;join_revision=$joinRevision;dev_camera=$devCamera;dev_stop=$devStop
        join_offer=$(if($script:joinOffer -and $script:joinOffer.until -gt [DateTime]::UtcNow){$script:joinOffer.action}else{''})
        join_restarting=[bool]$script:joinRestart;diagnostic_id=$diagnosticId}
    Write-InlineLobbyFile (Join-Path $inlineSession 'status.json') ($packet | ConvertTo-Json -Compress -Depth 4)
}

function Get-InlineDevSpectator($Launch){
    if(!$Launch){return}
    $ids=@(Get-NetUDPEndpoint -LocalPort $Launch.port -ErrorAction SilentlyContinue | Select-Object -ExpandProperty OwningProcess -Unique)
    if($ids.Count -ne 1 -or ($Launch.pid -and $ids[0] -ne $Launch.pid)){return}
    $client=Get-Process -Id $ids[0] -ErrorAction SilentlyContinue
    if(!$client){return}
    $verified=$false
    try{
        $created=$client.StartTime.ToUniversalTime()
        if($client.Path -ine $Launch.image -or $created -lt $Launch.started -or $client.MainWindowHandle -eq 0 -or
           ($Launch.created -and $Launch.created -ne $created.ToFileTimeUtc()) -or
           !@(Get-LobbyModulePaths $client | Where-Object { [IO.Path]::GetFileName($_) -ieq 'SbieDll.dll' }).Count){return}
        $live=Get-Item -LiteralPath (Join-Path $script:lobbyAddonRoot "client-$($Launch.port).live") -ErrorAction SilentlyContinue
        $now=[DateTime]::UtcNow
        if($live -isnot [IO.FileInfo] -or ($live.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
           $live.LastWriteTimeUtc -lt $created -or $live.LastWriteTimeUtc -lt $now.AddSeconds(-4) -or
           $live.LastWriteTimeUtc -gt $now){return}
        # The local lobby writes this fixed marker for the owning UDP endpoint.
        if($live.Length -ne 12){return}
        $stream=[IO.File]::OpenRead($live.FullName)
        try{
            $bytes=[byte[]]::new(12)
            if($stream.Length -ne $bytes.Length -or $stream.Read($bytes,0,$bytes.Length) -ne $bytes.Length -or
               [Text.Encoding]::ASCII.GetString($bytes) -cne 'local-client'){return}
        }finally{$stream.Dispose()}
        $Launch.pid=$client.Id
        $Launch.created=$created.ToFileTimeUtc()
        $verified=$true
        return $client
    }catch [IO.IOException]{}catch [UnauthorizedAccessException]{}catch [System.InvalidOperationException]{}catch [System.ComponentModel.Win32Exception]{}
    finally{if(!$verified){$client.Dispose()}}
}

function Request-InlineDevClose([string]$SessionId){
    $script:devRunning=$false
    $waiting=0
    $unverifiedSpectator=$false
    if($script:devSpectator){
        $launch=$script:devSpectator
        try{[IO.File]::Delete($launch.ticket)}catch [IO.IOException]{}catch [UnauthorizedAccessException]{}
        # Stop may recheck a known client, but cannot claim one for the first time.
        $client=if($launch.pid -and $launch.created){Get-InlineDevSpectator $launch}
        if($client){
            try {
                $actor=Read-InlineActor $script:lobbyAddonRoot $SessionId
                if(($actor.actor_session -ceq $SessionId -or $actor.learning_session -ceq $SessionId) -and
                   $actor.dev_spectator_port -ceq [string]$launch.port){
                    if($client.CloseMainWindow()){$waiting++}
                }else{$unverifiedSpectator=$true}
            }finally{$client.Dispose()}
        }else{$unverifiedSpectator=$true}
        # A normal close can be refused or wait for Quit confirmation. Keep its exact identity for a later Dev start.
        if(!$launch.pid){$script:devSpectator=$null}
    }
    if($script:devPrimary){
        $identity=$script:devPrimary
        $client=Get-Process -Id $identity.pid -ErrorAction SilentlyContinue
        if($client){
            try {
                if($client.StartTime.ToUniversalTime().ToFileTimeUtc() -eq $identity.created -and
                    (Get-OrdinaryPlayerImage $client) -ieq $identity.image -and
                    (Get-ConnectedLobbyPlayer $client $script:lobbyAddonRoot $SessionId)){
                    if($client.CloseMainWindow()){$waiting++}
                }
            }finally{$client.Dispose()}
        }
    }
    $script:devPrimary=$null
    if($unverifiedSpectator){return 'Capture stopped. Check the Sandboxie window and close it yourself if it is still open.'}
    if($waiting){return 'Close requested for the owned game windows. Confirm Quit if the game asks.'}
    'No owned game window could be verified for closing.'
}

function Read-InlineDevState($Actor,[string]$SessionId,[string]$RetryActor=''){
    if(!$Actor -or ($Actor.actor_session -cne $SessionId -and $Actor.learning_session -cne $SessionId)){return}
    $result=@{}
    [int]$hostPort=0
    if([int]::TryParse($Actor.host_port,[ref]$hostPort) -and $hostPort -ge 1024 -and $hostPort -le 65535){
        $players=@(Get-NetUDPEndpoint -LocalPort $hostPort -ErrorAction SilentlyContinue | Select-Object -ExpandProperty OwningProcess -Unique)
        if($players.Count -eq 1){
            $player=Get-Process -Id $players[0] -ErrorAction SilentlyContinue
            if($player){
                try {
                    if((Get-OrdinaryPlayerImage $player) -and (Get-ConnectedLobbyPlayer $player $script:lobbyAddonRoot $SessionId)){
                        $result.player_pid=[string]$player.Id
                        $result.player_created=[string]$player.StartTime.ToUniversalTime().ToFileTimeUtc()
                    }
                }catch [System.InvalidOperationException]{}catch [System.ComponentModel.Win32Exception]{}
                finally{$player.Dispose()}
            }
        }
    }

    $launch=$script:devSpectator
    if(!$launch){return $result}
    $spectator=Get-InlineDevSpectator $launch
    if(!$spectator){return $result}
    try {
        if([string]$launch.port -ceq $Actor.dev_spectator_port){
            if($Actor.teammate_userid -cnotmatch '^[1-9][0-9]{0,9}$'){return $result}
            $result.pid=[string]$spectator.Id
            $result.created=[string]$launch.created
            $result.spectator_port=[string]$launch.port
            $result.actor_userid=$Actor.teammate_userid
        }else{
            $now=[DateTime]::UtcNow
            if($launch.timedOut -and $Actor.actor_session -ceq $SessionId -and
               $Actor.teammate_userid -cmatch '^[1-9][0-9]{0,9}$'){
                $result.retry_actor=[string]$Actor.teammate_userid
                if($RetryActor -ceq $result.retry_actor -and !(Test-InlineLobbyCancelled)){
                    $launch.until=$now.AddSeconds(50)
                    $launch.timedOut=$false
                    $launch.nextTicket=$now
                }
            }
            if($now -le $launch.until -and $now -ge $launch.nextTicket){
                Write-InlineLobbyFile $launch.ticket "$SessionId 127.0.0.1:$($launch.port)"
                $launch.nextTicket=$now.AddSeconds(3)
            }
        }
    }catch [IO.IOException]{}catch [System.InvalidOperationException]{}catch [System.ComponentModel.Win32Exception]{}
    finally{$spectator.Dispose()}
    return $result
}

function Watch-InlineLobbyJoin($Client) {
    $script:joinWatch=@{pid=$Client.Id;created=$Client.StartTime.ToUniversalTime().ToFileTimeUtc()
        next=[DateTime]::UtcNow;until=[DateTime]::UtcNow.AddSeconds(45)}
}

function Update-InlineLobbyJoin($Actor,[string]$SessionId) {
    $now=[DateTime]::UtcNow
    if($script:joinRestart){
        $restart=$script:joinRestart
        if($now -lt $restart.until -and !$restart.process.HasExited){return}
        $script:joinRestart=$null
        $script:joinWatch=$null
        $restart.process.Dispose()
        if($now -ge $restart.until){return 'Restart timed out. Your game was not forcibly closed. Choose Join Studio server to try again.'}
        $games=@(Get-Process hl,cstrike -ErrorAction SilentlyContinue)
        try{
            if(@($games | Where-Object {Get-OrdinaryPlayerImage $_}).Count){return 'Another ordinary CS window opened. Choose Join Studio server to select the current game.'}
            Assert-LobbyClientPath $restart.image
            $started=Start-PrimaryLobbyClient $restart.image $restart.address $restart.port -PreserveBindings:([bool]$restart.preserve_bindings)
            try{Watch-InlineLobbyJoin $started}finally{$started.Dispose()}
            return 'CS reopened. Waiting for the server to confirm your player.'
        }finally{foreach($game in $games){$game.Dispose()}}
    }
    if(!$script:joinWatch){return}
    if($now -ge $script:joinWatch.until){
        $script:joinWatch=$null
        return 'Join has not been confirmed. Check the game window or use Copy join command.'
    }
    if(!$Actor -or !$Actor.host_userid -or $Actor.host_userid -ceq '0' -or $now -lt $script:joinWatch.next){return}
    $script:joinWatch.next=$now.AddSeconds(1)
    $client=Get-Process -Id $script:joinWatch.pid -ErrorAction SilentlyContinue
    if(!$client){return}
    try{
        if($client.StartTime.ToUniversalTime().ToFileTimeUtc() -ne $script:joinWatch.created){return}
        $player=Get-ConnectedLobbyPlayer $client $script:lobbyAddonRoot $SessionId
        if($player){
            $script:joinWatch=$script:joinOffer=$null
            return "Joined this Studio server as player #$player. Choose Connect Reflex to CS 1.6 to enable F9."
        }
    }finally{$client.Dispose()}
}

# An unreadable Windows socket table is not evidence that the game stopped.
function Test-InlineEndpointHealth($Server, [int]$Port, [ref]$Missing) {
    if (!$script:lobbyIsolation) { return $true }
    $address = if ($script:lanAddress) { $script:lanAddress } else { '127.0.0.1' }
    $observation = Get-Cs16SandboxEndpointState $Server $Port $address
    if ($observation -ceq 'missing') {
        $Missing.Value++
        if ($Missing.Value -ge 3) { throw 'Three consecutive checks found no private server UDP endpoint.' }
    } else { $Missing.Value = 0 }
    $observation -ceq 'verified'
}

function Invoke-InlineLobby {
    $parent=[IO.Path]::GetFullPath((Join-Path $private 'runtime/cs16-lobby'))
    $inlineSession=[IO.Path]::GetFullPath($ServiceRoot)
    if((Split-Path $inlineSession -Parent) -ine $parent -or (Split-Path $inlineSession -Leaf) -cnotmatch '^[a-f0-9]{32}$' -or
       $OwnerProcessId -le 0 -or $OwnerCreationFileTime -le 0){throw 'Invalid Studio lobby session.'}
    foreach($folder in $parent,$inlineSession){
        $item=Get-Item -LiteralPath $folder
        if(!$item.PSIsContainer -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)){
            throw 'Invalid Studio lobby directory.'
        }
    }
    $learningRequest=$null
    $learningRequestId=$null
    $selectedPlayer=$null
    $devCamera=$null
    $devFailure=''
    $devJoinDetail=''
    $script:devRunning=$false
    $devStop=''
    $devCameraRead=[DateTime]::MinValue
    $joinDetail=''
    $joinRevision=0
    $failure=$null
    $diagnosticId=$null
    $inlineStarted=[DateTime]::UtcNow
    if(Test-InlineLobbyCancelled){
        Write-InlineLobbyState 'stopped' 'Lobby startup cancelled.' $null $null
        return
    }
    $owned=$null
    $state='failed'
    $detail='Lobby startup failed.'
    $script:lobbyWitness=$null
    $script:lobbyAddonRoot=$null
    $script:quickJoinTargets=@{}
    $script:devSpectator=$null
    $script:devPrimary=$null
    $script:lanAddress=$null
    $script:port=27164
    $script:lobbyIsolation=$null
    $isolationLease=Join-Path $parent 'isolated-server.lease'
    $first=$false
    $instance=[Threading.Mutex]::new($true,'Local\ReflexCoreTeamPlay',[ref]$first)
    $profileGate=$null
    $profileOwned=$false
    try{
        if(!$first){$detail='A local lobby already owns the server.';return}
        $profileGate=[Threading.Mutex]::new($true,(Get-Cs16IntegrationMutexName $root),[ref]$profileOwned)
        if(!$profileOwned){throw 'CS 1.6 Integration Setup is working on this installation.'}
        if([IO.File]::Exists($isolationLease)){
            throw 'The previous isolated server shutdown is unconfirmed. Verify that its private Sandboxie box is empty before recovery.'
        }
        $settings=(Get-LobbyConfiguration $root).Settings
        if($null -ne $settings.lobby_port){
            if($settings.lobby_port -isnot [int] -or $settings.lobby_port -lt 1024 -or $settings.lobby_port -gt 65533){
                throw 'Invalid private lobby port.'
            }
            $script:port=$settings.lobby_port
        }
        if($ShowLan){
            try{$script:lanAddress=Get-LobbyLanAddress}catch{$failure='lan_unavailable';throw}
            try{$used=@(Get-NetUDPEndpoint -ErrorAction Stop | Select-Object -ExpandProperty LocalPort)}
            catch{$failure='lan_ports_unknown';throw 'Windows could not report the local UDP ports. Retry LAN or start privately on this PC.'}
            $script:port=27015..27019 | Where-Object {$_ -notin $used} | Select-Object -First 1
            if(!$script:port){
                $failure='lan_ports_busy'
                throw 'All LAN UDP ports (27015-27019) are in use. Retry after one becomes free, or start privately on this PC.'
            }
        }
        $missingEndpoints=0
        if($OwnerMatchT){
            Write-InlineLobbyState 'starting' 'Preparing a private Reflex match.' $null $null
            $owned=Start-Cs16OwnerMatch $root $inlineSession $OwnerMatchT $port $OwnerMatchCT
            $detail=if($script:lobbyWitness.client_map_compatible){
                'Join T or CT to play, or choose Spectate.'
            }else{
                'Use a CS client with the matching Dust II map to join.'
            }
            $identity=Split-Path $inlineSession -Leaf
            while(!$owned.WaitForExit(0) -and !(Test-InlineLobbyCancelled)){
                $recent=Read-LobbyStartupLog $script:logPath $script:offset
                Assert-LobbyServerHealthy $owned (Get-LobbyStartupEvidence $recent $identity)
                if(Test-InlineEndpointHealth $owned $port ([ref]$missingEndpoints)){
                    Write-InlineLobbyState 'running' $detail $null $script:lobbyWitness
                }else{
                    Write-InlineLobbyState 'unresponsive' 'Cannot verify the private UDP endpoint. Checking again.' $null $null
                }
                Start-Sleep -Milliseconds 750
            }
            if(!(Test-InlineLobbyCancelled)){
                $recent=Read-LobbyStartupLog $script:logPath $script:offset
                Assert-LobbyServerHealthy $owned (Get-LobbyStartupEvidence $recent $identity)
            }
            $state='stopped'
            $detail='Owned Reflex match stopped.'
            return
        }
        Write-InlineLobbyState 'starting' 'Preparing the owned local lobby.' $null $null
        $owned=Start-Lobby
        $ready=[DateTime]::UtcNow
        $joinAllowed=$ready
        $detail='Choose Join Studio server to play.'
        if($script:lobbyWitness.endpoint -and !$DevTest){
            try{
                $clientImage=Get-LobbyClientPath
                if(Publish-StudioQuickJoin $clientImage -AlreadyConfigured){
                    $detail='Studio prepared F8 for the selected CS client. If the main menu ignores F8, choose Join Studio server.'
                }
            }catch{
                # The server can run before an ordinary client is selected.
            }
        }
        $identity=Split-Path $inlineSession -Leaf
        $orderFile=Join-Path $script:lobbyAddonRoot 'order.txt'
        $packetKey=''
        $written=[DateTime]::MinValue
        $nextSlot=0
        $endpointVerified=$true
        $nextHealthCheck=[DateTime]::MinValue
        while(!$owned.WaitForExit(0) -and !(Test-InlineLobbyCancelled)){
            $now=[DateTime]::UtcNow
            if($script:lobbyWitness.startup_stage -eq 'ready' -and $now -ge $nextHealthCheck){
                $nextHealthCheck=$now.AddSeconds(1)
                Assert-LobbyServerHealthy $owned (Get-LobbyStartupEvidence (Read-LobbyStartupLog $script:logPath $script:offset) $identity)
                $endpointVerified=Test-InlineEndpointHealth $owned $port ([ref]$missingEndpoints)
                if(!$endpointVerified){
                    Write-InlineLobbyState 'unresponsive' 'Cannot verify the private UDP endpoint. Commands are paused while Studio checks again.' $null $null
                    $packetKey=''
                }
            }
            if(!$endpointVerified){Start-Sleep -Milliseconds 125;continue}
            $devRequest=Read-InlineLobbyRequest 'dev-stop' @('stop')
            $devStart=Read-InlineLobbyRequest 'dev-start' @('start')
            $join=Read-InlineLobbyRequest 'join' @('join','primary','spectator','confirm','devtest')
            if($join -ceq 'devtest'){$devStart='start';$join=$null}
            if($devRequest){
                [void](Read-InlineLobbyRequest 'dev-camera' @())
                $devCamera=$null
                $devFailure=''
                $devJoinDetail=''
                $devStop=Request-InlineDevClose $identity
                $devStart=$null
            }
            if($devStart){
                $devStop=''
                $devFailure=''
                $devJoinDetail=''
                if($script:devSpectator.pid){
                    $existing=Get-Process -Id $script:devSpectator.pid -ErrorAction SilentlyContinue
                    try{
                        if(!$existing -or $existing.HasExited -or
                           $existing.StartTime.ToUniversalTime().ToFileTimeUtc() -ne $script:devSpectator.created){
                            $script:devSpectator=$null
                        }
                    }catch [System.InvalidOperationException]{$script:devSpectator=$null}
                    finally{if($existing){$existing.Dispose()}}
                }
                try{$devJoinDetail=Open-LobbyClient -Kind devtest}
                catch{
                    $devJoinDetail=$_.Exception.Message
                    if($script:devRunning){
                        $devJoinDetail+=" Join 127.0.0.1:$port in the ordinary client and choose T or CT to continue."
                    }
                    $devCamera=@{detail=$devJoinDetail}
                }
            }
            if($join -and !$script:joinRestart){
                $joinRevision++
                if($now -ge $joinAllowed -or ($join -eq 'confirm' -and $script:joinOffer)){
                    $joinAllowed=$now.AddSeconds(5)
                    $kind=if($join -eq 'join'){'auto'}else{$join}
                    try{
                        $feedback=Open-LobbyClient -Kind $kind
                        $joinDetail=if($feedback -is [string]){$feedback}elseif($kind -eq 'spectator'){'Sandboxie launch requested. Choose Spectate in the game.'}
                            else{'Client launch requested. Join T or CT. F9 toggles control of your player. H opens teammate orders.'}
                    }
                    catch{$joinDetail=$_.Exception.Message}
                }elseif(!$joinDetail){$joinDetail='A join was recently requested. Wait a few seconds before trying again.'}
            }
            if(![IO.File]::Exists($orderFile)){
                $slot=@('goal','aim')[$nextSlot]
                $choices=if($slot -ceq 'goal'){@('follow','hold','regroup','objective')}else{@('normal','precision')}
                $value=Read-InlineLobbyRequest $slot $choices
                $nextSlot=1-$nextSlot
                if($value){
                    Write-InlineLobbyFile $orderFile ($value+[Environment]::NewLine) -CreateOnly
                    $detail="Requested teammate order: $value. The actor status reports the applied goal."
                }
            }
            $link=Read-InlineLobbyRequest 'pilot-link' @('connected','disconnected')
            if($link){
                try{Write-InlineLobbyFile (Join-Path $script:lobbyAddonRoot 'pilot-link.txt') "$identity $link"}
                catch [IO.IOException]{$detail='Could not update your F9 connection. Check the player status and retry.'}
                catch [UnauthorizedAccessException]{$detail='Studio cannot write player connection settings in the owned server directory.'}
            }
            $playerRequest=Read-InlineLobbyRequest 'player' @()
            if($playerRequest){$selectedPlayer=Set-SelectedPlayerLink $playerRequest $script:lobbyAddonRoot $identity}
            $requested=Read-InlineLobbyRequest 'learning' @('off','observe','learn')
            if($requested){
                if($requested -cmatch '^([0-9a-f]{32}) (off|observe|learn)$'){
                    $learningRequestId=$matches[1]
                    $mode=$matches[2]
                }else{
                    $learningRequestId=[Guid]::NewGuid().ToString('N')
                    $mode=$requested
                }
                $learningRequest=Set-InlineLearningMode $mode $learningRequestId
            }
            $actor=Read-InlineActor $script:lobbyAddonRoot $identity
            try{$joinResult=Update-InlineLobbyJoin $actor $identity;if($joinResult){$joinDetail=$joinResult}}
            catch{$joinDetail='Could not finish joining the selected client. Check the game window and choose Join Studio server again.'}
            if($script:devRunning -and ($now-$devCameraRead).TotalSeconds -ge 0.8){
                $devCameraRead=$now
                $retryActor=Read-InlineLobbyRequest 'dev-camera' @([string]$actor.teammate_userid)
                $devCamera=Read-InlineDevState $actor $identity $retryActor
                if(!$devCamera){$devCamera=@{}}
                if(!$script:devSpectator -and !$devFailure -and $devCamera.player_pid -and $actor.host_team -cin 't','ct' -and
                    $actor.teammate_userid -and $actor.teammate_userid -cne '0'){
                    # The bot cannot be a spectator target before a verified ordinary player joins a team.
                    try{[void](Open-LobbyClient -Kind devtest -DevPlayer $devCamera)}
                    catch{$devFailure=$_.Exception.Message}
                }
                if($script:devSpectator -and !$devCamera.pid -and $now -gt $script:devSpectator.until -and !$script:devSpectator.timedOut){
                    [IO.File]::Delete($script:devSpectator.ticket)
                    $script:devSpectator.timedOut=$true
                }
                if($devCamera.pid){
                    $script:devSpectator.until=$now.AddSeconds(50)
                    $script:devSpectator.timedOut=$false
                }elseif($devFailure){
                    $devCamera.detail=$devFailure
                }elseif(!$devCamera.player_pid){
                    $devCamera.detail=if($devJoinDetail -and !$script:devSpectator){$devJoinDetail}
                        else{'Waiting for the ordinary client. Use Join Studio server or Copy join command, then choose T or CT.'}
                }elseif($actor.host_team -cnotin 't','ct'){
                    $devCamera.detail='Ordinary client verified. Choose T or CT in that window.'
                }elseif(!$actor.teammate_userid -or $actor.teammate_userid -ceq '0'){
                    $devCamera.detail='Waiting for the local match to create the ReflexCore teammate.'
                }elseif(!$script:devSpectator){
                    $devCamera.detail='Waiting to verify the ordinary player before opening Sandboxie.'
                }elseif($script:devSpectator.timedOut){
                    $devCamera.detail=if($devCamera.retry_actor){'The spectator is connected. Use Retry spectator camera to select ReflexCore again.'}
                        else{'Waiting for the configured Sandboxie spectator to reconnect to this server.'}
                }else{
                    $devCamera.detail='Sandboxie launched. Waiting for its ReflexCore camera.'
                }
            }
            $key=ConvertTo-Json -InputObject @($detail,$joinDetail,$joinRevision,$actor,$learningRequest,$learningRequestId,$selectedPlayer,$devCamera,$devStop) -Compress -Depth 3
            if($key -cne $packetKey -or ($now-$written).TotalSeconds -ge 1){
                Write-InlineLobbyState 'running' $detail $actor $script:lobbyWitness
                $packetKey=$key
                $written=$now
            }
            Start-Sleep -Milliseconds 125
        }
        if(Test-InlineLobbyCancelled){$state='stopped';$detail='Owned lobby stopped.'}
        else{
            if($script:lobbyWitness.startup_stage -eq 'ready'){
                Assert-LobbyServerHealthy $owned (Get-LobbyStartupEvidence (Read-LobbyStartupLog $script:logPath $script:offset) $identity)
            }
            $detail='The owned server exited.'
        }
    }catch{
        if(!$_.Exception.Data.Contains('LobbyCleanupUnconfirmed') -and (Test-InlineLobbyCancelled)){
            $state='stopped';$detail='Lobby startup cancelled.'
        }
        else{
            $detail=$_.Exception.Message
            if($_.Exception.Data['LobbyDiagnosticId'] -ceq 'filesystem_mount_assertion'){
                $diagnosticId='filesystem_mount_assertion'
            }
        }
    }finally{
        try{
            $serverReleased=$true
            if($owned){
                try{
                    Stop-LobbyServer $owned $port
                }
                catch{
                    $serverReleased=$false
                    if($state -ceq 'stopped'){$detail='Stop requested.'}
                    $state='failed'
                    $detail+=' Owned HLDS cleanup is unconfirmed.'
                }
                finally{$owned.Dispose()}
            }
            if($script:lobbyIsolation){
                try{Close-Cs16SandboxServer $script:lobbyIsolation}
                catch{
                    $serverReleased=$false
                    if($state -ceq 'stopped'){$detail='Stop requested.'}
                    $state='failed'
                    $detail+=" Isolated HLDS cleanup is unconfirmed. $($_.Exception.Message)"
                }finally{
                    if($script:lobbyIsolation.broker){$script:lobbyIsolation.broker.Dispose()}
                }
            }
            if($OwnerMatchT -and $serverReleased -and ($owned -or $script:lobbyIsolation)){
                try{Remove-Cs16OwnerMatch $inlineSession}
                catch{$state='failed';$detail+=" The private match files could not be retired. $($_.Exception.Message)"}
            }
            if($script:joinRestart){$script:joinRestart.process.Dispose();$script:joinRestart=$null}
            if($script:devSpectator){
                try{[IO.File]::Delete($script:devSpectator.ticket)}
                catch{$detail+=' The spectator ticket could not be removed.'}
                finally{$script:devSpectator=$null}
            }
            $devCamera=$null
            foreach($target in $script:quickJoinTargets.Values){
                try{Clear-LobbyQuickJoinTarget $target}catch{$detail+=' Quick join could not be reset. Check the game configuration.'}
            }
            $detail=($detail -replace '[\x00-\x1f]',' ').Trim()
            Write-InlineLobbyState $state $detail.Substring(0,[Math]::Min(240,$detail.Length)) $null $script:lobbyWitness
        }finally{
            if($profileGate){if($profileOwned){$profileGate.ReleaseMutex()};$profileGate.Dispose()}
            if($first){$instance.ReleaseMutex()}
            $instance.Dispose()
        }
    }
}
