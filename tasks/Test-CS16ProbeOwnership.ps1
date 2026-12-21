#requires -Version 5.1
$ErrorActionPreference='Stop'
. (Join-Path (Split-Path $PSScriptRoot -Parent) 'tools/ReflexCore-CS16ProbeProcess.ps1')

$shell=Join-Path ([Environment]::SystemDirectory) 'WindowsPowerShell/v1.0/powershell.exe'
$arguments='-NoLogo -NoProfile -NonInteractive -Command "Start-Sleep -Seconds 30"'
$owned=$null
$independent=$null
try {
    $owned=Start-OwnedLobbyProbeProcess $shell $arguments
    # This second same-image process starts later. Its handle is never passed
    # to the probe cleanup and belongs only to the fixture.
    $start=[Diagnostics.ProcessStartInfo]::new($shell,$arguments)
    $start.UseShellExecute=$false
    $start.CreateNoWindow=$true
    $independent=[Diagnostics.Process]::Start($start)
    $ownedId=$owned.Id
    $ownedCreation=$owned.StartTime.ToUniversalTime().ToFileTimeUtc()
    $independentId=$independent.Id
    $independentCreation=$independent.StartTime.ToUniversalTime().ToFileTimeUtc()
    if($ownedId -eq $independentId -or $owned.Path -ine $independent.Path -or
        $owned.HasExited -or $independent.HasExited){
        throw 'Same-image fixture process identity was not established.'
    }

    $cleanup=$owned
    $owned=$null
    Stop-OwnedLobbyProbeProcess $cleanup
    $survivor=Get-Process -Id $independentId -ErrorAction Stop
    try {
        if($survivor.HasExited -or $survivor.StartTime.ToUniversalTime().ToFileTimeUtc() -ne $independentCreation){
            throw 'The independent process did not survive probe cleanup.'
        }
    } finally { $survivor.Dispose() }
    $stopped=Get-Process -Id $ownedId -ErrorAction SilentlyContinue
    if($stopped){
        try {
            if(!$stopped.HasExited -and $stopped.StartTime.ToUniversalTime().ToFileTimeUtc() -eq $ownedCreation){
                throw 'The owned process was still active after probe cleanup.'
            }
        } finally { $stopped.Dispose() }
    }
    'PASS: Probe stopped its own launch; the later same-image process remained active.'
} finally {
    try {
        if($owned){Stop-OwnedLobbyProbeProcess $owned}
    } finally {
        if($independent){
            try {
                if(!$independent.HasExited){
                    $independent.Kill()
                    if(!$independent.WaitForExit(3000)){throw 'Independent fixture process did not exit after the test.'}
                }
            } finally { $independent.Dispose() }
        }
    }
}
