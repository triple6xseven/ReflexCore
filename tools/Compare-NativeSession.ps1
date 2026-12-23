# Summarize compatible benchmark records. Pass explicit session IDs to keep
# development probes and warmups outside a paired comparison.
param([Parameter(Mandatory=$true)][string[]]$Sessions)
$ErrorActionPreference='Stop'
$dir=Join-Path $env:LOCALAPPDATA 'ReflexCore/diagnostics/measurement-lab'
function Is-Count($n,[int]$min,[int]$max){
    return (($n -is [int] -or $n -is [long]) -and $n -ge $min -and $n -le $max)
}
function Is-Measurement($n){
    return (($n -is [int] -or $n -is [long] -or $n -is [double] -or $n -is [decimal]) -and
        $n -ge 0 -and -not [double]::IsInfinity($n) -and -not [double]::IsNaN($n))
}
$rows=@()
$seenRuns=New-Object 'Collections.Generic.HashSet[string]'
$history=Get-ChildItem -LiteralPath $dir -Filter 'history*.jsonl' -File
foreach($id in ($Sessions|Select-Object -Unique)){
    if($id -cnotmatch '^[0-9a-f]{16}$'){throw 'Invalid benchmark session ID'}
    $summary=Get-Content -Raw -LiteralPath (Join-Path $dir "session-$id.json")|ConvertFrom-Json
    if($summary.schema -cne 'reflexcore.benchmark.session.v1' -or $summary.session -cne $id -or
       $summary.fixture_sha256 -notmatch '^[0-9a-f]{64}$' -or $summary.rust_sha256 -notmatch '^[0-9a-f]{64}$' -or
       $summary.task -cnotmatch '^windows-uia-fixture-(goal|(?:1|20|100)-actions)-v1$' -or
       !(Is-Count $summary.measured_runs 1 50) -or !(Is-Count $summary.success 0 $summary.measured_runs) -or
       !(Is-Count $summary.failed 0 $summary.measured_runs) -or $summary.success+$summary.failed -ne $summary.measured_runs){
        throw "Invalid benchmark session summary: $id"
    }
    $entries=@(Get-Content -LiteralPath $history.FullName | Where-Object {$_.Contains($id)} | ForEach-Object {$_|ConvertFrom-Json} | Where-Object {$_.session -ceq $id})
    if($entries.Count -ne $summary.measured_runs){throw "Incomplete local history for $id"}
    $seenIterations=New-Object 'Collections.Generic.HashSet[int]'
    $verified=0
    # Old summaries have no worker field; native comparison has evidence in each run.
    $worker=$summary.worker
    foreach($entry in $entries){
        if($entry.run_id -cnotmatch '^[0-9a-f]{32}$' -or !$seenRuns.Add($entry.run_id) -or
           $entry.schema -cne 'reflexcore.benchmark.run.v1' -or $entry.task -cne $summary.task -or
           $entry.fixture_sha256 -cne $summary.fixture_sha256 -or $entry.rust_sha256 -cne $summary.rust_sha256 -or
           $entry.success -isnot [bool] -or !(Is-Count $entry.iteration 1 $summary.measured_runs) -or !$seenIterations.Add($entry.iteration)){
            throw "Duplicate or incompatible history for $id"
        }
        $r=Get-Content -Raw -LiteralPath (Join-Path $dir "runs/$($entry.run_id).json")|ConvertFrom-Json
        if($r.schema -cne $entry.schema -or $r.run_id -cne $entry.run_id -or $r.session -cne $id -or
           $r.task -cne $entry.task -or $r.warmup -isnot [bool] -or $r.warmup -or
           $r.success -isnot [bool] -or $r.success -ne $entry.success -or !(Is-Count $r.iteration 1 $summary.measured_runs) -or
           $r.iteration -ne $entry.iteration -or $r.worker -cnotin @('session','disposable') -or
           ($null -ne $worker -and $worker -cne $r.worker) -or
           $r.fixture_sha256 -cne $entry.fixture_sha256 -or $r.rust_sha256 -cne $entry.rust_sha256){throw 'Incompatible evidence'}
        $worker=$r.worker
        if($r.success){
            if(!(Is-Measurement $r.total_ms) -or !(Is-Measurement $r.flow_ms)){throw 'Invalid verified timing'}
            $verified++
        }
        $rows+=,$r
    }
    if($verified -ne $summary.success){throw "Summary success count disagrees with runs for $id"}
}
if(@($rows.rust_sha256|Select-Object -Unique).Count -ne 1){throw 'Select sessions from the same binary'}
function Rank($values,[double]$q){
    $v=@($values|Where-Object {$null -ne $_}|ForEach-Object {
        if(!(Is-Measurement $_)){throw 'Invalid numeric observation'}
        $_
    }|Sort-Object)
    if($v.Count){return $v[[Math]::Ceiling($v.Count*$q)-1]}
    return $null
}
foreach($group in ($rows|Group-Object task,worker,fixture_sha256)){
    $g=@($group.Group | Where-Object success)
    $steps=@($g|ForEach-Object {$_.steps})
    $p=@($steps|ForEach-Object {$_.phases})
    $cpu=@(foreach($r in $g){
        $v=@($r.steps|ForEach-Object {$_.phases}|ForEach-Object {$_.child_cpu_us}|Where-Object {$null -ne $_})
        if($v.Count){if($r.worker -eq 'session'){$v[-1]}else{($v|Measure-Object -Sum).Sum}}
    })
    [pscustomobject]@{
        task=$group.Group[0].task;worker=$group.Group[0].worker;runs=$group.Count;verified=$g.Count
        total_p50_ms=Rank $g.total_ms .50;total_p95_ms=Rank $g.total_ms .95;total_p99_ms=Rank $g.total_ms .99;max_ms=Rank $g.total_ms 1
        flow_p50_ms=Rank $g.flow_ms .50;action_p50_us=Rank $steps.adapter_us .50
        fixture_p50_us=Rank $g.fixture_ready_us .50;child_cpu_p50_us=Rank $cpu .50;root_cpu_p50_ms=Rank $g.process_cpu_ms .50
        root_private_max=Rank $p.root_private_bytes 1;child_private_max=Rank $p.child_private_bytes 1;concurrent_private_max=Rank $p.concurrent_private_bytes 1
        creations=@($p|Where-Object {$_.spawn_us -gt 0}).Count
        phases_p50_us=[ordered]@{}
    } | ForEach-Object {
        $out=$_
        foreach($key in @('request_us','resolve_us','spawn_us','startup_from_spawn_us','com_us','uia_us','discovery_us','operation_us','verification_us','response_write_us','validate_us','cleanup_us','exit_us','ack_us')){
            $data=if($key -in @('spawn_us','startup_from_spawn_us','com_us','uia_us')){@($p|Where-Object {$_.spawn_us -gt 0})}else{$p}
            $out.phases_p50_us[$key]=Rank ($data|ForEach-Object {$_.$key}) .50
        }
        $out
    }
}
