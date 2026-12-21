[CmdletBinding()]
param([string]$Assembly = "$PSScriptRoot\..\ui\bin\Release\net48\ReflexCore.Studio.dll",
      [Parameter(Mandatory)][string]$Scratch)
# Owned fixture only. No account, screen, real Desktop path, input or network.
$ErrorActionPreference = 'Stop'
$root = [IO.Path]::GetFullPath($Scratch)
if (Test-Path -LiteralPath $root) { throw 'Use an unused scratch path.' }
$dll = [Reflection.Assembly]::LoadFrom([IO.Path]::GetFullPath($Assembly))
$instance = [Reflection.BindingFlags]'Public,NonPublic,Instance'
$static = [Reflection.BindingFlags]'Public,NonPublic,Static'
$usage = $dll.GetType('ReflexCore.Studio.CodexUsage',$true)
$record = $dll.GetType('ReflexCore.Studio.CodexLimit',$true)
$note = $dll.GetType('ReflexCore.Studio.CodexNote',$true)
$chord = $dll.GetType('ReflexCore.Studio.LimitChord',$true)
$pass = $usage.GetNestedType('Pass',[Reflection.BindingFlags]::NonPublic)
$clock = ([DateTimeOffset]::new(2026,1,6,23,44,0,[TimeZoneInfo]::Local.GetUtcOffset([datetime]'2026-01-06T23:44:00')))
$path = [IO.Path]::Combine($root,'owned.txt')
function Confirm-Case([bool]$ok,[string]$message) {
    if (!$ok) { throw $message }
}
function Set-Field($p,[string]$key,$value) {
    $pass.GetField($key,$instance).SetValue($p,$value)
}
function Resolve-Limit($samples) {
    $usage.GetMethod('Agree',$static).Invoke($null,@($samples,$clock))
}
function Write-Observation($row,[datetimeoffset]$now,[bool]$allowed=$true) {
    $guard = if ($allowed) { [Func[bool]]{return $true} } else { [Func[bool]]{return $false} }
    $note.GetMethod('Update',$static).Invoke($null,@($path,$row,$now,$guard))
}
function Expect-Refusal([scriptblock]$action) {
    $prior = (Get-FileHash -LiteralPath $path).Hash
    $failed = $false
    try { & $action | Out-Null } catch {
        if ($_.Exception.GetBaseException() -isnot [IO.IOException] -and
            $_.Exception.GetBaseException() -isnot [IO.InvalidDataException]) { throw }
        $failed = $true
    }
    Confirm-Case ($failed -and (Get-FileHash -LiteralPath $path).Hash -ceq $prior) 'Refusal changed the document'
}
# Expired synthetic samples fail before a provider starts. Supplying an invalid
# runtime root also detects an unexpected attempt to read an expired image.
$screen=$dll.GetType('ReflexCore.Studio.CodexScreen',$true)
$stable=$screen.GetMethod('ReadStableAsync',$static)
function Confirm-Expiry([bool]$changed,[bool]$focused,[int]$expected,[string]$reason) {
    $counter=[int[]]@(0)
    $readerType=$stable.GetParameters()[1].ParameterType
    $frameType=$readerType.GetGenericArguments()[0]
    $observation={
        $counter[0]++
        if ($counter[0] -gt 2) { throw 'Extra capture' }
        $pixel=[byte[]]::new(580*398*4)
        if ($changed -and $counter[0] -eq 2) { $pixel[(365*580+50)*4+1]=255 }
        return [Activator]::CreateInstance($frameType,[object[]]@($pixel,$clock,[long]$counter[0]))
    } -as $readerType
    $same=[Func[bool]]{return $focused}
    $result=$stable.Invoke($null,@($root,$observation,$same,[Threading.CancellationToken]::None))
    $errorName=''
    try { $null=$result.GetAwaiter().GetResult() } catch { $errorName=$_.Exception.GetBaseException().GetType().Name }
    Confirm-Case ($counter[0] -eq $expected -and $errorName -ceq $reason) ('Expiry after '+$counter[0]+' frame(s) ended with '+$errorName)
}
Confirm-Expiry $false $true 2 'ExpiredFrameException'
Confirm-Expiry $true $true 2 'OperationCanceledException'
Confirm-Expiry $false $false 1 'OperationCanceledException'

