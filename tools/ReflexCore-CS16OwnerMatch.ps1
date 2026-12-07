# Windows PowerShell 5.1. Loaded by the owned Studio lobby worker.
function Get-Cs16OwnerMatchPath([string]$Session) {
    $parent=[IO.Path]::GetFullPath((Join-Path $env:LOCALAPPDATA 'ReflexCore/runtime/cs16-lobby'))
    $sessionPath=[IO.Path]::GetFullPath($Session)
    Assert-LobbyClientPath $sessionPath
    if((Split-Path $sessionPath -Parent) -ine $parent -or
       (Split-Path $sessionPath -Leaf) -cnotmatch '^[a-f0-9]{32}$' -or
       ![IO.Directory]::Exists($sessionPath)){
        throw 'Invalid Studio owner-match session.'
    }
    Join-Path $sessionPath 'owner-server'
}

function Test-Cs16OwnerMatchAsset([string]$Relative) {
    # Only stock server assets and the pinned loaders are used in this profile.
    if($Relative -match '(^|/)(logs|downloads?|save)(/|$)' -or
       $Relative -match '(?i)\.(cfg|log|sav|dem|rc|bat|cmd|ps1|lnk|url)$'){
        return $false
    }
    if($Relative -notlike 'cstrike/addons/*'){return $true}
    if($Relative -cin 'cstrike/addons/amxmodx/configs/core.ini','cstrike/addons/amxmodx/configs/modules.ini',
                      'cstrike/addons/metamod/dlls/metamod.dll'){return $true}
    if($Relative -like 'cstrike/addons/amxmodx/plugins/*'){return $false}
    $Relative -match '^cstrike/addons/amxmodx/(dlls|modules|data)/'
}

function New-Cs16OwnerMatchConfig([string]$SessionId,[int]$PerTeam) {
    if($SessionId -cnotmatch '^[a-f0-9]{32}$' -or $PerTeam -notin 1,2){
        throw 'Invalid Reflex match preset.'
    }
    'hostname "ReflexCore | Private match"'
    'sv_lan 1'
    'mp_autoteambalance 0'
    'mp_limitteams 0'
    'allow_spectators 1'
    'log on'
    'meta list'
    'amxx plugins'
    "echo REFLEX_OWNER_CONFIG_$SessionId"
}

function New-Cs16OwnerMatchRosterCommand([string]$SessionId,[int]$PerTeam) {
    if($SessionId -cnotmatch '^[a-f0-9]{32}$' -or $PerTeam -notin 1,2){
        throw 'Invalid Reflex match preset.'
    }
    "echo REFLEX_OWNER_ADMISSION_$SessionId"
    'rc_reflex_owner_bots enable'
    for($i=0;$i -lt $PerTeam;$i++){
        'rc_reflex_owner_bots add_t'
        'rc_reflex_owner_bots add_ct'
    }
    'sv_restart 1'
    "echo REFLEX_OWNER_RESTART_$SessionId"
}

function New-Cs16OwnerMatchStatusCommand([string]$SessionId) {
    if($SessionId -cnotmatch '^[a-f0-9]{32}$'){throw 'Invalid Reflex match session.'}
    "echo REFLEX_OWNER_ROSTER_$SessionId"
    'rc_reflex_owner_bots status'
    "echo REFLEX_OWNER_STATUS_$SessionId"
}

