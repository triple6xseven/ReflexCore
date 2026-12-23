# Source-tree fallback only. The packaged renderer uses the compiled host.
param([Parameter(Mandatory)][string]$Key,[Parameter(Mandatory)][string]$Value)
$ErrorActionPreference='Stop'
Add-Type -Path (Join-Path $PSScriptRoot 'ReflexCore-WidgetPreferences.cs') -ReferencedAssemblies System.Web.Extensions.dll,System.Core.dll
exit [ReflexCore.Bridge.WidgetPreferences]::RendererChange($Key,$Value)
