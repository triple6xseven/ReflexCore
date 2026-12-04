#requires -Version 5.1
[CmdletBinding()]
param([switch]$UiSmoke,[switch]$Probe,[switch]$ProbeRound,[switch]$ProbeNormalRound,[switch]$ProbeClient,[switch]$ProbeVision,[switch]$InstallKeys,[string]$Client,
    [string]$ServiceRoot,[int]$OwnerProcessId,[long]$OwnerCreationFileTime,[switch]$ShowLan)
$ErrorActionPreference='Stop'
Import-Module (Join-Path $PSHOME 'Modules/Microsoft.PowerShell.Utility/Microsoft.PowerShell.Utility.psd1') -ErrorAction Stop
$root=Split-Path $PSScriptRoot -Parent
$assets=Join-Path $root 'games/cs16-practice'
$private=Join-Path $env:LOCALAPPDATA 'ReflexCore'
$second=Join-Path $private 'CS16ReplayClient/hl.exe'
$port=27164
if ($ProbeVision) { $ProbeClient = $true }
if ($ProbeNormalRound -and ($ProbeRound -or $ProbeClient -or $Probe -or $UiSmoke -or $InstallKeys -or $ServiceRoot)) {
    throw 'Choose the normal round probe by itself.'
}
function Assert-LobbyClientPath([string]$Path){
    $part=[IO.Path]::GetFullPath($Path)
    if($part.StartsWith('\\')){throw 'Choose an ordinary local CS installation.'}
    while($part){
        $entry=Get-Item -LiteralPath $part -Force -ErrorAction SilentlyContinue
        if($entry -and ($entry.Attributes -band [IO.FileAttributes]::ReparsePoint)){
            throw 'Choose a client installation without linked configuration files or folders.'
        }
        $part=[IO.Path]::GetDirectoryName($part)
    }
}
function Save-LobbyConfig([string]$Path){
    Assert-LobbyClientPath $Path
    if(![IO.File]::Exists($Path)){return}
    if((Get-Item -LiteralPath $Path).Length -gt 1MB){throw 'The client configuration is too large to back up.'}
    $hash=(Get-FileHash -LiteralPath $Path).Hash
    $backup="$Path.reflex-$hash.bak"
    Assert-LobbyClientPath $backup
    if(![IO.File]::Exists($backup)){[IO.File]::Copy($Path,$backup,$false)}
    if((Get-FileHash -LiteralPath $backup).Hash -cne $hash){throw 'The saved client backup differs. Configuration update stopped.'}
    return $hash
}
function Write-LobbyConfig([string]$Path,[byte[]]$Bytes,[string]$Expected){
    Assert-LobbyClientPath $Path
    $temp=$Path+'.'+[guid]::NewGuid().ToString('N')+'.tmp'
    try{
        [IO.File]::WriteAllBytes($temp,$Bytes)
        $old=if([IO.File]::Exists($Path)){(Get-FileHash -LiteralPath $Path).Hash}else{'absent'}
        if($Expected -and $old -ine $Expected){throw 'Client settings changed during key setup. Retry when the game is idle.'}
        if($old -ceq (Get-FileHash -LiteralPath $temp).Hash){return}
        if($old -ceq 'absent'){[IO.File]::Move($temp,$Path);return}
        if((Save-LobbyConfig $Path) -cne $old){throw 'The client configuration changed during backup.'}
        if((Get-FileHash -LiteralPath $Path).Hash -cne $old){throw 'Client settings changed during key setup. Retry when the game is idle.'}
        [IO.File]::Replace($temp,$Path,[NullString]::Value)
    }finally{if([IO.File]::Exists($temp)){[IO.File]::Delete($temp)}}
}
function Set-LobbyKeys([string]$Exe){
    Assert-LobbyClientPath $Exe
    if(!(Test-Path -LiteralPath $Exe -PathType Leaf) -or (Split-Path $Exe -Leaf) -ine 'hl.exe'){throw 'Choose hl.exe from Counter-Strike 1.6.'}
    $game=Join-Path (Split-Path $Exe -Parent) 'cstrike'
    if(!(Test-Path -LiteralPath $game -PathType Container)){throw 'Missing cstrike folder.'}
    $src=Join-Path $assets 'reflexcore-lobby.cfg'
    $dest=Join-Path $game 'reflexcore-lobby.cfg'
    [void](Save-LobbyConfig (Join-Path $game 'config.cfg'))
    Write-LobbyConfig $dest ([IO.File]::ReadAllBytes($src))
    # GoldSrc splits +exec arguments at hyphens before its config parser runs.
    # Keep the canonical cfg for existing userconfig and manual callers.
    Write-LobbyConfig (Join-Path $game 'reflexcore_lobby.cfg') ([Text.Encoding]::ASCII.GetBytes("exec reflexcore-lobby.cfg`r`n"))
    $cfg=Join-Path $game 'userconfig.cfg'
    Assert-LobbyClientPath $cfg
    [byte[]]$prefix=@()
    $expected='absent'
    if(Test-Path -LiteralPath $cfg){
        if((Get-Item -LiteralPath $cfg).Length -gt 1MB){throw 'The user configuration is too large to update.'}
        if(Select-String -LiteralPath $cfg -Pattern '^\s*exec\s+"?reflexcore-lobby\.cfg"?\s*$' -Quiet){return}
        $prefix=[IO.File]::ReadAllBytes($cfg)
        $sha=[Security.Cryptography.SHA256]::Create()
        try{$expected=[BitConverter]::ToString($sha.ComputeHash($prefix)).Replace('-','')}finally{$sha.Dispose()}
    }
    $suffix=[Text.Encoding]::ASCII.GetBytes([Environment]::NewLine+'exec reflexcore-lobby.cfg'+[Environment]::NewLine)
    Write-LobbyConfig $cfg ([byte[]]($prefix+$suffix)) $expected
}
if($InstallKeys){
    Set-LobbyKeys $Client
    [void][IO.Directory]::CreateDirectory($private)
    Write-LobbyConfig (Join-Path $private 'cs16-lobby-client.txt') ([Text.Encoding]::UTF8.GetBytes((Resolve-Path -LiteralPath $Client).ProviderPath))
    return
}