function Read-Cs16OwnerMatchProgress([string]$Recent,[string]$SessionId,[int]$PerTeam) {
    $result=[pscustomobject]@{engine_ready=$false;round_ready=$false;roster=$null}
    if($SessionId -cnotmatch '^[a-f0-9]{32}$' -or $PerTeam -notin 1,2){return}
    $config=[regex]::Matches($Recent,"(?m)^REFLEX_OWNER_CONFIG_$SessionId[ \t]*\r?$")
    if($config.Count -ne 1){return $result}
    $boot=$Recent.Substring(0,$config[0].Index)
    if($Recent -notmatch '(?im)^\s*\[\s*\d+\]\s+\d+\s+ReflexCore Owner Bots\s+[^\r\n]+\s+running\s*$' -or
       $Recent -match '(?im)^\s*\[\s*\d+\]\s+\d+\s+ReflexCore Local Lobby\s+' -or
       $boot -notmatch '(?im)-{4,} Mapchange to de_dust2 -{4,}'){
        return $result
    }
    $afterConfig=$Recent.Substring($config[0].Index+$config[0].Length)
    if($afterConfig -notmatch '(?im)^\s*VAC secure mode disabled\.'){return $result}
    $result.engine_ready=$true
    $admission=[regex]::Matches($afterConfig,"(?ms)^REFLEX_OWNER_ADMISSION_$SessionId[ \t]*\r?\n(.*?)^REFLEX_OWNER_RESTART_$SessionId[ \t]*\r?\n")
    if($admission.Count -ne 1){return $result}
    $admitted=[regex]::Matches($admission[0].Groups[1].Value,
        '(?m)^\[ReflexCore\] The server admitted the owned Reflex bot\.[ \t]*\r?$')
    if($admitted.Count -ne 2*$PerTeam){return $result}
    $afterRestart=$afterConfig.Substring($admission[0].Index+$admission[0].Length)
    $status=[regex]::Matches($afterRestart,"(?ms)^REFLEX_OWNER_ROSTER_$SessionId[ \t]*\r?\n(.*?)^REFLEX_OWNER_STATUS_$SessionId[ \t]*\r?\n")
    $roundTrace=if($status.Count){$afterRestart.Substring(0,$status[0].Index)}else{$afterRestart}
    if($roundTrace -notmatch '(?m)^L [^\r\n]*: World triggered "Round_Start"'){return $result}
    $result.round_ready=$true
    if($status.Count -ne 1){return $result}

    $body=$status[0].Groups[1].Value
    $pattern='(?m)^Reflex roster slot=([1-8]) userid=([1-9]\d{0,7}) life=([1-9]\d{0,7}) team=([12])\r?$'
    $lines=[regex]::Matches($body,$pattern)
    if($lines.Count -ne 2*$PerTeam -or
       [regex]::Matches($body,'(?m)^Reflex roster ').Count -ne $lines.Count){return $result}
    $roster=@(foreach($row in $lines){
        [pscustomobject]@{
            slot=[int]$row.Groups[1].Value; userid=[int]$row.Groups[2].Value
            life=[int]$row.Groups[3].Value; team=[int]$row.Groups[4].Value
        }
    })
    if(@($roster | Group-Object slot | Where-Object Count -ne 1).Count -or
       @($roster | Group-Object userid | Where-Object Count -ne 1).Count -or
       @($roster | Where-Object team -eq 1).Count -ne $PerTeam -or
       @($roster | Where-Object team -eq 2).Count -ne $PerTeam){
        return $result
    }
    $result.roster=$roster
    $result
}

