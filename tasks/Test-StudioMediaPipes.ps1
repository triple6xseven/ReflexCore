[CmdletBinding()]
param()
$ErrorActionPreference='Stop'
$root=Split-Path $PSScriptRoot -Parent
$studio=Join-Path $root 'ui/bin/Release/net48/ReflexCore.Studio.dll'
$fixture=Join-Path ([IO.Path]::GetTempPath()) ('Reflex-Media-Pipes-'+[guid]::NewGuid().ToString('N'))
$release=Join-Path $fixture 'target/release'
[void][IO.Directory]::CreateDirectory($release)
try {
    $exe=Join-Path $release 'reflexcore.exe'
    $compiler=Join-Path ([Runtime.InteropServices.RuntimeEnvironment]::GetRuntimeDirectory()) 'csc.exe'
    & $compiler /nologo /target:exe ("/out:"+$exe) (Join-Path $PSScriptRoot 'MediaPipeFixture.cs')
    if($LASTEXITCODE -ne 0){throw 'Media pipe fixture did not compile.'}
    & $exe test $studio $fixture
    if($LASTEXITCODE -ne 0){throw 'Studio media pipe qualification failed.'}
} finally {
    [IO.Directory]::Delete($fixture,$true)
}
