#Requires -Version 5.1
[CmdletBinding()]
param([Parameter(Mandatory)][string]$Scratch,
      [Parameter(Mandatory)][string]$Assembly,
      [switch]$AllowInput,
      [switch]$PositionOnly,
      [switch]$TabsOnly,
      [switch]$EdgesOnly,
      [switch]$PairsOnly,
      [switch]$CorrectionOnly,
      [switch]$ExtendOnly,
      [switch]$PagesOnly,
      [switch]$ManualPages,
      [switch]$ManualDirect,
      [switch]$ManualChoices,
      [switch]$ManualWindows,
      [switch]$WindowsFindOnly,
      [switch]$ChoicesOnly,
      [switch]$ScrollOnly,
      [switch]$Manual)

$ErrorActionPreference = 'Stop'
$root = [IO.Path]::GetFullPath($Scratch)
if (Test-Path -LiteralPath $root) { throw 'Choose a new test directory.' }
$studio = (Get-Item -LiteralPath $Assembly).FullName
$studioHash = (Get-FileHash -LiteralPath $studio).Hash
Write-Output "Studio $studioHash"
Write-Output "Owned application test directory $root"
& "$PSScriptRoot/Build-Apps.ps1" -OutputDirectory $root
$dotnet = (Get-Command dotnet.exe -ErrorAction Stop).Source
$sdk = & $dotnet --list-sdks | Where-Object { $_ -match '^8\.\d+\.\d+ \[.+\]$' } | Select-Object -Last 1
if ($sdk -notmatch '^(\d+\.\d+\.\d+) \[(.+)\]$') { throw 'Install a .NET 8 SDK.' }
$csc = Join-Path $Matches[2] "$($Matches[1])/Roslyn/bincore/csc.dll"
$refs = Join-Path ([Environment]::GetFolderPath('ProgramFilesX86')) 'Reference Assemblies/Microsoft/Framework/.NETFramework/v4.8'
$assemblies = 'mscorlib','System','System.Core','System.Windows.Forms','System.Drawing','PresentationCore','PresentationFramework','WindowsBase','System.Xaml','System.Web.Extensions','UIAutomationClient','UIAutomationTypes'
$references = $assemblies | ForEach-Object { "-reference:$refs/$_.dll" }
$lab = [IO.Path]::GetFullPath("$PSScriptRoot/../replay_export")
$options = '-nologo','-noconfig','-nostdlib+','-langversion:latest','-optimize+','-deterministic+','-target:exe','-main:AppChecks','-platform:x64','-warnaserror+'
& $dotnet $csc @options @references "-out:$root/AppChecks.exe" "-win32manifest:$lab/fixtures/app.manifest" "$PSScriptRoot/AppChecks.cs" "$PSScriptRoot/DecisionChecks.cs" "$PSScriptRoot/WindowBounds.cs" "$lab/ReplayLab.cs" "$lab/ReplayStudy.cs"
if ($LASTEXITCODE) { throw 'Application checker compilation failed.' }
Get-FileHash -LiteralPath "$root/AppChecks.exe"
if (!$AllowInput) { Write-Output 'Built only. Use -AllowInput on a free interactive desktop to test the two owned windows.'; return }
if (![Environment]::UserInteractive) { throw 'An interactive desktop is required.' }
$session = [IO.Directory]::CreateDirectory("$root/session").FullName
$mode = if ($ManualWindows) { '--manual-windows' }
        elseif ($WindowsFindOnly) { '--windows-find' }
        elseif ($ManualChoices) { '--manual-choices' }
        elseif ($ManualDirect) { '--manual-direct' }
        elseif ($ManualPages -or ($Manual -and $PagesOnly)) { '--manual-pages' }
        elseif ($Manual -and $EdgesOnly) { '--manual-edges' } elseif ($Manual) { '--manual' }
        elseif ($PagesOnly) { '--pages' }
        elseif ($PositionOnly) { '--position' } elseif ($TabsOnly) { '--tabs' }
        elseif ($EdgesOnly) { '--edges' }
        elseif ($CorrectionOnly) { '--correction' }
        elseif ($ExtendOnly) { '--extend' }
        elseif ($PairsOnly) { '--pairs' } elseif ($ChoicesOnly) { '--choices' }
        elseif ($ScrollOnly) { '--scroll' } else { '--allow-owned-apps' }
& "$root/AppChecks.exe" $mode $studio $session
$rc = $LASTEXITCODE
if (Test-Path -LiteralPath "$session/checks.log") { Get-Content -LiteralPath "$session/checks.log" }
if ($rc -ne 0 -or (Get-FileHash -LiteralPath $studio).Hash -cne $studioHash) { throw "Application checks failed ($rc)." }
if ($mode.StartsWith('--manual')) { Write-Output 'Manual example windows closed. Inspect their outcome records separately.' }
elseif ($WindowsFindOnly) { Write-Output 'PASS both Windows Find filters with supplied gestures, Stop, reversal and dialog replacement.' }
else { Write-Output 'PASS owned WinForms and WPF windows with supplied gesture samples. No physical input hook tested.' }
