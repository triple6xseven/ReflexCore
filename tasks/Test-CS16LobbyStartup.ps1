#requires -Version 5.1
param([switch]$VerifyOwnedDialog)
$ErrorActionPreference='Stop'
$root=Split-Path $PSScriptRoot -Parent
$tokens=$null
$errors=$null
$source=[Management.Automation.Language.Parser]::ParseFile((Join-Path $root 'tools/ReflexCore-CS16Lobby.ps1'),[ref]$tokens,[ref]$errors)
if($errors){throw $errors[0]}
foreach($name in 'Get-LobbySteamFailure','Get-LobbyStartupEvidence','Assert-LobbyServerHealthy','Get-LobbyFailureDialog','Stop-LobbyServer'){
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
function New-ProcessObservation([int]$Id,[switch]$Exited){
    [pscustomobject]@{Id=$Id;Exited=[bool]$Exited;ExitCode=1} |
        Add-Member ScriptMethod WaitForExit {param($Timeout) $this.Exited} -PassThru
}
Refuses ([pscustomobject]@{HasExited=$false}) $fatal '*Unable to initialize Steam.*'
Refuses (New-ProcessObservation -Exited) $healthy '*HLDS exited (code 1)*'
if(Get-LobbyFailureDialog 0){throw 'The dialog check accepted an unowned window'}
& {
    function Get-LobbyFailureDialog([int]$ProcessId){
        switch($ProcessId){1 {'unknown'} 3 {'steam'} 4 {'authentication'}}
    }
    Refuses (New-ProcessObservation 1) $healthy '*error dialog*'
    Refuses (New-ProcessObservation 3) $healthy '*Unable to initialize Steam.*'
    Refuses (New-ProcessObservation 4) $healthy '*Failed to initialize authentication interface.*'
    Assert-LobbyServerHealthy (New-ProcessObservation 2) $healthy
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
'PASS: startup evidence, exact owned process stop, and independent loopback release.'
if($VerifyOwnedDialog){'PASS: a real owned native Steam failure dialog was classified and closed with its loopback process.'}
