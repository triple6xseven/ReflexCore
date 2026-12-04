#requires -Version 5.1
param(
    [Parameter(Mandatory)][string]$HLSDK,
    [Parameter(Mandatory)][string]$MetamodSDK,
    [Parameter(Mandatory)][string]$OutputDirectory
)
$ErrorActionPreference='Stop'
$src=Join-Path (Split-Path $PSScriptRoot -Parent) 'games/cs16-practice/pilot-move'
function Checked-Sdk([string]$Path,[string]$Revision) {
    $resolved=(Resolve-Path -LiteralPath $Path).ProviderPath
    if((git -C $resolved rev-parse HEAD) -cne $Revision -or
        (git -C $resolved status --porcelain --untracked-files=all)){throw "SDK checkout must match clean revision $Revision."}
    return $resolved
}
$hl=Checked-Sdk $HLSDK 'a0edb7792a96998d349325bebab8ea41ec5cb239'
$mm=Checked-Sdk $MetamodSDK '18a10db686702e8ae9e0fcb5b5febf8881dc9c2d'
$out=[IO.Directory]::CreateDirectory([IO.Path]::GetFullPath($OutputDirectory)).FullName
$vswhere=Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio/Installer/vswhere.exe'
$install=& $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if(!$install){throw 'Visual Studio C++ x86 build tools are required.'}
$vsdev=Join-Path $install 'Common7/Tools/Microsoft.VisualStudio.DevShell.dll'
Import-Module -Name $vsdev
Enter-VsDevShell -VsInstallPath $install -SkipAutomaticLocation -DevCmdArguments '-arch=x86 -host_arch=x64' | Out-Null
$flags=@('/nologo','/std:c++17','/W3','/O2','/MT','/Brepro','/EHsc','/DWIN32','/DNOMINMAX')
foreach($dir in 'common','dlls','engine','pm_shared','public'){$flags+=('/I'+(Join-Path $hl $dir))}
$flags+=('/I'+(Join-Path $mm 'metamod'))
Push-Location -LiteralPath $out
try{
    & cl.exe @flags /LD (Join-Path $src 'pilot_move.cpp') /link /Brepro /INCREMENTAL:NO /NOIMPLIB ('/DEF:'+(Join-Path $src 'exports.def')) /OUT:reflexcore_pilot_mm.dll
    if($LASTEXITCODE){throw 'Pilot movement DLL compilation failed.'}
    & cl.exe @flags (Join-Path $src 'test_move.cpp') /link /Brepro /INCREMENTAL:NO /OUT:test_move.exe
    if($LASTEXITCODE){throw 'Pilot movement test compilation failed.'}
    & .\test_move.exe
    if($LASTEXITCODE){throw 'Pilot movement contract check failed.'}
    Get-FileHash -LiteralPath (Join-Path $out 'reflexcore_pilot_mm.dll')
}finally{Pop-Location}
