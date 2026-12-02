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

function Read-InlineLobbyRequest([string]$Name,[string[]]$Allowed){
    $path=Join-Path $inlineSession ($Name+'.request')
    if(![IO.File]::Exists($path)){return $null}
    $taken=Join-Path $inlineSession ('.taken-'+[guid]::NewGuid().ToString('N'))
    try{
        [IO.File]::Move($path,$taken)
        if((Get-Item -LiteralPath $taken).Length -le 32){
            $value=[IO.File]::ReadAllText($taken).Trim()
            if($Allowed -ccontains $value){return $value}
        }
        return $null
    }catch [IO.IOException]{return $null}
    finally{if([IO.File]::Exists($taken)){[IO.File]::Delete($taken)}}
}

function Read-InlineActor([string]$Addons){
    $path=Join-Path $Addons 'status.txt'
    try{
        $item=Get-Item -LiteralPath $path -ErrorAction Stop
        if($item.Length -gt 1024 -or $item.LastWriteTimeUtc -lt [DateTime]::UtcNow.AddSeconds(-4)){return $null}
        $snapshot=@{}
        foreach($line in [IO.File]::ReadLines($path)){
            if($line -cmatch '^((?:schema|version|goal|aim|reason|team|round|life|bomb|last))=([a-z0-9._-]{1,48})$'){
                $snapshot[$matches[1]]=$matches[2]
            }
        }
        if($snapshot.schema -ceq 'reflexcore.cs16.actor.v1'){return $snapshot}
    }catch [IO.IOException]{}catch [System.Management.Automation.ItemNotFoundException]{}
    return $null
}

function Write-InlineLobbyState([string]$State,[string]$Detail,$Actor,$Witness){
    $packet=@{schema='reflexcore.cs16.lobby-status.v1';session=(Split-Path $inlineSession -Leaf)
        state=$State;detail=$Detail;port=[int]$port;actor=$Actor;server=$Witness}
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
        Write-InlineLobbyState 'starting' 'Preparing the owned local lobby.' $null $null
        if($AllowLan){
            $script:lanAddress=Get-NetIPConfiguration | Where-Object {$_.NetAdapter.Status -eq 'Up'} |
                Sort-Object @{Expression={[bool]$_.IPv4DefaultGateway};Descending=$true},InterfaceIndex |
                ForEach-Object {$_.IPv4Address.IPAddress} |
                Where-Object {$_ -match '^(10\.|192\.168\.|172\.(1[6-9]|2[0-9]|3[01])\.)'} | Select-Object -First 1
            if(!$lanAddress){throw 'No private IPv4 network found.'}
            $script:port=27015..27019 | Where-Object {!(Get-NetUDPEndpoint -LocalPort $_ -ErrorAction SilentlyContinue)} | Select-Object -First 1
            if(!$port){throw 'All LAN game ports are busy.'}
        }
        $owned=Start-Lobby
        $ready=[DateTime]::UtcNow
        $joinAllowed=$ready
        $detail="Lobby running. Connect to 127.0.0.1:$port and press H for teammate orders."
        if($AllowLan){$detail="Lobby running on private LAN. Open Find Servers > LAN and refresh."}
        $orderFile=Join-Path $script:lobbyAddonRoot 'order.txt'
        $packetKey=''
        $written=[DateTime]::MinValue
        $nextSlot=0
        while(!$owned.HasExited -and !(Test-InlineLobbyCancelled)){
            $now=[DateTime]::UtcNow
            if(Read-InlineLobbyRequest 'join' @('join')){
                if($now -ge $joinAllowed){
                    $joinAllowed=$now.AddSeconds(5)
                    try{Open-LobbyClient;$detail='Client launch requested. Join a team or choose Spectate.'}
                    catch{$detail=$_.Exception.Message}
                }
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
            $actor=Read-InlineActor $script:lobbyAddonRoot
            $key=ConvertTo-Json -InputObject @($detail,$actor) -Compress -Depth 3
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
