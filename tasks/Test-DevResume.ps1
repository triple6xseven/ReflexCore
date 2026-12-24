#Requires -Version 5.1
$ErrorActionPreference='Stop'
$OutputEncoding=[Text.UTF8Encoding]::new($false)
$repo=(Resolve-Path (Join-Path $PSScriptRoot '..')).Path
& (Join-Path $PSScriptRoot 'Test-McpKnowledgeQuery.ps1')
$root=Join-Path ([IO.Path]::GetTempPath()) ('reflex-resume-'+[guid]::NewGuid().ToString('N'))
[void][IO.Directory]::CreateDirectory($root)
Push-Location $root
function RunObserver([string[]]$Arguments){(& ./tools/Invoke-DevObserver.ps1 -ObserverArgs $Arguments)|ConvertFrom-Json}
function Fire($event,$tool,$inputData){
    @{cwd=$root;session_id='original';hook_event_name=$event;tool_name=$tool;tool_input=$inputData}|ConvertTo-Json -Compress | powershell.exe -NoProfile -ExecutionPolicy Bypass -File tools/Record-DevHook.ps1 -Worktree $root
}
# Windows PowerShell 5.1's pipeline to its native child did not preserve
# raw Cyrillic in both native CI witnesses. JSON escapes are ASCII on the
# wire yet decode to the same UTF-16 code units (including surrogate pairs).
# Escape only non-ASCII characters of the serialized JSON; do not normalize
# or replace query text. The independent Python fixture still sends real
# raw UTF-8 bytes directly to the production MCP entry point.
function ConvertTo-ResumeWireJson([string]$Json) {
    $escaped=[regex]::Replace($Json,'[^\x00-\x7F]',[Text.RegularExpressions.MatchEvaluator]{
        param($match)
        '\u{0:x4}' -f [int][char]$match.Value[0]
    })
    if($escaped -cmatch '[^\x00-\x7F]'){throw 'Resume JSON wire encoding is not ASCII'}
    return $escaped
}
function Resume([hashtable]$options=@{}) {
    $OutputEncoding=New-Object Text.UTF8Encoding($false)
    $arguments=@{cwd=$root;branch=(& git rev-parse --abbrev-ref HEAD)}
    foreach($key in $options.Keys){$arguments[$key]=$options[$key]}
    $requestJson=@{jsonrpc='2.0';id=2;method='tools/call';params=@{name='get_development_context';arguments=$arguments}}|ConvertTo-Json -Depth 6 -Compress
    $wireJson=ConvertTo-ResumeWireJson $requestJson
    $wireArguments=($wireJson|ConvertFrom-Json).params.arguments
    foreach($key in $arguments.Keys){
        if($arguments[$key] -is [string] -and ![string]::Equals($arguments[$key],$wireArguments.$key,[StringComparison]::Ordinal)){
            throw 'Resume JSON changed an argument'
        }
    }
    $messages=@('{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}','{"jsonrpc":"2.0","method":"notifications/initialized"}',$wireJson)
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
    foreach($name in 'Record-DevHook.ps1','ReflexCore-DevGuard.ps1','ReflexCore-DevCi.ps1','Invoke-DevObserver.ps1','ReflexCore-Mcp.ps1','ReflexCore-Mcp.cs','ReflexCore-Queue.cs','ReflexCore-McpLab.cs'){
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
    # Real existing MCP stdio -> pinned observer, not merely a validator.
    # The complete two-term Russian query has no exact alias in this schema-2
    # directory. Use ASCII source code points for Windows PowerShell 5.1.
    [void][IO.Directory]::CreateDirectory((Join-Path $root 'docs/knowledge'))
    [IO.File]::WriteAllText((Join-Path $root 'docs/knowledge/fixture-01.json'),($catalog|ConvertTo-Json -Depth 8))
    $directory=@{schema=2;routes=@(@{component='universal';topic='fixture-report';shard='fixture-01';keys=@('queue processing','cache storage');record_ids=@('fixture-report-01')})}
    [IO.File]::WriteAllText((Join-Path $root 'docs/engineering-knowledge.json'),($directory|ConvertTo-Json -Depth 8))
    git add docs
    git -c user.name=Fixture -c user.email=fixture@example.invalid commit -qm 'semantic directory'
    if($LASTEXITCODE){throw 'Could not commit semantic fixture'}
    $ru=-join (@(0x43E,0x447,0x435,0x440,0x435,0x434,0x44C,0x20,0x43A,0x44D,0x448) | ForEach-Object {[char]$_})
    # Verify both code-unit escaping and literal backslash preservation
    # before the actual PowerShell child round-trip.
    $literal='quote"\u043e'+$ru+[char]::ConvertFromUtf32(0x1F600)
    $wireWitness=ConvertTo-ResumeWireJson (@{text=$literal}|ConvertTo-Json -Compress)
    if(!$wireWitness.Contains('\\u043e') -or $wireWitness -notmatch '\\ud83d\\ude00' -or
        ![string]::Equals(($wireWitness|ConvertFrom-Json).text,$literal,[StringComparison]::Ordinal)){
        throw 'Resume wire encoder did not preserve exact Unicode/literal JSON text'
    }
    'PASS: ASCII JSON wire escape preserves exact Unicode and literal backslashes.'
    # Run independent byte-level transport witnesses before failing on any
    # one variant. This distinguishes catalogue/provenance, Unicode argv,
    # MCP JSON decoding, and the original PowerShell pipeline. The emitted
    # diagnostics contain only fixture labels and structural classifications.
    $transportFixture=Join-Path $repo 'tasks/DevKnowledgeTransportFixture.py'
    & python $transportFixture $observer $root $commit
    $transportExit=$LASTEXITCODE
    $semantic=Resume @{component='universal';recovery_mode='lookup';memory_query=$ru}
    $semanticPacket=$semantic.structuredContent.packet
    $semanticFailure=@()
    if($semantic.isError){$semanticFailure+='tool-error'}
    if(!$semanticPacket){$semanticFailure+='missing-packet'}
    if($semanticPacket.task){$semanticFailure+='unexpected-task'}
    if($semanticPacket.scope -cne 'universal'){$semanticFailure+='wrong-scope'}
    if($semanticPacket.knowledge.Count -ne 1){$semanticFailure+='wrong-count'}
    else{
        if($semanticPacket.knowledge[0].id -cne 'fixture-report-01'){$semanticFailure+='wrong-record'}
        if($semanticPacket.knowledge[0].status -cne 'historical'){$semanticFailure+='wrong-status'}
        if($semanticPacket.knowledge[0].commit -cne $commit){$semanticFailure+='wrong-commit'}
    }
    if($semanticPacket.details_omitted -contains 'knowledge'){$semanticFailure+='knowledge-omitted'}
    if($semanticFailure.Count){Write-Host ('FAIL PowerShell escaped Cyrillic: '+($semanticFailure -join ','))}
    else{Write-Host 'PASS PowerShell escaped Cyrillic: exact historical fixture'}
    $foreign=Resume @{component='bridge';recovery_mode='lookup';memory_query=$ru}
    $foreignPacket=$foreign.structuredContent.packet
    $foreignFailure=$foreign.isError -or !$foreignPacket -or $foreignPacket.scope -cne 'bridge' -or
        !$foreignPacket.PSObject.Properties['knowledge'] -or $foreignPacket.knowledge.Count -or
        ($foreignPacket.details_omitted -contains 'knowledge')
    if($foreignFailure){Write-Host 'FAIL PowerShell escaped Cyrillic foreign-scope lookup'}
    else{Write-Host 'PASS PowerShell escaped Cyrillic foreign-scope lookup'}
    # An encoding-loss sentinel is not a valid query and must fail closed.
    $corrupt=Resume @{component='universal';recovery_mode='lookup';memory_query=($ru+'?')}
    $corruptFailure=!$corrupt.isError -or $null -ne $corrupt.structuredContent.packet
    if($corruptFailure){Write-Host 'FAIL PowerShell invalid Cyrillic sentinel'}
    else{Write-Host 'PASS PowerShell invalid Cyrillic sentinel refused'}
    if($transportExit -or $semanticFailure.Count -or $foreignFailure -or $corruptFailure){throw 'Cyrillic lookup differential failed; inspect per-transport fixture classifications'}
    'PASS: scoped Cyrillic multi-term lookup through actual MCP stdio and pinned observer.'
    [IO.File]::WriteAllText((Join-Path $root '.git/reflex-observer/active-v2'),'invalid')
    if(!(Resume).isError){throw 'Unknown observer executed'}
} finally {
    Pop-Location
    $owned=[IO.Path]::GetFullPath($root)
    if([IO.Path]::GetDirectoryName($owned) -eq [IO.Path]::GetTempPath().TrimEnd('\') -and [IO.Path]::GetFileName($owned) -match '^reflex-resume-[a-f0-9]{32}$'){Remove-Item -LiteralPath $owned -Recurse -Force}
}
