#Requires -Version 5.1
param([string]$SourceRoot=(Split-Path $PSScriptRoot -Parent))
$ErrorActionPreference='Stop'
$base=[IO.Directory]::CreateDirectory((Join-Path ([IO.Path]::GetTempPath()) ('reflex-ci-fixture-'+[guid]::NewGuid().ToString('N')))).FullName
$tools=[IO.Directory]::CreateDirectory((Join-Path $base 'tools')).FullName
$previousLocal=$env:LOCALAPPDATA
$env:LOCALAPPDATA=[IO.Directory]::CreateDirectory((Join-Path $base 'profile')).FullName
function Assert($Condition,[string]$Reason){if(!$Condition){throw $Reason}}
function Copy-Map($Map){$copy=[ordered]@{};foreach($key in $Map.Keys){$copy[$key]=$Map[$key]};$copy}
function GitOk([string[]]$Arguments){
    & git -C $base @Arguments
    if($LASTEXITCODE){throw 'Fixture Git command failed'}
}
try{
    GitOk @('init','-q')
    GitOk @('remote','add','origin','https://github.com/triple6xseven/ReflexCore.git')
    foreach($part in 'Resolve-DevCi.ps1','DevContinuation.ps1','ReflexCore-DevCi.ps1'){
        $source=Join-Path $SourceRoot ("tools/"+$part)
        if(Test-Path -LiteralPath $source){Copy-Item -LiteralPath $source -Destination $tools}
    }
    # Substitute only the observer transport; the actual producer and
    # continuation entry points, Git metadata and JSON files are unchanged.
    @'
param($Worktree,[switch]$RequireGuard,$ObserverArgs)
if($ObserverArgs.Count -eq 5){'{"snapshot":"test","state":"detail","task_detail":{"id":"fixture"}}'}
else{'{"v":3,"task":{"id":"fixture","status":"active","version":1,"ci":{"run":42,"attempt":2,"commit":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}},"pending_ci":{"run_id":"42","commit":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","attempt":2,"outcome":"unknown"},"snapshot":"test","task_cursor":"test.1","tree":"tree","repository_key":"repo","branch":"fixture","head":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}'}
'@ | Set-Content -LiteralPath (Join-Path $tools 'Invoke-DevObserver.ps1')
    $resolver=Join-Path $tools 'Resolve-DevCi.ps1'
    $continuation=Join-Path $tools 'DevContinuation.ps1'
    $ledger=Join-Path $base '.git/reflex-ci-observations-v1.json'
    $requests=[Collections.Generic.List[string]]::new()
    $response=[ordered]@{
        id=42; head_sha=('a'*40);run_attempt=2
        repository=@{full_name='triple6xseven/ReflexCore'}
        status='completed';conclusion='success'
    }
    function Invoke-RestMethod($Uri,$Headers,$TimeoutSec){
        $requests.Add([string]$Uri)
        if($Uri -like '*/git/ref/heads/main'){return @{object=@{sha=('a'*40)}}}
        if($Uri -notlike '*/actions/runs/42/attempts/2'){throw 'Unexpected REST request'}
        $observed
    }
    $arguments=@{TaskId='fixture';Component='bridge';Worktree=$base}
    function Snapshot([bool]$Offline=$false){
        $requests.Clear()
        $result=& $continuation @arguments -Offline:$Offline -Action Snapshot|ConvertFrom-Json
        Assert ($requests.Count -eq $(if($Offline){0}else{2})) 'Continuation changed the observation budget'
        $result
    }
    function Write-Ledger($Rows,[string]$Repository='triple6xseven/ReflexCore'){
        $data=[ordered]@{repo=$Repository;runs=@($Rows)}
        [IO.File]::WriteAllText($ledger,($data|ConvertTo-Json -Depth 6 -Compress))
    }
    function Resolve-Exact {
        $requests.Clear()
        $result=& $resolver -RunId '42' -Commit ('a'*40) -Attempt 2|ConvertFrom-Json
        Assert ($requests.Count -eq 1) 'Resolution did not use exactly one response'
        $result
    }
    # The first case reproduces the former cross-repository green evidence.
    $observed=Copy-Map $response
    $observed.repository=@{full_name='other/project'}
    $wrong=Snapshot
    Assert (!$wrong.context.ci.actual_sha -and !$wrong.context.ci.conclusion -and
            $wrong.context.pending_ci.outcome -ceq 'unknown') 'Foreign CI was visible as actual evidence'
    $observed=Copy-Map $response
    $remote=(Snapshot).context.ci
    Assert ($remote.actual_run -eq 42 -and $remote.actual_attempt -eq 2 -and $remote.outcome -ceq 'successful' -and
            $remote.source -ceq 'remote' -and ![IO.File]::Exists($ledger)) 'Remote read did not return exact non-persistent evidence'

    $seed=[ordered]@{id='41';commit=('b'*40);attempt=1;status='completed';conclusion='failure';observed_utc='2026-12-01T01:02:03.4567890Z'}
    Write-Ledger @($seed)
    $receipt=Resolve-Exact
    $saved=[IO.File]::ReadAllText($ledger)|ConvertFrom-Json
    Assert ($receipt.id -ceq '42' -and $saved.runs.Count -eq 2 -and
            $saved.runs[1].id -ceq '41' -and ([IO.File]::ReadAllText($ledger)).Contains($seed.observed_utc)) 'Resolver did not retain a valid legacy v1 observation'
    $goodBytes=[IO.File]::ReadAllBytes($ledger)
    $goodHash=(Get-FileHash -LiteralPath $ledger).Hash
    $cache=(Snapshot $true).context.ci
    Assert ($cache.source -ceq 'local_receipt' -and $cache.actual_run -eq $remote.actual_run -and $cache.actual_sha -ceq $remote.actual_sha -and
            $cache.actual_attempt -eq $remote.actual_attempt -and $cache.status -ceq $remote.status -and
            $cache.conclusion -ceq $remote.conclusion -and $cache.outcome -ceq $remote.outcome -and
            (Get-FileHash -LiteralPath $ledger).Hash -ceq $goodHash) 'Offline and remote evidence had inconsistent identity or outcome'

    foreach($case in @(
        @{changes=@{head_sha=('b'*40)}},@{changes=@{id=43}},@{changes=@{run_attempt=1}},
        @{changes=@{repository=@{full_name='other/project'}}},@{changes=@{status='Invalid Status'}},
        @{changes=@{run_attempt='2'}}
    )){
        $observed=Copy-Map $response
        foreach($key in $case.changes.Keys){$observed[$key]=$case.changes[$key]}
        $bad=(Snapshot).context.ci
        Assert ($bad.outcome -ceq 'unknown' -and $bad.source -ceq 'unavailable' -and !$bad.actual_run -and !$bad.conclusion) 'Wrong live response was replaced by cached green evidence'
        $rejected=$false
        $requests.Clear()
        try{$null=Resolve-Exact}catch{$rejected=$true}
        Assert ($rejected -and $requests.Count -eq 1 -and (Get-FileHash -LiteralPath $ledger).Hash -ceq $goodHash) 'Wrong response changed the authoritative ledger'
    }

    foreach($case in @(
        @{status='completed';conclusion='failure';outcome='failed'},
        @{status='queued';conclusion=$null;outcome='pending'},
        @{status='in_progress';conclusion=$null;outcome='pending'},
        @{status='completed';conclusion='cancelled';outcome='unknown'},
        @{status='queued';conclusion='success';outcome='unknown'}
    )){
        $observed=Copy-Map $response
        $observed.status=$case.status
        $observed.conclusion=$case.conclusion
        $live=(Snapshot).context.ci
        $null=Resolve-Exact
        $cached=(Snapshot $true).context.ci
        Assert ($live.outcome -ceq $case.outcome -and $cached.outcome -ceq $case.outcome -and
                $live.actual_run -eq 42 -and $cached.actual_run -eq 42 -and $live.status -ceq $cached.status -and
                $live.conclusion -ceq $cached.conclusion -and $live.source -ceq 'remote' -and
                $cached.source -ceq 'local_receipt') 'Outcome classifier diverged'
    }
    [IO.File]::WriteAllBytes($ledger,$goodBytes)
    $draft=Join-Path $base 'prompt.md'
    [IO.File]::WriteAllText($draft,'Continue after reviewing exact CI evidence.')
    $snapshot=Snapshot $true
    $savedPrompt=& $continuation @arguments -Offline -Action Save -ExpectedFingerprint $snapshot.fingerprint -PromptFile $draft|ConvertFrom-Json
    $checked=& $continuation @arguments -Offline -Action Check|ConvertFrom-Json
    $discovered=& $continuation @arguments -Action Discover -Compact|ConvertFrom-Json
    Assert ($requests.Count -eq 0 -and $savedPrompt.status -ceq 'verified' -and $checked.status -ceq 'verified' -and
            $discovered.status -ceq 'verified' -and $discovered.ci.outcome -ceq 'successful' -and
            $discovered.ci.source -ceq 'local_receipt' -and $discovered.prompt) 'Fresh compact handoff hid exact cached CI'
    $stored=[IO.File]::ReadAllText($ledger)|ConvertFrom-Json
    $stored.runs[0].conclusion='failure'
    Write-Ledger $stored.runs
    $changed=& $continuation @arguments -Action Discover|ConvertFrom-Json
    Assert ($changed.status -ceq 'stale' -and !$changed.prompt -and $changed.ci.outcome -ceq 'failed' -and !$requests.Count) 'A changed local CI observation did not invalidate the handoff'

    $conflicting=Copy-Map $seed
    $conflicting.id='42';$conflicting.attempt=2
    foreach($badLedger in @(
        @{repo='other/project';rows=$stored.runs},
        @{repo='triple6xseven/ReflexCore';rows=@($stored.runs[0],$stored.runs[0])},
        @{repo='triple6xseven/ReflexCore';rows=@($stored.runs[0],$conflicting)},
        @{repo='triple6xseven/ReflexCore';rows=@(@{id='42';commit=('a'*40);attempt='2';status='completed';conclusion='success';observed_utc='2026-12-01T01:02:03.4567890Z'})}
    )){
        Write-Ledger $badLedger.rows $badLedger.repo
        $badHash=(Get-FileHash -LiteralPath $ledger).Hash
        $bad=(Snapshot $true).context.ci
        Assert ($bad.outcome -ceq 'unknown' -and $bad.source -ceq 'unavailable' -and !$bad.actual_run -and
                (Get-FileHash -LiteralPath $ledger).Hash -ceq $badHash) 'Ambiguous or invalid receipt turned into proof or was repaired by read'
    }
    [IO.File]::WriteAllText($ledger,('x'*8193))
    $bad=(Snapshot $true).context.ci
    Assert ($bad.outcome -ceq 'unknown' -and !$bad.actual_run -and (Get-Item -LiteralPath $ledger).Length -eq 8193) 'Oversized ledger was trusted or repaired by read'
    $observed=Copy-Map $response
    $rejected=$false
    try{$null=Resolve-Exact}catch{$rejected=$true}
    Assert ($rejected -and (Get-Item -LiteralPath $ledger).Length -eq 8193) 'Resolver replaced an oversized ledger'
    $rows=@(foreach($i in 1..24){$row=Copy-Map $seed;$row.id=[string]$i;$row})
    Write-Ledger $rows
    $null=Resolve-Exact
    $bounded=[IO.File]::ReadAllText($ledger)|ConvertFrom-Json
    Assert ($bounded.runs.Count -eq 24 -and $bounded.runs[0].id -ceq '42' -and
            $bounded.runs[-1].id -ceq '23' -and (Get-Item -LiteralPath $ledger).Length -le 8192) 'Ledger retention boundary changed'
    'PASS: producer and continuation exact CI identity, remote/local outcome parity, read-only recovery, legacy retention, compact handoff freshness, bounded malformed observations.'
}finally{
    $env:LOCALAPPDATA=$previousLocal
    $leaf=[IO.Path]::GetFileName($base)
    if($leaf -cmatch '^reflex-ci-fixture-[a-f0-9]{32}$' -and [IO.Directory]::Exists($base)){
        Remove-Item -LiteralPath $base -Recurse -Force
    }
}
