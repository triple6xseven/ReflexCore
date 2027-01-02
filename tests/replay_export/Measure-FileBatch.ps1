# Windows PowerShell 5.1. Compare one build per process. No window or input.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Assembly,
    [Parameter(Mandatory)][string]$ScratchParent
)
$ErrorActionPreference = 'Stop'
if ($PSVersionTable.PSEdition -ne 'Desktop') { throw 'Use Windows PowerShell 5.1.' }
$parent = (Resolve-Path -LiteralPath $ScratchParent).ProviderPath
if (!$parent.StartsWith([IO.Path]::GetFullPath($env:LOCALAPPDATA).TrimEnd('\') + '\', [StringComparison]::OrdinalIgnoreCase) -or
    ((Get-Item -LiteralPath $parent).Attributes -band [IO.FileAttributes]::ReparsePoint)) {
    throw 'Select an existing scratch folder inside LocalAppData.'
}
$root = Join-Path $parent ('measure-files-' + [guid]::NewGuid().ToString('N'))
$drive = [IO.DriveInfo]::new([IO.Path]::GetPathRoot($root))
$before = $drive.AvailableFreeSpace
Write-Host "Temporary synthetic files under $root. Free $before. Retire on exit."
$dll = (Resolve-Path -LiteralPath $Assembly).ProviderPath
$studio = [Reflection.Assembly]::LoadFrom($dll)
$lesson = $studio.GetType('ReflexCore.Studio.ReplayFileLesson', $true)
$mode = $studio.GetType('ReflexCore.Studio.ReplayFileLessonMode', $true)
$learn = $lesson.GetMethod('LearnAsync', [Reflection.BindingFlags]'Static,NonPublic')
$check = $lesson.GetMethod('CheckAsync', [Reflection.BindingFlags]'Instance,NonPublic')
$batch = $lesson.GetMethod('StartChecks', [Reflection.BindingFlags]'Instance,NonPublic')
$none = [Threading.CancellationToken]::None
$utf8 = New-Object Text.UTF8Encoding($false)
$files = New-Object 'Collections.Generic.List[string]'
function Add-Report([string]$name, [string]$text) {
    $path = Join-Path $root $name
    $writer = [IO.File]::Open($path, 'CreateNew', 'Write', 'None')
    try {
        $files.Add($path)
        $data = $utf8.GetBytes($text)
        $writer.Write($data,0,$data.Length)
    } finally { $writer.Dispose() }
}
$durations = @()
$cpu = @()
[void][IO.Directory]::CreateDirectory($root)
try {
    Add-Report 'example.csv' "sku,qty,price`nA,1,7"
    Add-Report 'copy.csv' "sku,qty,price`nA,1,7"
    Add-Report 'equivalent.tsv' "sku`tqty`tprice`r`n`"A`"`t1`t7`r`n"
    Add-Report 'leading-zero.csv' "sku,qty,price`nA,01,7"
    Add-Report 'price.tsv' "sku`tqty`tprice`nA`t1`t70"
    Add-Report 'week.csv' "sku,qty,price`nB,3,9`nC,5,4"
    Add-Report 'changed-order.csv' "price,sku,qty`n7,A,1"
    Add-Report 'incomplete.csv' "sku,qty,price`nA,10"
    Add-Report 'line-break.tsv' "sku`tqty`tprice`nA`t`"2`n2`"`t4`nB`t2"
    $expected = @('', '', 'Values first differ in record 2.', 'Values first differ in record 2.',
        'Data record count changed from 1 to 2.', 'Column 1 has a different name or position.',
        'Record 2 has 2 fields. Expected 3.', 'Record 3 has 2 fields. Expected 3.')
    $digests = @(Get-FileHash -LiteralPath $files.ToArray() | ForEach-Object { $_.Hash })
    $ref = $learn.Invoke($null, @($files[0],[Enum]::Parse($mode,'TableData'),$none)).GetAwaiter().GetResult()
    [string[]]$paths = $files.GetRange(1,8)
    $proc = [Diagnostics.Process]::GetCurrentProcess()
    foreach ($round in 0..5) {
        $start = $proc.TotalProcessorTime
        $clock = [Diagnostics.Stopwatch]::StartNew()
        if ($batch) { $jobs = $batch.Invoke($ref,@($paths,$none)) }
        for ($i=0; $i -lt 8; $i++) {
            if ($batch) { $result = $jobs[$i].GetAwaiter().GetResult() }
            else { $result = $check.Invoke($ref,@($paths[$i],$none)).GetAwaiter().GetResult() }
            $state = if ($i -lt 2) { 'Confirmed' } else { 'Mismatch' }
            if ($result.State.ToString() -cne $state -or [string]$result.Detail -cne $expected[$i]) {
                throw "Incorrect comparison in round $round at index $i."
            }
        }
        $clock.Stop()
        $ms = [math]::Round($clock.Elapsed.TotalMilliseconds,2)
        $used = ($proc.TotalProcessorTime - $start).TotalMilliseconds
        if ($ms -lt 1250) { throw 'The batch finished before the minimum interval.' }
        if ($round -ne 0) { $durations += $ms; $cpu += $used }
        else { $warmup = $ms }
    }
    if (($digests -join ',') -cne ((Get-FileHash -LiteralPath $files.ToArray() | ForEach-Object { $_.Hash }) -join ',')) {throw 'Sample changed.'}
    $ordered = @($durations | Sort-Object)
    [pscustomobject]@{
        assembly_sha256 = (Get-FileHash -LiteralPath $dll).Hash
        probe_sha256 = (Get-FileHash -LiteralPath $PSCommandPath).Hash
        method = if ($batch) {'StartChecks'} else {'CheckAsync serial'}
        input_sha256 = $digests
        warmup_ms = $warmup
        measured_batch_ms = $durations
        measured_cpu_ms = $cpu
        verified = 40
        p50_ms = $ordered[2]
        p95_ms = $ordered[4]
        host_peak_bytes = $proc.PeakWorkingSet64
    } | ConvertTo-Json -Compress
} finally {
    foreach ($path in $files) { [IO.File]::Delete($path) }
    [IO.Directory]::Delete($root,$false)
    Write-Host "Free after clean-up $($drive.AvailableFreeSpace)"
}
