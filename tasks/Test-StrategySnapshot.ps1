#Requires -Version 5.1
# Exercise the packaged UI reader without profile discovery or input.
[CmdletBinding()]
param([string]$Root = (Split-Path $PSScriptRoot -Parent), [switch]$Measure, [string]$Assembly)

$ErrorActionPreference = 'Stop'
$root = (Get-Item -LiteralPath $Root).FullName
Add-Type -AssemblyName PresentationFramework,PresentationCore,WindowsBase
if (!$Assembly) { $Assembly = Join-Path $root 'ui/bin/Release/net48/ReflexCore.Studio.dll' }
$asm = [Reflection.Assembly]::LoadFrom([IO.Path]::GetFullPath($Assembly))
$type = $asm.GetType('ReflexCore.Studio.StrategySnapshot', $true)
$private = [Reflection.BindingFlags]'Static,NonPublic'
# Client bounds exclude the title bar and borders. Check both ends of
# the toolbar, a central entry and an edge using pixel centres.
$fits = $type.GetMethod('Fits', $private)
$normalize = $type.GetMethod('Normalize', $private)
foreach ($size in @(@(480,270),@(640,360),@(882,496),@(960,538),@(970,546),@(1765,993),@(1920,1080),@(3840,2160))) {
    $w,$h = $size
    if (!$fits.Invoke($null, @($w,$h))) { throw "Rejected a valid client $w x $h" }
    $src = [byte[]]::new(4*$w*$h)
    $markers = @(@(53,518,1),@(905,518,2),@(480,271,3),@(959,539,4))
    foreach ($point in $markers) {
        $x,$y,$value = $point
        $sx = [int][math]::Floor(($x+0.5)*$w/960)
        $sy = [int][math]::Floor(($y+0.5)*$h/540)
        $src[4*($sy*$w+$sx)] = $value
    }
    $pixels = $normalize.Invoke($null, @($src,$w,$h,[byte[]]::new(4*960*540)))
    foreach ($point in $markers) {
        $x,$y,$value = $point
        if ($pixels[4*($y*960+$x)] -ne $value) { throw "Shifted $x,$y on $w x $h" }
    }
}
foreach ($size in @(@(479,270),@(960,537),@(960,543),@(1781,1032),@(900,600),@(5120,2880))) {
    if ($fits.Invoke($null, $size)) { throw "Accepted an unsupported frame $size" }
}
$src = $pixels = $null
$sample = $type.GetMethod('Sample', $private).Invoke($null, $null)
foreach ($wide in $true, $false) {
    $result = $type.GetMethod('Analyze', $private).Invoke($null, @($root, $sample, $wide))
    if ($result.visible.Count -ne 4 -or !$result.row.Count -or !$result.routes -or $result.edge -ne 0 -or $result.map.Count -ne 16) {
        throw 'Field sample lost cards or the measured outline.'
    }
    foreach ($link in $result.approaches) {
        if ($link[0] -ge $result.row.Count -or !($result.map[$link[2]][2] -band (1 -shl $link[1]))) {
            throw 'An approach did not connect a measured entry to a map target.'
        }
    }
    if ($wide -and !$result.approaches.Count) { throw 'Wide sample lost its nearby target hints.' }
}
$blank = [byte[]]::new(960*540*4)
$result = $type.GetMethod('Analyze', $private).Invoke($null, @($root, $blank, $true))
if ($result.visible.Count -or $result.row.Count -or $result.routes -or $result.approaches.Count) { throw 'Empty chart inherited a prior field.' }
# One native process, different frames, distinct receipt numbers.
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
    # Overpaint a valid field with a pair of labelled home controls.
    # This signal must suppress planning for only this one frame.
    $menuPixels = $sample.Clone()
    foreach ($left in 12,866) {
        for ($y=454; $y -lt 531; $y++) {
            for ($x=0; $x -lt 82; $x++) {
                $i = 4*($y*960+$left+$x)
                if (($y -ge 470 -and $y -lt 484 -and $x -lt 18) -or
                    ($y -ge 514 -and $y -lt 522 -and $x -lt 36)) {
                    $menuPixels[$i] = $menuPixels[$i+1] = $menuPixels[$i+2] = 240
                } else {
                    $menuPixels[$i] = 30; $menuPixels[$i+1] = 180; $menuPixels[$i+2] = 236
                }
            }
        }
    }
    $menu = $method.Invoke($stream, @($menuPixels, $true, [long]300, 0, $false))
    $back = $method.Invoke($stream, @($sample, $true, [long]400, 0, $false))
    if (!$menu.home -or $menu.seq -ne 3 -or $menu.routes -or $menu.visible.Count -or
        $menu.row.Count -or $menu.approaches.Count -or $back.seq -ne 4 -or $back.home -or
        $back.routes -ne $one.routes -or $back.approaches.Count -ne $one.approaches.Count) {
        throw 'Home controls and field readings were not kept separate.'
    }
    # Display hints must clear between frames, even if a static background
    # contains an otherwise valid field and visible cards.
    $hint = $menu.GetType().GetProperty('Menu', $internal)
    if ($hint.GetValue($menu) -ne 'Home village' -or $hint.GetValue($back)) { throw 'Stale home hint.' }
    function Paint-Region($x,$y,$w,$h,$red,$green,$blue) {
        for ($j=$y; $j -lt $y+$h; $j++) {
            for ($i=$x; $i -lt $x+$w; $i++) {
                $p = 4*($j*960+$i)
                $overlay[$p]=$blue; $overlay[$p+1]=$green; $overlay[$p+2]=$red
            }
        }
    }
    function Assert-Hint([string]$expected) {
        $frame = $method.Invoke($stream, @($overlay, $true, [long][Diagnostics.Stopwatch]::GetTimestamp(), 0, $false))
        $actual = [string]$hint.GetValue($frame)
        if ($actual -cne $expected) { throw "Frame $($frame.seq) expected '$expected', got '$actual'." }
    }
    $overlay = $sample.Clone()
    Paint-Region 35 351 170 54 245 177 30
    Paint-Region 65 361 90 8 250 250 250
    Paint-Region 266 351 170 54 120 120 120
    Paint-Region 282 361 80 7 250 250 250
    Assert-Hint ''
    Paint-Region 16 498 94 37 74 190 45
    Paint-Region 35 511 40 7 250 250 250
    Assert-Hint 'Possible match selection'
    Paint-Region 266 351 170 54 245 177 30
    Paint-Region 282 361 80 7 250 250 250
    Assert-Hint 'Possible match selection'
    $overlay = $sample.Clone()
    Paint-Region 865 59 31 31 215 36 36
    Paint-Region 865 59 31 5 10 10 10
    Paint-Region 875 69 10 10 255 255 255
    Paint-Region 724 428 174 55 38 38 38
    Paint-Region 790 451 50 9 250 250 250
    Assert-Hint ''
    Paint-Region 163 52 122 40 144 88 60
    Paint-Region 192 73 60 8 250 250 250
    Assert-Hint 'Possible army editor'
    Paint-Region 724 428 174 55 74 190 45
    Paint-Region 790 451 50 9 250 250 250
    Assert-Hint 'Possible army review'
    $overlay = $sample
    Assert-Hint ''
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
