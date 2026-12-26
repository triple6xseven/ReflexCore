#Requires -Version 5.1
# Exercise the packaged UI reader without profile discovery or input.
[CmdletBinding()]
param([string]$Root = (Split-Path $PSScriptRoot -Parent))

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