function Initialize-Cs16OwnerMatch([string]$StudioRoot,[string]$Session,[int]$PerTeam) {
    $sessionId=Split-Path $Session -Leaf
    $commands=New-Cs16OwnerMatchConfig $sessionId $PerTeam
    $destination=Get-Cs16OwnerMatchPath $Session
    if(Test-Path -LiteralPath $destination){throw 'The Studio owner-match session already has a server directory.'}
    if(Test-InlineLobbyCancelled){throw 'Match startup cancelled.'}
    $profile=Get-Cs16IntegrationProfile $StudioRoot
    if(!$profile){throw 'Install CS 1.6 Integration before starting a Reflex match.'}
    $source=Join-Path $profile.Slot 'server'
    $ownership=Join-Path $profile.Slot 'ownership.json'
    Assert-Cs16IntegrationHash $ownership $profile.Record.ownership_sha256
    $inventory=Read-Cs16IntegrationJson $ownership 4194304
    $upstream=Read-Cs16IntegrationJson (Join-Path $StudioRoot 'packaging/cs16/upstream.json')
    $pins=$upstream.owner_bots
    $qualified=$pins.four_actor_package
    if($qualified.source -cnotmatch '^[a-f0-9]{40}$' -or $qualified.module_sha256 -cnotmatch '^[a-f0-9]{64}$' -or
       @($pins.route_sha256).Count -ne 4){throw 'The qualified four-actor Reflex package lock is unavailable.'}
    $package=Join-Path $env:LOCALAPPDATA 'ReflexCore/packages/CS16 Owner Bots (2v2)'
    $module=Join-Path $package 'reflexcore_owner_bots.amxx'
    Assert-Cs16IntegrationHash $module $qualified.module_sha256
    for($i=0;$i -lt 4;$i++){Assert-Cs16IntegrationHash (Join-Path $package "route$i.txt") $pins.route_sha256[$i]}
    $plan=(& (Join-Path $StudioRoot 'tools/Get-CS16ServerPlan.ps1') -ServerFolder $source) | ConvertFrom-Json
    if($plan.state -cne 'pinned-files-verified'){throw 'This practice slot lacks the qualified stock Windows HLDS files.'}

    # Copy only installed assets with sealed bytes. Never reuse runtime cfg, logs,
    # client files or add-ons registered for the ordinary practice server.
    $files=@(foreach($property in $inventory.PSObject.Properties){
        if($property.Name -clike 'server/*'){
            $relative=$property.Name.Substring('server/'.Length)
            if(Test-Cs16OwnerMatchAsset $relative){
                $path=Get-Cs16IntegrationChild $source $relative
                [pscustomobject]@{path=$path;relative=$relative;digest=$property.Value;length=([IO.FileInfo]::new($path)).Length}
            }
        }
    })
    $required=($files | Measure-Object -Property length -Sum).Sum
    $drive=[IO.DriveInfo]::new([IO.Path]::GetPathRoot($destination))
    if(!$required -or $drive.AvailableFreeSpace -lt $required+192MB){
        throw 'There is not enough local disk space to prepare the separate Reflex match.'
    }
    Assert-LobbyClientPath $destination
    [void][IO.Directory]::CreateDirectory($destination)
    $success=$false
    try {
        $index=0
        foreach($file in $files){
            if($index++ % 32 -eq 0 -and (Test-InlineLobbyCancelled)){throw 'Match startup cancelled.'}
            $target=Get-Cs16IntegrationChild $destination $file.relative
            [void][IO.Directory]::CreateDirectory((Split-Path $target -Parent))
            [IO.File]::Copy($file.path,$target,$false)
            Assert-Cs16IntegrationHash $target $file.digest
        }
        Assert-Cs16IntegrationHash $ownership $profile.Record.ownership_sha256
        if(Test-InlineLobbyCancelled){throw 'Match startup cancelled.'}
        $game=Join-Path $destination 'cstrike'
        $liblist=Get-Cs16IntegrationChild $game 'liblist.gam'
        $liblistText=[IO.File]::ReadAllText($liblist)
        $dll='(?im)^[ \t]*gamedll[ \t]+"dlls[\\/]mp\.dll"[ \t]*\r?$'
        if([regex]::Matches($liblistText,$dll).Count -ne 1){throw 'The stock match GameDLL entry could not be verified.'}
        $utf8=[Text.UTF8Encoding]::new($false)
        [IO.File]::WriteAllText($liblist,[regex]::Replace($liblistText,$dll,'gamedll "addons\metamod\dlls\metamod.dll"'),$utf8)
        [IO.File]::WriteAllText((Get-Cs16IntegrationChild $game 'addons/metamod/plugins.ini'),
            "win32 addons/amxmodx/dlls/amxmodx_mm.dll" + [Environment]::NewLine,$utf8)
        [IO.File]::WriteAllText((Get-Cs16IntegrationChild $game 'addons/amxmodx/configs/plugins.ini'),
            "; Studio owner match uses a separate owner registration." + [Environment]::NewLine,$utf8)
        [IO.File]::WriteAllLines((Get-Cs16IntegrationChild $game 'rc_owner_match.cfg'),[string[]]$commands,$utf8)
        $rosterConfig=Get-Cs16IntegrationChild $game 'rc_owner_match_roster.cfg'
        $statusConfig=Get-Cs16IntegrationChild $game 'rc_owner_match_status.cfg'
        [IO.File]::WriteAllLines($rosterConfig,[string[]]@(New-Cs16OwnerMatchRosterCommand $sessionId $PerTeam),$utf8)
        [IO.File]::WriteAllLines($statusConfig,[string[]]@(New-Cs16OwnerMatchStatusCommand $sessionId),$utf8)
        $rosterConfigSha=(Get-FileHash -LiteralPath $rosterConfig).Hash
        $statusConfigSha=(Get-FileHash -LiteralPath $statusConfig).Hash
        $installer=Join-Path $StudioRoot 'tools/Set-CS16OwnerBots.ps1'
        $result=(& $installer -ServerFolder $destination -Module $module -RoutesFolder $package -Action Install -ConfirmServerOwner) | ConvertFrom-Json
        if($result.state -cne 'files-verified' -or $result.source -cne $qualified.source){
            throw 'The verified four-actor Reflex package was not installed in the match profile.'
        }
        if(Test-InlineLobbyCancelled){throw 'Match startup cancelled.'}
        $clientStockCompatible=$false
        if($profile.Settings.client_exe){
            try{
                $clientStock=(Get-Cs16IntegrationClientMap $profile.Settings.client_exe $upstream.valve.'cstrike/maps/de_dust2.bsp')
                $clientStockCompatible=$clientStock -ceq 'de_dust2'
            }catch{}
        }
        $installed=Join-Path $game 'addons/amxmodx/plugins/reflexcore_owner_bots.amxx'
        $exe=Join-Path $destination 'hlds.exe'
        $map='de_dust2'
        $success=$true
        [pscustomobject]@{directory=$destination;exe=$exe;plugin=$installed;pluginSha=$qualified.module_sha256
            map=$map;mapSha=$upstream.valve.'cstrike/maps/de_dust2.bsp';clientStockCompatible=$clientStockCompatible
            rosterConfig=$rosterConfig;rosterConfigSha=$rosterConfigSha
            statusConfig=$statusConfig;statusConfigSha=$statusConfigSha}
    }finally{
        if(!$success){Remove-Cs16OwnerMatch $Session}
    }
}

