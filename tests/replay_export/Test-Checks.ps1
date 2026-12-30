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
$playback = $lesson.GetMethod('CheckPlaybackAsync', [Reflection.BindingFlags]'Instance,NonPublic')
$remember = $studio.GetType('ReflexCore.Studio.ReplayOutput', $true).GetMethod('Remember',[Reflection.BindingFlags]'Static,NonPublic')
$startBatch = $lesson.GetMethod('StartChecks', [Reflection.BindingFlags]'Instance,NonPublic')
$propose = $lesson.GetMethod('ProposeAsync', [Reflection.BindingFlags]'Static,NonPublic')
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
function Assert-NoRule([string[]]$Examples, [string]$Reason) {
    try { $null = $propose.Invoke($null,@($Examples,$none)).GetAwaiter().GetResult() }
    catch {
        $cause = $_.Exception.GetBaseException()
        if ($cause -is [IO.InvalidDataException] -and $cause.Message.StartsWith($Reason)) { $script:checks++; return }
        throw
    }
    throw "Accepted an unsupported rule. Expected $Reason"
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
    # One explicit review permits changing amounts. It must not loosen
    # previously fixed IDs, field boundaries, row order or table syntax.
    [string[]]$examples = @($orders,$price,$later)
    $draft = $propose.Invoke($null,@($examples,$none)).GetAwaiter().GetResult()
    if ($draft.Description -cnotlike '*Columns 1, 3*Column 2*12.5*' -or
        $draft.Description -cmatch 'notes|total|001|one,|orders' -or $draft.GetType().GetMethod('CheckAsync',[Reflection.BindingFlags]'Instance,NonPublic')) {
        throw 'Review must describe only column numbers and constraints without authorizing checks.'
    }
    $template = $draft.Approve()
    $sourceText = [IO.File]::ReadAllText($same)
    $decimal = New-ExportExample 'decimal.tsv' ($sourceText.Replace('23','-4.25'))
    # Apply an approved three-example rule to the exact file observed after playback.
    # Identical bytes at that path in a different file must not inherit the verdict.
    $current = New-ExportExample 'playback.tsv' ($sourceText.Replace('23','-19.30'))
    $copy = New-ExportExample 'replacement.tsv' ([IO.File]::ReadAllText($current))
    $observed = $remember.Invoke($null,@($current.PSObject.BaseObject))
    $original = $remember.Invoke($null,@($orders.PSObject.BaseObject))
    $changed = $remember.Invoke($null,@($lost.PSObject.BaseObject))
    $result = $playback.Invoke($template,@($observed,$none)).GetAwaiter().GetResult()
    if ($result.State.ToString() -cne 'Confirmed') { throw 'New amounts should fit this approved rule.' }
    $result = $playback.Invoke($template,@($original,$none)).GetAwaiter().GetResult()
    if ($result.State.ToString() -cne 'Refused') { throw 'Playback cannot use a training file as the candidate.' }
    $result = $playback.Invoke($template,@($changed,$none)).GetAwaiter().GetResult()
    if ($result.State.ToString() -cne 'Mismatch') { throw 'A lost leading zero was accepted.' }
    $priorOutput = Join-Path $paths 'previous-playback.tsv'
    $files.Add($priorOutput)
    [IO.File]::Replace($copy,$current,$priorOutput)
    $result = $playback.Invoke($template,@($observed,$none)).GetAwaiter().GetResult()
    if ($result.State.ToString() -cne 'Unknown' -or $result.Detail -cnotlike '*changed after playback*') {
        throw 'A replacement with identical bytes inherited the playback file check.'
    }
    $script:checks += 4
    # Three versions exported to the same destination can teach a rule
    # without keeping old paths. Ratings alone never submit a report.
    $seriesType = $lesson.GetNestedType('PlaybackExamples',[Reflection.BindingFlags]'NonPublic')
    $series = [Activator]::CreateInstance($seriesType)
    $path = New-ExportExample 'daily.tsv' ($sourceText.Replace('23','27'))
    $added = $null
    foreach ($i in 1..3) {
        if ($i -eq 2) {
            [IO.File]::WriteAllText($path,$sourceText.Replace('23','32'),$utf8)
        } elseif ($i -eq 3) {
            $other = New-ExportExample "next-$i.tsv" ($sourceText.Replace('23',[string](30 + $i)))
            $prior = Join-Path $paths "day-$i.bak"
            $files.Add($prior)
            [IO.File]::Replace($other,$path,$prior)
        }
        $added = $remember.Invoke($null,@($path.PSObject.BaseObject))
        $series = $series.AddAsync($added,$none).GetAwaiter().GetResult()
        if ($series.Count -ne $i -or ($null -ne $series.Review) -ne ($i -eq 3)) {
            throw 'Playback offered a rule at the wrong sample count.'
        }
        if ($i -eq 1) {
            try { $null = $series.AddAsync($added,$none).GetAwaiter().GetResult(); throw 'Repeated file accepted.' }
            catch { if ($_.Exception.GetBaseException() -isnot [IO.InvalidDataException]) { throw } }
        }
    }
    $fromReplay = $series.Review.Approve()
    Test-ExportCheck $fromReplay $path 'Refused'
    $clone = New-ExportExample 'repeated-day.tsv' ($sourceText.Replace('23','27'))
    Test-ExportCheck $fromReplay $clone 'Refused'
    [IO.File]::WriteAllText($path,$sourceText.Replace('23','41.00'),$utf8)
    $fresh = $remember.Invoke($null,@($path.PSObject.BaseObject))
    $result = $playback.Invoke($fromReplay,@($fresh,$none)).GetAwaiter().GetResult()
    if ($result.State.ToString() -cne 'Confirmed') { throw 'New revision in place was not checked.' }
    $script:checks++
    # Playback compared a fourth export against a reviewed rule. The new
    # Tasks session may reuse only the roles, never the first app's data.
    $instance=[Reflection.BindingFlags]'Instance,NonPublic'
    $choiceType=$studio.GetType('ReflexCore.Studio.ReplayChoiceMemory',$true)
    $choices=[Activator]::CreateInstance($choiceType,$true)
    $records=[Array]::CreateInstance($result.GetType(),1)
    $records.SetValue($result,0)
    $importCheck=$choiceType.GetMethod('LearnExports',$instance)
    if ($importCheck.Invoke($choices,(,$records))) {throw 'Export learning was enabled by default.'}
    $choices.Enabled=$true
    $learned=$importCheck.Invoke($choices,(,$records))
    if ($learned.ReportColumns -cne 'fixed number-dot fixed' -or
        $importCheck.Invoke($learned,(,$records))) {throw 'Playback roles missing or repeated.'}
    $script:checks+=2
    # Forgetting keeps the active check exact, even when it was originally
    # taught here. Rechecking the same export cannot restore cleared roles.
    $lesson.GetMethod('RetireTeaching',$instance).Invoke($fromReplay,@())
    $again=$playback.Invoke($fromReplay,@($fresh,$none)).GetAwaiter().GetResult()
    $records.SetValue($again,0)
    if ($again.State.ToString() -cne 'Confirmed' -or $importCheck.Invoke($choices,(,$records))) {
        throw 'An open lesson stopped checking or reappeared after Forget choices.'
    }
    $script:checks++
    # Bring the roles to another app with one local reference. Approving
    # that binding allows checks, not another vote for the borrowed rule.
    $bind=$lesson.GetMethod('BindAsync',[Reflection.BindingFlags]'Static,NonPublic')
    $local=New-ExportExample 'local.tsv' "city`torders`tregion`nDelta`t15`tEast"
    $valid=New-ExportExample 'fresh.csv' "city,orders,region`nDelta,9,East"
    $different=New-ExportExample 'wrong-city.csv' "city,orders,region`nGamma,9,East"
    $invalid=New-ExportExample 'wrong-number.csv' "city,orders,region`nDelta,many,East"
    $review=$bind.Invoke($null,@($local.PSObject.BaseObject,$learned.ReportColumns,$none)).GetAwaiter().GetResult()
    if ($review.Description -cnotlike '*Columns 1, 3*Column 2*' -or
        $review.GetType().GetMethod('CheckAsync',$instance)) { throw 'Reusing a check skipped review.' }
    $approved=$review.Approve()
    Test-ExportCheck $approved $local 'Refused'
    Test-ExportCheck $approved $different 'Mismatch' -Detail 'Record 2. Fixed column 1 changed.'
    Test-ExportCheck $approved $invalid 'Mismatch' -Detail 'Record 2. Column 2 needs numbers such as 12 or 12.5.'
    $saved=$remember.Invoke($null,@($valid.PSObject.BaseObject))
    $verified=$playback.Invoke($approved,@($saved,$none)).GetAwaiter().GetResult()
    $records.SetValue($verified,0)
    if ($verified.State.ToString() -cne 'Confirmed' -or $importCheck.Invoke($choices,(,$records))) {
        throw 'A borrowed check did not verify or came back after forgetting.'
    }
    $script:checks+=2
    Test-ExportCheck $fromReplay $price 'Confirmed'
    Test-ExportCheck $fromReplay $lost 'Mismatch' -Detail 'Record 2. Fixed column 1 changed.'
    $script:checks += 4
    $blank = New-ExportExample 'blank.tsv' ($sourceText.Replace('23','  '))
    $word = New-ExportExample 'word.tsv' ($sourceText.Replace('23','unknown'))
    $comma = New-ExportExample 'comma.tsv' ($sourceText.Replace('23','4,25'))
    $renamed = New-ExportExample 'renamed.csv' ([IO.File]::ReadAllText($orders).Replace('One','Changed'))
    [string[]]$candidates = @($orders,$price,$later,$decimal,$same,$blank,$word,$comma,$lost,$renamed,$reverse,$fewer)
    $jobs = $startBatch.Invoke($template,@($candidates,$none))
    $outcomes = @($jobs | ForEach-Object { $_.GetAwaiter().GetResult() })
    $states = @($outcomes | ForEach-Object { $_.State.ToString() })
    $wanted = @('Refused') * 3 + @('Confirmed') * 2 + @('Mismatch') * 7
    $mixture=[Array]::CreateInstance($result.GetType(),$outcomes.Length)
    for($sample=0;$sample -lt $outcomes.Length;$sample++){$mixture.SetValue($outcomes[$sample],$sample)}
    if ($importCheck.Invoke($choices,(,$mixture))) {throw 'Mixed export results voted for a report rule.'}
    $script:checks++
    if (($states -join ',') -cne ($wanted -join ',') -or $outcomes[5].Detail -cne 'Record 2. Column 2 has a blank value.' -or
        $outcomes[8].Detail -cne 'Record 2. Fixed column 1 changed.' -or $outcomes[9].Detail -cne 'Record 2. Fixed column 3 changed.') {
        throw "Stable-column check returned $($states -join ',')"
    }
    $script:checks += $states.Count
    $twoErrors = New-ExportExample 'two-errors.tsv' ($sourceText.Replace('23','?').Replace('002','2'))
    Test-ExportCheck $template $twoErrors 'Mismatch' -Detail 'Record 2. Column 2 needs numbers such as 12 or 12.5.'
    $secondRow = New-ExportExample 'second-row.tsv' ($sourceText.Replace('002','2'))
    Test-ExportCheck $template $secondRow 'Mismatch' -Detail 'Record 3. Fixed column 1 changed.'
    # 2,049 x 2 cells. An error in the last indexed cell gets a record
    # number. The next one must still fail the complete column check.
    $head = "n,item`n"
    [string[]]$longExamples = foreach ($p in 1..3) {
        New-ExportExample "inventory-$p.csv" ($head + "$p,x`n" * 2049)
    }
    $wide = $propose.Invoke($null,@($longExamples,$none)).GetAwaiter().GetResult().Approve()
    $boundary = New-ExportExample 'boundary.csv' ($head + "5,x`n" * 2047 + "5,y`n5,x")
    $beyond = New-ExportExample 'beyond.csv' ($head + "5,x`n" * 2048 + "5,y")
    $identicalPrefix = New-ExportExample 'later-blank.csv' ($head + "5,x`n" * 2048 + ",x")
    Test-ExportCheck $wide $boundary 'Mismatch' -Detail 'Record 2049. Fixed column 2 changed.'
    Test-ExportCheck $wide $beyond 'Mismatch' -Detail 'Fixed column 2 changed.'
    Test-ExportCheck $wide $identicalPrefix 'Mismatch' -Detail 'Column 1 has a blank value.'
    Assert-NoRule @($orders) 'Choose three separate'
    Assert-NoRule @($orders,$price,$price) 'Choose three separate'
    $copy = New-ExportExample 'same-again.csv' ([IO.File]::ReadAllText($orders))
    Assert-NoRule @($orders,$same,$copy) 'All values match'
    Assert-NoRule @($orders,$price,$blank) 'Column 2 changes and has a blank'
    Assert-NoRule @($orders,$same,$later) 'Column 2 differs in only one'
    Assert-NoRule @($orders,$price,$word) 'Column 2 switches'
    Assert-NoRule @($orders,$decimal,$comma) 'Column 2 mixes'
    Assert-NoRule @($orders,$price,$fewer) 'Choose three reports with the same number'
    # A comma is a decimal separator when demonstrated, including in
    # quoted CSV. A switched text column remains constrained to nonblanks.
    $first = New-ExportExample 'a.csv' "sku,price,state`n001,`"2,10`",new"
    $second = New-ExportExample 'b.tsv' "sku`tprice`tstate`n001`t3,20`told"
    $third = New-ExportExample 'c.tsv' "sku`tprice`tstate`n001`t4`topen"
    $fresh = New-ExportExample 'd.tsv' "sku`tprice`tstate`n001`t5,5`tclosed"
    $moving = New-ExportExample 'different-id.tsv' "sku`tprice`tstate`n002`t3,20`told"
    $other = New-ExportExample 'other.tsv' "sku`tprice`tstate`n003`t4`topen"
    Assert-NoRule @($first,$moving,$other) 'Keep at least one unchanged'
    $proposal = $propose.Invoke($null,@(([string[]]@($first,$second,$third)),$none)).GetAwaiter().GetResult()
    if ($proposal.Description -cnotlike '*Column 2*12,5*Column 3*nonblank*') { throw 'Incorrect format inference.' }
    Test-ExportCheck $proposal.Approve() $fresh 'Confirmed'
    $stop = New-Object Threading.CancellationTokenSource
    try {
        $stop.CancelAfter(60)
        $cancelled = $propose.Invoke($null,@($examples,$stop.Token))
        try { $null = $cancelled.GetAwaiter().GetResult() } catch { if (!$cancelled.IsCanceled) { throw } }
        if (!$cancelled.IsCanceled) { throw 'Cancelled teaching produced a proposal.' }
        $script:checks++
    } finally { $stop.Dispose() }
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
