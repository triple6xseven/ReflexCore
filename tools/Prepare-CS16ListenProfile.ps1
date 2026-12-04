#requires -Version 5.1
[CmdletBinding()]
param([string]$Client,[switch]$ReportClient,[switch]$RememberClient)

$ErrorActionPreference='Stop'
trap {
    if($_.Exception -is [Management.Automation.RuntimeException] -and $_.Exception.WasThrownFromThrowStatement){
        Write-Output ('Profile unavailable. '+$_.Exception.Message)
    }else{
        Write-Output 'Profile unavailable. Check the client folder, local lobby package and available disk space.'
    }
    exit 1
}
# Studio can inherit a PowerShell 7 module path while running Windows PowerShell.
# Resolve the hashing cmdlet from this child host's own installation.
Import-Module (Join-Path $PSHOME 'Modules/Microsoft.PowerShell.Utility/Microsoft.PowerShell.Utility.psd1') -ErrorAction Stop
$runtime=Split-Path $PSScriptRoot -Parent
$settingsDir=Join-Path $runtime 'data/settings'
$settings=Get-Content -LiteralPath (Join-Path $settingsDir 'cs16-practice.json') -Raw | ConvertFrom-Json
. (Join-Path $PSScriptRoot 'CS16ClientBindings.ps1')
$clientChoices=Join-Path $env:LOCALAPPDATA 'ReflexCore'
if(!$Client -and $RememberClient){throw 'Choose the primary client before saving its location.'}
$preferred=if($Client){$Client}else{$settings.client_exe}
$Client=Resolve-LobbyClient $clientChoices $preferred
$build=Get-Content -LiteralPath (Join-Path $settingsDir 'cs16-lobby-build.json') -Raw | ConvertFrom-Json
if($build.schema -cne 'reflexcore.cs16.lobby-build.v1' -or $build.pilot_protocol -ne 1 -or
   $build.plugin_sha256 -notmatch '^[a-f0-9]{64}$' -or $build.routes.Count -ne 4){
    throw 'Install the qualified host-pilot package in Studio first.'
}
function Assert-PlainPath([string]$Path){
    $item=[IO.Path]::GetFullPath($Path)
    if($item.StartsWith('\\')){throw 'A local game installation is required.'}
    while($item){
        if((Test-Path -LiteralPath $item) -and ((Get-Item -LiteralPath $item -Force).Attributes -band [IO.FileAttributes]::ReparsePoint)){
            throw 'The profile cannot use linked directories or files.'
        }
        $item=[IO.Path]::GetDirectoryName($item)
    }
}
function Require-Hash([string]$Path,[string]$Expected){
    Assert-PlainPath $Path
    if(!(Test-Path -LiteralPath $Path -PathType Leaf) -or (Get-FileHash -LiteralPath $Path).Hash -ine $Expected){
        throw ('The expected file differs or is missing: '+[IO.Path]::GetFileName($Path))
    }
}
Assert-PlainPath $Client
if(!(Test-Path -LiteralPath $Client -PathType Leaf) -or (Split-Path $Client -Leaf) -ine 'hl.exe'){throw 'Choose the installed Counter-Strike hl.exe.'}
$game=Join-Path (Split-Path ([IO.Path]::GetFullPath($Client)) -Parent) 'cstrike'
$reference=Join-Path (Split-Path $settings.server_exe -Parent) 'cstrike'
if($reference -ieq $game){throw 'Choose the client installation, separate from the dedicated server.'}
Require-Hash $settings.server_exe $build.server_sha256
if(!(Test-Path -LiteralPath (Join-Path $game 'dlls/mp.dll') -PathType Leaf)){throw 'Counter-Strike game DLL missing from this client.'}
$original='maps/de_dust2.bsp'
$map=Join-Path $reference $original
Require-Hash $map $build.map_sha256
$moduleId=$build.plugin_sha256.ToLowerInvariant()
. (Join-Path $PSScriptRoot 'CS16PilotMovement.ps1')
$movement=Get-LobbyMovementAdapter $build $reference
if(!$movement){throw 'This Studio server package has no F9 movement adapter. Install a matching player-control build before connecting.'}
$payload=[Text.Encoding]::ASCII.GetBytes('reflexcore.cs16.listen-profile.v2:'+ $moduleId+':'+$movement.Digest)
$hasher=[Security.Cryptography.SHA256]::Create()
try{$profileId=[BitConverter]::ToString($hasher.ComputeHash($payload)).Replace('-','').ToLowerInvariant()}finally{$hasher.Dispose()}
# The GoldSrc client splits +localinfo arguments at hyphens during startup.
$base='addons/reflexlisten/'+$profileId
$target=Join-Path $game $base
Assert-PlainPath $target
$mapName='de_dust2'
$clientMap=Join-Path $game $original
Assert-PlainPath $clientMap
if(!(Test-Path -LiteralPath $clientMap -PathType Leaf) -or (Get-FileHash -LiteralPath $clientMap).Hash -ine $build.map_sha256){
    $mapName='de_reflex_dust2'
}

