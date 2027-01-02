# Windows PowerShell 5.1. Opt in to two visible test windows. No global
# registration, user preset library or automated actions in interactive mode.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$StudioRoot,
    [Parameter(Mandatory)][string]$ScratchParent,
    [ValidateSet('Forms','Wpf')][string]$Adapter='Forms',
    [ValidateSet('Manual','Qualify','Panel')][string]$Run='Manual',
    [string]$Assembly,
    [switch]$Interactive
)
$ErrorActionPreference = 'Stop'
if (!$Interactive -or ![Environment]::UserInteractive -or $PSVersionTable.PSEdition -ne 'Desktop') {
    throw 'Use -Interactive from Windows PowerShell on a test desktop.'
}
$root = (Resolve-Path -LiteralPath $StudioRoot).ProviderPath
if (!$Assembly) { $Assembly = Join-Path $root 'ui/bin/Release/net48/ReflexCore.Studio.dll' }
$dll = (Resolve-Path -LiteralPath $Assembly).ProviderPath
$capture = Join-Path $root 'target/release/reflex-vision-capture.exe'
$here = Join-Path $PSScriptRoot '../tests/replay_export'
$parent = (Resolve-Path -LiteralPath $ScratchParent).ProviderPath
if ($parent.StartsWith('\\') -or ((Get-Item -LiteralPath $parent).Attributes -band [IO.FileAttributes]::ReparsePoint) -or
    [IO.Path]::GetFileName($dll) -cne 'ReflexCore.Studio.dll' -or !(Test-Path -LiteralPath $capture -PathType Leaf)) {
    throw 'Use a local build and a disposable local workspace.'
}
$dir = Join-Path $parent ('interactive-' + [guid]::NewGuid().ToString('N'))
$drive = [IO.DriveInfo]::new([IO.Path]::GetPathRoot($dir))
$before = $drive.AvailableFreeSpace
Write-Output "Owned interactive Replay scratch $dir - free $before"
[void][IO.Directory]::CreateDirectory($dir)
$env:TMP=$env:TEMP=$dir
$bin = Join-Path $dir 'bin'
& "$here/fixtures/Build-Fixtures.ps1" -OutputDirectory $bin | Out-Null
& "$here/Build-Lab.ps1" -OutputDirectory $bin | Out-Null
$exe=Join-Path $bin ('Replay'+$Adapter+'Fixture.exe')
$runner=Join-Path $bin 'ReplayLab.exe'
$ids=[ordered]@{
    purpose='Visible owned Replay qualification. Close both windows before removing disposable presets and fixture output.'
    scratch=$dir; free_before=$before; adapter=$Adapter; mode=$Run
    studio=(Get-FileHash $dll).Hash; capture=(Get-FileHash $capture).Hash
    fixture=(Get-FileHash $exe).Hash; host=(Get-FileHash $runner).Hash
    forms=(Get-FileHash (Join-Path $bin 'ReplayFormsFixture.exe')).Hash
    wpf=(Get-FileHash (Join-Path $bin 'ReplayWpfFixture.exe')).Hash
    assessor=(Get-FileHash (Join-Path $bin 'ReplayAssessment.exe')).Hash
}
$record=Join-Path $dir 'session.json'
$ids|ConvertTo-Json|Set-Content -LiteralPath $record -Encoding UTF8
$fixtureDir=Join-Path $dir 'fixture'
$session=Join-Path $dir 'replay'
function Quote-Argument([string]$Value) { '"' + $Value.TrimEnd('\') + '"' }
$arguments = @('--interactive',(Quote-Argument $dll),(Quote-Argument $root),(Quote-Argument $session))
if ($Run -ne 'Manual') {
    if ($Adapter -ne 'Forms') { throw 'Show the study lesson in Forms.' }
    $plan = Join-Path $dir 'plan'
    $locked = if ($Run -eq 'Panel') { & "$here/New-Panel.ps1" -OutputDirectory $plan }
              else { & "$here/New-Qualification.ps1" -OutputDirectory $plan }
    $ids.manifest = $locked.ManifestSha256
    $ids.freeze = $locked.FreezeSha256
    $ids.lesson_link = 'owned.export.demo.v1'
    $ids.publication = 'owned.export.publication.v1'
    $arguments[0] = '--study'
    $arguments += @((Quote-Argument $locked.Manifest),$ids.manifest)
    Write-Output "Mode $Run. Manifest $($ids.manifest). Freeze $($ids.freeze)."
}
$fixture=Start-Process -FilePath $exe -WorkingDirectory $dir -ArgumentList @('--root',(Quote-Argument $fixtureDir)) -WindowStyle Normal -PassThru
$ids.fixture_pid=$fixture.Id
$ids|ConvertTo-Json|Set-Content -LiteralPath $record -Encoding UTF8
$ready=Join-Path $fixtureDir 'ack.txt'
$start=[Diagnostics.Stopwatch]::StartNew()
function Test-FixtureStartup {
    if (!(Test-Path -LiteralPath $ready -PathType Leaf)) { return $false }
    $stream=[IO.File]::Open($ready,'Open','Read','ReadWrite')
    try { return ([IO.StreamReader]::new($stream)).ReadLine() -ceq '0 ok' }
    finally { $stream.Dispose() }
}
while (!(Test-FixtureStartup)) {
    if ($fixture.HasExited -or $start.ElapsedMilliseconds -gt 10000) { throw 'Fixture did not become ready.' }
    Start-Sleep -Milliseconds 80
}
$desk=Start-Process -FilePath $runner -WorkingDirectory $dir -ArgumentList $arguments -WindowStyle Normal -PassThru
$ids.desk_pid=$desk.Id
$ids.free_after_build=$drive.AvailableFreeSpace
$ids|ConvertTo-Json|Set-Content -LiteralPath $record -Encoding UTF8
if ($desk.WaitForExit(2000)) { throw "Replay panel did not open. Inspect the local scratch directory." }
Write-Output "Select the Replay Export $Adapter window in the ReflexReplay panel. Stop with Esc. Close both windows after checking the result."
if ($Run -ne 'Manual') {
    Write-Output 'Teach Export once. Each group button starts a separate foreground test process and explicitly allows at most one export per case. Esc stops the run.'
}
