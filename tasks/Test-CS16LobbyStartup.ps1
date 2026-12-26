#requires -Version 5.1
param([switch]$VerifyOwnedDialog)
$ErrorActionPreference='Stop'
$root=Split-Path $PSScriptRoot -Parent
$tokens=$null
$errors=$null
$source=[Management.Automation.Language.Parser]::ParseFile((Join-Path $root 'tools/ReflexCore-CS16Lobby.ps1'),[ref]$tokens,[ref]$errors)
if($errors){throw $errors[0]}
foreach($name in 'Get-LobbySteamFailure','Get-LobbySteamRegistrationHint','Get-LobbyStartupEvidence','Assert-LobbyServerHealthy','Get-LobbyFailureDialog','Stop-LobbyServer'){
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
$owner=Get-LobbyStartupEvidence ($modules+$config+$round) $session -OwnerMatch
$ownerFatal=Get-LobbyStartupEvidence 'FATAL ERROR (shutting down): Unable to initialize Steam.' $session -OwnerMatch
if($owner.failure -or $owner.round -or $owner.configured -or !$ownerFatal.steamFailure -or $ownerFatal.failure -cne $fatal.failure){
    throw 'The owner path must preserve fatal errors without using lobby round evidence.'
}
function Refuses($server,$evidence,[string]$message,[switch]$Starting,[string]$ClientPath){
    try {Assert-LobbyServerHealthy $server $evidence -Starting:$Starting -ClientPath $ClientPath}
    catch {if($_.Exception.Message -like $message){return};throw}
    throw 'The failed server was accepted'
}
function New-ProcessObservation([int]$Id,[switch]$Exited,[int]$ExitCode=1){
    [pscustomobject]@{Id=$Id;Exited=[bool]$Exited;ExitCode=$ExitCode} |
        Add-Member ScriptMethod WaitForExit {param($Timeout) $this.Exited} -PassThru
}
Refuses (New-ProcessObservation -Exited -ExitCode -1) $fatal '*Unable to initialize Steam.*'
Refuses (New-ProcessObservation -Exited) $healthy '*HLDS exited (code 1)*'
if(Get-LobbyFailureDialog 0){throw 'The dialog check accepted an unowned window'}
& {
    function Get-LobbyFailureDialog([int]$ProcessId){
        switch($ProcessId){1 {'unknown'} 3 {'steam'} 4 {'authentication'} 5 {'filesystem_mount_assertion'}}
    }
    Refuses (New-ProcessObservation 1) $healthy '*error dialog*'
    Refuses (New-ProcessObservation 3) $healthy '*Unable to initialize Steam.*'
    Refuses (New-ProcessObservation 4) $healthy '*Failed to initialize authentication interface.*'
    Refuses (New-ProcessObservation 5) $healthy '*filesystem_stdio.dll assertion (line 84, !m_bMounted)*'
    $combined=$null
    try{Assert-LobbyServerHealthy (New-ProcessObservation 5) $fatal}catch{$combined=$_.Exception}
    if(!$combined -or $combined.Message -notlike '*Unable to initialize Steam.*filesystem_stdio.dll assertion*' -or
       $combined.Data['LobbyDiagnosticId'] -cne 'filesystem_mount_assertion'){
        throw 'An owned shutdown assertion obscured the primary Steam failure or lost its diagnostic identifier.'
    }
    Assert-LobbyServerHealthy (New-ProcessObservation 2) $healthy
}
& {
    function Get-LobbyFailureDialog([int]$ProcessId){
        switch($ProcessId){1 {'steam'} 3 {'unknown'}}
    }
    $script:registrationReads=0
    $script:registeredLibrary='C:/Fixture/Chosen CS/steamclient.dll'
    function Get-ItemPropertyValue($LiteralPath,$Name,$ErrorAction){
        if($Name -ceq 'SteamClientDll' -and $LiteralPath -like '*\ActiveProcess'){
            $script:registrationReads++
            if($null -eq $script:registeredLibrary){throw 'Registration unavailable in fixture'}
            return $script:registeredLibrary
        }
        if($Name -ceq 'InstallPath' -and $LiteralPath -like 'HKLM:*\Valve\Steam'){
            return 'C:\Fixture\Official Steam'
        }
        throw 'Unexpected registry access in startup diagnostic'
    }
    $client='c:\fixture\Chosen CS\hl.exe'
    Assert-LobbyServerHealthy (New-ProcessObservation 2) $healthy -Starting -ClientPath $client
    Refuses (New-ProcessObservation 2 -Exited -ExitCode 1) $healthy '*HLDS exited (code 1)*' -Starting -ClientPath $client
    Refuses (New-ProcessObservation 3) $healthy '*HLDS opened an error dialog*' -Starting -ClientPath $client
    $generic=Get-LobbyStartupEvidence ($modules+$config+'FATAL ERROR: missing file') $session
    Refuses (New-ProcessObservation 2) $generic '*fatal engine error*' -Starting -ClientPath $client
    Refuses (New-ProcessObservation 2 -Exited -ExitCode -1) $healthy '*HLDS exited (code -1)*'
    Refuses (New-ProcessObservation 1) $healthy '*Unable to initialize Steam.*'
    if($script:registrationReads){throw 'Registry was read outside a qualifying startup failure'}

    $hint='*Windows points to the selected CS folder for its Steam provider. Check the official Steam installation before retrying.*'
    Refuses (New-ProcessObservation 2 -Exited -ExitCode -1) $healthy ('*HLDS exited (code -1). '+$hint.TrimStart('*')) -Starting -ClientPath $client
    Refuses (New-ProcessObservation 1) $healthy ('*Unable to initialize Steam. '+$hint.TrimStart('*')) -Starting -ClientPath $client
    Refuses (New-ProcessObservation 2) $auth ('*Failed to initialize authentication interface. '+$hint.TrimStart('*')) -Starting -ClientPath $client
    if($script:registrationReads -ne 3){throw 'Expected one registry read per qualifying startup failure'}

    $script:registeredLibrary='c:/fixture/official steam/steamclient.dll'
    if((Get-LobbySteamRegistrationHint $client) -notlike '*points to the installed Steam desktop library*'){
        throw 'Official Steam path readback was misclassified'
    }
    $script:registeredLibrary='C:\Fixture\Chosen CS Backup\steamclient.dll'
    if((Get-LobbySteamRegistrationHint $client) -like '*selected CS folder*'){
        throw 'A similar directory name was mistaken for the configured client'
    }
    $script:registeredLibrary='..\Steam\steamclient.dll'
    if((Get-LobbySteamRegistrationHint $client) -notlike '*no usable Steam library path*'){
        throw 'A relative registration escaped path validation'
    }
    $script:registeredLibrary=$null
    if((Get-LobbySteamRegistrationHint $client) -notlike '*could not be read*'){
        throw 'The original startup diagnostic could be masked by a registry read error'
    }
}
$readyPath=Join-Path ([IO.Path]::GetTempPath()) ('ReflexLobbyExit-'+[guid]::NewGuid().ToString('N')+'.txt')
$command=@'
$ErrorActionPreference='Stop'
$udp=[Net.Sockets.UdpClient]::new([Net.IPEndPoint]::new([Net.IPAddress]::Loopback,0))
try {
    [IO.File]::WriteAllText('__RECEIPT__',[string]$udp.Client.LocalEndPoint.Port)
    if(__DIALOG__){
        Add-Type -AssemblyName System.Windows.Forms
        [void][Windows.Forms.MessageBox]::Show('Unable to initialize Steam. !m_bMounted','Owned HLDS failure fixture')
    }else{
        Start-Sleep -Seconds 30
    }
}finally{$udp.Dispose()}
'@
$command=$command.Replace('__RECEIPT__',$readyPath.Replace("'","''")).Replace('__DIALOG__',('$'+[string][bool]$VerifyOwnedDialog))
$encoded=[Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($command))
$child=Start-Process -FilePath (Join-Path $PSHOME 'powershell.exe') -ArgumentList "-NoProfile -EncodedCommand $encoded" -WindowStyle Hidden -PassThru
try{
    [void]$child.Handle
    $timer=[Diagnostics.Stopwatch]::StartNew()
    $port=0
    do{
        if([IO.File]::Exists($readyPath)){
            $port=0
            try{[void][int]::TryParse([IO.File]::ReadAllText($readyPath),[ref]$port)}catch [IO.IOException]{}
            if($port -gt 0 -and (!$VerifyOwnedDialog -or (Get-LobbyFailureDialog $child.Id) -ceq 'steam')){break}
        }
        Start-Sleep -Milliseconds 100
    }while(!$child.WaitForExit(0) -and $timer.Elapsed.TotalSeconds -lt 8)
    if(!$port){throw 'Owned startup fixture did not publish its loopback port.'}
    $listener=@(Get-NetUDPEndpoint -LocalPort $port -ErrorAction SilentlyContinue)
    if($listener.Count -ne 1 -or $listener[0].OwningProcess -ne $child.Id -or $listener[0].LocalAddress -ne '127.0.0.1'){
        throw 'Owned startup fixture did not establish its loopback endpoint.'
    }
    if($VerifyOwnedDialog){Refuses $child $healthy '*Unable to initialize Steam.*'}
    Stop-LobbyServer $child $port
    if(!$child.WaitForExit(0) -or (Get-NetUDPEndpoint -LocalPort $port -ErrorAction SilentlyContinue) -or
        ($VerifyOwnedDialog -and (Get-LobbyFailureDialog $child.Id))){
        throw 'The owned process, socket or dialog remained after cleanup.'
    }
    # An already signaled process alone is insufficient if UDP still reports its owner.
    & {
        function Get-NetUDPEndpoint { [pscustomobject]@{LocalPort=$port;OwningProcess=$child.Id} }
        $blocked=$false
        try{Stop-LobbyServer $child $port}catch{if($_.Exception.Message -like '*endpoint is still present*'){$blocked=$true}else{throw}}
        if(!$blocked){throw 'A reported owned listener was mistaken for complete cleanup.'}
    }
}finally{
    if(!$child.WaitForExit(0)){$child.Kill();[void]$child.WaitForExit(3000)}
    $child.Dispose()
    [IO.File]::Delete($readyPath)
}
'PASS: startup evidence, post-failure Steam registration guidance, exact owned process stop, and independent loopback release.'
if($VerifyOwnedDialog){'PASS: a real owned native Steam failure dialog was classified and closed with its loopback process.'}
