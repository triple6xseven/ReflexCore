#requires -Version 5.1
param(
    [Parameter(Mandatory)][string]$Godot,
    [Parameter(Mandatory)][string]$AvatarDirectory,
    [Parameter(Mandatory)][string]$Net48,
    [Parameter(Mandatory,ParameterSetName='Package')][string]$OutputDirectory,
    [Parameter(Mandatory,ParameterSetName='Inspect')][switch]$CheckInputsOnly,
    [string]$Version,
    [string]$GodotNoticeDirectory,
    [Parameter(ParameterSetName='Package')][switch]$SetupOnly
)
$ErrorActionPreference='Stop'
$root=Split-Path $PSScriptRoot -Parent
. (Join-Path $root 'tools/ReflexCore-ReleaseInputs.ps1')
$Version=Get-ReflexSetupVersion $Version
$notices=@{'THIRD-PARTY.txt'='COPYRIGHT.txt';'LICENSE-GODOT.txt'='LICENSE.txt'}
if($CheckInputsOnly -and !$GodotNoticeDirectory){throw 'Use a local notice directory for offline inspection.'}
# Resolve paths before changing location. Preflight every supplied byte before
# creating the package or invoking either compiler.
$external=Get-ReflexReleaseInputs
$sources=@{}
foreach($relative in $external.Keys){
    $name=[IO.Path]::GetFileName($relative)
    if($name -ceq 'Godot.exe'){$inputFile=$Godot}
    elseif($name -ceq 'net48.exe'){$inputFile=$Net48}
    elseif($name.EndsWith('.vrm')){$inputFile=Join-Path $AvatarDirectory $name}
    elseif($notices.ContainsKey($name)){
        if(!$GodotNoticeDirectory){continue}
        $inputFile=Join-Path $GodotNoticeDirectory $name
    }else{throw "Unknown release input $relative"}
    $path=$ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($inputFile)
    Assert-ReflexReleaseInput $relative $path
    $sources[$relative]=$path
}
if($CheckInputsOnly){
    if($sources.Count -ne 8){throw 'Incomplete external input inventory.'}
    Write-Output 'Verified eight offline Windows inputs. No build or package was created.'
    return
}
$out=[IO.Directory]::CreateDirectory($OutputDirectory).FullName
if ([IO.Directory]::EnumerateFileSystemEntries($out) | Select-Object -First 1) { throw 'Choose an empty output folder.' }
$scratch=Join-Path ([IO.Path]::GetTempPath()) ('ReflexCore-package-'+[guid]::NewGuid().ToString('N'))
$payload=Join-Path $scratch 'ReflexCore'
Write-Output "Packaging scratch: $scratch"
[void][IO.Directory]::CreateDirectory($payload)
function Put([string]$Source,[string]$Relative){
    $target=Join-Path $scratch $Relative
    [void][IO.Directory]::CreateDirectory((Split-Path $target -Parent))
    Copy-Item -LiteralPath $Source -Destination $target
}
function Assert-Exit([string]$Step){
    if($LASTEXITCODE -ne 0){throw "$Step failed with code $LASTEXITCODE"}
}
$oldSource=$env:REFLEXCORE_SOURCE_COMMIT
$oldTarget=$env:CARGO_TARGET_DIR
$zip=$null
$archiveCreated=$false
Push-Location $root
try {
    $revision = git rev-parse --verify HEAD
    Assert-Exit 'Source revision'
    git diff --quiet HEAD --
    Assert-Exit 'Clean tracked source required for packaging'
    $env:REFLEXCORE_SOURCE_COMMIT=$revision
    $env:CARGO_TARGET_DIR=Join-Path $root 'target'
    cargo build --release --locked
    Assert-Exit 'Rust build'
    dotnet build tools/ReflexCore.StudioHost.csproj -c Release --nologo
    Assert-Exit 'Studio build'
    if((git rev-parse --verify HEAD) -cne $revision){throw 'Source revision changed during compilation.'}
    git diff --quiet HEAD --
    Assert-Exit 'Tracked source changed during compilation'
    $files=git ls-files
    Assert-Exit 'Source inventory'
    foreach($name in $files){
        # Ship fonts beside the Studio assembly. Notices and provenance remain under ui/Fonts.
        if($name -match '^ui/Fonts/([^/]+\.ttf|catalog\.json)$'){
            Put $name "ReflexCore/ui/bin/Release/net48/Fonts/$($Matches[1])"
            if($name -notlike '*catalog.json'){continue}
        }
        if($name -match '^(tools|companion3d|examples|tasks|docs|games|assets|src|ui|packaging|sandbox|browser/chrome|plugins/reflexcore)/' -or $name -in @('LICENSE','README.md','CHANGELOG.md','SECURITY.md','Cargo.toml','Cargo.lock','.agents/plugins/marketplace.json')){
            Put (Join-Path $root $name) "ReflexCore/$name"
        }
    }
    # The native host and the unpacked extension must ship together. Neither
    # the Chrome connection nor the developer plugin is registered by Setup.
    $chrome=Join-Path $payload 'browser/chrome'
    $manifest=Get-Content -LiteralPath (Join-Path $chrome 'manifest.json') -Raw | ConvertFrom-Json
    if($manifest.manifest_version -ne 3 -or !$manifest.key -or !$manifest.action.default_popup -or !$manifest.background.service_worker){
        throw 'Missing Chrome action, worker or identity.'
    }
    foreach($part in @($manifest.action.default_popup,$manifest.background.service_worker,'popup.js','popup.css','document.js','png-review.js','png-watch.js','window-check.js','window-inventory.js','disclosure-document.js','disclosure-policy.js')){
        if(!(Test-Path -LiteralPath (Join-Path $chrome $part) -PathType Leaf)){
            throw "Missing Chrome extension file: $part"
        }
    }
    $dependencies=cargo metadata --format-version 1 --locked --offline --filter-platform x86_64-pc-windows-msvc | ConvertFrom-Json
    Assert-Exit 'Rust dependency inventory'
    foreach($crate in $dependencies.packages){
        if(!$crate.source){continue}
        $sourceFolder=Split-Path $crate.manifest_path -Parent
        foreach($license in (Get-ChildItem -LiteralPath $sourceFolder -File | Where-Object Name -match '^(LICENSE|LICENCE|COPYING|COPYRIGHT|NOTICE|UNLICENSE)')){
            Put $license.FullName "ReflexCore/runtime/licenses/$($crate.name)-$($crate.version)/$($license.Name)"
        }
    }
    Put 'target/release/reflexcore.exe' 'ReflexCore/target/release/reflexcore.exe'
    Put 'target/release/reflex-vision-capture.exe' 'ReflexCore/target/release/reflex-vision-capture.exe'
    Put 'ui/bin/Release/net48/ReflexCore.Studio.dll' 'ReflexCore/ui/bin/Release/net48/ReflexCore.Studio.dll'
    Put 'tools/bin/Release/net48/ReflexCore.StudioHost.exe' 'ReflexCore/ui/bin/Release/net48/ReflexCore.StudioHost.exe'
    Put 'tools/bin/Release/net48/ReflexCore.StudioHost.exe.config' 'ReflexCore/ui/bin/Release/net48/ReflexCore.StudioHost.exe.config'
    foreach($relative in $external.Keys){
        if($sources.ContainsKey($relative)){
            Put $sources[$relative] $relative
        }else{
            $notice=$notices[[IO.Path]::GetFileName($relative)]
            if(!$notice){throw "Missing release input $relative"}
            [Net.ServicePointManager]::SecurityProtocol=[Net.SecurityProtocolType]::Tls12
            $uri='https://raw.githubusercontent.com/godotengine/godot/4.7.2-stable/'+$notice
            Invoke-WebRequest -UseBasicParsing $uri -OutFile (Join-Path $scratch $relative) -TimeoutSec 60
        }
    }
    $defaults='{"edition":"zxc","zoom":1.0,"mode":"roam","midnight_stockings":true,"legwear_den":40,"legwear_color":"white","top":true,"fullscreen_overlay":true,"bubble":true,"bubble_style":"glass","app_start":true}'
    [IO.File]::WriteAllText((Join-Path $payload 'data/companion3d/settings.json'),$defaults)
    [IO.File]::WriteAllText((Join-Path $payload 'portable.flag'),'ReflexCore')
    [IO.File]::WriteAllText((Join-Path $payload 'SOURCE-REVISION.txt'),$revision)
    $versionFile=Join-Path $payload 'VERSION.txt'
    [IO.File]::WriteAllText($versionFile,$Version)
    $compiler=Join-Path ([Runtime.InteropServices.RuntimeEnvironment]::GetRuntimeDirectory()) 'csc.exe'
    $launcher=Join-Path $payload 'ReflexCore.exe'
    $icon=Join-Path $root 'assets/reflexcore.ico'
    & $compiler /nologo /target:winexe /reference:System.Windows.Forms.dll "/win32icon:$icon" "/out:$launcher" (Join-Path $root 'tools\ReflexCore-Launcher.cs')
    Assert-Exit 'Launcher build'
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $zip=if($SetupOnly){$scratch+'.payload.zip'}else{Join-Path $out 'ReflexCore-Portable-win-x64.zip'}
    # Recheck what will ship, including downloaded notices. The source path
    # may have changed since inspection.
    foreach($relative in $external.Keys){
        Assert-ReflexReleaseInput $relative (Join-Path $scratch $relative)
    }
    [IO.Compression.ZipFile]::CreateFromDirectory($scratch,$zip,[IO.Compression.CompressionLevel]::Optimal,$false)
    $archiveCreated=$true
    $setup=Join-Path $out 'ReflexCore-Setup-win-x64.exe'
    $helper=Join-Path ([IO.Path]::GetDirectoryName($scratch)) ('ReflexCore-Uninstall-'+[guid]::NewGuid().ToString('N')+'.exe')
    $metadata=[IO.Path]::ChangeExtension($helper,'.cs')
    [IO.File]::WriteAllText($metadata,('[assembly: System.Reflection.AssemblyInformationalVersion("'+$Version+'")]'))
    $installerReferences=@('System.Windows.Forms.dll','System.Drawing.dll','System.Management.dll','Microsoft.CSharp.dll','System.Web.Extensions.dll','System.IO.Compression.dll','System.IO.Compression.FileSystem.dll') | ForEach-Object { '/reference:'+$_ }
    $installerSources=@(Get-ChildItem -LiteralPath (Join-Path $root 'packaging') -Filter 'ReflexCore-*.cs' -File | ForEach-Object FullName)
    try {
        & $compiler /nologo /target:winexe /platform:x64 /define:UNINSTALLER @installerReferences "/win32icon:$icon" "/out:$helper" @installerSources $metadata
        Assert-Exit 'Uninstaller build'
        & $compiler /nologo /target:winexe /platform:x64 @installerReferences "/win32icon:$icon" "/out:$setup" "/resource:$zip,ReflexCore.Payload.zip" "/resource:$helper,ReflexCore.Uninstaller" "/resource:$versionFile,ReflexCore.Version" @installerSources $metadata
        Assert-Exit 'Setup build'
    } finally {
        if ([IO.File]::Exists($helper)) { [IO.File]::Delete($helper) }
        if ([IO.File]::Exists($metadata)) { [IO.File]::Delete($metadata) }
    }
    $artifacts=if($SetupOnly){@($setup)}else{@($zip,$setup)}
    Get-FileHash -LiteralPath $artifacts | ForEach-Object {"$($_.Hash.ToLowerInvariant())  $([IO.Path]::GetFileName($_.Path))"} |
        Set-Content -Encoding ascii (Join-Path $out 'SHA256SUMS.txt')
    if(!$SetupOnly){Write-Output "Staged payload: $scratch"}
} finally {
    $env:REFLEXCORE_SOURCE_COMMIT=$oldSource
    $env:CARGO_TARGET_DIR=$oldTarget
    Pop-Location
    if($SetupOnly){
        if($archiveCreated -and [IO.File]::Exists($zip)){[IO.File]::Delete($zip)}
        $temp=[IO.Path]::GetFullPath([IO.Path]::GetTempPath()).TrimEnd('\')
        $owned=[IO.Path]::GetFullPath($scratch)
        if([IO.Path]::GetDirectoryName($owned) -ine $temp -or
           [IO.Path]::GetFileName($owned) -cnotmatch '^ReflexCore-package-[0-9a-f]{32}$' -or
           (Get-Item -LiteralPath $owned -Force).Attributes -band [IO.FileAttributes]::ReparsePoint){
            throw 'Refusing to clean an unexpected packaging path.'
        }
        [IO.Directory]::Delete($owned,$true)
    }
}
