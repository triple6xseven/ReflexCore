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
$choose = $type.GetMethod('Choose', $flags)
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
}
$fixtureHash = Get-Digest ($fixture | ConvertTo-Json -Depth 6 -Compress)
$stores = [ordered]@{}
foreach ($key in $fixture.histories.Keys) {
    $memory = [Activator]::CreateInstance($type, $true)
    $i = 0
    foreach ($mask in $fixture.histories[$key]) {
        $kind = [Enum]::Parse($action, $fixture.actions[$i % 2])
        [void]$teach.Invoke($memory, @($kind,$fixture.desired,$mask))
        $i++
    }
    $saved = $json.Serialize($memory)
    $stores[$key] = $json.Deserialize($saved, $type)
    [void]$validate.Invoke($stores[$key], $null)
    if ($saved -cne $json.Serialize($stores[$key])) { throw "Round trip changed $key." }
}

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
} | ConvertTo-Json -Depth 6 -Compress
