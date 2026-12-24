# No live WMI, DXGI, NVIDIA driver, Studio window or local profile is accessed.
$ErrorActionPreference='Stop'
$root=Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
Add-Type -Path @((Join-Path $root 'tools/ReflexCore-ResourceCounters.cs'),(Join-Path $PSScriptRoot 'Fixture.cs')) -ReferencedAssemblies System.Management.dll,System.Core.dll
[ResourceCountersFixture]::Run()
