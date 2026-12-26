#Requires -Version 5.1
# Exercise the packaged UI reader without profile discovery or input.
[CmdletBinding()]
param([string]$Root = (Split-Path $PSScriptRoot -Parent), [switch]$Measure)

$ErrorActionPreference = 'Stop'
$root = (Get-Item -LiteralPath $Root).FullName
Add-Type -AssemblyName PresentationFramework,PresentationCore,WindowsBase
$asm = [Reflection.Assembly]::LoadFrom((Join-Path $root 'ui/bin/Release/net48/ReflexCore.Studio.dll'))
$type = $asm.GetType('ReflexCore.Studio.StrategySnapshot', $true)
$private = [Reflection.BindingFlags]'Static,NonPublic'
$sample = $type.GetMethod('Sample', $private).Invoke($null, $null)
foreach ($wide in $true, $false) {
    $result = $type.GetMethod('Analyze', $private).Invoke($null, @($root, $sample, $wide))
    if ($result.visible.Count -ne 4 -or !$result.row.Count -or !$result.routes -or $result.edge -ne 0 -or $result.map.Count -ne 16) {
        throw 'Field sample lost cards or the measured outline.'
    }
}
$blank = [byte[]]::new(960*540*4)
$result = $type.GetMethod('Analyze', $private).Invoke($null, @($root, $blank, $true))
if ($result.visible.Count -or $result.row.Count -or $result.routes) { throw 'Empty chart inherited a prior field.' }
# One native process, two different frames, distinct receipt numbers.
$reader = $type.GetNestedType('Reader', [Reflection.BindingFlags]'NonPublic')
$internal = [Reflection.BindingFlags]'Instance,NonPublic'
$stream = $reader.GetConstructors($internal)[0].Invoke(@($root))
try {
    $method = $reader.GetMethod('Read', $internal)
    $one = $method.Invoke($stream, @($sample, $true, [long]100, 0, $false))
    $two = $method.Invoke($stream, @($blank, $false, [long]200, 0, $false))
    if ($one.seq -ne 1 -or $two.seq -ne 2 -or !$one.routes -or $two.routes -or $two.visible.Count -or $two.row.Count) {
        throw 'A stale opening survived the live reader.'
    }
} finally { $stream.Dispose() }

# Optional paired local measurement. Same synthetic pixels, one native
# reader, alternating modes. The native timer excludes pipe transfer.
if ($Measure) {
    $stream = $reader.GetConstructors($internal)[0].Invoke(@($root))
    function Quantile([double[]]$Values, [double]$Fraction) {
        $sorted = @($Values | Sort-Object)
        [math]::Round($sorted[[int][math]::Ceiling($Fraction * $sorted.Count) - 1], 3)
    }
    try {
        $timer = [Diagnostics.Stopwatch]::new()
        $samples = foreach ($i in 1..70) {
            $wide = $i % 2 -eq 1
            $timer.Restart()
            $scan = $method.Invoke($stream, @($sample, $wide, [long]$i, 0, $false))
            $timer.Stop()
            if ($scan.seq -ne $i -or $scan.visible.Count -ne 4 -or !$scan.routes -or
                !$scan.row.Count -or $scan.edge -ne 0) { throw "Invalid measured reply $i" }
            if ($i -gt 10) {
                [pscustomobject]@{
                    wide = $wide
                    entries = $scan.row.Count
                    openings = $scan.routes
                    native = $scan.us / 1000.0
                    roundtrip = $timer.Elapsed.TotalMilliseconds
                }
            }
        }
        foreach ($wide in $true, $false) {
            $rows = @($samples | Where-Object { $_.wide -eq $wide })
            if ($rows.Count -ne 30 -or @($rows.openings | Select-Object -Unique).Count -ne 1 -or
                @($rows.entries | Select-Object -Unique).Count -ne 1) { throw 'Inconsistent sample geometry' }
            [ordered]@{
                wide = $wide
                warmups = 5
                reads = $rows.Count
                openings = $rows[0].openings
                entries = $rows[0].entries
                nativeP50Ms = Quantile $rows.native 0.50
                nativeP95Ms = Quantile $rows.native 0.95
                roundTripP50Ms = Quantile $rows.roundtrip 0.50
                roundTripP95Ms = Quantile $rows.roundtrip 0.95
            } | ConvertTo-Json -Compress
        }
    } finally { $stream.Dispose() }
}

$ref = Join-Path $root 'games/strategy/lab/reference'
$cues = (Get-Content -LiteralPath (Join-Path $ref 'menu.json') -Raw | ConvertFrom-Json).refs
$panels = Get-Content -LiteralPath (Join-Path $ref 'panels.json') -Raw | ConvertFrom-Json
if ($cues.Count -ne 3 -or $panels.Count -ne 3) { throw 'Practice references are incomplete.' }
foreach ($i in 0..2) {
    if ($cues[$i].Count -ne @(2,6,7)[$i] -or $panels[$i].labels.Count -ne $cues[$i].Count -or
        $panels[$i].PSObject.Properties['sha']) { throw 'Invalid menu shape.' }
    foreach ($word in $cues[$i]) {
        if ($word.ink.Count -ne $word.width + $word.height + 32) { throw 'Invalid label projection.' }
    }
}
$observer = Join-Path $root 'target/release/reflex-observer.exe'
if ((& $observer protocol) -cne 'reflex.observer.2' -or $LASTEXITCODE) { throw 'Missing observer protocol.' }
if ((& $observer guard-protocol) -cne 'reflex.guard.1' -or $LASTEXITCODE) { throw 'Incompatible guard protocol.' }
Write-Output 'PASS: offline field reader, measured four-card strip, blank frame, practice references and observer.'
