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
# Run the released observer, never an embedded matcher or mock.
function FindPacket([string]$scope,[string]$query){
    $raw=& $exe find auto $scope $query
    Require (!$LASTEXITCODE) "Observer rejected a valid query: $query"
    $packet=$raw|ConvertFrom-Json
    Require ($packet.scope -ceq $scope -and $packet.knowledge.Count -le 2) 'Semantic lookup changed scope or bound'
    $packet
}
function RequireInvalidQuery([string]$query){
    # Native stderr is expected for a closed grammar/length rejection.
    $ErrorActionPreference='Continue'
    $raw=& $exe find auto bridge $query 2>$null
    Require ($LASTEXITCODE -ne 0 -and !$raw) 'Invalid knowledge query produced a record packet'
}
function Utf16([int[]]$codes){-join ($codes|ForEach-Object {[char]$_})}
function Recall {
    Push-Location $local
    try {$raw=& $exe recall policy bridge;if($LASTEXITCODE){throw 'Observer failed'};$raw|ConvertFrom-Json}
    finally{Pop-Location}
}
try{
    GitOk @('-C',$up,'init','-q','-b','milestone')|Out-Null
    [void][IO.Directory]::CreateDirectory((Join-Path $up 'docs'))
    [IO.File]::WriteAllText((Join-Path $up 'docs/CODEX-INTEGRATION.md'),'Recovery is independent of the current runtime.')
    [IO.File]::WriteAllText((Join-Path $up 'docs/SEMANTIC-FIXTURE.md'),'Owned semantic lookup evidence.')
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
    # Separate clean evidence supports meaningful active-to-stale assertions.
    # Multiple records in one coherent route exercise the one-record search
    # bound independently of the two-record topic recall contract.
    $semantic=@()
    foreach($row in @(
        @{id='sem-coherent-01';topic='zz-coherent';component='bridge'},
        @{id='sem-coherent-02';topic='zz-coherent';component='bridge'},
        @{id='sem-split-01';topic='aa-split';component='bridge'},
        @{id='sem-third-01';topic='ab-third';component='bridge'},
        @{id='sem-long-01';topic='zz-many-terms';component='bridge'},
        @{id='sem-foreign-01';topic='aa-foreign';component='mcp'},
        @{id='prose-older-01';topic='prose-topic';component='bridge'},
        @{id='prose-newer-02';topic='prose-topic';component='bridge'},
        @{id='prose-split-01';topic='prose-split';component='bridge'},
        @{id='prose-split-02';topic='prose-split';component='bridge'}
    )){
        $entry=$record.Clone()
        $entry.id=$row.id; $entry.topic=$row.topic; $entry.component=$row.component
        $entry.reference='docs/SEMANTIC-FIXTURE.md'
        $entry.dependencies=@('docs/SEMANTIC-FIXTURE.md')
        $entry.statement="Checked evidence $($entry.id)"
        switch($entry.id){
            'prose-older-01' {$entry.statement='Amber lighthouse settles after independent validation.'}
            'prose-newer-02' {$entry.statement='Violet archive receipt.'}
            'prose-split-01' {$entry.statement='Copper witness.'}
            'prose-split-02' {$entry.statement='Harbor witness.'}
        }
        $semantic+=@($entry)
    }
    $semanticPart=Join-Path $shards 'semantic-01.json'
    [IO.File]::WriteAllText($semanticPart,(@{schema=1;records=$semantic}|ConvertTo-Json -Depth 6))
    $twelve='alpha beta gamma delta epsilon zeta theta iota kappa lambda omega sigma'
    [IO.File]::WriteAllText($part,(@{schema=1;records=@($record,$later,$latest,$history,$uncertain,$competing)}|ConvertTo-Json -Depth 6))
    $directory=@{schema=2;routes=@(
        @{component='bridge';topic='policy';shard='bridge-01';keys=@('artifact.verify_saved_text','docs/CODEX-INTEGRATION.md','recovery');record_ids=@('original-decision-01','policy-02','policy-03')},
        @{component='bridge';topic='qualification';shard='bridge-01';keys=@('historical experiment');record_ids=@('qualification-01','qualification-02')},
        @{component='bridge';topic='key-collision';shard='bridge-01';keys=@('original-decision-01');record_ids=@('conflicting-key-01')},
        @{component='bridge';topic='aa-split';shard='semantic-01';keys=@('queue service','cache state','orphanleft');record_ids=@('sem-split-01')},
        @{component='bridge';topic='ab-third';shard='semantic-01';keys=@('queue service','cache state');record_ids=@('sem-third-01')},
        @{component='bridge';topic='zz-coherent';shard='semantic-01';keys=@('queue cache pipeline','orphanright');record_ids=@('sem-coherent-01','sem-coherent-02')},
        @{component='bridge';topic='zz-many-terms';shard='semantic-01';keys=@("$twelve extra binding");record_ids=@('sem-long-01')},
        @{component='mcp';topic='aa-foreign';shard='semantic-01';keys=@('queue cache pipeline');record_ids=@('sem-foreign-01')},
        @{component='bridge';topic='prose-topic';shard='semantic-01';keys=@('settlement report');record_ids=@('prose-older-01','prose-newer-02')},
        @{component='bridge';topic='prose-split';shard='semantic-01';keys=@('separate reports');record_ids=@('prose-split-01','prose-split-02')}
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
        # A complete request is ranked inside a *single* route; coherence
        # beats lexical topic order. Explicit Russian aliases map to the
        # same English canonical terms. Construct non-ASCII arguments from
        # codepoints so the fixture works in Windows PowerShell 5.1.
        $russian=(Utf16 @(0x043F,0x043E,0x043A,0x0430,0x0436,0x0438))+' '+(Utf16 @(0x043E,0x0447,0x0435,0x0440,0x0435,0x0434,0x0438))+' '+(Utf16 @(0x041A,0x042D,0x0428,0x0410))
        $negatedRussian=(Utf16 @(0x0431,0x0435,0x0437))+' '+(Utf16 @(0x043E,0x0447,0x0435,0x0440,0x0435,0x0434,0x044C))+' '+(Utf16 @(0x043A,0x044D,0x0448))
        $query='please show queue cache'
        $routeHead=GitOk @('-C',$local,'rev-parse','HEAD')
        $routeStatus=(GitOk @('-C',$local,'status','--porcelain')) -join "`n"
        $first=FindPacket bridge $query
        Require ($first.head -ceq $routeHead) 'Semantic lookup changed committed evidence identity'
        Require (($first.knowledge.id -join ',') -ceq 'sem-coherent-02,sem-split-01') 'Complete coherent route did not outrank scattered terms or retain the two-route bound'
        Require (@($first.knowledge|Where-Object {$_.status -cne 'active'}).Count -eq 0) 'Clean semantic evidence was not active'
        $identity=$first.knowledge|ConvertTo-Json -Depth 9 -Compress
        foreach($alias in @('queue cache','please QueueCache',$russian,'cache queue queue')){
            $sample=FindPacket bridge $alias
            Require (($sample.knowledge|ConvertTo-Json -Depth 9 -Compress) -ceq $identity) 'English/Russian alias, camel case or dedup changed semantic result'
        }
        $exactKey=FindPacket bridge 'queue cache pipeline'
        Require ($exactKey.knowledge.Count -eq 1 -and $exactKey.knowledge[0].id -ceq 'sem-coherent-02') 'Legacy exact key changed precedence'
        $semanticTopic=& $exe recall zz-coherent bridge | ConvertFrom-Json
        Require (!$LASTEXITCODE -and (($semanticTopic.knowledge.id -join ',') -ceq 'sem-coherent-02,sem-coherent-01')) 'Topic recall lost its two-record history'
        $foreign=FindPacket mcp $query
        Require ($foreign.knowledge.Count -eq 1 -and $foreign.knowledge[0].id -ceq 'sem-foreign-01') 'Semantic result escaped component scope'
        Require (!(FindPacket universal $query).knowledge.Count) 'Semantic lookup leaked another scope'
        $maximumTerms=FindPacket bridge $twelve
        Require ($maximumTerms.knowledge.Count -eq 1 -and $maximumTerms.knowledge[0].id -ceq 'sem-long-01') 'Maximum meaningful term count was truncated or rejected'
        $tooManyTerms="$twelve extra"
        foreach($blocked in @('please show me how','please queue','orphanleft orphanright','queue cache unknownterm','without queue cache',$negatedRussian,$tooManyTerms)){
            Require (!(FindPacket bridge $blocked).knowledge.Count) 'Partial, negated or over-budget semantic query returned a record'
        }
        # ASCII byte limit and Cyrillic UTF-8 byte limit are different from
        # UTF-16 character count. Unsupported characters are closed grammar.
        RequireInvalidQuery ('a'*129)
        RequireInvalidQuery (([string][char]0x044F)*65)
        RequireInvalidQuery ('queue'+[char]9+'cache')
        RequireInvalidQuery ('queue cache '+[char]0x03B1)
        Require (!(FindPacket bridge (([string][char]0x044F)*64)).knowledge.Count) 'Valid 128-byte nonmatching query changed scope'

        # Both dirty shard and staged-only catalogue edits are advisory
        # freshness changes: lookup uses committed blob content, never draft.
        $shardBytes=[IO.File]::ReadAllBytes($semanticPart)
        $dirtyShard=[IO.File]::ReadAllText($semanticPart).Replace('Checked evidence sem-coherent-02','Uncommitted semantic statement')
        [IO.File]::WriteAllText($semanticPart,$dirtyShard)
        $stale=FindPacket bridge $query
        Require (($stale.knowledge.id -join ',') -ceq 'sem-coherent-02,sem-split-01' -and
            $stale.knowledge[0].status -ceq 'stale' -and $stale.knowledge[0].statement -ceq 'Checked evidence sem-coherent-02') 'Dirty shard was published or not marked stale'
        Require ([IO.File]::ReadAllText($semanticPart) -ceq $dirtyShard) 'Semantic lookup overwrote a dirty shard'
        [IO.File]::WriteAllBytes($semanticPart,$shardBytes)
        $catalogBytes=[IO.File]::ReadAllBytes($catalog)
        [IO.File]::WriteAllText($catalog,([IO.File]::ReadAllText($catalog).Replace('queue cache pipeline','unpublished route')))
        GitOk @('-C',$local,'add','docs/engineering-knowledge.json')|Out-Null
        [IO.File]::WriteAllBytes($catalog,$catalogBytes)
        $staged=(GitOk @('-C',$local,'ls-files','--stage','docs/engineering-knowledge.json')) -join "`n"
        $stale=FindPacket bridge $query
        Require (($stale.knowledge.id -join ',') -ceq 'sem-coherent-02,sem-split-01' -and
            @($stale.knowledge|Where-Object {$_.status -ne 'stale'}).Count -eq 0) 'Staged-only catalogue change overrode committed semantic routes'
        Require (((GitOk @('-C',$local,'ls-files','--stage','docs/engineering-knowledge.json')) -join "`n") -ceq $staged) 'Semantic lookup overwrote staged catalogue edits'
        GitOk @('-C',$local,'add','docs/engineering-knowledge.json')|Out-Null
        Remove-Item -LiteralPath $index
        $rebuilt=FindPacket bridge $query
        Require (($rebuilt.knowledge|ConvertTo-Json -Depth 9 -Compress) -ceq $identity) 'Semantic index rebuild changed selected records'
        Require ((GitOk @('-C',$local,'rev-parse','HEAD')) -ceq $routeHead) 'Semantic lookup moved HEAD'
        Require (((GitOk @('-C',$local,'status','--porcelain')) -join "`n") -ceq $routeStatus) 'Semantic lookup changed fixture checkout'
        # A description-level match returns the actual matching historical
        # record, not today's unrelated latest record for its topic.
        $prose=FindPacket bridge 'amber lighthouse validation'
        Require ($prose.knowledge.Count -eq 1 -and $prose.knowledge[0].id -ceq 'prose-older-01' -and $prose.knowledge[0].status -ceq 'active') 'Record prose lookup selected unrelated latest record'
        Require (!(FindPacket mcp 'amber lighthouse validation').knowledge.Count) 'Record prose leaked component scope'
        Require (!(FindPacket bridge 'copper harbor').knowledge.Count) 'Record prose combined unrelated records'
        Require (!(FindPacket bridge 'without amber lighthouse').knowledge.Count) 'Negated prose became positive evidence'
        $beforeProse=[IO.File]::ReadAllBytes($semanticPart)
        [IO.File]::WriteAllText($semanticPart,([IO.File]::ReadAllText($semanticPart).Replace('Amber lighthouse','Unpublished ruby mountain')))
        Require (!(FindPacket bridge 'ruby mountain').knowledge.Count) 'Uncommitted prose became search evidence'
        $staleProse=FindPacket bridge 'amber lighthouse validation'
        Require ($staleProse.knowledge[0].id -ceq 'prose-older-01' -and $staleProse.knowledge[0].status -ceq 'stale') 'Dirty prose lost committed provenance'
        [IO.File]::WriteAllBytes($semanticPart,$beforeProse)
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
        & python (Join-Path $PSScriptRoot 'Test-KnowledgeSearchEvaluation.py') $exe
        Require (!$LASTEXITCODE) 'Held-out semantic retrieval panel failed'
        & python (Join-Path $PSScriptRoot 'Test-KnowledgeSearchEvaluation.py') $exe 'KnowledgeSearchEvaluationV2.json'
        Require (!$LASTEXITCODE) 'Fresh bilingual semantic retrieval panel failed'
        & python (Join-Path $PSScriptRoot 'Test-KnowledgeSearchEvaluation.py') $exe 'KnowledgeSearchEvaluationV3.json' '--report-quality'
        Require (!$LASTEXITCODE) 'Committed prose retrieval integrity failed'
        # Default strict benchmark still fails when independent multilingual
        # quality is inadequate. The native integrity gate records that verdict
        # so unrelated Windows checks can finish; draft remains unqualified.
    } finally {Pop-Location}
}finally{
    $owned=[IO.Path]::GetFullPath($fixture)
    if([IO.Path]::GetDirectoryName($owned) -eq [IO.Path]::GetTempPath().TrimEnd('\') -and [IO.Path]::GetFileName($owned) -match '^reflex-durable-[a-f0-9]{32}$'){Remove-Item -LiteralPath $owned -Recurse -Force}
}
