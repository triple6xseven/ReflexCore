#requires -Version 5.1
param([ValidateRange(1,10)][int]$Runs=3)
$ErrorActionPreference='Stop'
$repo=Split-Path $PSScriptRoot -Parent
Push-Location $repo
try {
    $exe=(Resolve-Path 'target/release/reflexcore.exe').Path
    $descriptor=Get-Content 'examples/discover-document-preview.json' -Raw
    $candidate=$descriptor | & $exe learning discover
    if($LASTEXITCODE){throw 'Discovery fixture unavailable'}
    $previous=@()
    $candidateHash=$null
    for($i=0;$i -lt $Runs;$i++){
        $watch=[Diagnostics.Stopwatch]::StartNew()
        $launch=[Diagnostics.ProcessStartInfo]::new($exe,'learning qualify')
        $launch.WorkingDirectory=$repo
        $launch.UseShellExecute=$false
        $launch.CreateNoWindow=$true
        $launch.RedirectStandardInput=$true
        $launch.RedirectStandardOutput=$true
        $launch.RedirectStandardError=$true
        $proc=[Diagnostics.Process]::Start($launch)
        $peak=0L
        try{
            $output=$proc.StandardOutput.ReadToEndAsync()
            $errors=$proc.StandardError.ReadToEndAsync()
            $proc.StandardInput.Write($candidate)
            $proc.StandardInput.Close()
            while(!$proc.WaitForExit(15)){
                if($watch.ElapsedMilliseconds -gt 30000){throw 'Qualification deadline exceeded'}
                $proc.Refresh()
                try{$peak=[Math]::Max($peak,$proc.PrivateMemorySize64)}catch [InvalidOperationException]{}
            }
            if($proc.ExitCode){throw $errors.GetAwaiter().GetResult()}
            $json=$output.GetAwaiter().GetResult()
            $cpu=$proc.TotalProcessorTime.TotalMilliseconds
        }finally{
            if(!$proc.HasExited){$proc.Kill();[void]$proc.WaitForExit(5000)}
            $proc.Dispose()
        }
        $reply=$json|ConvertFrom-Json
        if($reply.schema -cne 'reflexcore.discovery.qualification.v1' -or $reply.admission_authority -ne $false -or
           $reply.model_calls -ne 0 -or $reply.matching.outcome -ne 'verified' -or
           $reply.mismatching.outcome -ne 'mismatch_rejected' -or
           $reply.matching.run_id -cne $reply.run_id -or $reply.mismatching.run_id -cne $reply.run_id -or
           $reply.candidate_sha256 -cnotmatch '^[a-f0-9]{64}$'){
            throw 'Unexpected qualification contract'
        }
        if($candidateHash -and $reply.candidate_sha256 -cne $candidateHash){throw 'Candidate fingerprint changed'}
        $candidateHash=$reply.candidate_sha256
        foreach($id in $reply.run_id,$reply.matching_trial_id,$reply.mismatching_trial_id){
            if($id -cnotmatch '^[a-f0-9]{56}$' -or $previous -ccontains $id){throw 'Run identity reused'}
            $previous+= $id
            if(Test-Path -LiteralPath (Join-Path ([IO.Path]::GetTempPath()) "ReflexCore-save-$id")){
                throw 'Synthetic fixture artifact not cleaned'
            }
        }
        [pscustomobject]@{wall_ms=$watch.ElapsedMilliseconds;root_cpu_ms=$cpu;root_sampled_private_bytes=$peak;qualification_us=$reply.elapsed_us;
            matching_us=$reply.matching.readback_us;mismatching_us=$reply.mismatching.readback_us}
    }
}finally{Pop-Location}
