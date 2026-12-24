# The production snapshot helper is standalone: no WPF or browser is opened.
# Build a tiny temporary SDK project (same C# language as Studio) in cloud/local scratch.
$ErrorActionPreference='Stop'
$root=Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$work=Join-Path ([IO.Path]::GetTempPath()) ('reflex-media-row-reuse-'+[Guid]::NewGuid().ToString('N'))
try {
    [void][IO.Directory]::CreateDirectory($work)
    Copy-Item (Join-Path $root 'ui/MediaQueueSnapshot.cs') $work
    Copy-Item (Join-Path $PSScriptRoot 'Fixture.cs') $work
    [IO.File]::WriteAllText((Join-Path $work 'Program.cs'),'class Program { static void Main() { MediaQueueReuseFixture.Run(); } }')
    [IO.File]::WriteAllText((Join-Path $work 'Fixture.csproj'),'<Project Sdk="Microsoft.NET.Sdk"><PropertyGroup><TargetFramework>net8.0</TargetFramework><OutputType>Exe</OutputType><LangVersion>latest</LangVersion></PropertyGroup></Project>')
    & dotnet run --project (Join-Path $work 'Fixture.csproj') --configuration Release
    if ($LASTEXITCODE -ne 0) { throw 'MediaQueueReuseFixture failed' }
} finally { if ([IO.Directory]::Exists($work)) { [IO.Directory]::Delete($work,$true) } }