# Pair two views without exposing extra rows to the footer-only reader.
$corner=[byte[]]::new(580*398*4)
$inputAt=(189*580+96)*4
$corner[$inputAt]=$corner[$inputAt+1]=$corner[$inputAt+2]=128
$prepare=$usage.GetMethod('Pair',$static)
$offset=(60*500+10)*4
$half=268*500*4
$p=$prepare.Invoke($null,@($corner,$true,$false))
Confirm-Case ($p.Length -eq 2*$half -and $p[$offset] -eq 136 -and $p[$offset+$half] -eq 128) 'Both contrast thresholds'
$p=$prepare.Invoke($null,@($corner,$false,$true))
Confirm-Case ($p[$offset+3] -eq 0 -and $p[$offset+$half+3] -eq 0) 'No usage rows in footer mode'
$p=$null
$keys = [Activator]::CreateInstance($chord,$true)
function Poll-Key([long]$now,[bool]$down,[bool]$other=$false,[int]$window=1) {
    $chord.GetMethod('Poll',$instance).Invoke($keys,@([IntPtr]$window,$down,$down,$other,$now))
}
Confirm-Case (!(Poll-Key 0 $true) -and (Poll-Key 170 $false) -and !(Poll-Key 230 $false)) 'Release once'
Confirm-Case (!(Poll-Key 300 $true $true) -and !(Poll-Key 500 $false)) 'Other chord'
Confirm-Case (!(Poll-Key 800 $true) -and !(Poll-Key 900 $false $false 2)) 'Focus changed'
function Poll-Chord([long]$now,[bool]$ctrl,[bool]$alt) {
    $chord.GetMethod('Poll',$instance).Invoke($keys,@([IntPtr]3,$ctrl,$alt,$false,$now))
}
Confirm-Case (!(Poll-Chord 2000 $true $false) -and !(Poll-Chord 2080 $true $true) -and
    !(Poll-Chord 3740 $false $true) -and (Poll-Chord 3830 $false $false) -and !(Poll-Chord 3860 $false $false)) 'Staggered press and release'
