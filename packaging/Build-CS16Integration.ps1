#requires -Version 5.1
param(
    [Parameter(Mandatory)][string]$ValveServer,
    [Parameter(Mandatory)][string]$HLSDK,
    [Parameter(Mandatory)][string]$MetamodSDK,
    [Parameter(Mandatory)][string]$OutputDirectory,
    [string]$DependencyCache,
    [ValidatePattern('\A[0-9]+\.[0-9]+\.[0-9]+-(?:alpha|beta)\.[0-9]+-windows\.[0-9]+\z')][string]$Version='0.7.1-beta.1-windows.34'
)
$ErrorActionPreference='Stop'
$root=Split-Path $PSScriptRoot -Parent
$src=Join-Path $root 'games/cs16-practice'
$out=[IO.Directory]::CreateDirectory($OutputDirectory).FullName
$scratch=[IO.Directory]::CreateDirectory((Join-Path ([IO.Path]::GetTempPath()) ('ReflexCore-cs16-build-'+[guid]::NewGuid().ToString('N')))).FullName
$pkg=[IO.Directory]::CreateDirectory((Join-Path $scratch 'payload')).FullName
. (Join-Path $root 'tools/CS16IntegrationProfile.ps1')
$locks=Read-Cs16IntegrationJson (Join-Path $PSScriptRoot 'cs16/upstream.json')
$revision=git -C $root rev-parse --verify HEAD
if($LASTEXITCODE -ne 0 -or $revision -cnotmatch '^[a-f0-9]{40}$' -or
    (git -C $root status --porcelain --untracked-files=all)){throw 'Build from a clean source revision.'}
