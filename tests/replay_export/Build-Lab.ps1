[CmdletBinding()]
param([Parameter(Mandatory)][string]$OutputDirectory)
$ErrorActionPreference = 'Stop'
$root = [IO.Path]::GetFullPath($OutputDirectory)
[void][IO.Directory]::CreateDirectory($root)
$dotnet = (Get-Command dotnet.exe -ErrorAction Stop).Source
$sdk = & $dotnet --list-sdks | Where-Object { $_ -match '^8\.\d+\.\d+ \[.+\]$' } | Select-Object -Last 1
if ($sdk -notmatch '^(\d+\.\d+\.\d+) \[(.+)\]$') { throw 'Install a .NET 8 SDK.' }
$csc = Join-Path $Matches[2] "$($Matches[1])/Roslyn/bincore/csc.dll"
$refs = Join-Path ([Environment]::GetFolderPath('ProgramFilesX86')) 'Reference Assemblies/Microsoft/Framework/.NETFramework/v4.8'
$assemblies = 'mscorlib','System','System.Core','System.Windows.Forms','System.Drawing','PresentationCore','PresentationFramework','WindowsBase','System.Xaml','System.Web.Extensions','UIAutomationClient','UIAutomationTypes'
$references = $assemblies | ForEach-Object { "-reference:$refs/$_.dll" }
& $dotnet $csc -nologo -noconfig -nostdlib+ -langversion:latest -deterministic+ -optimize+ -target:winexe -platform:x64 -warnaserror+ @references "-out:$root/ReplayLab.exe" "-win32manifest:$PSScriptRoot/fixtures/app.manifest" "$PSScriptRoot/ReplayLab.cs"
if ($LASTEXITCODE) { throw 'Lab compilation failed.' }
Get-FileHash -LiteralPath "$root/ReplayLab.exe"
