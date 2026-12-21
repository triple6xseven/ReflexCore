#Requires -Version 5.1
param([Parameter(Mandatory)][string]$Observer)
$ErrorActionPreference='Stop'
$executable=(Resolve-Path -LiteralPath $Observer).ProviderPath
$tool=Join-Path $PSScriptRoot '../tools/DevContinuation.ps1'
$root=[IO.Directory]::CreateDirectory((Join-Path ([IO.Path]::GetTempPath()) ('reflex-continuation-'+[guid]::NewGuid().ToString('N')))).FullName
$utf8=[Text.UTF8Encoding]::new($false)
function Require([bool]$Condition,[string]$Message){if(!$Condition){throw $Message}}
function Invoke-Git {
    & git @args
    if($LASTEXITCODE){throw 'Fixture Git command failed'}
}
function Task([string]$Id,[int]$Version,[string]$Scope='bridge',$Pending=$null){
    $args=@('task-save','auto',$Scope,$Id)
    @{
        version=$Version; status='active'; objective='Verify isolated continuation'
        criteria='Observe the exact checkpoint'; last_verified='Fixture initialized'; next='Inspect the fixture'
        pending=$Pending
    }|ConvertTo-Json -Compress | & $executable @args | Out-Null
    Require (!$LASTEXITCODE) 'Fixture checkpoint save failed'
}
$passed=$false
Push-Location $root
try {
    Invoke-Git init -q
    [IO.File]::WriteAllText((Join-Path $root 'AGENTS.md'),'Disposable fixture',$utf8)
    Invoke-Git add AGENTS.md
    Invoke-Git -c user.name=Fixture -c user.email=fixture@example.invalid commit -qm fixture
    $private=[IO.Directory]::CreateDirectory((Join-Path $root '.git/reflex-observer')).FullName
    $hash=(Get-FileHash -LiteralPath $executable).Hash
    Copy-Item -LiteralPath $executable -Destination (Join-Path $private ($hash+'.exe'))
    [IO.File]::WriteAllText((Join-Path $private 'active-v2'),$hash)
    $id='tip-top-fixture'
    function Discover { & $tool -Action Discover -Worktree $root | ConvertFrom-Json }
    function Check { & $tool -Action Check -TaskId $id -Worktree $root -Offline | ConvertFrom-Json }
    function Save {
        $snapshot=& $tool -Action Snapshot -TaskId $id -Worktree $root -Offline | ConvertFrom-Json
        & $tool -Action Save -TaskId $id -Worktree $root -Offline -ExpectedFingerprint $snapshot.fingerprint -PromptFile $prompt | ConvertFrom-Json
    }
    Require ((Discover).status -eq 'no_active_task') 'Empty checkout selected a task'
    Task $id 0
    Require ((Discover).status -eq 'missing') 'Missing prompt was misclassified'
    $prompt=Join-Path $root 'prompt.md'
    [IO.File]::WriteAllText($prompt,'Verified fixture plan',$utf8)
    $saved=Save
    $selected=Discover
    Require ($selected.status -eq 'verified' -and $selected.prompt -ceq 'Verified fixture plan' -and
        $selected.task -ceq $id -and $selected.arguments.offline) 'Exact saved plan was not discovered'
    $goodManifest=[IO.File]::ReadAllText($saved.manifest_path)
    [IO.File]::WriteAllText($saved.manifest_path,$goodManifest.Replace('"offline":true','"offline":"bad"'),$utf8)
    Require ((Discover).status -eq 'invalid_manifest' -and (Check).status -eq 'invalid_manifest') 'Tampered arguments were accepted'
    [IO.File]::WriteAllText($saved.manifest_path,$goodManifest.Replace('"schema":2','"schema":1'),$utf8)
    Require ((Discover).status -ceq 'legacy_manifest' -and (Check).status -ceq 'legacy_manifest') 'Legacy manifest was ready for replay'
    [IO.File]::WriteAllText($saved.manifest_path,$goodManifest.Replace('"pull_requests":[]','"pull_requests":[1]'),$utf8)
    Require ((Discover).status -ceq 'stale' -and (Check).status -ceq 'stale') 'Changed PR set was accepted'
    [IO.File]::WriteAllText($saved.manifest_path,$goodManifest,$utf8)
    [IO.File]::WriteAllText($saved.prompt_path,'Changed bytes',$utf8)
    Require ((Discover).status -eq 'stale') 'Tampered prompt was accepted'
    $null=Save
    Task $id 1 -Pending @{id='fixture-receipt';operation='Reconcile fixture receipt'}
    Require ((Discover).status -eq 'stale') 'Old prompt survived the checkpoint advance'
    $null=Save
    Require ((Discover).status -eq 'pending_reconciliation') 'Pending effect was available for replay'
    Task 'different-scope' 0 -Scope 'universal'
    Require ((Discover).status -eq 'ambiguous') 'Multiple scopes chose a task silently'
    Invoke-Git checkout -qb other
    Require ((Discover).status -eq 'no_active_task') 'A different branch recovered the plan'
    'PASS: exact, missing, stale, invalid arguments, legacy, pending, ambiguous and wrong-branch continuation'
    $passed=$true
} finally {
    Pop-Location
    # Retain a failed fixture for diagnosis, never the successful repository.
    if($passed){
        $owned=(Resolve-Path -LiteralPath $root).ProviderPath
        if([IO.Path]::GetDirectoryName($owned) -ne [IO.Path]::GetTempPath().TrimEnd('\') -or
           [IO.Path]::GetFileName($owned) -cnotmatch '^reflex-continuation-[a-f0-9]{32}$'){
            throw 'Unexpected continuation fixture root'
        }
        Remove-Item -LiteralPath $owned -Recurse -Force
    }
}
