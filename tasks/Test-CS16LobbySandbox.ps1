#requires -Version 5.1
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot '../tools/CS16LobbySandbox.ps1')

function Assert-Refused([scriptblock]$Action, [string]$Message) {
    $observed = try { & $Action | Out-Null; '' } catch { $_.Exception.Message }
    if ($observed -notlike $Message) { throw "Expected $Message. Observed: $observed" }
}

function Invoke-Cs16SandboxCommand([string]$Tool, [string[]]$Arguments) {
    $script:attempts++
    if ($script:attempts -eq 1 -or $script:alwaysTimeout) { throw [TimeoutException]::new('Fixture timeout') }
    '0'
}
foreach ($query in 'query','/listpids') {
    $script:attempts = 0
    if ((Invoke-Cs16SandboxTool 'fixture' @($query)) -cne '0' -or $script:attempts -ne 2) {
        throw 'A timed-out read did not obtain a new complete reply.'
    }
}
$script:alwaysTimeout = $true
foreach ($operation in 'query','set','delete_sandbox_silent') {
    $script:attempts = 0
    Assert-Refused { Invoke-Cs16SandboxTool 'fixture' @($operation) } '*Fixture timeout*'
    $expected = if ($operation -ceq 'query') { 2 } else { 1 }
    if ($script:attempts -ne $expected) { throw 'Unexpected retry after a timeout.' }
}
$box = @{launcher='fixture-start';box='Fixture';server='C:\reflex-fixture\hlds.exe';created=132000000000000000L}
$script:rows = @('3','61','62','63')
function Invoke-Cs16SandboxTool([string]$Tool, [string[]]$Arguments) { $script:rows }
function Get-Process([int]$Id, $ErrorAction) {
    $candidate = switch ($Id) {
        61 { [pscustomobject]@{Id=$Id;ProcessName='Start';Path='C:\broker\Start.exe';Handle=1} }
        62 { [pscustomobject]@{Id=$Id;ProcessName='hlds';Path='C:/reflex-fixture/hlds.exe';Handle=1;StartTime=[DateTime]::FromFileTimeUtc($box.created+10000)} }
        63 { [pscustomobject]@{Id=$Id;ProcessName='other';Path='C:\fixture\other.exe';Handle=1} }
        64 { [pscustomobject]@{Id=$Id;ProcessName='hlds';Path='C:\reflex-fixture\hlds.exe';Handle=1;StartTime=[DateTime]::FromFileTimeUtc($box.created-10000)} }
        65 { [pscustomobject]@{Id=$Id;ProcessName='hlds';Path='C:\other\hlds.exe';Handle=1;StartTime=[DateTime]::FromFileTimeUtc($box.created+10000)} }
    }
    if ($candidate) { $candidate | Add-Member ScriptMethod Dispose {} -PassThru }
}

if (Find-Cs16SandboxServer $box @(61,63)) { throw 'A broker or other process was accepted as HLDS.' }
if ((Find-Cs16SandboxServer $box @(Get-Cs16SandboxPids $box)).Id -ne 62) {
    throw 'The verified HLDS process was not separated from the launch broker.'
}
Assert-Refused { Find-Cs16SandboxServer $box @(61,64) } '*outside this launch*'
Assert-Refused { Find-Cs16SandboxServer $box @(65) } '*outside this launch*'
$script:rows = @('2','61','61')
Assert-Refused { Get-Cs16SandboxPids $box } '*repeated*'
$script:rows = @('2','61')
Assert-Refused { Get-Cs16SandboxPids $box } '*did not verify*'

$ours = [Diagnostics.Process]::GetCurrentProcess()
try {
    $socket = [Net.Sockets.UdpClient]::new([Net.IPEndPoint]::new([Net.IPAddress]::Loopback, 0))
    try {
        $port = $socket.Client.LocalEndPoint.Port
        if (!(Test-Cs16SandboxEndpoint $ours $port)) { throw 'The real owned UDP endpoint was not observed.' }
    } finally { $socket.Dispose() }
    if (Test-Cs16SandboxEndpoint $ours $port) { throw 'A released UDP port was reported ready.' }
    $any = [Net.Sockets.UdpClient]::new([Net.IPEndPoint]::new([Net.IPAddress]::Any, 0))
    try {
        Assert-Refused { Test-Cs16SandboxEndpoint $ours $any.Client.LocalEndPoint.Port } '*exclusively own*'
    } finally { $any.Dispose() }
} finally { $ours.Dispose() }

# Exercise the exact selected address and owner without publishing a server on the network.
& {
    $fixtureProcess = [Diagnostics.Process]::GetCurrentProcess()
    try {
        $endpoint = [pscustomobject]@{ LocalAddress = '192.168.3.4'; OwningProcess = $fixtureProcess.Id }
        function Get-NetUDPEndpoint { $endpoint }
        if (!(Test-Cs16SandboxEndpoint $fixtureProcess 27015 '192.168.3.4')) { throw 'Selected LAN address refused.' }
        Assert-Refused { Test-Cs16SandboxEndpoint $fixtureProcess 27015 } '*exclusively own*'
        Assert-Refused { Test-Cs16SandboxEndpoint $fixtureProcess 27015 '192.168.3.5' } '*exclusively own*'
        $endpoint.OwningProcess = 0
        Assert-Refused { Test-Cs16SandboxEndpoint $fixtureProcess 27015 '192.168.3.4' } '*exclusively own*'
        $endpoint.OwningProcess = $fixtureProcess.Id
        $endpoint.LocalAddress = '0.0.0.0'
        Assert-Refused { Test-Cs16SandboxEndpoint $fixtureProcess 27015 '0.0.0.0' } '*exclusively own*'
    } finally { $fixtureProcess.Dispose() }
}

