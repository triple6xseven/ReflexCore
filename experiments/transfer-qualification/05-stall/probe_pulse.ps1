[CmdletBinding()]
param([Parameter(Mandatory=$true)][string]$Repo,
      [Parameter(Mandatory=$true)][string]$Output)
$ErrorActionPreference='Stop'
$revision='a6b7a21299d284b6c792c184986a91e92e695938'
$source=(& git -C $Repo show "${revision}:games/strategy/lab/controller.ps1.in") -join "`n"
if($LASTEXITCODE -ne 0){throw 'Cannot read pinned commit'}
function Section([string]$Start,[string]$End){
    $i=$source.IndexOf($Start,[StringComparison]::Ordinal)
    $j=$source.IndexOf($End,$i,[StringComparison]::Ordinal)
    if($i -lt 0 -or $j -le $i){throw 'Missing pinned source functions'}
    return $source.Substring($i,$j-$i)
}
# Execute definitions of these two functions only. The reviewed source is
# pinned to the exact commit above. Replace its one pointer-disarm statement
# with a no-op; every reader, clock, HUD, emit and cancel path is synthetic.
$read=Section 'function Observe-VillageDamage {' 'function Send-Formation('
$wait=Section 'function Wait-PrivateOutcome {' 'function Read-PrivateDamage('
$expected='[ReflexCore.SharedControl.OraclePointer]::DisarmPointer()'
if(([regex]::Matches($wait,[regex]::Escape($expected))).Count -ne 1){throw 'Different pointer boundary'}
$wait=$wait.Replace($expected,'$null=0')
if($wait.Contains('ReflexCore.SharedControl') -or $read.Contains('ReflexCore.SharedControl')){throw 'Unexpected host call'}
. ([scriptblock]::Create($read))
. ([scriptblock]::Create($wait))

function Test-AssaultHud {return $true}
function Confirm-FieldHud {throw 'Unexpected non-fixture HUD'}
function Read-PrivateDamage {return $report.read}
function Read-PrivateResult {throw 'No result read supported in fixture'}
function Confirm-Private {throw 'No game session supported'}
function Check-Peer {throw 'No game peer supported'}
function Check-Stop {throw 'Unexpected stop path'}
function Emit([string]$Message) {$script:events+=@($Message)}
function New-Observation{
    $report.seq++
    if($report.seq -gt $times.Length){throw 'Fake clock read past schedule'}
    $battle.clock.ElapsedMilliseconds=$times[$report.seq-1]
    $report.read=$reads[$report.seq-1]
}
$cancel=[pscustomobject]@{}
$cancel|Add-Member ScriptMethod WaitOne {return $false}
$old=$env:REFLEX_GAME_X_HUD
$rows=@()
try{
    $env:REFLEX_GAME_X_HUD='1'
    foreach($case in @('continuous','gap','sparse')){
        $battle=@{clock=@{ElapsedMilliseconds=0};meterFrame=0;nextMeter=0;lastPct=-1;damage=-1;sameMeter=$false;experimental=1;sent=1}
        $report=@{seq=0}
        $script:events=@()
        if($case -eq 'sparse'){
            $times=@(400,800,4000,8000,227001)
            $reads=@(5,5,5,5,-1)
        }else{
            $times=@(1..22|ForEach-Object {400*$_})+@(227001)
            $reads=@(1..22|ForEach-Object {if($case -eq 'gap' -and ($_ -in 11..15)){-1}else{5}})+@(-1)
        }
        Wait-PrivateOutcome
        $result=$script:events -join '|'
        if($result -cne 'monitor|meter 5|pulse 1 1|pulse 2 1|pulse 3 0'){throw "Unexpected status: $case $result"}
        Write-Output "$case => $result"
        $rows+=@("WIRE`t$case`t$result")
        # Export the *separate generated truth schedule*, restricted to the
        # hypothetical pre-decision cutoff. Pulse is never converted to these
        # samples. The synthetic 227001ms sentinel only ends the wire probe.
        for($i=0;$i -lt $times.Length -and $times[$i] -le 8000;$i++){
            $seq=$i+1
            $rows+=@("SAMPLE`t$case`t$seq`t$($times[$i])`t$($reads[$i])")
        }
    }
}finally{$env:REFLEX_GAME_X_HUD=$old}
# ASCII-only portable format; no private data, captures, paths or names.
[IO.File]::WriteAllLines($Output,[string[]]$rows,[Text.UTF8Encoding]::new($false))
