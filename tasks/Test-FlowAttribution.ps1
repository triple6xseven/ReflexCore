# Windows desktop regression. The only UI target is this process's disposable form.
param([Parameter(Mandatory)][string]$Native)
$ErrorActionPreference='Stop'
Set-StrictMode -Version Latest
Add-Type -AssemblyName System.Windows.Forms
Add-Type -WarningAction SilentlyContinue -ReferencedAssemblies System.Windows.Forms,System.Drawing -TypeDefinition @'
public sealed class FlowWitness : System.Windows.Forms.Form {
    protected override bool ShowWithoutActivation { get { return true; } }
}
'@
$exe=(Get-Item -LiteralPath $Native).FullName
$id=[guid]::NewGuid().ToString('N')
$base=Join-Path $env:LOCALAPPDATA 'ReflexCore\testing'
$dir=Join-Path $base "flow-proof-$id"
if(Test-Path -LiteralPath $dir){throw 'Scratch path already exists'}
$utf8=New-Object Text.UTF8Encoding($false)
$window="FlowProof-$id"
$second=Join-Path $dir 'tasks\second.json'
$trace=Join-Path $dir 'observed.txt'
$report=Join-Path $dir 'data\uia_last_action.json'

function New-FlowText([string]$name,[string]$value){
    [ordered]@{schema='reflexcore.flow.v1';name='owned';window=$window;steps=@(
        @{action='set-value';name=$name;value=$value},
        @{action='assert-value';name=$name;value=$value;retries=0}
    )}|ConvertTo-Json -Compress -Depth 4
}
function Invoke-Owned([string]$Arguments,[string]$Rejection='',[string]$Job='',[switch]$Capture,[switch]$KeepUnknown){
    $start=[Diagnostics.ProcessStartInfo]::new($exe,$Arguments)
    $start.WorkingDirectory=$dir
    $start.UseShellExecute=$false
    $start.CreateNoWindow=$true
    $start.RedirectStandardOutput=$true
    $start.RedirectStandardError=$true
    $start.EnvironmentVariables['REFLEX_LEARNING_MODE']='observe'
    $start.EnvironmentVariables['REFLEXCORE_FILE_INTELLIGENCE_DISABLED']='1'
    if($Job){$start.EnvironmentVariables['REFLEXCORE_QUEUE_MANIFEST']="$Job.job"}
    else{$start.EnvironmentVariables.Remove('REFLEXCORE_QUEUE_MANIFEST')}
    $p=[Diagnostics.Process]::Start($start)
    try{
        $stdout=$p.StandardOutput.ReadToEndAsync()
        $stderr=$p.StandardError.ReadToEndAsync()
        $clock=[Diagnostics.Stopwatch]::StartNew()
        while(!$p.HasExited){
            [System.Windows.Forms.Application]::DoEvents()
            if($clock.Elapsed.TotalSeconds -gt 40){throw 'Fixture timed out'}
            [void]$p.WaitForExit(8)
        }
        $log=$stdout.Result+$stderr.Result
        if($KeepUnknown -and (!$log.Contains('Error: EffectUnknown') -or $log.Contains('GOAL VERIFIED'))){
            throw 'The command lost the original fault or announced success'
        }
        if($Rejection){
            if($p.ExitCode -eq 0 -or !$log.Contains($Rejection)){throw "Expected refusal $Rejection. $log"}
        }elseif($p.ExitCode -ne 0){throw "Native fixture failed. $log"}
        if($Capture){return $stdout.Result}
    }finally{
        if(!$p.HasExited){$p.Kill();$p.WaitForExit()}
        $p.Dispose()
    }
}
function Read-GoalStatus {
    (Invoke-Owned 'agent status' -Capture)|ConvertFrom-Json
}
function Assert-PreflightStatus($Previous,[string]$Phase){
    $latest=Read-GoalStatus
    $events=Join-Path $dir 'data\agent\events'
    if($latest.run_id -ceq $Previous.run_id -or $latest.phase -cne $Phase -or
       $latest.completed_skills -ne 0 -or $latest.total_skills -ne 2){
        throw "Expected a new $Phase Goal with no completed skills"
    }
    $start=Get-Content -LiteralPath (Join-Path $events "$($latest.run_id)-00000.json") -Raw|ConvertFrom-Json
    $terminal=Get-Content -LiteralPath (Join-Path $events "$($latest.run_id)-00001.json") -Raw|ConvertFrom-Json
    if($start.run_id -cne $latest.run_id -or $start.phase -cne 'running' -or
       $terminal.run_id -cne $latest.run_id -or $terminal.phase -cne $Phase){
        throw 'Preflight start, terminal event and CLI status do not refer to the same attempt'
    }
    return $latest
}

