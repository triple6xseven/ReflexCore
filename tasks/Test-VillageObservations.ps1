# Exercise the private reader without enrollment, a live screen or any input.
$ErrorActionPreference = 'Stop'
$source = [IO.File]::ReadAllText((Join-Path $PSScriptRoot '../games/strategy/lab/controller.ps1.in'))
function Section([string]$from, [string]$until) {
    $a = $source.IndexOf($from, [StringComparison]::Ordinal)
    $b = $source.IndexOf($until, [StringComparison]::Ordinal)
    if ($a -lt 0 -or $b -le $a) { throw "Missing reader boundary $from" }
    $source.Substring($a, $b - $a)
}
$hud = Section 'public sealed class PracticeHud' 'public class ReadOnlyCapture'
$field = Section 'public static int[] Stationary(' 'public int[] Outcome('
Add-Type -TypeDefinition "using System; $hud public class ReadOnlyCapture { $field }"

# Generate a small label on a blank surface. No game images or private bindings.
$px = New-Object byte[] (960*540*4)
function Draw-Ink([int]$x, [int]$y, [int[]]$columns) {
    foreach ($column in $columns) {
        for ($row=0; $row -lt 16; $row++) {
            if ($column -band (1 -shl $row)) {
                $p = 4 * (960 * ($y + $row) + $x)
                $px[$p] = $px[$p+1] = $px[$p+2] = 245
            }
        }
        $x++
    }
}
foreach ($amount in 1,2) {
    [Array]::Clear($px,0,$px.Length)
    Draw-Ink 232 484 @(108,56,56,108,76)
    if ($amount -eq 1) { Draw-Ink 239 484 @(127,127) }
    else { Draw-Ink 238 484 @(115,115,91,91,79) }
    if ([PracticeHud]::CardStock($px,226,534,40) -ne $amount) { throw "Compact count $amount" }
    for ($y=484; $y -le 490; $y++) { [Array]::Clear($px,4*(960*$y+232),20) }
    if ([PracticeHud]::CardStock($px,226,534,40) -ne -1) { throw 'Count without multiplier' }
}
# Project a regular percentage at the lower HUD position. Require the
# suffix and keep the training counter and live reading independent.
$glyphs = @{}
foreach ($key in [PracticeHud].GetField('digits','NonPublic,Static').GetValue($null)) {
    if (!$glyphs.ContainsKey($key[0])) { $glyphs[$key[0]] = $key[1..($key.Length-1)] }
}
foreach ($value in 0,7,19,50,78,99) {
    [Array]::Clear($px,0,$px.Length)
    $x=932
    $label=[char[]][string]$value
    [array]::Reverse($label)
    foreach ($ch in $label) {
        $columns=$glyphs[[int]::Parse($ch)]
        $x-=$columns.Count
        Draw-Ink $x 442 $columns
        $x-=2
    }
    if ([PracticeHud]::LivePercent($px) -ne -1) { throw 'Unmarked number accepted' }
    Draw-Ink 934 442 $glyphs[10]
    if ([PracticeHud]::LivePercent($px) -ne $value) { throw "Live damage $value" }
}

# Only import the read-side state checks. There is no input adapter in this test.
. ([scriptblock]::Create((Section 'function Check-PrivateField(' 'function Send-PrivateChoice')))
. ([scriptblock]::Create((Section 'function Read-Front(' 'function Send-Support')))
$anchor=New-Object byte[] $px.Length
[Random]::new(29).NextBytes($anchor)
$battle=@{sealed=$true;generation=3;anchor=$anchor;plan=@{plan=@(1,2)};clock=[Diagnostics.Stopwatch]::StartNew()}
$report=@{generation=3;seq=1;snapshot=$px}
$phase=@{state=0}
$cancel=[Threading.ManualResetEvent]::new($false)
function Check-Stop { if ($cancel.WaitOne(0)) {throw 'Cancelled'} }
function Confirm-FieldHud { return $true }
function New-Observation {
    $report.seq++
    $report.snapshot=if ($report.seq -ge $recoverAt) {,$anchor} else {,$px}
}
function Read-Survey {
    $front = if ($report.seq -eq 2) { @(1,20,280,150,320,165) } else { @(2,25,630,260,614,239) }
    return @{front=$front}
}
function Assert-ViewStop([switch]$Dispatch) {
    try { Check-PrivateField -Dispatch:$Dispatch }
    catch { if ($phase.state -eq 34 -and $_.Exception.Message -ceq 'View changed') { return }; throw }
    throw 'Changed field accepted'
}
try {
    $recoverAt=3
    Assert-ViewStop -Dispatch
    if ($report.seq -ne 1) { throw 'Dispatch changed the approved frame' }
    Check-PrivateField
    if ($report.seq -ne 4 -or ![Object]::ReferenceEquals($battle.anchor,$anchor)) { throw 'Camera recovery lost its anchor' }
    $report.generation++
    Assert-ViewStop
    if ($report.seq -ne 4) { throw 'Crossed capture generation' }
    $report.generation=3
    $report.seq=1
    $recoverAt=1
    $spot=Read-Front 11 -AfterSelection
    if ($report.seq -ne 4 -or $spot.lane -ne 2 -or $spot.x -ne 614 -or $spot.y -ne 239) {
        throw 'Support did not wait for two fresh observations on one lane'
    }
} finally { $cancel.Dispose() }
'PASS: compact counts, live damage, camera recovery and post-selection tracking.'
