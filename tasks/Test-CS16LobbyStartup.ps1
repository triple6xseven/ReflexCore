#requires -Version 5.1
$ErrorActionPreference='Stop'
$root=Split-Path $PSScriptRoot -Parent
$tokens=$null
$errors=$null
$source=[Management.Automation.Language.Parser]::ParseFile((Join-Path $root 'tools/ReflexCore-CS16Lobby.ps1'),[ref]$tokens,[ref]$errors)
if($errors){throw $errors[0]}
foreach($name in 'Get-LobbySteamFailure','Get-LobbyStartupEvidence','Assert-LobbyServerHealthy','Get-LobbyFailureDialog'){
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
if($fatal.failure -notlike '*Unable to initialize Steam.*'){throw 'The primary Steam error was obscured by the shutdown assertion'}
$auth=Get-LobbyStartupEvidence ($modules+$config+"Failed to initialize authentication interface (Steam).") $session
if($auth.failure -notlike '*Failed to initialize authentication interface.*'){throw 'The primary authentication error was lost'}
$quoted=Get-LobbyStartupEvidence ($modules+$config+$round+'L 12/06/2026 - 01:10:00: "Player" say "Unable to initialize Steam."') $session
if($quoted.failure){throw 'Player chat was mistaken for a Steam failure'}
function Refuses($server,$evidence,[string]$message){
    try {Assert-LobbyServerHealthy $server $evidence}
    catch {if($_.Exception.Message -like $message){return};throw}
    throw 'The failed server was accepted'
}
Refuses ([pscustomobject]@{HasExited=$false}) $fatal '*Unable to initialize Steam.*'
Refuses ([pscustomobject]@{HasExited=$true;ExitCode=1}) $healthy '*HLDS exited (code 1)*'
if(Get-LobbyFailureDialog 0){throw 'The dialog check accepted an unowned window'}
[void](Get-LobbyFailureDialog $PID)
function Get-LobbyFailureDialog([int]$ProcessId){
    switch($ProcessId){1 {'unknown'} 3 {'steam'} 4 {'authentication'}}
}
Refuses ([pscustomobject]@{HasExited=$false;Id=1}) $healthy '*error dialog*'
Refuses ([pscustomobject]@{HasExited=$false;Id=3}) $healthy '*Unable to initialize Steam.*'
Refuses ([pscustomobject]@{HasExited=$false;Id=4}) $healthy '*Failed to initialize authentication interface.*'
Assert-LobbyServerHealthy ([pscustomobject]@{HasExited=$false;Id=2}) $healthy
'PASS: scoped startup evidence, independent round gate, Steam diagnosis from logs or owned dialogs, and unknown failure fallback.'
