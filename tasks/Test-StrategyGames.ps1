[CmdletBinding()]
param([string]$Assembly = "$PSScriptRoot\..\ui\bin\Release\net48\ReflexCore.Studio.dll",
      [Parameter(Mandatory)][string]$Scratch)
# Typed receipts and local history only. No private profile, input, model or game.
$ErrorActionPreference='Stop'
$root=[IO.Path]::GetFullPath($Scratch)
if(Test-Path -LiteralPath $root){throw 'Use a new fixture directory.'}
$asm=[Reflection.Assembly]::LoadFrom([IO.Path]::GetFullPath($Assembly))
$instance=[Reflection.BindingFlags]'Instance,NonPublic,Public'
$static=[Reflection.BindingFlags]'Static,NonPublic,Public'
$contract=$asm.GetType('ReflexCore.Studio.GameXContract',$true)
$action=$asm.GetType('ReflexCore.Studio.GameXAction',$true)
$event=$asm.GetType('ReflexCore.Studio.GameXUpdate',$true)
$read=$contract.GetMethod('Read',$instance)
$token=[Guid]::NewGuid().ToString('N')
function New-Request([string]$Name,[int]$Selection=0) {
    $constructor=$contract.GetConstructors($instance)[0]
    $constructor.Invoke(@([Enum]::Parse($action,$Name),$token,$Selection))
}
function Send-Receipt($Request,[string]$Line) {
    $read.Invoke($Request,@("GX1 $token $Line"))
}
function Assert-Rejection([scriptblock]$Operation) {
    try { & $Operation | Out-Null }
    catch {
        if($_.Exception.GetBaseException() -is [IO.InvalidDataException]){return}
        throw
    }
    throw 'Unexpected status accepted.'
}
function New-Board([int]$Selected=0,[int]$Stage=2) {
    "board $Stage 9 23 146000 0"
    foreach($row in 0..15){
        $pick=if($row -eq 6){$Selected}else{0}
        "row $row 128 16 7 $pick"
    }
}
function Read-Outline($Request){
    if($null -ne (Send-Receipt $Request 'outline 1')){throw 'Outline header leaked.'}
    $changes=@(0..15|ForEach-Object {
        $change=Send-Receipt $Request "row $_ 128 0 0 0"
        if($null -ne $change){$change}
    })
    if($changes.Count -ne 1 -or $event.GetField('Kind',$instance).GetValue($changes[0]) -cne 'outline'){
        throw 'A partial view needs its own status.'
    }
}
$hostPath=$env:PSModulePath
$gameProfile=$asm.GetType('ReflexCore.Studio.GameXProfile',$true)
$worker=$gameProfile.GetMethod('WorkerStart',$static).Invoke($null,@($root,$null))
if($worker.EnvironmentVariables.ContainsKey('PSModulePath') -or $env:PSModulePath -cne $hostPath -or
    $worker.EnvironmentVariables['REFLEX_GAME_X_ROOT'] -cne $root -or $worker.UseShellExecute -or
    $worker.FileName -ine (Join-Path ([Environment]::SystemDirectory) 'WindowsPowerShell\v1.0\powershell.exe')){
    throw 'The worker inherited a conflicting shell configuration or changed its parent.'
}
# The signed digest below is of the ASCII string "ReflexCore signature fixture".
# It can't authorize a runnable profile. Verify the protocol, number and hash.
$proof='GX1 3 9999 009DE49BD40527B9BEA2904B87B76E9DEBCA55B4028707738F4BF06263BF50E0 QyGlv28WLqUNqO2Igi1c+JBQZXisImAyvqP7iXs7kuhn4CymmlA93gVhbpeJ6BB5aXVUKhRAGeC4YckFKPc8Zw=='
$verify=$gameProfile.GetMethod('VerifyUpdate',$static)
$choice=$verify.Invoke($null,@($proof))
if([IO.Path]::GetFileName($choice.Item1) -cne 'Control-03-9999.ps1' -or
    $choice.Item2 -cne $proof.Split(' ')[3]){throw 'Wrong profile identity.'}
