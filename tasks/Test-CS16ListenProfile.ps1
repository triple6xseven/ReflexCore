#requires -Version 5.1
param([Parameter(Mandatory)][string]$RuntimeRoot)
$ErrorActionPreference='Stop'
$runtime=[IO.Path]::GetFullPath($RuntimeRoot)
$helper=Join-Path $runtime 'tools/Prepare-CS16ListenProfile.ps1'
$manifest=Get-Content -Raw -LiteralPath (Join-Path $runtime 'data/settings/cs16-lobby-build.json') | ConvertFrom-Json
if($manifest.pilot_protocol -ne 1){throw 'Use a staged build with the host-pilot protocol.'}
$temp=[IO.Path]::GetFullPath([IO.Path]::GetTempPath()).TrimEnd('\')
$token=[guid]::NewGuid().ToString('N')
$fixture=Join-Path $temp ('rc-listen-'+$token)
$client=Join-Path $fixture 'hl.exe'
$game=Join-Path $fixture 'cstrike'
$map=Join-Path $game 'maps/de_dust2.bsp'
$alias=Join-Path $game 'maps/de_reflex_dust2.bsp'
$engine=Join-Path $env:SystemRoot 'System32/WindowsPowerShell/v1.0/powershell.exe'
$profilePath=Join-Path $game ('addons/reflexlisten/'+$manifest.plugin_sha256.ToLowerInvariant())
function Prepare {
    $result=& $engine -NoLogo -NoProfile -NonInteractive -ExecutionPolicy Bypass -File $helper -Client $client
    return @{code=$LASTEXITCODE;message=($result -join ' ')}
}
try{
    [void][IO.Directory]::CreateDirectory((Split-Path $map -Parent))
    [void][IO.Directory]::CreateDirectory((Join-Path $game 'dlls'))
    [IO.File]::WriteAllText($client,'disposable client identity')
    [IO.File]::WriteAllText((Join-Path $game 'dlls/mp.dll'),'disposable game identity')
    [IO.File]::WriteAllText($map,'different client map')
    $original=(Get-FileHash -LiteralPath $map).Hash
    $result=Prepare
    if($result.code -ne 0 -or $result.message -ine ($manifest.plugin_sha256+' de_reflex_dust2')){
        throw ('Preparation failed. '+$result.message)
    }
    if((Get-FileHash -LiteralPath $map).Hash -cne $original -or
        (Get-FileHash -LiteralPath $alias).Hash -ine $manifest.map_sha256 -or
        (Get-FileHash -LiteralPath (Join-Path $profilePath 'amxmodx/plugins/reflexcore_lobby.amxx')).Hash -ine $manifest.plugin_sha256){
        throw 'Map or server module mismatch after preparation.'
    }
    if((Prepare).code -ne 0){throw 'Preparing an unchanged profile failed.'}
    $config=Join-Path $profilePath 'meta.ini'
    [IO.File]::AppendAllText($config,'changed')
    $result=Prepare
    if($result.code -eq 0 -or $result.message -notlike '*profile has changed*'){throw 'Changed profile accepted.'}
    if(![IO.File]::ReadAllText($config).EndsWith('changed')){throw 'The installer overwrote the changed file.'}
    'PASS: fresh and repeated preparation, original map preservation, alias and plugin identity, changed profile refusal. No game launched.'
}finally{
    if([IO.Path]::GetDirectoryName([IO.Path]::GetFullPath($fixture)) -ieq $temp -and
        [IO.Path]::GetFileName($fixture) -ceq ('rc-listen-'+$token) -and [IO.Directory]::Exists($fixture)){
        Remove-Item -LiteralPath $fixture -Recurse -Force
    }
}
