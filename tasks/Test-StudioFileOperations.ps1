[CmdletBinding()]
param()
$ErrorActionPreference='Stop'
$root=Split-Path $PSScriptRoot -Parent
$studio=Join-Path $root 'ui/bin/Release/net48/ReflexCore.Studio.dll'
$fixture=Join-Path ([IO.Path]::GetTempPath()) ('Reflex-FileOperations-'+[guid]::NewGuid().ToString('N'))
[void][IO.Directory]::CreateDirectory($fixture)
try {
    $exe=Join-Path $fixture 'fixture.exe'
    $compiler=Join-Path ([Runtime.InteropServices.RuntimeEnvironment]::GetRuntimeDirectory()) 'csc.exe'
    & $compiler /nologo /target:exe ("/out:"+$exe) (Join-Path $PSScriptRoot 'StudioFileOperationsFixture.cs')
    if($LASTEXITCODE -ne 0){throw 'File workspace ownership fixture did not compile.'}
    & $exe $studio
    if($LASTEXITCODE -ne 0){throw 'File workspace ownership qualification failed.'}
    # Pure queue inspector state checks reuse the exact compiled Studio DLL.
    & (Join-Path $PSScriptRoot 'Test-QueueInspector.ps1') -Assembly $studio -Scratch (Join-Path $fixture 'queue-inspector')
} finally {
    [IO.Directory]::Delete($fixture,$true)
}