function Get-LobbyLanAddress {
    $interfaces=@(Get-NetConnectionProfile | Where-Object { $_.NetworkCategory -in 'Private','DomainAuthenticated' } | ForEach-Object InterfaceIndex)
    $addresses=@(Get-NetIPAddress -AddressFamily IPv4 | Where-Object { $_.InterfaceIndex -in $interfaces -and
        $_.AddressState -eq 'Preferred' -and $_.IPAddress -match '^(10\.|192\.168\.|172\.(1[6-9]|2[0-9]|3[01])\.)' })
    if($addresses.Count -ne 1){throw 'LAN mode requires one active private IPv4 interface on a trusted network. Use Private on this PC for local play.'}
    return $addresses[0].IPAddress
}
function Start-Lobby {
    if($ServiceRoot -and (Test-InlineLobbyCancelled)){throw 'Lobby startup cancelled.'}
    $bind=if($lanAddress){$lanAddress}else{"127.0.0.1"}
    $ErrorActionPreference='Stop'
    $env:SteamAppId="10";$env:SteamGameId="10"
    $settings=Get-Content (Join-Path $root 'data/settings/cs16-practice.json') -Raw | ConvertFrom-Json
    $server=(Resolve-Path -LiteralPath $settings.server_exe).ProviderPath
    $lab=Split-Path $server -Parent
    $game=Join-Path $lab 'cstrike'
    if((Split-Path $server -Leaf) -ine 'hlds.exe' -or !(Test-Path (Join-Path $game 'rc-practice.cfg'))){throw 'Configure the owned CS 1.6 practice server first.'}
    if((Get-Process hlds -ErrorAction SilentlyContinue | Where-Object Path -eq $server) -or (Get-NetUDPEndpoint -LocalPort $port -ErrorAction SilentlyContinue)){throw 'The lab server or lobby port is busy.'}
    $addons=Join-Path $game 'addons'
    $bot=Join-Path $addons 'yapb'
    $buildManifest=Join-Path $root 'data/settings/cs16-lobby-build.json'
    $prepared=if(Test-Path -LiteralPath $buildManifest -PathType Leaf){
        if((Get-Item -LiteralPath $buildManifest).Length -gt 8192){throw 'The local lobby build manifest is too large.'}
        Get-Content -LiteralPath $buildManifest -Raw | ConvertFrom-Json
    }else{$null}
    if(!(Test-Path $bot)){
        if($prepared -or $ServiceRoot){throw 'Prepare the qualified local YaPB files before starting the lobby.'}
        $stage=Join-Path $private ('staging/lobby-'+[guid]::NewGuid())
        [void][IO.Directory]::CreateDirectory($stage)
        $archive=Join-Path $stage 'bot.zip'
        Invoke-WebRequest -UseBasicParsing 'https://github.com/yapb/yapb/releases/download/4.4.957/yapb-4.4.957-windows.zip' -OutFile $archive
        if((Get-FileHash $archive).Hash -ne 'C32A5B4D77C08C3C59C417568C5719F9227238C6D627D478CFB1D9F7D9C113F4'){throw 'YaPB package checksum mismatch.'}
        Expand-Archive -LiteralPath $archive -DestinationPath $stage
        $package=Join-Path $stage 'addons/yapb'
        $cfg=Join-Path $package 'conf/yapb.cfg'
        [IO.File]::WriteAllText($cfg,([IO.File]::ReadAllText($cfg) -replace '(?m)^yb_quota "9"','yb_quota "0"'))
        Move-Item -LiteralPath $package -Destination $bot
        Remove-Item -LiteralPath $archive
    }
    if(!(Test-Path (Join-Path $bot 'data/graph/de_dust2.graph'))){throw 'Missing YaPB Dust II navigation graph.'}
    if((Get-FileHash (Join-Path $bot 'bin/yapb.dll')).Hash -ne '7F4C2F661E8F177FB3AA14B54FE370482C74A00AF432C884CB928B76CDDF4504'){throw 'The installed YaPB version differs from the supported 4.4.957 build.'}
    $lobby=Join-Path $addons 'reflex-lobby'
    [void][IO.Directory]::CreateDirectory($lobby)
    $planner=Join-Path $root 'examples/plan_cs16_bsp_route.py'
    $map=Join-Path $game 'maps/de_dust2.bsp'
    $mapSha=(Get-FileHash -LiteralPath $map).Hash
    if($prepared -and ($prepared.schema -cne 'reflexcore.cs16.lobby-build.v1' -or
        $prepared.server_sha256 -ine (Get-FileHash -LiteralPath $server).Hash -or $prepared.map_sha256 -ine $mapSha -or
        $prepared.plugin_sha256 -notmatch '^[a-fA-F0-9]{64}$' -or $prepared.routes.Count -ne 4)){
        throw 'The prepared lobby does not match the owned server or map.'
    }
    $movement=$null
    if($prepared){
        . (Join-Path $root 'tools/CS16PilotMovement.ps1')
        $movement=Get-LobbyMovementAdapter $prepared $game
    }
    [IO.File]::WriteAllText((Join-Path $lobby 'learning-map.txt'),$mapSha.ToLowerInvariant(),[Text.Encoding]::ASCII)
    $key=(Get-FileHash -LiteralPath $planner).Hash+$mapSha
    $routeHashes=@(foreach($corridor in 0..3){
        $site=$corridor % 2
        $side=if($corridor -lt 2){'t'}else{'ct'}
        $cache=Join-Path $lobby ("route-"+$corridor+"-"+$key+".txt")
        if(!(Test-Path -LiteralPath $cache)){
            if($prepared){throw 'An offline lobby route is missing. Restore the qualified build.'}
            $json=& py.exe -3 $planner $map --auto --lobby-spawn --lobby-team $side --lobby-site $site 2>$null
            if($LASTEXITCODE -ne 0){throw 'Dust II corridor planning failed.'}
            $points=($json -join ' ' | ConvertFrom-Json).waypoints
            if($points.Count -lt 2 -or $points.Count -gt 128){throw 'Invalid Dust II corridor.'}
            $lines=foreach($point in $points){[string]::Format([cultureinfo]::InvariantCulture,'{0} {1} {2}',$point.x,$point.y,$point.z)}
            [IO.File]::WriteAllLines($cache,[string[]]$lines)
        }
        $routeHash=(Get-FileHash -LiteralPath $cache).Hash
        if($prepared -and $prepared.routes[$corridor] -ine $routeHash){
            throw 'An offline lobby route differs from the qualified build.'
        }
        Copy-Item -LiteralPath $cache -Destination (Join-Path $lobby ("route"+$corridor+".txt")) -Force
        $routeHash.ToLowerInvariant()
    })
    $hasher=[Security.Cryptography.SHA256]::Create()
    try {
        $routeIdentity=[BitConverter]::ToString($hasher.ComputeHash([Text.Encoding]::ASCII.GetBytes(($routeHashes -join ':'))))
        [IO.File]::WriteAllText((Join-Path $lobby 'learning-routes.txt'),$routeIdentity.Replace('-','').ToLowerInvariant(),[Text.Encoding]::ASCII)
    }finally{$hasher.Dispose()}
    $compiler=Join-Path $addons 'amxmodx/scripting/amxxpc.exe'
    $binary=Join-Path $addons 'amxmodx/plugins/reflexcore_lobby.amxx'
    if($ServiceRoot -and (Test-InlineLobbyCancelled)){throw 'Lobby startup cancelled.'}
    $staged=Join-Path (Split-Path $binary -Parent) ('reflex-lobby-'+[guid]::NewGuid().ToString('N')+'.amxx')
    if($prepared){
        $pluginSha=(Get-FileHash -LiteralPath $binary).Hash
        if($prepared.plugin_sha256 -ine $pluginSha){throw 'The installed lobby plugin differs from the qualified build.'}
    }else{try{
        & $compiler (Join-Path $assets 'reflexcore_lobby.sma') ("-i"+(Split-Path $compiler)+"/include") ("-i"+$assets) ("-o"+$staged) | Out-Null
        if($LASTEXITCODE -ne 0 -or !(Test-Path -LiteralPath $staged -PathType Leaf)){throw 'The lobby plugin did not compile.'}
        $pluginSha=(Get-FileHash -LiteralPath $staged).Hash
        if(Test-Path -LiteralPath $binary -PathType Leaf){
            if((Get-FileHash -LiteralPath $binary).Hash -cne $pluginSha){
                [IO.File]::Replace($staged,$binary,(Join-Path $lobby 'reflexcore_lobby.amxx.previous'))
            }
        }else{[IO.File]::Move($staged,$binary)}
    }finally{if([IO.File]::Exists($staged)){[IO.File]::Delete($staged)}}}
    if($ServiceRoot -and (Test-InlineLobbyCancelled)){throw 'Lobby startup cancelled.'}
    # The single lobby owner has fenced this directory. Clear commands and
    # status from the previous server before registering the new process.
    $learningSession=if($ServiceRoot){Split-Path $ServiceRoot -Leaf}else{[guid]::NewGuid().ToString('N')}
    [IO.File]::WriteAllText((Join-Path $lobby 'learning-session.txt'),$learningSession,[Text.Encoding]::ASCII)
    [IO.File]::WriteAllText((Join-Path $lobby 'learning-behavior.txt'),$pluginSha.ToLowerInvariant(),[Text.Encoding]::ASCII)
    foreach($name in 'order.txt','status.txt','learning-hotkey.request','learning-hotkey.pending'){[IO.File]::Delete((Join-Path $lobby $name))}
    $metamodPlugins=@('win32 addons/amxmodx/dlls/amxmodx_mm.dll','win32 addons/yapb/bin/yapb.dll')
    if($movement){$metamodPlugins+='win32 addons/reflex-lobby/reflexcore_pilot_mm.dll'}
    [IO.File]::WriteAllLines((Join-Path $lobby 'meta.ini'),[string[]]$metamodPlugins)
    [IO.File]::WriteAllText((Join-Path $lobby 'core.ini'),"amxx_plugins addons/reflex-lobby/plugins.ini`r`n")
    [IO.File]::WriteAllText((Join-Path $lobby 'plugins.ini'),"reflexcore_lobby.amxx`r`n")
    $commands=@('hostname "ReflexCore | Local team play"','sv_lan 1','rc_practice_enabled 0','mp_autoteambalance 0','mp_limitteams 0','mp_freezetime 1','mp_startmoney 16000','mp_logdetail 3','yb_quota 0','log on','meta list','amxx plugins')
    if($ServiceRoot){$commands+='rc_lobby_studio 1'}
    if($lanAddress){$commands+="rc_lobby_host $lanAddress"}
    if($ProbeRound){$commands+='mp_roundtime 1';$commands+='mp_c4timer 15'}
    if($ProbeNormalRound){$commands+='mp_roundtime';$commands+='mp_c4timer'}
    if($ProbeClient){$commands+='rc_lobby_probe_client 1'}
    if($Probe -or $ProbeRound -or $ProbeNormalRound){$commands+='rc_lobby_probe'}
    $configName=if($Probe -or $ProbeClient -or $ProbeRound -or $ProbeNormalRound){'rc-lobby-probe.cfg'}else{'rc-lobby.cfg'}
    [IO.File]::WriteAllLines((Join-Path $game $configName),[string[]]$commands)
    $argsLine="-console -game cstrike -nomaster -insecure -condebug -dll addons/metamod/dlls/metamod.dll +localinfo mm_pluginsfile addons/reflex-lobby/meta.ini +localinfo amxx_cfg addons/reflex-lobby/core.ini +localinfo amxx_plugins addons/reflex-lobby/plugins.ini +ip $bind +sv_lan 1 -port $port +maxplayers 32 +servercfgfile $configName +map de_dust2"
    $script:logPath=Join-Path $lab 'qconsole.log'
    $script:offset=if(Test-Path $logPath){(Get-Item $logPath).Length}else{0}
    if($ServiceRoot -and (Test-InlineLobbyCancelled)){throw 'Lobby startup cancelled.'}
    $proc=Start-Process -FilePath $server -ArgumentList $argsLine -WorkingDirectory $lab -WindowStyle Hidden -PassThru
    try{
        for($i=0;$i -lt 40;$i++){
            if($ServiceRoot -and (Test-InlineLobbyCancelled)){throw 'Lobby startup cancelled.'}
            if($proc.HasExited){throw 'Lobby server exited during startup.'}
            if((Get-NetUDPEndpoint -LocalPort $port -LocalAddress $bind -OwningProcess $proc.Id -ErrorAction SilentlyContinue) -and (Test-Path $logPath)){
                $stream=[IO.File]::Open($logPath,'Open','Read','ReadWrite')
                try{
                    $stream.Position=[Math]::Max([long]$offset,$stream.Length-65536)
                    $reader=New-Object IO.StreamReader($stream)
                    $recent=$reader.ReadToEnd()
                }finally{$stream.Dispose()}
                if($recent -match 'YaPB\s+RUN' -and $recent -match 'ReflexCore Local Lobby[^\r\n]*running'){
                    if((Get-FileHash -LiteralPath $binary).Hash -cne $pluginSha){throw 'Lobby plugin changed during startup.'}
                    if($movement){
                        $proc.Refresh()
                        $loaded=@($proc.Modules | Where-Object { $_.FileName -ieq [IO.Path]::GetFullPath($movement.Path) })
                        if($loaded.Count -ne 1 -or (Get-FileHash -LiteralPath $movement.Path).Hash -ine $movement.Digest){
                            throw 'The server did not load the matching host movement adapter.'
                        }
                    }
                    $script:lobbyWitness=@{plugin_sha256=$pluginSha.ToLowerInvariant();server_pid=$proc.Id;endpoint="${bind}:$port";
                        server_created=$proc.StartTime.ToUniversalTime().ToFileTimeUtc();map_sha256=$mapSha.ToLowerInvariant()}
                    if($movement){$script:lobbyWitness.pilot_movement_sha256=$movement.Digest}
                    $script:lobbyAddonRoot=$lobby
                    return $proc
                }
            }
            Start-Sleep -Milliseconds 200
        }
        throw 'The loopback server and lobby plugins did not become ready.'
    }catch{if(!$proc.HasExited){$proc.Kill()};throw}
}

