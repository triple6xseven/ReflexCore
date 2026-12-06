#requires -Version 5.1
$ErrorActionPreference='Stop'
$root=Split-Path -Parent $PSScriptRoot
$temp=[IO.Path]::GetFullPath([IO.Path]::GetTempPath()).TrimEnd('\')
$leaf='ReflexCoreServerPlan-'+[guid]::NewGuid().ToString('N')
$fixture=Join-Path $temp $leaf
$tools=Join-Path $fixture 'tools'
$package=Join-Path $fixture 'packaging/cs16'
$server=Join-Path $fixture 'Owner Server'
$lockFile=Join-Path $package 'upstream.json'
$loader=Join-Path $server 'cstrike/liblist.gam'
$module='cstrike/addons/amxmodx/dlls/amxmodx_mm.dll'
$modulePath=Join-Path $server $module
$plan=Join-Path $tools 'Get-CS16ServerPlan.ps1'
try{
    [void][IO.Directory]::CreateDirectory($tools)
    [void][IO.Directory]::CreateDirectory($package)
    foreach($name in 'Get-CS16ServerPlan.ps1','Set-CS16OwnerBots.ps1','CS16IntegrationProfile.ps1','CS16ClientBindings.ps1'){
        [IO.File]::Copy((Join-Path $root "tools/$name"),(Join-Path $tools $name),$false)
    }
    $pins=Get-Content -LiteralPath (Join-Path $root 'packaging/cs16/upstream.json') -Raw|ConvertFrom-Json
    if($pins.owner_bots.module_sha256 -cnotmatch '^[a-f0-9]{64}$' -or
        $pins.owner_bots.route_sha256.Count -ne 4 -or
        @($pins.owner_bots.route_sha256 | Where-Object {$_ -cnotmatch '^[a-f0-9]{64}$'}).Count){
        throw 'The production owner package lock is malformed.'
    }
    foreach($pin in (@($pins.valve.PSObject.Properties)+@($pins.server_modules.PSObject.Properties))){
        $file=Join-Path $server $pin.Name
        [void][IO.Directory]::CreateDirectory((Split-Path -Parent $file))
        if($pin.Name -match '\.(exe|dll)$'){
            # Minimal synthetic PE metadata. The test only reads these files.
            $bytes=[byte[]]::new(160)
            $bytes[0]=0x4d; $bytes[1]=0x5a
            $bytes[0x3c]=0x40
            $bytes[0x40]=0x50; $bytes[0x41]=0x45
            $bytes[0x44]=0x4c; $bytes[0x45]=0x01
            $bytes[0x58]=0x0b; $bytes[0x59]=0x01
            if($pin.Name.EndsWith('.dll')){$bytes[0x57]=0x20}
            [IO.File]::WriteAllBytes($file,$bytes)
        }else{[IO.File]::WriteAllText($file,'owned fixture '+$pin.Name)}
        $pin.Value=(Get-FileHash -LiteralPath $file).Hash
    }
    [IO.File]::WriteAllText($loader,'Existing administrator loader configuration.')
    $loaderHash=(Get-FileHash -LiteralPath $loader).Hash
    [IO.File]::WriteAllText($lockFile,($pins|ConvertTo-Json -Depth 7))
    $before=@(Get-ChildItem -LiteralPath $server -Recurse -File).Count
    $result=& $plan -ServerFolder $server|ConvertFrom-Json
    $paths=@($result.engine_files.path)+@($result.extension_files.path)+@($result.proposed_changes.path)
    if($result.state -cne 'pinned-files-verified' -or $result.live_verification -cne 'required' -or
        !($result.proposed_changes|Where-Object {$_.path -ceq 'cstrike/liblist.gam' -and $_.existing -ceq 'present'}) -or
        ($paths|Where-Object {$_ -match '^[A-Za-z]:|^[\\/]'})){
        throw 'Pinned files and the existing owner configuration were not reported correctly.'
    }
    if((Get-FileHash -LiteralPath $loader).Hash -cne $loaderHash -or @(Get-ChildItem -LiteralPath $server -Recurse -File).Count -ne $before){
        throw 'Inspection changed the selected server.'
    }
    $engine=Join-Path $server 'hlds.exe'
    $engineBytes=[IO.File]::ReadAllBytes($engine)
    $original=[IO.File]::ReadAllBytes($modulePath)
    [IO.File]::Delete($modulePath)
    $result=& $plan -ServerFolder $server|ConvertFrom-Json
    if($result.state -cne 'extensions-required'){throw 'A missing AMX Mod X core was accepted.'}
    $original[0x44]=0x64; $original[0x45]=0x86
    [IO.File]::WriteAllBytes($modulePath,$original)
    $result=& $plan -ServerFolder $server|ConvertFrom-Json
    if($result.state -cne 'extension-unverified'){throw 'A changed DLL was accepted by its name.'}
    $pins.server_modules.$module=(Get-FileHash -LiteralPath $modulePath).Hash
    [IO.File]::WriteAllText($lockFile,($pins|ConvertTo-Json -Depth 7))
    $result=& $plan -ServerFolder $server|ConvertFrom-Json
    if($result.state -cne 'extension-unverified'){throw 'A hash-matched x64 DLL was accepted as x86.'}
    [IO.File]::WriteAllText($engine,'unrecognized engine')
    $result=& $plan -ServerFolder $server|ConvertFrom-Json
    if($result.state -cne 'engine-unverified'){throw 'An unrecognized HLDS engine was accepted.'}
    'PASS: owner-server plan, x86 dependency identity, unqualified engine refusal and preservation of existing configuration.'

    [IO.File]::WriteAllBytes($engine,$engineBytes)
    $original[0x44]=0x4c; $original[0x45]=0x01
    [IO.File]::WriteAllBytes($modulePath,$original)
    $pins.server_modules.$module=(Get-FileHash -LiteralPath $modulePath).Hash
    $metamod=Join-Path $server 'cstrike/addons/metamod/plugins.ini'
    $config=Join-Path $server 'cstrike/addons/amxmodx/configs'
    [void][IO.Directory]::CreateDirectory($config)
    $pluginList=Join-Path $config 'plugins.ini'
    $core=Join-Path $config 'core.ini'
    [IO.File]::WriteAllLines($loader,[string[]]@('gamedll "addons\metamod\dlls\metamod.dll"','gamedll_linux "dlls/cs.so"'))
    [IO.File]::WriteAllLines($metamod,[string[]]@('win32 "addons/amxmodx/dlls/amxmodx_mm.dll"','win32 addons/other/other.dll'))
    [IO.File]::WriteAllLines($pluginList,[string[]]@('administrator.amxx','; owner comments'))
    [IO.File]::WriteAllLines($core,[string[]]@('amxx_plugins addons/amxmodx/configs/plugins.ini','amxx_customdir custom/untouched'))
    $configHashes=@(Get-FileHash -LiteralPath $loader,$metamod,$core,$pluginList)

    $inputs=Join-Path $fixture 'Released package'
    [void][IO.Directory]::CreateDirectory($inputs)
    $ownerModule=Join-Path $inputs 'reflexcore_owner_bots.amxx'
    [IO.File]::WriteAllText($ownerModule,'fixture owner plugin')
    $pins.owner_bots.module_sha256=(Get-FileHash -LiteralPath $ownerModule).Hash.ToLowerInvariant()
    foreach($index in 0..3){
        $route=Join-Path $inputs "route$index.txt"
        [IO.File]::WriteAllText($route,"fixture route $index")
        $pins.owner_bots.route_sha256[$index]=(Get-FileHash -LiteralPath $route).Hash.ToLowerInvariant()
    }
    [IO.File]::WriteAllText($lockFile,($pins|ConvertTo-Json -Depth 7))
    $shared=Join-Path $server 'cstrike/addons/reflex-lobby/route0.txt'
    [void][IO.Directory]::CreateDirectory((Split-Path -Parent $shared))
    [IO.File]::Copy((Join-Path $inputs 'route0.txt'),$shared,$false)
    $setup=Join-Path $tools 'Set-CS16OwnerBots.ps1'
    $journal=Join-Path $server '.reflexcore-owner-bots'
    $registration=Join-Path $config 'plugins-reflexcore-owner.ini'
    $arguments=@{ServerFolder=$server;Module=$ownerModule;RoutesFolder=$inputs}
    function Assert-Refused([scriptblock]$Operation,[string]$Expected){
        try{& $Operation|Out-Null}catch{if($_.Exception.Message -like $Expected){return};throw}
        throw "Expected a refusal reporting $Expected."
    }
    if((& $setup -ServerFolder $server|ConvertFrom-Json).state -cne 'ready-to-review' -or [IO.Directory]::Exists($journal)){
        throw 'Review created a transaction or failed to admit a compatible loader.'
    }
    Assert-Refused {& $setup @arguments -Action Install} '*Confirm authorization*'
    & {
        function Get-Process {
            [pscustomobject]@{HasExited=$false;Path=$engine} | Add-Member ScriptMethod Dispose {} -PassThru
        }
        Assert-Refused {& $setup @arguments -Action Install -ConfirmServerOwner} '*Stop the selected dedicated server*'
    }
    $moduleBytes=[IO.File]::ReadAllBytes($ownerModule)
    [IO.File]::AppendAllText($ownerModule,'tampered')
    Assert-Refused {& $setup @arguments -Action Install -ConfirmServerOwner} '*artifact is not qualified*'
    [IO.File]::WriteAllBytes($ownerModule,$moduleBytes)
    if([IO.Directory]::Exists($journal) -or [IO.File]::Exists($registration)){
        throw 'Package validation modified the server.'
    }
    [IO.File]::WriteAllText($registration,'foreign active configuration')
    if((& $setup -ServerFolder $server|ConvertFrom-Json).state -cne 'conflict'){
        throw 'A conflicting registration slot was not reported.'
    }
    Assert-Refused {& $setup @arguments -Action Install -ConfirmServerOwner} '*conflicting or unowned*'
    if([IO.File]::ReadAllText($registration) -cne 'foreign active configuration'){throw 'Foreign activation file changed.'}
    [IO.File]::Delete($registration)
    $result=& $setup @arguments -Action Install -ConfirmServerOwner|ConvertFrom-Json
    if($result.state -cne 'files-verified' -or $result.changed.Count -ne 5 -or $result.runtime_verification -cne 'required'){
        throw 'The verified transaction did not account for the shared route or claimed a live load.'
    }
    if((& $setup -ServerFolder $server -Action Verify|ConvertFrom-Json).state -cne 'files-verified'){
        throw 'Independent verification did not match the transaction.'
    }
    if(@((& $setup -ServerFolder $server -Action Install -ConfirmServerOwner|ConvertFrom-Json).changed).Count){
        throw 'Retry modified an already completed transaction.'
    }
    $repaired=Join-Path $server 'cstrike/addons/reflex-lobby/route1.txt'
    [IO.File]::Delete($repaired)
    if((& $setup -ServerFolder $server -Action Verify|ConvertFrom-Json).state -cne 'incomplete'){
        throw 'Verification accepted a missing route.'
    }
    $result=& $setup -ServerFolder $server -Action Repair -ConfirmServerOwner|ConvertFrom-Json
    if($result.changed.Count -ne 1 -or $result.changed[0] -cnotlike '*route1.txt' -or
        (Get-FileHash -LiteralPath $repaired).Hash -ine $pins.owner_bots.route_sha256[1]){
        throw 'Repair did not restore exactly the missing owned file.'
    }
    $lockedRoute=Join-Path $server 'cstrike/addons/reflex-lobby/route2.txt'
    $lock=[IO.File]::Open($lockedRoute,'Open','Read','Read')
    try {
        Assert-Refused {& $setup -ServerFolder $server -Action Uninstall -ConfirmServerOwner} '*transaction restored its prior file state*'
    } finally {$lock.Dispose()}
    if((& $setup -ServerFolder $server -Action Verify|ConvertFrom-Json).state -cne 'files-verified'){
        throw 'A locked file left the rollback partially applied.'
    }
    $originalRoute=[IO.File]::ReadAllText($repaired)
    $repairedHash=$pins.owner_bots.route_sha256[1]
    foreach($foreign in @('concurrent administrator replacement',$originalRoute)){
        $expected='*Recovery file path: .reflexcore-owner-bots/.removed-*'
        if($foreign -cne $originalRoute){
            $expected+='Prior file state was not confirmed: cstrike/addons/reflex-lobby/route1.txt.*'
        }
        & {
            function Get-FileHash {
                param([string]$LiteralPath)
                $actual=Microsoft.PowerShell.Utility\Get-FileHash -LiteralPath $LiteralPath
                if([IO.Path]::GetFileName($LiteralPath).StartsWith('.removed-') -and $actual.Hash -ieq $repairedHash){
                    # The exact original is already staged when an independent file claims its old path.
                    [IO.File]::WriteAllText($repaired,$foreign)
                    throw 'Fixture cannot verify the staged removal.'
                }
                $actual
            }
            Assert-Refused {& $setup -ServerFolder $server -Action Uninstall -ConfirmServerOwner} ($expected+'Recovery was incomplete*')
        }
        $retired=@(Get-ChildItem -LiteralPath $journal -Force -File -Filter '.removed-*')
        if($retired.Count -ne 1 -or (Get-FileHash -LiteralPath $retired[0].FullName).Hash -ine $repairedHash -or
            [IO.File]::ReadAllText($repaired) -cne $foreign -or ![IO.File]::Exists($registration)){
            throw 'Failed recovery lost the original, modified the independent replacement or left registration absent.'
        }
        # Reconcile the test-owned files before continuing to exercise ordinary uninstall.
        [IO.File]::Delete($repaired)
        [IO.File]::Move($retired[0].FullName,$repaired)
        if((& $setup -ServerFolder $server -Action Verify|ConvertFrom-Json).state -cne 'files-verified'){
            throw 'The remaining changes from the incomplete operation were not restored.'
        }
    }
    [IO.File]::AppendAllText($repaired,'administrator correction')
    Assert-Refused {& $setup -ServerFolder $server -Action Uninstall -ConfirmServerOwner} '*recorded file changed*'
    if([IO.File]::ReadAllText($repaired) -cnotlike '*administrator correction' -or ![IO.File]::Exists($registration)){
        throw 'Uninstall changed an administrator file or proceeded despite a conflict.'
    }
    [IO.File]::Copy((Join-Path $inputs 'route1.txt'),$repaired,$true)
    $receipt=Join-Path $journal 'install.json'
    $originalRecord=[IO.File]::ReadAllText($receipt)
    $mutated=$originalRecord.Replace('cstrike/addons/reflex-lobby/route1.txt','cstrike/../../outside.txt')
    [IO.File]::WriteAllText($receipt,$mutated)
    Assert-Refused {& $setup -ServerFolder $server -Action Rollback -ConfirmServerOwner} '*recovery receipt does not match*'
    [IO.File]::WriteAllText($receipt,$originalRecord)
    $result=& $setup -ServerFolder $server -Action Rollback -ConfirmServerOwner|ConvertFrom-Json
    if($result.state -cne 'removed' -or [IO.File]::Exists($registration) -or ![IO.File]::Exists($shared) -or
        [IO.File]::Exists($repaired) -or (Get-FileHash -LiteralPath $shared).Hash -ine $pins.owner_bots.route_sha256[0]){
        throw 'Rollback removed a shared file, left the plugin registered or failed to restore absent state.'
    }
    foreach($saved in $configHashes){
        if((Get-FileHash -LiteralPath $saved.Path).Hash -cne $saved.Hash){throw 'An existing loader configuration changed.'}
    }
    'PASS: owner consent, package integrity, foreign files, local install and repair, locked-file recovery, interrupted restore, malformed receipt and rollback.'
}finally{
    if([IO.Directory]::Exists($fixture) -and [IO.Path]::GetDirectoryName($fixture) -ieq $temp -and
        [IO.Path]::GetFileName($fixture) -ceq $leaf){[IO.Directory]::Delete($fixture,$true)}
}
