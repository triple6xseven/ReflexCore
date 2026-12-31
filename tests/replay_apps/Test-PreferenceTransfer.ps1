#Requires -Version 5.1
# In-memory suggestion checks only. No UI, dispatch, or Replay store on disk.
[CmdletBinding()]
param([Parameter(Mandatory)][string]$Assembly)
$ErrorActionPreference = 'Stop'
if ($PSVersionTable.PSEdition -ne 'Desktop') { throw 'Use Windows PowerShell 5.1.' }
Add-Type -AssemblyName System.Web.Extensions
$json = [Web.Script.Serialization.JavaScriptSerializer]::new()
$dll = (Get-Item -LiteralPath $Assembly).FullName
$studio = [Reflection.Assembly]::LoadFrom($dll)
$type = $studio.GetType('ReflexCore.Studio.ReplayAppMemory', $true)
$action = $studio.GetType('ReflexCore.Studio.ReplayAppAction', $true)
$flags = [Reflection.BindingFlags]'Instance,NonPublic'
$teach = $type.GetMethod('Teach', $flags)
$teachPair = $type.GetMethod('TeachPair', $flags)
$choose = $type.GetMethod('Choose', $flags)
$confirm = $type.GetMethod('Confirm', $flags)
$forget = $type.GetMethod('Forget', $flags)
$validate = $type.GetMethod('Validate', $flags)
$lessons = $type.GetProperty('Lessons', $flags)

function Get-Digest([string]$text) {
    $sha = [Security.Cryptography.SHA256]::Create()
    try { [BitConverter]::ToString($sha.ComputeHash([Text.Encoding]::UTF8.GetBytes($text))).Replace('-', '') }
    finally { $sha.Dispose() }
}

# Frozen ReplayAppSurface.Profile masks. Two off switches (5), optionally a
# list scrolled to the middle (773). Add one inactive tab or off switch.
# Each training pair teaches MatchCase then WholeWord, both to ON.
$fixture = [ordered]@{
    actions = @('MatchCase','WholeWord')
    desired = $true
    histories = [ordered]@{
        empty = @()
        global_tie = @(0,0,0,0)
        forward = @(5,773,5,773)
        reverse = @(773,5,773,5)
        split = @(5,5,773,773)
        conflict = @(5,773,5,773,1797,1029,1797,1029) # opposite with Preview
    }
    rows = @(
        foreach ($extra in 0,1024,4096,16384,16) { # exact, Preview, Settings, History, WrapSearch
            [ordered]@{ mask = 5 -bor $extra; forward = 'MatchCase'; reverse = 'WholeWord' }
            [ordered]@{ mask = 773 -bor $extra; forward = 'WholeWord'; reverse = 'MatchCase' }
        }
    )
    conflict_probes = @(4101,4869) # Settings, with and without the list
    # Add a third pending lesson. Each pair turns on MatchCase then WholeWord.
    mixed = [ordered]@{
        unrelated = [ordered]@{
            basis = 'forward'; extra = [ordered]@{ WrapSearch = @(16,16,16) }
            expect = [ordered]@{ '21' = 'MatchCase'; '789' = 'WholeWord' }
        }
        unrelated_reverse = [ordered]@{
            basis = 'reverse'; extra = [ordered]@{ WrapSearch = @(16,16,16) }
            expect = [ordered]@{ '21' = 'WholeWord'; '789' = 'MatchCase' }
        }
        third_conflict = [ordered]@{
            basis = 'conflict'; extra = [ordered]@{ MatchCase = @(5); WrapSearch = @(16) }
            expect = [ordered]@{ '21' = $null; '789' = $null }
        }
        pair_conflict = [ordered]@{
            basis = 'forward'; extra = [ordered]@{ Pair = @(21,21); WholeWord = @(789,789) }
            expect = [ordered]@{ '21' = 'Pair'; '1045' = $null; '4117' = $null }
        }
    }
    suggestions = @(21,1029,21)
    # Same demonstrations in two orders. Here Pair means WholeWord then WrapSearch.
    orders = [ordered]@{
        late = @('WholeWord','WholeWord','WrapSearch','Pair')
        early = @('WrapSearch','WholeWord','WholeWord','Pair')
    }
    checkpoints = [ordered]@{}
    omissions = [ordered]@{}
}
$stores = [ordered]@{}
foreach ($key in @($fixture.histories.Keys) + @($fixture.mixed.Keys)) {
    $memory = [Activator]::CreateInstance($type, $true)
    $scenario = $fixture.mixed[$key]
    $base = if ($scenario) { $scenario.basis } else { $key }
    $i = 0
    foreach ($mask in $fixture.histories[$base]) {
        $kind = [Enum]::Parse($action, $fixture.actions[$i % 2])
        [void]$teach.Invoke($memory, @($kind,$fixture.desired,$mask))
        $i++
    }
    if ($scenario) {
        foreach ($name in $scenario.extra.Keys) {
            foreach ($mask in $scenario.extra[$name]) {
                if ($name -eq 'Pair') {
                    $first = [Enum]::Parse($action, $fixture.actions[0])
                    $second = [Enum]::Parse($action, $fixture.actions[1])
                    [void]$teachPair.Invoke($memory, @($first,$true,$second,$true,$mask))
                } else {
                    [void]$teach.Invoke($memory, @([Enum]::Parse($action,$name),$true,$mask))
                }
            }
        }
    }
    $saved = $json.Serialize($memory)
    $stores[$key] = $json.Deserialize($saved, $type)
    [void]$validate.Invoke($stores[$key], $null)
    if ($saved -cne $json.Serialize($stores[$key])) { throw "Round trip changed $key." }
}

