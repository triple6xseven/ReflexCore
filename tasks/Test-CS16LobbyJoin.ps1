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
    & (Join-Path $PSScriptRoot 'Test-CS16SpectatorOwner.ps1')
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
function Start-PrimaryLobbyClient($Image,$Address,$Port){
    if($Image -cne $ordinary.Path -or $Address -cne '127.0.0.1' -or $Port -ne 27164){throw 'Relaunch changed the selected client or destination.'}
    $script:launches++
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

$steamRoot=Join-Path $Fixture 'steamapps/common/Half-Life'
$steamGame=Join-Path $steamRoot 'cstrike'
$steamImage=Join-Path $steamRoot 'hl.exe'
[void][IO.Directory]::CreateDirectory($steamGame)
try{
    [IO.File]::WriteAllText((Join-Path $steamGame 'liblist.gam'),'game "Counter-Strike"')
    $script:processes=@($ordinary)
    $ordinary.Path=$steamImage
    $ordinary.HasExited=$false
    $closeCalls=$ordinary.CloseCalls
    function Start-Process {throw 'The protected client flow attempted to launch a process'}
    function Set-LobbyKeysForRunningClient {throw 'The protected client flow attempted to write game bindings'}
    function Set-LobbyKeys {throw 'The protected client flow attempted to install game bindings'}
    function Get-LobbyClientPath {$steamImage}
    $result=Open-LobbyClient primary
    if($result -notlike '*Copy join command*' -or $joinOffer -or $ordinary.CloseCalls -ne $closeCalls){
        throw 'Studio did not preserve the open Steam game and offer a manual owned join'
    }
    if(Publish-StudioQuickJoin $steamImage){throw 'Studio auto-published settings into the Steam client'}
    $script:processes=@()
    if((Open-LobbyClient primary) -notlike '*Copy join command*'){throw 'Closed Steam client was offered an automatic launch'}
    $message=try{Open-LobbyClient devtest}catch{$_.Exception.Message}
    if($message -notlike '*independently qualified local spectator*'){throw 'Unqualified automatic Dev client launch was accepted'}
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
'PASS: trusted IPv4 admission, exact-client join, isolated relaunch, and manual Steam-library join without process or binding changes.'
