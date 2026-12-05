#requires -Version 5.1
$ErrorActionPreference='Stop'
$root=Split-Path $PSScriptRoot -Parent
$tokens=$null
$errors=$null
$source=[Management.Automation.Language.Parser]::ParseFile((Join-Path $root 'tools/ReflexCore-CS16Lobby.ps1'),[ref]$tokens,[ref]$errors)
if($errors){throw $errors[0]}
foreach($name in 'Get-LobbyStartupEvidence','Assert-LobbyServerHealthy','Test-LobbyFailureDialog','Assert-LobbySteamRunning'){
    $node=$source.Find({param($n) $n -is [Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -ceq $name},$true)
    if(!$node){throw "Missing startup function $name"}
    . ([scriptblock]::Create($node.Extent.Text))
}
$session='ee062ad1475c49e1af33ac65effffeff'
$modules="YaPB RUN`nReflexCore Local Lobby 1.8 running`n"
$config="REFLEX_LOBBY_CONFIG_$session`n"
$round="VAC secure mode disabled.`nWorld triggered `"Round_Start`"`n"
$waiting=Get-LobbyStartupEvidence ($modules+$config) $session
if(!$waiting.actor -or !$waiting.yapb -or !$waiting.configured -or $waiting.engine -or $waiting.round){throw 'Modules were mistaken for engine readiness'}
$previous=Get-LobbyStartupEvidence ($round+$modules+$config) $session
if($previous.engine -or $previous.round){throw 'Previous engine readiness leaked into this startup'}
$healthy=Get-LobbyStartupEvidence ($modules+$config+$round+'GameConfig CRC mismatch for engine') $session
if(!$healthy.engine -or !$healthy.round -or $healthy.failure){throw 'Known nonfatal CRC warning hid the round evidence'}
$fatal=Get-LobbyStartupEvidence ($modules+$config+$round+'FATAL ERROR (shutting down): Unable to initialize Steam. !m_bMounted') $session
if($fatal.failure -notlike '*could not initialize Steam*'){throw 'The primary Steam error was obscured by the shutdown assertion'}
function Refuses($server,$evidence,[string]$message){
    try {Assert-LobbyServerHealthy $server $evidence}
    catch {if($_.Exception.Message -like $message){return};throw}
    throw 'The failed server was accepted'
}
Refuses ([pscustomobject]@{HasExited=$false}) $fatal '*could not initialize Steam*'
Refuses ([pscustomobject]@{HasExited=$true;ExitCode=1}) $healthy '*HLDS exited (code 1)*'
if(Test-LobbyFailureDialog 0){throw 'The dialog check accepted an unowned window'}
function Test-LobbyFailureDialog([int]$ProcessId){return $ProcessId -eq 1}
Refuses ([pscustomobject]@{HasExited=$false;Id=1}) $healthy '*error dialog*'
Assert-LobbyServerHealthy ([pscustomobject]@{HasExited=$false;Id=2}) $healthy
$steamSession=[Diagnostics.Process]::GetCurrentProcess().SessionId
function Get-ItemProperty { param($LiteralPath,$Name,$ErrorAction) @{SteamPath='C:\FixtureSteam'} }
function Get-Process { param($Name,$ErrorAction) $script:steamFixture }
$script:steamFixture=[pscustomobject]@{SessionId=$steamSession;Path='C:\Other\Steam.exe'}
Add-Member -InputObject $steamFixture -MemberType ScriptMethod -Name Dispose -Value {}
try{Assert-LobbySteamRunning;throw 'Unregistered Steam image was accepted'}
catch{if($_.Exception.Message -notlike 'Open the Steam desktop app*'){throw}}
$steamFixture.Path='C:\FixtureSteam\Steam.exe'
$steamFixture.SessionId=$steamSession+1
try{Assert-LobbySteamRunning;throw 'Steam in another session was accepted'}
catch{if($_.Exception.Message -notlike 'Open the Steam desktop app*'){throw}}
$steamFixture.SessionId=$steamSession
Assert-LobbySteamRunning
'PASS: scoped readiness, fatal precedence, owned exit, dialog refusal and Steam session verification.'