# Freeze each stage independently. A later manual use cannot change an earlier test.
function Save-Checkpoint([string]$key, [int]$mask, $expected) {
    $stores[$key] = $json.Deserialize($json.Serialize($history), $type)
    [void]$validate.Invoke($stores[$key], $null)
    $fixture.checkpoints[$key] = [ordered]@{ "$mask" = $expected }
}
foreach ($basis in 'forward','reverse') {
    $history = $json.Deserialize($json.Serialize($stores[$basis]), $type)
    $target = $fixture.rows[0][$basis]
    $popular = ($history.Entries | Where-Object { $_.Action.ToString() -ne $target }).PSObject.BaseObject
    foreach ($i in 1,2) { [void]$confirm.Invoke($history, @($popular,773,$false)) }
    Save-Checkpoint "$basis-control" 21 $target
    $prior = $json.Serialize($history.Habits)
    foreach ($mask in $fixture.suggestions) {
        $parameters = @($lessons.GetValue($history,$null),$mask,$false)
        $pick = $choose.Invoke($history, $parameters)
        if (!$parameters[2] -or $pick.Action.ToString() -cne $target) { throw 'Unexpected starting choice.' }
        [void]$confirm.Invoke($history, @($pick,$mask,$true))
    }
    $used = $history.Entries | Where-Object { $_.Action.ToString() -eq $target }
    if ($used.Verified -ne 3 -or $used.SuggestedVerifications -ne 3 -or $prior -cne $json.Serialize($history.Habits)) {
        throw 'Accepted suggestions changed independent evidence.'
    }
    Save-Checkpoint "$basis-accepted" 21 $target
    foreach ($name in $fixture.actions) {
        $history = $json.Deserialize($json.Serialize($stores["$basis-accepted"]), $type)
        $manual = ($history.Entries | Where-Object { $_.Action.ToString() -eq $name }).PSObject.BaseObject
        [void]$confirm.Invoke($history, @($manual,21,$false))
        $first = if ($name -eq $target) { $target }
        Save-Checkpoint "$basis-$name-once" 21 $first
        [void]$confirm.Invoke($history, @($manual,21,$false))
        Save-Checkpoint "$basis-$name-twice" 21 $name
    }
}
foreach ($order in $fixture.orders.Keys) {
    $history = $json.Deserialize($json.Serialize($stores.forward), $type)
    $word = [Enum]::Parse($action,'WholeWord')
    $wrap = [Enum]::Parse($action,'WrapSearch')
    foreach ($name in $fixture.orders[$order]) {
        if ($name -eq 'Pair') {
            Save-Checkpoint "$order-before" 1045 $null
            $pair = $teachPair.Invoke($history, @($word,$true,$wrap,$true,21))
        } else {
            [void]$teach.Invoke($history, @([Enum]::Parse($action,$name),$true,21))
        }
    }
    Save-Checkpoint "$order-after" 1045 $null
    [void]$forget.Invoke($history, @($pair))
    Save-Checkpoint "$order-forgotten" 1045 $null
}
# Hold out the simpler layout. Two users make opposite choices depending
# on the list. An extra control (Wrap, Regex or History) can be on or off
# during teaching, but disappears at test time. Keep both options eligible.
foreach ($bit in 16,64,16384) {
    foreach ($scenario in 'forward','reverse','one_state','weak','flipped','two_missing',
        'popular_forward','popular_one_state','popular_weak','popular_flipped','popular_two_missing') {
        $key = "omit-$bit-$scenario"
        $case = $scenario -replace '^popular_', ''
        $memory = [Activator]::CreateInstance($type, $true)
        $baseMask = if ($case -eq 'two_missing') { 5 -bor 4096 } else { 5 }
        $visible = if ($case -eq 'one_state') { @($bit) } else { @($bit,(2 * $bit)) }
        foreach ($control in $visible) {
            $opposite = $case -eq 'reverse' -or ($case -eq 'flipped' -and $control -ne $bit)
            $rounds = if ($case -eq 'weak' -and $control -ne $bit) { 1 } else { 2 }
            for ($i = 0; $i -lt $rounds; $i++) {
                foreach ($list in 0,768) {
                    $mask = $baseMask -bor $list -bor $control
                    $name = $fixture.actions[[int](($list -ne 0) -xor $opposite)]
                    [void]$teach.Invoke($memory, @([Enum]::Parse($action,$name),$true,$mask))
                }
            }
        }
        if ($scenario.StartsWith('popular_')) {
            # One more deliberate MatchCase use in the first teaching context
            # tips the global ranking. It adds no new evidence about omission.
            $popular = ($memory.Entries | Where-Object { $_.Action.ToString() -ceq 'MatchCase' }).PSObject.BaseObject
            [void]$confirm.Invoke($memory, @($popular,($baseMask -bor $bit),$false))
        }
        $saved = $json.Serialize($memory)
        $stores[$key] = $json.Deserialize($saved, $type)
        [void]$validate.Invoke($stores[$key], $null)
        $expected = [ordered]@{}
        foreach ($mask in 5,773,1029,1797) {
            $expected["$mask"] = if ($case -in 'forward','reverse') {
                $fixture.actions[[int]((($mask -band 768) -ne 0) -xor ($case -eq 'reverse'))]
            }
        }
        $fixture.omissions[$key] = $expected
    }
}
$fixtureHash = Get-Digest ($fixture | ConvertTo-Json -Depth 6 -Compress)

