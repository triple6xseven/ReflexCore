[CmdletBinding()]
param([string]$Assembly)
# Owned, deterministic offline fixtures. No game, model, input, or profile data.
# PowerShell 7 compiles the exact source in memory. Windows PowerShell 5.1
# can use -Assembly pointing to an existing Studio assembly (no build needed).
$ErrorActionPreference = 'Stop'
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
