#requires -Version 5.1
$ErrorActionPreference='Stop'
$runtime=Split-Path $PSScriptRoot -Parent
$launcher=Join-Path $runtime 'tools/ReflexCore-CS16Lobby.ps1'
$originalLocal=$env:LOCALAPPDATA
$temp=[IO.Path]::GetFullPath([IO.Path]::GetTempPath()).TrimEnd('\')
$token=[guid]::NewGuid().ToString('N')
$fixture=Join-Path $temp ('ReflexCore-ClientKeys-'+$token)
$client=Join-Path $fixture 'hl.exe'
$game=Join-Path $fixture 'cstrike'
$names=@('config.cfg','userconfig.cfg','reflexcore-lobby.cfg','reflexcore_lobby.cfg')
function Assert-KeyTest([bool]$Value,[string]$Message){if(!$Value){throw $Message}}
try{
    $env:LOCALAPPDATA=Join-Path $fixture 'appdata'
    [void][IO.Directory]::CreateDirectory($game)
    [IO.File]::WriteAllText($client,'disposable client identity')
    [IO.File]::WriteAllText((Join-Path $game 'liblist.gam'),'game "Counter-Strike"')
    . (Join-Path $runtime 'tools/CS16ClientBindings.ps1')
    $junction=Join-Path $fixture 'linked-client'
    $null=New-Item -ItemType Junction -Path $junction -Target $game
    try {
        $blocked=$false
        try { Assert-LobbyClientPath (Join-Path $junction 'not-created/yet.cfg') }
        catch { $blocked=$_.Exception.Message -like '*linked configuration*' }
        Assert-KeyTest $blocked 'An absent file under a linked directory passed the client path check.'
        Assert-LobbyClientPath (Join-Path $game 'not-created/yet.cfg')
    } finally {
        if([IO.File]::GetAttributes($junction) -band [IO.FileAttributes]::ReparsePoint){
            [IO.Directory]::Delete($junction)
        }
    }
    $choices=Join-Path $env:LOCALAPPDATA 'ReflexCore'
    $copy=Join-Path $choices 'CS16ReplayClient/hl.exe'
    $copyGame=Join-Path (Split-Path $copy) 'cstrike'
    [void][IO.Directory]::CreateDirectory($copyGame)
    [IO.File]::Copy($client,$copy)
    [IO.File]::Copy((Join-Path $game 'liblist.gam'),(Join-Path $copyGame 'liblist.gam'))
    $replay=Join-Path $choices 'cs16-replay-client.txt'
    $lobby=Join-Path $choices 'cs16-lobby-client.txt'
    $missing=$false
    try { [void](Resolve-LobbyClient $choices) } catch { $missing=$_.Exception.Message -like '*Choose the primary CS client*' }
    Assert-KeyTest $missing 'The unselected replay fixture was used as the player installation.'
    [IO.File]::WriteAllText($replay,$client)
    Assert-KeyTest ((Resolve-LobbyClient $choices) -ieq $client) 'The replay fixture displaced the saved real game.'
    Assert-KeyTest ((Resolve-LobbyClient $choices -OwnedProbe) -ieq $copy) 'The engine probe selected the operator installation.'
    [IO.File]::WriteAllText($lobby,$copy)
    Assert-KeyTest ((Resolve-LobbyClient $choices) -ieq $copy) 'The explicit lobby choice was ignored.'
    Assert-KeyTest ((Resolve-LobbyClient $choices $client) -ieq $client) 'The configured client identity was ignored.'
    [IO.File]::WriteAllText($lobby,(Join-Path $fixture 'missing/hl.exe'))
    $missing=$false
    try { [void](Resolve-LobbyClient $choices) } catch { $missing=$_.Exception.Message -like '*installation is unavailable*' }
    Assert-KeyTest $missing 'The missing primary selection silently changed clients.'
    [IO.File]::Delete($lobby)
    $before=@{}
    foreach($name in $names){
        $file=Join-Path $game $name
        $bytes=[Text.Encoding]::GetEncoding(1252).GetBytes(("// "+[char]0xE9+" "+$name+"`r`nbind F9 old_action"))
        [IO.File]::WriteAllBytes($file,$bytes)
        $before[$name]=(Get-FileHash -LiteralPath $file).Hash
    }
    & $launcher -InstallKeys -Client $client
    foreach($name in $names){
        $backup=(Join-Path $game $name)+'.reflex-'+$before[$name]+'.bak'
        Assert-KeyTest ((Get-FileHash -LiteralPath $backup).Hash -ceq $before[$name]) ('Original backup mismatch: '+$name)
    }
    $cfg=Join-Path $game 'userconfig.cfg'
    [byte[]]$result=[IO.File]::ReadAllBytes($cfg)
    $original=[IO.File]::ReadAllBytes(($cfg+'.reflex-'+$before['userconfig.cfg']+'.bak'))
    Assert-KeyTest ([Convert]::ToBase64String($result,0,$original.Length) -ceq [Convert]::ToBase64String($original)) 'User binding bytes changed.'
    $expected=(Get-FileHash -LiteralPath (Join-Path $runtime 'games/cs16-practice/reflexcore-lobby.cfg')).Hash
    Assert-KeyTest ((Get-FileHash -LiteralPath (Join-Path $game 'reflexcore-lobby.cfg')).Hash -ceq $expected) 'Published bindings were not selected.'
    $f9=@(Get-Content -LiteralPath (Join-Path $game 'reflexcore-lobby.cfg') | Where-Object {$_ -match '^\s*bind\s+"?F9"?\s'})
    Assert-KeyTest ($f9.Count -eq 1 -and $f9[0] -cmatch '^bind "F9" "rc_pilot"\s*$') 'The installed F9 binding must issue exactly one player command.'
    $module=[IO.File]::ReadAllText((Join-Path $runtime 'games/cs16-practice/reflexcore_lobby.sma'))
    foreach($command in 'rc_pilot','rc_lobby_enable'){
        $registered=[regex]::Matches($module,('(?m)^\s*register_clcmd\("'+$command+'",\s*"([^"]+)"\);'))
        Assert-KeyTest ($registered.Count -eq 1 -and $registered[0].Groups[1].Value -ceq 'toggle_pilot') ('Unexpected current or legacy F9 handler: '+$command)
    }
    Assert-KeyTest ([IO.File]::ReadAllText((Join-Path $game 'reflexcore_lobby.cfg')).Trim() -ceq 'exec reflexcore-lobby.cfg') 'GoldSrc startup did not get a compatible cfg entry point.'
    $f8=@(Get-Content -LiteralPath (Join-Path $game 'reflexcore-lobby.cfg') | Where-Object {$_ -match '^\s*bind\s+"?F8"?\s'})
    Assert-KeyTest ($f8.Count -eq 1 -and $f8[0] -cmatch '^bind "F8" "exec reflexcore-join.cfg"\s*$') 'The quick-join binding must dispatch a local client config.'
    $quickJoin=Join-Path $game 'reflexcore-join.cfg'
    Assert-KeyTest ([IO.File]::ReadAllText($quickJoin).Trim() -ceq (Get-LobbyQuickJoinUnavailable)) 'A fresh client did not get an unavailable-server message.'
    Assert-KeyTest ((Get-FileHash -LiteralPath (Join-Path $game 'config.cfg')).Hash -ceq $before['config.cfg']) 'Current config changed.'
    & $launcher -InstallKeys -Client $client
    Assert-KeyTest (@(Get-ChildItem -LiteralPath $game -Filter '*.bak').Count -eq $names.Count) 'Reinstall produced duplicate backups.'
    Assert-KeyTest (@(Select-String -LiteralPath $cfg -Pattern '^exec reflexcore-lobby\.cfg$').Count -eq 1) 'Expected one key loader.'
    $bad=(Join-Path $game 'config.cfg')+'.reflex-'+$before['config.cfg']+'.bak'
    [IO.File]::WriteAllText($bad,'damaged previous backup')
    $blocked=$false
    try{& $launcher -InstallKeys -Client $client}catch{$blocked=$_.Exception.Message -like '*saved client backup differs*'}
    Assert-KeyTest $blocked 'Install accepted a corrupted backup.'
    foreach($invalid in '8.8.8.8:27164','127.0.0.2:27164','127.1:27164','127.0.0.1:027164','127.0.0.1:0','127.0.0.1:65536','127.0.0.1:27164;quit'){
        $blocked=$false
        try{[void](Set-LobbyQuickJoinTarget $client $invalid)}catch{$blocked=$_.Exception.Message -like '*verified local join address*'}
        Assert-KeyTest $blocked ('Unsafe quick-join address accepted: '+$invalid)
    }
    Assert-KeyTest ([IO.File]::ReadAllText($quickJoin).Trim() -ceq (Get-LobbyQuickJoinUnavailable)) 'Rejected endpoint changed the client config.'
    $old=Set-LobbyQuickJoinTarget $client '127.0.0.1:27164'
    Assert-KeyTest (([IO.File]::ReadAllLines($quickJoin) -join '|') -ceq 'echo "ReflexCore Quick Join: 127.0.0.1:27164"|setinfo _rcspec 0|connect 127.0.0.1:27164') 'F8 did not use only the verified endpoint and ordinary client role.'
    $active=Set-LobbyQuickJoinTarget $client '192.168.3.4:27015'
    Clear-LobbyQuickJoinTarget $old
    Assert-KeyTest ((Get-FileHash -LiteralPath $quickJoin).Hash -ceq $active.digest) 'An earlier stop replaced the current join target.'
    Clear-LobbyQuickJoinTarget $active
    Assert-KeyTest ([IO.File]::ReadAllText($quickJoin).Trim() -ceq (Get-LobbyQuickJoinUnavailable)) 'Stopping the owning lobby kept a stale address.'
    [IO.File]::WriteAllText($quickJoin,'echo User replacement')
    Clear-LobbyQuickJoinTarget $active
    Assert-KeyTest ([IO.File]::ReadAllText($quickJoin) -ceq 'echo User replacement') 'Stopping the lobby overwrote later user content.'
    Assert-KeyTest ([IO.File]::Exists($quickJoin+'.reflex-'+$old.digest+'.bak')) 'The replaced join configuration was not backed up.'
    . (Join-Path $runtime 'tools/ReflexCore-CS16LobbyService.ps1')
    $udp=[Net.Sockets.UdpClient]::new([Net.IPEndPoint]::new([Net.IPAddress]::Loopback,0))
    $process=[Diagnostics.Process]::GetCurrentProcess()
    try{
        $port=$udp.Client.LocalEndPoint.Port
        $packet=Join-Path $fixture 'status.txt'
        [IO.File]::WriteAllLines($packet,@('schema=reflexcore.cs16.actor.v1',"actor_session=$token",'host_userid=17',"host_port=$port",'learning_memory_rejected=0'))
        Assert-KeyTest ((Get-ConnectedLobbyPlayer $process $fixture $token) -eq 17) 'The exact current player and owned UDP port were not found.'
        Assert-KeyTest ($null -eq (Get-ConnectedLobbyPlayer $process $fixture ([guid]::NewGuid().ToString('N')))) 'Accepted a different server session.'
        Assert-KeyTest ($null -eq (Get-ConnectedLobbyPlayer ([pscustomobject]@{Id=0;HasExited=$false}) $fixture $token)) 'Accepted another process UDP endpoint.'
        [IO.File]::SetLastWriteTimeUtc($packet,[DateTime]::UtcNow.AddSeconds(-10))
        Assert-KeyTest ($null -eq (Get-ConnectedLobbyPlayer $process $fixture $token)) 'Accepted an expired server observation.'
    }finally{$udp.Dispose();$process.Dispose()}
    'PASS: config recovery, idempotent install, quick-join endpoint ownership and cleanup, exact player UDP ownership, and stale or foreign session refusal.'
}finally{
    $env:LOCALAPPDATA=$originalLocal
    if([IO.Path]::GetDirectoryName([IO.Path]::GetFullPath($fixture)) -ieq $temp -and
        [IO.Path]::GetFileName($fixture) -ceq ('ReflexCore-ClientKeys-'+$token) -and [IO.Directory]::Exists($fixture)){
        Remove-Item -LiteralPath $fixture -Recurse -Force
    }
}