$form=[FlowWitness]::new()
Write-Host "Owned scratch until independent readback: $dir"
[void][IO.Directory]::CreateDirectory((Join-Path $dir 'tasks'))
try{
    $form.Text=$window
    $form.ShowInTaskbar=$false
    $form.Width=340
    $form.Height=154
    $first=[Windows.Forms.TextBox]::new()
    $first.AccessibleName="Trigger-$id"
    $first.SetBounds(8,6,300,23)
    $last=[Windows.Forms.TextBox]::new()
    $last.AccessibleName="Result-$id"
    $last.SetBounds(8,33,300,23)
    $form.Controls.AddRange(@($first,$last))
    for($i=0;$i -lt 64;$i++){
        $child=[Windows.Forms.Button]::new()
        $child.Text="Item$i"
        $child.SetBounds((8+($i%16)*19),(60+[int][Math]::Floor($i/16)*12),18,11)
        $form.Controls.Add($child)
    }
    $a=New-FlowText $last.AccessibleName 'original'
    $b=New-FlowText $last.AccessibleName 'replacement'
    [IO.File]::WriteAllText("$dir\tasks\first.json",(New-FlowText $first.AccessibleName 'ready'),$utf8)
    [IO.File]::WriteAllText($second,$a,$utf8)
    $first.Add_TextChanged({
        if($first.Text -ceq 'ready'){
            [IO.File]::WriteAllText($second,$b,$utf8)
            [IO.File]::AppendAllText($trace,'swap ',$utf8)
        }
    })
    $last.Add_TextChanged({
        if($last.Text){
            $during=[IO.File]::ReadAllText($second) -ceq $b
            [IO.File]::AppendAllText($trace,("$during "+$last.Text),$utf8)
            [IO.File]::WriteAllText($second,$a,$utf8)
        }
    })
    $goal=[ordered]@{schema='reflexcore.goal.v1';name='owned';initial_state='idle';goal_state='complete';skills=@(
        @{id='first';from='idle';to='prepared';flow='tasks/first.json'},
        @{id='second';from='prepared';to='complete';flow='tasks/second.json'}
    )}|ConvertTo-Json -Compress -Depth 4
    [IO.File]::WriteAllText("$dir\goal.json",$goal,$utf8)
    $form.Show()
    [Windows.Forms.Application]::DoEvents()

    # One successful inspect supplies no independent effect proof. Even if
    # the diagnostic sink is unavailable the agent must retain uncertainty.
    $flow=[ordered]@{schema='reflexcore.flow.v1';name='inspect';window=$window;steps=@(
        @{action='inspect';path='0';retries=0}
    )}|ConvertTo-Json -Compress -Depth 4
    $single=[ordered]@{schema='reflexcore.goal.v1';name='report';initial_state='idle';goal_state='complete';skills=@(
        @{id='inspect';from='idle';to='complete';flow='tasks/inspect.json'}
    )}|ConvertTo-Json -Compress -Depth 4
    [IO.File]::WriteAllText("$dir\tasks\inspect.json",$flow,$utf8)
    [IO.File]::WriteAllText("$dir\inspect.json",$single,$utf8)
    $sink="$dir\data\flow_last_run.json"
    [void][IO.Directory]::CreateDirectory($sink)
    Invoke-Owned 'agent run inspect.json --execute' 'Flow report unavailable.'
    $terminal=@(Get-ChildItem -LiteralPath "$dir\data\agent\events" -Filter '*-00001.json')
    if($terminal.Count -ne 1){throw 'Expected one terminal event for one inspect'}
    $observed=Get-Content -LiteralPath $terminal[0].FullName -Raw|ConvertFrom-Json
    if($observed.phase -cne 'unverified' -or $observed.completed_skills -ne 0 -or $observed.total_skills -ne 1){
        throw 'A report failure changed the outcome of an unverified Flow'
    }
    # Keep the report blocked. Check the real receipt once, then force a
    # second failure at publication with an occupied destination.
    $running=Join-Path $dir 'data\bridge\running'
    [void][IO.Directory]::CreateDirectory($running)
    $job="20261220000000000-$id"
    [IO.File]::WriteAllText("$running\$job.job",'fixture',$utf8)
    Invoke-Owned 'agent run inspect.json --execute' 'Flow report unavailable.' $job -KeepUnknown
    $receipt=Get-Content -LiteralPath "$running\$job.receipt.json" -Raw|ConvertFrom-Json
    if($receipt.task_id -cne $job -or $receipt.reason -cne 'effect_unknown' -or
       $receipt.outcome -cne 'unverified' -or $receipt.verification -cne 'unknown'){
        throw 'Goal event and receipt disagree'
    }
    $other='20261220000000001-'+[guid]::NewGuid().ToString('N')
    [IO.File]::WriteAllText("$running\$other.job",'fixture',$utf8)
    $blocked="$running\$other.receipt.json"
    [void][IO.Directory]::CreateDirectory($blocked)
    Invoke-Owned 'agent run inspect.json --execute' 'Goal receipt unavailable.' $other -KeepUnknown
    if(!(Test-Path -LiteralPath $blocked -PathType Container) -or
       (Get-ChildItem -LiteralPath $running -Filter '*.tmp') -or (Get-ChildItem -LiteralPath $blocked)){
        throw 'The failed publication changed the destination or left a staged receipt'
    }
    [IO.Directory]::Delete($sink)

    $hwnd='0x'+$form.Handle.ToInt64().ToString('X')
    $selector="--hwnd=$hwnd --name=$($last.AccessibleName)"
    Invoke-Owned "act $selector --action=set-value --value=unexpected --execute --max-nodes=3"
    $limited=Get-Content -LiteralPath $report -Raw|ConvertFrom-Json
    if($limited.status -cne 'scan_incomplete' -or $limited.scan_complete -or $limited.nodes_scanned -ne 1 -or $limited.nodes_enumerated -ne 3 -or $last.Text){
        throw "Expected a bounded incomplete scan, got $($limited.status) after $($limited.nodes_scanned) visits"
    }
    Invoke-Owned "act --hwnd=$hwnd --path=0/6 --action=inspect --max-nodes=3"
    $direct=Get-Content -LiteralPath $report -Raw|ConvertFrom-Json
    if($direct.status -cne 'scan_incomplete' -or $direct.scan_complete -or $direct.nodes_scanned -ne 0 -or
       $direct.nodes_enumerated -ne 3 -or $direct.match_count){throw 'A direct path exceeded its traversal allowance'}
    Invoke-Owned "act --hwnd=$hwnd --path=0 --action=inspect --max-nodes=1"
    $rootOnly=Get-Content -LiteralPath $report -Raw|ConvertFrom-Json
    if($rootOnly.status -cne 'inspected' -or !$rootOnly.scan_complete -or $rootOnly.nodes_enumerated -ne 1){
        throw 'An exact root path should fit in one visit'
    }
    Invoke-Owned "act $selector --action=inspect --max-nodes=512"
    $full=Get-Content -LiteralPath $report -Raw|ConvertFrom-Json
    if(!$full.scan_complete -or $full.match_count -ne 1 -or $full.nodes_scanned -lt 66 -or $full.nodes_scanned -ne $full.nodes_enumerated){throw 'Full tree control failed'}

    $oversize=$a.PadRight(2097153)
    [IO.File]::WriteAllText($second,$oversize,$utf8)
    Invoke-Owned 'flow validate tasks/second.json' '2 MiB'
    Invoke-Owned 'agent plan tasks/second.json' '2 MiB'
    Invoke-Owned 'agent run goal.json --execute' '2 MiB'
    if($first.Text -or $last.Text -or (Test-Path $trace)){throw 'Invalid later input left an earlier effect'}
    [IO.File]::WriteAllText($second,$a,$utf8)
    Invoke-Owned 'flow validate tasks/second.json'
    Invoke-Owned 'agent run goal.json --execute'
    if($last.Text -cne 'original' -or [IO.File]::ReadAllText($trace) -cne 'swap True original' -or [IO.File]::ReadAllText($second) -cne $a){
        throw 'Execution did not retain the selected Flow across replacement'
    }
    # A rejected second attempt must not show the first one's verified status.
    $verified=Read-GoalStatus
    if($verified.phase -cne 'verified' -or $verified.completed_skills -ne 2){throw 'Expected verified control run'}
    $first.Clear()
    $last.Clear()
    $invalid='{"schema":"reflexcore.flow.v1","name":"wrong-path","window":"owned","steps":[{"action":"inspect","path":"0/1025"}]}'
    [IO.File]::WriteAllText($second,$invalid,$utf8)
    Invoke-Owned 'agent run goal.json --execute' 'invalid UIA path'
    $failed=Assert-PreflightStatus $verified 'failed'
    if($first.Text -or $last.Text -or [IO.File]::ReadAllText($trace) -cne 'swap True original'){
        throw 'Invalid UI path left an earlier effect'
    }
    [IO.File]::WriteAllText($second,$a,$utf8)
    $preflightJob='20261220000000002-'+[guid]::NewGuid().ToString('N')
    $requests=Join-Path $dir 'data\bridge\queue-requests'
    [void][IO.Directory]::CreateDirectory($requests)
    [IO.File]::WriteAllText("$running\$preflightJob.job",'fixture',$utf8)
    [IO.File]::WriteAllText("$requests\$preflightJob.cancel",'',$utf8)
    Invoke-Owned 'agent run goal.json --execute' 'Error: Cancelled' $preflightJob
    $cancelled=Assert-PreflightStatus $failed 'cancelled'
    $cancelReceipt=Get-Content -LiteralPath "$running\$preflightJob.receipt.json" -Raw|ConvertFrom-Json
    if($cancelReceipt.run_id -cne $cancelled.run_id -or $cancelReceipt.reason -cne 'operator_cancelled' -or
       $cancelReceipt.verification -cne 'not_confirmed' -or $first.Text -or $last.Text -or
       [IO.File]::ReadAllText($trace) -cne 'swap True original'){
        throw 'Rejected preflight changed the owned UI or failed to preserve the cancellation receipt'
    }
    $reader=@'
import hashlib, pathlib, sqlite3, sys
root = pathlib.Path(sys.argv[1])
db = sqlite3.connect((root / "data/private/goal-memory-v1.sqlite3").as_uri() + "?mode=ro", uri=True)
rows = sorted(db.execute("SELECT flow, passes, misses FROM routes"))
db.close()
expected = sorted((hashlib.sha256(b"reflexcore.flow.effect-proof.v2\0"+(root / "tasks" / name).read_bytes()).digest(), 1, 0)
                  for name in ("first.json", "second.json"))
if rows != expected:
    raise SystemExit("Independent attribution mismatch")
'@
    $reader|& py -3 -I - $dir
    if($LASTEXITCODE){throw 'Independent Python sqlite3 check failed'}
    [ordered]@{native=(Get-FileHash $exe).Hash;bounded_visits=$limited.nodes_scanned;full_visits=$full.nodes_scanned;
        enumerated=$limited.nodes_enumerated;path_enumerated=$direct.nodes_enumerated;root_only=$rootOnly.nodes_enumerated;
        report_fault=$observed.phase;receipt_fault=$receipt.reason;blocked_receipt=$true;oversized_refusals=3;early_effects=0;preflight_status=@($failed.phase,$cancelled.phase);observed=[IO.File]::ReadAllText($trace);verified_digests=2}|ConvertTo-Json
}finally{
    $form.Dispose()
    $owned=Get-Item -LiteralPath $dir
    if($owned.FullName -cne ([IO.Path]::GetFullPath($dir)) -or $owned.Parent.FullName -cne $base -or
       ($owned.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
       (Get-ChildItem -LiteralPath $dir -Recurse -Force -Attributes ReparsePoint)){throw 'Review scratch ownership'}
    Remove-Item -LiteralPath $owned.FullName -Recurse -Force
    if(Test-Path -LiteralPath $dir){throw 'Run-owned scratch remains'}
}
