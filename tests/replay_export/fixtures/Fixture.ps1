# Local control channel for the two owned test windows. No desktop input.
[CmdletBinding(DefaultParameterSetName='Read')]
param(
    [Parameter(Mandatory)][string]$Root,
    [Parameter(Mandatory, ParameterSetName='Send')][ValidateRange(1,2048)][int]$Sequence,
    [Parameter(Mandatory, ParameterSetName='Send')][string]$Command,
    [Parameter(ParameterSetName='Read')][switch]$Evaluate
)
$ErrorActionPreference = 'Stop'
$rootPath = (Resolve-Path -LiteralPath $Root).ProviderPath
if ($rootPath.StartsWith('\\') -or ((Get-Item -LiteralPath $rootPath -Force).Attributes -band [IO.FileAttributes]::ReparsePoint)) {
    throw 'Select an owned fixture directory.'
}
$ack = Join-Path $rootPath 'ack.txt'
$truth = Join-Path $rootPath 'truth.tsv'
function Read-FixtureAck {
    $file = [IO.File]::Open($ack,'Open','Read','ReadWrite')
    try { return ([IO.StreamReader]::new($file)).ReadLine() }
    finally { $file.Dispose() }
}
if (!(Test-Path -LiteralPath $ack -PathType Leaf) -or !(Test-Path -LiteralPath $truth -PathType Leaf)) {
    throw 'Fixture not initialized.'
}
if ($PSCmdlet.ParameterSetName -eq 'Send') {
    if ($Command -cnotmatch '\A(?:close|swap|reference|sample|reset (?:original|swapped|duplicate|absent|disabled|decoy|stale|moved|stacked) (?:both|screen-only|file-only|neither|overwrite|early-banner|non-overlap|missing|locked) [0-9]{1,5})\z') { throw 'Invalid fixture command.' }
    $prior = Read-FixtureAck
    if ($prior -cne "$($Sequence-1) ok" -and $prior -cne "$($Sequence-1) error") { throw 'Stale fixture command.' }
    $tmp = Join-Path $rootPath ('request-' + [guid]::NewGuid().ToString('N'))
    $commandPath = Join-Path $rootPath 'command.txt'
    $file = [IO.File]::Open($tmp, 'CreateNew', 'Write', 'None')
    try {
        $raw = [Text.Encoding]::ASCII.GetBytes("$Sequence $Command")
        $file.Write($raw, 0, $raw.Length)
    } finally { $file.Dispose() }
    if ([IO.File]::Exists($commandPath)) {
        if ((Get-Item -LiteralPath $commandPath -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'No links.' }
        [IO.File]::Replace($tmp, $commandPath, (Join-Path $rootPath "previous-$Sequence.txt"))
    } else { [IO.File]::Move($tmp,$commandPath) }
    $limit = [Diagnostics.Stopwatch]::StartNew()
    do {
        $line = Read-FixtureAck
        if ($line -ceq "$Sequence ok") { return $line }
        if ($line -ceq "$Sequence error") { throw 'Fixture rejected command.' }
        Start-Sleep -Milliseconds 40
    } while ($limit.ElapsedMilliseconds -lt 4000)
    throw 'No fixture reply.'
}
# Independent evaluator. Neither the application binding nor the recording
# code has access to this journal.
$rows = @(Get-Content -LiteralPath $truth -Encoding ASCII | ForEach-Object {
    $parts = $_.Split([char]9)
    if ($parts.Length -ne 5 -or $parts[0] -cnotmatch '^[0-9a-f]{32}$') { throw 'Bad event.' }
    [pscustomobject]@{ Run=$parts[0]; Trial=[int]$parts[1]; Time=[long]$parts[2]; Event=$parts[3]; Value=$parts[4] }
})
if (!$rows.Count -or @($rows.Run|Sort-Object -Unique).Count -ne 1) { throw 'Mixed or empty fixture session.' }
$current = @($rows|Where-Object Trial -eq $rows[-1].Trial)
$accepted = @($current|Where-Object Event -eq accepted)
$file = Join-Path $rootPath 'report.txt'
$result = 'absent'
if ([IO.File]::Exists($file)) {
    $item = Get-Item -LiteralPath $file
    if ($item.Length -gt 4096 -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) { throw 'Unowned report.' }
    try {
        $b=[IO.File]::ReadAllBytes($file)
        $result=if([Convert]::ToBase64String($b) -ceq 'UmVwb3J0IDA0Mg0K'){'match'}else{'different'}
    } catch [IO.IOException] { $result='unknown' }
}
[pscustomobject]@{
    Trial = $rows[-1].Trial
    Export = @($accepted|Where-Object Value -ceq Export).Count
    Preview = @($accepted|Where-Object Value -ceq Preview).Count
    LastView = ($current|Where-Object Event -eq screen|Select-Object -Last 1).Value
    Bytes = $result
    Settled = [bool]($current|Where-Object Event -eq settled)
}
