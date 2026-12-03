#requires -Version 5.1
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Server,
    [Parameter(Mandatory)][string]$EvidenceDirectory,
    [switch]$AllowOwnedFixture,
    [switch]$RecoveryObstruction,
    [switch]$CompileOnly,
    [ValidateRange(1024,65535)][int]$Port=27174
)
$ErrorActionPreference='Stop'
if(!$AllowOwnedFixture){throw 'Use -AllowOwnedFixture with the prepared offline server.'}
$clock=[Diagnostics.Stopwatch]::StartNew()
$planned=if($RecoveryObstruction){4}else{24}
$deadline=if($RecoveryObstruction){175}else{420}
if($CompileOnly -and !$RecoveryObstruction){throw 'CompileOnly requires RecoveryObstruction'}
$root=Split-Path $PSScriptRoot -Parent
$assets=Join-Path $root 'games/cs16-practice'
. (Join-Path $PSScriptRoot 'CS16PracticeResources.ps1')
$serverPath=(Resolve-Path -LiteralPath $Server).ProviderPath
if((Split-Path $serverPath -Leaf) -ine 'hlds.exe'){throw 'Choose the owned HLDS executable.'}
$original=Split-Path $serverPath -Parent
if((Get-Process hlds -ErrorAction SilentlyContinue | Where-Object Path -eq $serverPath) -or
   (Get-NetUDPEndpoint -LocalPort $Port -ErrorAction SilentlyContinue)){throw 'The server or loopback fixture port is in use.'}
