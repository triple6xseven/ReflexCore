# Runs inside the disposable Test-Handoff tray fixture.
function Invoke-WorldStateQueueQualification {
    $exe=Join-Path $fixture 'target/release/reflexcore.exe'
    $active=$type.GetField('active',[Reflection.BindingFlags]'Instance,NonPublic')
    $scratch=[IO.Directory]::CreateDirectory((Join-Path $fixture 'scratch')).FullName
    $oldTemp=$env:TEMP
    $oldTmp=$env:TMP
    $env:TEMP=$scratch
    $env:TMP=$scratch

    function New-CopyRequest([string]$name){
        $request=[ReflexCore.Bridge.CompositionInput]::new()
        $request.version=1
        $request.goal='editor.derive_copy'
        $request.editor='winforms-background'
        $request.destination=Join-Path $folder ($name+'.txt')
        $request.suffix=' draft'
        return $request
    }
    function Invoke-OwnedCli([string]$arguments){
        $launch=[Diagnostics.ProcessStartInfo]::new($exe,$arguments)
        $launch.WorkingDirectory=$fixture
        $launch.UseShellExecute=$false
        $launch.CreateNoWindow=$true
        $launch.RedirectStandardOutput=$true
        $launch.RedirectStandardError=$true
        $process=[Diagnostics.Process]::Start($launch)
        try{
            $stdout=$process.StandardOutput.ReadToEndAsync()
            $stderr=$process.StandardError.ReadToEndAsync()
            if(!$process.WaitForExit(15000)){throw 'Owned CLI timed out'}
            $null=$stderr.GetAwaiter().GetResult()
            return @{code=$process.ExitCode; text=$stdout.GetAwaiter().GetResult().TrimEnd()}
        }finally{
            if(!$process.HasExited){$process.Kill();[void]$process.WaitForExit(3000)}
            $process.Dispose()
        }
    }
    function Read-Preview([string]$goal){
        $sourceCount=@([IO.Directory]::GetDirectories($scratch,'ReflexCore-save-*')).Count
        $preview=Invoke-OwnedCli ('world plan matching '+$goal)
        Require ($preview.code -eq 0) 'Read-only World State preview failed'
        $data=$preview.text|ConvertFrom-Json
        Require ($data.foreground_preserved -and $data.model_calls -eq 0 -and $data.samples.Count -eq 1) 'Preview focus, inference or count differed'
        $entry=$data.samples[0]
        Require ($entry.planning.authority -ceq 'inspection_only' -and $entry.applicability -ceq 'current_for_inspection') 'Preview authority or applicability differed'
        $expected='editor.create_document','artifact.verify_saved_text','artifact.derive_text','artifact.verify_derived'
        if($goal -ceq 'derive-copy'){
            Require ($entry.planning.outcome -ceq 'plan_proposed' -and (($entry.planning.route.id -join '|') -ceq ($expected -join '|'))) 'Incorrect preview route'
        }else{
            Require ($entry.planning.outcome -ceq 'goal_already_satisfied' -and $entry.planning.route.Count -eq 0) 'Expected satisfied empty plan'
        }
        Require ($entry.planning.input.truth -and @([IO.Directory]::GetDirectories($scratch,'ReflexCore-save-*')).Count -eq $sourceCount) 'Preview left a source artifact'
        Require ($null -eq $active.GetValue($tray)) 'Preview started a queue worker'
        return @{text=$preview.text; report=$data; bytes=[Text.Encoding]::UTF8.GetByteCount($preview.text)}
    }
    function Confirm-Copy($request,[string]$id){
        $reviewClock=[Diagnostics.Stopwatch]::StartNew()
        $reviewed=$store.ReviewComposition($id)
        $exact=$reviewed|ConvertFrom-Json
        Require ($exact.goal -ceq $request.goal -and $exact.destination -ceq $request.destination -and $exact.editor -ceq $request.editor -and $exact.suffix -ceq $request.suffix) 'Reviewed request differs'
        Require ($store.ApproveComposition($id,$reviewed)) 'Separate synthetic operator approval failed'
        return $reviewClock.Elapsed.TotalMilliseconds
    }
    function Read-ExactBytes([string]$path,[string]$text){
        $actual=[IO.File]::ReadAllBytes($path)
        $expected=[Text.Encoding]::UTF8.GetBytes($text)
        Require ([Convert]::ToBase64String($actual) -ceq [Convert]::ToBase64String($expected)) 'Independent disk readback differs'
    }

    try{
        $previous=[Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
        $historicalReceipt=$null
        for($pair=0;$pair -lt $Sessions;$pair++){
            $order=if($pair%2){'preview','direct'}else{'direct','preview'}
            foreach($arm in $order){
                Write-Output ('WORLD_BEGIN '+$arm)
                $wall=[Diagnostics.Stopwatch]::StartNew()
                $preview=$null
                $request=New-CopyRequest ('pair-'+$pair+'-'+$arm)
                if($arm -ceq 'preview'){$preview=Read-Preview 'derive-copy'}
                $id=$store.SubmitComposition($request)
                Require (!$store.Request($id,'approve')) 'Generic approval bypassed exact review'
                [void]$pump.Invoke($tray,@())
                Require ($null -eq $active.GetValue($tray) -and ![IO.File]::Exists($request.destination)) 'Unapproved request ran'
                $reviewMs=Confirm-Copy $request $id
                $execution=[Diagnostics.Stopwatch]::StartNew()
                [void]$pump.Invoke($tray,@())
                $claim=[IO.File]::ReadAllText((Join-Path $bridge "running/$id.claim.json"))|ConvertFrom-Json
                Require ($claim.task -ceq $id -and $claim.attempt -cmatch '^[a-f0-9]{56}$') 'Missing separately authorized execution attempt'
                $receipt=Terminal-Job $id -Attempt
                $execution.Stop()
                Require ($receipt.outcome -ceq 'verified' -and $receipt.verification -ceq 'verified' -and
                    $receipt.goal -ceq 'editor.derive_copy' -and $receipt.editor -ceq 'winforms-background' -and
                    $receipt.completed_steps -eq 4 -and $receipt.published_outputs -eq 1 -and $receipt.run_id -cmatch '^[a-f0-9]{56}$' -and
                    $claim.attempt -ceq $receipt.run_id -and $previous.Add($receipt.run_id)) 'Bad or duplicate verified receipt'
                $original=Join-Path $scratch ('ReflexCore-save-'+$receipt.run_id+'/saved.txt')
                $verify=[Diagnostics.Stopwatch]::StartNew()
                Read-ExactBytes $original 'ReflexCore verified 010'
                Read-ExactBytes $request.destination 'ReflexCore verified 010 draft'
                $verify.Stop()
                $wall.Stop()
                $history=@([IO.Directory]::GetFiles((Join-Path $bridge 'queue-history'),"$id.*"))
                $historicalReceipt=([IO.File]::ReadAllLines($history[0]))[2]
                $row=[ordered]@{arm=$arm; pair=$pair; outcome='verified'; total_ms=$wall.Elapsed.TotalMilliseconds;
                    synthetic_operator_wait_ms=0; approval_ms=$reviewMs; authorized_execution_ms=$execution.Elapsed.TotalMilliseconds;
                    independent_readback_ms=$verify.Elapsed.TotalMilliseconds;
                    receipt_bytes=[Text.Encoding]::UTF8.GetByteCount($historicalReceipt)}
                if($preview){
                    $row['preview_bytes']=$preview.bytes
                    $row['startup_us']=$preview.report.startup_us[0]
                    $row['preview_timings']=$preview.report.samples[0].timings
                }
                Write-Output ('WORLD_RESULT '+($row|ConvertTo-Json -Depth 8 -Compress))
            }
        }

        $initial=Read-Preview 'derive-copy'
        $restart=Read-Preview 'confirm-expected'
        $proposal=$initial.report.samples[0].planning
        Require ($proposal.revision.session -cne $restart.report.samples[0].planning.revision.session -and
            $proposal.revision.entity.generation -cne $restart.report.samples[0].planning.revision.entity.generation) 'Process restart reused observation identity'
        $request=New-CopyRequest 'refused'
        $id=$store.SubmitComposition($request)
        $review=$store.ReviewComposition($id)
        $originals=@([IO.Directory]::GetDirectories($scratch,'ReflexCore-save-*')).Count
        $fake=$initial.text.Replace('"inspection_only"','"execution_granted"')
        Require ($fake -cne $initial.text) 'Missing diagnostic authority field'
        $fingerprint=$proposal.revision.source_compatibility
        foreach($payload in $initial.text,$fake,$historicalReceipt,$fingerprint){
            Require (!$store.ApproveComposition($id,$payload)) 'A report supplied approval'
            $reportPath=Join-Path $fixture 'replayed-plan.json'
            [IO.File]::WriteAllText($reportPath,$payload)
            Require ((Invoke-OwnedCli ('agent run "'+$reportPath+'" --execute')).code -ne 0) 'Agent accepted a World State report'
        }
        Require ((Invoke-OwnedCli 'agent compose-claimed').code -ne 0) 'Claimed entry point ran without task authority'
        Require (!$store.ApproveComposition($id,($review+' '))) 'Altered exact request was approved'
        [void]$pump.Invoke($tray,@())
        Require ($null -eq $active.GetValue($tray) -and @([IO.Directory]::GetDirectories($scratch,'ReflexCore-save-*')).Count -eq $originals) 'A refusal launched an execution fixture'
        Require ($store.Request($id,'cancel')) 'Pending cancellation failed'
        $cancelled=Terminal-Job $id -Attempt
        Require ($cancelled.outcome -ceq 'cancelled' -and $cancelled.verification -cne 'verified' -and ![IO.File]::Exists($request.destination)) 'Unapproved cancelled request produced an effect'

        $request=New-CopyRequest 'running-cancel'
        $id=$store.SubmitComposition($request)
        $null=Confirm-Copy $request $id
        [void]$pump.Invoke($tray,@())
        $worker=$active.GetValue($tray)
        $running=Join-Path $bridge "running/$id.job"
        $progress=[IO.Path]::ChangeExtension($running,'progress')
        $clock=[Diagnostics.Stopwatch]::StartNew()
        while(![IO.File]::Exists($progress) -and $worker -and !$worker.HasExited -and $clock.Elapsed.TotalSeconds -lt 15){
            Start-Sleep -Milliseconds 10
        }
        Require ($worker -and !$worker.HasExited -and [IO.File]::Exists($progress)) 'No live execution progress before cancellation'
        Require ($store.Request($id,'cancel')) 'Running cancellation failed'
        $cancelled=Terminal-Job $id -Attempt
        Require ($cancelled.outcome -ceq 'cancelled' -and $cancelled.verification -cne 'verified' -and ![IO.File]::Exists($request.destination)) ('Running cancellation published a result: '+$cancelled.outcome)

        $scriptPath=Join-Path $fixture 'tools/ReflexCore-Fixture.ps1'
        $originalScript=[IO.File]::ReadAllBytes($scriptPath)
        $originalText=[IO.File]::ReadAllText($scriptPath)
        $marker='$file.Write($bytes, 0, $bytes.Length)'
        Require ($originalText.Contains($marker)) 'Owned mismatch fault hook missing'
        $request=New-CopyRequest 'wrong-readback'
        $before=@([IO.Directory]::GetDirectories($scratch,'ReflexCore-save-*'))
        try{
            $fault=$originalText.Replace($marker,('$bytes[0] = 0; '+$marker))
            [IO.File]::WriteAllText($scriptPath,$fault)
            $id=$store.SubmitComposition($request)
            $null=Confirm-Copy $request $id
            $failed=Terminal-Job $id -Attempt
            Require ($failed.outcome -ceq 'failed' -and $failed.verification -cne 'verified' -and ![IO.File]::Exists($request.destination)) ('Wrong fixture bytes received a verified outcome: '+$failed.outcome)
            $newSource=@([IO.Directory]::GetDirectories($scratch,'ReflexCore-save-*') | Where-Object {$_ -cnotin $before})
            Require ($newSource.Count -eq 1) 'Missing isolated source from wrong-readback trial'
            $injected=[IO.File]::ReadAllBytes((Join-Path $newSource[0] 'saved.txt'))
            Require ($injected.Length -gt 0 -and $injected[0] -eq 0) 'Wrong-readback fault did not reach disk'
        }finally{
            [IO.File]::WriteAllBytes($scriptPath,$originalScript)
        }
        Write-Output 'WORLD_NEGATIVES separate approval, parser replay, restart, pending and running cancellation, and injected wrong source readback passed'
    }finally{
        $env:TEMP=$oldTemp
        $env:TMP=$oldTmp
    }
}
