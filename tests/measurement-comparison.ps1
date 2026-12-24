# Exercise the operator's read-only comparison with only disposable session files.
$ErrorActionPreference='Stop'
$before=$env:LOCALAPPDATA
$env:LOCALAPPDATA=Join-Path ([IO.Path]::GetTempPath()) ('reflex-compare-'+[Guid]::NewGuid().ToString('N'))
$dir=Join-Path $env:LOCALAPPDATA 'ReflexCore/diagnostics/measurement-lab'
$compare=Join-Path (Split-Path $PSScriptRoot -Parent) 'tools/Compare-ReflexBench.ps1'
function Save-Sample([int]$index,[hashtable]$changes){
    $id=$index.ToString('x16')
    $record=@{
        schema='reflexcore.benchmark.session.v1';session=$id;task='windows-uia-fixture-goal-v1'
        fixture_sha256='a'*64;rust_sha256='b'*64;worker='disposable';warmups=1
        measured_runs=5;success=5;failed=0;p50_ms=100;p95_ms=110
    }
    foreach($key in $changes.Keys){
        if($null -eq $changes[$key]){$record.Remove($key)}else{$record[$key]=$changes[$key]}
    }
    $path=Join-Path $dir ("session-$id.json")
    [IO.File]::WriteAllText($path,($record|ConvertTo-Json -Compress))
    [IO.File]::SetLastWriteTimeUtc($path,([DateTime]::UtcNow.Date.AddSeconds($index)))
}
function Compare-Output { (& $compare *>&1 | Out-String) }
try{
    [void][IO.Directory]::CreateDirectory($dir)
    Save-Sample 1 @{}
    foreach($mismatch in @(@{worker='session'},@{worker=$null},@{warmups=0},@{warmups=$null},@{fixture_sha256='c'*64},@{task='windows-uia-fixture-20-actions-v1'})){
        $mismatch.p50_ms=10
        Save-Sample 2 $mismatch
        if((Compare-Output) -match 'p50 change'){throw 'Mixed or incomplete configurations produced a speed comparison.'}
    }
    # The newest prior session is incompatible; the older one is comparable.
    Save-Sample 2 @{worker='session';p50_ms=50}
    Save-Sample 3 @{p50_ms=90}
    $result=Compare-Output
    if($result -notmatch 'p50 change = -10%' -or $result -notmatch 'disposable'){throw 'Did not compare the matching worker baseline.'}
    foreach($bad in @(@{failed=1;success=4},@{failed=1},@{success=0;measured_runs=0},@{p50_ms=-2},@{p95_ms=20},@{p50_ms='90'},@{measured_runs=$null;success=$null})){
        Save-Sample 3 $bad
        if((Compare-Output) -match 'p50 change'){throw 'Missing, inconsistent, or failed measurements produced a speed comparison.'}
    }
    # Even successful sessions are not comparable with too few or unequal runs,
    # or unidentifiable executables. Keep observational summaries visible.
    function Assert-Withheld([string]$reason){
        $result=Compare-Output
        if($result -match 'p50 change' -or $result -notmatch 'Before:' -or $result -notmatch 'After:'){
            throw "$reason produced a speed comparison or lost its observational summary."
        }
    }
    foreach($count in 2,4){
        Save-Sample 1 @{measured_runs=$count;success=$count}
        Save-Sample 3 @{measured_runs=$count;success=$count;p50_ms=10}
        Assert-Withheld "$count-run pilot"
    }
    Save-Sample 1 @{}
    Save-Sample 3 @{measured_runs=6;success=6;p50_ms=10}
    Assert-Withheld 'Unequal run counts'
    foreach($badHash in @($null,'not-a-hash',(('b'*64)+"`n"))){
        Save-Sample 1 @{}
        Save-Sample 3 @{rust_sha256=$badHash;p50_ms=10}
        Assert-Withheld 'Unknown candidate executable'
        Save-Sample 1 @{rust_sha256=$badHash}
        Save-Sample 3 @{p50_ms=10}
        Assert-Withheld 'Unknown baseline executable'
    }
    Save-Sample 1 @{measured_runs=6;success=6}
    Save-Sample 3 @{measured_runs=6;success=6;p50_ms=90;rust_sha256='C'*64}
    if((Compare-Output) -notmatch 'p50 change = -10%'){throw 'Qualified equal-size sessions were not compared.'}
    Save-Sample 1 @{worker=$null}
    Save-Sample 2 @{worker=$null}
    Save-Sample 3 @{worker=$null}
    if((Compare-Output) -match 'p50 change'){throw 'Two legacy summaries fabricated matching worker identity.'}
    Write-Host '[ReflexCore] Measurement Lab comparison contract passed.'
}finally{
    try{if([IO.Directory]::Exists($env:LOCALAPPDATA)){[IO.Directory]::Delete($env:LOCALAPPDATA,$true)}}finally{$env:LOCALAPPDATA=$before}
}
