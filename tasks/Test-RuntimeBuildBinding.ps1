#Requires -Version 5.1
# Exact source and owned synthetic callback fixtures; no worker or Studio launch.
$ErrorActionPreference='Stop'
$root=Join-Path ([IO.Path]::GetTempPath()) ('Reflex-runtime-binding-'+[guid]::NewGuid().ToString('N'))
if(Test-Path -LiteralPath $root){throw 'Use a fresh scratch directory'}
[void][IO.Directory]::CreateDirectory($root)
$tag=[guid]::NewGuid().ToString('N')
$marker=Join-Path $root 'fixture.owned'
[IO.File]::WriteAllText($marker,$tag)
try{
    $runtime=Join-Path $env:SystemRoot 'Microsoft.NET\Framework64\v4.0.30319'
    $tools=(Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..\tools')).ProviderPath
    $exe=Join-Path $root 'RuntimeBuildBindingFixture.exe'
    & "$runtime\csc.exe" /nologo /target:exe "/out:$exe" /reference:System.Web.Extensions.dll (Join-Path $tools 'ReflexCore-Queue.cs') (Join-Path $tools 'ReflexCore-Mcp.cs') (Join-Path $tools 'ReflexCore-McpLab.cs') (Join-Path $tools 'ReflexCore-OracleObservationProtocol.cs') (Join-Path $PSScriptRoot 'RuntimeBuildBindingFixture.cs')
    if($LASTEXITCODE){throw 'Runtime binding fixture compilation failed'}
    & $exe $root
    if($LASTEXITCODE){throw 'Runtime binding fixture failed'}
}finally{
    $actual=(Resolve-Path -LiteralPath $root).ProviderPath
    if($actual -cne $root -or [IO.File]::ReadAllText($marker) -cne $tag -or
       ((Get-Item -LiteralPath $root).Attributes -band [IO.FileAttributes]::ReparsePoint) -or
       @(Get-ChildItem -LiteralPath $root -Recurse -Force -Attributes ReparsePoint).Count){throw 'Review fixture identity before cleanup'}
    Remove-Item -LiteralPath $actual -Recurse -Force
}
