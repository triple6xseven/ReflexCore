#requires -Version 5.1
param(
    [Parameter(Mandatory)][ValidatePattern('^[a-f0-9]{40}$')][string]$ExpectedRevision,
    [string]$Desktop=[Environment]::GetFolderPath('Desktop'),
    [string]$StudioRoot=(Join-Path $env:LOCALAPPDATA 'ReflexCore/studio'),
    [switch]$RequireLive
)
$ErrorActionPreference='Stop'
. (Join-Path (Split-Path $PSScriptRoot -Parent) 'tools/CS16IntegrationProfile.ps1')
function Require($Condition,[string]$Message){if(!$Condition){throw $Message}}
$pointer=Read-Cs16IntegrationJson (Join-Path $StudioRoot 'current.json')
Require ($pointer.Revision -ceq $ExpectedRevision) 'The canonical Studio pointer selects a different revision.'
$studio=Join-Path $StudioRoot $pointer.Revision
$runtime=[IO.Path]::GetFullPath($pointer.RuntimeRoot)
$program=Join-Path $studio 'ui/bin/Release/net48/ReflexCore.StudioHost.exe'
$native=Join-Path $runtime 'target/release/reflexcore.exe'
foreach($path in $program,$native,(Join-Path $studio 'SOURCE-REVISION.txt'),(Join-Path $runtime 'SOURCE-REVISION.txt')){
    Assert-LobbyClientPath $path
    Require ([IO.File]::Exists($path)) ('Missing canonical component: '+[IO.Path]::GetFileName($path))
}
foreach($root in $studio,$runtime){
    Require (([IO.File]::ReadAllText((Join-Path $root 'SOURCE-REVISION.txt'))).Trim() -ceq $ExpectedRevision) 'Installed Studio and runtime revisions differ.'
}
$vbs=Join-Path $StudioRoot 'Launch-Current.vbs'
$shortcutPath=Join-Path $Desktop 'ReflexCore.lnk'
$batchPath=Join-Path $Desktop 'ReflexCore.bat'
foreach($file in $vbs,$shortcutPath,$batchPath){Assert-LobbyClientPath $file; Require ([IO.File]::Exists($file)) "Missing canonical entry point: $([IO.Path]::GetFileName($file))"}
$shortcut=(New-Object -ComObject WScript.Shell).CreateShortcut($shortcutPath)
Require ($shortcut.TargetPath -ieq (Join-Path $env:SystemRoot 'System32/wscript.exe') -and
    $shortcut.Arguments.Trim() -ieq ('"'+$vbs+'"')) 'ReflexCore.lnk does not use the canonical launcher.'
$batch=@([IO.File]::ReadAllLines($batchPath) | ForEach-Object {$_.Trim()} | Where-Object {$_})
Require ($batch.Count -eq 2 -and $batch[0] -ieq '@echo off' -and
    $batch[1] -ieq 'start "" "%SystemRoot%\System32\wscript.exe" "%LOCALAPPDATA%\ReflexCore\studio\Launch-Current.vbs"') 'ReflexCore.bat does not use the canonical launcher.'
$processes=Get-CimInstance Win32_Process -Filter "Name='powershell.exe' OR Name='ReflexCore.StudioHost.exe'"
$tray=@($processes|Where-Object {$_.CommandLine -match '(?i)[\\/]ReflexCore-Tray\.ps1(?:"|\s|$)'})
Require ($tray.Count -le 1) 'More than one ReflexCore tray is running.'
if($tray.Count){
    Require ($tray[0].CommandLine.IndexOf((Join-Path $runtime 'tools/ReflexCore-Tray.ps1'),[StringComparison]::OrdinalIgnoreCase) -ge 0) 'The active tray belongs to another runtime.'
}
$liveStudio=@($processes|Where-Object Name -eq 'ReflexCore.StudioHost.exe')
Require ($liveStudio.Count -le 1) 'More than one ReflexCore Studio is running.'
if($liveStudio.Count){
    Require ($liveStudio[0].ExecutablePath -ieq $program -and
        $liveStudio[0].CommandLine.Contains('"'+$runtime+'"')) 'The active Studio uses another executable or runtime.'
}
if($RequireLive){
    Require ($liveStudio.Count -eq 1 -and $tray.Count -eq 1) 'Start ReflexCore and wait for its tray before validating the live installation.'
    Add-Type -Path (Join-Path $runtime 'tools/ReflexCore-Supervisor.cs')
    foreach($role in 'Studio','Tray'){
        $owner=[ReflexCore.Bridge.SupervisorEndpoint]::Resolve($runtime,$role)
        Require ($owner -and $owner.IsLive()) "The canonical supervisor does not own the active $role."
    }
}
$integration=Get-LobbyConfiguration $runtime -Verify
$server=Split-Path $integration.Settings.server_exe -Parent
$build=$integration.Build
Require ($build -and $build.pilot_movement_protocol -eq 1) 'The CS 1.6 movement protocol is incompatible.'
foreach($item in @(
    @{file='hlds.exe';sha=$build.server_sha256},
    @{file='cstrike/maps/de_dust2.bsp';sha=$build.map_sha256},
    @{file='cstrike/addons/amxmodx/plugins/reflexcore_lobby.amxx';sha=$build.plugin_sha256},
    @{file='cstrike/addons/reflex-lobby/reflexcore_pilot_mm.dll';sha=$build.pilot_movement_sha256}
)){
    Assert-Cs16IntegrationHash (Get-Cs16IntegrationChild $server $item.file) $item.sha
}
[ordered]@{
    revision=$ExpectedRevision; desktop_launchers='canonical'; runtime_sha256=(Get-FileHash -LiteralPath $native).Hash
    studio_sha256=(Get-FileHash -LiteralPath $program).Hash; studio_processes=$liveStudio.Count; tray_processes=$tray.Count
    live_supervisors_checked=[bool]$RequireLive; integration_module_sha256=$build.plugin_sha256
    mcp_connection='requires independent live readback'
}|ConvertTo-Json -Compress
