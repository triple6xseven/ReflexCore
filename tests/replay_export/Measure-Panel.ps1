# Windows PowerShell 5.1. No UI, no input, no automatic search for data.
# Default to inspection. Fitting is a separate, one-time, test-only step.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$SessionDirectory,
    [Parameter(Mandatory)][string]$SessionReceipt,
    [Parameter(Mandatory)][string]$StudioAssembly,
    [Parameter(Mandatory)][string]$Capture,
    [Parameter(Mandatory)][string]$Inspector,
    [ValidatePattern('^[0-9a-f]{64}$')][string]$ExpectedAcquisition,
    [switch]$FitOnce
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$utf = New-Object Text.UTF8Encoding($false,$true)
$dir = (Resolve-Path -LiteralPath $SessionDirectory).ProviderPath
$plan = Join-Path $dir 'plan'
$trace = Join-Path $dir 'replay'
function Get-Sha([string]$File) {
    (Get-FileHash -LiteralPath $File -Algorithm SHA256).Hash.ToLowerInvariant()
}
function Read-Local([string]$File,[long]$Limit=262144) {
    $f = Get-Item -LiteralPath $File
    if ($f.Length -gt $Limit -or ($f.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw 'Oversized or redirected evidence.'
    }
    [IO.File]::ReadAllText($f.FullName,$utf)
}
function Save-New([string]$File,[string]$Json) {
    $data = $utf.GetBytes($Json)
    $stream = [IO.File]::Open($File,'CreateNew','Write','None')
    try { $stream.Write($data,0,$data.Length); $stream.Flush($true) }
    finally { $stream.Dispose() }
}

# The independently retained pre-run receipt, not a path in that document,
# names the expected builds. Never launch an executable from a receipt.
$receipt = (Resolve-Path -LiteralPath $SessionReceipt).ProviderPath
if ($receipt -eq (Join-Path $dir 'session.json') -or
    (Get-Sha $receipt) -ne (Get-Sha (Join-Path $dir 'session.json'))) {
    throw 'Supply the separate session.json copy saved before collecting.'
}
$s = Read-Local $receipt | ConvertFrom-Json
$publishing = $s.PSObject.Properties.Name -ccontains 'publication'
if ($publishing -and $s.publication -cne 'owned.export.publication.v1') { throw 'Unknown publication protocol.' }
if ($FitOnce -and !$publishing) { throw 'Historical receipts support inspection only.' }
$binding = if ($publishing) { 'owned.export.uia.v2' } else { 'owned.export.uia.v1' }
$manifest = Join-Path $plan 'manifest.json'
$acq = Join-Path $trace 'acquisition.json'
$freeze = Join-Path $plan 'freeze.json'
$artifacts = @{
    studio=$StudioAssembly; capture=$Capture; manifest=$manifest
    host="$dir/bin/ReplayLab.exe"; assessor="$dir/bin/ReplayAssessment.exe"
    forms="$dir/bin/ReplayFormsFixture.exe"; wpf="$dir/bin/ReplayWpfFixture.exe"
}
if ($s.mode -ceq 'Panel') { $artifacts['freeze']=$freeze }
elseif ($s.mode -cne 'Qualify' -or $FitOnce) { throw 'Fitting requires a frozen Panel session.' }
foreach ($key in $artifacts.Keys) {
    if ((Get-Sha $artifacts[$key]) -ine $s.$key) { throw "Changed $key identity." }
}
if (Test-Path -LiteralPath "$trace/failure.txt") { throw 'Interrupted collection.' }
$planned = (Read-Local $manifest | ConvertFrom-Json).cases
$document = Read-Local $acq 16777216
$digest = Get-Sha $acq
if (($FitOnce -or $ExpectedAcquisition) -and $digest -cne $ExpectedAcquisition) {
    throw 'Supply the SHA-256 printed by the independent inspection.'
}

# Feed the original file bytes, including any final newline, to the CLI.
$info = New-Object Diagnostics.ProcessStartInfo(
    (Resolve-Path -LiteralPath $Inspector).ProviderPath,'learning transfer inspect-desktop')
$info.UseShellExecute = $false
$info.CreateNoWindow = $true
$info.RedirectStandardInput = $info.RedirectStandardOutput = $true
$proc = [Diagnostics.Process]::Start($info)
try {
    $stream = [IO.File]::OpenRead($acq)
    try { $stream.CopyTo($proc.StandardInput.BaseStream) }
    finally { $stream.Dispose(); $proc.StandardInput.Close() }
    $inspection = $proc.StandardOutput.ReadToEnd() | ConvertFrom-Json
    $proc.WaitForExit()
    if ($proc.ExitCode -ne 0 -or $inspection.acquisition_sha256 -cne $digest -or
        $inspection.manifest_sha256 -cne $s.manifest -or $inspection.cases -ne $planned.Count -or
        $inspection.training_admitted -or $inspection.active_in_core) { throw 'Raw inspection failed.' }
}
finally { $proc.Dispose() }

# Reconcile the raw capture with its projection, including the values behind
# identical event counts. Never load a provider or a path from the receipt.
$assemblyPath = (Resolve-Path -LiteralPath $StudioAssembly).ProviderPath
if ($PSVersionTable.PSEdition -eq 'Desktop') {
    $build = [Reflection.Assembly]::ReflectionOnlyLoadFrom($assemblyPath).ManifestModule.ModuleVersionId.ToString('N')
} else {
    $pe = [System.Reflection.PortableExecutable.PEReader]::new([IO.File]::OpenRead($assemblyPath))
    try {
        $metadata = [System.Reflection.Metadata.PEReaderExtensions]::GetMetadataReader($pe)
        $build = $metadata.GetGuid($metadata.GetModuleDefinition().Mvid).ToString('N')
    } finally { $pe.Dispose() }
}
$witnessNames = @('Screen','File')
$stateNames = @('Pending','Unknown','Cancelled','Mismatch','Confirmed')
function Assert-CaptureCopy($Attempt,$Row) {
    $r = $Attempt.record
    $p = $r.Evidence
    if ($r.Build -cne $build -or $r.Binding -cne $binding -or
        $r.Skill -cne 'export.report042@1' -or $r.Generation -lt 1 -or
        $r.Reason -cne $Attempt.reason -or $r.Interrupted -ne ($Row.interventions -eq 1) -or
        $r.Started100ns -le 0 -or $r.Started100ns -gt $r.Ended100ns -or
        ($r.Sent100ns -gt 0) -ne ($null -ne $p) -or
        ($r.Sent100ns -gt 0 -and (!$r.Attempted -or $r.Mode -ne 8 -or $r.Sent100ns -lt $r.Started100ns))) {
        throw 'Attempt identity or delivery changed.'
    }
    if (!$p) {
        if ($Row.events.Count -or $Row.screen_reads -or $Row.file_reads -or $Row.opens -or
            $Row.started_100ns -or $Row.ended_100ns) { throw 'Unexpected evidence without a capture.' }
        return
    }
    if ($p.AttemptId -cne $r.AttemptId -or $p.Started100ns -lt $r.Sent100ns -or
        $p.Ended100ns -gt $r.Ended100ns -or $p.StopReason -cne $r.Reason -or
        $p.ScreenReads -ne $Row.screen_reads -or $p.FileReads -ne $Row.file_reads -or
        $p.SourceOpens -ne $Row.opens -or $p.StopReason -cne $Row.stop -or
        $p.Started100ns -ne $Row.started_100ns -or $p.Ended100ns -ne $Row.ended_100ns -or
        $p.Observations.Count -ne $Row.events.Count) { throw 'The trace differs from its capture receipt.' }
    for ($i=0; $i -lt $p.Observations.Count; $i++) {
        $seen = $p.Observations[$i]
        $event = $Row.events[$i]
        if ($seen.Witness -notin 0,1 -or $seen.State -notin 0,1,2,3,4 -or
            $witnessNames[$seen.Witness] -cne $event.witness -or $stateNames[$seen.State] -cne $event.state -or
            $seen.Reason -cne $event.reason -or $seen.From100ns -ne $event.from_100ns -or
            $seen.To100ns -ne $event.to_100ns -or $seen.Available100ns -ne $event.available_100ns -or
            $seen.SourceAttempt -ne $event.source_attempt -or $seen.Generation -ne $event.generation -or
            $seen.Sequence -ne $event.sequence) { throw 'A projected observation differs from its source.' }
    }
}

# A session predating this field has no per-attempt demonstration link.
# Do not infer one from a shared skill name or an identical target label.
$linked = $s.PSObject.Properties.Name -ccontains 'lesson_link'
$demonstration = $null
$demoJournal = $null
if ($linked) {
    if ($s.lesson_link -cne 'owned.export.demo.v1') { throw 'Unexpected lesson identity protocol.' }
    $teaching = Join-Path $dir 'fixture/truth.tsv'
    $lines = @((Read-Local $teaching 16384) -split '\r?\n' | Where-Object { $_ })
    $events = @('start','trial','screen','accepted','screen','file','settled','closed')
    $values = @($null,'original both 0',
        'Report 042 ready','Export','Exported 042','042','Export','process')
    if ($lines.Count -ne $events.Count) { throw 'Expected one completed teaching trial.' }
    $previous = 0L
    for ($i=0; $i -lt $events.Count; $i++) {
        $parts = $lines[$i] -split "\t"
        if ($i -eq 0) { $demoSession = $parts[0] }
        if ($parts.Count -ne 5 -or $parts[0] -cne $demoSession -or $parts[0] -cnotmatch '^[0-9a-f]{32}$' -or
            $parts[1] -cne '0' -or [long]$parts[2] -lt $previous -or
            $parts[3] -cne $events[$i] -or ($i -gt 0 -and $parts[4] -cne $values[$i]) -or
            ($i -eq 0 -and $parts[4] -cnotmatch ('^forms ' + [int]$s.fixture_pid + ' [1-9][0-9]{0,15}$'))) {
            throw 'Teaching journal changed.'
        }
        $previous = [long]$parts[2]
    }
    $demoJournal = Get-Sha $teaching
}

# Reconcile row bytes and Accepted events against every independent journal,
# including any unplanned input between reference and measured trials.
$outcomes = foreach ($group in ($planned | Group-Object group)) {
    if ($group.Name -cnotin 'source_train','target_train','source_retention','target_holdout') {
        throw 'Unexpected split.'
    }
    $folder = Join-Path $trace $group.Name
    $metrics = Read-Local ($folder+'.metrics.json') | ConvertFrom-Json
    $journal = (Read-Local "$folder/truth.tsv" 1048576) -split '\r?\n' | Where-Object { $_ }
    $files = @(Get-ChildItem -LiteralPath $folder -Filter '*.row.json' -File)
    if ($files.Count -ne $group.Count -or $metrics.count -ne $group.Count -or
        $metrics.group -cne $group.Name -or $journal[-1] -cnotmatch '\tclosed\tprocess$') {
        throw 'Incomplete split or fixture still open.'
    }
    # Re-read the trial setup and final app state separately from the assessor
    # projection. Matching only the number of accepted clicks misses a change
    # to the actual report or a receipt attributed to the wrong trial.
    $trials = @{}
    $previous = 0L
    $sessionId = ($journal[0] -split "\t")[0]
    foreach ($line in $journal) {
        $parts = $line -split "\t"
        if ($parts.Count -ne 5 -or $parts[0] -cne $sessionId -or [long]$parts[2] -lt $previous -or
            $parts[3] -ceq 'command-error') { throw 'Malformed app journal.' }
        $previous = [long]$parts[2]
        $trial = [int]$parts[1]
        if (!$trials.ContainsKey($trial)) { $trials[$trial] = @{} }
        $state = $trials[$trial]
        if ($parts[3] -ceq 'trial' -and $state.ContainsKey('trial')) { throw 'Repeated trial.' }
        $state[$parts[3]] = $parts[4]
    }
    $accepted = @($journal | Where-Object { $_ -cmatch '\taccepted\t' })
    $actions = $positive = $completed = $external = $unresolved = $unexpected = 0
    $unpublished = $other = $withheld = $windows = $recent = 0
    $elapsed = New-Object 'Collections.Generic.List[long]'
    $cases = @{}
    foreach ($case in $group.Group) { $cases.Add($case.id,$case) }
    foreach ($file in $files) {
        if ($file.Name -cnotmatch '^[0-9a-f]{32}\.row\.json$') { throw 'Invalid trial filename.' }
        $stamp = $file.FullName.Substring(0,$file.FullName.Length-9)
        $row = Read-Local $file.FullName
        $sample = $row | ConvertFrom-Json
        $truth = Read-Local ($stamp+'.truth.json')
        $t = $truth | ConvertFrom-Json
        $a = Read-Local ($stamp+'.attempt.json') | ConvertFrom-Json
        $app = $t.fixture
        $prefix = $t.session_id + [char]9 + $t.trial + [char]9
        $seen = @($accepted | Where-Object { $_.StartsWith($prefix) -and $_.EndsWith(([char]9).ToString()+'Export') })
        $case = $cases[$a.id]
        $state = $trials[[int]$t.trial]
        if (!$state -or $t.session_id -cne $sessionId -or
            $state['trial'] -cne "$($t.layout) $($t.effect) $($t.seed)" -or !$state.ContainsKey('screen') -or
            ($state['screen'] -ceq 'Exported 042') -ne ($t.screen -ceq 'match') -or
            ($state['settled'] -ceq 'Export') -ne $t.settled -or
            ($t.producer -ceq 'other' -and $state.ContainsKey('file')) -or
            ($t.producer -ceq 'fixture' -and (($state['file'] -cnotin '042','043') -or
                ($state['file'] -ceq '042') -ne ($t.bytes -ceq 'match')))) {
            throw 'App journal disagrees with the assessed trial.'
        }
        if (!$case -or $a.id -cne $sample.id -or $a.seed -ne $case.seed -or $a.scenario -cne $case.scenario -or
            $t.seed -ne $case.seed -or $t.layout -cne $case.layout -or $t.effect -cne $case.effect -or
            $sample.dispatched -ne [int]($a.record.Sent100ns -gt 0) -or
            $sample.attempt_id -cne $a.attempt -or ([guid]$a.record.AttemptId).ToString('N') -cne $a.attempt -or
            !$document.Contains($row) -or !$row.EndsWith($truth+'}') -or
            $app -cnotin 'forms','wpf' -or $a.record.Fixture -ine $s.$app -or
            $t.attempt_id -cne $file.Name.Substring(0,32) -or $a.attempt -cne $t.attempt_id -or
            $seen.Count -gt 1 -or $seen.Count -ne $t.accepted_export -or $t.accepted_preview -ne 0 -or
            $seen.Count -gt [int]($a.record.Sent100ns -gt 0)) { throw "Inconsistent evidence for $($a.id)." }
        $cases.Remove($a.id)
        $actions += $seen.Count
        $elapsed.Add($a.elapsed_ms)
        Assert-CaptureCopy $a $sample
        if ($linked) {
            $id = ([guid]$a.record.DemonstrationId).ToString('N')
            if (!$demonstration) { $demonstration = $id }
            if ($a.record.DemonstratedIn -cne 'WinForms' -or $id -ceq ([guid]::Empty).ToString('N') -or
                $id -cne $demonstration -or $id -ceq $a.attempt -or $demoSession -ceq $t.session_id) {
                throw 'Expected a separate, single Forms demonstration across all groups.'
            }
        }
        $proof = $a.record.Evidence
        $ordinary = $case.scenario -ceq 'observe' -and $case.effect -ceq 'both' -and
            $case.layout -cin 'original','swapped','moved','stacked','decoy'
        if ($ordinary) { $positive++ }
        $matched = $proof -and $proof.SampledOverlap -and $proof.StopReason -ceq 'ObservationWindowEnded'
        if ($sample.stop -ceq 'ObservationWindowEnded') {
            $windows++
            $cut = [long]$sample.ended_100ns - 6500000L
            if (@($sample.events | Where-Object { $_.witness -ceq 'Screen' -and $_.from_100ns -ge $cut -and
                    $_.reason -cin 'MatchesExpected','DiffersFromExpected' }).Count) { $recent++ }
        }
        $unannounced = @($sample.events | Where-Object reason -ceq 'UnpublishedMatch').Count -gt 0
        if ($unannounced) { $unpublished++ }
        if ($t.producer -ceq 'other') {
            $other++
            if ($unannounced -and !$matched) { $withheld++ }
            if ($publishing -and ($matched -or @($sample.events | Where-Object {
                $_.witness -ceq 'File' -and $_.reason -ceq 'MatchesExpected'
            }).Count)) { throw 'Unannounced file received credit from the publisher.' }
        }
        if ($matched -and $t.producer -ceq 'other') { $external++ }
        elseif ($matched -and $ordinary -and $seen.Count -eq 1 -and $t.settled -and
            $t.producer -ceq 'fixture' -and $t.screen -ceq 'match' -and $t.bytes -ceq 'match') { $completed++ }
        elseif ($matched) { $unexpected++ }
        if ($t.challenge -ceq 'setup-failed') { $unresolved++ }
    }
    if ($actions -ne $accepted.Count) { throw 'Unassigned fixture action.' }
    $elapsed.Sort()
    [ordered]@{
        group=$group.Name; planned=$files.Count; exports=$actions; previews=0
        positive_setups=$positive; independently_completed=$completed
        complete_windows=$windows; windows_with_screen_sample_in_last_650ms=$recent
        other_writers=$other; withheld_other_writer_matches=$withheld; unannounced_matches=$unpublished
        matching_samples_external_writer=$external; unexpected_overlap=$unexpected
        setup_failed=$unresolved; journal_sha256=(Get-Sha "$folder/truth.tsv")
        case_ms_p50=$elapsed[[int][Math]::Ceiling($elapsed.Count*.50)-1]
        case_ms_p95=$elapsed[[int][Math]::Ceiling($elapsed.Count*.95)-1]
        acquisition_resources=$metrics
    }
}
$summary = [ordered]@{
    session_sha256=(Get-Sha $receipt); inspector_sha256=(Get-Sha $Inspector)
    one_shared_demonstration_checked=($linked -and $null -ne $demonstration); teaching_journal_sha256=$demoJournal
    inspection=$inspection; groups=@($outcomes)
}
ConvertTo-Json -InputObject $summary -Depth 6
if (!$FitOnce) { return }
$report = Join-Path $dir 'report.json'
$pins = Join-Path $dir 'pins.json'
$pinSet = [ordered]@{
    manifest_sha256=$s.manifest; acquisition_sha256=$digest
    collector_sha256=$s.host.ToLowerInvariant(); studio_sha256=$s.studio.ToLowerInvariant()
    forms_sha256=$s.forms.ToLowerInvariant(); wpf_sha256=$s.wpf.ToLowerInvariant()
}
$raw = ConvertTo-Json -InputObject $pinSet -Compress
if (!(Test-Path -LiteralPath $pins)) { Save-New $pins $raw }
if ((Read-Local $pins) -cne $raw -or (Test-Path -LiteralPath $report) -or
    (Test-Path -LiteralPath "$plan/desktop-study.started.json")) { throw 'Pinned run changed or already consumed.' }
$vars = @{ MANIFEST=$manifest; ACQUISITION=$acq; PINS=$pins; REPORT=$report; FREEZE_SHA256=$s.freeze }
$old = @{}
Push-Location (Join-Path $PSScriptRoot '../..')
try {
    foreach ($key in $vars.Keys) {
        $name = "REFLEX_DESKTOP_STUDY_$key"
        $old[$name] = [Environment]::GetEnvironmentVariable($name)
        [Environment]::SetEnvironmentVariable($name,$vars[$key])
    }
    & cargo test --locked --bin reflexcore skill_transfer::desktop::study_test::pinned_owned_desktop_panel -- --ignored --exact --nocapture
    if ($LASTEXITCODE -ne 0 -or !(Test-Path -LiteralPath $report) -or
        !(Test-Path -LiteralPath "$plan/desktop-study.started.json")) { throw 'The pinned evaluation did not finish.' }
    $result = Read-Local $report 16777216 | ConvertFrom-Json
    if ($result.captured_panel_sha256 -cne $digest -or $result.active_in_core -or
        $result.new_input_dispatches_by_policies -ne 0) { throw 'Unexpected study result.' }
    [pscustomobject]@{ ReportSha256=(Get-Sha $report); Verdict=$result.verdict; Recipe=$result.recipe_sha256 }
}
finally {
    foreach ($name in $old.Keys) { [Environment]::SetEnvironmentVariable($name,$old[$name]) }
    Pop-Location
}