function Remove-Cs16OwnerMatch([string]$Session) {
    $directory=Get-Cs16OwnerMatchPath $Session
    if(![IO.Directory]::Exists($directory)){return}
    # Caller must have confirmed the launched process and its UDP port stopped.
    $image=Join-Path $directory 'hlds.exe'
    foreach($process in @(Get-Process hlds -ErrorAction SilentlyContinue)){
        try {
            if(!$process.HasExited -and (!$process.Path -or $process.Path -ieq $image)){
                throw 'The Reflex match ownership is not yet released.'
            }
        }finally{$process.Dispose()}
    }
    # PowerShell 5.1 must not traverse a junction installed after staging.
    $pending=[Collections.Generic.Stack[string]]::new()
    $pending.Push($directory)
    while($pending.Count){
        foreach($entry in [IO.Directory]::EnumerateFileSystemEntries($pending.Pop())){
            $attributes=[IO.File]::GetAttributes($entry)
            if($attributes -band [IO.FileAttributes]::ReparsePoint){
                throw 'A linked file prevents automatic cleanup of the Reflex match profile.'
            }
            if($attributes -band [IO.FileAttributes]::Directory){$pending.Push($entry)}
        }
    }
    Assert-LobbyClientPath $directory
    [IO.Directory]::Delete($directory,$true)
}


