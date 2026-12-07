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
            $address=$type.GetProperty('JoinAddress',$flags).GetValue($control)
            $expectedAddress=if($case.valid){$case.endpoint}else{''}
            if($address -cne $expectedAddress){throw "Incorrect Favorites address for $($case.state) $($case.endpoint)"}
            $hasLan=$type.GetProperty('HasLanEndpoint',$flags).GetValue($control)
            if($hasLan -ne [bool]$case.lan){throw "Incorrect LAN status for $($case.state) $($case.endpoint)"}
        }
        $copyAddress=$type.GetMethod('ConfiguredCopyAddress',$flags)
        if($copyAddress.Invoke($control,@($true)) -ne '' -or
           $copyAddress.Invoke($control,@($false)) -cne '127.0.0.1:27164'){throw 'Copy endpoint leaked the unrelated witness.'}
        $type.GetField('lanRequested',$flags).SetValue($control,$true)
        foreach($state in 'starting','running','failed','stopped','unresponsive'){
            $packet=@{schema='reflexcore.cs16.lobby-status.v1';session=$id;state=$state;port=27018;configured_endpoint='192.168.3.4:27018'}
            [IO.File]::WriteAllText($status,($packet|ConvertTo-Json -Compress))
            $type.GetField('lastRead',$flags).SetValue($control,[DateTime]::MinValue)
            [void]$type.GetMethod('Refresh',$flags).Invoke($control,$null)
            if($copyAddress.Invoke($control,@($true)) -cne '192.168.3.4:27018' -or
               $copyAddress.Invoke($control,@($false)) -cne '127.0.0.1:27164' -or
               $type.GetProperty('JoinAddress',$flags).GetValue($control) -ne ''){
                throw "Configured copy address was mixed with live readiness during $state."
            }
        }
        foreach($case in @(
            @{endpoint='127.0.0.1:27018';port=27018},
            @{endpoint='192.168.3.4:27018;quit';port=27018},
            @{endpoint='192.168.3.4:27018';port=27017},
            @{endpoint='192.168.3.4:27018';port=27018;foreign=$true})){
            $type.GetField('configuredLanAddress',$flags).SetValue($control,'')
            $identity=if($case.foreign){[Guid]::NewGuid().ToString('N')}else{$id}
            $packet=@{schema='reflexcore.cs16.lobby-status.v1';session=$identity;state='starting';port=$case.port;configured_endpoint=$case.endpoint}
            [IO.File]::WriteAllText($status,($packet|ConvertTo-Json -Compress))
            $type.GetField('lastRead',$flags).SetValue($control,[DateTime]::MinValue)
            [void]$type.GetMethod('Refresh',$flags).Invoke($control,$null)
            if($copyAddress.Invoke($control,@($true)) -ne ''){throw 'Wrong or foreign address entered the copy cache.'}
        }
        $cameraCheck=$type.GetMethod('TryGetDevCamera',$flags)
        foreach($case in @(
            @{age=0;port='27166';user='18';valid=$true},
            @{age=-5;port='27166';user='18'},
            @{age=12;port='27166';user='18'},
            @{age=0;port='27167';user='18'},
            @{age=0;port='27166';user='19'},
            @{age=0;port='27166';user='0'},
            @{age=0;port='27166';user='18';foreign=$true})){
            $actorScope=if($case.foreign){[Guid]::NewGuid().ToString('N')}else{$id}
            $packet=@{schema='reflexcore.cs16.lobby-status.v1';session=$id;state='running';
                actor=@{actor_session=$actorScope;observed_utc=[DateTime]::UtcNow.AddSeconds(-$case.age).ToString('o');
                    dev_spectator_port='27166';teammate_userid='18'};
                dev_camera=@{pid='612';created='134000000000000000';spectator_port=$case.port;actor_userid=$case.user}}
            [IO.File]::WriteAllText($status,($packet|ConvertTo-Json -Compress))
            $type.GetField('lastRead',$flags).SetValue($control,[DateTime]::MinValue)
            [void]$type.GetMethod('Refresh',$flags).Invoke($control,$null)
            $arguments=[object[]]@([int]0,[long]0)
            if($cameraCheck.Invoke($control,$arguments) -ne [bool]$case.valid -or
               ($case.valid -and ($arguments[0] -ne 612 -or $arguments[1] -ne 134000000000000000))){
                throw 'Dev camera admission lost a fresh witness or accepted a stale, foreign or mismatched one.'
            }
        }
        $settings=Join-Path $directory 'data/settings'
        [void][IO.Directory]::CreateDirectory($settings)
        $legacy=Join-Path $settings 'cs16-practice.json'
        foreach($case in @(
            @{json='{"lobby_port":27166}';address='127.0.0.1:27166'},
            @{json='{"lobby_port":"27166"}';address=''},
            @{json='{"lobby_port":65534}';address=''},
            @{json='{}';address='127.0.0.1:27164'})){
            [IO.File]::WriteAllText($legacy,$case.json)
            [void]$type.GetMethod('ReadPrivateCopyProfile',$flags).Invoke($control,@([IO.Path]::GetFullPath($directory)))
            if($copyAddress.Invoke($control,@($false)) -cne $case.address){throw 'Wrong legacy private copy port.'}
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
    'Lobby controls passed: client selection, final receipt, configured copy address, fresh spectator camera and mismatched or foreign witness rejection.'
}finally{
    if($worker){$worker.Dispose()}
    $owned=[IO.Path]::GetFullPath($directory)
    if([IO.Path]::GetDirectoryName($owned) -ceq $base -and [IO.Path]::GetFileName($owned) -ceq ('ReflexLobbyControls-'+$id)){
        Remove-Item -LiteralPath $owned -Recurse -Force
    }
}