function Get-LobbyClientPath {
    $selected=Join-Path $private 'cs16-lobby-client.txt'
    $configured=$null
    if($ServiceRoot){
        $configured=(Get-Content -LiteralPath (Join-Path $root 'data/settings/cs16-practice.json') -Raw | ConvertFrom-Json).client_exe
    }
    if($configured){
        if($configured -isnot [string] -or $configured.Length -gt 4096){throw 'Invalid configured game client.'}
        $second=$configured
    }elseif(Test-Path -LiteralPath $selected -PathType Leaf){
        if((Get-Item -LiteralPath $selected).Length -gt 4096){throw 'The saved client selection is invalid.'}
        $second=[IO.File]::ReadAllText($selected).Trim()
    }elseif(!(Test-Path -LiteralPath $second -PathType Leaf)){
        $saved=Join-Path $private 'cs16-replay-client.txt'
        if(!(Test-Path -LiteralPath $saved -PathType Leaf)){throw 'Choose your client using Install keys for my game first.'}
        $second=[IO.File]::ReadAllText($saved).Trim()
    }
    if((Split-Path -Leaf $second) -ine 'hl.exe'){throw 'Choose an installed Counter-Strike hl.exe.'}
    return (Resolve-Path -LiteralPath $second).ProviderPath
}
function Open-LobbyClient([ValidateSet('auto','primary','spectator','confirm')][string]$Kind='auto',[switch]$OwnedProbe) {
    if($OwnedProbe -and $Kind -ne 'primary'){throw 'A client probe requires a direct launch.'}
    $clients=@(Get-Process hl,cstrike -ErrorAction SilentlyContinue)
    $address=if($lanAddress){$lanAddress}else{'127.0.0.1'}
    try{
        $primary=@($clients | Where-Object { !$_.MainWindowTitle.StartsWith('[#]') -and
            !(Get-Process -Id $_.Id -Module -ErrorAction Stop | Where-Object ModuleName -EQ 'SbieDll.dll') })
    }catch{throw 'Studio could not identify the open game. Run Studio and the ordinary CS client as the same Windows user.'}
    if($Kind -eq 'confirm' -and !$primary.Count){throw 'The selected game closed. Choose Connect Reflex to CS 1.6 again.'}
    if($Kind -in 'primary','confirm' -and $primary.Count){
        if($primary.Count -ne 1 -or $primary[0].MainWindowHandle -eq 0 -or !$primary[0].Path){
            throw 'Open one ordinary CS game window and try again. The spectator stays separate.'
        }
        $client=$primary[0]
        if($client.ProcessName -ne 'hl' -or !(Test-Path -LiteralPath (Join-Path (Split-Path $client.Path) 'cstrike/liblist.gam'))){
            throw 'The open client is not a supported Counter-Strike 1.6 installation.'
        }
        $game=Join-Path (Split-Path $client.Path) 'cstrike'
        $keys=Join-Path $game 'reflexcore-lobby.cfg'
        $player=if($ServiceRoot){Get-ConnectedLobbyPlayer $client $script:lobbyAddonRoot (Split-Path $ServiceRoot -Leaf)}
        if($Kind -eq 'confirm'){
            $offer=$script:joinOffer
            $script:joinOffer=$null
            if(!$offer -or $offer.until -le [DateTime]::UtcNow -or $offer.pid -ne $client.Id -or
               $offer.created -ne $client.StartTime.ToUniversalTime().ToFileTimeUtc() -or $offer.path -ine $client.Path){
                throw 'The game or join offer changed. Choose Connect Reflex to CS 1.6 again.'
            }
        }else{$script:joinOffer=$null}
        Set-LobbyKeys $client.Path
        $started=$client.StartTime.ToUniversalTime()
        $restartKeys=[IO.File]::GetLastWriteTimeUtc($keys) -gt $started -or
            [IO.File]::GetLastWriteTimeUtc((Join-Path $game 'userconfig.cfg')) -gt $started
        if($player){
            if($restartKeys){return "Connected to player #$player. New F9 keys are saved. Restart the client once and reconnect to load them."}
            return "Connected to player #$player at ${address}:$port. Join T or CT, then press F9."
        }
        Write-LobbyConfig (Join-Path $game 'reflexcore-join.cfg') ([Text.Encoding]::ASCII.GetBytes("exec reflexcore-lobby.cfg`r`nsetinfo _rcspec 0`r`nconnect ${address}:$port`r`n"))
        if($client.Path -match '[\\/]steamapps[\\/]common[\\/]Half-Life[\\/]hl\.exe$'){
            if($Kind -ne 'confirm'){
                $script:joinOffer=@{pid=$client.Id;created=$client.StartTime.ToUniversalTime().ToFileTimeUtc()
                    path=$client.Path;until=[DateTime]::UtcNow.AddSeconds(45)}
                return "Open Steam client found. Choose Join this Studio server to leave the current match for ${address}:$port, or stay in your game."
            }
            Start-Process "steam://connect/${address}:$port" -ErrorAction Stop
            if($restartKeys){return 'Join requested through Steam. Restart the client once to load the new F9 key.'}
            return 'Join requested through Steam. The player status confirms the connection.'
        }
        if($restartKeys){return "Keys saved. Restart this client once, then press F8 in the game to join ${address}:$port."}
        return "Game ready. Press F8 in the selected CS window to join ${address}:$port. Your current match stays open until then."
    }
    $second=Get-LobbyClientPath
    $sandbox=($Kind -eq 'spectator' -or ($Kind -eq 'auto' -and $clients.Count -gt 0))
    if($sandbox -and $clients.Count -gt $primary.Count){throw 'The Sandboxie game is already open.'}
    Set-LobbyKeys $second
    $clientPort=[int]$port+$(if($sandbox){2}else{1})
    $gameArgs="-game cstrike -windowed -w 800 -h 600 -steam -novid -condebug +clientport $clientPort +exec reflexcore_lobby.cfg +connect ${address}:$port"
    $roleArgs=if($sandbox){'+setinfo _rcspec 1 +unbind F8'}else{'+setinfo _rcspec 0'}
    $gameArgs=$gameArgs.Replace('+connect ',"$roleArgs +connect ")
    if($sandbox){
        $launcher=Join-Path $env:ProgramFiles 'Sandboxie-Plus/Start.exe'
        if(!(Test-Path -LiteralPath $launcher)){throw 'This game build needs Sandboxie Plus to run a second copy.'}
        Start-Process $launcher -WorkingDirectory (Split-Path $second) -ArgumentList ('/box:DefaultBox "'+$second+'" '+$gameArgs)
    }elseif($OwnedProbe){
        Start-OwnedLobbyProbeProcess $second $gameArgs -Visible
    }else{
        Start-Process $second -WorkingDirectory (Split-Path $second) -ArgumentList $gameArgs
    }
}
if($ServiceRoot){
    if($Probe -or $ProbeClient -or $ProbeRound -or $UiSmoke){throw 'Choose either Studio service mode or a fixture mode.'}
    . (Join-Path $PSScriptRoot 'ReflexCore-CS16LobbyService.ps1')
    Invoke-InlineLobby
    return
}
if($Probe -or $ProbeClient -or $ProbeRound -or $ProbeNormalRound){
    $testGame=$null
    if($ProbeClient){
        if(Get-Process hl,cstrike -ErrorAction SilentlyContinue){
            throw 'Close existing game clients before running the direct client probe.'
        }
        . (Join-Path $PSScriptRoot 'ReflexCore-CS16ProbeProcess.ps1')
        [void](Get-LobbyClientPath)
    }
    $proc=Start-Lobby
    try{
        if($ProbeClient){
            $testGame=Open-LobbyClient -Kind primary -OwnedProbe
            $deadline=[DateTime]::UtcNow.AddSeconds(55)
            do{
                Start-Sleep -Milliseconds 500
                if($testGame.HasExited){throw 'The owned game client exited during the probe.'}
                $stream=[IO.File]::Open($logPath,'Open','Read','ReadWrite')
                try{
                    $stream.Position=$offset
                    $reader=New-Object IO.StreamReader($stream)
                    $play=$reader.ReadToEnd()
                }finally{$stream.Dispose()}
                if($play -match 'Lobby menu verified Reflex side 1'){break}
            }while([DateTime]::UtcNow -lt $deadline)
            if ($ProbeVision) {
                if($testGame.HasExited){throw 'The owned game client exited before the preview.'}
                [void](New-Object -ComObject WScript.Shell).AppActivate($testGame.Id)
                & (Join-Path $PSScriptRoot 'ReflexCore-ReflexVision.ps1') -Action BenchmarkGame -GamePid $testGame.Id -Samples 10
            }
        }
        elseif($ProbeRound -or $ProbeNormalRound){
            $limit=if($ProbeNormalRound){330}else{105}
            $deadline=[DateTime]::UtcNow.AddSeconds($limit)
            do{
                Start-Sleep -Seconds 1
                $stream=[IO.File]::Open($logPath,'Open','Read','ReadWrite')
                try{$stream.Position=$offset;$reader=New-Object IO.StreamReader($stream);$play=$reader.ReadToEnd()}finally{$stream.Dispose()}
                if($play -match '(?s)World triggered "Round_Start".*Team "(CT|TERRORIST)" triggered "([^"]+)"'){break}
            }while([DateTime]::UtcNow -lt $deadline)
        }else{Start-Sleep -Seconds 38}
    }finally{
        try {
            if($testGame){Stop-OwnedLobbyProbeProcess $testGame}
        } finally {
            try {
                if(!$proc.HasExited){
                    $proc.Kill()
                    if(!$proc.WaitForExit(3000)){throw 'The owned lobby server did not exit.'}
                }
            } finally { $proc.Dispose() }
        }
    }
    $stream=[IO.File]::OpenRead($logPath)
    try{$stream.Position=$offset;$reader=New-Object IO.StreamReader($stream);$fresh=$reader.ReadToEnd()}finally{$stream.Dispose()}
    if($ProbeClient){
        if($fresh -notmatch 'Lobby local human connected'){throw 'A second window was launched but server admission was not confirmed.'}
        if($fresh -notmatch 'STEAM_ID_LAN.*joined team "CT"' -or $fresh -notmatch '"ReflexCore<.*joined team "CT"' -or $fresh -notmatch 'lab-opponent.*joined team "TERRORIST"'){throw 'The human, teammate and opponent team assignments were not confirmed.'}
        if($fresh -notmatch 'Lobby H command opened the team menu' -or $fresh -notmatch 'Lobby menu verified Reflex side 1'){throw 'The in-game menu did not confirm the side change.'}
        if($fresh -notmatch 'Lobby probe confirmed hold, follow and FreeRoam'){throw 'The in-game command transitions were not confirmed.'}
        if($fresh -notmatch 'Lobby Reflex rifle purchase confirmed'){throw 'No team rifle purchase was confirmed by inventory readback.'}
        'Second client, team assignment, H orders, FreeRoam and rifle purchase verified.'
        return
    }
    if($fresh -notmatch 'ReflexCore Local Lobby' -or $fresh -notmatch '"ReflexCore<.*joined team "TERRORIST"' -or $fresh -notmatch 'Probe-CT.*joined team "CT"'){throw 'Lobby or bot join was not confirmed by the server.'}
    if($fresh -notmatch 'Lobby Reflex patrol displacement exceeded 160 units'){throw 'Reflex joined but map movement was not observed.'}
    if($ProbeRound -or $ProbeNormalRound){
        $round=[regex]::Match($fresh,'(?s)World triggered "Round_Start".*?Team "(CT|TERRORIST)" triggered "([^"]+)"')
        if(!$round.Success){throw 'No terminal team result was recorded before the round deadline.'}
        $hits=[regex]::Matches($round.Value,'"ReflexCore<[^"]+" attacked ').Count
        $kills=[regex]::Matches($round.Value,'"ReflexCore<[^"]+" killed ').Count
        "Round result: $($round.Groups[2].Value); Reflex damage events: $hits; kills: $kills"
        if($ProbeNormalRound -and $hits -eq 0 -and $kills -eq 0){throw 'No attributed Reflex damage in the normal round.'}
    }
    'Local teams and independent Reflex movement verified.'
    return
}
# Acquire before creating controls or starting any lobby work.
$first=$false
$instance=[Threading.Mutex]::new($true,'Local\ReflexCoreTeamPlay',[ref]$first)
if(!$first){$instance.Dispose();return}
try {
Add-Type -AssemblyName System.Windows.Forms,System.Drawing
Add-Type -Path (Join-Path $PSScriptRoot 'ReflexCore-ThemePalettes.cs') -ReferencedAssemblies System.Drawing.dll
$theme=[ReflexCore.Control.ReflexThemeCatalog]::Load()
$form=New-Object Windows.Forms.Form
$form.Text='Local team play | ReflexCore'
$form.ClientSize=New-Object Drawing.Size(520,238)
$form.BackColor=$theme.Bg
$form.ForeColor=$theme.Text
$form.StartPosition='CenterScreen'
$form.FormBorderStyle='FixedDialog'
$form.MaximizeBox=$false
$form.Add_Shown({[ReflexCore.Control.ReflexThemeCatalog]::ApplyCaption($form.Handle,$theme.Dark);$form.Activate()})
function Label($text,$y,$height){
    $label=New-Object Windows.Forms.Label
    $label.SetBounds(18,$y,484,$height);$label.Text=$text;$form.Controls.Add($label)
    return $label
}
function Button($text,$x,$y,$width,$action){
    $b=New-Object Windows.Forms.Button
    $b.SetBounds($x,$y,$width,36);$b.Text=$text;$b.FlatStyle='Flat'
    $b.BackColor=$theme.Card; $b.ForeColor=$theme.Text; $b.FlatAppearance.BorderColor=$theme.Accent
    $b.Add_Click($action);$form.Controls.Add($b)
    return $b
}
[void](Label 'Dust II | Local team play' 15 23)
[void](Label 'Join T or CT, then press H to add ReflexCore on either side. Keep this window open while playing.' 43 40)
$status=Label 'Ready to start a private server.' 197 36
$lan=New-Object Windows.Forms.CheckBox
$lan.Checked=$false
$lan.SetBounds(18,183,480,22)
$lan.Text='Show in LAN browser (other devices on this network can join)'
$form.Controls.Add($lan)
$form.ClientSize=New-Object Drawing.Size(520,260)
$status.Top=215
$address="connect 127.0.0.1:$port"
$script:owned=$null
$timer=New-Object Windows.Forms.Timer
$timer.Interval=250
$script:task=$null
$script:job=$null
$start=Button 'Start local server' 18 90 230 {
    if($owned -and !$owned.HasExited){
        $owned.Kill();$owned.WaitForExit()
        return
    }
    $script:lanAddress=$null
    $script:port=27164
    if($lan.Checked){
        try{$script:lanAddress=Get-LobbyLanAddress}catch{$status.Text=$_.Exception.Message;return}
        $script:port=27015..27019 | Where-Object {!(Get-NetUDPEndpoint -LocalPort $_ -ErrorAction SilentlyContinue)} | Select-Object -First 1
        if(!$port){$status.Text='All LAN game ports are busy.';return}
    }
    $script:address=if($lanAddress){"connect ${lanAddress}:$port"}else{"connect 127.0.0.1:$port"}
    $lan.Enabled=$false
    $script:lobbyStart=[DateTime]::UtcNow
    $start.Enabled=$false
    $status.Text='Preparing the server...'
    $script:job=[PowerShell]::Create()
    $body='param($root,$assets,$private,$port,$lanAddress)'+[Environment]::NewLine+(Get-Command Start-Lobby).Definition
    [void]$job.AddScript($body).AddArgument($root).AddArgument($assets).AddArgument($private).AddArgument($port).AddArgument($lanAddress)
    $script:task=$job.BeginInvoke()
    $timer.Start()
}
$timer.Add_Tick({
    if($task -and $task.IsCompleted){
        try{
            $items=$job.EndInvoke($task)
            if($items.Count -ne 1 -or $items[0] -isnot [Diagnostics.Process]){throw 'The lobby worker returned no server process.'}
            $script:owned=$items[0]
            $start.Text="Stop local server";$start.Enabled=$true
            $secondBtn.Enabled=$true
            $copy.Enabled=$true
            $status.Text=if($lanAddress){"In CS 1.6, open Find Servers > LAN and click Refresh."}else{"Server running. Console: $address"}
        }catch{$status.Text=$_.Exception.Message;$start.Enabled=$true;$lan.Enabled=$true}
        finally{$script:task=$null;$job.Dispose();$script:job=$null}
    }
    if($owned -and !$owned.HasExited -and [IO.File]::GetLastWriteTimeUtc((Join-Path $root 'data/bridge/global-stop.signal')) -ge $lobbyStart){
        $owned.Kill();$owned.WaitForExit()
    }
    if($owned -and $owned.HasExited){
        $start.Text="Start local server"
        $script:owned=$null;$start.Enabled=$true;$lan.Enabled=$true;$copy.Enabled=$false;$secondBtn.Enabled=$false
        $status.Text='Server stopped. Start a new lobby to play again.'
    }
})
$secondBtn=Button 'Open second game window' 263 90 238 {
    try{
        Open-LobbyClient
        $status.Text='Second client launched. Join a team or choose Spectate.'
    }catch{$status.Text=$_.Exception.Message}
}
$copy=Button 'Copy join command' 18 143 230 {
    [Windows.Forms.Clipboard]::SetText("exec reflexcore-lobby.cfg; $address");$status.Text='Paste in your existing game console.'
}
[void](Button 'Install keys for my game...' 263 143 238 {
    $picker=New-Object Windows.Forms.OpenFileDialog
    $picker.Filter='CS 1.6 client (hl.exe)|hl.exe'
    try{
        if($picker.ShowDialog($form) -eq 'OK'){
            Set-LobbyKeys $picker.FileName
            Write-LobbyConfig (Join-Path $private 'cs16-lobby-client.txt') ([Text.Encoding]::UTF8.GetBytes($picker.FileName))
            $status.Text='Keys installed. Restart once or run exec reflexcore-lobby.cfg in an open client.'
        }
    }catch{$status.Text=$_.Exception.Message}finally{$picker.Dispose()}
})
$secondBtn.Enabled=$false;$copy.Enabled=$false
if($UiSmoke){
    $form.Add_Shown({$start.PerformClick()})
    $timer.Add_Tick({
        if($task){return}
        if($owned -and !$owned.HasExited){
            $udp=New-Object Net.Sockets.UdpClient
            try{
                $udp.Client.ReceiveTimeout=1500
                $query=[byte[]](@(255,255,255,255,84)+[Text.Encoding]::ASCII.GetBytes("Source Engine Query`0"))
                $peer=New-Object Net.IPEndPoint([Net.IPAddress]::Any,0)
                $udp.EnableBroadcast=$true
                $udp.Client.Bind((New-Object Net.IPEndPoint([Net.IPAddress]::Parse($lanAddress),0)))
                $broadcast=New-Object Net.IPEndPoint([Net.IPAddress]::Broadcast,[int]$port)
                [void]$udp.Send($query,$query.Length,$broadcast)
                $deadline=[datetime]::UtcNow.AddSeconds(2)
                do {
                    $reply=$udp.Receive([ref]$peer)
                    if ([datetime]::UtcNow -gt $deadline) { throw 'No matching LAN discovery reply.' }
                } while ($peer.Address.ToString() -ne $lanAddress -or $peer.Port -ne $port)
                if($reply.Length -eq 9 -and $reply[4] -eq 65){
                    $query=[byte[]]($query+$reply[5..8])
                    $udp.Connect($peer)
                    [void]$udp.Send($query,$query.Length)
                    $reply=$udp.Receive([ref]$peer)
                }
                $script:infoVerified=$reply.Length -gt 6 -and $reply[4] -eq 73 -and
                    [Text.Encoding]::ASCII.GetString($reply).Contains('ReflexCore | Local team play')
            }catch{$status.Text=$_.Exception.Message}finally{$udp.Dispose()}
        }
        $form.Close()
    })
}
$form.Add_FormClosing({
    if($task){$_.Cancel=$true;$status.Text='Finishing server startup. Close the lobby once it is ready.'}
})
try{[void]$form.ShowDialog()}finally{$timer.Dispose();if($script:owned -and !$script:owned.HasExited){$script:owned.Kill();$script:owned.WaitForExit()};$form.Dispose()}

if($UiSmoke -and !$infoVerified){throw "LAN server info check failed: $($status.Text)"}
if($UiSmoke){'Verified the lobby name in response to a LAN broadcast server query.'}
} finally { $instance.ReleaseMutex(); $instance.Dispose() }
