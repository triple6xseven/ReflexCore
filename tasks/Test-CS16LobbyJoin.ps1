#requires -Version 5.1
param([string]$Fixture)
$ErrorActionPreference='Stop'
function New-FixtureGame([string]$Image,[string]$Dll){
    # Minimal x86 PE headers. The fixture never launches either file.
    $pe=[byte[]]::new(128)
    $pe[0]=0x4d; $pe[1]=0x5a; $pe[60]=64; $pe[64]=0x50; $pe[65]=0x45; $pe[68]=0x4c; $pe[69]=1; $pe[88]=0x0b; $pe[89]=1
    [IO.File]::WriteAllBytes($Image,$pe)
    $pe[87]=0x20
    [IO.File]::WriteAllBytes($Dll,$pe)
}
if(!$Fixture){
    $testRoot=Join-Path ([IO.Path]::GetTempPath()) ('ReflexCore-LobbyJoin-'+[guid]::NewGuid().ToString('N'))
    $game=Join-Path $testRoot 'primary/cstrike'
    [void][IO.Directory]::CreateDirectory((Join-Path $game 'dlls'))
    [void][IO.Directory]::CreateDirectory((Join-Path $game 'maps'))
    try{
        [IO.File]::WriteAllText((Join-Path $game 'liblist.gam'),'game "Counter-Strike"')
        New-FixtureGame (Join-Path $testRoot 'primary/hl.exe') (Join-Path $game 'dlls/mp.dll')
        [IO.File]::WriteAllText((Join-Path $game 'maps/de_reflex_dust2.bsp'),'expected-map')
        & $PSCommandPath -Fixture $testRoot
    }finally{
        foreach($file in 'liblist.gam','reflexcore-join.cfg'){[IO.File]::Delete((Join-Path $game $file))}
        [IO.File]::Delete((Join-Path $testRoot 'primary/hl.exe'))
        [IO.File]::Delete((Join-Path $game 'dlls/mp.dll'))
        [IO.File]::Delete((Join-Path $game 'maps/de_reflex_dust2.bsp'))
        [IO.Directory]::Delete((Join-Path $game 'dlls'))
        [IO.Directory]::Delete((Join-Path $game 'maps'))
        [IO.Directory]::Delete($game)
        [IO.Directory]::Delete((Split-Path $game -Parent))
        [IO.Directory]::Delete($testRoot)
    }
    return
}
$root=Split-Path $PSScriptRoot -Parent
$tokens=$null
$parseErrors=$null
$ast=[Management.Automation.Language.Parser]::ParseFile((Join-Path $root 'tools/ReflexCore-CS16Lobby.ps1'),[ref]$tokens,[ref]$parseErrors)
if($parseErrors){throw $parseErrors[0]}
foreach($name in 'Get-LobbyLanAddress','Open-LobbyClient','Publish-StudioQuickJoin','Test-LobbySteamLibraryClient',
    'Assert-LobbySpectatorClient','Get-LobbySpectatorPath'){
    $definition=$ast.Find({param($n) $n -is [Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -ceq $name},$true)
    . ([scriptblock]::Create($definition.Extent.Text))
}
. (Join-Path $root 'tools/ReflexCore-CS16LobbyService.ps1')
. (Join-Path $root 'tools/CS16IntegrationProfile.ps1')
function Get-NetConnectionProfile {$script:profiles}
function Get-NetIPAddress {$script:addresses}
function Get-NetRoute {$script:routes}
$profiles=@([pscustomobject]@{NetworkCategory='Public';InterfaceIndex=12})
$addresses=@([pscustomobject]@{IPAddress='192.168.3.4';AddressState='Preferred';SkipAsSource=$false;InterfaceIndex=12})
$message=try{Get-LobbyLanAddress}catch{$_.Exception.Message}
if($message -notlike '*Windows marks your network Public*'){throw 'Public network was admitted or reported as a missing IP.'}
$profiles[0].NetworkCategory='Private'
if((Get-LobbyLanAddress) -cne '192.168.3.4'){throw 'Trusted physical IPv4 address was lost.'}
$profiles+=([pscustomobject]@{NetworkCategory='DomainAuthenticated';InterfaceIndex=13})
$addresses+=([pscustomobject]@{IPAddress='10.1.1.4';AddressState='Preferred';SkipAsSource=$false;InterfaceIndex=13})
$routes=@([pscustomobject]@{InterfaceIndex=12})
if((Get-LobbyLanAddress) -cne '192.168.3.4'){throw 'Trusted local-only adapter hid the active LAN.'}
$routes+=([pscustomobject]@{InterfaceIndex=13})
$message=try{Get-LobbyLanAddress}catch{$_.Exception.Message}
if($message -notlike 'Several trusted*'){throw 'Ambiguous LAN target was accepted.'}
$addresses[0].SkipAsSource=$true
if((Get-LobbyLanAddress) -cne '10.1.1.4'){throw 'SkipAsSource address was admitted.'}

$ServiceRoot=Join-Path $Fixture '0123456789abcdef0123456789abcdef'
$private=Join-Path $Fixture 'ReflexCore'
$image=Join-Path $Fixture 'primary/hl.exe'
$port=27164
$assets=Join-Path $root 'games/cs16-practice'
$now=[DateTime]::UtcNow
$ordinary=[pscustomobject]@{Id=611;ProcessName='hl';MainWindowHandle=42;MainWindowTitle='Counter-Strike';Path=$image
    StartTime=$now;HasExited=$false;CloseCalls=0}
$ordinary|Add-Member ScriptMethod CloseMainWindow {$this.CloseCalls++;return $true}
$ordinary|Add-Member ScriptMethod Dispose {}
$script:processes=@($ordinary)
$script:launches=0
$script:lobbyWitness=@{endpoint='127.0.0.1:27164'}
$script:quickJoinTargets=@{}
function Get-Process {$script:processes}
function Get-LobbyModulePaths {}
function Get-ConnectedLobbyPlayer {}
function Test-InlineLobbyCancelled {return [bool]$script:fixtureStop}
function Get-OrdinaryPlayerImage($ClientProcess){$ClientProcess.Path}
function Set-LobbyKeysForRunningClient {return $false}
function Start-PrimaryLobbyClient($Image,$Address,$Port,[switch]$PreserveBindings){
    if($Image -cne $ordinary.Path -or $Address -cne '127.0.0.1' -or $Port -ne 27164){throw 'Relaunch changed the selected client or destination.'}
    $script:launches++
    $script:primaryPreservedBindings=$PreserveBindings.IsPresent
    return $ordinary
}
$offered=Open-LobbyClient primary
if($joinOffer.action -cne 'restart' -or $offered -notlike '*F8*' -or $ordinary.CloseCalls -or $launches){throw 'An unconfirmed offer switched or closed an open game.'}
$target=Join-Path (Split-Path $image) 'cstrike/reflexcore-join.cfg'
if((Get-Content -LiteralPath $target -Tail 1) -cne 'connect 127.0.0.1:27164'){throw 'Join did not offer the exact verified destination.'}
$joinOffer.created++
$message=try{Open-LobbyClient confirm}catch{$_.Exception.Message}
if($message -notlike '*offer changed*' -or $ordinary.CloseCalls){throw 'A substituted client accepted a previous offer.'}
[void](Open-LobbyClient primary)
$requested=Open-LobbyClient confirm
if($ordinary.CloseCalls -ne 1 -or $requested -notlike '*Confirm Quit*' -or $launches){throw 'Confirmation did not wait for a normal client exit.'}
if((Update-InlineLobbyJoin $null 'session') -or $launches){throw 'Relaunch ran while the game was still open.'}
$ordinary.HasExited=$true
$processes=@()
$message=Update-InlineLobbyJoin $null 'session'
if($message -notlike '*Waiting for the server*' -or $launches -ne 1 -or $joinRestart){throw 'A requested launch was lost or reported as a verified join.'}
[void](Update-InlineLobbyJoin $null 'session')
if($launches -ne 1){throw 'The same client was launched twice.'}

$script:lobbyAddonRoot=$Fixture
$ordinary.HasExited=$false
$script:processes=@($ordinary)
$script:sandboxLaunches=0
$script:connected=$false
$script:hostTeam='none'
$script:hostUser='17'
$script:teammateUser=''
$script:sandboxAvailable=$true
$script:sandboxProbes=0
function Get-LobbyClientPath {return $image}
$fallbackMap=Join-Path $Fixture 'primary/cstrike/maps/de_reflex_dust2.bsp'
$script:lobbyWitness.map_name='de_reflex_dust2'
$script:lobbyWitness.map_sha256=(Get-FileHash $fallbackMap).Hash.ToLowerInvariant()
[IO.File]::WriteAllText($fallbackMap,'other-map')
$message=try{Get-LobbySpectatorPath}catch{$_.Exception.Message}
if($message -notlike '*exact de_reflex_dust2 map*'){throw 'The fallback spectator accepted a different server map.'}
[IO.File]::WriteAllText($fallbackMap,'expected-map')
if((Get-LobbySpectatorPath) -ine $image){throw 'The compatible fallback spectator was lost.'}
function Get-NetUDPEndpoint { if($script:primaryPortBusy){return [pscustomobject]@{LocalPort=27165}} }
function Get-ConnectedLobbyPlayer {if($script:connected){return 17}}
function Read-InlineActor {return @{host_team=$script:hostTeam;host_userid=$script:hostUser;teammate_userid=$script:teammateUser}}
function Test-Path($LiteralPath){
    if($LiteralPath -like '*Sandboxie-Plus*Start.exe'){
        $script:sandboxProbes++
        return $script:sandboxAvailable
    }
    Microsoft.PowerShell.Management\Test-Path -LiteralPath $LiteralPath
}
function Start-Process($FilePath,$WorkingDirectory,$ArgumentList,[switch]$PassThru){
    if($ArgumentList -notlike '*+setinfo _rcspec 1 +connect 127.0.0.1:27164*' -or
       $ArgumentList -match '\+(exec|unbind)' -or !$PassThru){throw 'The Dev spectator launch altered bindings or used the wrong destination.'}
    $script:sandboxLaunches++
    return $ordinary
}
$script:processes=@()
$script:primaryPortBusy=$true
$script:fixtureStop=$true
$message=try{Open-LobbyClient devtest}catch{$_.Exception.Message}
if($message -notlike '*private Studio server*' -or $script:devRunning){throw 'Stop allowed Dev test to wait for a player.'}
$script:fixtureStop=$false
$message=try{Open-LobbyClient devtest}catch{$_.Exception.Message}
if($message -notlike '*primary client UDP port is busy*' -or !$script:devRunning -or
   $script:sandboxLaunches -or $launches -ne 1){
    throw 'A primary launch refusal lost manual admission or repeated a launch.'
}
$script:primaryPortBusy=$false
$script:processes=@($ordinary)
[void](Open-LobbyClient devtest)
if(!$script:devRunning -or $script:sandboxLaunches -or $ordinary.CloseCalls -ne 1 -or $launches -ne 1){
    throw 'Dev test redirected an existing ordinary client or launched its spectator before joining.'
}
$player=@{player_pid=[string]$ordinary.Id;player_created=[string]$ordinary.StartTime.ToUniversalTime().ToFileTimeUtc()}
[void](Open-LobbyClient devtest -DevPlayer $player)
$script:connected=$true
[void](Open-LobbyClient devtest -DevPlayer $player)
$script:hostTeam='ct'
$script:teammateUser='0'
[void](Open-LobbyClient devtest -DevPlayer $player)
$script:teammateUser='18'
$stale=@{player_pid=$player.player_pid;player_created=[string]([long]$player.player_created-1)}
[void](Open-LobbyClient devtest -DevPlayer $stale)
$script:hostUser='20'
[void](Open-LobbyClient devtest -DevPlayer $player)
$script:hostUser='17'
if($script:sandboxLaunches){throw 'Dev test admitted an unjoined player, unselected team, replaced client, or changed server player.'}
[void](Open-LobbyClient devtest -DevPlayer $player)
[void](Open-LobbyClient devtest -DevPlayer $player)
if($script:sandboxLaunches -ne 1 -or !$script:devSpectator -or $script:devSpectator.port -ne ($port+2)){
    throw 'Dev test did not launch exactly one scoped spectator for the verified ordinary player.'
}
function Set-LobbyKeysForRunningClient {throw 'Joining in Dev test tried to change existing bindings.'}
function Set-LobbyKeys {throw 'Joining in Dev test tried to install keys.'}
function Publish-StudioQuickJoin {throw 'Joining in Dev test tried to publish a quick join target.'}
$script:connected=$false
$ordinary.HasExited=$false
[void](Open-LobbyClient primary)
if(!$script:joinOffer.preserve_bindings -or $ordinary.CloseCalls -ne 1){
    throw 'Dev Join did not preserve bindings and wait for confirmation.'
}
[void](Open-LobbyClient confirm)
$ordinary.HasExited=$true
$script:processes=@()
[void](Update-InlineLobbyJoin $null 'session')
if(!$script:primaryPreservedBindings -or $launches -ne 2){
    throw 'Dev Join restart lost its preserve-bindings policy.'
}
$script:devSpectator=$null
$script:processes=@()
$script:sandboxAvailable=$false
$script:sandboxProbes=0
[void](Open-LobbyClient devtest)
if($launches -ne 3 -or !$script:primaryPreservedBindings -or $script:sandboxLaunches -ne 1 -or $script:sandboxProbes){
    throw 'The ordinary Dev join did not preserve bindings independently of the optional spectator.'
}
$ordinary.HasExited=$false
$script:processes=@($ordinary)
$script:connected=$true
$message=try{Open-LobbyClient devtest -DevPlayer $player}catch{$_.Exception.Message}
if($message -notlike '*needs Sandboxie Plus*' -or $script:sandboxProbes -ne 1 -or
   $script:sandboxLaunches -ne 1 -or $ordinary.CloseCalls -ne 2 -or !$script:devRunning -or $script:devSpectator){
    throw 'An unavailable spectator changed the ordinary session or escaped its own launch check.'
}
$script:sandboxAvailable=$true

$scope=Split-Path $ServiceRoot -Leaf
$spectator=[pscustomobject]@{Id=612;MainWindowHandle=51;MainWindowTitle='[#] Counter-Strike [#]';Path=$image;
    StartTime=[DateTime]::UtcNow.AddSeconds(-1);CloseCalls=0}
$spectator|Add-Member ScriptMethod CloseMainWindow {$this.CloseCalls++;return $true}
$spectator|Add-Member ScriptMethod Dispose {}
$script:processes=@($spectator)
$script:devPrimary=$null
$script:devSpectator=@{image=$image;port=($port+2);ticket=(Join-Path $Fixture 'dev-spectator.txt');
    started=$spectator.StartTime.AddSeconds(-1);until=[DateTime]::UtcNow.AddSeconds(50)}
$script:spectatorEndpoint=$true
function Get-NetUDPEndpoint { if($script:spectatorEndpoint){[pscustomobject]@{OwningProcess=$spectator.Id}} }
function Get-LobbyModulePaths($ClientProcess){if($ClientProcess.Id -eq $spectator.Id){'SbieDll.dll'}}
$witness=Join-Path $Fixture "client-$($script:devSpectator.port).live"
try{
    $snapshot=@{actor_session=$scope;dev_spectator_port=[string]$script:devSpectator.port;teammate_userid='18'}
    $script:freshCamera=$true
    function Read-InlineActor {if($script:freshCamera){return $snapshot}}
    if((Read-InlineDevState $snapshot $scope).pid){throw 'Camera evidence admitted a process without its current client witness.'}
    [void][IO.Directory]::CreateDirectory($witness)
    try{
        if((Read-InlineDevState $snapshot $scope).pid -or $script:devSpectator.pid){throw 'A directory is not a client witness.'}
    }finally{[IO.Directory]::Delete($witness)}
    [IO.File]::WriteAllText($witness,'local-client')
    [IO.File]::SetLastWriteTimeUtc($witness,[DateTime]::UtcNow.AddMinutes(2))
    if((Read-InlineDevState $snapshot $scope).pid -or $script:devSpectator.pid){throw 'A future client witness was used.'}
    [IO.File]::SetLastWriteTimeUtc($witness,[DateTime]::UtcNow)
    $pending=$script:devSpectator
    $result=Request-InlineDevClose $scope
    if($spectator.CloseCalls -or $pending.pid -or $result -notlike '*close it yourself*'){
        throw 'Stop acquired a new process identity instead of releasing an observed one.'
    }
    $script:devSpectator=$pending
    if((Read-InlineDevState $snapshot 'different').pid){throw 'Camera crossed the worker session.'}
    $snapshot.teammate_userid='0'
    if((Read-InlineDevState $snapshot $scope).pid){throw 'Camera admitted a missing actor.'}
    $snapshot.teammate_userid='18'
    $snapshot.dev_spectator_port='0'
    $script:devSpectator.timedOut=$true
    $script:devSpectator.until=[datetime]::UtcNow.AddSeconds(-1)
    try{
        $closed=Read-InlineDevState $snapshot $scope '19'
        if($closed.pid -or $closed.retry_actor -cne '18' -or !$script:devSpectator.timedOut -or
           [IO.File]::Exists($script:devSpectator.ticket)){throw 'An obsolete actor reset the camera ticket.'}
        $script:fixtureStop=$true
        [void](Read-InlineDevState $snapshot $scope '18')
        if(!$script:devSpectator.timedOut -or [IO.File]::Exists($script:devSpectator.ticket)){throw 'Retry crossed Stop.'}
        $script:fixtureStop=$false
        $opened=Read-InlineDevState $snapshot $scope '18'
        if($opened.pid -or $script:devSpectator.timedOut -or
           [IO.File]::ReadAllText($script:devSpectator.ticket).Trim() -cne "$scope 127.0.0.1:$($script:devSpectator.port)" -or
           $script:sandboxLaunches -ne 1){throw 'Retry did not reuse the existing spectator or falsely confirmed its camera.'}
    }finally{[IO.File]::Delete($script:devSpectator.ticket);$script:fixtureStop=$false}
    $snapshot.dev_spectator_port=[string]$script:devSpectator.port
    $camera=Read-InlineDevState $snapshot $scope
    if($camera.pid -cne [string]$spectator.Id -or $camera.actor_userid -cne '18' -or
       $camera.spectator_port -cne $snapshot.dev_spectator_port){throw 'Current spectator camera lost its actor or socket.'}
    $script:spectatorEndpoint=$false
    [IO.File]::Delete($witness)
    if((Read-InlineDevState $snapshot $scope).pid){throw 'Camera reused a disconnected spectator as fresh evidence.'}
    $result=Request-InlineDevClose $scope
    if($spectator.CloseCalls -or $result -notlike '*close it yourself*'){
        throw 'A previously owned but disconnected spectator was closed without current scope.'
    }
    $script:spectatorEndpoint=$true
    [IO.File]::WriteAllText($witness,'local-client')
    $script:freshCamera=$false
    [void](Request-InlineDevClose $scope)
    if($spectator.CloseCalls){throw 'A repurposed spectator was closed on its recent client witness alone.'}
    $script:freshCamera=$true
    [void](Request-InlineDevClose $scope)
    if($spectator.CloseCalls -ne 1 -or $script:devRunning -or $script:devSpectator.pid -ne $spectator.Id){
        throw 'Normal close lost the exact currently owned spectator.'
    }
    [void](Open-LobbyClient devtest)
    if(!$script:devRunning -or $script:sandboxLaunches -ne 1){throw 'Dev retry started a second spectator.'}
    $spectator.StartTime=$spectator.StartTime.AddMilliseconds(10)
    $script:spectatorEndpoint=$true
    [IO.File]::WriteAllText($witness,'local-client')
    if((Read-InlineDevState $snapshot $scope).pid){throw 'A replacement process was admitted as the old spectator.'}
    [void](Request-InlineDevClose $scope)
    if($spectator.CloseCalls -ne 1){throw 'The replacement process was asked to close.'}
}finally{[IO.File]::Delete($witness)}
$script:devSpectator=$null
$script:devRunning=$false
$steamRoot=Join-Path $Fixture 'steamapps/common/Half-Life'
$steamGame=Join-Path $steamRoot 'cstrike'
$steamImage=Join-Path $steamRoot 'hl.exe'
$spectatorImage=Join-Path $Fixture 'spectator/hl.exe'
$spectatorGame=Join-Path $Fixture 'spectator/cstrike'
$spectatorChoice=Join-Path $private 'cs16-lobby-spectator.txt'
$primaryChoice=Join-Path $private 'cs16-lobby-client.txt'
$map=Join-Path $spectatorGame 'maps/de_reflex_dust2.bsp'
$dll=Join-Path $spectatorGame 'dlls/mp.dll'
$binding=Join-Path $spectatorGame 'userconfig.cfg'
$originalLocal=$env:LOCALAPPDATA
[void][IO.Directory]::CreateDirectory($steamGame)
try{
    [IO.File]::WriteAllText((Join-Path $steamGame 'liblist.gam'),'game "Counter-Strike"')
    [IO.File]::WriteAllText($steamImage,'fixture')
    $script:processes=@($ordinary)
    $ordinary.Path=$steamImage
    $ordinary.HasExited=$false
    $script:connected=$false
    $closeCalls=$ordinary.CloseCalls
    function Start-Process {throw 'The protected client flow attempted to launch a process'}
    function Set-LobbyKeysForRunningClient {throw 'The protected client flow attempted to write game bindings'}
    function Set-LobbyKeys {throw 'The protected client flow attempted to install game bindings'}
    function Get-LobbyClientPath {$steamImage}
    $result=Open-LobbyClient primary
    if($result -notlike '*Copy join command*' -or $joinOffer -or $ordinary.CloseCalls -ne $closeCalls){
        throw 'Studio did not preserve the open Steam game and offer a manual owned join'
    }
    $publish=$ast.Find({param($n) $n -is [Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -ceq 'Publish-StudioQuickJoin'},$true)
    . ([scriptblock]::Create($publish.Extent.Text))
    if(Publish-StudioQuickJoin $steamImage){throw 'Studio auto-published settings into the Steam client'}
    $script:devPrimary=$null
    $script:joinWatch=$null
    function Get-LobbyClientPath {throw 'Dev start examined the spectator profile before the ordinary player joined.'}
    $result=Open-LobbyClient devtest
    if($result -notlike '*Copy join command*' -or !$script:devRunning -or $script:joinWatch.pid -ne $ordinary.Id -or
       $script:joinWatch.created -ne $ordinary.StartTime.ToUniversalTime().ToFileTimeUtc() -or
       $script:devPrimary -or $script:joinOffer -or $ordinary.CloseCalls -ne $closeCalls){
        throw 'Dev test did not watch the open Steam game without taking ownership or offering a restart.'
    }
    $script:processes=@()
    function Get-LobbyClientPath {$steamImage}
    if((Open-LobbyClient primary) -notlike '*Copy join command*'){throw 'Closed Steam client was offered an automatic launch'}
    $script:devRunning=$false
    $script:joinWatch=$null
    $result=Open-LobbyClient devtest
    if($result -notlike 'Open Counter-Strike yourself.*Copy join command*' -or !$script:devRunning -or
       $script:joinWatch -or $script:devPrimary -or $script:devSpectator){
        throw 'Dev test did not wait for a closed Steam client to join manually.'
    }
    $script:processes=@($ordinary)
    $script:connected=$true
    $message=try{Open-LobbyClient devtest -DevPlayer $player}catch{$_.Exception.Message}
    if($message -notlike '*Choose spectator client*ordinary session*' -or !$script:devRunning -or
       $script:devSpectator -or $script:devPrimary -or $ordinary.CloseCalls -ne $closeCalls){
        throw 'An unsupported spectator was accepted or its refusal changed the ordinary session.'
    }
    [void](Request-InlineDevClose $scope)
    if($script:devRunning -or $ordinary.CloseCalls -ne $closeCalls){throw 'Dev Stop closed a manually opened Steam game.'}
    $launch=$ast.Find({param($n) $n -is [Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -ceq 'Start-PrimaryLobbyClient'},$true)
    . ([scriptblock]::Create($launch.Extent.Text))
    $message=try{Start-PrimaryLobbyClient $steamImage '127.0.0.1' 27164}catch{$_.Exception.Message}
    if($message -notlike '*Open Counter-Strike yourself*'){throw 'Direct Steam launch guard did not apply'}

    $env:LOCALAPPDATA=$Fixture
    [void][IO.Directory]::CreateDirectory($private)
    [IO.File]::WriteAllText($primaryChoice,$steamImage)
    $message=try{& (Join-Path $root 'tools/ReflexCore-CS16Lobby.ps1') -SelectSpectator -Client $steamImage}catch{$_.Exception.Message}
    if($message -notlike '*outside the Steam library*' -or [IO.File]::Exists($spectatorChoice)){
        throw 'Spectator selection accepted the ordinary Steam client.'
    }
    [void][IO.Directory]::CreateDirectory((Split-Path $dll -Parent))
    [void][IO.Directory]::CreateDirectory((Split-Path $map -Parent))
    [IO.File]::WriteAllText((Join-Path $spectatorGame 'liblist.gam'),'game "Counter-Strike"')
    $bindingBefore='bind F9 fixture_action'
    [IO.File]::WriteAllText($binding,$bindingBefore)
    New-FixtureGame $spectatorImage $dll
    $workerPath=Join-Path $root 'tools/ReflexCore-CS16Lobby.ps1'
    foreach($conflict in @(@{Probe=$true},@{ServiceRoot=$Fixture},@{OwnerMatchPerTeam=1},@{OwnerMatchT=1;OwnerMatchCT=2})){
        $message=try{& $workerPath -SelectSpectator -Client $spectatorImage @conflict}catch{$_.Exception.Message}
        if($message -notlike '*Choose the spectator client separately*' -or [IO.File]::Exists($spectatorChoice)){
            throw 'Mixed worker and spectator setup modes must not change the selected client.'
        }
    }
    & $workerPath -SelectSpectator -Client $spectatorImage
    if((Resolve-LobbyClient $private) -ine $steamImage -or (Resolve-LobbyClient $private -Spectator) -ine $spectatorImage -or
       @(Get-ChildItem -LiteralPath $spectatorGame -Filter '*.cfg' -File).Count -ne 1 -or
       [IO.File]::ReadAllText($binding) -cne $bindingBefore){
        throw 'Saving the spectator changed the primary choice or wrote game bindings.'
    }
    [IO.File]::WriteAllText($map,'expected-map')
    $script:lobbyWitness.map_name='de_reflex_dust2'
    $script:lobbyWitness.map_sha256=(Get-FileHash -LiteralPath $map).Hash.ToLowerInvariant()
    [IO.File]::WriteAllText($map,'changed-map')
    $message=try{Get-LobbySpectatorPath}catch{$_.Exception.Message}
    if($message -notlike '*exact de_reflex_dust2 map*'){throw 'Spectator selection ignored the active map identity.'}
    [IO.File]::WriteAllText($map,'expected-map')
    $script:devRunning=$true
    $script:sandboxLaunches=0
    function Get-NetUDPEndpoint {}
    function Read-InlineActor {return @{host_team='ct';host_userid='17';teammate_userid='18'}}
    function Start-Process($FilePath,$WorkingDirectory,$ArgumentList,[switch]$PassThru){
        if($FilePath -notlike '*Sandboxie-Plus*Start.exe' -or $WorkingDirectory -ine (Split-Path $spectatorImage) -or
           !$ArgumentList.StartsWith('/box:DefaultBox "'+$spectatorImage+'" ') -or
           $ArgumentList -notlike '*+clientport 27166 +setinfo _rcspec 1 +connect 127.0.0.1:27164' -or
           $ArgumentList -match '\+(exec|unbind)' -or !$PassThru){throw 'The spectator launch used the wrong identity or altered bindings.'}
        $script:sandboxLaunches++
        return $ordinary
    }
    [void](Open-LobbyClient devtest -DevPlayer $player)
    [void](Open-LobbyClient devtest -DevPlayer $player)
    if($script:sandboxLaunches -ne 1 -or $script:devSpectator.image -ine $spectatorImage -or
       $script:devPrimary -or $ordinary.CloseCalls -ne $closeCalls -or [IO.File]::ReadAllText($binding) -cne $bindingBefore){
        throw 'The separate spectator did not start once alongside the manually opened Steam client.'
    }
}finally{
    $env:LOCALAPPDATA=$originalLocal
    foreach($path in $spectatorChoice,$primaryChoice,$spectatorImage,$map,$dll,$binding,(Join-Path $spectatorGame 'liblist.gam')){[IO.File]::Delete($path)}
    foreach($path in (Split-Path $map -Parent),(Split-Path $dll -Parent),$spectatorGame,(Split-Path $spectatorGame -Parent),$private){
        if([IO.Directory]::Exists($path)){[IO.Directory]::Delete($path)}
    }
    [IO.File]::Delete((Join-Path $steamGame 'liblist.gam'))
    [IO.File]::Delete($steamImage)
    [IO.Directory]::Delete($steamGame)
    [IO.Directory]::Delete($steamRoot)
    [IO.Directory]::Delete((Split-Path $steamRoot -Parent))
    [IO.Directory]::Delete((Join-Path $Fixture 'steamapps'))
}
'PASS: trusted IPv4 admission, guarded custom join, manual Steam join, Dev player and actor admission, separate spectator selection and scoped spectator restart.'