$game=Join-Path $original 'cstrike'
$map=Join-Path $game 'maps/de_dust2.bsp'
$yapb=Join-Path $game 'addons/yapb/bin/yapb.dll'
$oldLobby=Join-Path $game 'addons/reflex-lobby'
if(!(Test-Path -LiteralPath (Join-Path $game 'rc-practice.cfg')) -or
    (Get-FileHash $map).Hash -cne '15945389528D113562EDE0A2C80647EBFA799079ED1C05A25379BCF84E4E9286' -or
    (Get-FileHash $yapb).Hash -cne '7F4C2F661E8F177FB3AA14B54FE370482C74A00AF432C884CB928B76CDDF4504'){
    throw 'The Dust II fixture or pinned YaPB dependency differs.'
}
$stage=Join-Path (Resolve-Path $env:TEMP).Path ('rc-ap-'+[guid]::NewGuid().ToString('N').Substring(0,8))
$report=Join-Path ([IO.Directory]::CreateDirectory($EvidenceDirectory).FullName) $(if($RecoveryObstruction){'recovery-obstruction.json'}else{'approach-collection.json'})
$resources=Join-Path (Split-Path $report) 'acquisition-resources.jsonl'
function Record-Resources([string]$Phase, [int[]]$OwnedIds = @()) {
    $sample=Get-PracticeResourceSample $Phase $clock $OwnedIds
    [IO.File]::AppendAllText($resources, (($sample | ConvertTo-Json -Compress -Depth 6)+[Environment]::NewLine))
    $sample
}
# Allow a short stability check to refuse admission before a campaign is charged.
for($i=0;$i -lt 5;$i++){
    Assert-PracticeAdmission (Record-Resources 'preflight') -Preflight
    if($i -lt 4){Start-Sleep -Seconds 2}
}
# Reserve this campaign before copying the server or launching any fixture.
# A crash leaves the reservation in place for reconciliation.
$reservation=Join-Path (Split-Path $report) 'acquisition.owner'
$charged=[IO.File]::Open($reservation,[IO.FileMode]::CreateNew,[IO.FileAccess]::Write,[IO.FileShare]::Read)
$charged.Dispose()
if(Test-Path -LiteralPath $report){throw 'Choose a new evidence directory.'}
$data=[ordered]@{
    schema='reflexcore.cs16.practice-collection.v1'; state='preparing'; acquisition_only=!$RecoveryObstruction; planned=$planned
    placed=0; terminal=0; retained=0; damage_events=0; plants=0; minimum_available_mib=$null
    minimum_commit_mib=$null; server_peak_working_mib=0
    server_peak_private_mib=0; server_cpu_s=$null; spent_s=0; fixture_module_sha256=$null
}
function Save-Report {
    $data.spent_s=[math]::Round($clock.Elapsed.TotalSeconds,2)
    Write-PracticeReceipt $report $data
}
function Check-Headroom {
    $memory=Get-PracticeHeadroom
    if($null -eq $data.minimum_available_mib -or $memory.available_mib -lt $data.minimum_available_mib){
        $data.minimum_available_mib=$memory.available_mib
    }
    $commit=$memory.commit_free_mib
    if($null -eq $data.minimum_commit_mib -or $commit -lt $data.minimum_commit_mib){
        $data.minimum_commit_mib=$commit
    }
    if($memory.available_mib -lt 1536 -or $commit -lt 2048){
        $null=Record-Resources 'hard-floor'
        throw "Resource floor reached: available RAM $($memory.available_mib)/1536 MiB, commit headroom $commit/2048 MiB."
    }
}
$process=$null
try{
    Save-Report
    Check-Headroom
    $serverStage=Join-Path $stage 's'
    $copyArgs='"'+$original+'" "'+$serverStage+'" /E /XJ /R:0 /W:0 /NFL /NDL /NJH /NJS /NP /XF qconsole.log /XD logs learning'
    $copy=Start-Process -FilePath (Join-Path $env:SystemRoot 'System32/robocopy.exe') -ArgumentList $copyArgs -WindowStyle Hidden -PassThru
    try {
        $copyDeadline=[Math]::Min($deadline,$clock.Elapsed.TotalSeconds+90)
        while(!$copy.WaitForExit(2000)){
            Assert-PracticeAdmission (Record-Resources 'setup-copy' @($copy.Id))
            Check-Headroom
            if($clock.Elapsed.TotalSeconds -ge $copyDeadline){throw 'The disposable server copy reached its deadline.'}
        }
        if($copy.ExitCode -gt 7){throw 'Could not stage the disposable server.'}
    }finally{
        if(!$copy.HasExited){$copy.Kill();[void]$copy.WaitForExit(3000)}
        $copy.Dispose()
    }
    if($clock.Elapsed.TotalSeconds -ge $deadline){throw 'Setup exhausted the practice allocation.'}
    $newGame=Join-Path $serverStage 'cstrike'
    $lobby=Join-Path $newGame 'addons/reflex-lobby'
    $routeHashes=@(0..3|ForEach-Object {(Get-FileHash -LiteralPath (Join-Path $lobby ('route'+$_+'.txt'))).Hash.ToLowerInvariant()})
    $poolA=Get-Content -LiteralPath (Join-Path $oldLobby 'route0.txt')
    $poolB=Get-Content -LiteralPath (Join-Path $oldLobby 'route1.txt')
    if($poolA.Count -lt 21 -or $poolB.Count -lt 36){throw 'The fixed practice starts require the qualified route geometry.'}
    $starts=@($poolA[9..20]|ForEach-Object {'0 '+$_})
    $starts+=@($poolB[23..34]|ForEach-Object {'1 '+$_})
    $withheld=@($poolA[2..7]|ForEach-Object {'0 '+$_})
    $withheld+=@($poolB[11..16]|ForEach-Object {'1 '+$_})
    if(@($starts+$withheld | Select-Object -Unique).Count -ne 36){throw 'Practice and withheld starts must be distinct.'}
    [IO.File]::WriteAllLines((Join-Path $lobby 'practice-starts.txt'),[string[]]$starts,[Text.Encoding]::ASCII)
    [IO.File]::WriteAllLines((Join-Path (Split-Path $report) 'withheld-starts.txt'),[string[]]$withheld,[Text.Encoding]::ASCII)
    $data.starts_sha256=(Get-FileHash (Join-Path $lobby 'practice-starts.txt')).Hash
    $data.withheld_starts_sha256=(Get-FileHash (Join-Path (Split-Path $report) 'withheld-starts.txt')).Hash
    $data.stage=$stage
    $session=[guid]::NewGuid().ToString('N')
    $data.session=$session
    $stageSources=[IO.Directory]::CreateDirectory((Join-Path $stage 'src')).FullName
    foreach($part in 'actor','learning','navigation'){Copy-Item -LiteralPath (Join-Path $assets ("reflexcore_lobby_$part.inc")) -Destination $stageSources}
    $source=[IO.File]::ReadAllText((Join-Path $assets 'reflexcore_lobby.sma'))
    $hook='register_srvcmd("rc_lobby_probe","probe_lobby");'
    if(!$source.Contains($hook)){throw 'Missing fixture registration point.'}
    $registration=if($RecoveryObstruction){'register_srvcmd("rc_approach_practice","recovery_obstruction");'}else{'register_srvcmd("rc_approach_practice","approach_practice");'}
    $fixture=if($RecoveryObstruction){'recovery_obstruction.inc'}else{'observe_approaches.inc'}
    if($RecoveryObstruction){
        Copy-Item -LiteralPath (Join-Path $root 'docs/CS16-RECOVERY-OBSTRUCTION.md') -Destination (Join-Path (Split-Path $report) 'protocol.md')
        $data.protocol_sha256=(Get-FileHash (Join-Path (Split-Path $report) 'protocol.md')).Hash
        $data.controller_head=(& git -C $root rev-parse HEAD)
        $data.obstruction_protocol=3
        $data.engine_sha256=(Get-FileHash (Join-Path $serverStage "hlds.exe")).Hash
        $data.engine_library_sha256=(Get-FileHash (Join-Path $serverStage "swds.dll")).Hash
        $data.engine_game_sha256=(Get-FileHash (Join-Path $newGame "dlls/mp.dll")).Hash
        $data.map_sha256=(Get-FileHash $map).Hash
        foreach($pair in @(
            @{part='actor'; old='        tactical_goal(team,origin,eye,now);'; new='        if(!recovery_probe_route(origin,now)) tactical_goal(team,origin,eye,now);'},
            @{part='actor'; old='    new Float:delta=angle_delta(motor_heading,g_yaw);'; new=('    recovery_probe_adjust(origin,now,speed,motor_heading);'+[Environment]::NewLine+'    new Float:delta=angle_delta(motor_heading,g_yaw);')},
            @{part='actor'; old='    engfunc(EngFunc_RunPlayerMove,g_reflex,angles,floatcos(delta,degrees)*speed,'; new=('    recovery_probe_motor(origin,speed,motor_heading);'+[Environment]::NewLine+'    recovery_probe_before(origin,floatcos(delta,degrees)*speed,-floatsin(delta,degrees)*speed,now);'+[Environment]::NewLine+'    engfunc(EngFunc_RunPlayerMove,g_reflex,angles,floatcos(delta,degrees)*speed,')},
            @{part='actor'; old='    if((buttons&IN_ATTACK) && active_item && weapon!=CSW_C4){'; new=('    recovery_probe_after();'+[Environment]::NewLine+'    if((buttons&IN_ATTACK) && active_item && weapon!=CSW_C4){')},
            @{part='navigation'; old='        if(successor!=NAV_NONE'; new='        if(recovery_probe_allow_repair() && successor!=NAV_NONE'}
        )){
            $target=Join-Path $stageSources ('reflexcore_lobby_'+$pair.part+'.inc')
            $body=[IO.File]::ReadAllText($target)
            if(([regex]::Matches($body,[regex]::Escape($pair.old))).Count -ne 1){throw 'Changed obstruction fixture hook'}
            [IO.File]::WriteAllText($target,$body.Replace($pair.old,$pair.new))
        }
    }
    $source=$source.Replace($hook,$hook+$registration)+
        [Environment]::NewLine+[IO.File]::ReadAllText((Join-Path $assets ('fixtures/'+$fixture)))
    $pawn=Join-Path $stageSources 'reflexcore_lobby.sma'
    [IO.File]::WriteAllText($pawn,$source,[Text.UTF8Encoding]::new($false))
    $compiler=Join-Path $newGame 'addons/amxmodx/scripting/amxxpc.exe'
    $module=Join-Path $newGame 'addons/amxmodx/plugins/reflexcore_lobby.amxx'
    $compilerRoot=Split-Path $compiler -Parent
    $args=@(('"'+$pawn+'"'),('"-i'+(Join-Path $compilerRoot 'include')+'"'),('"-i'+$stageSources+'"'),('"-o'+$module+'"'))
    $build=Start-Process -FilePath $compiler -ArgumentList $args -WorkingDirectory $compilerRoot -WindowStyle Hidden -PassThru
    try{
        $null=Record-Resources 'setup-pawn-compile' @($build.Id)
        $buildBudget=[int][Math]::Max(0,[Math]::Min(20000,($deadline-$clock.Elapsed.TotalSeconds)*1000))
        if(!$build.WaitForExit($buildBudget) -or $build.ExitCode -ne 0 -or !(Test-Path -LiteralPath $module)){
            throw 'The campaign fixture did not compile.'
        }
    }finally{
        if(!$build.HasExited){$build.Kill();[void]$build.WaitForExit(3000)}
        $build.Dispose()
    }
    $data.fixture_module_sha256=(Get-FileHash -LiteralPath $module).Hash.ToLowerInvariant()
    if($CompileOnly){$data.state='compiled_only';Save-Report;Get-Content -LiteralPath $report;return}
    $sha=[Security.Cryptography.SHA256]::Create()
    try{$routes=([BitConverter]::ToString($sha.ComputeHash([Text.Encoding]::ASCII.GetBytes(($routeHashes -join ':'))))).Replace('-','').ToLowerInvariant()}
    finally{$sha.Dispose()}
    [IO.File]::WriteAllText((Join-Path $lobby 'learning-map.txt'),(Get-FileHash $map).Hash.ToLowerInvariant(),[Text.Encoding]::ASCII)
    [IO.File]::WriteAllText((Join-Path $lobby 'learning-routes.txt'),$routes,[Text.Encoding]::ASCII)
    [IO.File]::WriteAllText((Join-Path $lobby 'learning-session.txt'),$session,[Text.Encoding]::ASCII)
    [IO.File]::WriteAllText((Join-Path $lobby 'learning-behavior.txt'),$data.fixture_module_sha256,[Text.Encoding]::ASCII)
    $learning=[IO.Directory]::CreateDirectory((Join-Path $lobby 'learning')).FullName
    [IO.File]::WriteAllText((Join-Path $learning 'mode.txt'),$(if($RecoveryObstruction){'off'}else{'observe'}),[Text.Encoding]::ASCII)
    [IO.File]::WriteAllLines((Join-Path $newGame 'rc-approach.cfg'),[string[]]@(
        'sv_lan 1','rc_practice_enabled 0','mp_autoteambalance 0','mp_limitteams 0','mp_freezetime 1',
        'mp_logdetail 3','mp_startmoney 16000','yb_quota 0','log on','rc_approach_practice'))
    Check-Headroom
    if($clock.Elapsed.TotalSeconds -ge $deadline){throw 'Setup exhausted the practice allocation.'}
    $env:SteamAppId='10';$env:SteamGameId='10'
    $argsLine="-console -game cstrike -nomaster -insecure -condebug -dll addons/metamod/dlls/metamod.dll +localinfo mm_pluginsfile addons/reflex-lobby/meta.ini +localinfo amxx_cfg addons/reflex-lobby/core.ini +localinfo amxx_plugins addons/reflex-lobby/plugins.ini +ip 127.0.0.1 +sv_lan 1 -port $Port +maxplayers 8 +servercfgfile rc-approach.cfg +map de_dust2"
    $process=Start-Process -FilePath (Join-Path $serverStage 'hlds.exe') -ArgumentList $argsLine -WorkingDirectory $serverStage -WindowStyle Hidden -PassThru
    $log=Join-Path $serverStage 'qconsole.log'
    $listenerVerified=$false
    $nextResourceSample=0
    $data.state='running'
    Save-Report
    do{
        Start-Sleep -Milliseconds 850
        if(Test-Path -LiteralPath (Join-Path (Split-Path $report) 'stop.signal')){throw 'The practice collector was stopped.'}
        if($process.HasExited){throw 'The owned practice server exited.'}
        Check-Headroom
        if($clock.Elapsed.TotalSeconds -ge $nextResourceSample){
            Assert-PracticeAdmission (Record-Resources 'fixture' @($process.Id))
            $nextResourceSample=$clock.Elapsed.TotalSeconds+4
        }
        $process.Refresh()
        $data.server_peak_working_mib=[math]::Round([Math]::Max($process.WorkingSet64/1MB,$data.server_peak_working_mib),2)
        $data.server_peak_private_mib=[math]::Round([Math]::Max($process.PrivateMemorySize64/1MB,$data.server_peak_private_mib),2)
        $data.server_cpu_s=$process.TotalProcessorTime.TotalSeconds
        if(!(Test-Path -LiteralPath $log)){continue}
        $stream=[IO.File]::Open($log,'Open','Read','ReadWrite')
        try{
            if($stream.Length -gt 4194304){throw 'Practice log exceeded its read bound.'}
            $reader=[IO.StreamReader]::new($stream)
            $text=$reader.ReadToEnd()
        }finally{$stream.Dispose()}
        $listeners=@(Get-NetUDPEndpoint -OwningProcess $process.Id -LocalPort $Port -ErrorAction SilentlyContinue)
        if($listeners.Count -and ($listeners.Count -ne 1 -or $listeners[0].LocalAddress -ne '127.0.0.1')){
            throw 'Practice is outside the private loopback boundary.'
        }
        if($listeners.Count -eq 1){$listenerVerified=$true}
        if($RecoveryObstruction){
            $data.placed=[regex]::Matches($text,"RC_RO_OPEN $session [1-4] ").Count
            $data.terminal=[regex]::Matches($text,"RC_RO_END $session [1-4] ").Count
            $complete=$text -match "RC_RO_COMPLETE $session 4"
            $data.diagnostic_passed=$text -match "RC_ROD_ADMITTED $session"
            $refused=[regex]::Match($text,"RC_ROD_REFUSED $session ([a-z_]+)")
            if($refused.Success){
                $data.diagnostic_refusal=$refused.Groups[1].Value
                break
            }
            Save-Report
            continue
        }
        $complete=$text -match 'RC_PRACTICE_COMPLETE 24'
        $data.placed=[regex]::Matches($text,'RC_PRACTICE_START \d+ \d+ \d+').Count
        $data.terminal=[regex]::Matches($text,'RC_PRACTICE_TERMINAL \d+ placed=').Count
        $data.damage_events=[regex]::Matches($text,'"ReflexCore<[^"\r\n]+" attacked ').Count
        $data.plants=[regex]::Matches($text,'"ReflexCore<[^"\r\n]+" triggered "Planted_The_Bomb"').Count
        $rows=Join-Path $learning 'approaches-v2.tsv'
        if(Test-Path -LiteralPath $rows){$data.retained=@(Get-Content -LiteralPath $rows).Count}
        Save-Report
    }while(!$complete -and $clock.Elapsed.TotalSeconds -lt $deadline)
    $data.listener_verified=$listenerVerified
    $data.state=if($listenerVerified -and $RecoveryObstruction -and $data.diagnostic_refusal){'obstruction_diagnostic_refused'}
        elseif($listenerVerified -and $data.terminal -eq $planned -and $complete){if($RecoveryObstruction){'obstruction_captured'}else{'collection_complete'}}
        else{'incomplete'}
} catch {
    try{
        $ids=if($process -and !$process.HasExited){@($process.Id)}else{@()}
        $null=Record-Resources 'interrupted' $ids
    }catch{Write-Warning 'The final resource sample was unavailable.'}
    $data.state='failed'
    $data.reason=$_.Exception.Message
    throw
} finally {
    if($process){try{if(!$process.HasExited){$process.Kill();[void]$process.WaitForExit(3000)}}finally{$process.Dispose()}}
    try{$null=Record-Resources 'cleanup'}catch{Write-Warning 'Cleanup resource sample was unavailable.'}
    Save-Report
}
Get-Content -LiteralPath $report
