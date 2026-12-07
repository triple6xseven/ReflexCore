#requires -Version 5.1
param([string]$Fixture)
$ErrorActionPreference='Stop'
if(!$Fixture){
    $testRoot=Join-Path ([IO.Path]::GetTempPath()) ('ReflexCore-LobbyJoin-'+[guid]::NewGuid().ToString('N'))
    $game=Join-Path $testRoot 'primary/cstrike'
    [void][IO.Directory]::CreateDirectory($game)
    try{
        [IO.File]::WriteAllText((Join-Path $game 'liblist.gam'),'game "Counter-Strike"')
        & $PSCommandPath -Fixture $testRoot
    }finally{
        foreach($file in 'liblist.gam','reflexcore-join.cfg'){[IO.File]::Delete((Join-Path $game $file))}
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
foreach($name in 'Get-LobbyLanAddress','Open-LobbyClient','Publish-StudioQuickJoin','Test-LobbySteamLibraryClient'){
    $definition=$ast.Find({param($n) $n -is [Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -ceq $name},$true)
    . ([scriptblock]::Create($definition.Extent.Text))
}
. (Join-Path $root 'tools/ReflexCore-CS16LobbyService.ps1')
. (Join-Path $root 'tools/CS16ClientBindings.ps1')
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
function Test-InlineLobbyCancelled {return $false}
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
function Get-NetUDPEndpoint {}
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
    [IO.File]::WriteAllText($witness,'local-client')
    if((Read-InlineDevState $snapshot 'different').pid){throw 'Camera crossed the worker session.'}
    $snapshot.teammate_userid='0'
    if((Read-InlineDevState $snapshot $scope).pid){throw 'Camera admitted a missing actor.'}
    $snapshot.teammate_userid='18'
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
    [IO.File]::WriteAllText($witness,'replacement')
    if((Read-InlineDevState $snapshot $scope).pid){throw 'A replacement process was admitted as the old spectator.'}
    [void](Request-InlineDevClose $scope)
    if($spectator.CloseCalls -ne 1){throw 'The replacement process was asked to close.'}
}finally{[IO.File]::Delete($witness)}
$script:devSpectator=$null
$script:devRunning=$false
$steamRoot=Join-Path $Fixture 'steamapps/common/Half-Life'
$steamGame=Join-Path $steamRoot 'cstrike'
$steamImage=Join-Path $steamRoot 'hl.exe'
[void][IO.Directory]::CreateDirectory($steamGame)
try{
    [IO.File]::WriteAllText((Join-Path $steamGame 'liblist.gam'),'game "Counter-Strike"')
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
    if($message -notlike '*independently qualified local client*ordinary session*' -or !$script:devRunning -or
       $script:devSpectator -or $script:devPrimary -or $ordinary.CloseCalls -ne $closeCalls){
        throw 'An unsupported spectator was accepted or its refusal changed the ordinary session.'
    }
    [void](Request-InlineDevClose $scope)
    if($script:devRunning -or $ordinary.CloseCalls -ne $closeCalls){throw 'Dev Stop closed a manually opened Steam game.'}
    $launch=$ast.Find({param($n) $n -is [Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -ceq 'Start-PrimaryLobbyClient'},$true)
    . ([scriptblock]::Create($launch.Extent.Text))
    $message=try{Start-PrimaryLobbyClient $steamImage '127.0.0.1' 27164}catch{$_.Exception.Message}
    if($message -notlike '*Open Counter-Strike yourself*'){throw 'Direct Steam launch guard did not apply'}
}finally{
    [IO.File]::Delete((Join-Path $steamGame 'liblist.gam'))
    [IO.Directory]::Delete($steamGame)
    [IO.Directory]::Delete($steamRoot)
    [IO.Directory]::Delete((Split-Path $steamRoot -Parent))
    [IO.Directory]::Delete((Join-Path $Fixture 'steamapps'))
}
'PASS: trusted IPv4 admission, guarded custom join, manual Steam join, Dev player and actor admission, and scoped spectator restart.'