foreach($bad in @($proof.Replace('GX1','GX2'),$proof.Replace(' 3 ',' 4 '),$proof.Replace('9999','0001'),
    $proof.Replace($choice.Item2,('0'*64)),($proof+' '),($proof.Substring(0,125)+'!'+$proof.Substring(126)))){
    Assert-Rejection {$verify.Invoke($null,@($bad))}
}
foreach($mode in 'Check','Plan','Play','Again','Find','Open'){
    $probe=New-Request $mode
    Assert-Rejection { Send-Receipt $probe 'phase 2' }
    foreach($part in 1..4){
        Send-Receipt $probe "phase $part"|Out-Null
        Assert-Rejection { Send-Receipt $probe "phase $part" }
        if($part -lt 4){Assert-Rejection { Send-Receipt $probe 'village' }}
    }
    if($mode -in 'Play','Find','Open'){
        Send-Receipt $probe 'reconnect'|Out-Null
        foreach($late in 'reconnect','village','field 1','done'){
            Assert-Rejection { Send-Receipt $probe $late }
        }
        Send-Receipt $probe 'resumed'|Out-Null
        Assert-Rejection { Send-Receipt $probe 'reconnect' }
        Send-Receipt $probe 'village'|Out-Null
        Send-Receipt $probe 'blocked 3'|Out-Null
    }else{
        Assert-Rejection { Send-Receipt $probe 'reconnect' }
        Send-Receipt $probe 'blocked 20'|Out-Null
    }
}
$cut=New-Request Check
Send-Receipt $cut 'field 1'|Out-Null
Read-Outline $cut
foreach($invalid in 'widen 1','done','thinking','outline 1','blocked 20'){
    Assert-Rejection { Send-Receipt $cut $invalid }
}
Send-Receipt $cut 'blocked 14'|Out-Null
$frame=New-Request Open
Send-Receipt $frame 'field 1'|Out-Null
foreach($n in 1..4){
    Read-Outline $frame
    Send-Receipt $frame "widen $n"|Out-Null
    Assert-Rejection { Send-Receipt $frame "widen $n" }
}
Read-Outline $frame
Assert-Rejection { Send-Receipt $frame 'widen 5' }
New-Board 0 1|ForEach-Object {Send-Receipt $frame $_|Out-Null}
Send-Receipt $frame done|Out-Null
$partial=New-Request Plan
Send-Receipt $partial 'field 1'|Out-Null
Send-Receipt $partial 'outline 1'|Out-Null
Assert-Rejection { Send-Receipt $partial 'row 0 128 1 4 0' }
Assert-Rejection { Send-Receipt $partial 'thinking' }
$ranked=New-Request Plan
Send-Receipt $ranked 'field 2'|Out-Null
New-Board|ForEach-Object {Send-Receipt $ranked $_|Out-Null}
Assert-Rejection { Send-Receipt $ranked thinking }
Assert-Rejection { Send-Receipt $ranked 'routes 400 420 0' }
$contract.GetProperty('NativeOnly',$instance).SetValue($ranked,$true)
Send-Receipt $ranked 'routes 400 420 440'|Out-Null
Assert-Rejection { Send-Receipt $ranked 'routes 410 420 440' }
Send-Receipt $ranked thinking|Out-Null
Assert-Rejection { Send-Receipt $ranked 'plan 1 1 1 0 1 0 12' }
Assert-Rejection { Send-Receipt $ranked 'ranked 1 1 1 0 1 0 123' }
Assert-Rejection { Send-Receipt $ranked 'plan 1 1 1 0 1 0 0' }
Send-Receipt $ranked 'ranked 1 1 1 0 1 0 0'|Out-Null
New-Board 1|ForEach-Object {Send-Receipt $ranked $_|Out-Null}
Send-Receipt $ranked done|Out-Null

$a=New-Request Check
Send-Receipt $a 'result 1'|Out-Null
if($null -ne (Send-Receipt $a 'score 3 100')){throw 'Score leaked before the terminal status.'}
$final=Send-Receipt $a done
if(($event.GetField('Numbers',$instance).GetValue($final) -join ',') -cne '3,100'){throw 'Lost score.'}
Assert-Rejection { Send-Receipt $a done }
$b=New-Request Check
Assert-Rejection { $read.Invoke($b,@('GX1 incorrect field 2')) }
Assert-Rejection { Send-Receipt $b 'field -1' }
Assert-Rejection { Send-Receipt $b 'board 1 4 25 31 1' }
Send-Receipt $b 'result 1'|Out-Null
Assert-Rejection { Send-Receipt $b 'score 2 100' }
Assert-Rejection { Send-Receipt $b done }
$c=New-Request Play 1
Assert-Rejection { Send-Receipt $c 'field 2' }
$d=New-Request Plan
Send-Receipt $d 'field 2'|Out-Null
Assert-Rejection { Send-Receipt $d 'board 2 7 11 510 1' }
Send-Receipt $d 'board 2 7 11 510 0'|Out-Null
Assert-Rejection { Send-Receipt $d 'row 1 256 32 3 0' }
Assert-Rejection { Send-Receipt $d 'row 0 256 32 3 4' }
Assert-Rejection { Send-Receipt $d thinking }
Send-Receipt $d 'blocked 8'|Out-Null

