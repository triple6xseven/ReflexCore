#Requires -Version 5.1
$ErrorActionPreference='Stop'
$OutputEncoding=[Text.UTF8Encoding]::new($false)
$repo=(Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$root=Join-Path ([IO.Path]::GetTempPath()) ('reflex-resume-'+[guid]::NewGuid().ToString('N'))
[void][IO.Directory]::CreateDirectory($root)
Push-Location $root
function RunObserver([string[]]$Arguments){(& ./tools/Invoke-DevObserver.ps1 -ObserverArgs $Arguments)|ConvertFrom-Json}
function Fire($event,$tool,$inputData){
    @{cwd=$root;session_id='original';hook_event_name=$event;tool_name=$tool;tool_input=$inputData}|ConvertTo-Json -Compress | powershell.exe -NoProfile -ExecutionPolicy Bypass -File tools/Record-DevHook.ps1 -Worktree $root
}
function Resume([hashtable]$options=@{},[string]$tool='get_development_context') {
    $OutputEncoding=New-Object Text.UTF8Encoding($false)
    $arguments=@{}
    if($tool -ceq 'get_development_context'){$arguments=@{cwd=$root;branch=(& git rev-parse --abbrev-ref HEAD)}}
    foreach($key in $options.Keys){$arguments[$key]=$options[$key]}
    $messages=@('{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}','{"jsonrpc":"2.0","method":"notifications/initialized"}',(@{jsonrpc='2.0';id=2;method='tools/call';params=@{name=$tool;arguments=$arguments}}|ConvertTo-Json -Depth 6 -Compress))
    # Exercise the stdio child with an isolated module search path like a desktop host.
    $savedModulePath=$env:PSModulePath
    try {
        $env:PSModulePath=$root
        $lines=$messages|powershell.exe -NoProfile -ExecutionPolicy Bypass -File tools/ReflexCore-Mcp.ps1 -DeveloperTools
    } finally {$env:PSModulePath=$savedModulePath}
    if($lines.Count -ne 2){throw 'Unexpected MCP transport'}
    ($lines[-1]|ConvertFrom-Json).result
}
try {
    git init -q
    foreach($dir in 'src','tools','data/settings','.git/reflex-observer'){[void][IO.Directory]::CreateDirectory((Join-Path $root $dir))}
    foreach($name in 'Record-DevHook.ps1','ReflexCore-DevGuard.ps1','ReflexCore-DevCi.ps1','Invoke-DevObserver.ps1','ReflexCore-Mcp.ps1','ReflexCore-Mcp.cs','ReflexCore-Queue.cs','ReflexCore-McpLab.cs','ReflexCore-OracleObservationProtocol.cs'){
        Copy-Item -LiteralPath (Join-Path $repo "tools/$name") -Destination tools
    }
    Set-Content src/main.rs 'fn main() {}'
    git add src/main.rs
    git -c user.name=Fixture -c user.email=fixture@example.invalid commit -qm seed
    $exe=Join-Path $repo 'target/release/reflex-observer.exe'
    $hash=(Get-FileHash $exe).Hash
    Copy-Item -LiteralPath $exe -Destination ".git/reflex-observer/$hash.exe"
    [IO.File]::WriteAllText((Join-Path $root '.git/reflex-observer/active-v2'),$hash)
    $null=RunObserver @('declare','original','bridge','Test interrupted recovery','Inspect the changed entry point')
    $commit = git rev-parse HEAD
    $null = RunObserver @('pending-ci','original','bridge',$commit,'123456789')
    Fire PreToolUse apply_patch @{}
    Add-Content src/main.rs '// fixture mutation'
    Fire PostToolUse apply_patch @{}
    Fire PreToolUse Bash @{command='cargo test --locked'}
    if(!(Resume).isError){throw 'Disabled integration exposed recovery'}
    [IO.File]::WriteAllText((Join-Path $root 'data/settings/mcp.enabled'),'')
    $timer=[Diagnostics.Stopwatch]::StartNew()
    $packet=(Resume).structuredContent.packet
    $timer.Stop()
    if($packet.declared.next -ne 'Inspect the changed entry point' -or $packet.changed_inputs_since_declaration -notcontains 'src/main.rs' -or $packet.recent_events_newest_first[0] -ne 'test-started' -or $packet.effect -ne 'unknown'){throw 'Missing interrupted state'}
    if($packet.pending_ci.commit -cne $commit -or $packet.pending_ci.run_id -cne '123456789' -or $packet.pending_ci.outcome -cne 'unknown'){
        throw 'Pending CI was lost or interpreted as a completed operation'
    }
    $bytes=[Text.Encoding]::UTF8.GetByteCount(($packet|ConvertTo-Json -Depth 5 -Compress))
    if($bytes -gt 4096){throw 'Recovery exceeds budget'}
    "PASS: cold MCP recovery in $($timer.ElapsedMilliseconds) ms, $bytes UTF-8 packet bytes, no development target present."
    if($packet.release_build -ne 'unknown'){throw 'Unbuilt target received release evidence'}
    $null=RunObserver @('record','original','bridge','build-started','call-a')
    $null=RunObserver @('record','original','bridge','build-started','call-b')
    $null=RunObserver @('record','original','bridge','build-returned','call-b')
    $null=RunObserver @('record','original','bridge','build-returned','call-b')
    $active=(Resume).structuredContent.packet
    if($active.unresolved_operation_classes -notcontains 'build' -or @($active.recent_events_newest_first|Where-Object {$_ -eq 'build-returned'}).Count -ne 1){throw 'Concurrent or duplicate tool delivery misclassified'}
    Fire PreCompact '' @{}
    Fire Interrupt '' @{}
    Set-Content src/AGENTS.md 'Synthetic nested instruction'
    $after=(Resume).structuredContent.packet
    if($after.changed_inputs_since_declaration -notcontains 'src/AGENTS.md' -or $after.unresolved_operation_classes -notcontains 'test' -or $after.last_observed_return -ne 'build-returned'){throw 'Interruption lost the pending operation or changed instructions'}
    $null=RunObserver @('record','original','bridge','usage-limit')
    $null=RunObserver @('declare','another','bridge','Concurrent task','Keep separate')
    if((Resume).structuredContent.packet.checkpoint -ne 'ambiguous'){throw 'Ambiguous task selected'}

    $catalog=[ordered]@{schema=1;records=@(@{
        id='fixture-report-01';component='universal';topic='fixture-report';kind='experiment'
        statement='Observed a synthetic interruption';rationale='The effect remains unknown'
        reference='src/main.rs';commit=$commit;dependencies=@('src/main.rs');created='2026-12-01';validated='2026-12-01'
    })}
    [void][IO.Directory]::CreateDirectory((Join-Path $root 'docs'))
    [IO.File]::WriteAllText((Join-Path $root 'docs/engineering-knowledge.json'),($catalog|ConvertTo-Json -Depth 8))
    git add docs
    git -c user.name=Fixture -c user.email=fixture@example.invalid commit -qm catalogue
    $observer=Join-Path $root ".git/reflex-observer/$hash.exe"
    function SaveTask($id,$fields){
        $fields|ConvertTo-Json -Depth 8 -Compress | & $observer task-save auto universal $id | ConvertFrom-Json
        if($LASTEXITCODE){throw 'Task update failed'}
    }
    $task=@{version=0;status='active';objective='Resume the fixture experiment';criteria='Inspect the terminal record';last_verified='Synthetic verification completed';next='Read the saved receipt';required=@('fixture-report-01','missing-id');campaign='intent-repair-v2';pending=@{id='fit-1';operation='Check the interrupted run'}}
    $task.dependencies=@('src/main.rs','docs/engineering-knowledge.json')
    $archived=$task.Clone()
    $archived.status='completed'
    $archived.pending=$null
    $null=SaveTask 'task-a' $archived
    $archived.version=1
    $archived.status='archived'
    if((SaveTask 'task-a' $archived).version -ne 2){throw 'Completed task did not archive'}
    if((SaveTask 'task-b' $task).version -ne 1){throw 'Missing task version'}
    if((SaveTask 'task-b' $task).state -ne 'version_conflict'){throw 'Stale writer overwrote task'}
    New-Item -ItemType Directory -Force src/neural_runtime | Out-Null
    Set-Content src/neural_runtime/new_source.rs '// relevant added input'
    Set-Content outside.txt 'observe only as out-of-scope'
    $previousLocal=$env:LOCALAPPDATA
    try {
        $env:LOCALAPPDATA=Join-Path $root 'empty-local'
        $active=(Resume @{component='universal';session='new-session'}).structuredContent.packet
        $retained=(Resume @{component='universal';task_id='task-a'}).structuredContent.packet
        if($retained.task.status -ne 'archived'){throw 'Archived task not retained through exact lookup'}
        if($active.task.id -ne 'task-b' -or $active.task.pending.id -ne 'fit-1' -or $active.task.budget.status -ne 'unknown' -or
            $active.task.required_evidence.included[0].id -ne 'fixture-report-01' -or $active.task.required_evidence.unavailable[0].id -ne 'missing-id' -or
            $active.changed_inputs_since_declaration -notcontains 'src/neural_runtime/new_source.rs' -or
            !$active.changes_outside_scope){throw 'Structured recovery lost required state'}
        $same=(Resume @{component='universal';session='new-session';known_revision=$active.context_revision}).structuredContent.packet
        if($same.state -ne 'unchanged' -or $same.task.next -ne $task.next){throw 'Known revision erased the task'}
        $combined=(Resume @{component='universal';task_id='task-b';memory_query='fixture-report-01'}).structuredContent.packet
        if($combined.task.id -ne 'task-b' -or $combined.knowledge[0].id -ne 'fixture-report-01' -or $combined.release_build -ne 'unknown'){
            throw 'Knowledge lookup displaced task or build evidence'
        }
        foreach($source in 'startup','resume','compact','clear','fork'){
            $payload=@{cwd=$root;hook_event_name='SessionStart';source=$source;session_id='new-session'}
            $hook=$payload|ConvertTo-Json -Compress | & $observer session-start $root | ConvertFrom-Json
            if($LASTEXITCODE -ne 0 -or $hook.hookSpecificOutput.hookEventName -ne 'SessionStart' -or $hook.hookSpecificOutput.additionalContext -notmatch 'task-b'){
                throw "Missing native context for $source"
            }
        }
        $firstPage=(Resume @{component='universal';task_id='task-b';detail_cursor=$active.evidence_cursor}).structuredContent.packet
        $secondPage=(Resume @{component='universal';task_id='task-b';detail_cursor=$firstPage.next_cursor}).structuredContent.packet
        if($firstPage.state -ne 'detail' -or $firstPage.evidence.id -ne 'fixture-report-01' -or
            $firstPage.evidence.commit -cne $commit -or $secondPage.evidence.id -ne 'missing-id' -or
            $firstPage.snapshot -ne $secondPage.snapshot){throw 'Evidence pages changed snapshot or failed provenance'}
        $exactOnly=(Resume @{component='universal';recovery_mode='lookup';memory_query='fixture-report-01'}).structuredContent.packet
        if($exactOnly.task -or $exactOnly.knowledge[0].id -ne 'fixture-report-01'){throw 'Lookup-only compatibility failed'}
        git add src/neural_runtime/new_source.rs
        git mv src/neural_runtime/new_source.rs src/neural_runtime/renamed.rs
        $newPacket=(Resume @{component='universal';task_id='task-b'}).structuredContent.packet
        if($newPacket.snapshot -eq $active.snapshot -or $newPacket.changed_inputs_since_declaration -notcontains 'src/neural_runtime/renamed.rs'){
            throw 'Rename did not invalidate the observation'
        }
        $stalePage=(Resume @{component='universal';task_id='task-b';detail_cursor=$active.evidence_cursor}).structuredContent.packet
        if($stalePage.state -ne 'stale_or_invalid_cursor' -or $stalePage.evidence){throw 'Replayed cursor accepted a new source revision'}
        git rm -f src/neural_runtime/renamed.rs | Out-Null
        if($LASTEXITCODE){throw 'Could not remove the scoped fixture input'}
        $ledger=Join-Path $env:LOCALAPPDATA 'ReflexCore/neural-runtime/campaign-v2.sqlite'
        [void][IO.Directory]::CreateDirectory((Split-Path $ledger -Parent))
        $seedLedger=@'
import sqlite3, sys
with sqlite3.connect(sys.argv[1]) as db:
    db.execute("CREATE TABLE attempt(id INTEGER PRIMARY KEY, campaign TEXT, status TEXT, seconds INTEGER, generations INTEGER, updates INTEGER, microbatches INTEGER)")
    db.execute("INSERT INTO attempt VALUES(1, 'intent-repair-v2', 'ended', 3, 1, 0, 0)")
    db.execute("INSERT INTO attempt VALUES(2, 'intent-repair-v2', 'unknown', 7, 0, 1, 2)")
'@
        $seedFile=Join-Path $root 'seed-ledger.py'
        [IO.File]::WriteAllText($seedFile,$seedLedger)
        & python $seedFile $ledger
        if($LASTEXITCODE){throw 'Ledger fixture could not be seeded'}
        $ledgerBefore=(Get-FileHash -LiteralPath $ledger).Hash
        $readback=(Resume @{component='universal';task_id='task-b'}).structuredContent.packet.task.budget
        if($readback.status -ne 'observed' -or $readback.charged_seconds -ne 10 -or
            $readback.pending[0] -ne 2 -or $readback.pending[1] -ne 'unknown' -or
            (Get-FileHash -LiteralPath $ledger).Hash -cne $ledgerBefore){throw 'Budget recovery changed or misclassified the ledger'}
        $long=$task.Clone()
        $long.version=1
        $long.last_verified='Recovered the durable receipt'
        $long.pending=$null
        $long.objective='"'*180
        $long.criteria='\'*180
        $long.next='x'*180
        $long.required=@(0..5 | ForEach-Object {('case-' + $_) + ('x'*57)})
        if((SaveTask 'task-b' $long).version -ne 2){throw 'Could not save maximum-size checkpoint'}
        $limited=(Resume @{component='universal';task_id='task-b'}).structuredContent.packet
        if($limited.task.id -ne 'task-b' -or $limited.task.required_evidence.unavailable.Count -ne 6 -or
            !$limited.details_omitted){throw 'Size pressure erased the task or hid omitted details'}
        $raceFile=Join-Path $root 'race-task.py'
        [IO.File]::WriteAllText($raceFile,@'
import json, subprocess, sys
payload = json.dumps(dict(version=2, status="active", objective="Recovery fixture",
    criteria="Preserve the accepted version", last_verified="Receipt inspected", next="Inspect final state")).encode("utf-8-sig")
args = [sys.argv[1], "task-save", "auto", "universal", "task-b"]
first = subprocess.Popen(args, stdin=subprocess.PIPE, stdout=subprocess.PIPE)
second = subprocess.Popen(args, stdin=subprocess.PIPE, stdout=subprocess.PIPE)
for process in (first, second):
    process.stdin.write(payload)
    process.stdin.close()
states = sorted(json.load(process.stdout)["state"] for process in (first, second))
assert all(process.wait(timeout=15) == 0 for process in (first, second)), states
assert states == ["saved", "version_conflict"], states
import os
cwd = os.getcwd()
event = json.dumps(dict(cwd=cwd, hook_event_name="SessionStart", source="compact", session_id="new-session"))
hook = json.loads(subprocess.check_output([sys.argv[1], "session-start", cwd], input=event.encode("utf-8-sig")))
assert "task-b" in hook["hookSpecificOutput"]["additionalContext"]
'@)
        & python $raceFile $observer
        if($LASTEXITCODE){throw 'Parallel writers did not elect exactly one checkpoint version'}
    } finally { $env:LOCALAPPDATA=$previousLocal }
    'PASS: task recovery, dependency coverage, concurrent writer refusal, combined knowledge and native SessionStart.'
    [IO.File]::WriteAllText((Join-Path $root '.git/reflex-observer/active-v2'),'invalid')
    if(!(Resume).isError){throw 'Unknown observer executed'}
    # Evidence is an exact committed UTF-8 field witness, independent of the
    # rebuildable search index. All mutations below stay in this disposable repo.
    [IO.File]::WriteAllText((Join-Path $root '.git/reflex-observer/active-v2'),$hash)
    $previousEncoding=[Console]::OutputEncoding
    try {
        [Console]::OutputEncoding=[Text.UTF8Encoding]::new($false)
        function EvidenceHash([string]$literal){
            $sha=[Security.Cryptography.SHA256]::Create()
            try{[BitConverter]::ToString($sha.ComputeHash([Text.Encoding]::UTF8.GetBytes($literal))).Replace('-','').ToLowerInvariant()}
            finally{$sha.Dispose()}
        }
        function NativeEvidence([string[]]$Arguments,[switch]$Reject){
            $ErrorActionPreference='Continue' # Expected native failures use exit code, not stderr text.
            $raw=& $observer @Arguments 2>$null
            $exit=$LASTEXITCODE
            if($Reject){
                if($exit -eq 0 -or $raw){throw 'Rejected evidence emitted a successful witness or stdout'}
                return
            }
            if($exit -ne 0 -or @($raw).Count -ne 1){throw 'Native evidence packet unavailable'}
            $raw|ConvertFrom-Json
        }
        function RequireEvidenceEnvelope($packet,[string]$scope,[string]$head){
            if($packet.schema -ne 1 -or $packet.scope -cne $scope -or $packet.head -cne $head -or
                $packet.branch -cne $witnessBranch -or $packet.tree -cnotmatch '^[a-f0-9]{64}$' -or
                !$packet.PSObject.Properties['evidence']){throw 'Wrong evidence envelope or worktree binding'}
        }
        function RequireEvidence($packet,$expected){
            RequireEvidenceEnvelope $packet $expected.scope $expected.source_revision
            if($null -eq $packet.evidence){throw 'Exact field witness missing'}
            foreach($key in $expected.Keys){
                if(!$packet.evidence.PSObject.Properties[$key] -or $packet.evidence.$key -cne $expected[$key]){
                    throw "Evidence field $key does not match the independently expected value"
                }
            }
        }
        function RequireNoEvidence($packet,[string]$scope,[string]$head){
            RequireEvidenceEnvelope $packet $scope $head
            if($null -ne $packet.evidence){throw 'Absent exact ID resolved to a different evidence record'}
        }
        $witnessBranch=git rev-parse --abbrev-ref HEAD
        $legacyHead=git rev-parse HEAD
        $legacyBlob=git rev-parse 'HEAD:docs/engineering-knowledge.json'
        $legacyLiteral=$catalog.records[0].statement
        $legacyExpected=@{scope='universal';record_id='fixture-report-01';topic='fixture-report';field='statement';offset=0
            text=$legacyLiteral;length=[Text.Encoding]::UTF8.GetByteCount($legacyLiteral);sha256=(EvidenceHash $legacyLiteral)
            source_revision=$legacyHead;record_commit=$commit;source='src/main.rs';status='historical';catalogue_blob=$legacyBlob;record_blob=$legacyBlob}
        $index=Join-Path $root '.git/reflex-knowledge-index-v1.sqlite'
        # A corrupt private cache must neither supply nor prevent committed evidence.
        [IO.File]::WriteAllText($index,'disposable invalid search index')
        $indexBefore=(Get-FileHash -LiteralPath $index).Hash
        $indexWrite=(Get-Item -LiteralPath $index).LastWriteTimeUtc
        $legacy=NativeEvidence @('evidence','auto','universal','fixture-report-01','statement')
        RequireEvidence $legacy $legacyExpected
        RequireNoEvidence (NativeEvidence @('evidence','auto','universal','fixture-report','statement')) 'universal' $legacyHead

        [IO.File]::WriteAllText((Join-Path $root 'docs/witness-source.txt'),'Owned fixture source')
        git add docs/witness-source.txt
        git -c user.name=Fixture -c user.email=fixture@example.invalid commit -qm witness-source
        if($LASTEXITCODE){throw 'Could not commit witness source'}
        $witnessCommit=git rev-parse HEAD
        # Escape source characters with code points so Windows PowerShell 5.1 can
        # load this script through any ANSI codepage. Preserve quotes, slash and spaces.
        $literal='  UTF-8 "'+[char]0x0416+'" '+[char]0x03a9+' '+[char]::ConvertFromUtf32(0x1f642)+' \ literal  '
        $record=@{schema=1;records=@(@{id='fixture-witness-01';component='universal';topic='fixture-witness';kind='contract'
            statement='Exact ASCII field.';rationale=$literal;reference='docs/witness-source.txt';commit=$witnessCommit
            dependencies=@('docs/witness-source.txt');created='2026-12-01';validated='2026-12-01'})}
        $sibling=$record.records[0].Clone()
        $sibling.id='fixture-witness-02';$sibling.statement='Different sibling field.'
        $record.records+=@($sibling)
        $shards=Join-Path $root 'docs/knowledge'
        [void][IO.Directory]::CreateDirectory($shards)
        $part=Join-Path $shards 'fixture-01.json'
        [IO.File]::WriteAllText($part,($record|ConvertTo-Json -Depth 8))
        $directory=@{schema=2;routes=@(@{component='universal';topic='fixture-witness';shard='fixture-01';keys=@('fixture-alias');record_ids=@('fixture-witness-01','fixture-witness-02')})}
        [IO.File]::WriteAllText((Join-Path $root 'docs/engineering-knowledge.json'),($directory|ConvertTo-Json -Depth 8))
        git add docs/engineering-knowledge.json docs/knowledge/fixture-01.json
        git -c user.name=Fixture -c user.email=fixture@example.invalid commit -qm witness-catalogue
        if($LASTEXITCODE){throw 'Could not commit witness directory'}
        $witnessHead=git rev-parse HEAD
        $rootBlob=git rev-parse 'HEAD:docs/engineering-knowledge.json'
        $recordBlob=git rev-parse 'HEAD:docs/knowledge/fixture-01.json'
        $expected=@{scope='universal';record_id='fixture-witness-01';topic='fixture-witness';field='rationale';offset=0
            text=$literal;length=[Text.Encoding]::UTF8.GetByteCount($literal);sha256=(EvidenceHash $literal)
            source_revision=$witnessHead;record_commit=$witnessCommit;source='docs/witness-source.txt';status='active';catalogue_blob=$rootBlob;record_blob=$recordBlob}
        $call=@('evidence','auto','universal','fixture-witness-01','rationale',$expected.sha256)
        $exact=NativeEvidence $call
        RequireEvidence $exact $expected
        if($exact.tree -cne $legacy.tree){throw 'Catalogue change altered the private worktree identity'}
        $ascii=$expected.Clone();$ascii.field='statement';$ascii.text=$record.records[0].statement
        $ascii.length=[Text.Encoding]::UTF8.GetByteCount($ascii.text);$ascii.sha256=EvidenceHash $ascii.text
        RequireEvidence (NativeEvidence @('evidence','auto','universal','fixture-witness-01','statement')) $ascii
        NativeEvidence @('evidence','auto','universal','fixture-witness-01','rationale',('0'*64)) -Reject
        NativeEvidence @('evidence','auto','universal','fixture-witness-01','rationale',$expected.sha256.ToUpperInvariant()) -Reject
        NativeEvidence @('evidence','auto','universal','fixture-witness-01','Statement') -Reject
        foreach($missing in 'missing-id','fixture-witness','fixture-alias'){
            RequireNoEvidence (NativeEvidence @('evidence','auto','universal',$missing,'statement')) 'universal' $witnessHead
        }
        RequireNoEvidence (NativeEvidence @('evidence','auto','bridge','fixture-witness-01','statement')) 'bridge' $witnessHead

        $options=@{component='universal';recovery_mode='lookup';memory_evidence_id='fixture-witness-01';memory_evidence_field='rationale';memory_evidence_sha256=$expected.sha256}
        $response=Resume $options
        if($response.isError){throw 'MCP rejected a valid exact field witness'}
        $mcp=$response.structuredContent.packet
        RequireEvidence $mcp $expected
        if($mcp.binding.tree -cne $exact.tree -or $mcp.binding.head -cne $witnessHead -or
            $mcp.binding.branch -cne $witnessBranch -or $mcp.binding.historical -or $mcp.task -or $mcp.knowledge){throw 'MCP replaced or broadened the exact binding'}
        $only=$options.Clone();$only.Remove('memory_evidence_sha256');$only.memory_evidence_field='statement'
        RequireEvidence (Resume $only).structuredContent.packet $ascii
        $foreign=$only.Clone();$foreign.component='mcp'
        RequireNoEvidence (Resume $foreign).structuredContent.packet 'mcp' $witnessHead
        foreach($missingId in 'fixture-witness','missing-id'){
            $missing=$only.Clone();$missing.memory_evidence_id=$missingId
            RequireNoEvidence (Resume $missing).structuredContent.packet 'universal' $witnessHead
        }
        foreach($bad in @(
            @{memory_evidence_sha256=('0'*64)},@{memory_evidence_sha256=$expected.sha256.ToUpperInvariant()},
            @{memory_evidence_field='topic'},@{memory_topic='fixture-witness'},
            @{memory_query='fixture-witness-01'},@{recovery_mode='context'},@{task_id='task-b'},
            @{known_revision=('1'*64)},@{preflight='yes'},@{branch='wrong-branch'},
            @{session='wrong-session'},@{historical_head=$witnessHead})){
            $invalid=$options.Clone();foreach($key in $bad.Keys){$invalid[$key]=$bad[$key]}
            $refused=Resume $invalid
            if(!$refused.isError -or $refused.structuredContent){throw "MCP accepted invalid evidence arguments: $($bad.Keys -join ',')"}
        }
        foreach($missingKey in 'memory_evidence_id','memory_evidence_field','recovery_mode'){
            $incomplete=$options.Clone();$incomplete.Remove($missingKey)
            $refused=Resume $incomplete
            if(!$refused.isError -or $refused.structuredContent){throw "MCP accepted evidence without $missingKey"}
        }
        # The new Oracle observation route must reject literal memory arguments
        # at the common boundary, before any Studio pipe or ticket lookup.
        $crossed=Resume @{ticket=('a'*32);memory_evidence_id='fixture-witness-01'} 'get_window_observation'
        if(!$crossed.isError -or $crossed.structuredContent -or
            $crossed.content[0].text -cne 'Exact memory evidence is only available in development context.'){
            throw 'Oracle observation accepted or misrouted memory evidence'
        }
        'PASS: literal evidence arguments rejected before Oracle observation routing.'
        # Dirty source is not the committed witness. A hash pin never upgrades its status.
        $record.records[0].rationale='Uncommitted replacement text'
        [IO.File]::WriteAllText($part,($record|ConvertTo-Json -Depth 8))
        $partBefore=(Get-FileHash -LiteralPath $part).Hash
        $expected.status='stale'
        RequireEvidence (NativeEvidence $call) $expected
        RequireEvidence (Resume $options).structuredContent.packet $expected
        if((Get-FileHash -LiteralPath $part).Hash -cne $partBefore -or (git rev-parse HEAD) -cne $witnessHead -or
            (Get-FileHash -LiteralPath $index).Hash -cne $indexBefore -or (Get-Item -LiteralPath $index).LastWriteTimeUtc -ne $indexWrite){
            throw 'Evidence lookup changed the checkout or search cache'
        }
        'PASS: exact committed UTF-8 evidence, scope, field digest, dirty catalogue and cache independence through native observer and MCP.'

        # Header-only discovery is a separate, bounded committed lookup. Build
        # both legacy and sharded catalogues in the same disposable fixture.
        # IDs deliberately differ in sort order from their topics and insertion.
        $groups=[ordered]@{
            'catalogue-alpha'=@('fixture-z-01','fixture-z-02','fixture-z-03')
            'catalogue-mid'=@('fixture-m-01','fixture-m-02','fixture-m-03')
            'catalogue-zulu'=@('fixture-a-01','fixture-a-02')
            'fixture-witness'=@('fixture-witness-01','fixture-witness-02','fixture-witness-03')
        }
        $catalogueRows=@{};$orderedIds=@()
        foreach($topic in $groups.Keys){
            foreach($id in $groups[$topic]){
                $item=$record.records[0].Clone()
                $item.id=$id;$item.topic=$topic;$item.statement="Statement $id";$item.rationale="Rationale $id"
                if($id -ceq 'fixture-witness-01'){$item.statement=$ascii.text;$item.rationale=$literal}
                if($id -ceq 'fixture-z-01'){$item.kind='experiment'}
                $catalogueRows[$id]=$item;$orderedIds+=@($id)
            }
        }
        $foreignRow=$catalogueRows['fixture-z-01'].Clone()
        $foreignRow.id='foreign-catalogue-01';$foreignRow.component='bridge';$foreignRow.statement='Foreign scope text.'
        $catalogueRows[$foreignRow.id]=$foreignRow
        $allRows=@($foreignRow)
        for($i=$orderedIds.Count-1;$i -ge 0;$i--){$allRows+=@($catalogueRows[$orderedIds[$i]])}
        $firstIds=@($orderedIds[0..7]);$secondIds=@($orderedIds[8..10]);$cursor=$firstIds[-1]
        $cataloguePath=Join-Path $root 'docs/engineering-knowledge.json'
        [IO.File]::WriteAllText($cataloguePath,(@{schema=1;records=$allRows}|ConvertTo-Json -Depth 8))
        git add -- docs/engineering-knowledge.json
        git -c user.name=Fixture -c user.email=fixture@example.invalid commit -qm discovery-legacy
        if($LASTEXITCODE){throw 'Could not commit legacy catalogue fixture'}
        $listLegacyHead=git rev-parse HEAD
        $listLegacyBlob=git rev-parse 'HEAD:docs/engineering-knowledge.json'
        function RequireCataloguePage($packet,[string]$scope,[string]$head,$blob,[string]$prefix,[string[]]$ids,$next,[switch]$Mcp,[switch]$Key){
            $outer=@('schema','tree','scope','branch','head','catalogue')
            if($Mcp){$outer+=@('binding')}
            if($null -eq $packet -or @($packet.PSObject.Properties).Count -ne $outer.Count -or
                @($packet.PSObject.Properties.Name|Where-Object {$_ -cnotin $outer}).Count -ne 0 -or
                $packet.schema -ne 1 -or $packet.scope -cne $scope -or $packet.head -cne $head -or
                $packet.branch -cne $witnessBranch -or $packet.tree -cne $legacy.tree){throw 'Catalogue returned wrong envelope or worktree'}
            if($Mcp -and ($packet.binding.tree -cne $packet.tree -or $packet.binding.head -cne $head -or
                $packet.binding.branch -cne $witnessBranch -or $packet.binding.historical)){throw 'MCP catalogue lost named worktree binding'}
            $payload=$packet.catalogue;$selector=if($Key){'key'}else{'prefix'}
            $keys=@('catalogue_blob',$selector,'records','next_after')
            if($null -eq $payload -or @($payload.PSObject.Properties).Count -ne $keys.Count -or
                @($payload.PSObject.Properties.Name|Where-Object {$_ -cnotin $keys}).Count -ne 0 -or
                $payload.$selector -isnot [string] -or ![string]::Equals($payload.$selector,$prefix,[StringComparison]::Ordinal) -or
                $payload.records -isnot [array] -or $payload.records.Count -gt 8){
                throw 'Invalid catalogue page shape or bounds'
            }
            if(($null -eq $blob -and $null -ne $payload.catalogue_blob) -or
                ($null -ne $blob -and $payload.catalogue_blob -cne $blob) -or
                ($null -eq $next -and $null -ne $payload.next_after) -or
                ($null -ne $next -and $payload.next_after -cne $next)){throw 'Catalogue lost committed blob or continuation identity'}
            if($payload.records.Count -ne @($ids).Count -or
                (@($payload.records|ForEach-Object {$_.record_id}) -join '|') -cne (@($ids) -join '|')){
                throw 'Catalogue lost exact topic/ID ordering, scope or page boundaries'
            }
            $rowKeys=@('record_id','topic','kind','statement_sha256','rationale_sha256')
            foreach($row in $payload.records){
                $original=$catalogueRows[$row.record_id]
                if($null -eq $original -or @($row.PSObject.Properties).Count -ne $rowKeys.Count -or
                    @($row.PSObject.Properties.Name|Where-Object {$_ -cnotin $rowKeys}).Count -ne 0 -or
                    $original.component -cne $scope -or $row.topic -cne $original.topic -or $row.kind -cne $original.kind -or
                    $row.statement_sha256 -cne (EvidenceHash $original.statement) -or
                    $row.rationale_sha256 -cne (EvidenceHash $original.rationale)){
                    throw 'Catalogue emitted non-header fields, foreign data or wrong committed field digests'
                }
            }
        }
        $listOptions=@{component='universal';session='auto';recovery_mode='lookup';memory_catalogue_prefix='-'}
        $listLegacy=NativeEvidence @('catalogue','auto','universal','-')
        RequireCataloguePage $listLegacy 'universal' $listLegacyHead $listLegacyBlob '-' $firstIds $cursor
        RequireCataloguePage (NativeEvidence @('catalogue','auto','universal','-',$cursor,$listLegacyHead)) 'universal' $listLegacyHead $listLegacyBlob '-' $secondIds $null
        RequireCataloguePage (NativeEvidence @('catalogue','auto','universal','catalogue-')) 'universal' $listLegacyHead $listLegacyBlob 'catalogue-' $firstIds $null
        RequireCataloguePage (NativeEvidence @('catalogue','auto','bridge','catalogue-zulu')) 'bridge' $listLegacyHead $listLegacyBlob 'catalogue-zulu' @() $null
        RequireCataloguePage (Resume $listOptions).structuredContent.packet 'universal' $listLegacyHead $listLegacyBlob '-' $firstIds $cursor -Mcp

        # Legacy schema has no admitted aliases. A key is neither a topic nor
        # an exact record ID; even a known legacy topic returns no key matches.
        $sharedKey='Shared Fixture Alias';$boundaryKey='K'*128;$paddedKey=' padded alias '
        $keyOptions=@{component='universal';session='auto';recovery_mode='lookup';memory_catalogue_key=$sharedKey}
        RequireCataloguePage (NativeEvidence @('catalogue-key','auto','universal',$sharedKey)) 'universal' $listLegacyHead $listLegacyBlob $sharedKey @() $null -Key
        RequireCataloguePage (NativeEvidence @('catalogue-key','auto','universal','catalogue-alpha')) 'universal' $listLegacyHead $listLegacyBlob 'catalogue-alpha' @() $null -Key
        RequireCataloguePage (Resume $keyOptions).structuredContent.packet 'universal' $listLegacyHead $listLegacyBlob $sharedKey @() $null -Mcp -Key
        NativeEvidence @('catalogue-key','auto','universal',$sharedKey,$cursor,$listLegacyHead) -Reject

        # The four allowed universal shards use independently reversed records
        # and directory routes. Alpha also holds an admitted foreign-scope row.
        $dirRoutes=@();$newPaths=@();$topicKeys=@($groups.Keys)
        for($i=$topicKeys.Count-1;$i -ge 0;$i--){
            $topic=$topicKeys[$i];$groupIds=@($groups[$topic]);$shard='discovery-'+$topic
            $reverseIds=@();$shardRows=@()
            for($j=$groupIds.Count-1;$j -ge 0;$j--){
                $reverseIds+=@($groupIds[$j]);$shardRows+=@($catalogueRows[$groupIds[$j]])
            }
            if($topic -ceq 'catalogue-alpha'){$shardRows+=@($foreignRow)}
            $relative="docs/knowledge/$shard.json";$newPaths+=@($relative)
            [IO.File]::WriteAllText((Join-Path $root $relative),(@{schema=1;records=$shardRows}|ConvertTo-Json -Depth 8))
            $aliases=@("alias-$topic",$sharedKey.ToLowerInvariant())
            switch -CaseSensitive ($topic){
                'catalogue-alpha' {$aliases+=@($sharedKey.ToUpperInvariant(),$boundaryKey)}
                'catalogue-mid' {$aliases+=@('docs/registered-alias.md')}
                'catalogue-zulu' {$aliases+=@($paddedKey)}
                'fixture-witness' {$aliases+=@('q')}
            }
            $dirRoutes+=@(@{component='universal';topic=$topic;shard=$shard;keys=$aliases;record_ids=$reverseIds})
        }
        $dirRoutes+=@(@{component='bridge';topic='catalogue-alpha';shard='discovery-catalogue-alpha';keys=@('foreign-alias',$sharedKey);record_ids=@($foreignRow.id)})
        [IO.File]::WriteAllText($cataloguePath,(@{schema=2;routes=$dirRoutes}|ConvertTo-Json -Depth 8))
        git add -- docs/engineering-knowledge.json @newPaths
        git -c user.name=Fixture -c user.email=fixture@example.invalid commit -qm discovery-sharded
        if($LASTEXITCODE){throw 'Could not commit sharded catalogue fixture'}
        $listHead=git rev-parse HEAD
        $listBlob=git rev-parse 'HEAD:docs/engineering-knowledge.json'
        $listRecordBlob=git rev-parse 'HEAD:docs/knowledge/discovery-fixture-witness.json'
        $listPart=Join-Path $root 'docs/knowledge/discovery-fixture-witness.json'
        $page1=NativeEvidence @('catalogue','auto','universal','-')
        $page2=NativeEvidence @('catalogue','auto','universal','-',$cursor,$listHead)
        RequireCataloguePage $page1 'universal' $listHead $listBlob '-' $firstIds $cursor
        RequireCataloguePage $page2 'universal' $listHead $listBlob '-' $secondIds $null
        RequireCataloguePage (NativeEvidence @('catalogue','auto','universal','catalogue-')) 'universal' $listHead $listBlob 'catalogue-' $firstIds $null
        RequireCataloguePage (NativeEvidence @('catalogue','auto','universal','catalogue-a')) 'universal' $listHead $listBlob 'catalogue-a' ($groups['catalogue-alpha']) $null
        RequireCataloguePage (NativeEvidence @('catalogue','auto','bridge','catalogue-alpha')) 'bridge' $listHead $listBlob 'catalogue-alpha' @($foreignRow.id) $null
        RequireCataloguePage (NativeEvidence @('catalogue','auto','mcp','-')) 'mcp' $listHead $listBlob '-' @() $null
        foreach($prefix in 'Catalogue-','alias-catalogue-alpha','fixture-z-01'){
            RequireCataloguePage (NativeEvidence @('catalogue','auto','universal',$prefix)) 'universal' $listHead $listBlob $prefix @() $null
        }
        NativeEvidence @('catalogue','auto','universal','-',$cursor,$listLegacyHead) -Reject
        NativeEvidence @('catalogue','auto','universal','-',$cursor,('0'*40)) -Reject
        NativeEvidence @('catalogue','auto','universal','-',$cursor) -Reject
        NativeEvidence @('catalogue','auto','universal','-','foreign-catalogue-01',$listHead) -Reject
        NativeEvidence @('catalogue','auto','universal','-',$secondIds[-1],$listHead) -Reject
        NativeEvidence @('catalogue','auto','universal','catalogue-a',$cursor,$listHead) -Reject
        NativeEvidence @('catalogue','auto','universal','catalogue-',$cursor,$listHead) -Reject
        NativeEvidence @('catalogue','original','universal','-') -Reject
        NativeEvidence @('catalogue','auto','universal','../docs') -Reject

        $mcpList=Resume $listOptions
        if($mcpList.isError){throw 'MCP rejected valid catalogue lookup'}
        RequireCataloguePage $mcpList.structuredContent.packet 'universal' $listHead $listBlob '-' $firstIds $cursor -Mcp
        $autoDefault=$listOptions.Clone();$autoDefault.Remove('session')
        RequireCataloguePage (Resume $autoDefault).structuredContent.packet 'universal' $listHead $listBlob '-' $firstIds $cursor -Mcp
        $listNext=$listOptions.Clone();$listNext.memory_catalogue_after=$cursor;$listNext.memory_catalogue_head=$listHead
        RequireCataloguePage (Resume $listNext).structuredContent.packet 'universal' $listHead $listBlob '-' $secondIds $null -Mcp
        $filtered=$listOptions.Clone();$filtered.memory_catalogue_prefix='catalogue-'
        RequireCataloguePage (Resume $filtered).structuredContent.packet 'universal' $listHead $listBlob 'catalogue-' $firstIds $null -Mcp
        $foreignList=$listOptions.Clone();$foreignList.component='bridge';$foreignList.memory_catalogue_prefix='catalogue-zulu'
        RequireCataloguePage (Resume $foreignList).structuredContent.packet 'bridge' $listHead $listBlob 'catalogue-zulu' @() $null -Mcp
        foreach($bad in @(
            @{memory_catalogue_after=$cursor},@{memory_catalogue_head=$listHead},
            @{memory_catalogue_after=$cursor;memory_catalogue_head=$listLegacyHead},
            @{memory_catalogue_after='foreign-catalogue-01';memory_catalogue_head=$listHead},
            @{memory_catalogue_after=$secondIds[-1];memory_catalogue_head=$listHead},
            @{memory_catalogue_prefix='catalogue-a';memory_catalogue_after=$cursor;memory_catalogue_head=$listHead},
            @{memory_catalogue_prefix='../docs'},@{memory_query='fixture-witness-01'},@{memory_topic='fixture-witness'},
            @{memory_evidence_id='fixture-witness-01';memory_evidence_field='statement'},@{task_id='task-b'},
            @{known_revision=('1'*64)},@{preflight='yes'},@{historical_head=$listHead},@{session='original'},
            @{recovery_mode='context'},@{branch='wrong-branch'})){
            $invalid=$listOptions.Clone();foreach($key in $bad.Keys){$invalid[$key]=$bad[$key]}
            $refused=Resume $invalid
            if(!$refused.isError -or $refused.structuredContent){throw "MCP accepted invalid catalogue arguments: $($bad.Keys -join ',')"}
        }
        foreach($missingKey in 'component','memory_catalogue_prefix','recovery_mode'){
            # Keep continuation fields for missing prefix so this remains a catalogue request.
            $invalid=$listNext.Clone();$invalid.Remove($missingKey)
            $refused=Resume $invalid
            if(!$refused.isError -or $refused.structuredContent){throw "MCP accepted catalogue lookup without $missingKey"}
        }
        foreach($tool in 'get_window_observation','get_checkpoint'){
            foreach($reserved in @(@{memory_catalogue_prefix='-'},@{Memory_Catalogue_Prefix='-'})){
                $crossed=Resume $reserved $tool
                if(!$crossed.isError -or $crossed.structuredContent -or
                    $crossed.content[0].text -cne 'Committed catalogue discovery is only available in development context.'){
                    throw "Catalogue argument escaped its common tool boundary: $tool"
                }
            }
        }
        # Exact alias may name several admitted routes. Duplicate case variants
        # on one route must not duplicate records; all 11 scoped rows paginate.
        $keyPage1=NativeEvidence @('catalogue-key','auto','universal',$sharedKey)
        $keyPage2=NativeEvidence @('catalogue-key','auto','universal',$sharedKey.ToUpperInvariant(),$cursor,$listHead)
        RequireCataloguePage $keyPage1 'universal' $listHead $listBlob $sharedKey $firstIds $cursor -Key
        RequireCataloguePage $keyPage2 'universal' $listHead $listBlob ($sharedKey.ToUpperInvariant()) $secondIds $null -Key
        RequireCataloguePage (NativeEvidence @('catalogue-key','auto','universal','ALIAS-CATALOGUE-ALPHA')) 'universal' $listHead $listBlob 'ALIAS-CATALOGUE-ALPHA' ($groups['catalogue-alpha']) $null -Key
        RequireCataloguePage (NativeEvidence @('catalogue-key','auto','bridge',$sharedKey)) 'bridge' $listHead $listBlob $sharedKey @($foreignRow.id) $null -Key
        RequireCataloguePage (NativeEvidence @('catalogue-key','auto','mcp',$sharedKey)) 'mcp' $listHead $listBlob $sharedKey @() $null -Key
        RequireCataloguePage (NativeEvidence @('catalogue-key','auto','universal','Q')) 'universal' $listHead $listBlob 'Q' ($groups['fixture-witness']) $null -Key
        RequireCataloguePage (NativeEvidence @('catalogue-key','auto','universal',$boundaryKey.ToLowerInvariant())) 'universal' $listHead $listBlob ($boundaryKey.ToLowerInvariant()) ($groups['catalogue-alpha']) $null -Key
        RequireCataloguePage (NativeEvidence @('catalogue-key','auto','universal','DOCS/REGISTERED-ALIAS.MD')) 'universal' $listHead $listBlob 'DOCS/REGISTERED-ALIAS.MD' ($groups['catalogue-mid']) $null -Key
        RequireCataloguePage (NativeEvidence @('catalogue-key','auto','universal',$paddedKey)) 'universal' $listHead $listBlob $paddedKey ($groups['catalogue-zulu']) $null -Key
        foreach($noKey in @('Shared','Fixture Alias','catalogue-alpha','fixture-z-01','docs/witness-source.txt','foreign-alias','-','padded alias',(" "+$sharedKey),($sharedKey+" "))){
            RequireCataloguePage (NativeEvidence @('catalogue-key','auto','universal',$noKey)) 'universal' $listHead $listBlob $noKey @() $null -Key
        }
        foreach($badKey in @('','   ',('x'*129),([string][char]0x0416),"tab`tkey","line`nkey",'bad:key')){
            NativeEvidence @('catalogue-key','auto','universal',$badKey) -Reject
        }
        NativeEvidence @('catalogue-key','original','universal',$sharedKey) -Reject
        NativeEvidence @('catalogue-key','auto','universal',$sharedKey,$cursor) -Reject
        NativeEvidence @('catalogue-key','auto','universal',$sharedKey,$cursor,$listLegacyHead) -Reject
        NativeEvidence @('catalogue-key','auto','universal',$sharedKey,$cursor,('0'*40)) -Reject
        NativeEvidence @('catalogue-key','auto','universal',$sharedKey,'foreign-catalogue-01',$listHead) -Reject
        NativeEvidence @('catalogue-key','auto','universal',$sharedKey,$secondIds[-1],$listHead) -Reject
        NativeEvidence @('catalogue-key','auto','universal','alias-catalogue-alpha',$cursor,$listHead) -Reject

        RequireCataloguePage (Resume $keyOptions).structuredContent.packet 'universal' $listHead $listBlob $sharedKey $firstIds $cursor -Mcp -Key
        $keyNext=$keyOptions.Clone();$keyNext.memory_catalogue_key=$sharedKey.ToUpperInvariant()
        $keyNext.memory_catalogue_after=$cursor;$keyNext.memory_catalogue_head=$listHead
        RequireCataloguePage (Resume $keyNext).structuredContent.packet 'universal' $listHead $listBlob ($sharedKey.ToUpperInvariant()) $secondIds $null -Mcp -Key
        $paddedOptions=$keyOptions.Clone();$paddedOptions.memory_catalogue_key=$paddedKey
        RequireCataloguePage (Resume $paddedOptions).structuredContent.packet 'universal' $listHead $listBlob $paddedKey ($groups['catalogue-zulu']) $null -Mcp -Key
        $boundaryOptions=$keyOptions.Clone();$boundaryOptions.memory_catalogue_key=$boundaryKey
        RequireCataloguePage (Resume $boundaryOptions).structuredContent.packet 'universal' $listHead $listBlob $boundaryKey ($groups['catalogue-alpha']) $null -Mcp -Key
        $foreignKeyOptions=$keyOptions.Clone();$foreignKeyOptions.component='bridge'
        RequireCataloguePage (Resume $foreignKeyOptions).structuredContent.packet 'bridge' $listHead $listBlob $sharedKey @($foreignRow.id) $null -Mcp -Key
        $emptyKeyOptions=$keyOptions.Clone();$emptyKeyOptions.memory_catalogue_key='padded alias'
        RequireCataloguePage (Resume $emptyKeyOptions).structuredContent.packet 'universal' $listHead $listBlob 'padded alias' @() $null -Mcp -Key
        foreach($bad in @(
            @{memory_catalogue_key=''},@{memory_catalogue_key='   '},@{memory_catalogue_key=('x'*129)},
            @{memory_catalogue_key=([string][char]0x0416)},@{memory_catalogue_key="tab`tkey"},@{memory_catalogue_key="line`nkey"},@{memory_catalogue_key='bad:key'},
            @{memory_catalogue_after=$cursor},@{memory_catalogue_head=$listHead},
            @{memory_catalogue_after=$cursor;memory_catalogue_head=$listLegacyHead},
            @{memory_catalogue_after='foreign-catalogue-01';memory_catalogue_head=$listHead},
            @{memory_catalogue_after=$secondIds[-1];memory_catalogue_head=$listHead},
            @{memory_catalogue_key='alias-catalogue-alpha';memory_catalogue_after=$cursor;memory_catalogue_head=$listHead},
            @{memory_catalogue_prefix='-'},@{memory_query='fixture-witness-01'},@{memory_topic='fixture-witness'},
            @{memory_evidence_id='fixture-witness-01';memory_evidence_field='statement'},@{historical_head=$listHead},
            @{session='original'},@{recovery_mode='context'})){
            $invalid=$keyOptions.Clone();foreach($name in $bad.Keys){$invalid[$name]=$bad[$name]}
            $refused=Resume $invalid
            if(!$refused.isError -or $refused.structuredContent -or
                ($bad.ContainsKey('memory_catalogue_prefix') -and
                $refused.content[0].text -cne 'Choose either committed catalogue topic prefix or exact alias key, not both.')){
                throw "MCP accepted or misclassified invalid catalogue key arguments: $($bad.Keys -join ',')"
            }
        }
        foreach($missingKey in 'component','memory_catalogue_key','recovery_mode'){
            $invalid=$keyNext.Clone();$invalid.Remove($missingKey)
            $refused=Resume $invalid
            if(!$refused.isError -or $refused.structuredContent){throw "MCP accepted catalogue key lookup without $missingKey"}
        }
        foreach($tool in 'get_window_observation','get_checkpoint'){
            foreach($reserved in @(@{memory_catalogue_key=$sharedKey},@{Memory_Catalogue_Key=$sharedKey})){
                $crossed=Resume $reserved $tool
                if(!$crossed.isError -or $crossed.structuredContent -or
                    $crossed.content[0].text -cne 'Committed catalogue discovery is only available in development context.'){
                    throw "Catalogue key argument escaped its common tool boundary: $tool"
                }
            }
        }
        $keyDiscovered=@($keyPage2.catalogue.records|Where-Object {$_.record_id -ceq 'fixture-witness-01'})
        if($keyDiscovered.Count -ne 1 -or $keyDiscovered[0].rationale_sha256 -cne $expected.sha256){throw 'Alias discovery changed the exact witness digest'}
        # A discovered digest pins the exact literal witness but gives no status.
        $discovered=@($page2.catalogue.records|Where-Object {$_.record_id -ceq 'fixture-witness-01'})
        if($discovered.Count -ne 1){throw 'Discovered exact record missing'}
        $listWitness=$expected.Clone();$listWitness.source_revision=$listHead;$listWitness.catalogue_blob=$listBlob
        $listWitness.record_blob=$listRecordBlob;$listWitness.status='active'
        $listWitnessOptions=$options.Clone();$listWitnessOptions.memory_evidence_sha256=$discovered[0].rationale_sha256
        RequireEvidence (Resume $listWitnessOptions).structuredContent.packet $listWitness
        # Dirty directory and selected shard are never read as committed bytes;
        # the same literal evidence remains digest-pinned but reports stale.
        [IO.File]::WriteAllText($cataloguePath,'unpublished directory draft')
        [IO.File]::WriteAllText($listPart,'unpublished shard draft')
        $directoryBefore=(Get-FileHash -LiteralPath $cataloguePath).Hash
        $shardBefore=(Get-FileHash -LiteralPath $listPart).Hash
        $listWitness.status='stale'
        RequireCataloguePage (Resume $listNext).structuredContent.packet 'universal' $listHead $listBlob '-' $secondIds $null -Mcp
        RequireEvidence (NativeEvidence @('evidence','auto','universal','fixture-witness-01','rationale',$discovered[0].rationale_sha256)) $listWitness
        RequireCataloguePage (Resume $keyNext).structuredContent.packet 'universal' $listHead $listBlob ($sharedKey.ToUpperInvariant()) $secondIds $null -Mcp -Key
        RequireEvidence (NativeEvidence @('evidence','auto','universal','fixture-witness-01','rationale',$keyDiscovered[0].rationale_sha256)) $listWitness
        if((git rev-parse HEAD) -cne $listHead -or (Get-FileHash -LiteralPath $cataloguePath).Hash -cne $directoryBefore -or
            (Get-FileHash -LiteralPath $listPart).Hash -cne $shardBefore -or (Get-FileHash -LiteralPath $index).Hash -cne $indexBefore -or
            (Get-Item -LiteralPath $index).LastWriteTimeUtc -ne $indexWrite){throw 'Catalogue lookup changed committed/dirty source or search cache'}
        # A committed absence has an empty initial page, never a continuation.
        # Remove only this disposable fixture's catalogue after checking dirty preservation.
        git rm -f -- docs/engineering-knowledge.json | Out-Null
        if($LASTEXITCODE){throw 'Could not remove disposable catalogue fixture'}
        git -c user.name=Fixture -c user.email=fixture@example.invalid commit -qm discovery-absent
        if($LASTEXITCODE){throw 'Could not commit absent catalogue fixture'}
        $absentHead=git rev-parse HEAD
        RequireCataloguePage (NativeEvidence @('catalogue','auto','universal','-')) 'universal' $absentHead $null '-' @() $null
        RequireCataloguePage (Resume $listOptions).structuredContent.packet 'universal' $absentHead $null '-' @() $null -Mcp
        NativeEvidence @('catalogue','auto','universal','-',$cursor,$absentHead) -Reject
        RequireCataloguePage (NativeEvidence @('catalogue-key','auto','universal',$sharedKey)) 'universal' $absentHead $null $sharedKey @() $null -Key
        RequireCataloguePage (Resume $keyOptions).structuredContent.packet 'universal' $absentHead $null $sharedKey @() $null -Mcp -Key
        NativeEvidence @('catalogue-key','auto','universal',$sharedKey,$cursor,$absentHead) -Reject
        if((Get-FileHash -LiteralPath $index).Hash -cne $indexBefore -or (Get-Item -LiteralPath $index).LastWriteTimeUtc -ne $indexWrite){
            throw 'Absent catalogue opened or rewrote the search cache'
        }
        'PASS: exact committed catalogue headers, legacy/sharded sort and paging, scope, cursor/HEAD binding, MCP boundary and evidence digest.'
        'PASS: exact alias-only discovery, literal key grammar, multi-route deduplication, scope, bound paging and cache preservation.'
    } finally {[Console]::OutputEncoding=$previousEncoding}
} finally {
    Pop-Location
    $owned=[IO.Path]::GetFullPath($root)
    if([IO.Path]::GetDirectoryName($owned) -eq [IO.Path]::GetTempPath().TrimEnd('\') -and [IO.Path]::GetFileName($owned) -match '^reflex-resume-[a-f0-9]{32}$'){Remove-Item -LiteralPath $owned -Recurse -Force}
}
