#requires -Version 5.1
param([string]$StudioAssembly)
$ErrorActionPreference='Stop'
$root=Split-Path $PSScriptRoot -Parent
. (Join-Path $root 'tools/CS16IntegrationProfile.ps1')
. (Join-Path $root 'tools/ReflexCore-CS16OwnerMatch.ps1')

$id='765ffc77efcb4fdca6444207b797720b'
$other='46b2c4c6cd4e4aaeb653604c546634c1'
$config=@(New-Cs16OwnerMatchConfig $id 2)
$rosterConfig=@(New-Cs16OwnerMatchRosterCommand $id 2)
$statusConfig=@(New-Cs16OwnerMatchStatusCommand $id)
if(@($rosterConfig | Where-Object {$_ -ceq 'rc_reflex_owner_bots add_t'}).Count -ne 2 -or
   @($rosterConfig | Where-Object {$_ -ceq 'rc_reflex_owner_bots add_ct'}).Count -ne 2 -or
   @($config | Where-Object {$_ -match 'rc_reflex_owner_bots|sv_restart'}).Count -or
   $rosterConfig[-2] -cne 'sv_restart 1' -or
   $statusConfig[1] -cne 'rc_reflex_owner_bots status' -or
   @(($config+$rosterConfig+$statusConfig) | Where-Object {$_ -match 'rc_lobby|pilot|learn|rcon|exec|sv_cheats'}).Count){
    throw 'The preset commands do not match the restricted 2v2 server.'
}
foreach($relative in 'cstrike/server.cfg','qconsole.log','cstrike/addons/yapb/bin/yapb.dll',
                    'cstrike/valve.rc','valve/autoexec.cfg',
                    'cstrike/addons/metamod/plugins.ini','cstrike/addons/reflex-lobby/reflexcore_pilot_mm.dll',
                    'cstrike/addons/amxmodx/configs/maps/plugins-de_dust2.ini',
                    'cstrike/addons/amxmodx/plugins/reflexcore_lobby.amxx'){
    if(Test-Cs16OwnerMatchAsset $relative){throw "Practice-specific file $relative could be imported."}
}
foreach($relative in 'hlds.exe','cstrike/maps/de_dust2.bsp','cstrike/addons/amxmodx/configs/core.ini',
                    'valve/valve.rc',
                    'cstrike/addons/metamod/dlls/metamod.dll','cstrike/addons/amxmodx/data/gamedata/common.games.txt'){
    if(!(Test-Cs16OwnerMatchAsset $relative)){throw "Required asset $relative could not be imported."}
}

$trace=@"
L 12/06/2026 - 20:12:34: -------- Mapchange to de_dust2 --------
 [  1] 0   ReflexCore Owner Bots   1.8         ReflexCore     reflexcore_  running
REFLEX_OWNER_CONFIG_$id
   VAC secure mode disabled.
L 12/06/2026 - 20:12:35: World triggered "Round_Start"
REFLEX_OWNER_ADMISSION_$id
[ReflexCore] The server admitted the owned Reflex bot.
[ReflexCore] The server admitted the owned Reflex bot.
[ReflexCore] The server admitted the owned Reflex bot.
[ReflexCore] The server admitted the owned Reflex bot.
REFLEX_OWNER_RESTART_$id
L 12/06/2026 - 20:12:40: World triggered "Round_Start"
REFLEX_OWNER_ROSTER_$id
Reflex roster slot=1 userid=1 life=2 team=1
Reflex roster slot=2 userid=2 life=2 team=2
Reflex roster slot=3 userid=3 life=2 team=1
Reflex roster slot=4 userid=4 life=2 team=2
[ReflexCore] Owner bots: enabled. Reflex reservations: 4.
REFLEX_OWNER_STATUS_$id

"@

