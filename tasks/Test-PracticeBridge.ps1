#Requires -Version 5.1
param([Parameter(Mandatory)][string]$Scratch,
      [string]$Assembly = "$PSScriptRoot\..\ui\bin\Release\net48\ReflexCore.Studio.dll")
$ErrorActionPreference = 'Stop'
$root = [IO.Path]::GetFullPath($Scratch)
$library = (Resolve-Path -LiteralPath $Assembly).ProviderPath
$runtime = Join-Path $env:SystemRoot 'Microsoft.NET\Framework64\v4.0.30319'
$bin = Join-Path $root 'ui\bin\Release\net48'
$fixture = Join-Path $bin 'ReflexCore.StudioHost.exe'
$marker = Join-Path $root 'fixture.owned'
$tag = [Guid]::NewGuid().ToString('N')
$launcher = (Resolve-Path "$PSScriptRoot\..\tools\ReflexCore-Mcp.ps1").ProviderPath
if (Test-Path -LiteralPath $root) { throw 'New scratch directory required.' }
[void](New-Item -ItemType Directory -Path $root)
[IO.File]::WriteAllText($marker,$tag)

function Start-FixtureProcess($Executable,$Options) {
    $info = New-Object Diagnostics.ProcessStartInfo
    $info.FileName = $Executable
    $info.Arguments = $Options
    $info.WorkingDirectory = $root
    $info.UseShellExecute = $false
    $info.CreateNoWindow = $true
    $info.RedirectStandardInput = $info.RedirectStandardOutput = $info.RedirectStandardError = $true
    [Diagnostics.Process]::Start($info)
}
function Read-FixtureLine($Process) {
    $read = $Process.StandardOutput.ReadLineAsync()
    if (!$read.Wait(10000)) { throw 'Fixture response timed out.' }
    if ($null -eq $read.Result) { throw ('Fixture ended. ' + $Process.StandardError.ReadToEnd()) }
    return $read.Result
}
function Close-FixtureProcess($Process) {
    if (!$Process) { return }
    if (!$Process.HasExited) {
        $Process.StandardInput.Close()
        if (!$Process.WaitForExit(3000)) { $Process.Kill(); $Process.WaitForExit() }
    }
    $Process.Dispose()
}
function Start-InertOwner {
    $script:surface = Start-FixtureProcess $fixture ('"'+$library+'"')
    $script:generation = Read-FixtureLine $surface
    if ($generation -cnotmatch '^[a-f0-9]{32}$') { throw 'Invalid owner generation' }
}
function Send-InertCommand($Name) {
    $surface.StandardInput.WriteLine($Name)
    Read-FixtureLine $surface
}
function Send-Method($Name,$Params) {
    $script:serial++
    $client.StandardInput.WriteLine((@{jsonrpc='2.0';id=$serial;method=$Name;params=$Params}|ConvertTo-Json -Compress -Depth 6))
    $packet = Read-FixtureLine $client | ConvertFrom-Json
    if ($packet.error -or $packet.id -ne $serial) { throw 'Invalid MCP envelope' }
    $packet.result
}
function Send-PracticeTool($Name,$Fields,[switch]$Reject) {
    $packet = Send-Method 'tools/call' @{name=$Name;arguments=$Fields}
    if ([bool]$packet.isError -ne [bool]$Reject) { throw ("Unexpected tool outcome for $Name. " + $packet.content.text) }
    $packet.structuredContent
}
function Connect-FixtureClient([switch]$Standard) {
    $options = '-NoLogo -NoProfile -NonInteractive -File "'+$launcher+'"'
    if (!$Standard) { $options += ' -DeveloperTools' }
    $script:client = Start-FixtureProcess "$env:SystemRoot\System32\WindowsPowerShell\v1.0\powershell.exe" ($options+' -RuntimeRoot "'+$root+'"')
    $null = Send-Method initialize @{protocolVersion='2025-06-18'}
    $client.StandardInput.WriteLine('{"jsonrpc":"2.0","method":"notifications/initialized"}')
    $tools = (Send-Method 'tools/list' @{}).tools
    foreach ($name in 'submit_practice','get_control_state','press_control','get_shared_controls','press_shared_button','get_window_observation') {
        if ($Standard) {
            if ($tools.name -ccontains $name) { throw "Unexpected developer tool: $name" }
        } elseif ($tools.name -cnotcontains $name) { throw "Missing developer tool: $name" }
    }
}
function Assert-Equal($Actual,$Expected) {
    if ($Actual -cne $Expected) { throw "Expected $Expected, observed $Actual." }
}
function Read-Probe([hashtable]$Fields=@{}) {
    (Send-PracticeTool get_control_state $Fields).packet
}
function Press-Probe([string]$Ticket,[string]$Button='probe') {
    (Send-PracticeTool press_control @{ticket=$Ticket;button=$Button}).packet
}
function Assert-ProbeReceipt($Packet,[string]$Ticket,[string]$State) {
    Assert-Equal $Packet.state $State
    Assert-Equal $Packet.ticket $Ticket
}
function Revoke-Probe {
    Assert-Equal (Send-InertCommand probe-revoke) 'revoked'
    $deadline=[Diagnostics.Stopwatch]::StartNew()
    while ((Send-InertCommand probe-idle) -cne 'yes') {
        if ($deadline.ElapsedMilliseconds -gt 3000) { throw 'Probe listener did not drain' }
        Start-Sleep -Milliseconds 25
    }
}
function Get-ProbeGrant([string]$Mode='probe-arm') {
    Assert-Equal (Send-InertCommand $Mode) 'armed'
    $grant = Read-Probe
    Assert-Equal $grant.state 'ready'
    Assert-Equal ($grant.buttons -join ',') 'probe'
    if ($grant.ticket -cnotmatch '^[a-f0-9]{32}$' -or $grant.ticket -ceq ('0'*32)) {
        throw 'Invalid probe ticket'
    }
    $grant.ticket
}
function Set-Request {
    $script:ticket = Send-InertCommand arm
    $script:intent = @{request_id=$ticket;exercise='auto'}
    $script:key = @{task_id="practice-$ticket"}
}
$surface = $client = $null
$serial = 0
try {
    # Exercise exact production state and the strict response decoder in fresh
    # processes. The existing PracticeBridge CI invocation remains the gate.
    $windowsPowerShell = "$env:SystemRoot\System32\WindowsPowerShell\v1.0\powershell.exe"
    & $windowsPowerShell -NoLogo -NoProfile -NonInteractive -File (Join-Path $PSScriptRoot 'Test-StudioProbeState.ps1') -Scratch (Join-Path $root 'probe-state')
    if ($LASTEXITCODE) { throw 'Probe state regression failed.' }
    & $windowsPowerShell -NoLogo -NoProfile -NonInteractive -File (Join-Path $PSScriptRoot 'Test-StudioProbeContract.ps1')
    if ($LASTEXITCODE) { throw 'Probe MCP contract regression failed.' }
    foreach ($sub in 'data\bridge','data\settings','tools','ui\bin\Release\net48') {
        [void][IO.Directory]::CreateDirectory((Join-Path $root $sub))
    }
    [IO.File]::Copy($launcher, (Join-Path $root 'tools\ReflexCore-Mcp.ps1'))
    [IO.File]::WriteAllText((Join-Path $root 'data\settings\mcp.enabled'),'')
    & "$runtime\csc.exe" /nologo /target:exe "/out:$fixture" "/reference:$runtime\WPF\WindowsBase.dll" "$PSScriptRoot\PracticeBridgeFixture.cs"
    if ($LASTEXITCODE) { throw 'Fixture compilation failed.' }
    Connect-FixtureClient
    $unknown = @{request_id=[Guid]::NewGuid().ToString('N');exercise='auto'}
    Assert-Equal (Send-PracticeTool submit_practice $unknown).state 'unavailable'
    Assert-Equal (Read-Probe).state 'unavailable'
    Start-InertOwner
    Assert-Equal (Send-PracticeTool submit_practice $unknown).state 'unknown'
    $grant=(Send-PracticeTool get_shared_controls @{}).packet
    Assert-Equal $grant.state 'ready'
    Assert-Equal ($grant.buttons -join ',') 'reload_game,scan_only'
    $request=@{button='reload_game';ticket=$grant.ticket}
    $savedClient=$client
    try {
        $client=$null
        Connect-FixtureClient
        $other=(Send-PracticeTool get_shared_controls @{}).packet
        Assert-Equal $other.state 'busy'
        if ($other.PSObject.Properties['buttons'] -or $other.PSObject.Properties['ticket']) { throw 'Grant leaked to another client' }
        Assert-Equal (Send-PracticeTool press_shared_button $request).packet.state 'busy'
    } finally { Close-FixtureProcess $client; $client=$savedClient }
    $null=Send-PracticeTool press_shared_button ($request+@{x='1'}) -Reject
    $null=Send-PracticeTool press_shared_button ($request+@{wait_seconds='21'}) -Reject
    $null=Send-PracticeTool press_shared_button @{button='send_keys';ticket=$grant.ticket} -Reject
    $null=Send-PracticeTool get_shared_controls @{button='reload_game'} -Reject
    Assert-Equal (Send-PracticeTool press_shared_button @{button='fight_here';ticket=$grant.ticket}).packet.state 'forbidden'
    Assert-Equal (Send-InertCommand clicks) 0
    $reply=(Send-PracticeTool press_shared_button $request).packet
    Assert-Equal $reply.state 'done'
    Assert-Equal $reply.detail 'home_restored'
    Assert-Equal (Send-PracticeTool press_shared_button $request).packet.next $reply.next
    Assert-Equal (Send-PracticeTool press_shared_button @{button='scan_only';ticket=$grant.ticket}).packet.state 'conflict'
    Assert-Equal (Send-InertCommand clicks) 1
    # No Studio-side arm means no control channel. The inert fixture owns both
    # the runtime and all effects; the MCP subprocess uses that runtime only.
    Assert-Equal (Read-Probe).state 'unavailable'
    Assert-Equal (Send-InertCommand probe-count) 0
    $probeTicket = Get-ProbeGrant 'probe-arm-drop'
    # Standard (non-developer) MCP cannot call or discover the narrow probe.
    $savedClient=$client
    try {
        $client=$null
        Connect-FixtureClient -Standard
        $null=Send-PracticeTool get_window_observation @{ticket=('a'*32)} -Reject
        $null = Send-PracticeTool get_control_state @{} -Reject
        $null = Send-PracticeTool press_control @{ticket=$probeTicket;button='probe'} -Reject
        $null = Send-PracticeTool get_shared_controls @{} -Reject
        $null = Send-PracticeTool press_shared_button @{ticket=$reply.next;button='reload_game'} -Reject
    } finally { Close-FixtureProcess $client; $client=$savedClient }
    $wrongTicket = [Guid]::NewGuid().ToString('N')
    $null = Send-PracticeTool get_control_state @{button='probe'} -Reject
    $null = Send-PracticeTool get_control_state @{ticket=('0'*32)} -Reject
    $null = Send-PracticeTool press_control @{button='probe'} -Reject
    $null = Send-PracticeTool press_control @{button='probe';ticket=$probeTicket;x='1'} -Reject
    $null = Send-PracticeTool press_control @{button='probe';ticket=$probeTicket;wait_seconds='0'} -Reject
    $null = Send-PracticeTool press_control @{button='send_keys';ticket=$probeTicket} -Reject
    $null = Send-PracticeTool press_control @{button='probe';ticket='not-a-ticket'} -Reject
    Assert-Equal (Press-Probe $wrongTicket).state 'stale'
    Assert-Equal (Send-InertCommand probe-count) 0
    $lost = Press-Probe $probeTicket
    Assert-ProbeReceipt $lost $probeTicket 'unavailable'
    Assert-Equal $lost.next_action 'check_ticket_in_studio'
    Assert-Equal (Send-InertCommand probe-count) 1
    Assert-ProbeReceipt (Read-Probe @{ticket=$probeTicket}) $probeTicket 'done'
    Assert-ProbeReceipt (Press-Probe $probeTicket) $probeTicket 'done'
    Assert-Equal (Read-Probe).state 'stale'
    Assert-Equal (Send-InertCommand probe-count) 1
    $connection=(Send-PracticeTool get_connection_evidence @{}).packet.connection_instance
    $frameTicket=Send-InertCommand ("frame-arm "+$connection)
    if ($frameTicket -cnotmatch '^[a-f0-9]{32}$') { throw 'No frame fixture ticket' }
    $null=Send-PracticeTool get_window_observation @{} -Reject
    $null=Send-PracticeTool get_window_observation @{ticket=$frameTicket;client=$connection} -Reject
    $null=Send-PracticeTool get_window_observation @{ticket='A'*32} -Reject
    $null=Send-PracticeTool get_window_observation @{ticket=$connection} -Reject
    Assert-Equal (Send-PracticeTool get_window_observation @{ticket=$probeTicket}).packet.status 'unavailable'
    $savedClient=$client
    try {
        $client=$null
        Connect-FixtureClient
        Assert-Equal (Send-PracticeTool get_window_observation @{ticket=$frameTicket}).packet.status 'unavailable'
        Assert-Equal (Send-InertCommand frame-count) 0
        Assert-Equal (Read-Probe).state 'busy'
        Assert-Equal (Read-Probe @{ticket=$probeTicket}).state 'busy'
        Assert-Equal (Press-Probe $probeTicket).state 'busy'
        Assert-Equal (Press-Probe $probeTicket 'stop').state 'busy'
        Assert-Equal (Send-PracticeTool get_shared_controls @{}).packet.state 'busy'
        Assert-Equal (Send-PracticeTool press_shared_button @{ticket=$reply.next;button='reload_game'}).packet.state 'busy'
    } finally {Close-FixtureProcess $client; $client=$savedClient}
    $frame=(Send-PracticeTool get_window_observation @{ticket=$frameTicket}).packet
    Assert-Equal $frame.status 'fresh_displayed'
    Assert-Equal $frame.schema 'reflexcore.oracle.observation.v1'
    Assert-Equal $frame.execution_authority $false
    Assert-Equal $frame.width 960
    Assert-Equal $frame.height 540
    Assert-Equal $frame.sequence 17
    Assert-Equal $frame.generation 2
    Assert-Equal $frame.freshness_limit_ms 650
    $encoded=$frame | ConvertTo-Json -Compress
    if ($frame.age_ms -lt 8 -or $frame.age_ms -gt 650 -or $encoded.Contains($connection) -or
        $encoded.Contains($frameTicket) -or @($frame.psobject.Properties).Count -ne 10) { throw 'Frame projection mismatch' }
    $repeat=(Send-PracticeTool get_window_observation @{ticket=$frameTicket}).packet
    Assert-Equal $repeat.status 'unavailable'
    Assert-Equal @($repeat.psobject.Properties).Count 3
    Assert-Equal (Send-InertCommand frame-count) 1
    "PASS: one Oracle metadata read ($([Text.Encoding]::UTF8.GetByteCount($encoded)) bytes). Foreign client, foreign ticket and replay refused."
    $running=(Send-PracticeTool press_shared_button @{button='scan_only';ticket=$reply.next;wait_seconds='0'}).packet
    Assert-Equal $running.state 'running'
    Assert-Equal (Send-PracticeTool get_shared_controls @{ticket=$reply.next}).packet.state 'running'
    Assert-Equal (Send-PracticeTool press_shared_button @{button='stop';ticket=$reply.next}).packet.state 'stopped'
    Assert-Equal (Send-PracticeTool press_shared_button $request).packet.state 'stale'
    Assert-Equal (Send-InertCommand clicks) 2
    Assert-Equal (Send-InertCommand desktop) 'ok'
    $desktop=(Send-PracticeTool get_shared_controls @{}).packet
    Assert-Equal $desktop.buttons.b1 'Test again'
    Assert-Equal (Send-PracticeTool press_shared_button @{button='b2';ticket=$desktop.ticket}).packet.state 'forbidden'
    $pressed=(Send-PracticeTool press_shared_button @{button='b1';ticket=$desktop.ticket}).packet
    Assert-Equal $pressed.state 'invoked'
    Assert-Equal $pressed.detail 'effect_unknown'
    Assert-Equal (Send-InertCommand revoke) 'ok'
    Assert-Equal (Send-PracticeTool press_shared_button @{button='b1';ticket=$pressed.next}).packet.state 'expired'
    Assert-Equal (Send-InertCommand clicks) 3
    $size=@($grant,$reply |ForEach-Object {[Text.Encoding]::UTF8.GetByteCount(($_ |ConvertTo-Json -Compress -Depth 4))})
    "PASS: control discovery and reload result $($size -join ' + ') UTF-8 bytes. Isolated clients, deduplication, stop, expiry and desktop invocation."
    Assert-Equal (Send-InertCommand probe-count) 1
    Revoke-Probe
    Assert-ProbeReceipt (Press-Probe $probeTicket) $probeTicket 'unavailable'
    # A fresh arm is distinct and never makes the previous ticket executable.
    $stoppedTicket = Get-ProbeGrant
    if ($stoppedTicket -ceq $probeTicket) { throw 'Rearm reused a ticket' }
    Assert-Equal (Press-Probe $probeTicket).state 'stale'
    Assert-ProbeReceipt (Press-Probe $stoppedTicket 'stop') $stoppedTicket 'stopped'
    Assert-ProbeReceipt (Press-Probe $stoppedTicket) $stoppedTicket 'stopped'
    Assert-ProbeReceipt (Read-Probe @{ticket=$stoppedTicket}) $stoppedTicket 'stopped'
    Assert-Equal (Send-InertCommand probe-count) 1
    # An exception after the effect must not authorize another invocation.
    Revoke-Probe
    $uncertainTicket = Get-ProbeGrant 'probe-arm-failure'
    Assert-ProbeReceipt (Press-Probe $uncertainTicket) $uncertainTicket 'unconfirmed'
    Assert-ProbeReceipt (Read-Probe @{ticket=$uncertainTicket}) $uncertainTicket 'unconfirmed'
    Assert-ProbeReceipt (Press-Probe $uncertainTicket) $uncertainTicket 'unconfirmed'
    Assert-Equal (Send-InertCommand probe-count) 2
    # Losing a Studio generation loses its in-memory control receipt. The
    # fixture's durable effects prove this cannot silently repeat on restart.
    $oldGeneration=$generation
    $surface.Kill()
    $surface.WaitForExit()
    Close-FixtureProcess $surface
    $surface=$null
    Assert-ProbeReceipt (Read-Probe @{ticket=$uncertainTicket}) $uncertainTicket 'unavailable'
    Assert-ProbeReceipt (Press-Probe $uncertainTicket) $uncertainTicket 'unavailable'
    Start-InertOwner
    if ($generation -ceq $oldGeneration) { throw 'Owner restart reused its generation' }
    Assert-ProbeReceipt (Read-Probe @{ticket=$uncertainTicket}) $uncertainTicket 'unavailable'
    $freshTicket=Get-ProbeGrant
    Assert-Equal (Read-Probe @{ticket=$uncertainTicket}).state 'stale'
    Assert-Equal (Press-Probe $uncertainTicket).state 'stale'
    Assert-Equal (Send-InertCommand probe-count) 0
    Assert-Equal ([IO.File]::ReadAllLines("$root\probe-effects").Length) 2
    Assert-ProbeReceipt (Press-Probe $freshTicket) $freshTicket 'done'
    Assert-Equal ([IO.File]::ReadAllLines("$root\probe-effects").Length) 3
    Revoke-Probe
    'PASS: inert Studio probe through stdio and named pipe, one-shot receipt, lost reply, client isolation, stop-before-effect, malformed/stale inputs, revoke, uncertain outcome and owner restart.'
    Set-Request
    Assert-Equal (Send-InertCommand invalidate) 'invalidated'
    Assert-Equal (Send-PracticeTool submit_practice $intent).state 'unavailable'
    Assert-Equal (Send-InertCommand restore) 'restored'
    Assert-Equal (Send-PracticeTool submit_practice $intent).state 'unknown'
    Assert-Equal (Send-InertCommand starts) 0
    Set-Request
    $null = Send-PracticeTool submit_practice ($intent + @{path='rejected'}) -Reject
    $null = Send-PracticeTool submit_practice @{request_id=$ticket;exercise='0'} -Reject
    Assert-Equal (Send-PracticeTool submit_practice @{request_id=$ticket;exercise='1'}).state 'conflict'
    Assert-Equal (Send-InertCommand gui) 'busy'
    Assert-Equal (Send-PracticeTool submit_practice $intent).state 'accepted'
    Close-FixtureProcess $client
    $client = $null
    Assert-Equal (Send-InertCommand gui) 'busy'
    Assert-Equal (Send-InertCommand finish) 'settled'
    Connect-FixtureClient
    $result = Send-PracticeTool get_task_result $key
    Assert-Equal $result.receipt.outcome 'victory'
    Assert-Equal $result.receipt.stars 3
    Assert-Equal $result.receipt.entry 'field'
    Assert-Equal $result.receipt.bridge_goals 1
    Assert-Equal $result.receipt.local_model_calls 0
    Assert-Equal $result.receipt.assistance 'unverified'
    Assert-Equal (Send-PracticeTool submit_practice $intent).state 'settled'
    Assert-Equal (Send-PracticeTool submit_practice @{request_id=$ticket;exercise='1'}).state 'conflict'
    Assert-Equal (Send-InertCommand starts) 1
    Set-Request
    Assert-Equal (Send-PracticeTool submit_practice $intent).state 'accepted'
    Assert-Equal (Send-PracticeTool submit_practice $intent).state 'running'
    Assert-Equal (Send-PracticeTool cancel_task $key).cancellation_requested $true
    Assert-Equal (Send-InertCommand finish) 'cancelled'
    $interrupted = (Send-PracticeTool get_task_result $key).receipt
    Assert-Equal $interrupted.outcome 'interrupted'
    Assert-Equal $interrupted.stop_source 'bridge'
    Assert-Equal ([IO.File]::ReadAllLines("$root\effects").Length) 1
    Set-Request
    Assert-Equal (Send-InertCommand stop) 'ok'
    Assert-Equal (Send-PracticeTool submit_practice $intent).state 'unknown'
    Set-Request
    # Intentionally abandon the original response. The retry must not dispatch twice.
    $pipe = [IO.Pipes.NamedPipeClientStream]::new('.',"ReflexCore.Studio.Practice.$generation",[IO.Pipes.PipeDirection]::InOut)
    try {
        $pipe.Connect(1500)
        $message = [Text.Encoding]::ASCII.GetBytes(("GXB1 start $ticket 0"+[char]10))
        $pipe.Write($message,0,$message.Length)
        $pipe.WaitForPipeDrain()
    } finally { $pipe.Dispose() }
    Assert-Equal (Send-PracticeTool submit_practice $intent).state 'running'
    Assert-Equal (Send-InertCommand starts) 3
    Assert-Equal (Send-InertCommand loss) 'settled'
    Assert-Equal (Send-PracticeTool get_task_result $key).receipt.outcome 'defeat'
    Assert-Equal (Send-PracticeTool get_task_result $key).receipt.stars 0
    Set-Request
    Assert-Equal (Send-PracticeTool submit_practice $intent).state 'accepted'
    Assert-Equal (Send-InertCommand effect) 'sent'
    $surface.Kill()
    $surface.WaitForExit()
    Close-FixtureProcess $surface
    $surface = $null
    Assert-Equal (Send-PracticeTool get_task_result $key).state 'unavailable'
    Start-InertOwner
    Assert-Equal (Send-PracticeTool get_task_result $key).state 'unresolved'
    Assert-Equal (Send-PracticeTool submit_practice $intent).state 'unresolved'
    Assert-Equal (Send-InertCommand starts) 0
    Assert-Equal ([IO.File]::ReadAllLines("$root\effects").Length) 3
    Set-Request
    Assert-Equal (Send-InertCommand deactivate) 'review'
    Assert-Equal (Send-PracticeTool submit_practice $intent).state 'pending_approval'
    Assert-Equal (Send-PracticeTool get_task_result $key).state 'pending_approval'
    Assert-Equal (Send-InertCommand starts) 0
    Assert-Equal (Send-PracticeTool cancel_task $key).cancellation_requested $true
    Assert-Equal (Send-PracticeTool submit_practice $intent).state 'unknown'
    Set-Request
    Assert-Equal (Send-InertCommand deactivate) 'review'
    Assert-Equal (Send-PracticeTool submit_practice $intent).state 'pending_approval'
    Assert-Equal (Send-PracticeTool submit_practice $intent).state 'pending_approval'
    Assert-Equal (Send-InertCommand confirm) 'accepted'
    Assert-Equal (Send-InertCommand finish) 'settled'
    [IO.File]::Move("$root\practice-attempts.v1","$root\lost.v1")
    Assert-Equal (Send-PracticeTool get_task_result $key).state 'unresolved'
    Assert-Equal (Send-PracticeTool submit_practice $intent).state 'unresolved'
    [IO.File]::WriteAllText("$root\practice-requests.v1",'damaged')
    Assert-Equal (Send-PracticeTool submit_practice $intent).state 'unresolved'
    Assert-Equal ([IO.File]::ReadAllText("$root\practice-requests.v1")) 'damaged'
    Assert-Equal (Send-InertCommand starts) 1
    'PASS: one Studio owner, stdio and named pipe, deduplication, lost reply, conflict, disconnect, stop, zero-star result, interrupted effect, lost settlement and corruption.'
}
finally {
    Close-FixtureProcess $client
    Close-FixtureProcess $surface
    $actual = (Resolve-Path -LiteralPath $root).ProviderPath
    if ($actual -ne $root -or [IO.File]::ReadAllText($marker) -cne $tag -or
        ((Get-Item -LiteralPath $root).Attributes -band [IO.FileAttributes]::ReparsePoint) -or
        @(Get-ChildItem -LiteralPath $root -Recurse -Force -Attributes ReparsePoint).Count) { throw 'Review fixture identity before cleanup.' }
    Remove-Item -LiteralPath $actual -Recurse -Force
}
