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
function Connect-FixtureClient {
    $script:client = Start-FixtureProcess "$env:SystemRoot\System32\WindowsPowerShell\v1.0\powershell.exe" ('-NoLogo -NoProfile -NonInteractive -File "'+$launcher+'" -DeveloperTools -RuntimeRoot "'+$root+'"')
    $null = Send-Method initialize @{protocolVersion='2025-06-18'}
    $client.StandardInput.WriteLine('{"jsonrpc":"2.0","method":"notifications/initialized"}')
    if ((Send-Method 'tools/list' @{}).tools.name -cnotcontains 'submit_practice') { throw 'Missing developer tool' }
}
function Assert-Equal($Actual,$Expected) {
    if ($Actual -cne $Expected) { throw "Expected $Expected, observed $Actual." }
}
function Set-Request {
    $script:ticket = Send-InertCommand arm
    $script:intent = @{request_id=$ticket;exercise='auto'}
    $script:key = @{task_id="practice-$ticket"}
}
$surface = $client = $null
$serial = 0
try {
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
    Start-InertOwner
    Assert-Equal (Send-PracticeTool submit_practice $unknown).state 'unknown'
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
