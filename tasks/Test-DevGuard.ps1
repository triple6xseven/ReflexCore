#Requires -Version 5.1
param([string]$Observer=(Join-Path $PSScriptRoot '../target/release/reflex-observer.exe'))
$ErrorActionPreference='Stop'
$source=(Resolve-Path (Join-Path $PSScriptRoot '../tools/ReflexCore-DevGuard.ps1')).Path
. $source
$base=Join-Path ([IO.Path]::GetTempPath()) ('reflex-guard-'+[guid]::NewGuid().ToString('N'))
$a=Join-Path $base 'launcher'
$b=Join-Path $base 'candidate'
$c=Join-Path $base 'unrelated'
[void][IO.Directory]::CreateDirectory($a)
[void][IO.Directory]::CreateDirectory($c)
function GitOk($root,[string[]]$arguments){$output=& git -C $root @arguments;if($LASTEXITCODE){throw 'Git fixture failed'};$output}
function Reject([scriptblock]$operation) {
    try { $null=& $operation } catch { return }
    throw 'An invalid worktree binding was accepted'
}
$oldCodex=$env:CODEX_HOME
try{
    $env:CODEX_HOME=Join-Path $base 'codex-home'
    GitOk $a @('init','-q','-b','launcher')
    Set-Content -LiteralPath (Join-Path $a 'AGENTS.md') baseline
    GitOk $a @('add','AGENTS.md')
    GitOk $a @('-c','user.name=Fixture','-c','user.email=fixture@example.invalid','commit','-qm','base')
    $initial=Get-DevGit $a @('rev-parse','HEAD')
    GitOk $a @('worktree','add','-qb','milestone',$b,'HEAD')
    GitOk $c @('init','-q')
    $private=Get-DevGit $a @('rev-parse','--absolute-git-dir')
    $policy=@{version=1;worktrees=@(@{root=$b;branch='milestone'})}
    [IO.File]::WriteAllText((Join-Path $private 'reflex-development-roots-v1.json'),($policy|ConvertTo-Json -Depth 4))
    $configured=& (Join-Path $PSScriptRoot '../tools/Set-DevWorktree.ps1') -Launcher $a -Worktree $b -Branch milestone|ConvertFrom-Json
    if(!$configured.backup -or !(Test-Path -LiteralPath $configured.backup)){throw 'Enrollment did not retain the previous policy'}
    Reject { & (Join-Path $PSScriptRoot '../tools/Set-DevWorktree.ps1') -Launcher $a -Worktree $b -Branch wrong }
    Reject { & (Join-Path $PSScriptRoot '../tools/Set-DevWorktree.ps1') -Launcher $a -Worktree $c -Branch milestone }
    $bound=Resolve-DevTarget $a @{cwd=$b;branch='milestone'}
    $policyPath=Join-Path $private 'reflex-development-roots-v1.json'
    $saved=Get-Content -LiteralPath $policyPath -Raw
    [IO.File]::WriteAllText($policyPath,$saved.Replace($configured.worktree_key,('0'*64)))
    Reject { Resolve-DevTarget $a @{cwd=$b;branch='milestone'} }
    [IO.File]::WriteAllText($policyPath,$saved)
    $enrolled=$saved|ConvertFrom-Json
    $enrolled.worktrees+=@([pscustomobject]@{root=$a;branch='pinned'})
    [IO.File]::WriteAllText($policyPath,($enrolled|ConvertTo-Json -Depth 4))
    Reject { Resolve-DevTarget $a @{cwd=$a;branch='launcher'} }
    [IO.File]::WriteAllText($policyPath,$saved)
    $launcher=Resolve-DevTarget $a @{cwd=$a;branch='launcher'}
    if($bound.private -eq $launcher.private -or $bound.head -cne $launcher.head){throw 'Worktree identity did not separate the shared HEAD'}
    # Only the launcher has the wrapper. The enrolled target contains the
    # independently pinned observer and its own Git state, but no scripts.
    $scripts=Join-Path $a 'tools'
    [void][IO.Directory]::CreateDirectory($scripts)
    foreach($part in 'ReflexCore-Mcp.ps1','ReflexCore-DevGuard.ps1','ReflexCore-DevCi.ps1','Invoke-DevObserver.ps1',
                     'ReflexCore-Mcp.cs','ReflexCore-Queue.cs','ReflexCore-McpLab.cs','ReflexCore-OracleObservationProtocol.cs'){
        Copy-Item -LiteralPath (Join-Path $PSScriptRoot "../tools/$part") -Destination $scripts
    }
    $settings=[IO.Directory]::CreateDirectory((Join-Path $a 'data/settings')).FullName
    [IO.File]::WriteAllText((Join-Path $settings 'mcp.enabled'),'')
    $expectedHash=(Get-FileHash -LiteralPath $Observer).Hash
    foreach($pin in $private,$bound.private){
        $location=[IO.Directory]::CreateDirectory((Join-Path $pin 'reflex-observer')).FullName
        [IO.File]::WriteAllText((Join-Path $location 'active-v2'),$expectedHash)
    }
    Copy-Item -LiteralPath $Observer -Destination (Join-Path $location "$expectedHash.exe")
    if(Test-Path -LiteralPath (Join-Path $b 'tools')){throw 'The target unexpectedly contains scripts'}
    $requests=@(
        '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}'
        '{"jsonrpc":"2.0","method":"notifications/initialized"}'
        foreach($binding in @(@{cwd=$b;branch='milestone'},@{cwd=$b;branch='launcher'},@{cwd=$c;branch='milestone'})){
            @{jsonrpc='2.0';id=2;method='tools/call';params=@{name='get_development_context';arguments=$binding}} |
                ConvertTo-Json -Depth 6 -Compress
        }
    )
    $messages=@($requests | powershell.exe -NoProfile -File (Join-Path $scripts 'ReflexCore-Mcp.ps1') -DeveloperTools)
    if($LASTEXITCODE -or $messages.Count -ne 4){throw 'Guarded MCP exchange failed'}
    $response=($messages[1]|ConvertFrom-Json).result
    $identity=$response.structuredContent.packet.binding
    if($response.isError -or $identity.head -cne $bound.head -or $identity.branch -cne 'milestone' -or
       $identity.tree -cne (Get-DevHash ('\\?\'+$bound.private)) -or
       !($messages[2]|ConvertFrom-Json).result.isError -or !($messages[3]|ConvertFrom-Json).result.isError){
        throw 'MCP failed to bind launcher code to the exact approved worktree'
    }
    'PASS: guarded MCP reads use the launcher wrapper, target pin and exact checkout identity.'
    # Correlate a structured checkpoint with its exact CI attempt over the
    # actual stdio MCP entry point, with no tools or transport in the target.
    $task=@{
        version=0;status='active';objective='Correlate the CI attempt'
        criteria='Use only exact worktree receipts';last_verified='Fixture initialized';next='Read the attempt'
        ci=@{commit=$bound.head;run=42;attempt=2}
    }
    Push-Location $b
    try{
        $created=$task|ConvertTo-Json -Depth 6 -Compress | & (Join-Path $location "$expectedHash.exe") task-save auto bridge 'ci-proof'|ConvertFrom-Json
        if($LASTEXITCODE -or $created.state -cne 'saved'){throw 'Could not save the CI checkpoint'}
    }finally{Pop-Location}
    $targetLedger=Join-Path $bound.private 'reflex-ci-observations-v1.json'
    $launcherLedger=Join-Path $private 'reflex-ci-observations-v1.json'
    $row=[ordered]@{id='42';commit=$bound.head;attempt=2;status='completed';conclusion='success';observed_utc='2026-12-01T01:02:03.4567890Z'}
    function Write-CiLedger($Path,$Rows){
        [IO.File]::WriteAllText($Path,(@{repo='triple6xseven/ReflexCore';runs=@($Rows)}|ConvertTo-Json -Depth 6 -Compress))
    }
    Write-CiLedger $launcherLedger @($row)
    function Read-CiPacket {
        $messages=@(
            '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}'
            '{"jsonrpc":"2.0","method":"notifications/initialized"}'
            (@{jsonrpc='2.0';id=2;method='tools/call';params=@{name='get_development_context';arguments=@{cwd=$b;branch='milestone';component='bridge';task_id='ci-proof'}}}|ConvertTo-Json -Depth 7 -Compress)
        )
        $before=if([IO.File]::Exists($targetLedger)){(Get-FileHash -LiteralPath $targetLedger).Hash}
        $lines=@($messages|powershell.exe -NoProfile -File (Join-Path $scripts 'ReflexCore-Mcp.ps1') -DeveloperTools)
        if($LASTEXITCODE -or $lines.Count -ne 2){throw 'CI recovery MCP exchange failed'}
        $result=($lines[1]|ConvertFrom-Json).result
        $after=if([IO.File]::Exists($targetLedger)){(Get-FileHash -LiteralPath $targetLedger).Hash}
        if($result.isError -or $before -cne $after -or [IO.File]::Exists($targetLedger+'.lock')){throw 'CI recovery changed the evidence ledger'}
        $result.structuredContent.packet.pending_ci
    }
    $absent=Read-CiPacket
    if($absent.outcome -cne 'unknown' -or $absent.source -cne 'unavailable'){throw 'Launcher CI leaked across worktrees'}
    $row.status='queued'
    $row.conclusion=$null
    Write-CiLedger $targetLedger @($row)
    $pending=Read-CiPacket
    if($pending.commit -cne $bound.head -or $pending.run_id -cne '42' -or $pending.attempt -ne 2 -or
       $pending.outcome -cne 'pending' -or $pending.source -cne 'local_receipt'){throw 'Exact CI attempt was not recovered'}
    $row.status='completed'
    $row.conclusion='failure'
    Write-CiLedger $targetLedger @($row)
    $failed=Read-CiPacket
    if($failed.outcome -cne 'failed' -or $failed.source -cne 'local_receipt'){throw 'MCP and continuation disagree on terminal failure'}
    $row.attempt=1
    $row.conclusion='success'
    Write-CiLedger $targetLedger @($row)
    $other=Read-CiPacket
    if($other.attempt -ne 2 -or $other.outcome -cne 'unknown' -or $other.source -cne 'unavailable'){throw 'Other CI attempt was substituted'}
    'PASS: native stdio recovery distinguishes worktree, exact CI attempt, terminal failure and unavailable observations.'

    Set-Content -LiteralPath (Join-Path $b 'AGENTS.md') 'operator draft'
    Reject { Resolve-DevTarget $a @{cwd=$b;branch='launcher'} }
    Reject { Resolve-DevTarget $a @{cwd=$c;branch='milestone'} }
    Reject { Resolve-DevTarget $a @{cwd=$b;branch='milestone';historical_head=$initial} }
    Set-Content -LiteralPath (Join-Path $a 'remote.txt') 'one change'
    GitOk $a @('add','remote.txt')
    GitOk $a @('-c','user.name=Fixture','-c','user.email=fixture@example.invalid','commit','-qm','remote')
    $remote=Get-DevGit $a @('rev-parse','HEAD')
    GitOk $a @('update-ref','refs/remotes/origin/milestone',$remote)
    if((Get-DevRemote $b 'milestone' $initial $false).status -ne 'behind'){throw 'Expected behind'}
    if((Get-DevRemote $a 'milestone' $remote $false).status -ne 'current'){throw 'Expected current'}
    GitOk $b @('add','AGENTS.md')
    GitOk $b @('-c','user.name=Fixture','-c','user.email=fixture@example.invalid','commit','-qm','local')
    $local=Get-DevGit $b @('rev-parse','HEAD')
    if((Get-DevRemote $b 'milestone' $local $false).status -ne 'diverged'){throw 'Expected divergence'}
    GitOk $a @('update-ref','refs/remotes/origin/milestone',$initial)
    if((Get-DevRemote $b 'milestone' $local $false).status -ne 'ahead'){throw 'Expected ahead'}
    Set-Content -LiteralPath (Join-Path $b 'AGENTS.md') 'unsaved work'
    $changed=Resolve-DevTarget $a @{cwd=$b;branch='milestone'}
    $manifest=Join-Path $a 'plugins/reflexcore/.codex-plugin'
    [void][IO.Directory]::CreateDirectory($manifest)
    [IO.File]::WriteAllText((Join-Path $manifest 'plugin.json'),'{"version":"999.0.0"}')
    [void][IO.Directory]::CreateDirectory((Join-Path $a 'tools'))
    $pinDir=Join-Path $changed.private 'reflex-observer'
    [void][IO.Directory]::CreateDirectory($pinDir)
    [IO.File]::WriteAllText((Join-Path $pinDir 'active-v2'),'fixture')
    # origin/milestone exists, but this fixture has no origin URL. An
    # explicit online preflight must not lose local evidence or fall back
    # silently to a stale remote-tracking ref.
    $snapshot=& {
        function Invoke-DevRemoteGit { throw 'Unexpected transport for a missing origin' }
        Get-DevPreflight -Target $changed -Launcher $a -Runtime $a
    }
    if($snapshot.remote.status -cne 'unknown' -or $snapshot.remote.revision -or
       $snapshot.runtime_head -cne $remote -or $snapshot.instructions['AGENTS.md'] -ine (Get-FileHash -LiteralPath (Join-Path $b 'AGENTS.md')).Hash){
        throw 'Missing remote discarded the local preflight or claimed remote freshness'
    }
    # A copied runtime inside another checkout cannot claim its parent's HEAD.
    $package=[IO.Directory]::CreateDirectory((Join-Path $a 'installed')).FullName
    [IO.File]::WriteAllText((Join-Path $package 'SOURCE-REVISION.txt'),$remote)
    $packaged=Get-DevPreflight -Target $changed -Launcher $a -Runtime $package
    if($packaged.runtime_head -or !$packaged.dirty -or $packaged.cwd_key -cne $snapshot.cwd_key){
        throw 'Package identity contaminated developer preflight'
    }
    if(!$snapshot.dirty -or $snapshot.plugin_state -cne 'stale_or_unavailable'){throw 'Dirty or stale plugin state lost'}
    if((Get-Content -LiteralPath (Join-Path $b 'AGENTS.md') -Raw).Trim() -cne 'unsaved work'){throw 'Operator work changed'}
    'PASS: same HEAD isolation, rejected branches and roots, current/behind/diverged/ahead, preserved dirty files.'
}finally{
    $env:CODEX_HOME=$oldCodex
    $owned=[IO.Path]::GetFullPath($base)
    if([IO.Path]::GetDirectoryName($owned) -eq [IO.Path]::GetTempPath().TrimEnd('\') -and [IO.Path]::GetFileName($owned) -match '^reflex-guard-[a-f0-9]{32}$'){
        Remove-Item -LiteralPath $owned -Recurse -Force
    }
}

& (Join-Path $PSScriptRoot 'Test-DevGuardShallow.ps1')
& (Join-Path $PSScriptRoot 'Test-DevProvenance.ps1')
& (Join-Path $PSScriptRoot 'Test-RuntimeBuildBinding.ps1')

# Exercise the same observer through the optional usage boundary in two isolated projects.
& (Join-Path $PSScriptRoot 'Test-BridgeUsage.ps1') -Observer $Observer

# Exercise the common writer and continuation with synthetic transport.
& (Join-Path $PSScriptRoot 'Test-DevCiEvidence.ps1')
