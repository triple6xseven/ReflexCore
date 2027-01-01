#Requires -Version 5.1
# Compile only project-owned executables from a trusted checkout. This exercise
# never installs a binding or imports a receipt into an operator's profile.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Scratch,
    [ValidateSet('demonstrate','match-case','whole-word')][string]$Goal = 'demonstrate',
    [switch]$AllowInput,
    [switch]$Learn,
    [switch]$Controls,
    [switch]$AdmitPreview
)
$ErrorActionPreference='Stop'
$root = [IO.Path]::GetFullPath($Scratch)
if (Test-Path -LiteralPath $root) { throw 'Use an unused local exercise folder.' }
if (!$AllowInput -and ($Learn -or $AdmitPreview -or $Controls)) { throw 'An active exercise requires -AllowInput.' }
if ($AllowInput -and ![Environment]::UserInteractive) { throw 'Use an interactive Windows desktop.' }
$repo = [IO.Path]::GetFullPath("$PSScriptRoot/../..")
$assembly = (Get-Item -LiteralPath "$repo/ui/bin/Release/net48/ReflexCore.Studio.dll").FullName
$kit = Join-Path $root 'kit'
Write-Output "Owned Replay qualification folder $root"
$before = [IO.DriveInfo]::new([IO.Path]::GetPathRoot($root)).AvailableFreeSpace
$oldPins = $env:REFLEX_REPLAY_KIT_SHA256
Push-Location -LiteralPath $repo
try {
    [void](New-Item -ItemType Directory -Path $root)
    & "$PSScriptRoot/Test-Apps.ps1" -Scratch $kit -Assembly $assembly
    [void][IO.Directory]::CreateDirectory("$kit/Fonts")
    [IO.File]::Copy($assembly,"$kit/ReflexCore.Studio.dll")
    [IO.File]::Copy((Join-Path (Split-Path $assembly) 'Fonts/catalog.json'),"$kit/Fonts/catalog.json")
    $names = 'AppChecks.exe','FindForms.exe','FindWpf.exe','ReflexCore.Studio.dll','Fonts/catalog.json'
    $pins = foreach ($name in $names) { (Get-FileHash -LiteralPath "$kit/$name" -Algorithm SHA256).Hash.ToLowerInvariant() }
    $env:REFLEX_REPLAY_KIT_SHA256 = $pins -join ','
    $options = '--locked','--bin','reflexcore','--features','owned-replay'
    if (!$AllowInput) {
        & cargo build @options
        if ($LASTEXITCODE) { throw 'Replay qualification build failed.' }
        Write-Output 'Built only. Use -AllowInput in a fresh exercise folder to open the two owned windows.'
        return
    }
    $command = 'learning','replay','qualify',$kit,"$root/study",$Goal,'--allow-owned-input'
    if ($Learn) { $command += '--learn' }
    if ($Controls) { $command += '--controls' }
    if ($AdmitPreview) { $command += '--admit-preview' }
    Write-Output "Goal $Goal. Samples $Learn. Exercise preview admission $AdmitPreview. Press Run app checks to begin."
    if ($Goal -eq 'demonstrate') {
        Write-Output 'Wait for Ready, then click ONE search option in Find in notes. Let Replay finish the remaining checks.'
    }
    & cargo run @options -- @command
    if ($LASTEXITCODE) { throw 'Owned Replay qualification did not complete. Inspect the private exercise folder.' }
} finally {
    $env:REFLEX_REPLAY_KIT_SHA256 = $oldPins
    Pop-Location
    $after = [IO.DriveInfo]::new([IO.Path]::GetPathRoot($root)).AvailableFreeSpace
    Write-Output "Free bytes before $before, after $after. Retained the generated exercise and its private evidence in $root."
}
