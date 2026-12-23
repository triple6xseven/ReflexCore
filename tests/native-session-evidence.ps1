# No UI, real worktree history, or model is needed to exercise the fork/join of evidence.
$ErrorActionPreference='Stop'
$previous=$env:LOCALAPPDATA
$env:LOCALAPPDATA=Join-Path ([IO.Path]::GetTempPath()) ('reflex-native-evidence-'+[Guid]::NewGuid().ToString('N'))
$dir=Join-Path $env:LOCALAPPDATA 'ReflexCore/diagnostics/measurement-lab'
$compare=Join-Path (Split-Path $PSScriptRoot -Parent) 'tools/Compare-NativeSession.ps1'
$id='0123456789abcdef';$a='a'*32;$b='b'*32
function Save([string]$path,$data){[IO.File]::WriteAllText($path,($data|ConvertTo-Json -Depth 6 -Compress))}
function Fixture([string]$defect){
    $session=@{schema='reflexcore.benchmark.session.v1';session=$id;task='windows-uia-fixture-goal-v1';success=1;failed=1;measured_runs=2;rust_sha256='1'*64;fixture_sha256='2'*64}
    if($defect -eq 'summary-id'){$session.session='f'*16}
    if($defect -eq 'wrong-totals'){$session.success=2;$session.failed=0}
    if($defect -eq 'all-failed'){$session.success=0;$session.failed=2}
    if($defect -eq 'summary-mode'){$session.worker='disposable'}
    Save (Join-Path $dir "session-$id.json") $session
    $lines=foreach($n in 1,2){
        $run=if($n -eq 1){$a}else{$b}
        $ok=$n -eq 1 -and $defect -ne 'all-failed'
        $data=@{schema='reflexcore.benchmark.run.v1';run_id=$run;session=$id;task=$session.task;iteration=$n;
            warmup=$false;success=$ok;worker='session';total_ms=if($ok){99}else{1};flow_ms=if($ok){95}else{$null};
            rust_sha256=$session.rust_sha256;fixture_sha256=$session.fixture_sha256;steps=@()}
        if($ok -and $defect -eq 'bad-timing'){$data.total_ms='99'}
        $line=@{};foreach($key in 'schema','session','task','run_id','iteration','success','rust_sha256','fixture_sha256'){$line[$key]=$data[$key]}
        if($n -eq 2){
            switch($defect){
                'duplicate' {$line=$first.Clone()}
                'iteration' {$data.iteration=1;$line.iteration=1}
                'index-drift' {$line.iteration=1}
                'truthy' {$data.success='false'}
                'history-outcome' {$line.success=$true}
                'mode' {$data.worker='disposable'}
                'no-hash' {$data.fixture_sha256=$null}
                'wrong-task' {$data.task='windows-uia-fixture-20-actions-v1'}
            }
        }else{$first=$line.Clone()}
        Save (Join-Path $dir "runs/$run.json") $data
        $line|ConvertTo-Json -Compress
    }
    [IO.File]::WriteAllLines((Join-Path $dir 'history.jsonl'),[string[]]$lines)
}
try{
    [void][IO.Directory]::CreateDirectory((Join-Path $dir 'runs'))
    foreach($defect in 'duplicate','iteration','index-drift','truthy','summary-id','summary-mode','mode','bad-timing','no-hash','wrong-totals','wrong-task','history-outcome'){
        Fixture $defect
        $refused=$false
        try{$null=& $compare -Sessions @($id)}catch{$refused=$true}
        if(!$refused){throw "Accepted inconsistent evidence: $defect"}
    }
    Fixture 'normal'
    $result=@(& $compare -Sessions @($id))
    if($result.Count -ne 1 -or $result[0].runs -ne 2 -or $result[0].verified -ne 1 -or $result[0].total_p50_ms -ne 99){
        throw 'A quick failed run must count as an attempt but not as a successful latency observation.'
    }
    Fixture 'all-failed'
    $result=@(& $compare -Sessions @($id))
    if($result.Count -ne 1 -or $result[0].runs -ne 2 -or $result[0].verified -ne 0 -or $null -ne $result[0].total_p50_ms){
        throw 'An all-failed group lost its denominator or invented a successful latency.'
    }
    Write-Host '[ReflexCore] Verified native session evidence contract.'
} finally {
    try{if([IO.Directory]::Exists($env:LOCALAPPDATA)){[IO.Directory]::Delete($env:LOCALAPPDATA,$true)}}finally{$env:LOCALAPPDATA=$previous}
}
