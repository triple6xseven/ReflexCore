[CmdletBinding()]
param()
$ErrorActionPreference='Stop'
$root=Split-Path $PSScriptRoot -Parent
$profileDir=Join-Path ([IO.Path]::GetTempPath()) ('Reflex-Widget-Writers-'+[guid]::NewGuid().ToString('N'))
[void][IO.Directory]::CreateDirectory($profileDir)
$oldProfile=$env:REFLEXCORE_COMPANION_DIRECTORY
$oldStudio=$env:REFLEX_FIXTURE_STUDIO
$holder=$null
try{
    $env:REFLEXCORE_COMPANION_DIRECTORY=$profileDir
    $env:REFLEX_FIXTURE_STUDIO=Join-Path $root 'ui/bin/Release/net48/ReflexCore.Studio.dll'
    $rendererHost=Join-Path $root 'tools/bin/Release/net48/ReflexCore.StudioHost.exe'
    $worker=Join-Path $profileDir 'worker.exe'
    $sources=@('Queue','Supervisor','Tray','ExtensionRename','ResourceCounters','Companion','WidgetPreferences','CompanionHost','MenuStyle') |
        ForEach-Object {Join-Path $root ("tools/ReflexCore-"+$_+".cs")}
    $sources+=Join-Path $PSScriptRoot 'WidgetWriteWorker.cs'
    $compiler=Join-Path ([Runtime.InteropServices.RuntimeEnvironment]::GetRuntimeDirectory()) 'csc.exe'
    & $compiler /nologo /target:exe ("/out:"+$worker) /reference:System.Windows.Forms.dll,System.Drawing.dll,System.Core.dll,System.Management.dll,System.Web.Extensions.dll @sources
    if($LASTEXITCODE -ne 0){throw 'Settings fixture did not compile.'}
    $path=Join-Path $profileDir 'settings.json'
    $seed='{"unchanged":"sentinel","classic_gpu_names":true,"fps":30}'
    [IO.File]::WriteAllText($path,$seed)
    [IO.File]::WriteAllText((Join-Path $profileDir 'fixture-owned'),'')
    function Run($exe,[string[]]$arguments,$expected){
        $p=Start-Process -FilePath $exe -ArgumentList $arguments -WindowStyle Hidden -PassThru
        try{
            if(!$p.WaitForExit(15000)){$p.Kill();$p.WaitForExit();throw 'Settings qualification timed out.'}
            if($p.ExitCode -ne $expected){throw "Unexpected exit $($p.ExitCode) for $($arguments -join ' '), expected $expected"}
        }finally{$p.Dispose()}
    }
    $holder=Start-Process -FilePath $worker -ArgumentList hold -WindowStyle Hidden -PassThru
    $clock=[Diagnostics.Stopwatch]::StartNew()
    while(!(Test-Path -LiteralPath (Join-Path $profileDir 'ready'))){
        if($holder.HasExited -or $clock.ElapsedMilliseconds -gt 10000){throw 'Holder did not reach the after-read barrier'}
        Start-Sleep -Milliseconds 10
    }
    Run $worker @('studio') 4
    Run $worker @('tray') 4
    Run $rendererHost @('--companion-setting','bubble','true') 1
    if([IO.File]::ReadAllText($path) -cne $seed){throw 'A writer replaced the settings during another transaction'}
    $holder.Kill();$holder.WaitForExit();$holder.Dispose();$holder=$null
    foreach($first in 'tray','studio'){
        [IO.File]::WriteAllText($path,$seed)
        $second=if($first -eq 'tray'){'studio'}else{'tray'}
        Run $worker @($first) 0
        Run $rendererHost @('--companion-setting','bubble','true') 0
        Run $worker @($second) 0
        $data=[IO.File]::ReadAllText($path)|ConvertFrom-Json
        if($data.unchanged -cne 'sentinel' -or $data.fps -ne 42 -or $data.classic_gpu_names -ne $false -or $data.bubble -ne $true){throw 'Independent settings did not survive.'}
    }
    $coordination=[IO.FileInfo]::new($path+'.lock')
    if(!$coordination.Exists -or $coordination.Length -ne 0){throw 'Missing or nonempty coordination file.'}
    Run $rendererHost @('--companion-setting','arbitrary','true') 2
    [IO.File]::WriteAllText($path,'{"broken":')
    Run $worker @('studio') 4
    Run $worker @('tray') 4
    Run $rendererHost @('--companion-setting','bubble','false') 1
    if([IO.File]::ReadAllText($path) -cne '{"broken":'){throw 'Malformed preferences were replaced.'}
    [IO.File]::WriteAllText($path,$seed)
    & powershell.exe -NoLogo -NoProfile -NonInteractive -File (Join-Path $root 'tools/Set-ReflexCompanionPreference.ps1') -Key mode -Value roam
    if($LASTEXITCODE -ne 0 -or ([IO.File]::ReadAllText($path)|ConvertFrom-Json).mode -cne 'roam'){throw 'Standalone source helper did not persist the mode.'}
    'PASS: Studio, tray and renderer settings share a bounded transaction, survive writer termination and refuse malformed data.'
}finally{
    if($holder){if(!$holder.HasExited){$holder.Kill();$holder.WaitForExit()};$holder.Dispose()}
    $env:REFLEXCORE_COMPANION_DIRECTORY=$oldProfile
    $env:REFLEX_FIXTURE_STUDIO=$oldStudio
    [IO.Directory]::Delete($profileDir,$true)
}