# Exercise cancellation after the broker has started but before HLDS is visible.
$lease = Join-Path ([IO.Path]::GetTempPath()) ('ReflexCore-isolation-test-' + [guid]::NewGuid().ToString('N'))
[IO.File]::WriteAllText($lease, $box.box)
$box.lease = $lease
$box.folder = 'C:\fixture\dedicated-box'
$box.ini = 'fixture-ini'
$box.port = $port
$box.registered = $true
$box.broker = [pscustomobject]@{}
$box.broker | Add-Member ScriptMethod WaitForExit { $script:stopped.Count -eq 1 }
$script:queries = 0
$script:stopped = @()
$script:commit = $false
$script:inventoryUnknown = $true
$script:partiallyConfigured = $false
function Invoke-Cs16SandboxTool([string]$Tool, [string[]]$Arguments) {
    if ($Arguments -contains '/listpids') {
        if ($script:inventoryUnknown) { return }
        $script:queries++
        switch ($script:queries) {
            1 { '1'; '61' }
            2 { '2'; '61'; '62' }
            default { '0' }
        }
        return
    }
    if ($Arguments -contains 'FileRootPath') {
        if (!$script:partiallyConfigured) { return $box.folder }
        return
    }
    if ($Arguments -contains 'Enabled') { return 'n' }
    if ($Arguments[0] -ceq 'set') {
        $script:commit = !$script:keepBox
        if ($script:loseAck) { throw [TimeoutException]::new('Fixture timeout') }
        return
    }
    if (!$script:commit) { $box.box }
}
function Stop-LobbyServer($Engine, [int]$Port) { $script:stopped += @($Engine.Id) }
try {
    Assert-Refused { Close-Cs16SandboxServer $box } '*did not verify*'
    if ($script:commit -or !$([IO.File]::Exists($lease)) -or $script:stopped.Count) {
        throw 'Unknown handoff released the lease or stopped a process.'
    }
    $script:inventoryUnknown = $false
    $script:loseAck = $true
    Close-Cs16SandboxServer $box
    if (!$script:commit -or [IO.File]::Exists($lease) -or $script:stopped.Count -ne 1 -or $script:stopped[0] -ne 62) {
        throw 'Cancellation did not stop only the eventual verified HLDS child and confirm release.'
    }
    [IO.File]::WriteAllText($lease, $box.box)
    $box.broker = $null
    $box.enableAttempted = $false
    $script:commit = $false
    $script:queries = 0
    $script:stopped = @()
    $script:inventoryUnknown = $true
    $script:partiallyConfigured = $true
    $script:keepBox = $true
    Assert-Refused { Close-Cs16SandboxServer $box } '*settings were not cleared*'
    if (![IO.File]::Exists($lease)) { throw 'A registered box lost its lease.' }
    $script:keepBox = $false
    Close-Cs16SandboxServer $box
    if (!$script:commit -or [IO.File]::Exists($lease) -or $script:queries -or $script:stopped.Count) {
        throw 'Cancelling a disabled incomplete box summoned a broker or retained its lease.'
    }
} finally { [IO.File]::Delete($lease) }

# A visible launcher dialog may wait for a user. It never counts as a
# running server and must not hold up Stop or the next private session.
& {
    $script:dialogFixture = @{ reads = 0; prompts = 0; states = @(); cancel = $false }
    $broker = [pscustomobject]@{}
    $broker | Add-Member ScriptMethod WaitForExit { $false }
    function Get-Cs16SandboxPids {
        $script:dialogFixture.reads++
        if ($script:dialogFixture.reads -eq 3) { 62 }
    }
    function Find-Cs16SandboxServer($Isolation, [int[]]$Ids) {
        if ($Ids -contains 62) { [pscustomobject]@{ Id = 62 } }
    }
    function Test-InlineLobbyCancelled { $script:dialogFixture.cancel -and $script:dialogFixture.reads -ge 1 }
    function Request-Cs16BrokerDialog {
        $script:dialogFixture.prompts++
        $script:dialogFixture.reads -eq 1
    }
    function Write-InlineLobbyState($State, $Detail) {
        if ($State -cne 'starting') { throw 'A dialog falsely reported readiness.' }
        $script:dialogFixture.states += $Detail
    }
    $server = Wait-Cs16SandboxServer @{broker=$broker}
    if ($server.Id -ne 62 -or $script:dialogFixture.prompts -ne 2 -or $script:dialogFixture.states.Count -ne 2 -or
        $script:dialogFixture.states[0] -notlike '*Sandboxie dialog*') { throw 'Missing launcher prompt or server handoff.' }
    $script:dialogFixture.cancel = $true
    $script:dialogFixture.reads = 0
    Assert-Refused { Wait-Cs16SandboxServer @{broker=$broker} } '*startup cancelled*'
    if ($script:dialogFixture.reads -ne 1) { throw 'Stop waited on a modal prompt.' }
}

Write-Output 'PASS: exact HLDS ownership, launcher dialog, late-start cancellation, retained unknown handoff, and real loopback UDP ownership.'
