#requires -Version 5.1
[CmdletBinding()]
param([switch]$UiSmoke,[switch]$Probe,[switch]$ProbeRound,[switch]$ProbeNormalRound,[switch]$ProbeClient,[switch]$ProbeVision,[switch]$InstallKeys,[string]$Client,
    [string]$ServiceRoot,[int]$OwnerProcessId,[long]$OwnerCreationFileTime,[switch]$ShowLan,[switch]$DevTest,[switch]$IsolateServer,
    [switch]$SelectSpectator,
    [Alias('OwnerMatchPerTeam')][ValidateSet(0,1,2)][int]$OwnerMatchT,
    [ValidateSet(0,1,2)][int]$OwnerMatchCT=$OwnerMatchT)
$ErrorActionPreference='Stop'
Import-Module (Join-Path $PSHOME 'Modules/Microsoft.PowerShell.Utility/Microsoft.PowerShell.Utility.psd1') -ErrorAction Stop
$root=Split-Path $PSScriptRoot -Parent
$assets=Join-Path $root 'games/cs16-practice'
$private=Join-Path $env:LOCALAPPDATA 'ReflexCore'
$port=27164
if($SelectSpectator -and ($ServiceRoot -or $OwnerProcessId -or $OwnerCreationFileTime -or $OwnerMatchT -or $OwnerMatchCT -or
   $DevTest -or $ShowLan -or $IsolateServer -or $InstallKeys -or $UiSmoke -or $Probe -or $ProbeClient -or
   $ProbeRound -or $ProbeNormalRound -or $ProbeVision)){
    throw 'Choose the spectator client separately from setup, probes or a server session.'
}
if($IsolateServer -and !$ServiceRoot){
    throw 'Server isolation requires an owned Studio session.'
}
if ($ProbeVision) { $ProbeClient = $true }
if(($OwnerMatchT -eq 0) -ne ($OwnerMatchCT -eq 0)){throw 'Choose at least one Reflex on each team.'}
if($OwnerMatchT){
    # This worker deliberately detaches from its console to submit fixed HLDS
    # commands. CIM progress rendering needs a console buffer on PowerShell 5.1.
    $ProgressPreference='SilentlyContinue'
    if(!$ServiceRoot -or $ShowLan -or $DevTest -or $Client -or $UiSmoke -or $Probe -or
       $ProbeRound -or $ProbeNormalRound -or $ProbeClient -or $InstallKeys){
        throw 'Reflex match presets require a private Studio session.'
    }
    . (Join-Path $PSScriptRoot 'ReflexCore-CS16OwnerMatch.ps1')
}
if ($ProbeNormalRound -and ($ProbeRound -or $ProbeClient -or $Probe -or $UiSmoke -or $InstallKeys -or $ServiceRoot)) {
    throw 'Choose the normal round probe by itself.'
}
. (Join-Path $PSScriptRoot 'CS16IntegrationProfile.ps1')
. (Join-Path $PSScriptRoot 'CS16ProcessModules.ps1')
if($IsolateServer){. (Join-Path $PSScriptRoot 'CS16LobbySandbox.ps1')}
if($InstallKeys){
    Set-LobbyKeys $Client $assets
    [void][IO.Directory]::CreateDirectory($private)
    Write-LobbyConfig (Join-Path $private 'cs16-lobby-client.txt') ([Text.Encoding]::UTF8.GetBytes((Resolve-Path -LiteralPath $Client).ProviderPath))
    return
}

function Get-LobbyLanAddress {
    $profiles=@(Get-NetConnectionProfile)
    $interfaces=@($profiles | Where-Object { $_.NetworkCategory -in 'Private','DomainAuthenticated' } | ForEach-Object InterfaceIndex)
    if(!$interfaces.Count){
        if($profiles.NetworkCategory -contains 'Public'){
            throw 'Windows marks your network Public. On a trusted network, open Windows network settings, choose Private for this connection, then start LAN again. For this PC only, start privately.'
        }
        throw 'Windows has no active trusted network profile. Connect Wi-Fi or Ethernet and check its network settings, or start privately on this PC.'
    }
    $addresses=@(Get-NetIPAddress -AddressFamily IPv4 | Where-Object { $_.InterfaceIndex -in $interfaces -and
        !$_.SkipAsSource -and $_.AddressState -eq 'Preferred' -and $_.IPAddress -match '^(10\.|192\.168\.|172\.(1[6-9]|2[0-9]|3[01])\.)' })
    if(!$addresses.Count){throw 'The trusted network has no usable private IPv4 address. Check the adapter IPv4 settings or start privately on this PC.'}
    if($addresses.Count -gt 1){
        # Ignore disconnected / local-only adapters when exactly one eligible
        # address is on a trusted network with the active default route.
        $routes=@(Get-NetRoute -AddressFamily IPv4 -DestinationPrefix '0.0.0.0/0' -PolicyStore ActiveStore -ErrorAction SilentlyContinue)
        $routed=@($addresses | Where-Object { $_.InterfaceIndex -in $routes.InterfaceIndex })
        if($routed.Count -ne 1){throw 'Several trusted IPv4 addresses are available. Choose Private on this PC, or leave one trusted LAN adapter active and retry.'}
        $addresses=$routed
    }
    return [string]$addresses[0].IPAddress
}
function Read-LobbyStartupLog([string]$Path,[long]$Offset){
    if(![IO.File]::Exists($Path)){return ''}
    try{
        $stream=[IO.File]::Open($Path,'Open','Read','ReadWrite,Delete')
        try{
            $stream.Position=[Math]::Max([long]$Offset,$stream.Length-65536)
            ([IO.StreamReader]::new($stream)).ReadToEnd()
        }finally{$stream.Dispose()}
    }catch [IO.IOException]{return ''}
}

