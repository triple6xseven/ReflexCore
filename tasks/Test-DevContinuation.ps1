#Requires -Version 5.1
param([Parameter(Mandatory)][string]$Observer)
$ErrorActionPreference='Stop'
$root=Split-Path $PSScriptRoot -Parent
$helper=Join-Path $root 'tools/DevContinuation.ps1'
$binary=(Resolve-Path -LiteralPath $Observer).ProviderPath
$fixture=Join-Path ([IO.Path]::GetTempPath()) ('reflex-continuation-test-'+[guid]::NewGuid().ToString('N'))
$profile=Join-Path ([IO.Path]::GetTempPath()) ('reflex-continuation-profile-'+[guid]::NewGuid().ToString('N'))
$previousLocal=$env:LOCALAPPDATA
$previousEncoding=$OutputEncoding
$OutputEncoding=[Text.UTF8Encoding]::new($false)
$created=$false
$branch='fixture/'+[IO.Path]::GetFileName($fixture)
function Assert($Condition,[string]$Reason){if(!$Condition){throw $Reason}}

try {
    & git -C $root worktree add --quiet -b $branch $fixture HEAD
    if($LASTEXITCODE){throw 'Disposable worktree could not be created'}
    $created=$true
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
    catch { Assert ($_.Exception.Message -like '*structured task*') 'Unexpected missing-task result' }

    $checkpoint=@{
        version=0;status='blocked';objective='Resume after a failed synthetic experiment'
        criteria='Recover the recorded terminal outcome and pending operation'
        last_verified='Synthetic experiment failed. No further experiment is authorized.'
        next='Inspect the pending fixture receipt'
        pending=@{id='interrupted-fixture';operation='Reconcile the previous operation'}
        required=@('missing-checkpoint-fixture-evidence')
        dependencies=@('docs/CODEX-INTEGRATION.md')
        campaign='intent-repair-v2'
        ci=@{commit=(& git -C $fixture rev-parse HEAD);run=1;attempt=1}
    }
    function Update-Task {
        Push-Location $fixture
        try {
            $saved=$checkpoint|ConvertTo-Json -Depth 7 -Compress | & $executable task-save auto bridge 'continue-fixture'|ConvertFrom-Json
            if($LASTEXITCODE){throw 'Fixture checkpoint save failed'}
            $saved
        } finally {Pop-Location}
    }
    $null=Update-Task
    $snapshot=& $helper @arguments|ConvertFrom-Json
    Assert ($snapshot.context.detail.pending.id -eq 'interrupted-fixture') 'Pending work was lost'
    Assert ($snapshot.context.installed.state -eq 'missing') 'Missing installation turned into a verified installation'
    Assert ($snapshot.context.files.'test/receipt.json'.state -eq 'missing') 'Missing evidence became present'
    Assert (!$snapshot.context.main.verified_ref) 'Offline GitHub state became verified'
    Assert (!$snapshot.context.pull_requests[0].head) 'Offline PR became verified'
    Assert ($snapshot.context.ci.declared.run -eq 1 -and !$snapshot.context.ci.conclusion) 'Pending CI was lost or considered verified'
    Assert ($snapshot.context.detail.campaign -eq 'intent-repair-v2') 'Campaign identity was lost'
    $saved=& $helper @arguments -Action Save -ExpectedFingerprint $snapshot.fingerprint -PromptFile $draft|ConvertFrom-Json
    Assert ($saved.status -eq 'verified') 'Fresh prompt save failed'
    $fresh=& $helper @arguments -Action Check|ConvertFrom-Json
    Assert ($fresh.status -eq 'verified') 'Fresh process could not recover prompt'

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
    } catch { Assert ($_.Exception.Message -like '*snapshot is stale*') 'Unexpected stale write result' }

    $checkpoint.version=$snapshot.context.task.version
    $checkpoint.status='completed'
    $checkpoint.last_verified='The disposable receipt was reconciled. The experiment failed.'
    $checkpoint.Remove('pending')
    $null=Update-Task
    $now=& $helper @arguments|ConvertFrom-Json
    Assert ($now.context.task.status -eq 'completed') 'Exact completed task was not recovered'
    Assert ($now.context.task.version -gt $checkpoint.version) 'Checkpoint revision did not advance'
    $null=& $helper @arguments -Action Save -ExpectedFingerprint $now.fingerprint -PromptFile $draft
    [IO.File]::AppendAllText((Join-Path $fixture 'docs/CODEX-INTEGRATION.md'),[Environment]::NewLine)
    $changed=& $helper @arguments -Action Check|ConvertFrom-Json
    Assert ($changed.status -eq 'stale') 'Dirty dependency did not invalidate the prompt'
    'PASS: exact recovery, interruption, failure, missing receipt and install, completed task, fresh process, tamper, stale publication and dirty source.'
} finally {
    $OutputEncoding=$previousEncoding
    $env:LOCALAPPDATA=$previousLocal
    if($created){
        # Only the disposable worktree created above can be removed here.
        & git -C $root worktree remove --force $fixture
        if($LASTEXITCODE){Write-Warning 'The disposable continuation worktree was retained'}
        else{& git -C $root branch -D $branch | Out-Null}
    }
    if([IO.Directory]::Exists($profile)){
        $resolved=(Resolve-Path -LiteralPath $profile).ProviderPath
        if($resolved -eq $profile -and [IO.Path]::GetFileName($resolved) -match '^reflex-continuation-profile-[0-9a-f]{32}$'){
            Remove-Item -LiteralPath $resolved -Recurse -Force
        }
    }
}
