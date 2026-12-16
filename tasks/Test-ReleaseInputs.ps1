#Requires -Version 5.1
# No network, compilation, registration or installation.
[CmdletBinding()]
param([string]$InputDirectory,[string]$NoticeDirectory)
$ErrorActionPreference='Stop'
$root=Split-Path $PSScriptRoot -Parent
. (Join-Path $root 'tools/ReflexCore-ReleaseInputs.ps1')
$builder=Join-Path $root 'packaging/Build-WindowsRelease.ps1'
$files=Get-ReflexReleaseInputs
if($files.Count -ne 8 -or @($files.Keys | Where-Object {$files[$_][0] -le 0 -or $files[$_][1] -cnotmatch '^[A-F0-9]{64}$'}).Count){
    throw 'Unexpected release input inventory'
}
function Expect-Refusal([scriptblock]$check,[string]$prefix){
    try { & $check }
    catch {
        if(!$_.Exception.Message.StartsWith($prefix,[StringComparison]::Ordinal)){throw}
        return
    }
    throw "Accepted an invalid input. Expected $prefix"
}

$notes='ReflexCore/runtime/LICENSE-GODOT.txt','ReflexCore/runtime/THIRD-PARTY.txt'
$testRoot=Join-Path ([IO.Path]::GetTempPath()) ('reflex-inputs-'+[guid]::NewGuid().ToString('N'))
if(Test-Path -LiteralPath $testRoot){throw 'Use a fresh input test path'}
[void][IO.Directory]::CreateDirectory($testRoot)
$sample=Join-Path $testRoot 'sample.bin'
try {
    foreach($rel in $files.Keys){
        Expect-Refusal { Assert-ReflexReleaseInput $rel $sample } 'Missing or unknown release input'
    }
    [IO.File]::WriteAllBytes($sample,[byte[]]@(1,2,3))
    foreach($rel in $files.Keys){
        Expect-Refusal { Assert-ReflexReleaseInput $rel $sample } 'Unexpected size or link'
    }
    $refuse=@{Godot=$sample;Net48=$sample;AvatarDirectory=$testRoot;GodotNoticeDirectory=$testRoot;CheckInputsOnly=$true}
    $app=([xml](Get-Content -LiteralPath (Join-Path $root 'ui/StudioVersion.props') -Raw)).Project.PropertyGroup.Version
    if((Get-ReflexSetupVersion) -cne "$app-windows.1" -or
       (Get-ReflexSetupVersion "$app-windows.2") -cne "$app-windows.2"){throw 'Wrong Windows package version.'}
    foreach($invalid in '0.7.1-alpha.2-windows.6',"$app-windows.0","$app-windows.1-extra"){
        Expect-Refusal { & $builder @refuse -Version $invalid } 'Setup version must match'
    }
    Expect-Refusal { & $builder @refuse } 'Unexpected size or link'
    foreach($rel in @($notes)+@('ReflexCore/data/companion3d/avatar.vrm')){
        [IO.File]::WriteAllBytes($sample,[byte[]]::new($files[$rel][0]))
        Expect-Refusal { Assert-ReflexReleaseInput $rel $sample } 'Release input checksum mismatch'
    }
    Write-Output 'PASS: missing, short and same-length substitutions rejected by the Windows input checks.'
    if($InputDirectory -or $NoticeDirectory){
        if(!$InputDirectory -or !$NoticeDirectory){throw 'Supply both approved inputs and notices.'}
        $ok=@{Godot=(Join-Path $InputDirectory 'Godot.exe');Net48=(Join-Path $InputDirectory 'net48.exe')
            AvatarDirectory=$InputDirectory;GodotNoticeDirectory=$NoticeDirectory;CheckInputsOnly=$true}
        & $builder @ok
        $ok.GodotNoticeDirectory=$testRoot
        Expect-Refusal { & $builder @ok } 'Missing or unknown release input ReflexCore/runtime/LICENSE-GODOT.txt'
        Write-Output 'PASS: the complete external input set passed and missing local notices stopped inspection.'
    }
} finally {
    # Never follow a substituted fixture root or delete recursively.
    if(!((Get-Item -LiteralPath $testRoot -Force).Attributes -band [IO.FileAttributes]::ReparsePoint)){
        if([IO.File]::Exists($sample)){[IO.File]::Delete($sample)}
        [IO.Directory]::Delete($testRoot,$false)
    }
}
