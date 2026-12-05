#requires -Version 5.1
$ErrorActionPreference='Stop'
$root=Split-Path $PSScriptRoot -Parent
. (Join-Path $root 'tools/CS16ClientBindings.ps1')
$base=[IO.Path]::GetFullPath([IO.Path]::GetTempPath()).TrimEnd('\')
$id=[Guid]::NewGuid().ToString('N')
$directory=Join-Path $base ('ReflexLobbyControls-'+$id)
[void][IO.Directory]::CreateDirectory($directory)
$worker=$null
try{
    $ordinary=Join-Path $directory 'primary/hl.exe'
    $replay=Join-Path $directory 'CS16ReplayClient/hl.exe'
    foreach($image in $ordinary,$replay){
        $cstrike=Join-Path ([IO.Path]::GetDirectoryName($image)) 'cstrike'
        [void][IO.Directory]::CreateDirectory($cstrike)
        [IO.File]::WriteAllText($image,'fixture')
        [IO.File]::WriteAllText((Join-Path $cstrike 'liblist.gam'),'fixture')
    }
    $saved=Join-Path $directory 'cs16-lobby-client.txt'
    [IO.File]::WriteAllText($saved,$ordinary)
    if((Resolve-LobbyClient $directory $null) -cne $ordinary -or
       (Resolve-LobbyClient $directory $replay) -cne $replay -or
       (Resolve-LobbyClient $directory $null -OwnedProbe) -cne $replay){throw 'Wrong primary client or probe scope.'}
    [IO.File]::WriteAllText($saved,(Join-Path $directory 'missing/hl.exe'))
    $refused=$false
    try{[void](Resolve-LobbyClient $directory $null)}catch{$refused=$true}
    if(!$refused){throw 'Missing primary client silently selected a different installation.'}
    & (Join-Path $PSScriptRoot 'Test-CS16LobbyJoin.ps1') -Fixture $directory

    # Reproduce the final write retaining the last polled file timestamp.
    $assembly=[Reflection.Assembly]::LoadFrom((Resolve-Path (Join-Path $root 'ui/bin/Release/net48/ReflexCore.Studio.dll')).Path)
    $type=$assembly.GetType('ReflexCore.Studio.Cs16LobbySession',$true)
    $flags=[Reflection.BindingFlags]'NonPublic,Instance'
    $session=Join-Path $directory $id
    [void][IO.Directory]::CreateDirectory($session)
    $status=Join-Path $session 'status.json'
    $control=[Activator]::CreateInstance($type,$true)
    $worker=[Diagnostics.Process]::GetCurrentProcess()
    try{
        $type.GetField('session',$flags).SetValue($control,$session)
        $type.GetField('worker',$flags).SetValue($control,$worker)
        foreach($case in @(
            @{state='running';endpoint='192.168.1.5:27016';port=27016;valid=$true;lan=$true},
            @{state='running';endpoint='127.0.0.1:27164';port=27164;valid=$true},
            @{state='failed';endpoint='192.168.1.5:27016';port=27016;valid=$false},
            @{state='running';endpoint='192.168.1.5:27015';port=27016;valid=$false},
            @{state='running';endpoint='127.0.0.1:027164';port=27164;valid=$false},
            @{state='running';endpoint='1.1.1.1:27016';port=27016;valid=$false},
            @{state='running';endpoint='127.0.0.1:27164;quit';port=27164;valid=$false})){
            $packet=@{schema='reflexcore.cs16.lobby-status.v1';session=$id;state=$case.state;port=$case.port;server=@{endpoint=$case.endpoint}}
            [IO.File]::WriteAllText($status,($packet|ConvertTo-Json -Compress))
            $type.GetField('lastRead',$flags).SetValue($control,[DateTime]::MinValue)
            [void]$type.GetMethod('Refresh',$flags).Invoke($control,$null)
            $actual=$type.GetProperty('JoinCommand',$flags).GetValue($control)
            $address=$type.GetProperty('JoinAddress',$flags).GetValue($control)
            $expectedAddress=if($case.valid){$case.endpoint}else{''}
            if($address -cne $expectedAddress){throw "Incorrect Favorites address for $($case.state) $($case.endpoint)"}
            $expected=if($case.valid){'exec reflexcore-lobby.cfg; connect '+$case.endpoint}else{''}
            if($actual -cne $expected){throw "Incorrect join command for $($case.state) $($case.endpoint)"}
            $hasLan=$type.GetProperty('HasLanEndpoint',$flags).GetValue($control)
            if($hasLan -ne [bool]$case.lan){throw "Incorrect LAN status for $($case.state) $($case.endpoint)"}
        }
        foreach($failure in 'lan_unavailable','lan_ports_busy','lan_ports_unknown',''){
            $packet=@{schema='reflexcore.cs16.lobby-status.v1';session=$id;state='failed';failure=$failure}
            [IO.File]::WriteAllText($status,($packet|ConvertTo-Json -Compress))
            $type.GetField('lastRead',$flags).SetValue($control,[DateTime]::MinValue)
            [void]$type.GetMethod('Refresh',$flags).Invoke($control,$null)
            $type.GetField('worker',$flags).SetValue($control,$null)
            try{
                if($type.GetProperty('LanNetworkSettingsAvailable',$flags).GetValue($control) -ne ($failure -ceq 'lan_unavailable') -or
                   $type.GetProperty('PrivateRetryAvailable',$flags).GetValue($control) -ne [bool]$failure){
                    throw "Wrong recovery options for LAN failure '$failure'."
                }
            }finally{$type.GetField('worker',$flags).SetValue($control,$worker)}
        }
    }finally{$type.GetField('worker',$flags).SetValue($control,$null);$worker.Dispose();$worker=$null;$control.Dispose()}
    foreach($valid in $true,$false){
        $control=[Activator]::CreateInstance($type,$true)
        $worker=Start-Process -FilePath $env:ComSpec -ArgumentList '/d /c exit 0' -WindowStyle Hidden -PassThru
        if(!$worker.WaitForExit(5000)){throw 'Owned fixture worker did not exit.'}
        $identity=if($valid){$id}else{[Guid]::NewGuid().ToString('N')}
        $packet=@{schema='reflexcore.cs16.lobby-status.v1';session=$identity;state='stopped';detail='Terminal receipt observed.'}
        [IO.File]::WriteAllText($status,($packet | ConvertTo-Json -Compress))
        $type.GetField('session',$flags).SetValue($control,$session)
        $type.GetField('worker',$flags).SetValue($control,$worker)
        $type.GetField('lastRead',$flags).SetValue($control,[IO.File]::GetLastWriteTimeUtc($status))
        [void]$type.GetMethod('Refresh',$flags).Invoke($control,$null)
        $expected=if($valid){'stopped'}else{'failed'}
        if($type.GetProperty('State',$flags).GetValue($control) -cne $expected -or
           $type.GetProperty('Active',$flags).GetValue($control)){throw 'Final status identity or worker release failed.'}
        $control.Dispose()
        $worker=$null
    }
    'Lobby controls passed: primary and fixture client selection, missing client refusal, final receipt and foreign-session rejection.'
}finally{
    if($worker){$worker.Dispose()}
    $owned=[IO.Path]::GetFullPath($directory)
    if([IO.Path]::GetDirectoryName($owned) -ceq $base -and [IO.Path]::GetFileName($owned) -ceq ('ReflexLobbyControls-'+$id)){
        Remove-Item -LiteralPath $owned -Recurse -Force
    }
}
