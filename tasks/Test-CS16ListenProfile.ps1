#requires -Version 5.1
param([Parameter(Mandatory)][string]$RuntimeRoot)
$ErrorActionPreference='Stop'
$runtime=[IO.Path]::GetFullPath($RuntimeRoot)
$helper=Join-Path $runtime 'tools/Prepare-CS16ListenProfile.ps1'
$manifest=Get-Content -Raw -LiteralPath (Join-Path $runtime 'data/settings/cs16-lobby-build.json') | ConvertFrom-Json
if($manifest.pilot_protocol -ne 1){throw 'Use a staged build with the host-pilot protocol.'}
$temp=[IO.Path]::GetFullPath([IO.Path]::GetTempPath()).TrimEnd('\')
$token=[guid]::NewGuid().ToString('N').Substring(0,12)
$fixture=Join-Path $temp ('rc-listen-'+$token)
$client=Join-Path $fixture 'hl.exe'
$game=Join-Path $fixture 'cstrike'
$map=Join-Path $game 'maps/de_dust2.bsp'
$alias=Join-Path $game 'maps/de_reflex_dust2.bsp'
$engine=Join-Path $env:SystemRoot 'System32/WindowsPowerShell/v1.0/powershell.exe'
function Prepare {
    $result=& $engine -NoLogo -NoProfile -NonInteractive -ExecutionPolicy Bypass -File $helper -Client $client
    return @{code=$LASTEXITCODE;message=($result -join ' ')}
}
New-Item -ItemType Directory -Path $fixture -ErrorAction Stop | Out-Null
try{
    [void][IO.Directory]::CreateDirectory((Split-Path $map -Parent))
    [void][IO.Directory]::CreateDirectory((Join-Path $game 'dlls'))
    [IO.File]::WriteAllText($client,'disposable client identity')
    [IO.File]::WriteAllText((Join-Path $game 'dlls/mp.dll'),'disposable game identity')
    [IO.File]::WriteAllText((Join-Path $game 'liblist.gam'),'game "Counter-Strike"')
    [IO.File]::WriteAllText($map,'different client map')
    if(!$manifest.pilot_movement_sha256){
        $result=Prepare
        if(!$result.code -or $result.message -notlike '*no F9 movement adapter*' -or
            [IO.File]::Exists((Join-Path $game 'userconfig.cfg')) -or [IO.Directory]::Exists((Join-Path $game 'addons/reflexlisten'))){
            throw 'A package without a movement adapter must refuse F9 before writing a profile or bindings.'
        }
        'PASS: missing F9 movement adapter refused before profile and binding changes. No game launched.'
        return
    }
    $longDir=Join-Path $fixture ('long-client-'+'x'*84)
    [void][IO.Directory]::CreateDirectory((Join-Path $longDir 'cstrike/dlls'))
    $longClient=Join-Path $longDir 'hl.exe'
    [IO.File]::Copy($client,$longClient)
    [IO.File]::Copy((Join-Path $game 'dlls/mp.dll'),(Join-Path $longDir 'cstrike/dlls/mp.dll'))
    [IO.File]::Copy((Join-Path $game 'liblist.gam'),(Join-Path $longDir 'cstrike/liblist.gam'))
    $refusal=& $engine -NoLogo -NoProfile -NonInteractive -ExecutionPolicy Bypass -File $helper -Client $longClient
    if(!$LASTEXITCODE -or "$refusal" -notlike '*path is too long*' -or
        (Test-Path -LiteralPath (Join-Path $longDir 'cstrike/userconfig.cfg'))){throw 'Long game paths must be refused before writing client bindings.'}
    $keys=Join-Path $game 'userconfig.cfg'
    $legacy='exec reflexcore-lobby.cfg'+[Environment]::NewLine+'bind F9 rc_lobby_enable'
    [IO.File]::WriteAllText($keys,$legacy)
    [IO.File]::WriteAllText((Join-Path $game 'reflexcore-lobby.cfg'),'bind F9 rc_lobby_enable')
    $original=(Get-FileHash -LiteralPath $map).Hash
    $result=Prepare
    if($result.code -ne 0 -or $result.message -cnotmatch '^([0-9a-f]{64}) de_reflex_dust2$'){
        throw ('Preparation failed. '+$result.message)
    }
    $profileId=$matches[1]
    $reported=& $engine -NoLogo -NoProfile -NonInteractive -ExecutionPolicy Bypass -File $helper -Client $client -ReportClient
    $fields=("$reported").Trim().Split(' ')
    if($LASTEXITCODE -or $fields.Count -ne 3 -or $fields[0] -cne $profileId -or $fields[1] -cne 'de_reflex_dust2' -or
        [Text.Encoding]::UTF8.GetString([Convert]::FromBase64String($fields[2])) -cne $client){throw 'Studio did not receive the exact prepared game identity.'}
    $binding=Get-Content -LiteralPath (Join-Path $game 'reflexcore-lobby.cfg')
    if(!($binding -match '^\s*bind\s+"F9"\s+"rc_pilot"') -or
        ([IO.File]::ReadAllText($keys).TrimEnd() -split '\r?\n')[-1] -ne 'exec reflexcore-lobby.cfg' -or
        !(Get-ChildItem -LiteralPath $game -Filter 'userconfig.cfg.reflex-*.bak' |
            Where-Object { [IO.File]::ReadAllText($_.FullName) -ceq $legacy })){
        throw 'The old F9 configuration was not backed up and superseded on profile preparation.'
    }
    $profilePath=Join-Path $game ('addons/reflexlisten/'+$profileId)
    $identity=@('reflexcore.cs16.listen-profile.v2',$manifest.plugin_sha256.ToLowerInvariant(),$manifest.pilot_movement_sha256.ToLowerInvariant()) -join ':'
    $sha=[Security.Cryptography.SHA256]::Create()
    try{$expected=[BitConverter]::ToString($sha.ComputeHash([Text.Encoding]::ASCII.GetBytes($identity))).Replace('-','')}
    finally{$sha.Dispose()}
    if($profileId -ine $expected -or
        (Get-FileHash -LiteralPath (Join-Path $profilePath 'reflexcore_pilot_mm.dll')).Hash -ine $manifest.pilot_movement_sha256 -or
        !(Select-String -LiteralPath (Join-Path $profilePath 'meta.ini') -SimpleMatch "win32 addons/reflexlisten/$profileId/reflexcore_pilot_mm.dll" -Quiet)){
        throw 'The profile failed to bind the required movement adapter.'
    }
    if((Get-FileHash -LiteralPath $map).Hash -cne $original -or
        (Get-FileHash -LiteralPath $alias).Hash -ine $manifest.map_sha256 -or
        (Get-FileHash -LiteralPath (Join-Path $profilePath 'amxmodx/plugins/reflexcore_lobby.amxx')).Hash -ine $manifest.plugin_sha256){
        throw 'Map or server module mismatch after preparation.'
    }
    # Match the Studio child-process entry point. Desktop clients can inherit
    # a search path with no Windows PowerShell modules, including Get-FileHash.
    $start=[Diagnostics.ProcessStartInfo]::new()
    $start.FileName=$engine
    $start.Arguments='-NoProfile -NonInteractive -ExecutionPolicy Bypass -File "'+$helper+'" -Client "'+$client+'"'
    $start.WorkingDirectory=$runtime
    $start.UseShellExecute=$false
    $start.CreateNoWindow=$true
    $start.EnvironmentVariables['PSModulePath']=Join-Path $fixture 'empty-modules'
    $start.RedirectStandardOutput=$true
    $worker=[Diagnostics.Process]::Start($start)
    try{
        $output=$worker.StandardOutput.ReadToEndAsync()
        if(!$worker.WaitForExit(45000)){throw 'Preparing the unchanged profile timed out.'}
        if($worker.ExitCode -ne 0 -or $output.Result.Trim() -cne ($profileId+' de_reflex_dust2')){
            throw 'Repeated profile preparation depends on inherited developer modules.'
        }
    }finally{
        if(!$worker.HasExited){$worker.Kill();$worker.WaitForExit()}
        $worker.Dispose()
    }
    $config=Join-Path $profilePath 'meta.ini'
    [IO.File]::AppendAllText($config,'changed')
    $result=Prepare
    if($result.code -eq 0 -or $result.message -notlike '*profile has changed*'){throw 'Changed profile accepted.'}
    if(![IO.File]::ReadAllText($config).EndsWith('changed')){throw 'The installer overwrote the changed file.'}
    "PASS: profile $profileId, fresh and repeated preparation, original map preservation, alias and module identity, changed profile refusal. No game launched."
}finally{
    if([IO.Path]::GetDirectoryName([IO.Path]::GetFullPath($fixture)) -ieq $temp -and
        [IO.Path]::GetFileName($fixture) -ceq ('rc-listen-'+$token) -and [IO.Directory]::Exists($fixture)){
        Remove-Item -LiteralPath $fixture -Recurse -Force
    }
}
