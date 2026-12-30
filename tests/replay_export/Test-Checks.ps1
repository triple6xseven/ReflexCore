# Windows PowerShell 5.1. No input, live windows or registration needed.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Assembly,
    [Parameter(Mandatory)][string]$ScratchParent
)
$ErrorActionPreference = 'Stop'
if ($PSVersionTable.PSEdition -ne 'Desktop') { throw 'Use Windows PowerShell 5.1.' }
$parent = (Resolve-Path -LiteralPath $ScratchParent).ProviderPath
$base = [IO.Path]::GetFullPath($env:LOCALAPPDATA).TrimEnd('\') + '\'
if (!$parent.StartsWith($base, [StringComparison]::OrdinalIgnoreCase) -or
    ((Get-Item -LiteralPath $parent).Attributes -band [IO.FileAttributes]::ReparsePoint)) {
    throw 'Provide an existing local scratch directory under LocalAppData.'
}
$root = Join-Path $parent ('witness-' + [guid]::NewGuid().ToString('N'))
$paths = Join-Path $parent ('files-' + [guid]::NewGuid().ToString('N'))
Write-Output "Temporary evidence reads $root and $paths. Retire on exit."
$dll = (Resolve-Path -LiteralPath $Assembly).ProviderPath
$studio = [Reflection.Assembly]::LoadFrom($dll)
Add-Type -Path "$PSScriptRoot/BindingCases.cs" -ReferencedAssemblies 'System.Drawing.dll'
Add-Type -Path "$PSScriptRoot/EvidenceCases.cs"
$binding = [ReplayExportBindingCases]::Run($studio)
$witness = [ReplayEvidenceCases]::Run($studio, $root)
$lesson = $studio.GetType('ReflexCore.Studio.ReplayFileLesson', $true)
$mode = $studio.GetType('ReflexCore.Studio.ReplayFileLessonMode', $true)
$learn = $lesson.GetMethod('LearnAsync', [Reflection.BindingFlags]'Static,NonPublic')
$check = $lesson.GetMethod('CheckAsync', [Reflection.BindingFlags]'Instance,NonPublic')
$startBatch = $lesson.GetMethod('StartChecks', [Reflection.BindingFlags]'Instance,NonPublic')
$files = New-Object 'Collections.Generic.List[string]'
$utf8 = New-Object Text.UTF8Encoding($false)
$none = [Threading.CancellationToken]::None
$script:checks = 0
function New-ExportExample([string]$Name,[string]$Content) {
    $path = Join-Path $paths $Name
    $writer = [IO.File]::Open($path, 'CreateNew', 'Write', 'None')
    try {
        $files.Add($path)
        $data = $utf8.GetBytes($Content)
        $writer.Write($data,0,$data.Length)
    } finally { $writer.Dispose() }
    return $path
}
function Test-ExportCheck($Reference, $Path, [string]$Expected, $Token=$none, [string]$Detail='') {
    $outcome = $check.Invoke($Reference, @($Path.PSObject.BaseObject,$Token)).GetAwaiter().GetResult()
    $result = $outcome.State.ToString()
    if ([string]$outcome.Detail -cne $Detail) { throw "Unexpected diagnostic for $Expected" }
    if ($result -cne $Expected) { throw "Expected $Expected, received $result" }
    $script:checks++
}
[void][IO.Directory]::CreateDirectory($paths)
try {
    $example = New-ExportExample 'reference.csv' "id,`"city, state`",part`r`n1,`"WA, DC`",A"
    $identical = New-ExportExample 'copy.csv' "id,`"city, state`",part`r`n1,`"WA, DC`",A"
    $next = New-ExportExample 'weekly.csv' "$([char]0xfeff)id,`"city, state`",part`n2,`"SAN,`nCA`",`"new `"`"part`"`"`"`n3,LA,B"
    $bad = New-ExportExample 'missing.csv' "id,`"city, state`",part`n2,NY"
    $moved = New-ExportExample 'columns.csv' "id,part,`"city, state`"`n1,Z,Chicago"
    $cut = New-ExportExample 'cut.csv' "id,`"city, state`",part`n2,LA,`"incomplete"
    $table = New-ExportExample 'next.TSV' "id`tcity, state`tpart`r`n4`t`"New`tCity`"`tD"
    $short = New-ExportExample 'short.tsv' "id`tcity, state`tpart`n1`t`"secret`nname`"`tC`n2`tNY"
    $repeat = New-ExportExample 'duplicate.csv' "id,total,total`n1,2,3"
    $header = New-ExportExample 'header.csv' "id,part`n"
    $empty = New-ExportExample 'empty.csv' ''
    $csv = $learn.Invoke($null, @($example.PSObject.BaseObject,[Enum]::Parse($mode,'Columns'),$none)).GetAwaiter().GetResult()
    Test-ExportCheck $csv $example 'Refused'
    Test-ExportCheck $csv $next 'Confirmed'
    Test-ExportCheck $csv $table 'Confirmed'
    $tab = $learn.Invoke($null, @($table.PSObject.BaseObject,[Enum]::Parse($mode,'Columns'),$none)).GetAwaiter().GetResult()
    Test-ExportCheck $tab $example 'Confirmed'
    Test-ExportCheck $csv $bad 'Mismatch' -Detail 'Record 2 has 2 fields. Expected 3.'
    Test-ExportCheck $csv $moved 'Mismatch' -Detail 'Column 2 has a different name or position.'
    Test-ExportCheck $csv $cut 'Mismatch' -Detail 'Record 2 has an unfinished quote.'
    Test-ExportCheck $csv $short 'Mismatch' -Detail 'Record 3 has 2 fields. Expected 3.'
    Test-ExportCheck $csv $repeat 'Mismatch' -Detail 'Header 3 repeats an earlier name.'
    Test-ExportCheck $csv $header 'Mismatch' -Detail 'A header and at least one data record are required.'
    Test-ExportCheck $csv $empty 'Refused'
    Test-ExportCheck $csv ($next + ':stream') 'Refused'
    Test-ExportCheck $csv ($next + '.bak') 'Refused'
    $orders = New-ExportExample 'orders.csv' "id,total,notes`r`n001,23,`"One, `"`"two`"`"`"`r`n002,45,"
    $same = New-ExportExample 'same.tsv' "$([char]0xfeff)id`ttotal`tnotes`n`"001`"`t23`t`"One, `"`"two`"`"`"`n002`t45`t`n"
    $lost = New-ExportExample 'lost.tsv' ([IO.File]::ReadAllText($same).Replace('001','1'))
    $price = New-ExportExample 'price.csv' ([IO.File]::ReadAllText($orders).Replace('23','230'))
    $later = New-ExportExample 'later.tsv' ([IO.File]::ReadAllText($same).Replace('45','46'))
    $joined = New-ExportExample 'joined.csv' ([IO.File]::ReadAllText($orders).Replace('001,23','0012,3'))
    $fewer = New-ExportExample 'fewer.csv' "id,total,notes`n002,45,"
    $reverse = New-ExportExample 'reverse.csv' "id,total,notes`n002,45,`n001,23,`"One, `"`"two`"`"`""
    $data = $learn.Invoke($null, @($orders.PSObject.BaseObject,[Enum]::Parse($mode,'TableData'),$none)).GetAwaiter().GetResult()
    Test-ExportCheck $data $same 'Confirmed'
    foreach ($p in @($lost,$price,$joined,$reverse)) {
        Test-ExportCheck $data $p 'Mismatch' -Detail 'Values first differ in record 2.'
    }
    Test-ExportCheck $data $later 'Mismatch' -Detail 'Values first differ in record 3.'
    Test-ExportCheck $data $fewer 'Mismatch' -Detail 'Data record count changed from 2 to 1.'
    $exact = $learn.Invoke($null, @($example.PSObject.BaseObject,[Enum]::Parse($mode,'ExactBytes'),$none)).GetAwaiter().GetResult()
    Test-ExportCheck $exact $identical 'Confirmed'
    Test-ExportCheck $exact $next 'Mismatch' -Detail 'Contents differ.'
    Test-ExportCheck $exact ($next + '.absent') 'Unknown'
    $handle = [IO.File]::Open($identical,'Open','ReadWrite','None')
    try { Test-ExportCheck $exact $identical 'Unknown' } finally { $handle.Dispose() }
    $stop = New-Object Threading.CancellationTokenSource
    try { $stop.CancelAfter(35); Test-ExportCheck $exact $identical 'Cancelled' $stop.Token }
    finally { $stop.Dispose() }
    # One busy file, a changed revision and the reference must not affect
    # their neighbours. Output order follows selection, not completion.
    $changing = New-ExportExample 'changing.csv' ([IO.File]::ReadAllText($example))
    $locked = New-ExportExample 'locked.csv' 'in use'
    $large = New-ExportExample 'large.bin' ('A' * 360000)
    $handle = [IO.File]::Open($locked,'Open','ReadWrite','None')
    try {
        [string[]]$pathsToCheck = @($identical,$locked,$large,$changing,$example,$orders,$price,$joined,$lost,$later,$fewer,$reverse)
        $clock = [Diagnostics.Stopwatch]::StartNew()
        $jobs = $startBatch.Invoke($exact,@($pathsToCheck,$none))
        Start-Sleep -Milliseconds 400
        [IO.File]::WriteAllText($changing,'changed',$utf8)
        $states = @($jobs | ForEach-Object { $_.GetAwaiter().GetResult().State.ToString() })
        $expected = @('Confirmed','Unknown','Mismatch','Unknown','Refused') + @('Mismatch') * 7
        if ($clock.ElapsedMilliseconds -lt 1250 -or ($states -join ',') -cne ($expected -join ',')) {
            throw "Incorrect mixed file batch: $($states -join ',')."
        }
        $script:checks += $states.Count
    } finally { $handle.Dispose() }
    $denied = $false
    try { $null = $startBatch.Invoke($exact,@(([string[]]($pathsToCheck + $next)),$none)) }
    catch { $denied = $_.Exception.GetBaseException() -is [ArgumentOutOfRangeException] }
    if (!$denied) { throw 'Accepted more than 12 files.' }
    $script:checks++
    # Simulate the single reader being occupied. Stop must release all
    # queued callers without touching that reader or publishing a verdict.
    $slot = $lesson.GetField('reader', [Reflection.BindingFlags]'Static,NonPublic').GetValue($null)
    if (!$slot.Wait(2000)) { throw 'Reader was not returned.' }
    $stop = New-Object Threading.CancellationTokenSource
    try {
        [string[]]$queued = @($identical,$large,$next,$orders,$price,$joined,$lost,$later,$fewer,$reverse,$moved,$header)
        $jobs = $startBatch.Invoke($exact,@($queued,$stop.Token))
        $stop.CancelAfter(80)
        foreach ($job in $jobs) {
            if (!$job.Wait(3000) -or $job.Result.State.ToString() -cne 'Cancelled') { throw 'Queued read ignored Stop.' }
            $script:checks++
        }
        if ($slot.CurrentCount -ne 0) { throw 'Cancellation released another reader.' }
    } finally { [void]$slot.Release(); $stop.Dispose() }
    Test-ExportCheck $exact $identical 'Confirmed'
} finally {
    foreach ($path in $files) { [IO.File]::Delete($path) }
    [IO.Directory]::Delete($paths,$false)
}
[pscustomobject]@{
    AssemblySha256 = (Get-FileHash -LiteralPath $dll).Hash
    BindingAssertions = $binding; WitnessAssertions = $witness; ExportChecks = $script:checks
}
