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
    foreach($name in 'Get-CS16ServerPlan.ps1','CS16IntegrationProfile.ps1','CS16ClientBindings.ps1'){
        [IO.File]::Copy((Join-Path $root "tools/$name"),(Join-Path $tools $name),$false)
    }
    $pins=Get-Content -LiteralPath (Join-Path $root 'packaging/cs16/upstream.json') -Raw|ConvertFrom-Json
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
    [IO.File]::WriteAllText((Join-Path $server 'hlds.exe'),'unrecognized engine')
    $result=& $plan -ServerFolder $server|ConvertFrom-Json
    if($result.state -cne 'engine-unverified'){throw 'An unrecognized HLDS engine was accepted.'}
    'PASS: owner-server plan, x86 dependency identity, unqualified engine refusal and preservation of existing configuration.'
}finally{
    if([IO.Directory]::Exists($fixture) -and [IO.Path]::GetDirectoryName($fixture) -ieq $temp -and
        [IO.Path]::GetFileName($fixture) -ceq $leaf){[IO.Directory]::Delete($fixture,$true)}
}