function Get-MemoryDigest {
    $records = foreach ($store in $stores.Values) { $json.Serialize($store) }
    Get-Digest ('[' + ($records -join ',') + ']')
}

function Get-Choice($store, $eligible, [int]$mask) {
    $parameters = @($eligible,$mask,$false)
    $pick = $choose.Invoke($store, $parameters)
    if ($parameters[2] -ne ($null -ne $pick)) { throw "Unexpected familiarity at $mask." }
    if ($null -ne $pick) {
        if ($pick.State -ne $true -or $pick -notin $eligible) { throw "Invalid choice at $mask." }
        $pick.Action.ToString()
    }
}

# Reconstruct the prior exact lookup independently. All global counts tie.
function Get-ExactChoice($store, [int]$mask) {
    foreach ($habit in $store.Habits) {
        if ($habit.Profile -ne $mask) { continue }
        foreach ($entry in $store.Entries) {
            if (@($habit.Votes -eq $entry.Revision).Count -ge 2) { return $entry.Action.ToString() }
        }
    }
}

$before = Get-MemoryDigest
$scores = [ordered]@{ exact = [ordered]@{}; transfer = [ordered]@{} }
foreach ($key in 'forward','reverse') {
    $store = $stores[$key]
    # Identical candidate order, revisions and counts for both users and the global baseline.
    $eligible = $lessons.GetValue($store, $null)
    if ($json.Serialize($eligible) -cne $json.Serialize($stores.global_tie.Entries)) {
        throw 'Candidate sets differ.'
    }
    foreach ($row in $fixture.rows) {
        $group = if ($row.mask -in 5,773) { 'exact' } else { 'transfer' }
        $predictions = [ordered]@{
            learned = Get-Choice $store $eligible $row.mask
            empty = Get-Choice $stores.empty $eligible $row.mask
            global_tie = Get-Choice $stores.global_tie $eligible $row.mask
            exact_only = Get-ExactChoice $store $row.mask
            fixed_guess = 'MatchCase'
        }
        foreach ($name in $predictions.Keys) {
            $bucket = $scores[$group]
            if (!$bucket.Contains($name)) { $bucket[$name] = [ordered]@{ hits = 0; errors = 0; abstained = 0 } }
            $pick = $predictions[$name]
            if ($null -eq $pick) { $bucket[$name].abstained++ }
            elseif ($pick -ceq $row[$key]) { $bucket[$name].hits++ }
            else { $bucket[$name].errors++ }
            if ($name -eq 'fixed_guess') { continue }
            $expected = if ($name -eq 'learned' -or ($name -eq 'exact_only' -and $group -eq 'exact')) { $row[$key] }
            if ($pick -cne $expected) { throw "$key $name at $($row.mask) expected '$expected', got '$pick'." }
        }
    }
}

