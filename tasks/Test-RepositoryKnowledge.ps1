#Requires -Version 5.1
param([ValidateSet('debug','release')][string]$Configuration='release')
$ErrorActionPreference='Stop'
$repo=Split-Path $PSScriptRoot -Parent
# One oversized route rejects the whole catalogue. The small generated
# directory below cannot catch a broken key list in the shipping source.
$catalogue=Get-Content -LiteralPath (Join-Path $repo 'docs/engineering-knowledge.json') -Raw -Encoding UTF8|ConvertFrom-Json
foreach($route in $catalogue.routes){
    if(@($route.keys).Count -gt 24){throw "Too many lookup keys for $($route.topic)"}
}
$exe=(Resolve-Path (Join-Path $repo "target/$Configuration/reflex-observer.exe")).Path
. (Join-Path $repo 'tools/ReflexCore-DevGuard.ps1')
$fixture=Join-Path ([IO.Path]::GetTempPath()) ('reflex-durable-'+[guid]::NewGuid().ToString('N'))
$up=Join-Path $fixture 'remote'
$local=Join-Path $fixture 'clone'
[void][IO.Directory]::CreateDirectory($up)
function GitOk([string[]]$parameters){$r=& git @parameters;if($LASTEXITCODE){throw 'Git fixture failed'};$r}
function Commit([string]$root,[string]$message){
    GitOk @('-C',$root,'add','.')|Out-Null
    GitOk @('-C',$root,'-c','user.name=Fixture','-c','user.email=fixture@example.invalid','commit','-qm',$message)|Out-Null
}
function Require($ok,$message){if(!$ok){throw $message}}
function Recall {
    Push-Location $local
    try {$raw=& $exe recall policy bridge;if($LASTEXITCODE){throw 'Observer failed'};$raw|ConvertFrom-Json}
    finally{Pop-Location}
}
try{
    GitOk @('-C',$up,'init','-q','-b','milestone')|Out-Null
    [void][IO.Directory]::CreateDirectory((Join-Path $up 'docs'))
    [IO.File]::WriteAllText((Join-Path $up 'docs/CODEX-INTEGRATION.md'),'Recovery is independent of the current runtime.')
    Commit $up 'decision source'
    $base=GitOk @('-C',$up,'rev-parse','HEAD')
    $record=@{id='original-decision-01';component='bridge';topic='policy';kind='decision';statement='Pin the observer';rationale='Recovery survives failed runtime builds.';
       reference='docs/CODEX-INTEGRATION.md';commit=$base;dependencies=@('docs/CODEX-INTEGRATION.md');created='2026-11-28';validated='2026-11-28'}
    [IO.File]::WriteAllText((Join-Path $up 'docs/engineering-knowledge.json'),(@{schema=1;records=@($record)}|ConvertTo-Json -Depth 5))
    Commit $up 'durable record'
    GitOk @('clone','-q','--no-local',$up,$local)|Out-Null
    $head=GitOk @('-C',$local,'rev-parse','HEAD')
    $tracking=GitOk @('-C',$local,'rev-parse','refs/remotes/origin/milestone')
    $time=[Diagnostics.Stopwatch]::StartNew()
    $packet=Recall
    $cold=$time.ElapsedMilliseconds
    Require ($packet.knowledge[0].status -ceq 'active' -and $packet.knowledge[0].commit -ceq $base) 'Fresh clone did not recover original rationale'
    Push-Location $local
    try {
        $sample=& $exe find auto bridge original-decision-01 | ConvertFrom-Json
        Require (!$LASTEXITCODE -and $sample.knowledge[0].id -ceq 'original-decision-01') 'Legacy catalogue lost exact ID lookup'
    } finally {Pop-Location}
    $index=Join-Path $local '.git/reflex-knowledge-index-v1.sqlite'
    Remove-Item -LiteralPath $index
    Require ((Recall).knowledge[0].rationale -ceq $record.rationale) 'Deleted index did not rebuild'
    $time.Restart()
    $null=Recall
    $warm=$time.ElapsedMilliseconds
    [IO.File]::WriteAllText((Join-Path $up 'docs/CODEX-INTEGRATION.md'),'New contract')
    Commit $up 'advance only the remote'
    $remote=GitOk @('-C',$up,'rev-parse','HEAD')
    [IO.File]::WriteAllText((Join-Path $local 'docs/CODEX-INTEGRATION.md'),'Uncommitted operator draft.')
    Require ((Recall).knowledge[0].status -ceq 'stale') 'Changed dependency remained active'
    $fetch=Get-DevAncestry $local 'milestone' $head $remote ([Uri]::new($up).AbsoluteUri)
    Require ($fetch.fetched -and $fetch.status -ceq 'behind' -and $fetch.introduced[0] -ceq $remote -and $fetch.affected_components -contains 'contracts') 'Unknown remote object did not reconcile'
    Require ((GitOk @('-C',$local,'rev-parse','HEAD')) -ceq $head) 'Fetch changed checkout HEAD'
    Require ((GitOk @('-C',$local,'rev-parse','refs/remotes/origin/milestone')) -ceq $tracking) 'Fetch changed a tracking ref'
    Require ([IO.File]::ReadAllText((Join-Path $local 'docs/CODEX-INTEGRATION.md')) -ceq 'Uncommitted operator draft.') 'Fetch overwrote dirty file'
    [pscustomobject]@{result='pass';cold_ms=$cold;warm_ms=$warm;bytes=[Text.Encoding]::UTF8.GetByteCount(($packet|ConvertTo-Json -Depth 9 -Compress));index_bytes=(Get-Item -LiteralPath $index).Length}|ConvertTo-Json -Compress
# A fresh process must route a bounded query to the committed shard in this clone.
    $shards=Join-Path $local 'docs/knowledge'
    [void][IO.Directory]::CreateDirectory($shards)
    $catalog=Join-Path $local 'docs/engineering-knowledge.json'
    $part=Join-Path $shards 'bridge-01.json'
    $later=$record.Clone()
    $later.id='policy-02'
    $later.supersedes='original-decision-01'
    $latest=$record.Clone()
    $latest.id='policy-03'
    $history=$record.Clone()
    $history.id='qualification-01'
    $history.topic='qualification'
    $history.kind='experiment'
    $history.commit=$head
    $history.tested_commit=$base
    $uncertain=$history.Clone()
    $uncertain.id='qualification-02'
    $uncertain.tested_commit='0123456789abcdef0123456789abcdef01234567'
    $competing=$history.Clone()
    $competing.id='conflicting-key-01'
    $competing.topic='key-collision'
    [IO.File]::WriteAllText($part,(@{schema=1;records=@($record,$later,$latest,$history,$uncertain,$competing)}|ConvertTo-Json -Depth 6))
    $directory=@{schema=2;routes=@(
        @{component='bridge';topic='policy';shard='bridge-01';keys=@('artifact.verify_saved_text','docs/CODEX-INTEGRATION.md','recovery');record_ids=@('original-decision-01','policy-02','policy-03')},
        @{component='bridge';topic='qualification';shard='bridge-01';keys=@('historical experiment');record_ids=@('qualification-01','qualification-02')},
        @{component='bridge';topic='key-collision';shard='bridge-01';keys=@('original-decision-01');record_ids=@('conflicting-key-01')}
    )}
    [IO.File]::WriteAllText($catalog,($directory|ConvertTo-Json -Depth 6))
    GitOk @('-C',$local,'add','docs/knowledge','docs/engineering-knowledge.json')|Out-Null
    GitOk @('-C',$local,'-c','user.name=Fixture','-c','user.email=fixture@example.invalid','commit','-qm','route by capability')|Out-Null
    Push-Location $local
    try {
        foreach($term in 'artifact.verify_saved_text','docs/CODEX-INTEGRATION.md','recovery','policy') {
            $sample=& $exe find auto bridge $term|ConvertFrom-Json
            Require (!$LASTEXITCODE -and $sample.knowledge.Count -eq 1 -and $sample.knowledge[0].id -ceq 'policy-03' -and $sample.knowledge[0].status -ceq 'stale') 'Scoped search lost its newest record or dirty dependency'
        }
        $sample=& $exe find auto bridge bridge | ConvertFrom-Json
        Require (!$LASTEXITCODE -and $sample.knowledge.Count -eq 2) 'Discovery changed its two-topic limit'
        $byTopic=Recall
        Require ($byTopic.knowledge.Count -eq 2 -and $byTopic.knowledge.id -notcontains 'original-decision-01') 'Topic tail changed its two-record limit'
        $exact=& $exe find auto bridge original-decision-01 | ConvertFrom-Json
        Require (!$LASTEXITCODE -and $exact.knowledge.Count -eq 1 -and $exact.knowledge[0].id -ceq 'original-decision-01' -and $exact.knowledge[0].status -ceq 'superseded') 'Exact ID lost to recency or a competing key'
        $historical=& $exe recall qualification-01 bridge | ConvertFrom-Json
        Require (!$LASTEXITCODE -and $historical.knowledge[0].status -ceq 'historical' -and $historical.knowledge[0].commit -ceq $head -and $historical.knowledge[0].tested_commit -ceq $base) 'Report and tested provenance were conflated'
        $sample=& $exe find auto bridge qualification-02 | ConvertFrom-Json
        Require (!$LASTEXITCODE -and $sample.knowledge[0].status -ceq 'uncertain') 'Unknown tested revision was accepted'
        Remove-Item -LiteralPath $index
        $rebuilt=& $exe find auto bridge original-decision-01 | ConvertFrom-Json
        Require (!$LASTEXITCODE -and ($rebuilt.knowledge | ConvertTo-Json -Depth 9 -Compress) -ceq ($exact.knowledge | ConvertTo-Json -Depth 9 -Compress)) 'Exact ID changed after index rebuild'
        foreach($scope in 'universal','mcp'){
            $sample=& $exe find auto $scope recovery|ConvertFrom-Json
            Require (!$LASTEXITCODE -and !$sample.knowledge.Count) 'A different component supplied knowledge'
        }
        $sample=& $exe find auto bridge unrelated|ConvertFrom-Json
        Require (!$LASTEXITCODE -and !$sample.knowledge.Count) 'Unrelated query exposed records'
        # Run the production directory through the shipped reader on a named
        # fixture branch. This also covers CI checkouts with detached HEAD.
        Copy-Item -LiteralPath (Join-Path $repo 'docs/engineering-knowledge.json') -Destination $catalog -Force
        foreach($group in ($catalogue.routes | Group-Object shard)){
            $leaf=$group.Name + '.json'
            Require ($leaf -cmatch '^[a-z0-9_-]+\.json$') 'Invalid knowledge filename'
            Copy-Item -LiteralPath (Join-Path $repo "docs/knowledge/$leaf") -Destination (Join-Path $shards $leaf) -Force
        }
        Commit $local 'load checked-in knowledge'
        foreach($group in ($catalogue.routes | Group-Object shard)){
            $route=$group.Group[0]
            $id=$route.record_ids[0]
            $sample=& $exe find auto $route.component $id | ConvertFrom-Json
            Require (!$LASTEXITCODE -and $sample.knowledge.Count -eq 1 -and $sample.knowledge[0].id -ceq $id) "Unreadable knowledge shard $($group.Name)"
        }
        # This fixture has the directory but none of the original evidence commits.
        foreach($id in 'neural-intent-export-agreement-02','smollm2-sanity-negative-01'){
            $sample=& $exe find auto universal $id | ConvertFrom-Json
            Require (!$LASTEXITCODE -and $sample.knowledge.Count -eq 1 -and $sample.knowledge[0].id -ceq $id -and $sample.knowledge[0].status -ceq 'uncertain') "Unbound result $id"
        }
        $sample=& $exe find auto universal 'src/world/visual/field_slots.rs' | ConvertFrom-Json
        Require (!$LASTEXITCODE -and $sample.knowledge[0].id -ceq 'scout-meter-timing-01') 'Scout source did not resolve to the timing contract'
    } finally {Pop-Location}
}finally{
    $owned=[IO.Path]::GetFullPath($fixture)
    if([IO.Path]::GetDirectoryName($owned) -eq [IO.Path]::GetTempPath().TrimEnd('\') -and [IO.Path]::GetFileName($owned) -match '^reflex-durable-[a-f0-9]{32}$'){Remove-Item -LiteralPath $owned -Recurse -Force}
}
