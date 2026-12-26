[CmdletBinding()]
param([string]$Assembly, [switch]$LifecycleOnly, [switch]$CensoringOnly)
# Owned, deterministic offline fixtures. No game, model, input, or profile data.
# PowerShell 7 compiles the exact source in memory. Windows PowerShell 5.1
# can use -Assembly pointing to an existing Studio assembly (no build needed).
$ErrorActionPreference = 'Stop'
if ($LifecycleOnly -and $CensoringOnly) { throw 'Choose one isolated test stage.' }
$flags = [Reflection.BindingFlags]'Instance,NonPublic,Public'
if ($Assembly) {
    $type = [Reflection.Assembly]::LoadFrom([IO.Path]::GetFullPath($Assembly)).GetType('ReflexCore.Studio.AssaultMemory', $true)
} else {
    if ($PSVersionTable.PSVersion.Major -lt 7) { throw 'Use PowerShell 7 or supply -Assembly.' }
    $type = Add-Type -Path (Join-Path $PSScriptRoot '../ui/AssaultMemory.cs') -PassThru |
        Where-Object FullName -eq 'ReflexCore.Studio.AssaultMemory'
}
$ctor = $type.GetConstructors($flags)[0]
$next = $type.GetProperty('Next', $flags)
$summary = $type.GetProperty('Summary', $flags)
$profile = $type.GetProperty('Profile', $flags)
$record = $type.GetMethod('Record', $flags)
$recent = $type.GetField('recent', $flags)
function New-Memory([string]$Name = 'fixture') { $ctor.Invoke(@($Name)) }
function Pick($Memory) { [int]$next.GetValue($Memory) }
function Final($Memory, [int]$Plan, [int]$Stars, [int]$Damage) {
    $record.Invoke($Memory, @($Plan, $Stars, $Damage)) | Out-Null
}
function Get-MemoryHistory($Memory) { @($recent.GetValue($Memory) | ForEach-Object { $_.ToString() }) -join ';' }
function Require([bool]$Condition, [string]$Reason) { if (!$Condition) { throw $Reason } }
if (!$LifecycleOnly -and !$CensoringOnly) {
# Same reflection interface and opening sequence as Test-StrategyGames.ps1.
$m = New-Memory
foreach ($p in 1,2,1,2) {
    Require ((Pick $m) -eq $p) 'Opening order changed'
    Final $m $p 1 (50 + $p * 20)
}
Require ((Pick $m) -eq 2) 'Did not prefer better observed finals'
$isolated = New-Memory 'other-fixture'
Require (($profile.GetValue($isolated) -eq 'other-fixture') -and (Pick $isolated) -eq 1) 'Instance isolation failed'

# Reachable six-final histories at the exact six-point mean boundary.
# The old subtraction of two rounded averages misclassified exactly six
# as 5.999999999999986. The neighbouring cases keep the same semantics.
foreach ($last in 79,80,81) {
    $m = New-Memory
    $picks = @()
    foreach ($d in 74,79,74,80,73,$last) {
        $p = Pick $m; $picks += $p
        Final $m $p 2 $d
    }
    Require (($picks -join ',') -eq '1,2,1,2,1,2') 'Boundary history is not reachable'
    $expected = if ($last -eq 79) { 1 } else { 2 }
    Require ((Pick $m) -eq $expected) "Exact six-point boundary: final damage $last"
}

# Exhaust the independently listed numeric contract, including invalid plan,
# stars and damage boundaries. Full history must survive every rejected record.
$full = New-Memory
foreach ($i in 1..16) { Final $full (Pick $full) 1 70 }
$accepted = 0; $rejected = 0
foreach ($p in 0..3) {
    foreach ($s in -1..4) {
        foreach ($d in -1..101) {
            $valid = $p -in 1,2 -and (
                ($s -eq 0 -and $d -ge 0 -and $d -le 49) -or
                ($s -eq 1 -and $d -ge 1 -and $d -le 99) -or
                ($s -eq 2 -and $d -ge 50 -and $d -le 99) -or
                ($s -eq 3 -and $d -eq 100))
            $before = $summary.GetValue($full); $beforeHistory = Get-MemoryHistory $full
            $ok = $true
            try { Final $full $p $s $d } catch {
                if ($_.Exception.GetBaseException() -isnot [ArgumentOutOfRangeException]) { throw }
                $ok = $false
            }
            Require ($ok -eq $valid) "Numeric contract mismatch: $p/$s/$d"
            if ($ok) { $accepted++ } else {
                $rejected++
                Require ($summary.GetValue($full) -eq $before -and (Get-MemoryHistory $full) -eq $beforeHistory) 'Invalid record mutated history'
            }
        }
    }
}
Require ($accepted -eq 400 -and $rejected -eq 2072) 'Wrong boundary denominator'

# On complete final streams, a five-final suffix must not repeat forever.
# Include ties, strongest possible leader and leader reversal with eviction.
foreach ($scenario in 'tie','fixed-leader','reverse') {
    $m = New-Memory
    $plans = @()
    foreach ($i in 0..127) {
        $p = Pick $m
        $plans += $p
        if ($i -ge 5) { Require ((@($plans[($i-5)..$i] | Select-Object -Unique).Count) -eq 2) "Starved completed plan: $scenario/$i" }
        $leader = if ($scenario -eq 'reverse' -and $i -ge 64) { 2 } else { 1 }
        if ($scenario -eq 'tie') { Final $m $p 1 70 }
        elseif ($p -eq $leader) { Final $m $p 3 100 }
        else { Final $m $p 0 0 }
    }
    Require ($summary.GetValue($m) -like '*16 final scores*') 'Retention bound changed'
}
# No final is not a zero reward. Summary/Next can be read multiple times.
# The same preference after missing finals is a known calling-boundary limit,
# not a regression to fix by counting getter reads as attempts.
$m = New-Memory
Final $m 1 0 10
$before = $summary.GetValue($m)
foreach ($i in 1..64) {
    Require ((Pick $m) -eq 2) 'Unexpected missing-final selection'
    Require ($summary.GetValue($m) -eq $before) 'Read mutated memory'
}

# Indistinguishable observation streams with opposite true paired rankings.
# Outcomes are fixed before choices; only the chosen outcome is given to Record.
function Confounded([bool]$Opposite, [bool]$Reverse) {
    $m = New-Memory; $seen = @()
    $fields = if ($Reverse) { @('E','H','E','H') } else { @('H','E','H','E') }
    foreach ($field in $fields) {
        $p = Pick $m
        if ($field -eq 'H') {
            $s = 0; $d = if ($p -eq 1) { 20 } elseif ($Opposite) { 28 } else { 12 }
        } else {
            $s = 2; $d = if ($p -eq 2) { 72 } elseif ($Opposite) { 64 } else { 80 }
        }
        Final $m $p $s $d
        $seen += "$p/${s}/$d"
    }
    [pscustomobject]@{ Seen = $seen -join ';'; Next = Pick $m }
}
$a = Confounded $false $false; $b = Confounded $true $false; $c = Confounded $false $true
Require ($a.Seen -eq $b.Seen -and $a.Next -eq 2 -and $b.Next -eq 2 -and $c.Next -eq 1) 'Confounding witness changed'
# A deliberately adversarial but fixed 120-final schedule. The plan-1
# counterfactual is better by eight on every field. This is a counterexample
# to mean-score identification, not representative evidence of game quality.
function PeriodicBias([string]$Policy) {
    $m = New-Memory; $reward = 0; $first = 0; $firstHard = 0
    foreach ($t in 1..120) {
        $p = switch ($Policy) {
            'history' { Pick $m }
            'fixed1' { 1 }
            'alternating' { 1 + (($t-1) % 2) }
        }
        $hard = $t -eq 1 -or $t -eq 3 -or ($t -ge 9 -and ($t-9) % 6 -eq 0)
        if ($p -eq 1) { $first++; if ($hard) { $firstHard++ } }
        $s = if ($hard) { 0 } else { 2 }
        $d = if ($hard) { if ($p -eq 1) { 20 } else { 12 } } else { if ($p -eq 1) { 80 } else { 72 } }
        if ($Policy -eq 'history') { Final $m $p $s $d }
        $reward += $d + 25 * $s
    }
    [pscustomobject]@{ Policy=$Policy; Attempts=120; Finals=120; Plan1=$first; Plan1Hard=$firstHard; Reward=$reward }
}
$bias = @('history','fixed1','alternating' | ForEach-Object { PeriodicBias $_ })
Require (($bias.Reward -join ',') -eq '12498,13290,12810') 'Periodic counterexample changed'
Require ($bias[0].Plan1 -eq 21 -and $bias[0].Plan1Hard -eq 21) 'Periodic selection distribution changed'
$bias | Format-Table -AutoSize
# Pre-specified held-out comparison. Each policy sees the same field at t;
# fixed/alternating do not get to see either outcome before selecting.
# Missing final indices are also fixed independently of the choices.
function Evaluate([string]$Policy, [bool]$Censored) {
    $m = New-Memory
    $attempts = 0; $finals = 0; $reward = 0; $damage = 0; $stars = 0; $first = 0
    foreach ($t in 0..63) {
        $p = switch ($Policy) {
            'history' { Pick $m }
            'fixed1' { 1 }
            'fixed2' { 2 }
            'alternating' { 1 + ($t % 2) }
            default { throw 'Unknown fixture policy' }
        }
        $attempts++; if ($p -eq 1) { $first++ }
        if ($Censored -and $t % 13 -eq 9) { continue }
        $q = if ((7 * $t + 3) % 13 -lt 6) { 65 } else { 85 }
        $d = if ($p -eq 2) { $q } elseif ($t -lt 32) { $q + 4 } else { $q - 4 }
        if ($Policy -eq 'history') { Final $m $p 1 $d }
        $finals++; $stars++; $damage += $d; $reward += $d + 25
    }
    [pscustomobject]@{ Policy=$Policy; Censored=$Censored; Attempts=$attempts; Finals=$finals; Plan1=$first; Stars=$stars; Damage=$damage; Reward=$reward }
}
$rows = @()
foreach ($censored in $false,$true) {
    foreach ($policy in 'history','fixed1','fixed2','alternating') { $rows += Evaluate $policy $censored }
}
Require ((($rows | Where-Object { !$_.Censored }).Reward -join ',') -eq '6476,6440,6440,6440') 'Complete holdout baseline differs'
Require ((($rows | Where-Object { $_.Censored }).Reward -join ',') -eq '6010,5994,5990,5990') 'Censored holdout baseline differs'
Require ((@($rows | Where-Object { $_.Attempts -ne 64 -or $_.Finals -ne $(if ($_.Censored) { 59 } else { 64 }) }).Count) -eq 0) 'Wrong attempt/final denominator'
$rows | Format-Table -AutoSize
Write-Output "PASS: $accepted accepted, $rejected rejected; bounded complete history; no-final read purity; confounding witness; 8 held-out comparisons."
Write-Output 'History scores are descriptive. No live play, model inference, weight update or true tactical advantage is established.'

}