$abstentions = [ordered]@{ split = 0; conflict = 0 }
foreach ($key in @($abstentions.Keys)) {
    $eligible = $lessons.GetValue($stores[$key], $null)
    $masks = if ($key -eq 'split') { $fixture.rows.mask } else { $fixture.conflict_probes }
    foreach ($mask in $masks) {
        if ($null -ne (Get-Choice $stores[$key] $eligible $mask)) { throw "Expected abstention for $key at $mask." }
        $abstentions[$key]++
    }
}
$mixed = [ordered]@{ correct = 0; abstained = 0; errors = 0 }
$updated = [ordered]@{ correct = 0; abstained = 0; errors = 0 }
$missing = [ordered]@{ correct = 0; abstained = 0; errors = 0 }
$failures = @()
foreach ($key in @($fixture.mixed.Keys) + @($fixture.checkpoints.Keys) + @($fixture.omissions.Keys)) {
    $store = $stores[$key]
    $eligible = $lessons.GetValue($store, $null)
    if ($fixture.mixed.Contains($key)) {
        if ($eligible.Length -ne 3) { throw "Expected three eligible actions for $key." }
        $expected = $fixture.mixed[$key].expect
        $bucket = $mixed
    } elseif ($fixture.omissions.Contains($key)) {
        if ($eligible.Length -ne 2) { throw "Expected two eligible actions for $key." }
        $expected = $fixture.omissions[$key]
        $bucket = $missing
    } else {
        $expected = $fixture.checkpoints[$key]
        $bucket = $updated
    }
    foreach ($mask in $expected.Keys) {
        $parameters = @($eligible,[int]$mask,$false)
        $pick = $choose.Invoke($store, $parameters)
        $actual = if ($null -ne $pick) { $pick.Action.ToString() }
        if ($actual -cne $expected[$mask] -or $parameters[2] -ne ($null -ne $expected[$mask]) -or
            ($null -ne $pick -and $pick -notin $eligible)) {
            $bucket.errors++
            $failures += "$key at $mask expected '$($expected[$mask])', got '$actual' familiar=$($parameters[2])"
        } elseif ($null -eq $pick) { $bucket.abstained++ }
        else { $bucket.correct++ }
    }
}
$after = Get-MemoryDigest
if ($after -cne $before) { throw 'Preview changed memory.' }
if ($scores.transfer.learned.hits -ne 16 -or $scores.exact.learned.hits -ne 4 -or
    $abstentions.split -ne 10 -or $abstentions.conflict -ne 2) { throw 'Incomplete fixture.' }
[ordered]@{
    scope = 'synthetic_suggestions_only'
    assembly_sha256 = (Get-FileHash -LiteralPath $dll).Hash
    probe_sha256 = (Get-FileHash -LiteralPath $PSCommandPath).Hash
    fixture_sha256 = $fixtureHash
    memory_before_sha256 = $before
    memory_after_sha256 = $after
    scores = $scores
    required_abstentions = $abstentions
    mixed_candidates = $mixed
    history_updates = $updated
    missing_controls = $missing
} | ConvertTo-Json -Depth 6 -Compress
if ($failures.Count) { throw ($failures -join [Environment]::NewLine) }
if ($mixed.correct -ne 5 -or $mixed.abstained -ne 4) { throw 'Incomplete mixed cases.' }
if ($updated.correct -ne 10 -or $updated.abstained -ne 8) { throw 'Incomplete history checks.' }
if ($missing.correct -ne 36 -or $missing.abstained -ne 96) { throw 'Incomplete missing-control checks.' }