foreach($mode in 'Check','Plan','Play','Again','Open'){
    $test=New-Request $mode
    if($mode -ceq 'Again'){Send-Receipt $test 'result 2'|Out-Null}
    Send-Receipt $test 'field 2'|Out-Null
    $updates=@(New-Board|ForEach-Object {$item=Send-Receipt $test $_;if($null -ne $item){$item}})
    if($updates.Count -ne 1 -or $event.GetField('Map',$instance).GetValue($updates[0]).Length -ne 16){throw 'Partial map exposed.'}
    if($mode -in 'Plan','Play'){
        Send-Receipt $test 'routes 310 290 312'|Out-Null
        Send-Receipt $test thinking|Out-Null
        Send-Receipt $test 'plan 3 0 1 0 0 1 11200'|Out-Null
        Assert-Rejection { Send-Receipt $test executing }
        New-Board 7|ForEach-Object {Send-Receipt $test $_|Out-Null}
    }
    if($mode -ceq 'Play'){
        Send-Receipt $test executing|Out-Null
        Assert-Rejection { Send-Receipt $test watching }
        Assert-Rejection { Send-Receipt $test 'applied 5' }
        Assert-Rejection { Send-Receipt $test 'wave 3 11' }
        Send-Receipt $test 'wave 1 3'|Out-Null
        Send-Receipt $test 'wave 2 2'|Out-Null
        Send-Receipt $test 'applied 5'|Out-Null
        Send-Receipt $test 'wave 1 10'|Out-Null
        foreach($n in 10,15){Send-Receipt $test "applied $n"|Out-Null}
        Assert-Rejection { Send-Receipt $test 'wave 4 12' }
        Send-Receipt $test 'wave 4 11'|Out-Null
        foreach($n in 20,25,26){Send-Receipt $test "applied $n"|Out-Null}
        Assert-Rejection { Send-Receipt $test 'applied 26' }
        Send-Receipt $test watching|Out-Null
        Send-Receipt $test 'progress 2 74'|Out-Null
        Assert-Rejection { Send-Receipt $test 'progress 2 64' }
        Assert-Rejection { Send-Receipt $test done }
        Assert-Rejection { Send-Receipt $test 'score 1 90' }
        Send-Receipt $test 'score 3 100'|Out-Null
    }else{
        Assert-Rejection { Send-Receipt $test executing }
    }
    Send-Receipt $test done|Out-Null
}
$state=$asm.GetType('ReflexCore.Studio.PracticeRecord',$true)
$kind=$state.GetField('Kind',$instance).FieldType
$save=$state.GetMethod('Save',$instance)
$load=$state.GetMethod('Load',$static)
$path=[IO.Path]::Combine($root,'practice-results.v1')
[void][IO.Directory]::CreateDirectory($root)
try{
    for($i=0;$i -lt 21;$i++){
        $item=[Activator]::CreateInstance($state,$true)
        $attrs=@{Utc=[DateTime]::UtcNow.AddMinutes($i);Run=[Guid]::NewGuid();Exercise=1;Damage=100;Stars=3;Kind=[Enum]::Parse($kind,'Reading')}
        if(!$i){$attrs.Kind=[Enum]::Parse($kind,'Final')}
        foreach($key in $attrs.Keys){$state.GetField($key,$instance).SetValue($item,$attrs[$key])}
        $save.Invoke($item,@($path))
    }
    $save.Invoke($item,@($path))
    $restored=$load.Invoke($null,@($path))
    if($restored.Count -ne 17 -or $state.GetField('Kind',$instance).GetValue($restored[16]).ToString() -cne 'Final'){
        throw 'A live reading displaced the best final result or a duplicate was stored.'
    }
    [IO.File]::WriteAllText($path,'interrupted')
    Assert-Rejection { $save.Invoke($item,@($path)) }
    if([IO.File]::ReadAllText($path) -cne 'interrupted'){throw 'Damaged history was overwritten.'}
}finally{
    if([IO.File]::Exists($path)){[IO.File]::Delete($path)}
    [IO.Directory]::Delete($root,$false)
}
'PASS: Strategy Games private protocol, complete field maps, score provenance and bounded local history.'