# Pin the complete native dependency set from the existing reference lab,
# including the CS offsets used by Ham Sandwich and the CS module.
$origins=@{}
foreach($name in 'metamod/dlls/metamod.dll','amxmodx/dlls/amxmodx_mm.dll','amxmodx/modules/cstrike_amxx.dll',
        'amxmodx/modules/csx_amxx.dll','amxmodx/modules/fakemeta_amxx.dll','amxmodx/modules/fun_amxx.dll','amxmodx/modules/hamsandwich_amxx.dll'){
    $origins[$name]=Join-Path $reference ('addons/'+$name)
}
$gamedata='amxmodx/data/gamedata/'
foreach($sub in 'common.games','modules.games','common.games/gamerules.games','common.games/entities.games/cstrike',
        'common.games/gamerules.games/cstrike','common.games/hostages.games/cstrike','common.games/others.games/cstrike','common.games/virtual.games/cstrike'){
    $dir=Join-Path $reference ('addons/'+$gamedata+$sub)
    Assert-PlainPath $dir
    foreach($file in Get-ChildItem -LiteralPath $dir -File -Filter '*.txt'){
        $origins[$gamedata+$sub+'/'+$file.Name]=$file.FullName
        if($origins.Count -gt 135){throw 'Unexpected CS game data inventory.'}
    }
}
$checks=@{}
$names=[string[]]$origins.Keys
foreach($name in $names){
    # AMXX opens these files through legacy Win32 paths during map startup.
    # PowerShell can read longer paths which the game itself cannot open.
    if([IO.Path]::GetFullPath((Join-Path $target $name)).Length -ge 260){
        throw 'This CS installation path is too long for the game modules. Choose a client in a shorter local folder.'
    }
}
[Array]::Sort($names,[StringComparer]::Ordinal)
$inventory=foreach($name in $names){
    Assert-PlainPath $origins[$name]
    $checks[$name]=(Get-FileHash -LiteralPath $origins[$name]).Hash
    $name+':'+$checks[$name].ToLowerInvariant()+[char]10
}
$sha=[Security.Cryptography.SHA256]::Create()
try{$digest=[BitConverter]::ToString($sha.ComputeHash([Text.Encoding]::ASCII.GetBytes(($inventory -join '')))).Replace('-','')}
finally{$sha.Dispose()}
if($digest -ine '4a551d7fd768903b191d121ac98e5951d28b6c6e548ecf43cf5de50039e8c0f0'){throw 'The native listen-server bundle differs from the supported reference build.'}
$plugin='amxmodx/plugins/reflexcore_lobby.amxx'
$origins[$plugin]=Join-Path $reference ('addons/'+$plugin)
$checks[$plugin]=$moduleId
$origins['reflexcore_pilot_mm.dll']=$movement.Path
$checks['reflexcore_pilot_mm.dll']=$movement.Digest
foreach($index in 0..3){
    $name="route$index.txt"
    $origins[$name]=Join-Path $reference ('addons/reflex-lobby/'+$name)
    $checks[$name]=$build.routes[$index]
}
$amxx=$base+'/amxmodx'
$files=@{
    'map.txt'=$mapName
    'meta.ini'="win32 $amxx/dlls/amxmodx_mm.dll`nwin32 $base/reflexcore_pilot_mm.dll"
    'amxmodx/configs/plugins.ini'='reflexcore_lobby.amxx'
    'amxmodx/configs/modules.ini'="fun`ncstrike`ncsx`nfakemeta`nhamsandwich"
    'core.ini'=("amxx_basedir $amxx","amxx_logs $amxx/logs","amxx_configsdir $amxx/configs","amxx_datadir $amxx/data",
        "amxx_plugins $amxx/configs/plugins.ini","amxx_pluginsdir $amxx/plugins","amxx_modules $amxx/configs/modules.ini",
        "amxx_modulesdir $amxx/modules","amxx_vault $amxx/data/vault.ini","amxx_customdir $amxx/custom" -join "`n")
}
$existing=Test-Path -LiteralPath $target -PathType Container
$parent=Split-Path $target -Parent
[void][IO.Directory]::CreateDirectory($parent)
$stage=if($existing){$target}else{Join-Path $parent ('preparing-'+[guid]::NewGuid().ToString('N'))}
if(!$existing){[void][IO.Directory]::CreateDirectory($stage)}
try{
    foreach($name in $origins.Keys){
        $to=Join-Path $stage $name
        if(!$existing){
            [void][IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($to))
            [IO.File]::Copy($origins[$name],$to,$false)
        }
        Require-Hash $to $checks[$name]
    }
    foreach($name in $files.Keys){
        $to=Join-Path $stage $name
        Assert-PlainPath $to
        $contents=$files[$name]+[char]10
        if(!$existing){
            [void][IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($to))
            [IO.File]::WriteAllText($to,$contents,[Text.Encoding]::ASCII)
        }
        if(!(Test-Path -LiteralPath $to -PathType Leaf) -or (Get-Item -LiteralPath $to).Length -gt 4096 -or
            [IO.File]::ReadAllText($to) -cne $contents){throw ('The prepared profile has changed: '+$name)}
    }
    if(!$existing){
        [void][IO.Directory]::CreateDirectory((Join-Path $stage 'amxmodx/logs'))
        [IO.Directory]::Move($stage,$target)
    }
}finally{
    if(!$existing -and (Test-Path -LiteralPath $stage)){
        Assert-PlainPath $stage
        if([IO.Path]::GetDirectoryName([IO.Path]::GetFullPath($stage)) -ieq [IO.Path]::GetFullPath($parent) -and
           [IO.Path]::GetFileName($stage) -cmatch '^preparing-[0-9a-f]{32}$'){
            Remove-Item -LiteralPath $stage -Recurse -Force
        }
    }
}
if($mapName -eq 'de_reflex_dust2'){
    $alias=Join-Path $game 'maps/de_reflex_dust2.bsp'
    Assert-PlainPath $alias
    if(!(Test-Path -LiteralPath $alias)){
        $pending=$alias+'.'+[guid]::NewGuid().ToString('N')+'.tmp'
        try{
            [IO.File]::Copy($map,$pending,$false)
            Require-Hash $pending $build.map_sha256
            [IO.File]::Move($pending,$alias)
        }finally{if([IO.File]::Exists($pending)){[IO.File]::Delete($pending)}}
    }
    Require-Hash $alias $build.map_sha256
}
Set-LobbyKeys $Client (Join-Path $runtime 'games/cs16-practice')
if($RememberClient){
    [void][IO.Directory]::CreateDirectory($clientChoices)
    Write-LobbyConfig (Join-Path $clientChoices 'cs16-lobby-client.txt') ([Text.Encoding]::UTF8.GetBytes($Client))
}
if($ReportClient){"$profileId $mapName "+[Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes($Client))}
else{"$profileId $mapName"}