function Get-LobbySteamFailure([string]$Kind){
    $reason=switch($Kind){
        'steam' {'Unable to initialize Steam.'}
        'authentication' {'Failed to initialize authentication interface.'}
        default {return}
    }
    "HLDS: $reason"
}

function Get-LobbySteamRegistrationHint([string]$ClientPath){
    $retry='Open the official Steam desktop app and retry.'
    try {
        $library=Get-ItemPropertyValue -LiteralPath 'HKCU:\Software\Valve\Steam\ActiveProcess' -Name SteamClientDll -ErrorAction Stop
        if($library -isnot [string] -or $library -notmatch '^[A-Za-z]:[\\/]'){
            return "Windows reports no usable Steam library path. $retry"
        }
        $library=[IO.Path]::GetFullPath($library)
        $steam=Get-ItemPropertyValue -LiteralPath 'HKLM:\SOFTWARE\WOW6432Node\Valve\Steam' -Name InstallPath -ErrorAction SilentlyContinue
        if(!$steam){
            $steam=Get-ItemPropertyValue -LiteralPath 'HKLM:\SOFTWARE\Valve\Steam' -Name InstallPath -ErrorAction SilentlyContinue
        }
        if($steam -is [string] -and $steam -match '^[A-Za-z]:[\\/]' -and
            $library -ieq [IO.Path]::GetFullPath([IO.Path]::Combine($steam,'steamclient.dll'))){
            return 'Windows points to the installed Steam desktop library. Review the server log.'
        }
        if($ClientPath -match '^[A-Za-z]:[\\/]'){
            $client=[IO.Path]::GetDirectoryName([IO.Path]::GetFullPath($ClientPath))
            if($client -and $library.StartsWith($client.TrimEnd('\')+'\',[StringComparison]::OrdinalIgnoreCase)){
                return 'Windows points to the selected CS folder for its Steam provider. Check the official Steam installation before retrying.'
            }
        }
        return $retry
    }catch{
        return "Steam registration could not be read. $retry"
    }
}

function Get-LobbyStartupEvidence([string]$Recent,[string]$SessionId){
    $steamFailure=if($Recent -match '(?im)^\s*(?:FATAL ERROR(?: \(shutting down\))?:\s*)?Unable to initialize Steam\b'){
        'steam'
    }elseif($Recent -match '(?im)^\s*(?:FATAL ERROR(?: \(shutting down\))?:\s*)?Failed to initialize authentication interface\b'){
        'authentication'
    }
    $failure=if($steamFailure){
        Get-LobbySteamFailure $steamFailure
    }elseif($Recent -match 'FATAL ERROR|!m_bMounted|Assertion failed'){
        'HLDS reported a fatal engine error. Review the server log or repair CS 1.6 Integration before retrying.'
    }
    $marker="REFLEX_LOBBY_CONFIG_$SessionId"
    $configured=$Recent.Contains($marker)
    $afterConfig=if($configured){$Recent.Substring($Recent.LastIndexOf($marker,[StringComparison]::Ordinal))}
    [pscustomobject]@{
        failure=$failure
        steamFailure=[bool]$steamFailure
        configured=$configured
        yapb=$Recent -match 'YaPB\s+RUN'
        actor=$Recent -match 'ReflexCore Local Lobby[^\r\n]*running'
        engine=$afterConfig -match 'VAC secure mode disabled'
        round=$afterConfig -match 'World triggered "Round_Start"'
    }
}

function Get-LobbyFailureDialog([int]$ProcessId){
    if($ProcessId -le 0){return}
    if(!('ReflexCore.LobbyStartupWindows' -as [type])){
        Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;
namespace ReflexCore {
    public static class LobbyStartupWindows {
        private delegate bool Visitor(IntPtr window, IntPtr state);
        [DllImport("user32.dll")] private static extern bool EnumWindows(Visitor visitor, IntPtr state);
        [DllImport("user32.dll")] private static extern bool EnumChildWindows(IntPtr parent, Visitor visitor, IntPtr state);
        [DllImport("user32.dll")] private static extern uint GetWindowThreadProcessId(IntPtr window, out uint pid);
        [DllImport("user32.dll")] private static extern bool IsWindowVisible(IntPtr window);
        [DllImport("user32.dll", CharSet = CharSet.Unicode)]
        private static extern int GetClassName(IntPtr window, StringBuilder name, int capacity);
        [DllImport("user32.dll", CharSet = CharSet.Unicode)]
        private static extern IntPtr SendMessageTimeout(IntPtr window, uint message, UIntPtr capacity,
            StringBuilder text, uint flags, uint timeout, out UIntPtr result);

        private static bool IsOwnedClass(IntPtr window, uint process, string expected) {
            uint owner;
            if (GetWindowThreadProcessId(window, out owner) == 0 || owner != process) return false;
            var name = new StringBuilder(32);
            return GetClassName(window, name, name.Capacity) != 0 && name.ToString() == expected;
        }

        private static string ReadText(IntPtr window) {
            var text = new StringBuilder(512);
            UIntPtr size;
            const uint GetText = 0x000D, AbortIfHungOrExiting = 0x22;
            return SendMessageTimeout(window, GetText, (UIntPtr)text.Capacity, text, AbortIfHungOrExiting, 25, out size)
                != IntPtr.Zero ? text.ToString() : String.Empty;
        }

        public static string ReadDialog(uint process) {
            string kind = null;
            int remaining = 8;
            EnumWindows(delegate(IntPtr window, IntPtr state) {
                if (!IsOwnedClass(window, process, "#32770") || !IsWindowVisible(window)) return true;
                kind = "unknown";
                var title = ReadText(window);
                EnumChildWindows(window, delegate(IntPtr child, IntPtr childState) {
                    if (!IsOwnedClass(child, process, "Static")) return true;
                    --remaining;
                    var message = ReadText(child);
                    if (message.IndexOf("Unable to initialize Steam", StringComparison.OrdinalIgnoreCase) >= 0)
                        kind = "steam";
                    else if (message.IndexOf("Failed to initialize authentication interface", StringComparison.OrdinalIgnoreCase) >= 0)
                        kind = "authentication";
                    else if (title == "Microsoft Visual C++ Runtime Library" &&
                             message.IndexOf("Assertion failed!", StringComparison.OrdinalIgnoreCase) >= 0 &&
                             message.IndexOf("filesystem_stdio.dll", StringComparison.OrdinalIgnoreCase) >= 0 &&
                             message.IndexOf("!m_bMounted", StringComparison.Ordinal) >= 0 &&
                             message.IndexOf("Line: 84", StringComparison.OrdinalIgnoreCase) >= 0)
                        kind = "filesystem_mount_assertion";
                    return remaining > 0 && kind == "unknown";
                }, IntPtr.Zero);
                return remaining > 0 && kind == "unknown";
            }, IntPtr.Zero);
            return kind;
        }
    }
}
'@
    }
    [ReflexCore.LobbyStartupWindows]::ReadDialog([uint32]$ProcessId)
}

function Assert-LobbyServerHealthy($Server,$Evidence,[switch]$Starting,[string]$ClientPath){
    $dialog=$null
    if(!$Server.WaitForExit(0)){
        $dialog=Get-LobbyFailureDialog $Server.Id
    }
    $mount='HLDS stopped during startup on a filesystem_stdio.dll assertion (line 84, !m_bMounted).'
    if($Evidence.failure){
        $failure=$Evidence.failure
        $checkSteam=$Evidence.steamFailure
        if($dialog -ceq 'filesystem_mount_assertion'){$failure+=' '+$mount}
    }elseif($Server.WaitForExit(0)){
        $code=$Server.ExitCode
        $failure="HLDS exited (code $code)."
        $checkSteam=$Starting -and $code -eq -1
        if(!$checkSteam){$failure+=' Review its server log and repair the integration if the error recurs.'}
    }else{
        if(!$dialog){return}
        $failure=Get-LobbySteamFailure $dialog
        $checkSteam=[bool]$failure
        if($dialog -ceq 'filesystem_mount_assertion'){
            $failure=$mount
            # This shutdown assertion is distinct from a confirmed Steam error.
            # Report the current registration as supporting evidence only.
            if($Starting){$failure+=' '+(Get-LobbySteamRegistrationHint $ClientPath)}
        }elseif(!$failure){
            $failure='HLDS opened an error dialog. Studio will stop the failed server. Review the server log or repair CS 1.6 Integration.'
        }
    }
    if($checkSteam){
        $failure+=' '+$(if($Starting){Get-LobbySteamRegistrationHint $ClientPath}else{'Open the official Steam desktop app and retry.'})
    }
    $errorRecord=[InvalidOperationException]::new($failure)
    if($dialog -ceq 'filesystem_mount_assertion'){$errorRecord.Data['LobbyDiagnosticId']=$dialog}
    throw $errorRecord
}

function Stop-LobbyServer([Diagnostics.Process]$Server,[int]$Port){
    $serverId=$Server.Id
    if(!$Server.WaitForExit(0)){
        try{$Server.Kill()}catch{if(!$Server.WaitForExit(0)){throw}}
    }
    if(!$Server.WaitForExit(3000)){throw 'Owned HLDS process exit is unconfirmed.'}
    # Check the prior owner as well as the process handle. Never close or kill
    # another process which happens to bind the same port.
    if(Get-NetUDPEndpoint -ErrorAction Stop | Where-Object {
        $_.LocalPort -eq $Port -and $_.OwningProcess -eq $serverId
    } | Select-Object -First 1){
        throw 'The owned HLDS UDP endpoint is still present.'
    }
}

function Start-Lobby {
    if($ServiceRoot -and (Test-InlineLobbyCancelled)){throw 'Lobby startup cancelled.'}
    $bind=if($lanAddress){$lanAddress}else{"127.0.0.1"}
    $ErrorActionPreference='Stop'
    $env:SteamAppId="10";$env:SteamGameId="10"
    $profile=Get-LobbyConfiguration $root -Verify
    $settings=$profile.Settings
    $server=(Resolve-Path -LiteralPath $settings.server_exe).ProviderPath
    $lab=Split-Path $server -Parent
    $game=Join-Path $lab 'cstrike'
    if((Split-Path $server -Leaf) -ine 'hlds.exe' -or !(Test-Path (Join-Path $game 'rc-practice.cfg'))){throw 'Configure the owned CS 1.6 practice server first.'}
    if((Get-Process hlds -ErrorAction SilentlyContinue | Where-Object Path -eq $server) -or (Get-NetUDPEndpoint -LocalPort $port -ErrorAction SilentlyContinue)){throw 'The lab server or lobby port is busy.'}
    $addons=Join-Path $game 'addons'
    $bot=Join-Path $addons 'yapb'
    $prepared=$profile.Build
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
    $mapName=if($profile.Manifest){$settings.map}else{'de_dust2'}
    if(!(Test-Path (Join-Path $bot "data/graph/$mapName.graph"))){throw 'Missing YaPB Dust II navigation graph.'}
    if((Get-FileHash (Join-Path $bot 'bin/yapb.dll')).Hash -ne '7F4C2F661E8F177FB3AA14B54FE370482C74A00AF432C884CB928B76CDDF4504'){throw 'The installed YaPB version differs from the supported 4.4.957 build.'}
    $lobby=Join-Path $addons 'reflex-lobby'
    [void][IO.Directory]::CreateDirectory($lobby)
    $planner=Join-Path $root 'examples/plan_cs16_bsp_route.py'
    $map=Join-Path $game "maps/$mapName.bsp"
    $mapSha=(Get-FileHash -LiteralPath $map).Hash
    if($prepared -and ($prepared.schema -cne 'reflexcore.cs16.lobby-build.v1' -or
        $prepared.server_sha256 -ine (Get-FileHash -LiteralPath $server).Hash -or $prepared.map_sha256 -ine $mapSha -or
        $prepared.plugin_sha256 -notmatch '^[a-fA-F0-9]{64}$' -or $prepared.routes.Count -ne 4)){
        throw 'The prepared lobby does not match the owned server or map.'
    }
    $movement=$null
    if($prepared){
        . (Join-Path $root 'tools/CS16PilotMovement.ps1')
        # The standalone Play window runs this function in its own runspace.
        . (Join-Path $root 'tools/CS16ProcessModules.ps1')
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
    if($ServiceRoot){Write-InlineLobbyFile (Join-Path $lobby 'pilot-link.txt') "$learningSession disconnected"}
    [IO.File]::WriteAllText((Join-Path $lobby 'learning-behavior.txt'),$pluginSha.ToLowerInvariant(),[Text.Encoding]::ASCII)
    foreach($name in 'order.txt','status.txt','learning-hotkey.request','learning-hotkey.pending','dev-spectator.txt'){[IO.File]::Delete((Join-Path $lobby $name))}
    $loaderArgs=''
    if(!$profile.Manifest){
        $metamodPlugins=@('win32 addons/amxmodx/dlls/amxmodx_mm.dll','win32 addons/yapb/bin/yapb.dll')
        if($movement){$metamodPlugins+='win32 addons/reflex-lobby/reflexcore_pilot_mm.dll'}
        [IO.File]::WriteAllLines((Join-Path $lobby 'meta.ini'),[string[]]$metamodPlugins)
        [IO.File]::WriteAllText((Join-Path $lobby 'core.ini'),"amxx_plugins addons/reflex-lobby/plugins.ini`r`n")
        [IO.File]::WriteAllText((Join-Path $lobby 'plugins.ini'),"reflexcore_lobby.amxx`r`n")
        $loaderArgs=' +localinfo mm_pluginsfile addons/reflex-lobby/meta.ini +localinfo amxx_cfg addons/reflex-lobby/core.ini +localinfo amxx_plugins addons/reflex-lobby/plugins.ini'
    }
    $commands=@('hostname "ReflexCore | Local team play"','sv_lan 1','rc_practice_enabled 0','mp_autoteambalance 0','mp_limitteams 0','mp_freezetime 1','mp_startmoney 16000','mp_logdetail 3','yb_quota 0','log on','meta list','amxx plugins')
    if($ServiceRoot){
        $commands+=@('rc_lobby_studio 1','rc_lobby_supplies 1','mp_autokick 0','mp_buytime 99','mp_roundtime 9')
    }
    if($lanAddress){$commands+="rc_lobby_host $lanAddress"}
    if($ProbeRound){$commands+='mp_roundtime 1';$commands+='mp_c4timer 15'}
    if($ProbeNormalRound){$commands+='mp_roundtime';$commands+='mp_c4timer'}
    if($ProbeClient){$commands+='rc_lobby_probe_client 1'}
    if($Probe -or $ProbeRound -or $ProbeNormalRound){$commands+='rc_lobby_probe'}
    # GoldSrc tokenizes +command arguments at hyphens. Keep the command-line
    # filename a single token, just as on the primary client.
    $configName=if($Probe -or $ProbeClient -or $ProbeRound -or $ProbeNormalRound){'rc_lobby_probe.cfg'}else{'rc_lobby.cfg'}
    $commands+="echo REFLEX_LOBBY_CONFIG_$learningSession"
    [IO.File]::WriteAllLines((Join-Path $game $configName),[string[]]$commands)
    $argsLine="-console -game cstrike -nomaster -insecure -condebug -dll addons/metamod/dlls/metamod.dll$loaderArgs +ip $bind +sv_lan 1 -port $port +maxplayers 32 +servercfgfile $configName +map $mapName"
    $script:logPath=Join-Path $lab 'qconsole.log'
    $script:offset=if(Test-Path $logPath){(Get-Item $logPath).Length}else{0}
    if($ServiceRoot -and (Test-InlineLobbyCancelled)){throw 'Lobby startup cancelled.'}
    $proc=$null
    try{
        if($IsolateServer){
            if(!$profile.Manifest){throw 'The isolated server profile requires the managed CS 1.6 Integration.'}
            $pins=Read-Cs16IntegrationJson (Join-Path $root 'packaging/cs16/upstream.json')
            $proc=Start-Cs16SandboxServer $server $argsLine $game $settings.client_exe $ServiceRoot $pins.valve.'steamclient.dll' $port $isolationLease
        }else{
            $proc=Start-Process -FilePath $server -ArgumentList $argsLine -WorkingDirectory $lab -WindowStyle Hidden -PassThru
        }
        [void]$proc.Handle
        $startup=[Diagnostics.Stopwatch]::StartNew()
        $endpointSeen=$false
        $readySince=$null
        while($startup.Elapsed.TotalSeconds -lt 40){
            if($ServiceRoot -and (Test-InlineLobbyCancelled)){throw 'Lobby startup cancelled.'}
            $evidence=Get-LobbyStartupEvidence (Read-LobbyStartupLog $logPath $offset) $learningSession
            Assert-LobbyServerHealthy $proc $evidence -Starting -ClientPath $settings.client_exe
            if($IsolateServer){
                $endpointSeen=Test-Cs16SandboxEndpoint $proc $port $bind
            }elseif(!$endpointSeen -and (Get-NetUDPEndpoint -LocalPort $port -LocalAddress $bind -OwningProcess $proc.Id -ErrorAction SilentlyContinue)){
                $endpointSeen=$true
            }
            if($endpointSeen -and $evidence.configured -and $evidence.yapb -and $evidence.actor -and $evidence.engine -and $evidence.round){
                if($null -eq $readySince){$readySince=$startup.Elapsed.TotalSeconds}
                if($startup.Elapsed.TotalSeconds-$readySince -ge 1 -and
                    (Get-NetUDPEndpoint -LocalPort $port -LocalAddress $bind -OwningProcess $proc.Id -ErrorAction SilentlyContinue)){
                    if((Get-FileHash -LiteralPath $binary).Hash -cne $pluginSha){throw 'Lobby plugin changed during startup.'}
                    if($movement){
                        $proc.Refresh()
                        $loaded=@(Get-LobbyModulePaths $proc | Where-Object { $_ -ieq [IO.Path]::GetFullPath($movement.Path) })
                        if($loaded.Count -ne 1 -or (Get-FileHash -LiteralPath $movement.Path).Hash -ine $movement.Digest){
                            throw 'The server did not load the matching host movement adapter.'
                        }
                    }
                    Assert-LobbyServerHealthy $proc (Get-LobbyStartupEvidence (Read-LobbyStartupLog $logPath $offset) $learningSession) `
                        -Starting -ClientPath $settings.client_exe
                    if($IsolateServer){Assert-Cs16SandboxProvider $proc $script:lobbyIsolation.provider}
                    $script:lobbyWitness=@{plugin_sha256=$pluginSha.ToLowerInvariant();server_pid=$proc.Id;endpoint="${bind}:$port";
                        server_created=$proc.StartTime.ToUniversalTime().ToFileTimeUtc();map_name=$mapName;map_sha256=$mapSha.ToLowerInvariant();
                        startup_stage='ready'}
                    if($movement){$script:lobbyWitness.pilot_movement_sha256=$movement.Digest}
                    $script:lobbyAddonRoot=$lobby
                    return $proc
                }
            }else{$readySince=$null}
            Start-Sleep -Milliseconds 200
        }
        if(!$endpointSeen){throw "HLDS did not confirm its listener at ${bind}:$port within 40 seconds."}
        if(!$evidence.configured){throw 'HLDS opened its port but the local match configuration did not finish. Check the server log.'}
        if(!$evidence.yapb -or !$evidence.actor){throw 'HLDS opened its port but the required game modules did not report running. Repair CS 1.6 Integration.'}
        throw 'The server modules loaded but GoldSrc did not confirm engine initialization and round start. Check the server log before retrying.'
    }catch{
        $startupError=$_
        try{
            if($proc){Stop-LobbyServer $proc $port}
        }catch{
            $failure=[InvalidOperationException]::new(
                "$($startupError.Exception.Message) Owned HLDS cleanup is unconfirmed.",$_.Exception)
            $failure.Data['LobbyCleanupUnconfirmed']=$true
            throw $failure
        }finally{if($proc){$proc.Dispose()}}
        throw $startupError
    }
}

function Get-LobbyClientPath([switch]$OwnedProbe) {
    $configured=$null
    if(!$OwnedProbe){
        $profile=Get-Cs16IntegrationProfile $root
        if($profile){$configured=$profile.Settings.client_exe}
        else {
            $settingsFile=Join-Path $root 'data/settings/cs16-practice.json'
            if([IO.File]::Exists($settingsFile)){$configured=(Read-Cs16IntegrationJson $settingsFile).client_exe}
        }
    }
    Resolve-LobbyClient $private $configured -OwnedProbe:$OwnedProbe
}
function Test-LobbySteamLibraryClient([string]$Image) {
    $Image -match '[\\/]steamapps[\\/]common[\\/]Half-Life[\\/]hl\.exe$'
}

function Assert-LobbySpectatorClient([string]$Image) {
    if(Test-LobbySteamLibraryClient $Image){throw 'Choose a compatible local spectator client outside the Steam library.'}
    Assert-Cs16IntegrationX86 $Image
    Assert-Cs16IntegrationX86 (Join-Path (Split-Path $Image -Parent) 'cstrike/dlls/mp.dll') -Dll
}

function Get-LobbySpectatorPath {
    $selected=Resolve-LobbyClient $private -Spectator
    if(!$selected){
        $selected=Get-LobbyClientPath
        if(Test-LobbySteamLibraryClient $selected){
            throw 'Select an independently qualified local client with Choose spectator client. Your ordinary session is still available.'
        }
    }
    Assert-LobbySpectatorClient $selected
    $map=$script:lobbyWitness.map_name
    if($map -cnotin 'de_dust2','de_reflex_dust2' -or $script:lobbyWitness.map_sha256 -cnotmatch '^[a-f0-9]{64}$'){
        throw 'Studio could not verify the map for the selected spectator client.'
    }
    $clientMap=Get-Cs16IntegrationChild (Split-Path $selected -Parent) "cstrike/maps/$map.bsp"
    try { Assert-Cs16IntegrationHash $clientMap $script:lobbyWitness.map_sha256 }
    catch { throw "The selected spectator client needs the exact $map map used by this server. Choose a compatible spectator client." }
    return $selected
}

function Start-PrimaryLobbyClient([string]$Image,[string]$Address,[int]$Port,[switch]$PreserveBindings) {
    if(Test-LobbySteamLibraryClient $Image){
        throw 'Open Counter-Strike yourself, then use Copy join command to join this server.'
    }
    if($ServiceRoot -and !$PreserveBindings){[void](Publish-StudioQuickJoin $Image)}
    $keys=if(!$PreserveBindings){' +exec reflexcore_lobby.cfg'}
    $argsLine="-game cstrike -windowed -w 800 -h 600 -steam -novid -condebug +clientport $($Port+1)$keys +setinfo _rcspec 0 +connect ${Address}:$Port"
    Start-Process -FilePath $Image -WorkingDirectory (Split-Path $Image) -ArgumentList $argsLine -PassThru
}
function Publish-StudioQuickJoin([string]$Image,[switch]$AlreadyConfigured) {
    if(!$script:lobbyWitness.endpoint -or (Test-LobbySteamLibraryClient $Image) -or (Test-InlineLobbyCancelled)){return $false}
    try {
        if($AlreadyConfigured){
            $binding=Join-Path (Split-Path $Image -Parent) 'cstrike/reflexcore-lobby.cfg'
            Assert-LobbyClientPath $binding
            if(![IO.File]::Exists($binding) -or (Get-Item -LiteralPath $binding).Length -gt 16384 -or
                (Get-FileHash -LiteralPath $binding).Hash -cne (Get-FileHash -LiteralPath (Join-Path $assets 'reflexcore-lobby.cfg')).Hash){
                return $false
            }
        }
        $target=Set-LobbyQuickJoinTarget $Image $script:lobbyWitness.endpoint
        $script:quickJoinTargets[$target.path]=$target
        return $true
    }catch{
        # A read-only or user-modified cfg must not prevent ordinary Join.
        return $false
    }
}
function Open-LobbyClient([ValidateSet('auto','primary','spectator','confirm','devtest')][string]$Kind='auto',[switch]$OwnedProbe,$DevPlayer) {
    if($OwnedProbe -and $Kind -ne 'primary'){throw 'A client probe requires a direct launch.'}
    $address=if($lanAddress){$lanAddress}else{'127.0.0.1'}
    $devTest=$Kind -ceq 'devtest'
    if($devTest){
        if(!$ServiceRoot -or $address -cne '127.0.0.1' -or (Test-InlineLobbyCancelled)){
            throw 'Start Dev test requires a private Studio server.'
        }
        # A refused primary launch can still be followed by a verified manual join.
        if(!$DevPlayer){$script:devRunning=$true}
    }
    $clients=@(Get-Process hl,cstrike -ErrorAction SilentlyContinue)
    try{
        $primary=@($clients | Where-Object { !$_.MainWindowTitle.StartsWith('[#]') -and
            !(Get-LobbyModulePaths $_ | Where-Object { [IO.Path]::GetFileName($_) -ieq 'SbieDll.dll' }) })
    }catch{throw 'Studio could not identify the open game. Run Studio and the ordinary CS client as the same Windows user.'}
    $preserveBindings=[bool]$script:devRunning
    if($Kind -eq 'confirm' -and !$primary.Count){throw 'The selected game closed. Choose Join Studio server again.'}
    if($Kind -in 'primary','confirm' -and $primary.Count){
        if($primary.Count -ne 1 -or $primary[0].MainWindowHandle -eq 0 -or !$primary[0].Path){
            throw 'Open one ordinary CS game window and try again. The spectator stays separate.'
        }
        $client=$primary[0]
        if($client.ProcessName -ne 'hl' -or !(Test-Path -LiteralPath (Join-Path (Split-Path $client.Path) 'cstrike/liblist.gam'))){
            throw 'The open client is not a supported Counter-Strike 1.6 installation.'
        }
        $player=if($ServiceRoot){Get-ConnectedLobbyPlayer $client $script:lobbyAddonRoot (Split-Path $ServiceRoot -Leaf)}
        if(Test-LobbySteamLibraryClient $client.Path){
            $script:joinOffer=$null
            if($player){return "Connected to player #$player at ${address}:$port. Choose T or CT."}
            if($ServiceRoot){Watch-InlineLobbyJoin $client}
            return "In your open CS window, paste the command from Copy join command to join ${address}:$port."
        }
        if($Kind -eq 'confirm'){
            $offer=$script:joinOffer
            $script:joinOffer=$null
            if(!$offer -or $offer.until -le [DateTime]::UtcNow -or $offer.pid -ne $client.Id -or
               $offer.created -ne $client.StartTime.ToUniversalTime().ToFileTimeUtc() -or $offer.path -ine $client.Path){
                throw 'The game or join offer changed. Choose Join Studio server again.'
            }
            $preserveBindings=$preserveBindings -or $offer.preserve_bindings
        }else{$script:joinOffer=$null}
        $restartKeys=if(!$preserveBindings){Set-LobbyKeysForRunningClient $client.Path $client.StartTime.ToUniversalTime() $assets}
        $quickJoin=if($ServiceRoot -and !$preserveBindings){Publish-StudioQuickJoin $client.Path}
        if($player){
            if($restartKeys){return "Connected to player #$player. New F9 keys are saved. Restart the client once and reconnect to load them."}
            return "Connected to player #$player at ${address}:$port. Join T or CT, then press F9."
        }
        if($ServiceRoot){Watch-InlineLobbyJoin $client}
        if($Kind -ne 'confirm'){
            $script:joinOffer=@{pid=$client.Id;created=$client.StartTime.ToUniversalTime().ToFileTimeUtc()
                path=$client.Path;until=[DateTime]::UtcNow.AddSeconds(45);action='restart'
                preserve_bindings=$preserveBindings}
            if($restartKeys){return "Keys saved. Choose Restart CS and join to load them and join ${address}:$port. Your current match stays open until you confirm."}
            if($quickJoin){
                return "F8 connects to ${address}:$port when the game accepts the bind. If the main menu ignores F8, choose Restart CS and join."
            }
            return "Quick join is unavailable. Choose Restart CS and join to use the verified server address."
        }
        if(!$ServiceRoot -or !(Get-OrdinaryPlayerImage $client) -or !$client.CloseMainWindow()){
            throw 'The selected client could not accept a normal close request. Close it yourself, then choose Join Studio server.'
        }
        $script:joinRestart=@{process=$client;image=$offer.path;address=$address;port=$port;until=[DateTime]::UtcNow.AddSeconds(30)
            preserve_bindings=$preserveBindings}
        return 'Confirm Quit in the selected game if prompted. Studio will reopen that client and join this server after it exits.'
    }
    if($devTest -and $script:devSpectator){
        $script:devSpectator.until=[DateTime]::UtcNow.AddSeconds(50)
        $script:devSpectator.timedOut=$false
        return 'Waiting for the existing Dev test spectator.'
    }
    if($devTest -and !$DevPlayer){
        if($primary.Count -gt 1){throw 'Use one ordinary CS window before starting Dev test.'}
        $instructions='Paste the command from Copy join command into the CS console, then choose T or CT.'
        if($primary.Count){
            if(!(Get-OrdinaryPlayerImage $primary[0])){throw 'Use a supported ordinary CS window before starting Dev test.'}
            Watch-InlineLobbyJoin $primary[0]
        }else{
            $image=Get-LobbyClientPath
            if(Test-LobbySteamLibraryClient $image){
                $instructions="Open Counter-Strike yourself. $instructions"
            }else{
                if(Get-NetUDPEndpoint -LocalPort ($port+1) -ErrorAction SilentlyContinue){throw 'The primary client UDP port is busy.'}
                $ordinary=Start-PrimaryLobbyClient $image $address $port -PreserveBindings
                try {
                    $script:devPrimary=@{pid=$ordinary.Id;created=$ordinary.StartTime.ToUniversalTime().ToFileTimeUtc();image=$image}
                    Watch-InlineLobbyJoin $ordinary
                }finally{$ordinary.Dispose()}
                $instructions='Choose T or CT after the ordinary client joins this lobby.'
            }
        }
        return $instructions
    }
    $sandbox=($devTest -or $Kind -eq 'spectator' -or ($Kind -eq 'auto' -and $clients.Count -gt 0))
    if($sandbox -and $clients.Count -gt $primary.Count){throw 'Another Sandboxie game is already open. Close it before starting a new spectator.'}
    $second=if($sandbox){Get-LobbySpectatorPath}else{Get-LobbyClientPath -OwnedProbe:$OwnedProbe}
    if(Test-LobbySteamLibraryClient $second){
        if($OwnedProbe){throw 'The automated game probe requires an independently qualified local client.'}
        return "Open Counter-Strike yourself, then use Copy join command to join ${address}:$port."
    }
    if(!$sandbox -and !$preserveBindings){Set-LobbyKeys $second $assets}
    if(!$sandbox -and !$OwnedProbe){
        $started=Start-PrimaryLobbyClient $second $address $port -PreserveBindings:$preserveBindings
        try{if($ServiceRoot){Watch-InlineLobbyJoin $started}}finally{$started.Dispose()}
        return
    }
    $clientPort=[int]$port+$(if($sandbox){2}else{1})
    $keys=if(!$sandbox -and !$preserveBindings){' +exec reflexcore_lobby.cfg'}
    $gameArgs="-game cstrike -windowed -w 800 -h 600 -steam -novid -condebug +clientport $clientPort$keys +connect ${address}:$port"
    $roleArgs=if($sandbox){'+setinfo _rcspec 1'}else{'+setinfo _rcspec 0'}
    $gameArgs=$gameArgs.Replace('+connect ',"$roleArgs +connect ")
    if($sandbox){
        $launcher=Join-Path $env:ProgramFiles 'Sandboxie-Plus/Start.exe'
        if(!(Test-Path -LiteralPath $launcher)){throw 'This game build needs Sandboxie Plus to run a second copy.'}
        if($devTest){
            $identity=Split-Path $ServiceRoot -Leaf
            if($primary.Count -ne 1 -or [string]$primary[0].Id -cne $DevPlayer.player_pid -or
               [string]$primary[0].StartTime.ToUniversalTime().ToFileTimeUtc() -cne $DevPlayer.player_created){
                return 'Join this lobby with the ordinary CS client, then choose T or CT.'
            }
            $user=Get-ConnectedLobbyPlayer $primary[0] $script:lobbyAddonRoot $identity
            $actor=Read-InlineActor $script:lobbyAddonRoot $identity
            if(!$user -or $actor.host_userid -cne [string]$user -or
               $actor.host_team -cnotin 't','ct' -or !$actor.teammate_userid -or $actor.teammate_userid -ceq '0'){
                return 'Waiting for the ordinary player and ReflexCore teammate.'
            }
            if(Get-NetUDPEndpoint -LocalPort $clientPort -ErrorAction SilentlyContinue){throw 'The spectator UDP port is busy.'}
            if(Test-InlineLobbyCancelled){return}
            $ticket=Join-Path $script:lobbyAddonRoot 'dev-spectator.txt'
            $script:devSpectator=@{image=$second;port=$clientPort;ticket=$ticket;
                started=[DateTime]::UtcNow;until=[DateTime]::UtcNow.AddSeconds(50);nextTicket=[DateTime]::MinValue}
        }
        try {
            $launch=Start-Process $launcher -WorkingDirectory (Split-Path $second) -ArgumentList ('/box:DefaultBox "'+$second+'" '+$gameArgs) -PassThru
            $launch.Dispose()
        }catch{
            if($devTest){[IO.File]::Delete($ticket);$script:devSpectator=$null}
            throw
        }
        if($devTest){return 'Sandboxie launched. Waiting for the ReflexCore spectator camera.'}
    }else{
        Start-OwnedLobbyProbeProcess $second $gameArgs -Visible
    }
}
if($SelectSpectator){
    if(!$Client){throw 'Choose the spectator hl.exe file.'}
    $image=Resolve-LobbyClient $private $Client -Spectator
    Assert-LobbySpectatorClient $image
    [void][IO.Directory]::CreateDirectory($private)
    Write-LobbyConfig (Join-Path $private 'cs16-lobby-spectator.txt') ([Text.Encoding]::UTF8.GetBytes($image))
    return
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
        [void](Get-LobbyClientPath -OwnedProbe)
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
            Set-LobbyKeys $picker.FileName $assets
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