$booted=Read-Cs16OwnerMatchProgress $trace.Substring(0,$trace.IndexOf("REFLEX_OWNER_ADMISSION_$id")) $id 2
$round=Read-Cs16OwnerMatchProgress $trace.Substring(0,$trace.IndexOf("REFLEX_OWNER_ROSTER_$id")) $id 2
if(!$booted.engine_ready -or $booted.round_ready -or $booted.roster -or !$round.round_ready -or $round.roster){
    throw 'Boot, restarted round, and actual roster must be separate observations.'
}
$positive=Read-Cs16OwnerMatchProgress $trace $id 2
if(!$positive.engine_ready -or !$positive.round_ready -or $positive.roster.Count -ne 4 -or
   $positive.roster[0].userid -ne 1 -or $positive.roster[3].team -ne 2){
    throw 'The four distinct actors were not read back.'
}
$asymmetric=[regex]::new('(?m)^\[ReflexCore\] The server admitted the owned Reflex bot\.\r?\n').Replace($trace,'',1)
$asymmetric=[regex]::Replace($asymmetric,'(?m)^Reflex roster slot=4 [^\r\n]*\r?\n','')
if((Read-Cs16OwnerMatchProgress $asymmetric $id 2 -CTCount 1).roster.Count -ne 3 -or
   (Read-Cs16OwnerMatchProgress $asymmetric $id 1 -CTCount 2).roster){
    throw 'The worker must check the observed team distribution independently from the total.'
}
foreach($counts in @(@(1,2),@(2,1))){
    $commands=@(New-Cs16OwnerMatchRosterCommand $id $counts[0] $counts[1])
    if(@($commands -ceq 'rc_reflex_owner_bots add_t').Count -ne $counts[0] -or
       @($commands -ceq 'rc_reflex_owner_bots add_ct').Count -ne $counts[1]){throw 'Wrong team commands.'}
}
$aliasTrace=$trace.Replace('de_dust2','de_reflex_dust2')
if(!(Read-Cs16OwnerMatchProgress $aliasTrace $id 2 'de_reflex_dust2').roster -or
    (Read-Cs16OwnerMatchProgress $trace $id 2 'de_reflex_dust2').roster -or
    (Read-Cs16OwnerMatchProgress $trace $id 2 'de_nuke').roster){
    throw 'The owner-match witness did not enforce the chosen supported map.'
}
$invalid=@(
    @{name='unverified plugin';trace=$trace.Replace('running','error');id=$id;teams=2},
    @{name='ordinary lobby';trace=$trace.Replace('ReflexCore Owner Bots','ReflexCore Local Lobby');id=$id;teams=2},
    @{name='wrong map';trace=$trace.Replace('de_dust2','de_reflex_dust2');id=$id;teams=2},
    @{name='duplicate userid';trace=$trace.Replace('slot=4 userid=4','slot=4 userid=1');id=$id;teams=2},
    @{name='duplicate slot';trace=$trace.Replace('slot=4 userid=4','slot=1 userid=4');id=$id;teams=2},
    @{name='wrong team';trace=$trace.Replace('slot=4 userid=4 life=2 team=2','slot=4 userid=4 life=2 team=1');id=$id;teams=2},
    @{name='wrong session';trace=$trace;id=$other;teams=2},
    @{name='wrong preset';trace=$trace;id=$id;teams=1},
    @{name='only stale round';trace=$trace.Replace('20:12:40: World triggered "Round_Start"','20:12:40: World triggered "Round_End"');id=$id;teams=2},
    @{name='early status';trace=$trace.Replace('L 12/06/2026 - 20:12:40: World triggered "Round_Start"','') + 'L 12/06/2026 - 20:12:40: World triggered "Round_Start"';id=$id;teams=2},
    @{name='partial admission';trace=$trace.Replace('The server admitted','The server refused');id=$id;teams=2},
    @{name='no stable engine';trace=$trace.Replace('VAC secure mode disabled.','');id=$id;teams=2},
    @{name='duplicate roster';trace=$trace + "`n"+$trace.Substring($trace.IndexOf("REFLEX_OWNER_ROSTER_$id"));id=$id;teams=2},
    @{name='no owned roster';trace=$trace.Replace("REFLEX_OWNER_ROSTER_$id",'');id=$id;teams=2}
)
foreach($case in $invalid){
    if((Read-Cs16OwnerMatchProgress $case.trace $case.id $case.teams).roster){
        throw "The readiness verifier accepted $($case.name)."
    }
}
'PASS: exact scoped roster, both teams, engine/map/configuration/round readback, and practice asset exclusions.'

