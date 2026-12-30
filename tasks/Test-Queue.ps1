[CmdletBinding()]
param([switch]$AllowInput,[switch]$VisualCancellation,[switch]$UiaFixture)
$ErrorActionPreference='Stop'
if($VisualCancellation -and !$AllowInput){throw 'Use -AllowInput for the visible cancellation test'}
$root=Split-Path $PSScriptRoot -Parent
$tempBase=[IO.Path]::GetTempPath()
$fixture=Join-Path $tempBase ('ReflexCore-Queue-'+[guid]::NewGuid().ToString('N'))
$bridge=Join-Path $fixture 'data/bridge'
foreach($dir in 'tools','tasks','data/bridge/pending','data/bridge/running'){
    [void][IO.Directory]::CreateDirectory((Join-Path $fixture $dir))
}
$tray=$null
$survivor=$null
function Put-Task($name,$source){[IO.File]::WriteAllText((Join-Path $fixture ('tasks/'+$name+'.ps1')),$source)}
function Assert-Queue($ok,$reason){if(!$ok){throw $reason}}
function Tick-Queue{[void]$pump.Invoke($tray,@())}
function Wait-Queue([scriptblock]$condition,$reason,[int]$seconds=40){
    $clock=[Diagnostics.Stopwatch]::StartNew()
    while($clock.Elapsed.TotalSeconds -lt $seconds){
        Tick-Queue
        if(& $condition){return}
        Start-Sleep -Milliseconds 65
    }
    throw $reason
}
function Is-State($id,$state){return [bool]($store.Snapshot()|Where-Object {$_.Id -ceq $id -and $_.State -ceq $state})}
function Wait-Verified($id){
    Wait-Queue {
        if(Is-State $id 'failed'){
            $row=$store.Snapshot()|Where-Object Id -ceq $id
            $flow=Join-Path $fixture 'data/flow_last_run.json'
            if($row.Task -in 'uia','uia-background' -and (Test-Path -LiteralPath $flow)){
                $last=[IO.File]::ReadAllText($flow)|ConvertFrom-Json
                Write-Host ("Last fixture Flow: {0}, {1}/{2} steps" -f $last.outcome,$last.completed_steps,$last.total_steps)
            }
            $detail=Join-Path $fixture 'fixture-stage'
            if(Test-Path -LiteralPath $detail){throw ('Fixture failed at '+[IO.File]::ReadAllText($detail))}
            throw ('Queued fixture exited unsuccessfully: '+$row.Reason)
        }
        Is-State $id 'completed'
    } 'Queued fixture did not complete'
}
try {
    Add-Type -Path @((Join-Path $root 'tasks/QueueProjectionFixture.cs'),(Join-Path $root 'tasks/QueueDecisionFixture.cs'),(Join-Path $root 'tools/ReflexCore-Queue.cs'),(Join-Path $root 'tools/ReflexCore-Supervisor.cs'),(Join-Path $root 'tools/ReflexCore-Tray.cs'),(Join-Path $root 'tools/ReflexCore-ExtensionRename.cs'),(Join-Path $root 'tools/ReflexCore-ResourceCounters.cs'),(Join-Path $root 'tools/ReflexCore-Companion.cs'),(Join-Path $root 'tools/ReflexCore-WidgetPreferences.cs'),(Join-Path $root 'tools/ReflexCore-CompanionHost.cs'),(Join-Path $root 'tools/ReflexCore-MenuStyle.cs')) -ReferencedAssemblies System.Windows.Forms.dll,System.Drawing.dll,System.Core.dll,System.Management.dll,System.Web.Extensions.dll
    Copy-Item -LiteralPath (Join-Path $root 'tools/ReflexCore-QueuedWorker.ps1') -Destination (Join-Path $fixture 'tools')
    Put-Task 'short' '[IO.File]::AppendAllText((Join-Path (Split-Path $PSScriptRoot -Parent) "trace"),"s")'
    Put-Task 'bad' 'exit 7'
    Put-Task 'other' '[IO.File]::WriteAllText((Join-Path (Split-Path $PSScriptRoot -Parent) "other-entered"),"")'
    Put-Task 'notepad-save' @'
$project=Split-Path $PSScriptRoot -Parent
$bridge=Join-Path $project 'data/bridge'
$id=[IO.Path]::GetFileNameWithoutExtension($env:REFLEXCORE_QUEUE_MANIFEST)
[IO.File]::WriteAllText((Join-Path $project 'entered'),'')
$timer=[Diagnostics.Stopwatch]::StartNew()
while($timer.Elapsed.TotalSeconds -lt 25){
    if([IO.File]::Exists((Join-Path $bridge ('queue-requests/'+$id+'.cancel')))){exit 2}
    Start-Sleep -Milliseconds 50
}
exit 9
'@
    [QueueDecisionFixture]::Run((Join-Path $fixture 'decision-only'))
    [QueueDecisionFixture]::Recovery((Join-Path $fixture 'recovery-only'))
    [QueueDecisionFixture]::Unstarted((Join-Path $fixture 'unstarted-only'))
    Put-Task 'recovery-probe' @'
$project=Split-Path $PSScriptRoot -Parent
$id=[IO.Path]::GetFileNameWithoutExtension($env:REFLEXCORE_QUEUE_MANIFEST)
$stop=Join-Path $project "data/bridge/queue-requests/$id.cancel"
[IO.File]::WriteAllText((Join-Path $project 'recovery-entered'),'')
$clock=[Diagnostics.Stopwatch]::StartNew()
while($clock.Elapsed.TotalSeconds -lt 30){
    if([IO.File]::Exists($stop)){
        [IO.File]::WriteAllText((Join-Path $project 'recovery-ack'),'')
        if([IO.File]::Exists((Join-Path $project 'recovery-release'))){exit 2}
    }
    Start-Sleep -Milliseconds 30
}
exit 9
'@
    [QueueProjectionFixture]::Run((Join-Path $fixture 'projection-only'))
    $store=[ReflexCore.Bridge.QueueStore]::new($fixture)
    $old=$store.Submit('short',$true)
    $orphan=$store.Submit('recovery-probe',$true)
    [IO.File]::Move((Join-Path $bridge ('pending/'+$orphan+'.job')),(Join-Path $bridge ('running/'+$orphan+'.job')))
    # Simulate a worker which outlives its original tray. Launch only the
    # disposable script above; it holds the same lane as production.
    $oldScript=$env:REFLEXCORE_CLAIM_SCRIPT
    try {
        $env:REFLEXCORE_CLAIM_SCRIPT='recovery-probe.ps1'
        $survivor=Start-Process -FilePath (Join-Path $PSHOME 'powershell.exe') -ArgumentList (
            '-NoProfile -NonInteractive -ExecutionPolicy Bypass -File "'+(Join-Path $fixture 'tools/ReflexCore-QueuedWorker.ps1')+'" -Manifest '+$orphan+'.job') -WindowStyle Hidden -PassThru
    }finally{$env:REFLEXCORE_CLAIM_SCRIPT=$oldScript}
    $startup=[Diagnostics.Stopwatch]::StartNew()
    while(!(Test-Path -LiteralPath (Join-Path $fixture 'recovery-entered'))){
        if($survivor.HasExited -or $startup.Elapsed.TotalSeconds -gt 12){throw 'Surviving fixture worker did not acquire the lane'}
        Start-Sleep -Milliseconds 30
    }
    $null=$store.Request($old,'approve')
    [IO.File]::SetCreationTimeUtc((Join-Path $bridge ('pending/'+$old+'.job')),[DateTime]::UtcNow.AddDays(-1))
    $type=[ReflexCore.Bridge.TrayHost].Assembly.GetType('ReflexCore.Bridge.TrayWindow',$true)
    $constructor=$type.GetConstructor([type[]]@([string],[bool]))
    $tray=$constructor.Invoke([object[]]@([string]$fixture,$true))
    $pump=$type.GetMethod('Pump',[Reflection.BindingFlags]'Instance,NonPublic')
    $binding=[Reflection.BindingFlags]'Instance,NonPublic'
    $type.GetField('hudEnabled',$binding).SetValue($tray,$false)
    $type.GetField('activityPath',$binding).SetValue($tray,(Join-Path $fixture 'activity.json'))
    $type.GetField('captureSignalPath',$binding).SetValue($tray,(Join-Path $fixture 'capture.signal'))
    $timer=$type.GetField('tick',$binding).GetValue($tray)
    $tickMethod=$timer.GetType().GetMethod('OnTick',$binding)
    $statusPath=Join-Path $bridge 'status.json'
    function Invoke-TrayTick {[void]$tickMethod.Invoke($timer,@([EventArgs]::Empty))}
    function Read-TrayStatus {[IO.File]::ReadAllText($statusPath)|ConvertFrom-Json}
    Assert-Queue (Is-State $orphan 'stopping') 'Restart retired a still-live worker'
    Wait-Queue {Test-Path -LiteralPath (Join-Path $fixture 'recovery-ack')} 'Surviving worker did not see its scoped Stop'
    Assert-Queue ((Is-State $orphan 'stopping') -and (Is-State $old 'pending')) 'Restart claimed work or retired the surviving worker prematurely'
    [IO.File]::WriteAllText((Join-Path $fixture 'recovery-release'),'')
    Assert-Queue ($survivor.WaitForExit(10000) -and $survivor.ExitCode -eq 2) 'Surviving fixture worker did not stop'
    $survivor.Dispose();$survivor=$null
    Wait-Queue {Is-State $orphan 'interrupted'} 'Live tray did not retry orphan recovery'
    Write-Output 'Restart requested scoped Stop, retained the active old worker, and recovered it automatically after exit.'
    $initial=Read-TrayStatus
    Assert-Queue ($initial.owner -ceq [ReflexCore.Bridge.SupervisorEndpoint]::Resolve($fixture,'Tray').Generation.ToString('N')) 'Wrong status generation'
    $peerStudio=[ReflexCore.Bridge.SupervisorEndpoint]::new($fixture,'Studio')
    try {
        $menu=$type.GetField('menu',$binding).GetValue($tray)
        $studioMenu=@($menu.Items|Where-Object Text -ceq 'Open Studio')
        Assert-Queue ($studioMenu.Count -eq 1) 'Studio menu missing or duplicated'
        $studioMenu[0].PerformClick()
        Assert-Queue ($peerStudio.Consume('Overview')) 'Studio menu did not activate its own endpoint'
        $icon=$type.GetField('icon',$binding).GetValue($tray)
        $click=$icon.GetType().GetMethod('OnMouseClick',$binding)
        $double=$icon.GetType().GetMethod('OnMouseDoubleClick',$binding)
        [void]$click.Invoke($icon,@([Windows.Forms.MouseEventArgs]::new('Left',1,0,0,0)))
        Assert-Queue ($peerStudio.Consume('Overview')) 'Left click did not activate Studio'
        [void]$double.Invoke($icon,@([Windows.Forms.MouseEventArgs]::new('Left',2,0,0,0)))
        [void]$click.Invoke($icon,@([Windows.Forms.MouseEventArgs]::new('Right',1,0,0,0)))
        Assert-Queue (!$peerStudio.Consume('Overview')) 'Double-click or context menu repeated the activation'
        $shelf=@($menu.Items|Where-Object Text -ceq 'Open Shelf')
        Assert-Queue ($shelf.Count -eq 1) 'Shelf menu missing or duplicated'
        $shelf[0].PerformClick()
        Assert-Queue ($peerStudio.Consume('Shelf') -and !$peerStudio.Consume('Shelf') -and !$peerStudio.Consume('Agent')) 'Shelf did not reach just the matching Studio'
        $request=$type.GetMethod('RequestShutdown',$binding)
        $poll=$type.GetMethod('CheckShutdown',$binding)
        [void]$request.Invoke($tray,@($false))
        Assert-Queue ($peerStudio.Consume('Exit')) 'Tray Exit was not scoped to the matching Studio'
        $type.GetField('shutdownUntil',$binding).SetValue($tray,[DateTime]::UtcNow.AddSeconds(-1))
        [void]$poll.Invoke($tray,@())
        [void]$request.Invoke($tray,@($false))
        $type.GetField('shutdownUntil',$binding).SetValue($tray,[DateTime]::UtcNow.AddSeconds(-1))
        [void]$poll.Invoke($tray,@())
        Assert-Queue (!$peerStudio.Consume('Exit')) 'Tray close timeout left a late Studio Exit pending'
    } finally {$peerStudio.Dispose()}
    $lock=[IO.File]::Open($statusPath,'Open','Read','Read')
    try {
        Invoke-TrayTick
        Assert-Queue ($type.GetField('currentState',$binding).GetValue($tray) -ceq 'ready') 'Busy status reader changed the queue to error'
    } finally { $lock.Dispose() }
    Invoke-TrayTick
    $retried=Read-TrayStatus
    Assert-Queue ($retried.state -ceq 'ready' -and $retried.status_delay_at -and $retried.pending -eq 1) 'Status did not recover promptly'
    Assert-Queue (Is-State $old 'pending') 'Old RUN started without fresh approval'
    Assert-Queue (Is-State $orphan 'interrupted') 'Lost claim was replayed or forgotten'
    Assert-Queue ($store.Request($old,'approve')) 'Approval rejected'
    $lock=[IO.File]::Open($statusPath,'Open','Read','Read')
    try {
        Invoke-TrayTick
        Assert-Queue (Is-State $old 'running') 'Reporting a busy status file lost the worker'
        Assert-Queue ((Read-TrayStatus).state -ceq 'ready') 'Busy reader saw a partial report'
    } finally { $lock.Dispose() }
    Wait-Queue {Is-State $old 'completed'} 'Approved job did not finish'
    Invoke-TrayTick
    $done=Read-TrayStatus
    Assert-Queue ($done.state -ceq 'completed' -and $done.exit_code -eq 0 -and $done.pending -eq 0) 'Wrong recovered result'
    Assert-Queue (!(Get-ChildItem -LiteralPath $bridge -Filter 'status.json.*.tmp')) 'Tray left a temporary report'
    Assert-Queue (($store.Snapshot()|Where-Object Id -ceq $old).Verification -ceq 'not_confirmed') 'Exit code zero became verified'
    $active=$store.Submit('notepad-save',$true)
    Wait-Queue {Test-Path -LiteralPath (Join-Path $fixture 'entered')} 'Worker did not enter task'
    # Emulate a worker from another supervisor generation competing in the same desktop session.
    $other=$store.Submit('other',$true)
    $otherClaim=Join-Path $bridge ('running/'+$other+'.job')
    [IO.File]::Move((Join-Path $bridge ('pending/'+$other+'.job')),$otherClaim)
    $worker=Join-Path $fixture 'tools/ReflexCore-QueuedWorker.ps1'
    $oldScript=$env:REFLEXCORE_CLAIM_SCRIPT
    try {
        $env:REFLEXCORE_CLAIM_SCRIPT='other.ps1'
        $competing=Start-Process -FilePath (Join-Path $PSHOME 'powershell.exe') -ArgumentList ('-NoProfile -NonInteractive -ExecutionPolicy Bypass -File "'+$worker+'" -Manifest '+$other+'.job') -WindowStyle Hidden -PassThru
    }finally{$env:REFLEXCORE_CLAIM_SCRIPT=$oldScript}
    Start-Sleep -Milliseconds 1300
    Assert-Queue (!$competing.HasExited -and !(Test-Path -LiteralPath (Join-Path $fixture 'other-entered'))) 'Second process entered an occupied desktop'
    $waiting=$store.Submit('short',$true)
    $drop=$store.Submit('short',$false)
    Assert-Queue ($store.Request($drop,'cancel')) 'Pending cancellation rejected'
    Wait-Queue {Is-State $drop 'cancelled'} 'Pending job was not cancelled during another job'
    Assert-Queue (Is-State $waiting 'pending') 'Concurrent job started'
    $owner=[ReflexCore.Bridge.SupervisorEndpoint]::Resolve($fixture,'Tray')
    [QueueDecisionFixture]::WhileBusy($active,[Action]{
        Assert-Queue ($owner -and $owner.Request('Stop')) 'Owned generation rejected the active Stop'
        Tick-Queue  # consumes the only Stop pulse while its exact-ID mutex is held
        Assert-Queue (!(Test-Path -LiteralPath ($store.Marker($active,'cancel')))) 'Busy Stop was acknowledged without a marker'
    })
    Wait-Queue {Is-State $active 'cancelled'} 'Active job did not acknowledge stop'
    Assert-Queue ($competing.WaitForExit(12000) -and $competing.ExitCode -eq 0 -and (Test-Path -LiteralPath (Join-Path $fixture 'other-entered'))) 'Waiting process did not acquire released desktop'
    $competing.Dispose()
    $store.Finish($otherClaim,'completed')
    Wait-Queue {Is-State $waiting 'completed'} 'Next job did not run after cancellation'
    $failed=$store.Submit('bad',$true)
    Wait-Queue {Is-State $failed 'failed'} 'Nonzero exit was treated as success'
    Invoke-TrayTick
    $beforeGap=Read-TrayStatus
    $pendingDir=Join-Path $bridge 'pending'
    $heldDir=Join-Path $bridge 'held'
    [IO.Directory]::Move($pendingDir,$heldDir)
    try {
        Invoke-TrayTick
        $gap=Read-TrayStatus
        Assert-Queue ($gap.issue -ceq 'queue' -and $null -eq $gap.pending -and $gap.state -ceq 'failed') 'A missing queue was reported as empty or replaced a failed result'
        Invoke-TrayTick
        Assert-Queue ((Read-TrayStatus).last_issue_at -ceq $gap.last_issue_at) 'Each tick created a new error'
    } finally { [IO.Directory]::Move($heldDir,$pendingDir) }
    Invoke-TrayTick
    $afterGap=Read-TrayStatus
    Assert-Queue ($afterGap.issue -ceq 'none' -and $afterGap.last_issue -ceq 'queue' -and $afterGap.pending -eq 0 -and $afterGap.state -ceq 'failed' -and $afterGap.exit_code -eq $beforeGap.exit_code) 'Recovery incorrectly cleared the real worker failure'
    Write-Output 'Verified Shelf routing, busy status before and after worker launch, and queue recovery without overwriting a real failure.'
    Assert-Queue ([IO.File]::ReadAllText((Join-Path $fixture 'trace')) -ceq 'ss') 'Unexpected task replay'
    Assert-Queue (!$store.Request($waiting,'cancel')) 'Terminal job accepted cancellation'
    # A bad approval stops before creating a Process, but a blocked history
    # rename must not leave the active fields pointing at that failed claim.
    Put-Task 'verify-handoff' '[IO.File]::WriteAllText((Join-Path (Split-Path $PSScriptRoot -Parent) "unexpected-launch"),"")'
    $invalid=$store.Submit('verify-handoff',$false)
    [IO.File]::WriteAllText($store.Marker($invalid,'approve'),'invalid-fixture-approval')
    $blocked=Join-Path $bridge "queue-history/$invalid.failed"
    [void][IO.Directory]::CreateDirectory($blocked)
    Tick-Queue
    Assert-Queue ((Is-State $invalid 'running') -and !$type.GetField('active',$binding).GetValue($tray) -and
        !$type.GetField('activeJob',$binding).GetValue($tray) -and $type.GetField('failedStartClaim',$binding).GetValue($tray)) 'Failed launch left stale active process fields'
    $next=$store.Submit('short',$false)
    Assert-Queue ($store.Request($next,'approve')) 'Fresh approval refused after failed launch'
    Tick-Queue
    Assert-Queue (Is-State $next 'pending') 'Blocked failure publication allowed a later launch'
    # Stop the next job while still in pending. No new script runs.
    Assert-Queue ($store.Request($next,'cancel')) 'Pending Stop refused while retiring failed launch'
    [IO.Directory]::Delete($blocked)
    Wait-Queue {Is-State $invalid 'failed'} 'Failed launch was never published after unlocking history'
    Wait-Queue {Is-State $next 'cancelled'} 'Pending Stop was lost during failed-launch retry'
    Assert-Queue (!(Test-Path -LiteralPath (Join-Path $fixture 'unexpected-launch')) -and
        !$type.GetField('failedStartClaim',$binding).GetValue($tray)) 'Invalid approval ran or failed claim was not retired'

    $modelStop=$store.Submit('short',$false)
    [IO.File]::WriteAllText((Join-Path $bridge 'global-stop.signal'),[DateTime]::UtcNow.ToString('o'))
    Wait-Queue {Is-State $modelStop 'cancelled'} 'Project-local Stop All signal skipped a queued job'
    $future=$store.Submit('short',$false)
    $emergency=$type.GetMethod('EmergencyStopAgents',[Reflection.BindingFlags]'Instance,NonPublic')
    [void]$emergency.Invoke($tray,@())
    [void]$emergency.Invoke($tray,@())
    Assert-Queue (Test-Path -LiteralPath (Join-Path $bridge 'global-stop.signal')) 'Emergency stop did not broadcast to participants'
    Wait-Queue {Is-State $future 'cancelled'} 'Emergency stop skipped a queued job'
    Put-Task 'unresponsive' @'
$project=Split-Path $PSScriptRoot -Parent
[IO.File]::WriteAllText((Join-Path $project 'unresponsive-entered'),'')
Start-Sleep -Seconds 30
[IO.File]::WriteAllText((Join-Path $project 'unresponsive-late-effect'),'')
'@
    $unresponsive=$store.Submit('unresponsive',$true)
    Wait-Queue {Test-Path -LiteralPath (Join-Path $fixture 'unresponsive-entered')} 'Unresponsive worker did not start'
    Assert-Queue ($store.Request($unresponsive,'cancel')) 'Unresponsive worker stop rejected'
    Tick-Queue
    Assert-Queue (Is-State $unresponsive 'stopping') 'Outstanding stop was reported as terminal'
    Wait-Queue {Is-State $unresponsive 'cancelled'} 'Owned-worker fallback did not finish'
    $forced=$store.Snapshot()|Where-Object Id -ceq $unresponsive
    Assert-Queue ($forced.Verification -ceq 'unknown' -and $forced.Reason -ceq 'cleanup_unconfirmed') 'Forced stop falsely confirmed effects'
    Assert-Queue (!(Test-Path -LiteralPath (Join-Path $fixture 'unresponsive-late-effect'))) 'Worker acted after forced stop'
    $sentinel=Join-Path $bridge 'queue-history/leave-me.txt'
    [IO.File]::WriteAllText($sentinel,'fixture')
    $delayed=$store.Submit('short',$false)
    $delayedPath=Join-Path $bridge "pending/$delayed.job"
    [IO.File]::SetLastWriteTimeUtc($delayedPath,[DateTime]::UtcNow.AddDays(-1))
    Start-Sleep -Milliseconds 20
    for($i=0;$i -lt 104;$i++){
        $id=$store.Submit('short',$false)
        $store.Finish((Join-Path $bridge ('pending/'+$id+'.job')),'cancelled')
    }
    # This task was requested before every retained cancellation, but finishes last.
    Start-Sleep -Milliseconds 20
    Assert-Queue ($store.Request($delayed,'approve')) 'Late review failed'
    $store.Finish($delayedPath,'completed')
    $recent=@($store.Snapshot())
    Assert-Queue ($recent.Count -eq 100 -and $recent[0].Id -ceq $delayed -and
        $recent[0].State -ceq 'completed' -and (Test-Path -LiteralPath (Join-Path $bridge "queue-history/$delayed.completed"))) 'Late review vanished at terminal publication'
    Assert-Queue ((Get-ChildItem -LiteralPath (Join-Path $bridge 'queue-history') -File).Count -eq 101) 'History retention exceeded bound or touched unrelated file'
    Assert-Queue (Test-Path -LiteralPath $sentinel) 'Non-receipt removed'
    Assert-Queue (@($store.Snapshot() | Where-Object State -eq 'cancelled').Count -le 100) 'History exceeded display limit'
    Assert-Queue ($store.Snapshot().Count -eq 100) 'Unrelated file consumed a history slot'
    Write-Output 'Queue passed restart recovery, approval, single worker, active and pending cancellation, failure, stop-all and history retention.'
    # Exercise the terminal transition through the normal worker/Tray boundary.
    # These synthetic jobs publish proposed receipts and never touch an editor.
    Put-Task 'agent-background' @'
$project=Split-Path $PSScriptRoot -Parent
$case=[IO.File]::ReadAllText((Join-Path $project 'editor-case'))
$id=[IO.Path]::GetFileNameWithoutExtension($env:REFLEXCORE_QUEUE_MANIFEST)
$run=$env:REFLEXCORE_EDITOR_RUN
if($run -cnotmatch '\A[0-9a-f]{56}\z'){throw 'Missing supervisor attempt'}
if($case -eq 'foreign'){$run='f'*56}
$skill=@{schema='reflexcore.skill.evidence.v1';run_id=$run;skill_id='artifact.verify_saved_text';skill_version=1
    adapter='winforms';adapter_version=1;verifier_version=1;outcome='verified';readback_us=1}
if($case -eq 'version'){$skill.verifier_version=2}
if($case -eq 'wrong-editor'){$skill.adapter='notepad'}
if($case -eq 'malformed'){$skill.Remove('readback_us')}
if($case -eq 'bad-type'){$skill.readback_us='1'}
if($case -eq 'bad-object'){$skill.readback_us=@{}}
$receipt=@{schema='reflexcore.task.receipt.v1';task_id=$id;run_id=$run;stage='goal'
    outcome='verified';verification='verified';reason='verified_goal';skill=$skill}
if($case -eq 'missing'){$receipt.Remove('skill')}
if($case -eq 'contradictory'){$receipt.Remove('skill');$receipt.outcome='unverified'}
$path=Join-Path $project "data/bridge/running/$id.receipt.json"
[IO.File]::WriteAllText($path,($receipt|ConvertTo-Json -Compress))
if($case -eq 'failed-exit'){exit 7}
'@
    foreach($case in 'foreign','version','missing','wrong-editor','malformed','bad-type','bad-object','contradictory','failed-exit','cancel-after-exit','valid'){
        [IO.File]::WriteAllText((Join-Path $fixture 'editor-case'),$case)
        $id=$store.Submit('agent-background',$true)
        Wait-Queue {Test-Path -LiteralPath (Join-Path $bridge "running/$id.job")} 'Editor job did not start'
        if($case -eq 'cancel-after-exit'){
            $process=$type.GetField('active',[Reflection.BindingFlags]'Instance,NonPublic').GetValue($tray)
            Assert-Queue ($process.WaitForExit(10000) -and $process.ExitCode -eq 0) 'Fixture did not publish its candidate result'
            Assert-Queue ($store.Request($id,'cancel')) 'Stop was not accepted before terminal commit'
        }
        $state=if($case -eq 'cancel-after-exit'){'cancelled'}elseif($case -eq 'failed-exit'){'failed'}else{'completed'}
        Wait-Queue {Is-State $id $state} 'Editor attempt did not reach the expected terminal state'
        $entry=$store.Snapshot()|Where-Object Id -ceq $id
        if($case -eq 'valid'){
            Assert-Queue ($entry.Verification -ceq 'verified' -and $entry.Receipt.skill.adapter -ceq 'winforms') 'Matching evidence was lost'
            Assert-Queue (!$store.Request($id,'cancel')) 'Terminal editor accepted a stop request'
        }else{
            Assert-Queue ($entry.Verification -ceq 'unknown' -and !$entry.Receipt.skill) ('Invalid editor evidence advanced: '+$case)
            if($case -eq 'foreign'){Assert-Queue ($entry.Receipt.run_id -cne ('f'*56)) 'Foreign attempt escaped into history'}
        }
    }
    Write-Output 'Editor gate accepted the matching attempt and rejected foreign, incompatible, incomplete and cancelled results.'

    # Exercise process exit before terminal publication without a GUI or timing race.
    # The disposable workers publish real fixture effects and the parent checks them separately.
    $folderWorker=@'
$project=Split-Path $PSScriptRoot -Parent
$id=[IO.Path]::GetFileNameWithoutExtension($env:REFLEXCORE_QUEUE_MANIFEST)
$stage=if($PSCommandPath.EndsWith('verify-handoff.ps1')){'handoff'}else{'rename'}
$case=[IO.File]::ReadAllText((Join-Path $project 'folder-case'))
$receipt=@{schema='reflexcore.task.receipt.v1';task_id=$id;run_id=$id;stage=$stage
    outcome='verified';verification='verified';reason='disk_readback'}
if($case -eq 'failed-result'){
    $receipt.outcome='failed'
    $receipt.verification='not_confirmed'
    $receipt.reason='verification_failed'
    $receipt.metrics=@{model_calls=0}
} elseif($stage -eq 'handoff'){
    $reportPath=Join-Path $project "$id.report.json"
    $report=@{run_id=$id;verdict='Ready'}
    [IO.File]::WriteAllText($reportPath,($report|ConvertTo-Json -Compress))
    $readback=[IO.File]::ReadAllText($reportPath)|ConvertFrom-Json
    if($readback.run_id -cne $id -or $readback.verdict -cne 'Ready'){exit 1}
    if($case -ne 'missing-summary'){
        $receipt.handoff=@{ready=$true;present=1;missing=0;mismatched=0;unreadable=0;changed=0}
    }
    $receipt.metrics=@{model_calls=0}
} elseif($case -eq 'inconsistent'){
    $receipt.reason='rename_completed'
    $receipt.renamed=0
} else {
    $source=Join-Path $project "$id.before"
    $destination=Join-Path $project "$id.after"
    [IO.File]::WriteAllText($source,$id)
    [IO.File]::Move($source,$destination)
    if([IO.File]::Exists($source) -or [IO.File]::ReadAllText($destination) -cne $id){exit 1}
    $receipt.renamed=1
    $receipt.reason='rename_completed'
    if($case -eq 'partial'){
        $receipt.outcome='partial'
        $receipt.verification='unknown'
        $receipt.reason='rename_partial'
    }
}
[IO.File]::WriteAllText((Join-Path $project "data/bridge/running/$id.receipt.json"),($receipt|ConvertTo-Json -Compress))
if($case -eq 'partial'){exit 1}
'@
    Put-Task 'verify-handoff' $folderWorker
    Put-Task 'rename-extensions' $folderWorker
    $activeField=$type.GetField('active',[Reflection.BindingFlags]'Instance,NonPublic')
    $stop=$type.GetMethod('StopJob',[Reflection.BindingFlags]'Instance,NonPublic')
    foreach($case in 'handoff','rename','partial','inconsistent','missing-summary','failed-result'){
        [IO.File]::WriteAllText((Join-Path $fixture 'folder-case'),$case)
        $task=if($case -in 'handoff','missing-summary','failed-result'){'verify-handoff'}else{'rename-extensions'}
        if($task -eq 'verify-handoff'){
            $caseFile=Join-Path $fixture 'folder-case'
            $id=$store.SubmitHandoff($fixture,$caseFile,(Join-Path $fixture 'unused.json'))
        }else{$id=$store.Submit($task,$true)}
        Wait-Queue {Test-Path -LiteralPath (Join-Path $bridge "running/$id.job")} 'Folder worker did not start'
        $process=$activeField.GetValue($tray)
        $code=if($case -eq 'partial'){1}else{0}
        Assert-Queue ($process.WaitForExit(10000) -and $process.ExitCode -eq $code) "Unexpected fixture worker exit: $case"
        if($case -in 'handoff','missing-summary'){
            Assert-Queue ($store.Request($id,'cancel')) 'Handoff Stop refused before terminal publication'
        } elseif($case -in 'rename','partial'){
            if($case -eq 'rename'){
                [QueueDecisionFixture]::WhileBusy($id,[Action]{
                    [void]$stop.Invoke($tray,@())
                    Tick-Queue
                    Assert-Queue (Is-State $id 'running') 'Contended Stop falsely acknowledged or published an exited rename'
                })
                # The next Pump must retry Stop before publishing this finished worker.
            }else{
                [void]$stop.Invoke($tray,@())
                Assert-Queue (Is-State $id 'stopping') 'Tray Stop ignored an exited rename awaiting publication'
            }
        }
        $state=switch($case){
            'inconsistent' {'completed'}
            'failed-result' {'failed'}
            default {'cancelled'}
        }
        Wait-Queue {Is-State $id $state} "Unexpected folder terminal state: $case"
        $row=[ReflexCore.Bridge.QueueStore]::new($fixture).Snapshot()|Where-Object Id -ceq $id
        Assert-Queue (!$store.Request($id,'cancel')) 'Terminal folder job accepted Stop'
        if($case -eq 'inconsistent'){
            Assert-Queue ($row.Verification -ceq 'not_confirmed' -and $null -eq $row.Receipt.renamed) 'Impossible zero-move rename was verified'
            continue
        }
        if($case -eq 'failed-result'){
            Assert-Queue ($row.Receipt.outcome -ceq 'failed') 'Zero process exit overruled the matching worker failure'
            continue
        }
        Assert-Queue ($row.Receipt.outcome -ceq 'cancelled') 'Accepted Stop was not preserved in the receipt'
        if($case -eq 'missing-summary'){
            Assert-Queue ($row.Verification -ceq 'unknown' -and $null -eq $row.Receipt.handoff) 'Incomplete handoff was treated as verified'
            continue
        }
        if($case -eq 'partial'){
            Assert-Queue ($row.Verification -ceq 'unknown' -and $row.Reason -ceq 'cancelled_effect_unknown') 'Partial effect was promoted after cancellation'
        }else{
            Assert-Queue ($row.Verification -ceq 'verified' -and $row.Reason -ceq 'cancelled_effect_verified') 'Matching effect evidence was discarded by Stop'
        }
        if($case -eq 'handoff'){
            $report=[IO.File]::ReadAllText((Join-Path $fixture "$id.report.json"))|ConvertFrom-Json
            Assert-Queue ($report.run_id -ceq $id -and $report.verdict -ceq 'Ready' -and $row.Receipt.handoff.present -eq 1) 'Cancelled handoff effect did not match disk'
        }else{
            Assert-Queue (!(Test-Path -LiteralPath (Join-Path $fixture "$id.before")) -and
                [IO.File]::ReadAllText((Join-Path $fixture "$id.after")) -ceq $id -and $row.Receipt.renamed -eq 1) 'Cancelled rename effect did not match disk'
        }
    }
    Write-Output 'Folder queue preserved accepted post-exit Stop, verified readback and partial evidence without reporting completed success.'
    if($UiaFixture){
        $binaryDir=[IO.Directory]::CreateDirectory((Join-Path $fixture 'target/release'))
        Copy-Item -LiteralPath (Join-Path $root 'target/release/reflexcore.exe') -Destination $binaryDir.FullName
        Copy-Item -LiteralPath (Join-Path $root 'tools/ReflexCore-Fixture.ps1') -Destination (Join-Path $fixture 'tools')
        Copy-Item -LiteralPath (Join-Path $root 'tasks/agent-demo.ps1') -Destination (Join-Path $fixture 'tasks')
        $uia=$store.Submit('agent-demo',$true)
        Wait-Verified $uia
        $result=$store.Snapshot()|Where-Object Id -ceq $uia
        Assert-Queue ($result.Verification -ceq 'verified' -and $result.Reason -ceq 'verified_goal') 'Verified Goal receipt was missing'
        Write-Output 'Owned UIA fixture passed independent output readback and delivered a verified queue receipt.'
    }
    if($UiaFixture){
        Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class ReflexForegroundProbe
{
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
}
"@
        Copy-Item -LiteralPath (Join-Path $root 'tasks/agent-background.ps1') -Destination (Join-Path $fixture 'tasks')
        $foreground=[ReflexForegroundProbe]::GetForegroundWindow()
        Assert-Queue ($foreground -ne [IntPtr]::Zero) 'No foreground window available for the background fixture'
        $id=$store.Submit('agent-background',$true)
        Wait-Queue {
            Assert-Queue ([ReflexForegroundProbe]::GetForegroundWindow() -eq $foreground) 'Foreground changed while the background fixture ran'
            $row=$store.Snapshot()|Where-Object Id -ceq $id
            if($row.State -eq 'failed'){throw ('Background fixture failed: '+$row.Reason)}
            $row.State -ceq 'completed'
        } 'Background fixture did not finish'
        $row=$store.Snapshot()|Where-Object Id -ceq $id
        Assert-Queue ($row.Verification -ceq 'verified' -and $row.Task -ceq 'uia-background') 'Background receipt was not verified'
        Write-Output 'Background UIA fixture verified disk output while the foreground window stayed unchanged at each queue poll.'
    }
    if($AllowInput){
        foreach($file in 'ReflexCore-VisionHost.cs','ReflexCore-VisionLoop.ps1','ReflexCore-SkillMemory.ps1','ReflexCore-NotepadReceipt.ps1'){
            Copy-Item -LiteralPath (Join-Path $root ('tools/'+$file)) -Destination (Join-Path $fixture 'tools')
        }
        Put-Task 'notepad-save' @'
$project=Split-Path $PSScriptRoot -Parent
try{$result=& (Join-Path $project 'tools/ReflexCore-VisionLoop.ps1') -Action DemoNotepad -AllowInput -TestFixture -UnicodeFixture}
catch{
    $stage=switch -Regex ($_.Exception.Message){
        'foreground_unavailable|target_unavailable|ambiguous_target' {$matches[0];break}
        'OS editor identity' {'identify_editor';break}
        'ownership could not' {'editor_owner';break}
        'focus|foreground|identity' {'ownership';break}
        'disk|readback' {'verification';break}
        'empty|editor' {'editor';break}
        'Stopped' {'stop';break}
        default {'other'}
    }
    [IO.File]::WriteAllText((Join-Path $project 'fixture-stage'),$stage)
    throw
}
if(!$result.verified -or $result.schema -cne 'reflexcore.notepad.result.v1'){throw 'Missing disk readback'}
& (Join-Path $project 'tools/ReflexCore-NotepadReceipt.ps1') -Evidence $result.skill
[IO.File]::AppendAllText((Join-Path $project 'evidence'),('verified '+[int]$result.memory_hit+' '+$result.model_calls+[Environment]::NewLine))
'@
        $first=$store.Submit('notepad-save',$true)
        $binaryDir=[IO.Directory]::CreateDirectory((Join-Path $fixture 'target/release'))
        Copy-Item -LiteralPath (Join-Path $root 'target/release/reflexcore.exe') -Destination $binaryDir.FullName
        Copy-Item -LiteralPath (Join-Path $root 'tools/ReflexCore-Fixture.ps1') -Destination (Join-Path $fixture 'tools')
        Copy-Item -LiteralPath (Join-Path $root 'tasks/agent-demo.ps1') -Destination (Join-Path $fixture 'tasks')
        $uia=$store.Submit('agent-demo',$true)
        $second=$store.Submit('notepad-save',$true)
        Wait-Verified $first
        Wait-Verified $uia
        Wait-Verified $second
        $receipts=@($store.Snapshot()|Where-Object {$_.Id -in $first,$second}|ForEach-Object {$_.Receipt})
        Assert-Queue ($receipts.Count -eq 2 -and @($receipts.run_id|Select-Object -Unique).Count -eq 2) 'Expected two distinct editor runs'
        foreach($receipt in $receipts){
            Assert-Queue ($receipt.verification -ceq 'verified' -and $receipt.skill.adapter -ceq 'notepad' -and
                $receipt.skill.run_id -ceq $receipt.run_id -and $receipt.skill.skill_id -ceq 'artifact.verify_saved_text') 'Uncorrelated Notepad receipt'
            $folder=Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'ReflexCore/runtime/fixtures'
            $file=Join-Path $folder ('ReflexCore-VisionLoop-'+$receipt.run_id+'.txt')
            $expected='ReflexCore '+[char]0x0416+[char]0x03A9+[char]::ConvertFromUtf32(0x1f600)
            Assert-Queue ([string]::Equals([IO.File]::ReadAllText($file),$expected,[StringComparison]::Ordinal)) 'Queued Notepad file mismatch'
        }
        $results=[IO.File]::ReadAllLines((Join-Path $fixture 'evidence'))
        Assert-Queue ($results.Count -eq 2 -and $results[0] -cmatch '^verified [01] 0$' -and $results[1] -ceq 'verified 1 0') 'Queued skill memory or readback failed'
        Write-Output 'Queued Rust UIA goal passed. Two Notepad workers verified 2/2 files, reused the saved skill on the second run and made zero model calls.'
        if($VisualCancellation){
            Put-Task 'notepad-visual' @'
$project=Split-Path $PSScriptRoot -Parent
try{
    & (Join-Path $project 'tools/ReflexCore-VisionLoop.ps1') -Action DemoNotepad -Route Visual -AllowInput -TestFixture 6>&1 | ForEach-Object {
        if([string]$_ -ceq '[ReflexCore] Before local inference: owned_editor'){
            [IO.File]::WriteAllText((Join-Path $project 'visual-started'),'')
        }
    }
}catch{
    if($_.Exception.Message -like '*Stopped by operator during local inference*'){
        [IO.File]::WriteAllText((Join-Path $project 'visual-stop-ack'),'')
        exit 2
    }
    throw
}
'@
            $fixturesDir=Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'ReflexCore/runtime/fixtures'
            $prior=@([IO.Directory]::GetFiles($fixturesDir,'ReflexCore-VisionLoop-*.txt'))
            $visual=$store.Submit('notepad-visual',$true)
            Wait-Queue {Test-Path -LiteralPath (Join-Path $fixture 'visual-started')} 'Visual run did not reach inference' 120
            Start-Sleep -Milliseconds 350
            $clock=[Diagnostics.Stopwatch]::StartNew()
            Assert-Queue ($store.Request($visual,'cancel')) 'Visual cancellation rejected'
            Wait-Queue {Is-State $visual 'cancelled'} 'Visual process did not stop' 45
            $new=@([IO.Directory]::GetFiles($fixturesDir,'ReflexCore-VisionLoop-*.txt')|Where-Object {$_ -notin $prior})
            Assert-Queue ($new.Count -eq 1 -and [IO.FileInfo]::new($new[0]).Length -eq 0) 'Expected one empty fixture after cancellation'
            Assert-Queue (Test-Path -LiteralPath (Join-Path $fixture 'visual-stop-ack')) 'Model HTTP request did not observe cancellation'
            Write-Output ('Visual inference cancelled, empty file verified. Request to terminal receipt including model cleanup: '+$clock.ElapsedMilliseconds+' ms.')
        }
    }
}finally{
    if($survivor){
        if(!$survivor.HasExited){$survivor.Kill();$survivor.WaitForExit()}
        $survivor.Dispose()
    }
    if($tray){
        [void]$type.GetMethod('ExitTray',[Reflection.BindingFlags]'Instance,NonPublic').Invoke($tray,@())
        $tray.Dispose()
    }
    $resolved=(Resolve-Path -LiteralPath $fixture).Path
    if([IO.Path]::GetDirectoryName($resolved).TrimEnd('\') -ceq $tempBase.TrimEnd('\') -and [IO.Path]::GetFileName($resolved) -cmatch '^ReflexCore-Queue-[a-f0-9]{32}$'){
        Remove-Item -LiteralPath $resolved -Recurse -Force
    }
}
