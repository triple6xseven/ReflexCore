#Requires -Version 5.1
param([Parameter(Mandatory)][string]$Observer,[switch]$MeasureBatch)
$ErrorActionPreference='Stop'
$root=Split-Path $PSScriptRoot -Parent
$helper=Join-Path $root 'tools/DevContinuation.ps1'
$binary=(Resolve-Path -LiteralPath $Observer).ProviderPath
$fixture=Join-Path ([IO.Path]::GetTempPath()) ('reflex-continuation-test-'+[guid]::NewGuid().ToString('N'))
$profile=Join-Path ([IO.Path]::GetTempPath()) ('reflex-continuation-profile-'+[guid]::NewGuid().ToString('N'))
$previousLocal=$env:LOCALAPPDATA
$previousEncoding=$OutputEncoding
$OutputEncoding=[Text.UTF8Encoding]::new($false)
function Assert($Condition,[string]$Reason){if(!$Condition){throw $Reason}}

try {
    # A two-file disposable repository exercises native history without a
    # checkout of the product or changes to its branch and worktree tables.
    [void][IO.Directory]::CreateDirectory((Join-Path $fixture 'docs'))
    & git -C $fixture init -q -b fixture
    if($LASTEXITCODE){throw 'Could not initialize the fixture repository'}
    [IO.File]::WriteAllText((Join-Path $fixture 'AGENTS.md'),'Isolated continuation fixture')
    [IO.File]::WriteAllText((Join-Path $fixture 'docs/CODEX-INTEGRATION.md'),'Synthetic evidence source')
    & git -C $fixture add -- AGENTS.md docs/CODEX-INTEGRATION.md
    if($LASTEXITCODE){throw 'Could not stage the fixture reference'}
    & git -C $fixture -c user.name=Fixture -c user.email=fixture@example.invalid commit -qm 'Create fixture reference'
    if($LASTEXITCODE){throw 'Could not commit the fixture reference'}
    # Freeze one evidence record and its source commit independently of the
    # evolving production catalogue. Native lookup reads the committed blob.
    $evidenceCommit=(& git -C $fixture rev-parse HEAD).Trim()
    if($LASTEXITCODE){throw 'Could not pin the fixture evidence source'}
    $catalogue=[ordered]@{
        schema=1
        records=@([ordered]@{
            id='continuation-known-evidence';component='bridge';topic='continuation-fixture';kind='experiment'
            statement='The fixture observed a failed synthetic operation.'
            rationale='A verified failure leaves the operation available for reconciliation.'
            reference='docs/CODEX-INTEGRATION.md';commit=$evidenceCommit
            dependencies=@('docs/CODEX-INTEGRATION.md')
            created='2026-12-01';validated='2026-12-01'
        })
    }
    $catalogueFile=Join-Path $fixture 'docs/engineering-knowledge.json'
    [IO.File]::WriteAllText($catalogueFile,($catalogue|ConvertTo-Json -Depth 7 -Compress))
    & git -C $fixture add -- docs/engineering-knowledge.json
    if($LASTEXITCODE){throw 'Could not stage fixture evidence'}
    & git -C $fixture -c user.name=Fixture -c user.email=fixture@example.invalid commit --quiet -m 'Seed continuation fixture evidence'
    if($LASTEXITCODE){throw 'Could not commit fixture evidence'}
    $env:LOCALAPPDATA=$profile
    $pin=Join-Path (& git -C $fixture rev-parse --absolute-git-dir) 'reflex-observer'
    [void][IO.Directory]::CreateDirectory($pin)
    $hash=(Get-FileHash -LiteralPath $binary).Hash
    $executable=Join-Path $pin ($hash+'.exe')
    [IO.File]::Copy($binary,$executable,$false)
    [IO.File]::WriteAllText((Join-Path $pin 'active-v2'),$hash)
    [void][IO.Directory]::CreateDirectory($profile)
    $draft=Join-Path $profile 'prompt.md'
    [IO.File]::WriteAllText($draft,'Continue from the explicitly interrupted disposable task.')
    $arguments=@{TaskId='continue-fixture';Worktree=$fixture;Offline=$true;PullRequests=@(1);EvidenceFiles=@('test/receipt.json')}
    try { & $helper @arguments | Out-Null; throw 'Missing checkpoint was accepted' }
    catch { if($_.Exception.Message -notlike '*structured task*'){throw} }

    $checkpoint=@{
        version=0;status='blocked';objective='Resume after a failed synthetic experiment'
        criteria='Recover the recorded terminal outcome and pending operation'
        last_verified='Synthetic experiment failed. No further experiment is authorized.'
        next='Inspect the pending fixture receipt'
        pending=@{id='interrupted-fixture';operation='Reconcile the previous operation'}
        required=@('continuation-known-evidence','missing-checkpoint-fixture-evidence')
        dependencies=@('docs/CODEX-INTEGRATION.md')
        campaign='intent-repair-v2'
        ci=@{commit=(& git -C $fixture rev-parse HEAD);run=1;attempt=1}
    }
    function Update-Task {
        Push-Location $fixture
        try {
            $saved=$checkpoint|ConvertTo-Json -Depth 7 -Compress | & $executable task-save auto bridge 'continue-fixture'|ConvertFrom-Json
            if($LASTEXITCODE -or $saved.state -cne 'saved' -or $saved.version -le $checkpoint.version){throw 'Fixture checkpoint save failed'}
            $saved
        } finally {Pop-Location}
    }
    function Get-NativeTaskPacket([string]$Cursor){
        Push-Location $fixture
        try {
            $nativeArgs=@('resume','auto','bridge','continue-fixture')
            if($Cursor){$nativeArgs+=$Cursor}
            $packet=& $executable @nativeArgs | ConvertFrom-Json
            if($LASTEXITCODE){throw 'Fixture native task read failed'}
            $packet
        } finally {Pop-Location}
    }
    $null=Update-Task
    $summary=Get-NativeTaskPacket
    Assert ($summary.detail_batch_cursor -ceq ($summary.snapshot+'.10')) 'Exact task did not expose a snapshot-bound batch cursor'
    $batch=Get-NativeTaskPacket $summary.detail_batch_cursor
    $pagedTask=Get-NativeTaskPacket $summary.task_cursor
    $pages=@()
    $cursor=$summary.evidence_cursor
    while($cursor -and $pages.Count -lt 9){
        $page=Get-NativeTaskPacket $cursor
        Assert ($page.state -ceq 'detail' -and $page.snapshot -ceq $summary.snapshot) 'Paged evidence lost its snapshot'
        $pages+=@($page.evidence)
        $cursor=$page.next_cursor
    }
    Assert (!$cursor -and $pages.Count -eq 2) 'The fixture did not resolve both evidence pages'
    Assert ($pages[0].id -ceq 'continuation-known-evidence' -and $pages[0].commit -ceq $evidenceCommit -and $pages[0].status -ceq 'historical' -and
            $pages[1].id -ceq 'missing-checkpoint-fixture-evidence' -and $pages[1].status -ceq 'unavailable') ("The fixture lost known or missing evidence: "+(ConvertTo-Json -InputObject $pages -Depth 20 -Compress))
    Assert ($batch.state -ceq 'detail_batch' -and $batch.snapshot -ceq $summary.snapshot -and
            $batch.evidence -is [array] -and
            (ConvertTo-Json -InputObject $batch.evidence -Depth 20 -Compress) -ceq (ConvertTo-Json -InputObject $pages -Depth 20 -Compress) -and
            (ConvertTo-Json -InputObject $batch.task_detail -Depth 20 -Compress) -ceq (ConvertTo-Json -InputObject $pagedTask.task_detail -Depth 20 -Compress)) 'Batched detail differs from existing task and evidence pages'
    if($MeasureBatch){
        function Measure-NativeLoad([bool]$UseBatch) {
            $timer=[Diagnostics.Stopwatch]::StartNew()
            $start=Get-NativeTaskPacket
            if($UseBatch){
                $detail=Get-NativeTaskPacket $start.detail_batch_cursor
                Assert ($detail.state -ceq 'detail_batch' -and $detail.snapshot -ceq $start.snapshot) 'Timed batch lost its snapshot'
                $evidence=$detail.evidence
            }else{
                $detail=Get-NativeTaskPacket $start.task_cursor
                Assert ($detail.state -ceq 'detail' -and $detail.snapshot -ceq $start.snapshot) 'Timed task page lost its snapshot'
                $evidence=@()
                $nextPage=$start.evidence_cursor
                while($nextPage -and $evidence.Count -lt 9){
                    $item=Get-NativeTaskPacket $nextPage
                    Assert ($item.state -ceq 'detail' -and $item.snapshot -ceq $start.snapshot) 'Timed evidence page lost its snapshot'
                    $evidence+=@($item.evidence)
                    $nextPage=$item.next_cursor
                }
                Assert (!$nextPage) 'Timed evidence exceeded the existing page budget'
            }
            $end=Get-NativeTaskPacket
            $timer.Stop()
            Assert ($start.snapshot -ceq $summary.snapshot -and $end.snapshot -ceq $start.snapshot -and
                    (ConvertTo-Json -InputObject $evidence -Depth 20 -Compress) -ceq $referenceEvidence -and
                    (ConvertTo-Json -InputObject $detail.task_detail -Depth 20 -Compress) -ceq $referenceTask) 'Timed observations differ from the qualified paged result'
            [Math]::Round($timer.Elapsed.TotalMilliseconds,2)
        }
        $referenceEvidence=ConvertTo-Json -InputObject $pages -Depth 20 -Compress
        $referenceTask=ConvertTo-Json -InputObject $pagedTask.task_detail -Depth 20 -Compress
        $timed=@(foreach($i in 0..2){
            if($i%2){
                $fast=Measure-NativeLoad $true
                $slow=Measure-NativeLoad $false
                [ordered]@{order='batch,paged';paged_ms=$slow;batched_ms=$fast}
            }else{
                $slow=Measure-NativeLoad $false
                $fast=Measure-NativeLoad $true
                [ordered]@{order='paged,batch';paged_ms=$slow;batched_ms=$fast}
            }
        })
    }
    $snapshot=& $helper @arguments|ConvertFrom-Json
    Assert ($snapshot.context.detail.pending.id -eq 'interrupted-fixture') 'Pending work was lost'
    Assert ($snapshot.context.installed.state -eq 'missing') 'Missing installation turned into a verified installation'
    Assert ($snapshot.context.files.'test/receipt.json'.state -eq 'missing') 'Missing evidence became present'
    Assert (!$snapshot.context.main.verified_ref) 'Offline GitHub state became verified'
    Assert (!$snapshot.context.pull_requests[0].head) 'Offline PR became verified'
    Assert ($snapshot.context.ci.declared.run -eq 1 -and !$snapshot.context.ci.conclusion) 'Pending CI was lost or considered verified'
    Assert ($snapshot.context.detail.campaign -eq 'intent-repair-v2') 'Campaign identity was lost'
    $saved=& $helper @arguments -Action Save -ExpectedFingerprint $snapshot.fingerprint -PromptFile $draft|ConvertFrom-Json
    $fresh=& $helper @arguments -Action Check|ConvertFrom-Json
    $missing=& $helper @arguments -Action Discover|ConvertFrom-Json
    Assert ($saved.status -ceq 'evidence_unavailable' -and $fresh.status -ceq $saved.status -and
            $missing.status -ceq $saved.status -and !$missing.prompt -and
            ([IO.File]::ReadAllText($saved.manifest_path)|ConvertFrom-Json).status -ceq $saved.status) 'Missing evidence was reported as ready'

    [IO.File]::AppendAllText($saved.prompt_path,'tampered')
    $changed=& $helper @arguments -Action Check|ConvertFrom-Json
    Assert ($changed.status -eq 'stale') 'Edited prompt was accepted'
    $null=& $helper @arguments -Action Save -ExpectedFingerprint $snapshot.fingerprint -PromptFile $draft
    $receiptRoot=Join-Path $profile 'ReflexCore/evidence/test'
    [void][IO.Directory]::CreateDirectory($receiptRoot)
    [IO.File]::WriteAllText((Join-Path $receiptRoot 'receipt.json'),'{"state":"failed"}')
    $changed=& $helper @arguments -Action Check|ConvertFrom-Json
    Assert ($changed.status -eq 'stale') 'New receipt did not invalidate the earlier snapshot'
    try {
        & $helper @arguments -Action Save -ExpectedFingerprint $snapshot.fingerprint -PromptFile $draft | Out-Null
        throw 'Stale snapshot was published'
    } catch { if($_.Exception.Message -notlike '*snapshot is stale*'){throw} }

    $checkpoint.version=$snapshot.context.task.version
    $checkpoint.required=@('continuation-known-evidence')
    $null=Update-Task
    $staleBatch=Get-NativeTaskPacket $summary.detail_batch_cursor
    Assert ($staleBatch.state -ceq 'stale_or_invalid_cursor' -and !$staleBatch.task_detail -and !$staleBatch.evidence) 'Batch returned evidence after the task changed'
    $pendingSnapshot=& $helper @arguments|ConvertFrom-Json
    $recorded=& $helper @arguments -Action Save -ExpectedFingerprint $pendingSnapshot.fingerprint -PromptFile $draft|ConvertFrom-Json
    $checked=& $helper @arguments -Action Check|ConvertFrom-Json
    Assert ($recorded.status -ceq 'pending_reconciliation' -and $checked.status -ceq $recorded.status) 'Check or Save allowed pending work'
    $pendingFull=& $helper @arguments -Action Discover
    $pendingCompact=& $helper @arguments -Action Discover -Compact
    $pending=$pendingCompact|ConvertFrom-Json
    Assert ($pendingFull -ceq $pendingCompact -and $pending.status -ceq 'pending_reconciliation' -and
            $pending.checkpoint.pending.id -ceq 'interrupted-fixture' -and !$pending.prompt) 'Compact recovery hid pending work or exposed its prompt'

    $checkpoint.version=$pendingSnapshot.context.task.version
    $checkpoint.status='active'
    $outcome=[IO.File]::ReadAllText((Join-Path $receiptRoot 'receipt.json'))|ConvertFrom-Json
    Assert ($outcome.state -ceq 'failed') 'Could not reconcile the interrupted fixture effect'
    $checkpoint.last_verified='The disposable receipt confirms that the interrupted operation failed.'
    $checkpoint.Remove('pending')
    $null=Update-Task
    $activeSnapshot=& $helper @arguments|ConvertFrom-Json
    $activeSaved=& $helper @arguments -Action Save -ExpectedFingerprint $activeSnapshot.fingerprint -PromptFile $draft|ConvertFrom-Json
    $checked=& $helper @arguments -Action Check|ConvertFrom-Json
    Assert ($activeSaved.status -ceq 'verified' -and $checked.status -ceq 'verified') 'Reconciled prompt was not available'
    $other=$arguments.Clone()
    $other.PullRequests=@(2)
    $changed=& $helper @other -Action Check|ConvertFrom-Json
    Assert ($changed.status -ceq 'stale') 'Check ignored explicit caller arguments'
    $changed=& $helper @other -Action Discover|ConvertFrom-Json
    Assert ($changed.status -ceq 'stale' -and !$changed.prompt) 'Discovery replaced an explicit PR list'
    $other=$arguments.Clone()
    $other.EvidenceFiles=@()
    $changed=& $helper @other -Action Discover|ConvertFrom-Json
    Assert ($changed.status -ceq 'stale' -and !$changed.prompt) 'Discovery replaced an explicit empty evidence list'
    $bare=& $helper -TaskId 'continue-fixture' -Worktree $fixture -Action Discover|ConvertFrom-Json
    Assert ($bare.status -ceq 'verified' -and $bare.arguments.offline -and
            $bare.arguments.evidence_files.Count -eq 1 -and $bare.arguments.pull_requests.Count -eq 1) 'Bare discovery did not recover omitted arguments'
    $discoverFull=& $helper @arguments -Action Discover
    $discoverCompact=& $helper @arguments -Action Discover -Compact
    $full=$discoverFull|ConvertFrom-Json
    $compact=$discoverCompact|ConvertFrom-Json
    $fullBytes=[Text.Encoding]::UTF8.GetByteCount($discoverFull)
    $compactBytes=[Text.Encoding]::UTF8.GetByteCount($discoverCompact)
    Assert ($full.status -ceq 'verified' -and $compact.status -ceq 'verified' -and
            $compact.prompt -ceq [IO.File]::ReadAllText($draft) -and $compact.prompt -ceq $full.prompt -and
            $compact.fingerprint -ceq $full.fingerprint -and $compact.checkpoint.version -eq $full.checkpoint.version -and
            $compact.worktree -ceq $full.worktree -and $compact.head -ceq $full.head -and $compactBytes -lt $fullBytes) ("Compact fixture failed: full=$($full.status), compact=$($compact.status), bytes=$fullBytes/$compactBytes, prompt_match=$($compact.prompt -ceq $full.prompt), fingerprint_match=$($compact.fingerprint -ceq $full.fingerprint), version=$($full.checkpoint.version)/$($compact.checkpoint.version), same_head=$($compact.head -ceq $full.head), required=$($full.checkpoint.required_evidence|ConvertTo-Json -Compress), pending=$($full.checkpoint.pending|ConvertTo-Json -Compress)")

    if($MeasureBatch){
        [ordered]@{
            schema='reflexcore.continuation.detail-batch.fixture.v1'
            native_transport='same pinned local observer; summary, details and final summary'
            evidence_pages=$pages.Count
            paged_native_calls=3+$pages.Count
            batched_native_calls=3
            wall_samples_ms=$timed
            discover_full_utf8_bytes=$fullBytes
            discover_compact_utf8_bytes=$compactBytes
        }|ConvertTo-Json -Depth 5 -Compress
    }
    $manifestBytes=[IO.File]::ReadAllBytes($activeSaved.manifest_path)
    try {
        # Make the saved plan require an online observation. Explicit -Offline
        # must stop before transport, even for an otherwise valid GitHub origin.
        & {
            $requests=[Collections.Generic.List[string]]::new()
            function Invoke-RestMethod($Uri,$Headers,$TimeoutSec){$requests.Add([string]$Uri);$null}
            $manifest=[Text.Encoding]::UTF8.GetString($manifestBytes)|ConvertFrom-Json
            $manifest.arguments.offline=$false
            [IO.File]::WriteAllText($activeSaved.manifest_path,($manifest|ConvertTo-Json -Depth 15 -Compress))
            & git -C $fixture remote add origin https://github.com/triple6xseven/ReflexCore.git
            if($LASTEXITCODE){throw 'Could not configure fixture remote'}
            try{
                $conflict=& $helper @arguments -Action Discover|ConvertFrom-Json
                Assert ($conflict.status -ceq 'stale' -and !$conflict.prompt -and !$requests.Count) 'Offline discovery attempted remote observations'
            } finally {& git -C $fixture remote remove origin}
        }
        [IO.File]::WriteAllText($activeSaved.manifest_path,'{')
        $invalidFull=& $helper @arguments -Action Discover
        $invalidCompact=& $helper @arguments -Action Discover -Compact
        $invalid=$invalidCompact|ConvertFrom-Json
        Assert ($invalidFull -ceq $invalidCompact -and $invalid.status -ceq 'invalid_manifest' -and !$invalid.prompt) 'Compact recovery hid an invalid manifest or exposed its prompt'
        $checked=& $helper @arguments -Action Check|ConvertFrom-Json
        Assert ($checked.status -ceq 'invalid_manifest') 'Check accepted an invalid manifest'
    } finally {[IO.File]::WriteAllBytes($activeSaved.manifest_path,$manifestBytes)}

    $checkpoint.version=$activeSnapshot.context.task.version
    $checkpoint.status='completed'
    $checkpoint.last_verified='The disposable receipt was reconciled. The experiment failed.'
    $null=Update-Task
    $now=& $helper @arguments|ConvertFrom-Json
    Assert ($now.context.task.status -eq 'completed') 'Exact completed task was not recovered'
    Assert ($now.context.task.version -gt $checkpoint.version) 'Checkpoint revision did not advance'
    $completed=& $helper @arguments -Action Save -ExpectedFingerprint $now.fingerprint -PromptFile $draft|ConvertFrom-Json
    $checked=& $helper @arguments -Action Check|ConvertFrom-Json
    $closed=& $helper @arguments -Action Discover|ConvertFrom-Json
    Assert ($completed.status -ceq 'inactive_task' -and $checked.status -ceq $completed.status -and
            $closed.status -ceq $completed.status -and !$closed.prompt) 'A completed task was ready for replay'
    [IO.File]::AppendAllText((Join-Path $fixture 'docs/CODEX-INTEGRATION.md'),[Environment]::NewLine)
    $changed=& $helper @arguments -Action Check|ConvertFrom-Json
    Assert ($changed.status -eq 'stale') 'Dirty dependency did not invalidate the prompt'
    "PASS: exact recovery, batched and paged evidence, stale batch refusal, compact prompt ($compactBytes of $fullBytes bytes), pending and invalid fallback, tamper, stale publication and cleanup."
} finally {
    $OutputEncoding=$previousEncoding
    $env:LOCALAPPDATA=$previousLocal
    foreach($owned in $fixture,$profile){
        if(![IO.Directory]::Exists($owned)){continue}
        $resolved=(Resolve-Path -LiteralPath $owned).ProviderPath
        if($resolved -ne $owned -or [IO.Path]::GetDirectoryName($resolved) -ne [IO.Path]::GetTempPath().TrimEnd('\') -or
           [IO.Path]::GetFileName($resolved) -cnotmatch '^reflex-continuation-(test|profile)-[0-9a-f]{32}$'){
            throw 'Unexpected continuation fixture root'
        }
        Remove-Item -LiteralPath $resolved -Recurse -Force
    }
}
