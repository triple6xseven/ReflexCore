#requires -Version 5.1
$ErrorActionPreference='Stop'
if(![Environment]::Is64BitProcess){throw 'This cross-bitness check requires a 64-bit Windows test host.'}
$dll=Join-Path (Split-Path $PSScriptRoot) 'tools/bin/Release/net48/ReflexCore.Studio.dll'
$type=[Reflection.Assembly]::LoadFrom($dll).GetType('ReflexCore.Studio.LocalGameModules',$true)
$read=$type.GetMethod('Read',[Reflection.BindingFlags]'Static,Public')
. (Join-Path (Split-Path $PSScriptRoot) 'tools/CS16ProcessModules.ps1')
$image=Join-Path $env:SystemRoot 'SysWOW64/WindowsPowerShell/v1.0/powershell.exe'
$worker=Start-Process $image -ArgumentList '-NoLogo -NoProfile -NonInteractive -Command "Start-Sleep -Seconds 15"' -WindowStyle Hidden -PassThru
try{
    $argsList=[object[]]::new(1)
    $argsList.SetValue($worker.PSObject.BaseObject,0)
    $clock=[Diagnostics.Stopwatch]::StartNew()
    do{
        if($worker.HasExited){throw 'The 32-bit fixture exited before observation.'}
        Start-Sleep -Milliseconds 150
        $paths=$read.Invoke($null,$argsList)
        $runtime=@($paths|Where-Object {[IO.Path]::GetFileName($_) -ieq 'clr.dll'})
        if($paths -contains [IO.Path]::GetFullPath($image) -and $runtime.Count -eq 1){
            $service=@(Get-LobbyModulePaths $worker)
            if($service -notcontains $image -or $service -notcontains $runtime[0]){
                throw 'The lobby service did not observe the same 32-bit image and CLR.'
            }
            Write-Output 'Studio and the lobby service verified the exact 32-bit process image and its loaded CLR.'
            return
        }
    }while($clock.Elapsed.TotalSeconds -lt 8)
    throw 'The expected 32-bit process and runtime were not both witnessed.'
}finally{
    if(!$worker.HasExited){$worker.Kill();$worker.WaitForExit()}
    $worker.Dispose()
}
