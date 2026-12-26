#requires -Version 5.1
param([switch]$ExpectOldFailure)
$ErrorActionPreference = 'Stop'
Import-Module NetTCPIP
. (Join-Path $PSScriptRoot '../tools/CS16LobbySandbox.ps1')
. (Join-Path $PSScriptRoot '../tools/ReflexCore-CS16LobbyService.ps1')

# Run the production supervisory loop with a disposable child holding a real loopback socket.
$private = Join-Path ([IO.Path]::GetTempPath()) ('ReflexCore-health-' + [guid]::NewGuid().ToString('N'))
$root = $private
$parent = Join-Path $private 'runtime/cs16-lobby'
$OwnerProcessId = $PID
$OwnerCreationFileTime = ([Diagnostics.Process]::GetCurrentProcess()).StartTime.ToUniversalTime().ToFileTimeUtc()
function Get-Cs16IntegrationMutexName { 'Local\ReflexCoreHealthFixture-' + $PID }
function Get-LobbyConfiguration { @{ Settings = @{} } }
function Read-LobbyStartupLog { '' }
function Get-LobbyStartupEvidence { @{} }
function Assert-LobbyServerHealthy($Server) { if ($Server.HasExited) { throw 'Fixture child exited.' } }
function Start-Cs16OwnerMatch {
    $script:lobbyWitness = @{startup_stage='ready'}
    $script:lobbyIsolation = @{broker=$null}
    $script:lobbyAddonRoot = $inlineSession
    $script:port = $testPort
    $child
}
function Start-Lobby { Start-Cs16OwnerMatch }
function Get-LobbyClientPath { throw 'Fixture has no configured client.' }
function Get-NetUDPEndpoint([int]$LocalPort, $ErrorAction) {
    $script:probes++
    $rows = @(NetTCPIP\Get-NetUDPEndpoint -LocalPort $LocalPort -ErrorAction Stop)
    if ($rows.Count -ne 1 -or $rows[0].OwningProcess -ne $child.Id) { throw 'Fixture ownership lost.' }
    if ($probes -eq 1) { throw [TimeoutException]::new('Controlled temporary table refusal.') }
    $rows
}
function Write-InlineLobbyState($State,$Detail) {
    $script:states += $State
    if ($State -eq 'stopped') { $script:stopDetail = $Detail }
    if ($State -eq 'failed') { $script:failureText = $Detail }
    if ($State -eq 'running' -and ($probes -gt 0 -or $testClock.Elapsed.TotalSeconds -ge 7)) { [IO.File]::WriteAllText((Join-Path $inlineSession 'stop.signal'),'stop') }
}
function Stop-LobbyServer($Engine) {
    if ($Engine.Id -ne $child.Id -or $Engine.HasExited) { throw 'Wrong cleanup target.' }
    $script:explicitStop = Test-Path (Join-Path $inlineSession 'stop.signal')
    $Engine.Kill()
    if (!$Engine.WaitForExit(3000)) { throw 'Fixture process did not terminate.' }
}
function Close-Cs16SandboxServer { $script:closed = $true }
function Remove-Cs16OwnerMatch($Session) {
    if (!$guard.HasExited -or !$closed -or $Session -ine $ServiceRoot) { throw 'Cleanup ran before release or for another session.' }
    $script:retired++
}
function Read-InlineActor {}
function Update-InlineLobbyJoin {}
# Consecutive absence requires positive observations. A failed read breaks the sequence.
function Test-MissingEndpointSequence {
    $script:lobbyIsolation = @{broker=$null}
    $missing = 0
    $ours = [Diagnostics.Process]::GetCurrentProcess()
    try {
        $script:observation = 'missing'
        function Get-Cs16SandboxEndpointState { $script:observation }
        foreach ($sample in 'missing','missing','unavailable','missing','missing','verified','missing','missing') {
            $script:observation = $sample
            $ready = Test-InlineEndpointHealth $ours 12345 ([ref]$missing)
            if ($ready -ne ($sample -ceq 'verified')) { throw 'Incorrect readiness.' }
        }
        try { [void](Test-InlineEndpointHealth $ours 12345 ([ref]$missing)); throw 'Missing endpoint was accepted.' }
        catch { if ($_.Exception.Message -notlike 'Three consecutive*') { throw } }
    } finally { $ours.Dispose() }
}
if (!$ExpectOldFailure) { Test-MissingEndpointSequence }
try {
    foreach ($OwnerMatchT in 1,0) {
        $script:closed=$false; $script:retired=0; $script:stopDetail=''
        $ServiceRoot = Join-Path $parent ([guid]::NewGuid().ToString('N'))
        [void][IO.Directory]::CreateDirectory($ServiceRoot)
        $portFile = Join-Path $ServiceRoot 'port'
        # Publish only a closed file. On a busy Windows runner the parent can
        # otherwise see the name while WriteAllText still owns the handle.
        $source = '$sock=[Net.Sockets.UdpClient]::new([Net.IPEndPoint]::new([Net.IPAddress]::Loopback,0));$path=''{0}'';[IO.File]::WriteAllText($path+''.tmp'',[string]$sock.Client.LocalEndPoint.Port);[IO.File]::Move($path+''.tmp'',$path); Start-Sleep -Seconds 30'
        $source = $source -f $portFile.Replace("'","''")
        $encoded = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($source))
        $child = Start-Process powershell.exe -ArgumentList "-NoProfile -NonInteractive -EncodedCommand $encoded" -WindowStyle Hidden -PassThru
        $childId = $child.Id
        $guard = [Diagnostics.Process]::GetProcessById($childId)
        [void]$guard.Handle
        try {
            $timeout = [Diagnostics.Stopwatch]::StartNew()
            do {
                $testPort = if ([IO.File]::Exists($portFile)) { [int]([IO.File]::ReadAllText($portFile).Trim()) } else { 0 }
                if (!$testPort) { Start-Sleep -Milliseconds 50 }
            } while (!$testPort -and $timeout.Elapsed.TotalSeconds -lt 7)
            if (!$testPort) { throw 'Fixture socket did not open.' }
            $script:probes=0; $script:states=@(); $script:explicitStop=$false; $script:failureText=''
            $testClock=[Diagnostics.Stopwatch]::StartNew()
            Invoke-InlineLobby
            if ($ExpectOldFailure) {
                if ($explicitStop -or $states[-1] -cne 'failed' -or $failureText -notlike '*Windows could not verify*') { throw "Baseline did not reproduce: $states $failureText probes=$probes" }
            } elseif (!$explicitStop -or ($states -join ',') -cne 'starting,unresponsive,running,stopped') { throw "Unexpected lifecycle: $states $failureText" }
            if (Get-Process -Id $childId -ErrorAction SilentlyContinue) { throw 'Fixture child is still running.' }
            if (!$ExpectOldFailure -and ($retired -ne $OwnerMatchT -or
                ($OwnerMatchT -and $stopDetail -notlike '*removed and checked*'))) {
                throw 'Private copy retirement or its confirmation was missing, repeated or applied to ordinary practice.'
            }
            "OwnerMatch=$OwnerMatchT states=$($states -join ',') explicitStop=$explicitStop probes=$probes"
        } finally {
            # Invoke-InlineLobby disposes its handle. Only the test-created child can survive a preflight failure.
            if (!$guard.HasExited) { $guard.Kill(); [void]$guard.WaitForExit(3000) }
            $guard.Dispose()
            $child.Dispose()
        }
    }
} finally {
    $ownedPath = [IO.Path]::GetFullPath($private)
    if ([IO.Path]::GetDirectoryName($ownedPath) -ine [IO.Path]::GetTempPath().TrimEnd('\') -or
        [IO.Path]::GetFileName($ownedPath) -cnotmatch '^ReflexCore-health-[a-f0-9]{32}$') { throw 'Unexpected fixture path.' }
    Remove-Item -LiteralPath $ownedPath -Recurse -Force
}

