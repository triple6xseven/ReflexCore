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
    } finally {[Console]::OutputEncoding=$previousEncoding}
} finally {
    Pop-Location
    $owned=[IO.Path]::GetFullPath($root)
    if([IO.Path]::GetDirectoryName($owned) -eq [IO.Path]::GetTempPath().TrimEnd('\') -and [IO.Path]::GetFileName($owned) -match '^reflex-resume-[a-f0-9]{32}$'){Remove-Item -LiteralPath $owned -Recurse -Force}
}
