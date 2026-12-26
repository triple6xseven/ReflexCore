# Windows PowerShell, desktop .NET. No live window, input device or user preset is used.
[CmdletBinding()]
param([string]$Assembly)
$ErrorActionPreference = 'Stop'
if ($PSVersionTable.PSEdition -ne 'Desktop') { throw 'Use Windows PowerShell.' }
if (!$PSBoundParameters.ContainsKey('Assembly')) {
    $Assembly = Join-Path $PSScriptRoot '..\ui\bin\Release\net48\ReflexCore.Studio.dll'
}
$studio = [Reflection.Assembly]::LoadFrom((Resolve-Path -LiteralPath $Assembly).ProviderPath)
$flags = [Reflection.BindingFlags]'Static,Instance,Public,NonPublic'
function New-ReplayObject([string]$Name, [object[]]$Values = @()) {
    $type = $studio.GetType(('ReflexCore.Studio.' + $Name), $true)
    $ctor = $type.GetConstructors([Reflection.BindingFlags]'Public,NonPublic,Instance')[0]
    for ($i=0; $i -lt $Values.Count; $i++) { $Values[$i] = $Values[$i].PSObject.BaseObject }
    $ctor.Invoke($Values)
}
function Invoke-ReplayMember($Item, [string]$Name, [object[]]$Values = @()) {
    for ($i=0; $i -lt $Values.Count; $i++) { $Values[$i] = $Values[$i].PSObject.BaseObject }
    $Item.GetType().GetMethod($Name, $flags).Invoke($Item, $Values)
}
function Assert-Rejected([scriptblock]$Probe) {
    try { & $Probe }
    catch {
        if ($_.Exception.GetBaseException() -is [IO.InvalidDataException] -or
            $_.Exception.GetBaseException() -is [IO.IOException] -or
            $_.Exception.GetBaseException() -is [Security.Cryptography.CryptographicException]) { return }
        throw
    }
    throw 'Invalid replay accepted.'
}

