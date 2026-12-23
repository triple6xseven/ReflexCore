#Requires -Version 5.1
# Exercise the real Bridge transport against a local, offline App Server.
$ErrorActionPreference='Stop'
$base=[IO.Directory]::CreateDirectory((Join-Path ([IO.Path]::GetTempPath()) ('reflex-ack-'+[guid]::NewGuid().ToString('N')))).FullName
$oldPath=$env:PATH
$oldLocal=$env:LOCALAPPDATA
try {
    $bin=[IO.Directory]::CreateDirectory((Join-Path $base 'bin')).FullName
    $repo=[IO.Directory]::CreateDirectory((Join-Path $base 'repo')).FullName
    $scripts=[IO.Directory]::CreateDirectory((Join-Path $repo 'tools')).FullName
    $env:LOCALAPPDATA=Join-Path $base 'profile'
    $settings=[IO.Directory]::CreateDirectory((Join-Path $env:LOCALAPPDATA 'ReflexCore')).FullName
    $consent=Join-Path $settings 'codex-usage.v1'
    $mock=Join-Path $bin 'codex.exe'
    Add-Type -Path (Join-Path $PSScriptRoot 'ManagedUsageFixture.cs') -OutputAssembly $mock -OutputType ConsoleApplication -ReferencedAssemblies 'System.Web.Extensions.dll'
    $env:PATH=$bin+[IO.Path]::PathSeparator+$oldPath
    if((Get-Command codex.exe).Source -cne $mock){throw 'Offline CLI fixture not selected'}
    & git -C $repo init -q
    if($LASTEXITCODE){throw 'Offline fixture Git init failed'}
    foreach($name in 'Read-DevUsage.ps1','ReflexCore-DevUsage.ps1','ReflexCore-ManagedEvents.ps1'){
        Copy-Item -LiteralPath (Join-Path $PSScriptRoot "../tools/$name") -Destination $scripts
    }
    $events=Join-Path $repo 'events.txt'
    $receipt=Join-Path $repo '.git/reflex-managed-turn-v1.json'
    foreach($enabled in $false,$true){
        if($enabled){[IO.File]::WriteAllText($consent,('b'*32))}
        foreach($mode in 'preack-rejected','preack-terminal','preack-running'){
            [IO.File]::WriteAllText((Join-Path $repo 'offline.fixture'),$mode)
            [IO.File]::WriteAllText($events,'')
            $result=& (Join-Path $scripts 'Read-DevUsage.ps1') -Action QualifyTurn | ConvertFrom-Json
            $history=[IO.File]::ReadAllLines($events)
            $accepted=$mode -cne 'preack-rejected'
            foreach($state in $result.managed_turn,([IO.File]::ReadAllText($receipt)|ConvertFrom-Json)){
                if($null -eq $state -or $state.thread -cne 'fixture-9' -or $null -ne $state.failure){throw 'Wrong or missing receipt'}
                if($accepted){
                    if($state.turn -cne 'owned' -or $state.state -cne 'completed' -or
                        $state.plan_steps -ne 2 -or $state.plan_completed -ne 1){throw 'Lost an acknowledged observation'}
                }elseif($null -ne $state.turn -or $state.state -cne 'unknown' -or $state.plan_steps -ne 0){
                    throw 'Unacknowledged turn published'
                }
                if($enabled -and $accepted){
                    if($state.total_tokens -ne 17){throw 'Lost consenting acknowledged token count'}
                }elseif($null -ne $state.total_tokens){throw 'Recorded tokens without consent or acknowledgement'}
            }
            $expected=@('start','initialize','initialized','thread/start','thread/read','turn/start')
            if($enabled -and $accepted){$expected+='account/rateLimits/read'}
            if(($history -join ',') -cne ($expected -join ',')){throw 'Unexpected offline wire methods'}
        }
    }
    'PASS: early events correlated with the start response, including rejection and opt-out.'
} finally {
    $env:PATH=$oldPath
    $env:LOCALAPPDATA=$oldLocal
    Remove-Item -LiteralPath $base -Recurse -Force
}