if (!$CensoringOnly) {
# Exercise actual status decoders separately from the UI's settlement rule.
# In source mode compile the unchanged decoder declarations only, never the
# launcher/profile section. In assembly mode reflect the same built types.
if ($Assembly) {
    $decoder = $type.Assembly.GetType('ReflexCore.Studio.GameXContract', $true)
} else {
    $source = Get-Content -Raw (Join-Path $PSScriptRoot '../ui/GameXProfile.cs')
    $village = Get-Content -Raw (Join-Path $PSScriptRoot '../ui/VillageContract.cs')
    $start = $source.IndexOf('internal enum GameXAction')
    $vstart = $village.IndexOf('internal sealed class VillageContract')
    Require ($start -ge 0 -and $vstart -ge 0) 'Decoder source boundaries changed'
    $decoder = Add-Type -TypeDefinition (
        "#pragma warning disable CS0649`nusing System; using System.IO; using System.Linq; using System.Globalization; namespace ReflexCore.Studio;`n" +
        $source.Substring($start) + "`n" + $village.Substring($vstart)) -PassThru |
        Where-Object FullName -eq 'ReflexCore.Studio.GameXContract'
}
$actionType = $decoder.Assembly.GetType('ReflexCore.Studio.GameXAction', $true)
$update = $decoder.Assembly.GetType('ReflexCore.Studio.GameXUpdate', $true)
$read = $decoder.GetMethod('Read', $flags)
$numbers = $update.GetField('Numbers', $flags)
$kind = $update.GetField('Kind', $flags)
function New-Decoder([string]$Token, [string]$Route, [int]$Plan, [int]$Mode) {
    $d = $decoder.GetConstructors($flags)[0].Invoke(@([Enum]::Parse($actionType,$Route),$Token,0))
    $decoder.GetProperty('Assault',$flags).SetValue($d,$Plan)
    $decoder.GetProperty('Engine',$flags).SetValue($d,$Mode)
    $decoder.GetProperty('NativeOnly',$flags).SetValue($d,($Mode -lt 2))
    $d
}
function Read-Receipt($Decoder,[string]$Token,[string]$Text) {
    $read.Invoke($Decoder,@("GX1 $Token $Text"))
}
function Reject-Receipt($Decoder,[string]$Token,[string]$Text) {
    try { Read-Receipt $Decoder $Token $Text | Out-Null }
    catch { if ($_.Exception.GetBaseException() -is [IO.InvalidDataException]) { return }; throw }
    throw "Decoder accepted unexpected receipt: $Text"
}
# The lookup/settlement below is a synthetic transcription of GameXView
# (not execution of WPF or PracticeOwner). It deliberately keeps the
# dispatch denominator separate from the verified-final queue.
$scopes = @{}; $attempts = 0; $earned = 0
# PowerShell variable names are case insensitive: use a distinct name for
# the reflected Profile property so the function parameter cannot shadow it.
function Scope([string]$Identity,[string]$Route,[int]$Mode) {
    $key = "$Route/$Mode"
    if (!$scopes.ContainsKey($key) -or $profile.GetValue($scopes[$key]) -cne $Identity) {
        $scopes[$key] = New-Memory $Identity
    }
    $scopes[$key]
}
function Open-Stream([string]$Token,[int]$Plan) {
    $d = New-Decoder $Token 'Here' $Plan 0
    foreach ($line in 'phase 1','phase 2','phase 3','phase 4','onField 0',"assault $Plan 3 8 25000 1") {
        Read-Receipt $d $Token $line | Out-Null
    }
    foreach ($row in 0..15) {
        Read-Receipt $d $Token "line $row 0 0 1 $(if ($row -eq 6) { 1 } else { 0 })" | Out-Null
    }
    if($Token -like 'live-hand-*'){
        Read-Receipt $d $Token 'estimate 2 8' | Out-Null
        Read-Receipt $d $Token 'order 19 5 2' | Out-Null
        return $d
    }
    Read-Receipt $d $Token 'order 1 1 0' | Out-Null
    Read-Receipt $d $Token 'monitor' | Out-Null
    Read-Receipt $d $Token 'meter 10' | Out-Null
    $d
}
$hand = Open-Stream 'live-hand-next' 1
Read-Receipt $hand 'live-hand-next' 'order 26 1 0' | Out-Null
Read-Receipt $hand 'live-hand-next' 'monitor' | Out-Null
foreach($role in 1,19,27){
    Reject-Receipt (Open-Stream "live-hand-$role" 2) "live-hand-$role" "order $role 1 0"
}
# Negative protocol probes use throwaway decoders. Real read loops abort on
# an invalid receipt; never continue one of these as a successful session.
$wrong = New-Decoder 'token-a' 'Here' 1 0
Reject-Receipt $wrong 'token-b' 'phase 1'
$finished = Open-Stream 'terminal-probe' 1
Read-Receipt $finished 'terminal-probe' 'villageScore 0 20' | Out-Null
Read-Receipt $finished 'terminal-probe' 'done' | Out-Null
Reject-Receipt $finished 'terminal-probe' 'done'
$m = Scope 'p-a' 'Here' 0
$expected = [Collections.Generic.Queue[string]]::new()
$choices = [Collections.Generic.List[int]]::new()
foreach ($i in 1..120) {
    $p = Pick $m
    $choices.Add($p)
    $token = ('{0:x32}' -f $i)
    $d = Open-Stream $token $p
    $attempts++
    $before = Get-MemoryHistory $m
    $score = $null
    if ($i % 6 -ne 2) {
        $damage = 40 + ($i % 10)
        $u = Read-Receipt $d $token "villageScore 0 $damage"
        Require ($kind.GetValue($u) -eq 'villageScore') 'Final decoder kind'
        $score = $numbers.GetValue($u)
    }
    # Repeated final aborts the decoder. Cancellation aborts before done.
    if ($i % 6 -eq 3) {
        Reject-Receipt $d $token "villageScore 0 $damage"
        Require ((Get-MemoryHistory $m) -eq $before) 'Duplicate stream changed history'
        continue
    }
    if ($i % 6 -eq 4) {
        Require ((Get-MemoryHistory $m) -eq $before) 'Cancelled stream changed history'
        continue
    }
    $end = Read-Receipt $d $token 'done'
    Require ($kind.GetValue($end) -eq 'done' -and $decoder.GetProperty('Complete',$flags).GetValue($d)) 'Terminal receipt not complete'
    # Failed child exit and lost owner are external gates, modeled here.
    $failedExit = $i % 6 -eq 5
    $staleOwner = $i % 6 -eq 0
    if ($null -ne $score -and !$failedExit -and !$staleOwner) {
        Final $m $p $score[0] $score[1]
        if ($expected.Count -eq 16) { $expected.Dequeue() | Out-Null }
        $expected.Enqueue("($p, $damage)")
        $earned++
        Require ((Get-MemoryHistory $m) -eq ($expected.ToArray() -join ';')) 'FIFO ordering changed'
    } else {
        Require ((Get-MemoryHistory $m) -eq $before) 'Unsettled stream changed reward history'
    }
}
Require ($attempts -eq 120 -and $earned -eq 20 -and $expected.Count -eq 16) 'Mixed stream denominator/FIFO cap'
# Record has NO run identity. Two identical legal finals can be two distinct
# battles; suppressing equal triples would silently erase legitimate rewards.
$repeat = New-Memory
Final $repeat 1 0 10; Final $repeat 1 0 10
Require ((Get-MemoryHistory $repeat) -eq '(1, 10);(1, 10)') 'Identical legal scores must not be deduplicated'
$frozen = Get-MemoryHistory $m
$otherRoute = Scope 'p-a' 'Random' 0
$otherMode = Scope 'p-a' 'Here' 1
Require (![object]::ReferenceEquals($m,$otherRoute) -and ![object]::ReferenceEquals($m,$otherMode) -and ![object]::ReferenceEquals($otherRoute,$otherMode)) 'Synthetic route/mode shared instance'
Require (($summary.GetValue($otherRoute) -like '*0 final scores*') -and ($summary.GetValue($otherMode) -like '*0 final scores*')) 'Synthetic route/mode shared history'
$otherProfile = Scope 'p-b' 'Here' 0
Require (($profile.GetValue($otherProfile) -ceq 'p-b') -and ($summary.GetValue($otherProfile) -like '*0 final scores*') -and ![object]::ReferenceEquals($m,$otherProfile)) 'Synthetic profile replacement failed'
Final $otherProfile 1 0 11
$back = Scope 'p-a' 'Here' 0
Require (($profile.GetValue($back) -ceq 'p-a') -and ($summary.GetValue($back) -like '*0 final scores*') -and ![object]::ReferenceEquals($m,$back) -and ![object]::ReferenceEquals($otherProfile,$back)) 'Synthetic profile switchback resurrected history'
Require ((Get-MemoryHistory $m) -eq $frozen -and (Get-MemoryHistory $otherProfile) -eq '(1, 11)') 'Retired instance history was mutated'
Write-Output ("Selected plans: " + ($choices -join ''))
Write-Output 'PASS: actual decoder accepted 120 synthetic order notifications, rejected 20 duplicate finals; isolated stale-token and repeated-terminal probes rejected; synthetic settlement earned 20/120 and preserved exact FIFO 16; scope reset verified in caller model.'

}
if (!$LifecycleOnly) {
# Identification counterexample with no difficulty imbalance: one missing
# final followed by a confirmed final at each pair of attempts. Two possible
# hidden worlds have the same visible history but opposite rankings of full synthetic attempt means.
# Missing scores are never passed to Record or used for selection.
$m = New-Memory
$attemptCount = @(0,0,0); $confirmedCount = @(0,0,0); $confirmedSum = @(0,0,0)
foreach ($t in 1..96) {
    $p = Pick $m
    $attemptCount[$p]++
    if ($t % 2 -eq 1) { continue }
    $d = if ($p -eq 1) {60} else {70}
    Final $m $p 1 $d
    $confirmedCount[$p]++; $confirmedSum[$p] += $d + 25
}
Require ($confirmedCount[1]+$confirmedCount[2] -eq 48 -and $attemptCount[1]+$attemptCount[2] -eq 96) 'Wrong censoring denominator'
Require ((Pick $m) -eq 2) 'Expected observed leader in the censoring fixture'
# Valid rewards range 0..175. Even if every missing final has a valid
# unobserved score, its value is unknown. Bounds are external evidence only,
# not a new policy and not filled-in rewards.
$lower = @(0.0,0.0,0.0); $upper = @(0.0,0.0,0.0)
foreach ($p in 1,2) {
    $missing = $attemptCount[$p] - $confirmedCount[$p]
    Require ($missing -eq $confirmedCount[$p]) 'Expected one missing per observed score per plan'
    $lower[$p] = $confirmedSum[$p] / $attemptCount[$p]
    $upper[$p] = ($confirmedSum[$p] + 175 * $missing) / $attemptCount[$p]
}
# World A assigns hidden scores 175 to plan1 and 0 to plan2; world B
# reverses those assignments. Both assignments are contract-legal extremes.
Require ($upper[1] -gt $lower[2] -and $upper[2] -gt $lower[1]) 'Hidden worlds do not reverse ranking'
Require ($lower[1] -eq 42.5 -and $upper[1] -eq 130 -and $lower[2] -eq 47.5 -and $upper[2] -eq 135) 'Unexpected identification interval'
Write-Output "Censoring: 96 attempts, 48 finals, plans $($attemptCount[1])/$($attemptCount[2]), confirmed $($confirmedCount[1])/$($confirmedCount[2]); A=[$($lower[1]),$($upper[1])], B=[$($lower[2]),$($upper[2])]."
Write-Output 'PASS: observed preference for plan2 is compatible with either ranking of full synthetic attempt means. No reward is imputed; attempt counts are required to quantify uncertainty.'
# A frozen 48-attempt leading-plan swap, with and without a 24-attempt
# final-observation blackout. Report selection latency in attempts, not
# model learning. Recovery criterion: first six post-swap attempts with
# at least five choices of the new leader.
function Reversal([int]$Blackout) {
    $m = New-Memory; $post = @(); $first = 0; $finals = 0
    foreach ($t in 1..120) {
        $p = Pick $m
        if ($t -gt 48) {
            $post += $p
            if ($post.Count -ge 6 -and $first -eq 0) {
                if (@($post[($post.Count-6)..($post.Count-1)] | Where-Object { $_ -eq 2 }).Count -ge 5) { $first = $t - 48 }
            }
        }
        if ($t -gt 48 -and $t -le 48+$Blackout) { continue }
        $leader = if ($t -le 48) { 1 } else { 2 }
        $damage = if ($p -eq $leader) { 80 } else { 60 }
        Final $m $p 2 $damage
        $finals++
    }
    [pscustomobject]@{ Blackout=$Blackout; Attempts=120; Finals=$finals; FirstFiveOfSix=$first; PostSwapPlan2=@($post | Where-Object { $_ -eq 2 }).Count }
}
$reversal = @(Reversal 0; Reversal 24)
Require ($reversal[0].Finals -eq 120 -and $reversal[1].Finals -eq 96 -and $reversal[0].FirstFiveOfSix -eq 11 -and $reversal[1].FirstFiveOfSix -eq 35 -and $reversal[0].PostSwapPlan2 -eq 56 -and $reversal[1].PostSwapPlan2 -eq 36) 'Reversal baseline changed'
$reversal | Format-Table -AutoSize

}