$root = [IO.Path]::GetFullPath([IO.Path]::GetTempPath())
$leaf = 'rc-replay-' + [guid]::NewGuid().ToString('N')
$dir = Join-Path $root $leaf
Write-Host "Replay scratch $dir"
$null = New-Item -ItemType Directory -Path $dir
try {
    $store = New-ReplayObject ReplayStore @($dir)
    $lib = Invoke-ReplayMember $store Load
    if ($lib.Shortcuts -or $lib.Slots.Count -ne 5 -or $lib.Keys.Count -ne 8) { throw 'Wrong defaults.' }
    $lib.Keys[3] = 6
    Assert-Rejected { Invoke-ReplayMember $store Save @($lib) }
    $lib.Keys[3] = 4
    $lib.Shortcuts = $true
    $lib.Active = 2
    $lib.Slots[2].Name = 'Scroll and drag'
    $lib.Slots[2].Speed = 4
    Assert-Rejected { Invoke-ReplayMember $store Save @($lib) }
    $lib.Slots[2].Speed = 2
    $take = New-ReplayObject ReplayTake
    $take.App = 'A' * 64
    $take.Width = 1765
    $take.Height = 993
    $lib.Slots[2].Take = $take
    $ms = 0
    foreach ($op in 'Press','Move','Release','Wheel') {
        $s = New-ReplayObject ReplayStep
        $s.Op = $op
        $s.X = 882 + $ms
        $s.Y = 496
        $s.Ms = $ms
        $s.Surface = 1234
        if ($op -eq 'Wheel') { $s.Wheel = -120 }
        $take.Steps.Add($s)
        $ms += 60
    }
    if (!(Invoke-ReplayMember $take Fits @(960,540)) -or (Invoke-ReplayMember $take Fits @(900,600))) {
        throw 'Window fit mismatch.'
    }
    $map = $take.GetType().GetMethod('Map', $flags)
    foreach ($p in 0,882,1764) {
        $x = $map.Invoke($null, @($p,1765,960))
        if ($x -ne @{'0'=0;'882'=480;'1764'=959}["$p"]) { throw 'Position mapping failed.' }
    }
    if ((Invoke-ReplayMember $take SuggestedPace) -ne 1) { throw 'Unexpected timing for a new recording.' }
    $take.Missed[1] = 1
    if ((Invoke-ReplayMember $take SuggestedPace) -ne 0) { throw 'Slow timing was not suggested.' }
    $take.Worked[2] = 1
    if ((Invoke-ReplayMember $take SuggestedPace) -eq 2) { throw 'One vote should not speed up replay.' }
    $take.Worked[2] = 2
    if ((Invoke-ReplayMember $take SuggestedPace) -ne 2) { throw 'Feedback was ignored.' }
    $take.Steps[1].Surface = 0
    Assert-Rejected { Invoke-ReplayMember $store Save @($lib) }
    $take.Steps[1].Surface = 1234
    $take.Steps[2].Op = 'Move'
    Assert-Rejected { Invoke-ReplayMember $store Save @($lib) }
    $take.Steps[2].Op = 'Release'
    $take.Steps[1].X = 1765
    Assert-Rejected { Invoke-ReplayMember $store Save @($lib) }
    $take.Steps[1].X = 942
    $take.Steps[3].Ms = 120001
    Assert-Rejected { Invoke-ReplayMember $store Save @($lib) }
    $take.Steps[3].Ms = 180
    Invoke-ReplayMember $store Save @($lib)
    $file = Join-Path $dir 'replay-v1.bin'
    if ([Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($file)).Contains($lib.Slots[2].Name)) {
        throw 'Preset label persisted as plain text.'
    }
    $reader = New-ReplayObject ReplayStore @($dir)
    $copy = Invoke-ReplayMember $reader Load
    if ((Invoke-ReplayMember $copy LearningSummary) -notlike '1 recording*2 gestures*2 worked*1 missed') {
        throw 'Private demonstration summary is missing or inconsistent.'
    }
    if (!$copy.Shortcuts -or $copy.Slots[2].Speed -ne 2 -or $copy.Active -ne 2 -or $copy.Keys[3] -ne 4 -or
        $copy.Slots[2].Take.Steps[3].Wheel -ne -120 -or $copy.Slots[2].Take.Worked[2] -ne 2) {
        throw 'Round-trip failed.'
    }
    $original = (Get-FileHash $file).Hash
    $copy.Slots[2].Previous = $copy.Slots[2].Take
    $copy.Slots[2].Take = $null
    Invoke-ReplayMember $reader Save @($copy)
    if ((Get-FileHash "$file.previous").Hash -cne $original) { throw 'Rollback mismatch.' }
    Assert-Rejected { Invoke-ReplayMember $store Save @($lib) }
    $again = Invoke-ReplayMember $reader Load
    if ($again.Slots[2].Previous.Steps.Count -ne 4 -or $again.Slots[2].Take) { throw 'Replacement was lost.' }
    [IO.File]::WriteAllBytes($file, [byte[]](42,42,42))
    Assert-Rejected { Invoke-ReplayMember $reader Load }
    Assert-Rejected { Invoke-ReplayMember $reader Save @($lib) }
    'PASS ReflexReplay: timing, mapping, shortcuts, gesture bounds, feedback, encrypted round-trip, recovery and writer conflicts.'
}
finally {
    if ((Resolve-Path -LiteralPath $dir).ProviderPath -ieq (Join-Path $root $leaf) -and
        !((Get-Item -LiteralPath $dir).Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        foreach ($name in 'replay-v1.bin','replay-v1.bin.previous') {
            $item = Join-Path $dir $name
            if (Test-Path -LiteralPath $item -PathType Leaf) { Remove-Item -LiteralPath $item }
        }
        [IO.Directory]::Delete($dir)
    }
}
