#Requires -Version 5.1
param([Parameter(Mandatory)][string]$Scratch,
      [string]$Assembly = "$PSScriptRoot\..\ui\bin\Release\net48\ReflexCore.Studio.dll")
$ErrorActionPreference = 'Stop'
$root = [IO.Path]::GetFullPath($Scratch)
$library = (Resolve-Path -LiteralPath $Assembly).ProviderPath
if (Test-Path -LiteralPath $root) { throw 'New scratch directory required.' }
[void](New-Item -ItemType Directory -Path $root)
$runtime = Join-Path $env:SystemRoot 'Microsoft.NET\Framework64\v4.0.30319'
$exe = Join-Path $root 'QueueInspectorFixture.exe'
& "$runtime\csc.exe" /nologo /target:exe "/out:$exe" "$PSScriptRoot\QueueInspectorFixture.cs"
if ($LASTEXITCODE) { throw 'Queue inspector fixture compilation failed.' }
& $exe $library
if ($LASTEXITCODE) { throw 'Queue inspector fixture failed.' }