$loopback=[pscustomobject]@{LocalAddress='127.0.0.1';OwningProcess=$PID}
$foreign=[pscustomobject]@{LocalAddress='127.0.0.1';OwningProcess=$PID+1}
if((Test-Cs16OwnerMatchUdpOwnership @() $PID) -or
   !(Test-Cs16OwnerMatchUdpOwnership @($loopback) $PID) -or
   (Test-Cs16OwnerMatchUdpOwnership @($loopback,$foreign) $PID) -or
   (Test-Cs16OwnerMatchUdpOwnership @($foreign) $PID)){
    throw 'Only the owned loopback listener may use the private match UDP port.'
}
foreach($address in '0.0.0.0','::','::1','::ffff:127.0.0.1','192.0.2.1'){
    $wrongAddress=[pscustomobject]@{LocalAddress=$address;OwningProcess=$PID}
    if((Test-Cs16OwnerMatchUdpOwnership @($loopback,$wrongAddress) $PID) -or
       (Test-Cs16OwnerMatchUdpOwnership @($wrongAddress) $PID)){
        throw "The private match accepted an unexpected UDP address: $address."
    }
}
$socket=[Net.Sockets.UdpClient]::new([Net.IPEndPoint]::new([Net.IPAddress]::Loopback,0))
try{
    $socketPort=$socket.Client.LocalEndPoint.Port
    $seen=@(Get-Cs16OwnerMatchUdpEndpoints $socketPort)
    if(!(Test-Cs16OwnerMatchUdpOwnership $seen $PID)){
        throw 'Windows did not report the owned loopback socket.'
    }
}finally{$socket.Dispose()}
if(@(Get-Cs16OwnerMatchUdpEndpoints $socketPort | Where-Object OwningProcess -eq $PID).Count){
    throw 'The test socket is still listening.'
}
& {
    function Get-NetUDPEndpoint {
        [CmdletBinding()]
        param([int]$LocalPort)
        throw [UnauthorizedAccessException]::new('Fixture endpoint access denied.')
    }
    try {
        Get-Cs16OwnerMatchUdpEndpoints $socketPort
        throw 'An unavailable UDP endpoint query was treated as a free port.'
    }catch{
        if($_.Exception.Message -cne 'Windows could not verify the private Reflex match UDP port.'){throw}
    }
}
'PASS: exact Windows loopback readback, scoped port release, and refusal of wrong addresses, owners or unknown endpoints.'