if([IO.Directory]::EnumerateFileSystemEntries($out)|Select-Object -First 1){throw 'Choose an empty output folder.'}
foreach($entry in $locks.valve.PSObject.Properties){
    Assert-Cs16IntegrationHash (Get-Cs16IntegrationChild $ValveServer $entry.Name) $entry.Value
}
$map=Join-Path $ValveServer 'cstrike/maps/de_dust2.bsp'
$amxx=$locks.dependencies|Where-Object id -eq 'amxx-base'
$archive=Join-Path $scratch $amxx.file
[Net.ServicePointManager]::SecurityProtocol=[Net.SecurityProtocolType]::Tls12
if($DependencyCache){
    $cached=Get-Cs16IntegrationChild $DependencyCache $amxx.file
    Assert-Cs16IntegrationHash $cached $amxx.sha256
    [IO.File]::Copy($cached,$archive,$false)
}else{
    Invoke-WebRequest -UseBasicParsing $amxx.url -OutFile $archive
}
Assert-Cs16IntegrationHash $archive $amxx.sha256
Expand-Archive -LiteralPath $archive -DestinationPath (Join-Path $scratch 'amxx')
$scripting=Join-Path $scratch 'amxx/addons/amxmodx/scripting'
$plugin=Join-Path $pkg 'addons/amxmodx/plugins/reflexcore_lobby.amxx'
[void][IO.Directory]::CreateDirectory((Split-Path $plugin -Parent))
Push-Location $scripting
try{
    & (Join-Path $scripting 'amxxpc.exe') (Join-Path $src 'reflexcore_lobby.sma') "-i$scripting/include" "-i$src" "-o$plugin"
    if($LASTEXITCODE -ne 0 -or ![IO.File]::Exists($plugin)){throw 'AMX Mod X lobby build failed.'}
}finally{Pop-Location}
& (Join-Path $PSHOME 'powershell.exe') -NoProfile -File (Join-Path $root 'tasks/Build-CS16PilotMove.ps1') `
    -HLSDK $HLSDK -MetamodSDK $MetamodSDK -OutputDirectory (Join-Path $scratch 'adapter')
if($LASTEXITCODE -ne 0){throw 'The isolated movement adapter build failed.'}
$movement=Join-Path $pkg 'addons/reflex-lobby/reflexcore_pilot_mm.dll'
[void][IO.Directory]::CreateDirectory((Split-Path $movement -Parent))
Copy-Item -LiteralPath (Join-Path $scratch 'adapter/reflexcore_pilot_mm.dll') -Destination $movement
Assert-Cs16IntegrationX86 $movement -Dll
$planner=Join-Path $root 'examples/plan_cs16_bsp_route.py'
$mapSha=(Get-FileHash -LiteralPath $map).Hash
$key=(Get-FileHash -LiteralPath $planner).Hash+$mapSha
$routes=@(foreach($i in 0..3){
    $team=if($i -lt 2){'t'}else{'ct'}
    $path=Join-Path $pkg ('addons/reflex-lobby/route-'+$i+'-'+$key+'.txt')
    $result=& py.exe -3 $planner $map --auto --lobby-spawn --lobby-team $team --lobby-site ($i % 2)
    if($LASTEXITCODE -ne 0){throw 'Dust II corridor planning failed.'}
    $points=($result -join " " | ConvertFrom-Json).waypoints
    if($points.Count -lt 2 -or $points.Count -gt 128){throw 'Invalid Dust II corridor.'}
    $lines=foreach($point in $points){[string]::Format([cultureinfo]::InvariantCulture,'{0} {1} {2}',$point.x,$point.y,$point.z)}
    [IO.File]::WriteAllLines($path,[string[]]$lines)
    (Get-FileHash -LiteralPath $path).Hash
})
$sha=(Get-FileHash -LiteralPath $plugin).Hash
if((git -C $root rev-parse HEAD) -cne $revision -or
    (git -C $root status --porcelain --untracked-files=all)){throw 'Source changed during the integration build.'}
$versionLine=Get-ChildItem -LiteralPath $src -File | Select-String -Pattern '^\s*#define\s+LOBBY_VERSION\s+"(\d+\.\d+)"' | Select-Object -First 1
if(!$versionLine){throw 'Lobby version not found.'}
$lobbyVersion=$versionLine.Matches[0].Groups[1].Value
# A clean GoldSrc server can initialize Metamod before +localinfo is applied.
# Seal the default loader lists with the managed lobby and its native adapter.
$metamodList=Join-Path $pkg 'addons/metamod/plugins.ini'
$amxxList=Join-Path $pkg 'addons/amxmodx/configs/plugins.ini'
[void][IO.Directory]::CreateDirectory((Split-Path $metamodList -Parent))
[void][IO.Directory]::CreateDirectory((Split-Path $amxxList -Parent))
[IO.File]::WriteAllLines($metamodList,[string[]]@(
    'win32 addons/amxmodx/dlls/amxmodx_mm.dll',
    'win32 addons/yapb/bin/yapb.dll',
    'win32 addons/reflex-lobby/reflexcore_pilot_mm.dll'
))
[IO.File]::WriteAllLines($amxxList,[string[]]@('reflexcore_lobby.amxx'))
$assets=[ordered]@{}
Get-ChildItem -LiteralPath $pkg -Recurse -File | ForEach-Object {
    $assets[$_.FullName.Substring($pkg.Length+1).Replace('\','/')]=(Get-FileHash -LiteralPath $_.FullName).Hash
}
foreach($file in 'CS16IntegrationProfile.ps1','CS16ClientBindings.ps1'){
    Copy-Item -LiteralPath (Join-Path $root "tools/$file") -Destination $pkg
}
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'cs16/Install-CS16Integration.ps1') -Destination $pkg
$notice=[IO.Directory]::CreateDirectory((Join-Path $pkg 'notices')).FullName
Copy-Item -LiteralPath (Join-Path $root 'LICENSE') -Destination (Join-Path $notice 'LICENSE-ReflexCore.txt')
Copy-Item -LiteralPath (Join-Path $HLSDK 'LICENSE') -Destination (Join-Path $notice 'LICENSE-Valve-HLSDK.txt')
Copy-Item -LiteralPath (Join-Path $root 'docs/CS16-INTEGRATION-DEPENDENCIES.md') -Destination (Join-Path $notice 'DEPENDENCIES.md')
$metaLicense=Join-Path $MetamodSDK 'metamod/gpl.txt'
if(Test-Path -LiteralPath $metaLicense){Copy-Item -LiteralPath $metaLicense -Destination (Join-Path $notice 'LICENSE-Metamod.txt')}
$manifest=[ordered]@{
    schema='reflexcore.cs16.integration-payload.v1';version=$Version;revision=$revision;lobby_version=$lobbyVersion
    valve=$locks.valve;dependencies=$locks.dependencies;assets=$assets
    native_modules=@('addons/metamod/dlls/metamod.dll','addons/amxmodx/dlls/amxmodx_mm.dll','addons/amxmodx/modules/cstrike_amxx.dll',
        'addons/amxmodx/modules/csx_amxx.dll','addons/amxmodx/modules/fakemeta_amxx.dll','addons/amxmodx/modules/fun_amxx.dll',
        'addons/amxmodx/modules/hamsandwich_amxx.dll','addons/yapb/bin/yapb.dll','addons/reflex-lobby/reflexcore_pilot_mm.dll')
    build=[ordered]@{schema='reflexcore.cs16.lobby-build.v1';server_sha256=$locks.valve.'hlds.exe';map_sha256=$mapSha;
        plugin_sha256=$sha;pilot_protocol=1;pilot_movement_protocol=1;pilot_movement_sha256=(Get-FileHash $movement).Hash;routes=$routes}
}
$inventory=Join-Path $pkg 'payload.json'
[IO.File]::WriteAllText($inventory,($manifest|ConvertTo-Json -Depth 10),[Text.UTF8Encoding]::new($false))
Copy-Item -LiteralPath $inventory -Destination (Join-Path $out 'CS16-INTEGRATION-INVENTORY.json')
Add-Type -AssemblyName System.IO.Compression.FileSystem
$zip=Join-Path $scratch 'integration.zip'
[IO.Compression.ZipFile]::CreateFromDirectory($pkg,$zip,[IO.Compression.CompressionLevel]::Optimal,$false)
$setup=Join-Path $out 'ReflexCore-CS16-Integration-Setup-win-x64.exe'
$company=Join-Path $scratch 'version.cs'
[IO.File]::WriteAllText($company,('[assembly: System.Reflection.AssemblyInformationalVersion("'+$Version+'")]'))
$compiler=Join-Path ([Runtime.InteropServices.RuntimeEnvironment]::GetRuntimeDirectory()) 'csc.exe'
$references=@('System.Windows.Forms.dll','System.Drawing.dll','System.Management.dll','Microsoft.CSharp.dll','System.Web.Extensions.dll',
    'System.IO.Compression.dll','System.IO.Compression.FileSystem.dll')|ForEach-Object {'/reference:'+$_}
$shared=@('ReflexCore-InstallPath.cs','ReflexCore-InstallerStyle.cs')|ForEach-Object {Join-Path $PSScriptRoot $_}
$sources=Get-ChildItem -LiteralPath (Join-Path $PSScriptRoot 'cs16') -Filter '*.cs' | ForEach-Object FullName
& $compiler /nologo /target:winexe /platform:x64 @references ("/win32icon:"+(Join-Path $root 'assets/reflexcore.ico')) "/out:$setup" "/resource:$zip,ReflexCore.CS16.zip" @shared @sources $company
if($LASTEXITCODE -ne 0){throw 'CS 1.6 Integration Setup compilation failed.'}
Get-FileHash -LiteralPath $setup
Write-Output ("Build staging: "+$scratch)
