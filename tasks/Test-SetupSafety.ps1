#Requires -Version 5.1
# Exact installer sources, synthetic paths and test-only WMI/registration stubs.
# No Setup extraction, process query, registry or live installation is used.
$ErrorActionPreference='Stop'
$root=Join-Path ([IO.Path]::GetTempPath()) ('Reflex-setup-safety-'+[guid]::NewGuid().ToString('N'))
if(Test-Path -LiteralPath $root){throw 'Use a fresh scratch directory'}
[void][IO.Directory]::CreateDirectory($root)
$tag=[guid]::NewGuid().ToString('N')
$marker=Join-Path $root 'fixture.owned'
[IO.File]::WriteAllText($marker,$tag)
try{
    $net=Join-Path $env:SystemRoot 'Microsoft.NET\Framework64\v4.0.30319'
    $compiler=Join-Path $net 'csc.exe'
    $repo=Split-Path $PSScriptRoot -Parent
    $sources=@((Join-Path $repo 'packaging/ReflexCore-InstallPath.cs'),
        (Join-Path $repo 'packaging/ReflexCore-InstallTransaction.cs'),
        (Join-Path $PSScriptRoot 'SetupProcessGuardFixture.cs'),
        (Join-Path $PSScriptRoot 'SetupRecoveryDataFixture.cs'))
    foreach($main in 'SetupProcessGuardFixture','SetupRecoveryDataFixture'){
        $exe=Join-Path $root ($main+'.exe')
        & $compiler /noconfig /nologo /target:exe /warnaserror:0436 /reference:System.dll /reference:System.Core.dll /reference:System.Web.Extensions.dll "/main:$main" "/out:$exe" $sources
        if($LASTEXITCODE){throw "Installer safety fixture compilation failed: $main"}
        if($main -eq 'SetupRecoveryDataFixture'){& $exe $root}
        else {& $exe}
        if($LASTEXITCODE){throw "Installer safety fixture failed: $main"}
    }
    # Cross-boundary witness: exact typed MCP + Setup transaction, inert platform operations.
    $bridgeSources=@($sources)+@((Join-Path $repo 'tools/ReflexCore-Queue.cs'),
        (Join-Path $repo 'tools/ReflexCore-Mcp.cs'),
        (Join-Path $repo 'tools/ReflexCore-McpLab.cs'),
        (Join-Path $repo 'tools/ReflexCore-OracleObservationProtocol.cs'),
        (Join-Path $PSScriptRoot 'SetupBridgeRecoveryFixture.cs'))
    $exe=Join-Path $root 'SetupBridgeRecoveryFixture.exe'
    & $compiler /noconfig /nologo /target:exe /warnaserror:0436 /reference:System.dll /reference:System.Core.dll /reference:System.Web.Extensions.dll "/main:SetupBridgeRecoveryFixture" "/out:$exe" $bridgeSources
    if($LASTEXITCODE){throw 'Setup/Bridge fixture compilation failed'}
    & $exe $root
    if($LASTEXITCODE){throw 'Setup/Bridge recovery fixture failed'}
    # The real WMI/PowerShell witness is restricted to the disposable hosted
    # runner. Local and self-hosted runs still perform only inert fixture tests.
    if($env:GITHUB_ACTIONS -ceq 'true' -and $env:RUNNER_OS -ceq 'Windows' -and
       $env:RUNNER_ENVIRONMENT -ceq 'github-hosted'){
        $exe=Join-Path $root 'SetupProcessWmiFixture.exe'
        & $compiler /noconfig /nologo /target:exe /reference:System.dll /reference:System.Core.dll /reference:System.Management.dll "/out:$exe" (Join-Path $repo 'packaging/ReflexCore-InstallPath.cs') (Join-Path $PSScriptRoot 'SetupProcessWmiFixture.cs')
        if($LASTEXITCODE){throw 'Hosted WMI guard fixture compilation failed'}
        & $exe --hosted-owned-fixture
        if($LASTEXITCODE){throw 'Hosted WMI guard fixture failed'}
    }
}finally{
    $actual=(Resolve-Path -LiteralPath $root).ProviderPath
    if($actual -cne $root -or [IO.File]::ReadAllText($marker) -cne $tag -or
       ((Get-Item -LiteralPath $root -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) -or
       @(Get-ChildItem -LiteralPath $root -Recurse -Force -Attributes ReparsePoint).Count){
        throw 'Review fixture identity before cleanup'
    }
    Remove-Item -LiteralPath $actual -Recurse -Force
}