Add-Type -LiteralPath (Join-Path $root 'tools/CS16OwnerMatchAssets.cs')
$fixture=Join-Path ([IO.Path]::GetTempPath()) ('ReflexOwnerAssets-'+[guid]::NewGuid().ToString('N'))
$sourceFixture=Join-Path $fixture 'input'
$targetFixture=Join-Path $fixture 'output'
$link=Join-Path $fixture 'linked'
[void][IO.Directory]::CreateDirectory($sourceFixture)
[void][IO.Directory]::CreateDirectory($targetFixture)
$file=Join-Path $sourceFixture 'asset.dat'
$resultFile=Join-Path $targetFixture 'asset.dat'
$receiptPath=Join-Path $fixture 'ownership.json'
$generatedPath=Join-Path $fixture 'generated.ini'
[IO.File]::WriteAllText($file,'ReflexCore owned asset')
$digest=(Get-FileHash -LiteralPath $file).Hash
$paths=[string[]]@('asset.dat')
$digests=[string[]]@($digest)
$continue=[Func[bool]]{$false}
$stop=[Func[bool]]{$true}
function Assert-CopyRefusal([scriptblock]$Operation,[string]$Expected) {
    try { & $Operation } catch {
        if($_.Exception.GetBaseException().Message -match $Expected){return}
        throw
    }
    throw "Owner match staging accepted: $Expected"
}
try{
    $priorManifest='A'*64
    $currentManifest='B'*64
    $package='C'*64
    $recipe='D'*64
    $reader='E'*64
    $changedDigest='F'*64
    $prior=[ordered]@{'integration.json'=$priorManifest; 'server/asset.dat'=$digest; 'server/unused.cfg'=$digest}
    [IO.File]::WriteAllText($receiptPath,($prior|ConvertTo-Json -Compress))
    $priorReceiptSha=(Get-FileHash -LiteralPath $receiptPath).Hash
    $priorSource=(Read-Cs16OwnerMatchOwnership $receiptPath $priorReceiptSha $priorManifest).SourceSha
    $seal=[pscustomobject]@{schema='reflexcore.cs16.owner-match-profile.v2';integration=$priorReceiptSha
        source=$priorSource;package=$package;recipe=$recipe;assets=$reader}
    $metadataUpdate=[ordered]@{'server/unused.cfg'=$digest; 'server/asset.dat'=$digest.ToLowerInvariant(); 'integration.json'=$currentManifest}
    [IO.File]::WriteAllText($receiptPath,($metadataUpdate|ConvertTo-Json -Compress))
    $currentReceiptSha=(Get-FileHash -LiteralPath $receiptPath).Hash
    $currentSource=(Read-Cs16OwnerMatchOwnership $receiptPath $currentReceiptSha $currentManifest).SourceSha
    if(!(Test-Cs16OwnerMatchSeal $seal $currentReceiptSha $currentSource $package $recipe $reader) -or
       (Test-Cs16OwnerMatchSeal $seal $currentReceiptSha $currentSource $changedDigest $recipe $reader) -or
       (Test-Cs16OwnerMatchSeal $seal $currentReceiptSha $currentSource $package $changedDigest $reader) -or
       (Test-Cs16OwnerMatchSeal $seal $currentReceiptSha $currentSource $package $recipe $changedDigest)){
        throw 'Metadata-only reselection must preserve reuse while package, recipe and asset-reader changes must reject it.'
    }
    $pin=[pscustomobject]@{script_sha256=$digest;asset_recipe_sha256=$recipe;previous_recipe_sha256=$priorManifest}
    $approved=@(Get-Cs16OwnerMatchRecipes $digest $pin)
    $unreviewed=@(Get-Cs16OwnerMatchRecipes $changedDigest $pin)
    foreach($known in $recipe,$priorManifest){
        $seal.recipe=$known
        if($approved[0] -cne $recipe -or !(Test-Cs16OwnerMatchSeal $seal $currentReceiptSha $currentSource $package $approved $reader) -or
           (Test-Cs16OwnerMatchSeal $seal $currentReceiptSha $currentSource $package $unreviewed $reader)){
            throw 'Only the reviewed script may reuse the two equivalent asset recipes.'
        }
    }
    $seal.recipe=$changedDigest
    if(Test-Cs16OwnerMatchSeal $seal $currentReceiptSha $currentSource $package $approved $reader){throw 'Unlisted asset recipe admitted.'}
    $seal.recipe=$recipe
    Assert-CopyRefusal { Read-Cs16OwnerMatchOwnership $receiptPath $priorReceiptSha $currentManifest } 'Integration file changed'
    Assert-CopyRefusal { Read-Cs16OwnerMatchOwnership $receiptPath $currentReceiptSha $priorManifest } 'does not identify the selected integration manifest'
    $metadataUpdate['integration.json']=@($currentManifest)
    [IO.File]::WriteAllText($receiptPath,($metadataUpdate|ConvertTo-Json -Compress))
    $malformedReceiptSha=(Get-FileHash -LiteralPath $receiptPath).Hash
    Assert-CopyRefusal { Read-Cs16OwnerMatchOwnership $receiptPath $malformedReceiptSha $currentManifest } 'does not identify the selected integration manifest'
    $seal.schema='reflexcore.cs16.owner-match-profile.v1'
    if(!(Test-Cs16OwnerMatchSeal $seal $priorReceiptSha $priorSource $package $recipe $reader) -or
       (Test-Cs16OwnerMatchSeal $seal $currentReceiptSha $currentSource $package $recipe $reader)){
        throw 'Legacy seals require their original receipt and cannot migrate implicitly.'
    }
    $seal.schema='reflexcore.cs16.owner-match-profile.v2'
    foreach($changedAsset in 'server/asset.dat','server/unused.cfg'){
        $changed=[ordered]@{'server/unused.cfg'=$digest; 'server/asset.dat'=$digest; 'integration.json'=$currentManifest}
        $changed[$changedAsset]=$changedDigest
        [IO.File]::WriteAllText($receiptPath,($changed|ConvertTo-Json -Compress))
        $changedReceiptSha=(Get-FileHash -LiteralPath $receiptPath).Hash
        $changedSource=(Read-Cs16OwnerMatchOwnership $receiptPath $changedReceiptSha $currentManifest).SourceSha
        if(Test-Cs16OwnerMatchSeal $seal $changedReceiptSha $changedSource $package $recipe $reader){
            throw "The private match accepted a changed source asset: $changedAsset."
        }
    }
    Write-Cs16OwnerMatchFile $generatedPath 'Verified loader text'
    Assert-Cs16OwnerMatchGeneratedFile $generatedPath 'Verified loader text'
    [IO.File]::WriteAllText($generatedPath,'Verified loader text',[Text.UTF8Encoding]::new($true))
    Assert-CopyRefusal { Assert-Cs16OwnerMatchGeneratedFile $generatedPath 'Verified loader text' } 'Integration file changed'
    'PASS: metadata-only warm reuse, exact source and recipe admission, stale receipts, strict legacy seals and generated loader bytes.'

    $filesize=[IO.FileInfo]::new($file).Length
    if([ReflexCore.CS16.OwnerMatchAssets]::MeasureBytes($sourceFixture,$paths,$continue) -ne $filesize){throw 'Asset byte estimate mismatch.'}
    Assert-CopyRefusal { [ReflexCore.CS16.OwnerMatchAssets]::MeasureBytes($sourceFixture,[string[]]@('../input/asset.dat'),$continue) } 'Invalid path'
    Assert-CopyRefusal { [ReflexCore.CS16.OwnerMatchAssets]::Copy($sourceFixture,$targetFixture,$paths,$digests,$stop) } 'cancelled'
    if([IO.File]::Exists($resultFile)){throw 'Cancellation wrote a file.'}
    New-Item -ItemType Junction -Path $link -Target $sourceFixture | Out-Null
    Assert-CopyRefusal { [ReflexCore.CS16.OwnerMatchAssets]::Copy($link,$targetFixture,$paths,$digests,$continue) } 'linked files'
    Assert-CopyRefusal { [ReflexCore.CS16.OwnerMatchAssets]::Copy($sourceFixture,$link,$paths,$digests,$continue) } 'linked files'
    Assert-CopyRefusal { [ReflexCore.CS16.OwnerMatchAssets]::Copy($sourceFixture,$targetFixture,$paths,[string[]]@('not-a-hash'),$continue) } 'Invalid checksum'
    if([IO.File]::Exists($resultFile)){throw 'Refused staging wrote a file.'}
    [ReflexCore.CS16.OwnerMatchAssets]::Copy($sourceFixture,$targetFixture,$paths,$digests,$continue)
    if((Get-FileHash -LiteralPath $resultFile).Hash -cne $digest){throw 'Copied bytes differ.'}
    $sealed=[ReflexCore.CS16.OwnerMatchAssets]::Inventory($targetFixture,$continue)
    [ReflexCore.CS16.OwnerMatchAssets]::Verify($targetFixture,$sealed,$continue)
    Assert-CopyRefusal { [ReflexCore.CS16.OwnerMatchAssets]::Verify($targetFixture,$sealed,$stop) } 'cancelled'
    $extra=Join-Path $targetFixture 'unexpected.cfg'
    try{
        [IO.File]::WriteAllText($extra,'owned negative fixture')
        Assert-CopyRefusal { [ReflexCore.CS16.OwnerMatchAssets]::Verify($targetFixture,$sealed,$continue) } 'inventory changed'
    }finally{[IO.File]::Delete($extra)}
    $extraLink=Join-Path $targetFixture 'unexpected-link'
    try{
        New-Item -ItemType Junction -Path $extraLink -Target $sourceFixture | Out-Null
        Assert-CopyRefusal { [ReflexCore.CS16.OwnerMatchAssets]::Verify($targetFixture,$sealed,$continue) } 'linked files'
    }finally{if([IO.Directory]::Exists($extraLink)){[IO.Directory]::Delete($extraLink,$false)}}
    [IO.File]::AppendAllText($resultFile,' changed')
    Assert-CopyRefusal { [ReflexCore.CS16.OwnerMatchAssets]::Verify($targetFixture,$sealed,$continue) } 'Prepared match file changed'
    Assert-CopyRefusal { [ReflexCore.CS16.OwnerMatchAssets]::Copy($sourceFixture,$targetFixture,$paths,$digests,$continue) } 'already exists'
    [IO.File]::Delete($resultFile)
    [IO.File]::WriteAllText($file,'Changed after measuring the source file.')
    Assert-CopyRefusal { [ReflexCore.CS16.OwnerMatchAssets]::Copy($sourceFixture,$targetFixture,$paths,$digests,$continue) } 'Integration file changed'
    'PASS: staged bytes, sealed warm reuse, unexpected and changed files, links, cancellation and ownership checks.'

    $localBefore=$env:LOCALAPPDATA
    $hashBefore=$script:ownerMatchSealHash
    $testRoot=Join-Path $fixture 'ReflexCore'
    try{
        $env:LOCALAPPDATA=$fixture
        $lobby=Join-Path $testRoot 'runtime/cs16-lobby'
        $session=Join-Path $lobby $id
        $matchRoot=Join-Path $lobby 'owner-match-profile-v1'
        $copy=Join-Path $matchRoot 'server'
        $lease=Join-Path $matchRoot 'session.txt'
        $sealPath=Join-Path $matchRoot 'sealed.json'
        $model=Join-Path $copy 'cstrike/models/test.mdl'
        [void][IO.Directory]::CreateDirectory($session)
        [void][IO.Directory]::CreateDirectory((Split-Path $model -Parent))
        Write-Cs16OwnerMatchFile $lease $id
        Write-Cs16OwnerMatchFile (Join-Path $copy 'hlds.exe') 'test marker'
        Write-Cs16OwnerMatchFile $model 'model'
        $seal | Add-Member -NotePropertyName files -NotePropertyValue ([ReflexCore.CS16.OwnerMatchAssets]::Inventory($copy,$continue))
        $sealText=$seal|ConvertTo-Json -Depth 4 -Compress
        Write-Cs16OwnerMatchFile $sealPath $sealText
        $script:ownerMatchSealHash=(Get-FileHash -LiteralPath $sealPath).Hash
        [IO.File]::Delete($lease)
        Assert-CopyRefusal {Remove-Cs16OwnerMatch $session} 'lease disappeared'
        Write-Cs16OwnerMatchFile $lease $id
        $held=[IO.File]::Open($model,'Open','Read','None')
        try{
            $refused=$false
            try{Remove-Cs16OwnerMatch $session}catch{$refused=$true}
            if(!$refused -or ![IO.File]::Exists($lease)){throw 'A locked model did not prevent retirement.'}
        }finally{$held.Dispose()}
        $unknown=Join-Path $copy 'extra.dat'
        foreach($change in $model,$unknown,$lease,$sealPath){
            $original=if([IO.File]::Exists($change)){[IO.File]::ReadAllText($change)}
            $replacement=if($change -eq $sealPath){$sealText+' '}else{$other}
            [IO.File]::WriteAllText($change,$replacement)
            $before=[ReflexCore.CS16.OwnerMatchAssets]::Inventory($matchRoot,$continue)
            $refused=$false
            try{Remove-Cs16OwnerMatch $session}catch{$refused=$true}
            if(!$refused){throw "Match cleanup accepted a changed $(Split-Path $change -Leaf)."}
            [ReflexCore.CS16.OwnerMatchAssets]::Verify($matchRoot,$before,$continue)
            if($change -eq $unknown){[IO.File]::Delete($change)}else{[IO.File]::WriteAllText($change,$original)}
        }
        $records='qconsole.log','cstrike/rc_owner_match.cfg','cstrike/rc_owner_match_roster.cfg',
                 'cstrike/rc_owner_match_status.cfg','cstrike/logs/test.log','cstrike/addons/amxmodx/logs/test.log'
        foreach($relative in $records){
            $record=Join-Path $copy $relative
            [void][IO.Directory]::CreateDirectory((Split-Path $record -Parent))
            Write-Cs16OwnerMatchFile $record $relative
        }
        Remove-Cs16OwnerMatch $session
        foreach($path in $copy,$sealPath,$lease){
            if(Test-Path -LiteralPath $path){throw 'The verified match copy or its ownership records survived cleanup.'}
        }
        Remove-Cs16OwnerMatch $session
        foreach($relative in $records){
            if([IO.File]::ReadAllText((Join-Path $session "owner-match-log/$relative")) -cne $relative){
                throw 'Match cleanup did not preserve the session records.'
            }
        }
        'PASS: refused altered match assets, inventory, lease and seal. Verified retirement preserves logs and supports repeated Stop.'
    }finally{
        $env:LOCALAPPDATA=$localBefore
        $script:ownerMatchSealHash=$hashBefore
        if([IO.Directory]::Exists($testRoot)){[IO.Directory]::Delete($testRoot,$true)}
    }
}finally{
    if([IO.Directory]::Exists($link)){[IO.Directory]::Delete($link,$false)}
    foreach($path in $file,$resultFile,$receiptPath,$generatedPath){if([IO.File]::Exists($path)){[IO.File]::Delete($path)}}
    foreach($path in $sourceFixture,$targetFixture,$fixture){if([IO.Directory]::Exists($path)){[IO.Directory]::Delete($path,$false)}}
}

