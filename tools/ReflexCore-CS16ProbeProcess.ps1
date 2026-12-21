#requires -Version 5.1

function Start-OwnedLobbyProbeProcess([string]$Executable, [string]$Arguments, [switch]$Visible) {
    $start=[Diagnostics.ProcessStartInfo]::new($Executable,$Arguments)
    $start.WorkingDirectory=Split-Path -Parent $Executable
    $start.UseShellExecute=$false
    $start.CreateNoWindow=!$Visible
    # Process.Start retains the handle returned by CreateProcess.
    $child=[Diagnostics.Process]::Start($start)
    if(!$child){throw 'The owned lobby probe process did not start.'}
    return $child
}

function Stop-OwnedLobbyProbeProcess([Diagnostics.Process]$Child) {
    if(!$Child){return}
    try {
        if($Child.HasExited){return}
        try {
            if($Child.CloseMainWindow() -and $Child.WaitForExit(1500)){return}
            if(!$Child.HasExited){$Child.Kill()}
        } catch {
            if(!$Child.HasExited){throw}
        }
        if(!$Child.WaitForExit(3000)){throw 'The owned lobby probe process did not exit.'}
    } finally {
        $Child.Dispose()
    }
}