Confirm-Case (!(Poll-Chord 4000 $true $true) -and !(Poll-Chord 7100 $false $false)) 'Do not fire on a long hold'
$passes = [Array]::CreateInstance($pass,2)
for ($i=0;$i -lt 2;$i++) {
    $p=[Activator]::CreateInstance($pass,$true)
    Set-Field $p Profile 'Example User'
    Set-Field $p Minutes 50
    Set-Field $p Weekly $false
    Set-Field $p Alert 'Out of usage until 12:34 AM'
    $passes.SetValue($p,$i)
}
$first = Resolve-Limit $passes
Confirm-Case ($null -ne $first) 'Midnight rollover'
Set-Field $passes[1] Profile 'Other'
Confirm-Case ($null -eq (Resolve-Limit $passes)) 'Disagreeing names'
Set-Field $passes[1] Profile 'Example User'
Set-Field $passes[1] Weekly $true
Confirm-Case ($null -eq (Resolve-Limit $passes)) 'Mixed limit rows'
Set-Field $passes[1] Weekly $false
foreach ($p in $passes) { Set-Field $p Minutes 58 }
Confirm-Case ($null -eq (Resolve-Limit $passes)) 'Conflicting clock'
foreach ($p in $passes) { Set-Field $p Alert ''; Set-Field $p Weekly $true; Set-Field $p Minutes 4384 }
$week=Resolve-Limit $passes
Confirm-Case ($null -ne $week) 'Weekly countdown'
Set-Field $passes[1] Minutes 4364
Confirm-Case ($null -eq (Resolve-Limit $passes)) 'Conflicting duration'
$other=$record.GetConstructors($instance)[0].Invoke(@('Other',$false,$null,$clock,$clock.AddHours(2)))
$prefix="Notes from the operator.$([char]0x2605)"+[char]10
$suffix="Personal notes below the block.`r`n"
[IO.Directory]::CreateDirectory($root) | Out-Null
try {
    [IO.File]::WriteAllText($path,$prefix,[Text.UTF8Encoding]::new($true))
    $null=Write-Observation $first $clock
    [IO.File]::AppendAllText($path,$suffix)
    $null=Write-Observation $first ($clock.AddMinutes(2))
    $null=Write-Observation $week ($clock.AddMinutes(3))
    $null=Write-Observation $other ($clock.AddMinutes(4))
    $text=[IO.File]::ReadAllText($path)
    Confirm-Case ($text.StartsWith($prefix) -and $text.EndsWith($suffix) -and [IO.File]::ReadAllBytes($path)[0] -eq 239) 'Keep surrounding bytes'
    Confirm-Case (([regex]::Matches($text,'Checked ')).Count -eq 3 -and $text.Contains('0h 46m remaining') -and $text.Contains('73h 00m remaining')) 'Update each key once'
    Expect-Refusal { Write-Observation $null ($clock.AddMinutes(5)) $false }
    $null=Write-Observation $null ($clock.AddMinutes(51))
    Confirm-Case ([IO.File]::ReadAllText($path).Contains('Reset time passed')) 'No refill claim'
    [IO.File]::AppendAllText($path,'[ReflexCore - Codex limits v1]')
    Expect-Refusal { Write-Observation $first ($clock.AddMinutes(52)) }
    [IO.File]::WriteAllText($path,$text.Replace('0h 46m remaining','an operator edit'))
    Expect-Refusal { Write-Observation $null ($clock.AddHours(1)) }
    # A real in-memory protocol exchange with a fake reply. The test never
    # starts Codex, reads credentials or uses the Windows Desktop.
    Add-Type -AssemblyName System.Web.Extensions
    $direct=$dll.GetType('ReflexCore.Studio.CodexResetReader',$true)
    $windows=[ordered]@{
        limitId='codex'
        primary=@{windowDurationMins=300;usedPercent=28;resetsAt=$clock.AddMinutes(50).ToUnixTimeSeconds()}
        secondary=@{windowDurationMins=10080;usedPercent=11;resetsAt=$clock.AddMinutes(4384).ToUnixTimeSeconds()}
    }
    $reply=@{accountId='owned-account-A';rateLimitsByLimitId=@{codex=$windows};rateLimits=@{limitId='unrelated'}}
    function Read-Windows($data,[string]$name='Example User') {
        $json=[Web.Script.Serialization.JavaScriptSerializer]::new()
        $object=$json.DeserializeObject(($data|ConvertTo-Json -Compress -Depth 6))
        return ,$direct.GetMethod('Decode',$static).Invoke($null,@($object,$name,$clock))
    }
    function Check-Rejected($action) {
        try {$null=& $action} catch {if($_.Exception.GetBaseException().GetType().Name -eq 'Unavailable'){return};throw}
        throw 'Accepted an ambiguous Codex reading'
    }
    $wire='{"id":1,"result":{}}'+[char]10+'{"method":"notice"}'+[char]10+(@{id=2;result=$reply}|ConvertTo-Json -Depth 8 -Compress)+[char]10
    $capture=[IO.StringWriter]::new()
    $exchange=$direct.GetMethod('ExchangeAsync',$static)
    $read=$exchange.Invoke($null,@([IO.StringReader]::new($wire),$capture,[Threading.CancellationToken]::None)).GetAwaiter().GetResult()
    $methods=@($capture.ToString().Trim().Split([char]10)|ForEach-Object {($_|ConvertFrom-Json).method})
    Confirm-Case (($methods -join ',') -ceq 'initialize,initialized,account/rateLimits/read') 'Only request usage'
    $pair=$direct.GetMethod('Decode',$static).Invoke($null,@($read,'Example User',$clock))
    Confirm-Case ($pair.Count -eq 2) 'Read both windows'
    foreach ($bad in @($wire.Replace('"notice"','"account/updated"'),$wire.Replace('"id":1','"id":3'),(('x'*65537)+[char]10))) {
        Check-Rejected { $exchange.Invoke($null,@([IO.StringReader]::new($bad),[IO.StringWriter]::new(),[Threading.CancellationToken]::None)).GetAwaiter().GetResult() }
    }
    $batch=$note.GetMethod('UpdateBatch',$static)
    $permit=[Func[bool]]{return $true}
    [IO.File]::WriteAllText($path,'')
    $null=$batch.Invoke($null,@($path,$pair,$clock,$permit))
    $page=[IO.File]::ReadAllText($path)
    Confirm-Case ($page.Contains('Example User - Codex #') -and !$page.Contains('owned-account-A') -and $page.Contains('72% left') -and $page.Contains('89% left') -and $page.Contains('0h 50m remaining') -and $page.Contains('73h 04m remaining')) 'Both rows with private tag'
    $hidden=Read-Windows $reply ''
    $null=$batch.Invoke($null,@($path,$hidden,$clock.AddMinutes(1),$permit))
    $updated=[IO.File]::ReadAllText($path)
    Confirm-Case (([regex]::Matches($updated,'Example User - Codex #')).Count -eq 2 -and $updated.Contains('0h 49m remaining')) 'Collapsed sidebar kept same rows'
    Confirm-Case (!$record.GetMethod('ValidName',$static).Invoke($null,@('Codex #ABCDEF012345'))) 'OCR name cannot spoof an account tag'
    $reply.accountId='owned-account-B'
    $otherPair=Read-Windows $reply
    $null=$batch.Invoke($null,@($path,$otherPair,$clock.AddMinutes(1),$permit))
    Confirm-Case (([regex]::Matches([IO.File]::ReadAllText($path),'Checked ')).Count -eq 4) 'Same name with another account'
    $mixed=$pair.Clone()
    $mixed[1]=$otherPair[1]
    Expect-Refusal { $batch.Invoke($null,@($path,$mixed,$clock,$permit)) }
    Expect-Refusal { $batch.Invoke($null,@($path,$pair,$clock.AddMinutes(3),[Func[bool]]{return $false})) }
    $reply.accountId=''
    Check-Rejected {Read-Windows $reply}
    $reply.accountId='owned-account-C'
    $windows.primary=$null
    Confirm-Case ((Read-Windows $reply).Count -eq 1) 'Weekly-only account'
    $windows.primary=$windows.secondary
    Check-Rejected {Read-Windows $reply}
    $windows.primary=$null
    $windows.secondary.usedPercent=101
    Check-Rejected {Read-Windows $reply}
    $windows.secondary.usedPercent=0
    $windows.secondary.resetsAt=$clock.AddMinutes(-1).ToUnixTimeSeconds()
    Check-Rejected {Read-Windows $reply}
    Confirm-Case (@(Get-ChildItem -LiteralPath $root -Force).Count -eq 1) 'No staging files'
    'PASS. Shortcut, timer agreement, reset protocol, identity, cancellation and atomic note refresh.'
}
finally {
    if ([IO.File]::Exists($path)) { [IO.File]::Delete($path) }
    [IO.Directory]::Delete($root,$false)
}