function Start-Cs16OwnerMatch([string]$StudioRoot,[string]$Session,[int]$PerTeam,[int]$MatchPort=27164) {
    $bind='127.0.0.1'
    if($MatchPort -lt 1024 -or $MatchPort -gt 65533){throw 'Invalid private match port.'}
    if(Get-NetUDPEndpoint -LocalPort $matchPort -ErrorAction SilentlyContinue){throw 'The local match port is already in use.'}
    $match=Initialize-Cs16OwnerMatch $StudioRoot $Session $PerTeam
    $sessionId=Split-Path $Session -Leaf
    $script:logPath=Join-Path $match.directory 'qconsole.log'
    $script:offset=0
    $process=$null
    try {
        if(!('ReflexCore.CS16.OwnerConsole' -as [type])){
            Add-Type -LiteralPath (Join-Path $StudioRoot 'tools/CS16OwnerConsole.cs')
        }
        [ReflexCore.CS16.OwnerConsole]::ReleasePrivateWorkerConsole()
        if(Test-InlineLobbyCancelled){throw 'Match startup cancelled.'}
        $arguments="-console -game cstrike -nomaster -insecure -condebug +ip $bind +sv_lan 1 -port $matchPort +maxplayers 8 +servercfgfile rc_owner_match.cfg +map $($match.map)"
        $priorApp=$env:SteamAppId
        $priorGame=$env:SteamGameId
        try{
            $env:SteamAppId='10'
            $env:SteamGameId='10'
            $process=Start-Process -FilePath $match.exe -ArgumentList $arguments -WorkingDirectory $match.directory -WindowStyle Hidden -PassThru
        }finally{
            $env:SteamAppId=$priorApp
            $env:SteamGameId=$priorGame
        }
        if(!$process){throw 'The owned Reflex match server could not start.'}
        [void]$process.Handle
        $clock=[Diagnostics.Stopwatch]::StartNew()
        $engineSince=$null
        $readySince=$null
        $rosterSubmitted=$false
        $statusSubmitted=$false
        while($clock.Elapsed.TotalSeconds -lt 40){
            if(Test-InlineLobbyCancelled){throw 'Match startup cancelled.'}
            $recent=Read-LobbyStartupLog $script:logPath $script:offset
            Assert-LobbyServerHealthy $process (Get-LobbyStartupEvidence $recent $sessionId) -Starting -ClientPath ''
            $observed=Read-Cs16OwnerMatchProgress $recent $sessionId $PerTeam
            $bound=$observed.engine_ready -and [bool](Get-NetUDPEndpoint -LocalAddress $bind -LocalPort $matchPort -OwningProcess $process.Id -ErrorAction SilentlyContinue)
            if($bound){
                if($null -eq $engineSince){$engineSince=$clock.Elapsed.TotalSeconds}
                if(!$rosterSubmitted -and $clock.Elapsed.TotalSeconds-$engineSince -ge 1){
                    Assert-Cs16IntegrationHash $match.rosterConfig $match.rosterConfigSha
                    if(Test-InlineLobbyCancelled){throw 'Match startup cancelled.'}
                    [ReflexCore.CS16.OwnerConsole]::RunMatchConfig($process,$false)
                    $rosterSubmitted=$true
                }
                if($rosterSubmitted -and !$statusSubmitted -and $observed.round_ready){
                    Assert-Cs16IntegrationHash $match.statusConfig $match.statusConfigSha
                    if(Test-InlineLobbyCancelled){throw 'Match startup cancelled.'}
                    [ReflexCore.CS16.OwnerConsole]::RunMatchConfig($process,$true)
                    $statusSubmitted=$true
                }
            }else{$engineSince=$null}
            if($bound -and $statusSubmitted -and $observed.roster){
                if($null -eq $readySince){$readySince=$clock.Elapsed.TotalSeconds}
                if($clock.Elapsed.TotalSeconds-$readySince -ge 1){
                    Assert-Cs16IntegrationHash $match.plugin $match.pluginSha
                    $teamT=@($observed.roster | Where-Object team -eq 1).Count
                    $teamCT=@($observed.roster | Where-Object team -eq 2).Count
                    $script:lobbyWitness=@{mode='owner-match';plugin_sha256=$match.pluginSha;map_sha256=$match.mapSha
                        server_pid=$process.Id;server_created=$process.StartTime.ToUniversalTime().ToFileTimeUtc()
                        endpoint="$($bind):$matchPort";startup_stage='ready';roster=$observed.roster
                        roster_t=$teamT;roster_ct=$teamCT;client_stock_compatible=$match.clientStockCompatible}
                    return $process
                }
            }else{$readySince=$null}
            Start-Sleep -Milliseconds 200
        }
        $failure=[InvalidOperationException]::new('HLDS did not confirm the requested Reflex roster and a live round within 40 seconds.')
        # Retain exact startup milestones before the owned profile is removed.
        $failure.Data['OwnerMatchStartup']=[ordered]@{
            map=($recent -match '(?im)-{4,} Mapchange to de_dust2 -{4,}')
            plugin=($recent -match '(?im)^\s*\[\s*\d+\]\s+\d+\s+ReflexCore Owner Bots\s+[^\r\n]+\s+running\s*$')
            config=$recent.Contains("REFLEX_OWNER_CONFIG_$sessionId")
            roster_submitted=$rosterSubmitted
            status_submitted=$statusSubmitted
            routes_refused=$recent.Contains('Owner bots require the prepared Dust II routes.')
            owner_command_unknown=($recent -match '(?im)^Unknown command "?rc_reflex_owner_bots"?\s*$')
            owner_admissions=[regex]::Matches($recent,'(?im)^\[ReflexCore\] The server admitted the owned Reflex bot\.[ \t]*\r?$').Count
            roster_rows=[regex]::Matches($recent,'(?m)^Reflex roster ').Count
            insecure_engine=($recent -match '(?im)^\s*VAC secure mode disabled\.')
            round=($recent -match '(?m)^L [^\r\n]*: World triggered "Round_Start"')
            owned_endpoint=[bool](Get-NetUDPEndpoint -LocalAddress $bind -LocalPort $matchPort -OwningProcess $process.Id -ErrorAction SilentlyContinue)
        }
        throw $failure
    }catch{
        $failure=$_
        try{
            if($process){Stop-LobbyServer $process $matchPort}
            Remove-Cs16OwnerMatch $Session
        }catch{
            $cleanup=[InvalidOperationException]::new("$($failure.Exception.Message) Owned HLDS cleanup is unconfirmed.",$_.Exception)
            $cleanup.Data['LobbyCleanupUnconfirmed']=$true
            throw $cleanup
        }finally{if($process){$process.Dispose()}}
        throw $failure
    }
}