if($StudioAssembly){
    $assembly=[Reflection.Assembly]::LoadFrom((Resolve-Path -LiteralPath $StudioAssembly).Path)
    $type=$assembly.GetType('ReflexCore.Studio.Cs16LobbySession',$true)
    $flags=[Reflection.BindingFlags]'Instance,NonPublic'
    $view=[Activator]::CreateInstance($type,$true)
    $type.GetField('worker',$flags).SetValue($view,[Diagnostics.Process]::GetCurrentProcess())
    $type.GetProperty('State',$flags).SetValue($view,'running',$null)
    $type.GetProperty('RequestedT',$flags).SetValue($view,[int]2,$null)
    $type.GetProperty('RequestedCT',$flags).SetValue($view,[int]1,$null)
    $ready=$type.GetProperty('Ready',$flags)
    $roster=$type.GetProperty('OwnerMatchRoster',$flags)
    $record=[Collections.Generic.Dictionary[string,object]]::new()
    $server=[Collections.Generic.Dictionary[string,object]]::new()
    $record['port']=27164
    $record['server']=$server
    $type.GetField('packet',$flags).SetValue($view,$record)
    $server['mode']='owner-match'
    $server['startup_stage']='ready'
    $server['endpoint']='127.0.0.1:27164'
    $server['roster_t']=2
    if($ready.GetValue($view,$null) -or $roster.GetValue($view,$null)){
        throw 'Studio presented an unconfirmed match roster.'
    }
    $server['roster_ct']=2
    if($ready.GetValue($view,$null)){throw 'Studio accepted a different CT count.'}
    $server['roster_ct']=1
    if(!$ready.GetValue($view,$null) -or $roster.GetValue($view,$null) -notlike '*2 T and 1 CT*'){
        throw 'Studio did not present the confirmed 2v1 roster.'
    }
    $server['endpoint']='192.168.1.2:27164'
    if($ready.GetValue($view,$null)){throw 'Studio presented a LAN endpoint as a private Reflex match.'}
    'PASS: Studio requires actual roster counts and a verified loopback endpoint for private match readiness.'
}
