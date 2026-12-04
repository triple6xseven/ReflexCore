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
        $limit=if($Name -ceq 'learning'){40}else{32}
        if(!($item.Attributes -band [IO.FileAttributes]::ReparsePoint) -and $item.Length -le $limit){
            $value=[IO.File]::ReadAllText($taken).Trim()
            if($Allowed -ccontains $value){return $value}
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
                   $line -cmatch '^(pilot_userid|pilot_life|pilot_applied|host_userid|host_life|host_port|practice_targets|teammate_userid)=([0-9]{1,10})$' -or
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
    if($owners.Count -eq 1 -and $owners[0] -eq $ClientProcess.Id -and !$ClientProcess.HasExited){return $userId}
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
        state=$State;detail=$Detail;failure=$failure;port=[int]$port;actor=$Actor;server=$Witness;learning_request=$learningRequest;learning_request_id=$learningRequestId
        join_offer=$(if($script:joinOffer -and $script:joinOffer.until -gt [DateTime]::UtcNow){'confirm'}else{''})}
    Write-InlineLobbyFile (Join-Path $inlineSession 'status.json') ($packet | ConvertTo-Json -Compress -Depth 4)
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
    $failure=$null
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
    $script:lanAddress=$null
    $script:port=27164
    $first=$false
    $instance=[Threading.Mutex]::new($true,'Local\ReflexCoreTeamPlay',[ref]$first)
    try{
        if(!$first){$detail='A local lobby already owns the server.';return}
        $configPath=Join-Path $root 'data/settings/cs16-practice.json'
        if(![IO.File]::Exists($configPath)){throw 'This installation has no configured CS server. Restore the owned server configuration or use My player for New Game.'}
        $settings=Get-Content -LiteralPath $configPath -Raw | ConvertFrom-Json
        if($null -ne $settings.lobby_port){
            if($settings.lobby_port -isnot [int] -or $settings.lobby_port -lt 1024 -or $settings.lobby_port -gt 65533){
                throw 'Invalid private lobby port.'
            }
            $script:port=$settings.lobby_port
        }
        if($ShowLan){
            try{
                $script:lanAddress=Get-LobbyLanAddress
                $script:port=27015..27019 | Where-Object {!(Get-NetUDPEndpoint -LocalPort $_ -ErrorAction SilentlyContinue)} | Select-Object -First 1
                if(!$script:port){throw 'All supported LAN ports are busy.'}
            }catch{$failure='lan_unavailable';throw}
        }
        Write-InlineLobbyState 'starting' 'Preparing the owned local lobby.' $null $null
        $owned=Start-Lobby
        $ready=[DateTime]::UtcNow
        $joinAllowed=$ready
        $detail=if($ShowLan){"In CS 1.6, open Find Servers, select LAN and refresh."}else{"Private on this PC. Choose Join Studio server to play."}
        $identity=Split-Path $inlineSession -Leaf
        $orderFile=Join-Path $script:lobbyAddonRoot 'order.txt'
        $packetKey=''
        $written=[DateTime]::MinValue
        $nextSlot=0
        while(!$owned.HasExited -and !(Test-InlineLobbyCancelled)){
            $now=[DateTime]::UtcNow
            $join=Read-InlineLobbyRequest 'join' @('join','primary','spectator','confirm')
            if($join){
                if($now -ge $joinAllowed -or ($join -eq 'confirm' -and $script:joinOffer)){
                    $joinAllowed=$now.AddSeconds(5)
                    $kind=if($join -eq 'join'){'auto'}else{$join}
                    try{
                        $feedback=Open-LobbyClient -Kind $kind
                        $detail=if($feedback -is [string]){$feedback}elseif($kind -eq 'spectator'){'Sandboxie launch requested. Choose Spectate in the game.'}
                            else{'Client launch requested. Join T or CT. F9 toggles control of your player. H opens teammate orders.'}
                    }
                    catch{$detail=$_.Exception.Message}
                }else{$detail='A client request was just sent. Check the game window or try again in a few seconds.'}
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
            $key=ConvertTo-Json -InputObject @($detail,$actor,$learningRequest,$learningRequestId) -Compress -Depth 3
            if($key -cne $packetKey -or ($now-$written).TotalSeconds -ge 1){
                Write-InlineLobbyState 'running' $detail $actor $script:lobbyWitness
                $packetKey=$key
                $written=$now
            }
            Start-Sleep -Milliseconds 125
        }
        if(Test-InlineLobbyCancelled){$state='stopped';$detail='Owned lobby stopped.'}
        else{$detail='The owned server exited.'}
    }catch{
        if(Test-InlineLobbyCancelled){$state='stopped';$detail='Lobby startup cancelled.'}
        else{$detail=$_.Exception.Message}
    }finally{
        try{
            if($owned){
                try{if(!$owned.HasExited){$owned.Kill();if(!$owned.WaitForExit(3000)){throw 'Server exit is unconfirmed.'}}}
                catch{$state='failed';$detail=$_.Exception.Message}
                finally{$owned.Dispose()}
            }
            $detail=($detail -replace '[\x00-\x1f]',' ').Trim()
            Write-InlineLobbyState $state $detail.Substring(0,[Math]::Min(240,$detail.Length)) $null $script:lobbyWitness
        }finally{
            if($first){$instance.ReleaseMutex()}
            $instance.Dispose()
        }
    }
}
