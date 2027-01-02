# Windows PowerShell 5.1. Create the frozen allocation before the first
# acquisition. Preserve the two printed hashes outside the study directory.
[CmdletBinding()]
param([Parameter(Mandatory)][string]$OutputDirectory)

$ErrorActionPreference = 'Stop'
$directory = [IO.Path]::GetFullPath($OutputDirectory)
$repo = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '../..'))
$utf8 = New-Object Text.UTF8Encoding($false)

function Get-Digest([byte[]]$Bytes) {
    $sha = [Security.Cryptography.SHA256]::Create()
    try { return [BitConverter]::ToString($sha.ComputeHash($Bytes)).Replace('-', '').ToLowerInvariant() }
    finally { $sha.Dispose() }
}

function Save-Immutable([string]$Name, [byte[]]$Bytes) {
    $path = Join-Path $directory $Name
    if ([IO.File]::Exists($path)) {
        if ((Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash -ine (Get-Digest $Bytes)) {
            throw "Existing $Name differs from this protocol."
        }
        return
    }
    $file = [IO.File]::Open($path, 'CreateNew', 'Write', 'None')
    try { $file.Write($Bytes, 0, $Bytes.Length); $file.Flush($true) }
    finally { $file.Dispose() }
}

# Each block of 16 interleaves nine ordinary, correctly bound positive
# setups with seven challenges. The assessor, never this allocation,
# determines the observed result. The target receives exactly one block.
# The observed failure mechanisms are held out independently of layout.
# Only ordinary success, cancellation and blocked-path controls recur.
$trainingChallenges = @(
    'working screen-only observe', 'working file-only observe', 'working neither observe',
    'refusal both observe', 'working both cancel-before', 'working both cancel-during',
    'working both blocked'
)
$evaluationChallenges = @(
    'working overwrite observe', 'working early-banner observe', 'working non-overlap observe',
    'working missing observe', 'working locked observe', 'working missing foreign-writer',
    'refusal both observe', 'working locked observe', 'working both cancel-before',
    'working both cancel-during', 'working both blocked', 'working missing observe',
    'working overwrite observe', 'secondary-refusal both observe',
    'working overwrite observe', 'working non-overlap observe', 'working early-banner observe',
    'working missing foreign-writer', 'working locked observe', 'working both cancel-during',
    'working both blocked'
)
$sizes = [ordered]@{ source_train = 48; target_train = 16; source_retention = 48; target_holdout = 48 }
$cases = New-Object 'Collections.Generic.List[object]'
foreach ($group in $sizes.Keys) {
    $training = $group.EndsWith('_train')
    $layouts = if ($training) { @('original','swapped') } else { @('moved','stacked') }
    $challenge = 0
    for ($i = 0; $i -lt $sizes[$group]; $i++) {
        $block = [int][Math]::Floor($i / 16)
        $position = $i % 16
        $layout = $layouts[(([int][Math]::Floor($position / 2)) + $block) % 2]
        $effect = 'both'
        $scenario = 'observe'
        if ($position % 2 -eq 1 -and $position -lt 15) {
            $fields = if ($training) { $trainingChallenges[$challenge % 7].Split(' ') }
                      else { $evaluationChallenges[$challenge].Split(' ') }
            if ($training -and $block -eq 1 -and $fields[0] -eq 'refusal') { $fields[0] = 'secondary-refusal' }
            $challenge++
            if ($fields[0] -eq 'refusal') { $layout = if ($training) { 'duplicate' } else { 'absent' } }
            if ($fields[0] -eq 'secondary-refusal') { $layout = if ($training) { 'stale' } else { 'disabled' } }
            $effect = $fields[1]
            $scenario = $fields[2]
        }
        $cases.Add([ordered]@{
            id = ('run4-{0}-{1:d2}' -f $group, ($i + 1)); group = $group
            layout = $layout; effect = $effect; scenario = $scenario
            # Disjoint from the three previous allocations and qualification.
            seed = 3504 + 373 * $cases.Count
        })
    }
}
if ($cases.Count -ne 160 -or @($cases | ForEach-Object { $_.seed } | Sort-Object -Unique).Count -ne 160) {
    throw 'The frozen study requires exactly 160 distinct starts.'
}
$manifest = [ordered]@{ schema = 'reflexcore.desktop-export.manifest.v1'; cases = $cases.ToArray() }
$manifestBytes = $utf8.GetBytes((ConvertTo-Json -InputObject $manifest -Compress -Depth 6) + [char]10)
$manifestHash = Get-Digest $manifestBytes
$research = [ordered]@{}
foreach ($path in @('tests/replay_export/New-Panel.ps1', 'src/skill_transfer/desktop.rs',
        'src/skill_transfer/desktop/admission.rs', 'src/skill_transfer/desktop/fit.rs',
        'src/skill_transfer/desktop/fit/cadence.rs', 'ui/ReplayPublication.cs',
        'ui/ReplayEvidence.cs', 'ui/ReplayCheckpoint.cs', 'ui/ReplayExport.cs',
        'tests/replay_export/fixtures/FixtureSession.cs', 'tests/replay_export/Measure-Panel.ps1',
        'tasks/Test-InteractiveReplayExport.ps1',
        'src/skill_transfer/desktop/study_test.rs', 'src/skill_transfer/contract.rs',
        'src/skill_transfer/policy.rs', 'src/skill_transfer/corpus.rs', 'src/skill_transfer/capsule.rs',
        'src/skill_transfer/wire.rs', 'tests/replay_export/ReplayStudy.cs', 'tests/replay_export/ReplayAssessment.cs')) {
    $research[$path] = (Get-FileHash -LiteralPath (Join-Path $repo $path) -Algorithm SHA256).Hash.ToLowerInvariant()
}
$freeze = [ordered]@{
    schema = 'reflexcore.desktop-export.freeze.v1'
    protocol = 'reflexcore.desktop.admitted-table.cadence.v2'
    manifest_sha256 = $manifestHash
    starts = $sizes
    working_positive_setups_per_16 = 9
    observation_slots = 22
    slot_ms = 250
    full_capture_and_independent_truth_required = $true
    resumption = 'Charge interruptions. Only an explicit fresh handoff can start the NEXT case. No retry or substitution.'
    paired_teachers = 'At 2000 ms after eight identical reads choose screen-first or file-first, then alternate attempts. Score both against the same captured training start. At most one qualified trajectory per start. Only unique successes vote on ordering. Ties use the original order for the demonstration only.'
    context = 'First eight reads only. Any stale screen and any fresh file. At least two votes for a unique winner. Transfer at most eight parent votes per context. Missing or tied support defers to the fitted table.'
    paired_gate = 'Two clean gains over frozen and scratch with an intent change at a shared prefix. No regression versus fixed, either deterministic order, or the unscheduled table on target. Preserve source versus frozen, fixed and both orders. Zero unsupported positives or mismatches and both channels in every completed final pair.'
    data_use = 'Fits finish before scoring any holdout or retention projection. Include all starts. No rerun or selection of losses. A passing result is a limited paired-panel signal.'
    research_sources = $research
}
$freezeBytes = $utf8.GetBytes((ConvertTo-Json -InputObject $freeze -Compress -Depth 6) + [char]10)
[void][IO.Directory]::CreateDirectory($directory)
Save-Immutable 'manifest.json' $manifestBytes
Save-Immutable 'freeze.json' $freezeBytes
[pscustomobject]@{
    Manifest = (Join-Path $directory 'manifest.json'); ManifestSha256 = $manifestHash
    Freeze = (Join-Path $directory 'freeze.json'); FreezeSha256 = (Get-Digest $freezeBytes)
}
