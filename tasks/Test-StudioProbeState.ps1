#Requires -Version 5.1
param([Parameter(Mandatory)][string]$Scratch)
$ErrorActionPreference = 'Stop'
$root = [IO.Path]::GetFullPath($Scratch)
if (Test-Path -LiteralPath $root) { throw 'New scratch directory required.' }
[void](New-Item -ItemType Directory -Path $root)
$runtime = Join-Path $env:SystemRoot 'Microsoft.NET\Framework64\v4.0.30319'
$source = Join-Path $PSScriptRoot '..\ui\StudioProbe.cs'
$fixture = Join-Path $PSScriptRoot 'StudioProbeStateFixture.cs'
$exe = Join-Path $root 'StudioProbeStateFixture.exe'
& "$runtime\csc.exe" /nologo /target:exe "/out:$exe" $source $fixture
if ($LASTEXITCODE) { throw "Probe state fixture compilation failed: $LASTEXITCODE" }
& $exe
if ($LASTEXITCODE) { throw "Probe state fixture failed: $LASTEXITCODE" }
