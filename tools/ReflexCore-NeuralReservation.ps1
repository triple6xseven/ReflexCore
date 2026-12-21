# The native child owns the reservation. Closing its pipe without an exact
# acknowledgement leaves possibly submitted provider work durably unresolved.
function Start-NeuralReservation([string]$Owner, [string]$ModelName) {
    if ($Owner -notin @('console','vision') -or $ModelName -cnotmatch '^[A-Za-z0-9][A-Za-z0-9_.:/-]{0,127}$') {
        throw 'Invalid managed request identity.'
    }
    $candidate = Join-Path (Split-Path $PSScriptRoot -Parent) 'target/release/reflexcore.exe'
    $start = [Diagnostics.ProcessStartInfo]::new()
    $start.FileName = $candidate
    $start.Arguments = if ($Owner -ceq 'console') {
        "neural-campaign console-pipe $ModelName"
    } else {
        "neural-campaign shared-pipe $Owner $ModelName"
    }
    $start.UseShellExecute = $false
    $start.CreateNoWindow = $true
    $start.RedirectStandardInput = $true
    $start.RedirectStandardOutput = $true
    $p = [Diagnostics.Process]::Start($start)
    try {
        $ready = $p.StandardOutput.ReadLineAsync()
        if (!$ready.Wait(5000) -or $ready.Result -cne 'reserved') { throw 'Managed admission unavailable.' }
        return $p
    } catch {
        # No request was submitted by this caller.
        try { Confirm-NeuralReservation $p; $p.StandardInput.Close() } catch {}
        $p.Dispose()
        throw
    }
}
function Write-ConsoleCompletion($Process, [byte[]]$Response) {
    # Keep admission while the console checks residency and publishes the lease.
    # The child independently validates the actual bounded HTTP body before the
    # script can lose its final pipe acknowledgement. No prompt or reply is saved.
    if (!$Response -or $Response.Length -gt 32768) { throw 'Invalid console completion size.' }
    $pipe = $Process.StandardInput.BaseStream
    $pipe.WriteByte(84)
    $length = [BitConverter]::GetBytes([int]$Response.Length)
    $pipe.Write($length, 0, 4)
    $pipe.Write($Response, 0, $Response.Length)
    $pipe.Flush()
    $observed = $Process.StandardOutput.ReadLineAsync()
    if (!$observed.Wait(5000) -or $observed.Result -cne 'observed') {
        throw 'Model completion could not be witnessed.'
    }
}
function Confirm-NeuralReservation($Process) {
    # The native pipe protocol is one literal byte. A console encoding can
    # prepend a BOM if the StreamWriter is used for this acknowledgement.
    $pipe = $Process.StandardInput.BaseStream
    $pipe.WriteByte(49)
    $pipe.Flush()
}
function Close-NeuralReservation($Process, [bool]$Ended) {
    try {
        if ($Ended) { Confirm-NeuralReservation $Process }
        $Process.StandardInput.Close()
        if (!$Process.WaitForExit(5000) -or $Process.ExitCode -ne 0) { throw 'Managed finalization was not confirmed.' }
    } finally { $Process.Dispose() }
}
