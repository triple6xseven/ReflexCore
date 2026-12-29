[CmdletBinding()]
param([string]$Assembly,
      [Parameter(Mandatory)][string]$Scratch)
# In-memory readers and local history only. No private profile, input, model or game.
$ErrorActionPreference='Stop'
& (Join-Path $PSScriptRoot 'Test-VillageObservations.ps1')
if (!$Assembly) { $Assembly = Join-Path $PSScriptRoot '..\ui\bin\Release\net48\ReflexCore.Studio.dll' }
$root=[IO.Path]::GetFullPath($Scratch)
if(Test-Path -LiteralPath $root){throw 'Use a new fixture directory.'}
$asm=[Reflection.Assembly]::LoadFrom([IO.Path]::GetFullPath($Assembly))
& (Join-Path $PSScriptRoot 'Test-StrategyViewport.ps1') -Assembly $Assembly
$instance=[Reflection.BindingFlags]'Instance,NonPublic,Public'
$static=[Reflection.BindingFlags]'Static,NonPublic,Public'
& {
    $inputMode=$asm.GetType('ReflexCore.Studio.StudioWindow+GameXView',$true).GetMethod('BattleInput',$static)
    $selectEngine=$inputMode.DeclaringType.GetMethod('BattleEngine',$static)
    $ownerType=$asm.GetType('ReflexCore.Studio.PracticeOwner',$true)
    foreach($name in 'Here','Random'){
        $actionValue=[Enum]::Parse($asm.GetType('ReflexCore.Studio.GameXAction',$true),$name)
        foreach($bridge in $false,$true){
            $owner=$ownerType.GetConstructors($instance)[0].Invoke(@($env:TEMP))
            $run=if($bridge){$ownerType.GetMethod('BeginControl',$instance).Invoke($owner,@([guid]::NewGuid(),$actionValue,0,'test',[uint32]0))}
                 else{$ownerType.GetMethod('Begin',$instance).Invoke($owner,@($actionValue,0,$true,'test',[uint32]0))}
            try{
                $remote=$run.GetType().GetField('Bridge',$instance).GetValue($run)
                $picked=$selectEngine.Invoke($null,@($actionValue,!$remote,$true,$true,$false,$false,3))
                if($remote -ne $bridge -or $picked -ne $(if($bridge){-1}else{0})){throw "Lost caller identity for $name"}
            }finally{$run.Dispose()}
        }
    }
    foreach($route in [Enum]::GetValues($asm.GetType('ReflexCore.Studio.GameXAction',$true))){
        foreach($mask in 0..15){
            $bridge=[bool]($mask -band 1); $shared=[bool]($mask -band 2)
            $keep=[bool]($mask -band 4); $guest=[bool]($mask -band 8)
            $mode=$inputMode.Invoke($null,@($route,$bridge,$shared,$keep,$guest))
            $local=!$bridge -and $route.ToString() -in 'Random','Here','Goblins'
            $automatic=$guest -and $route.ToString() -eq 'Random'
            $want=if(!$local){0}elseif($keep){2}elseif($shared -or $automatic){1}else{0}
            if($mode.Item1 -ne $want -or $mode.Item2 -ne !($local -and ($keep -or $shared))){
                throw "Unexpected transport or focus mode for $route / $mask"
            }
        }
        # A local button can read live cards without inheriting a stale forced AI choice.
        foreach($mask in 0..31){
            $direct=[bool]($mask -band 1); $cards=[bool]($mask -band 2)
            $guest=[bool]($mask -band 4); $series=[bool]($mask -band 8); $custom=[bool]($mask -band 16)
            $engine=$selectEngine.Invoke($null,@($route,$direct,$cards,$guest,$series,$custom,3))
            $want=-1
            if($cards -and $route.ToString() -in 'Random','Here','Goblins'){
                if($custom){$want=3}
                elseif($direct -and $route.ToString() -eq 'Here'){$want=0}
                elseif($direct -and $route.ToString() -eq 'Random' -and $guest -and !$series){$want=0}
            }
            if($engine -ne $want){throw "Unexpected live deck for $route / $mask"}
        }
    }
}
# No process enumeration or sockets. Verify the same group membership
# rules that the local controller uses at every fresh peer check.
& {
    $peer=$asm.GetType('ReflexCore.Studio.GameXPeer',$true)
    $select=$peer.GetMethod('SelectFamily',$static)
    $members=[Collections.Generic.Dictionary[int,int]]::new()
    $members.Add(20,1); $members.Add(21,20); $members.Add(22,20); $members.Add(23,22)
    $group=$select.Invoke($null,@($members,21))
    if($group.Parent -ne 20 -or (($group.Owners|Sort-Object) -join ',') -cne '21,22'){throw 'Sibling check failed'}
    foreach($test in 20,31){
        $rejected=$false
        try { $null=$select.Invoke($null,@($members,$test)) }
        catch { $rejected=$_.Exception.GetBaseException() -is [IO.InvalidDataException] }
        if(!$rejected){throw 'Accepted an incomplete VM family'}
    }
}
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
function New-VillageRequest {
    $req=New-Request Random
    $contract.GetProperty('NativeOnly',$instance).SetValue($req,$true)
    foreach($part in @('phase 1','phase 2','phase 3','phase 4','reconnect','resumed','navigation 1','navigation 2',
            'army 17','search','survey 1 7 17','survey 4 6','scanInfo 61 235 31 76 0 28','approach 2 7 28 800 4 17')){
        Send-Receipt $req $part | Out-Null
    }
    return $req
}
& {
    $menu=New-Request Random
    $contract.GetProperty('NativeOnly',$instance).SetValue($menu,$true)
    foreach($part in 'phase 1','phase 2','phase 3','phase 4','navigation 1'){
        Send-Receipt $menu $part|Out-Null
    }
    $stop=Send-Receipt $menu 'blocked 26'
    if($event.GetField('Text',$instance).GetValue($stop) -notlike '*notice over Battle*'){
        throw 'Missing guidance for an interrupted Battle menu'
    }
}
# These reasons identify a failed army review. A status never authorizes
# another search, and a field or experimental request cannot emit one.
& {
    function Start-Review([string]$route,[int]$rapid=0){
        $check=New-Request $route
        $contract.GetProperty('NativeOnly',$instance).SetValue($check,$true)
        if($rapid){$contract.GetProperty('Assault',$instance).SetValue($check,$rapid)}
        foreach($part in 'phase 1','phase 2','phase 3','phase 4'){Send-Receipt $check $part|Out-Null}
        return $check
    }
    $messages=@('My Army changed','Troop count unclear','Leading troop or count changed','Army readers disagree','No fresh army frame')
    foreach($code in 44..48){
        foreach($route in 'Random','Check'){
            $check=Start-Review $route
            $stop=Send-Receipt $check "blocked $code"
            if(!$event.GetField('Text',$instance).GetValue($stop).StartsWith($messages[$code-44])){throw "Army guidance $route $code"}
            Assert-Rejection { Send-Receipt $check 'search' }
        }
        Assert-Rejection { Send-Receipt (Start-Review Here) "blocked $code" }
        Assert-Rejection { Send-Receipt (Start-Review Random 1) "blocked $code" }
        Assert-Rejection { Send-Receipt (New-VillageRequest) "blocked $code" }
    }
    $check=Start-Review Random
    Send-Receipt $check 'navigation 2'|Out-Null
    $stop=Send-Receipt $check 'blocked 26'
    if ($event.GetField('Text',$instance).GetValue($stop) -notlike 'Find a Match sent.*My Army*'){
        throw 'Missing guidance after Find a Match'
    }
    $check=Start-Review Here 1
    Assert-Rejection { Send-Receipt $check 'search' }
    $stop=Send-Receipt $check 'blocked 38'
    if ($event.GetField('Text',$instance).GetValue($stop) -notlike '*partial army*'){throw 'Gave a fresh-field hint for an ongoing battle'}
    $check=Start-Review Random 1
    foreach($part in 'navigation 1','navigation 2','search'){Send-Receipt $check $part|Out-Null}
    Assert-Rejection { Send-Receipt $check 'search' }
    $check=Start-Review Random
    Send-Receipt $check 'army 8'|Out-Null
    $stop=Send-Receipt $check 'blocked 27'
    if($event.GetField('Text',$instance).GetValue($stop) -notlike 'Lead count confirmed (8)*'){throw 'Lost the confirmed lead count'}
    $resultType=$asm.GetType('ReflexCore.Studio.AssaultResult',$true)
    $order=[Activator]::CreateInstance($event,$true)
    $event.GetField('Kind',$instance).SetValue($order,'order')
    $event.GetField('Numbers',$instance).SetValue($order,[int[]]@(1,4,3))
    foreach($route in 'Here','Random'){
        $result=$resultType.GetConstructors($instance)[0].Invoke(@([guid]::NewGuid(),[DateTime]::UtcNow,('A'*24),'abc1234',[Enum]::Parse($action,$route),0,1))
        $resultType.GetMethod('Observe',$instance).Invoke($result,@($order))
        $resultType.GetMethod('Finish',$instance).Invoke($result,@(0,[int[]]@(3,100)))
        $lesson=$resultType.GetProperty('Lesson',$instance).GetValue($result)
        if(($null -ne $lesson) -ne ($route -eq 'Random')){throw "Incorrect credit for $route"}
    }
    $check=Start-Review Random
    Send-Receipt $check 'army 17'|Out-Null
    Assert-Rejection { Send-Receipt $check 'blocked 45' }
    Send-Receipt $check 'blocked 48'|Out-Null
    Assert-Rejection { Send-Receipt (Start-Review Check) 'blocked 49' }
    Assert-Rejection { Send-Receipt (Start-Review Random) 'blocked 44 1' }
}
# An experimental hand can report a real opening count and one bounded
# remainder pass. Repeated counts never inflate verified game results.
& {
    $req=New-Request Here
    $contract.GetProperty('NativeOnly',$instance).SetValue($req,$true)
    $contract.GetProperty('Assault',$instance).SetValue($req,1)
    foreach($part in 'phase 1','phase 2','phase 3','phase 4','onField 0'){
        Send-Receipt $req $part|Out-Null
    }
    foreach($part in 'assault 1 4 5 823 0 0','assault 1 4 5 823 0 4033','assault 1 4 5 823 2 4'){
        Assert-Rejection {Send-Receipt $req $part}
    }
    Send-Receipt $req 'assault 1 4 5 823 0 26'|Out-Null
    foreach($row in 0..15){$board=Send-Receipt $req "line $row 0 0 1 $(if($row -eq 6){1}else{0})"}
    $values=$event.GetField('Numbers',$instance).GetValue($board)
    if($values[2] -ne 26 -or $values[3] -ne 823){throw 'Lost the route count or elapsed time.'}
    Send-Receipt $req 'estimate 2 5'|Out-Null
    Assert-Rejection {Send-Receipt $req 'order 17 1 0'}
    Send-Receipt $req 'order 19 3 2'|Out-Null
    Send-Receipt $req 'order 23 1 0'|Out-Null
    Send-Receipt $req 'order 17 1 1'|Out-Null
    Assert-Rejection {Send-Receipt $req 'order 17 1 0'}
    Assert-Rejection {Send-Receipt $req 'order 20 1 0'}
    Assert-Rejection {Send-Receipt $req 'pocket 1 0 6'}
    Send-Receipt $req 'pocket 1 0 2'|Out-Null
    Send-Receipt $req 'monitor'|Out-Null
}
# Only a complete, newly observed formation can promote the remaining
# slots to support. Generic slot orders cannot be replayed after the switch.
& {
    $front=New-Request Here
    $contract.GetProperty('NativeOnly',$instance).SetValue($front,$true)
    $contract.GetProperty('Assault',$instance).SetValue($front,1)
    foreach($part in 'phase 1','phase 2','phase 3','phase 4','onField 0','assault 1 7 13 824 0 40'){
        Send-Receipt $front $part|Out-Null
    }
    foreach($row in 0..15){Send-Receipt $front "line $row 0 0 1 $(if($row -eq 6){1}else{0})"|Out-Null}
    Send-Receipt $front 'estimate 2 13'|Out-Null
    foreach($slot in 19..26){Send-Receipt $front "order $slot 1 0"|Out-Null}
    Assert-Rejection {Send-Receipt $front 'sectors 0 0 1 3'}
    Send-Receipt $front 'pocket 0 0 0'|Out-Null
    Assert-Rejection {Send-Receipt $front 'sectors 0 0 1 4'}
    Assert-Rejection {Send-Receipt $front 'order 16 4 0'}
    Send-Receipt $front 'sectors 0 0 1 3'|Out-Null
    foreach($bad in 'order 27 1 0','order 15 1 0','order 16 5 0','order 16 1 1','hand 4 5 0 0'){
        Assert-Rejection {Send-Receipt $front $bad}
    }
    Send-Receipt $front 'order 11 1 0'|Out-Null
    foreach($bad in 'order 16 4 2 1','order 16 1 1 2','order 16 2 0 0','order 16 5 1 1','order 14 2 1 1'){
        Assert-Rejection {Send-Receipt $front $bad}
    }
    $receipt=Send-Receipt $front 'order 16 4 2 9'
    if($event.GetField('Text',$instance).GetValue($receipt) -notlike '*2 dimmed with health visible*'){throw 'Lost power observation'}
    Assert-Rejection {Send-Receipt $front 'order 16 4 0'}
    Send-Receipt $front 'order 10 3 3'|Out-Null
    $hand=Send-Receipt $front 'hand 3 5 8191 0'
    if($event.GetField('Text',$instance).GetValue($hand) -notlike '*Troops 3/3*Spells 5/5*Heroes 4/4*2 dimmed with health visible*'){
        throw 'Lost observed formation summary'
    }
    Assert-Rejection {Send-Receipt $front 'order 12 1 0'}
    Send-Receipt $front 'monitor'|Out-Null
}
# A single measured card is one slot. Its quantity is a different number.
& {
    $one=New-Request Goblins
    $contract.GetProperty('NativeOnly',$instance).SetValue($one,$true)
    $contract.GetProperty('Assault',$instance).SetValue($one,1)
    foreach($part in 'phase 1','phase 2','phase 3','phase 4','campaign 3 2','onField 0','assault 1 3 1 25000 0 16'){
        Send-Receipt $one $part|Out-Null
    }
    foreach($row in 0..15){Send-Receipt $one "line $row 0 0 1 $(if($row -eq 6){1}else{0})"|Out-Null}
    Assert-Rejection {Send-Receipt $one 'estimate 2 0'}
    Assert-Rejection {Send-Receipt $one 'estimate 2 2'}
    Send-Receipt $one 'estimate 2 1'|Out-Null
    Assert-Rejection {Send-Receipt $one 'order 20 1 1'}
    Assert-Rejection {Send-Receipt $one 'order 1 1 1'}
    $single=Send-Receipt $one 'order 19 20 17'
    if($event.GetField('Text',$instance).GetValue($single) -notlike '*Card 1/1*20 sent*17 observed*'){
        throw 'Lost the count, slot identity or observed change for a single card'
    }
}
# An estimated opening can report commands and a real final. It cannot
# masquerade as confirmed expenditure or get replayed by a standard run.
& {
    $rush=New-Request Goblins
    $contract.GetProperty('NativeOnly',$instance).SetValue($rush,$true)
    $contract.GetProperty('Assault',$instance).SetValue($rush,1)
    foreach($part in 'phase 1','phase 2','phase 3','phase 4','campaign 3 2','onField 0'){
        Send-Receipt $rush $part|Out-Null
    }
    Assert-Rejection {Send-Receipt $rush 'framing 2 1'}
    Send-Receipt $rush 'framing 1 1'|Out-Null
    Assert-Rejection {Send-Receipt $rush 'framing 1 1'}
    Send-Receipt $rush 'framing 2 0'|Out-Null
    Assert-Rejection {Send-Receipt $rush 'framing 3 1'}
    Assert-Rejection {Send-Receipt $rush 'assault 2 3 8 25000 1'}
    Send-Receipt $rush 'assault 1 3 8 25000 1'|Out-Null
    foreach($row in 0..15){Send-Receipt $rush "line $row 0 0 1 $(if($row -eq 6){1}else{0})"|Out-Null}
    foreach($part in 'deployed 8 0','order 2 1 2','monitor','villageScore 3 100'){
        Assert-Rejection {Send-Receipt $rush $part}
    }
    Send-Receipt $rush 'estimate 1 3'|Out-Null
    Assert-Rejection {Send-Receipt $rush 'estimate 1 3'}
    Send-Receipt $rush 'order 1 8 5'|Out-Null
    Send-Receipt $rush 'recovery 3 1'|Out-Null
    Send-Receipt $rush 'pocket 0 0 1'|Out-Null
    Assert-Rejection {Send-Receipt $rush 'pocket 0 0 0'}
    Assert-Rejection {Send-Receipt $rush 'order 18 1 1'}
    Assert-Rejection {Send-Receipt $rush 'sectors 2 150 1'}
    Assert-Rejection {Send-Receipt $rush 'hand 4 6 32767 0'}
    Send-Receipt $rush 'sectors 0 0 1'|Out-Null
    $siege=Send-Receipt $rush 'order 2 1 0'
    if($event.GetField('Text',$instance).GetValue($siege) -notlike '*Siege*9 sent*5 observed*'){throw 'Estimated dispatch was counted as confirmed'}
    Assert-Rejection {Send-Receipt $rush 'order 2 1 0'}
    Assert-Rejection {Send-Receipt $rush 'order 18 2 1'}
    Send-Receipt $rush 'order 18 1 1'|Out-Null
    foreach($part in 'hand 3 5 0 0','hand 4 5 16384 0','hand 3 6 16384 0','hand 3 6 0 16384','hand 2 6 0 0','hand 4 6 2 2','hand 4 6 0 -1'){
        Assert-Rejection {Send-Receipt $rush $part}
    }
    # Two distinct card states on a 15-slot bar, with one active troop
    # and one uncertain spell. The readback cannot change order counts.
    $hand=Send-Receipt $rush 'hand 4 6 16381 16384'
    $detail=$event.GetField('Text',$instance).GetValue($hand)
    if($detail -notlike '*Troops 3/4*Spells 5/6*Siege 1/1*Heroes 4/4*Still lit*T2*Unclear*S6*10 commands sent*6 immediate*'){
        throw "Card summary mismatch ($detail)"
    }
    Assert-Rejection {Send-Receipt $rush 'hand 4 6 32767 0'}
    Assert-Rejection {Send-Receipt $rush 'order 7 6 6'}
    Assert-Rejection {Send-Receipt $rush 'ground 8 0'}
    $landing=Send-Receipt $rush 'ground 5 1'
    if($event.GetField('Text',$instance).GetValue($landing) -notlike '*2 skipped*1 retired*'){throw 'Bad ground evidence'}
    Assert-Rejection {Send-Receipt $rush 'ground 5 1'}
    Send-Receipt $rush 'monitor'|Out-Null
    Assert-Rejection {Send-Receipt $rush 'order 7 6 6'}
    Send-Receipt $rush 'villageScore 3 100'|Out-Null
    $state=$event.GetField('VillageResult',$instance)
    if($state.GetValue((Send-Receipt $rush 'done')).ToString() -cne 'FinalConfirmed'){
        throw 'Verified final lost its terminal classification.'
    }
    # Reuse the same dispatch evidence. The score reader may finish with
    # no final, be interrupted after release, or be stopped by the user.
    foreach($ending in 'done','blocked 39','blocked 5','conflict'){
        $passive=New-Request Here
        $contract.GetProperty('NativeOnly',$instance).SetValue($passive,$true)
        $contract.GetProperty('Assault',$instance).SetValue($passive,1)
        foreach($part in 'phase 1','phase 2','phase 3','phase 4','onField 0','assault 1 3 8 25000 1'){
            Send-Receipt $passive $part|Out-Null
        }
        foreach($row in 0..15){Send-Receipt $passive "line $row 0 0 1 $(if($row -eq 6){1}else{0})"|Out-Null}
        foreach($part in 'estimate 1 3','order 1 8 5','monitor','meter 29'){
            Send-Receipt $passive $part|Out-Null
        }
        Assert-Rejection {Send-Receipt $passive 'order 2 1 1'}
        if($ending -eq 'conflict'){
            Send-Receipt $passive 'meter 68'|Out-Null
            foreach($invalid in 'panelScore 2 66 69','panelScore 2 69 68','panelScore 3 66 68','villageScore 2 66'){
                Assert-Rejection {Send-Receipt $passive $invalid}
            }
            Send-Receipt $passive 'panelScore 2 66 68'|Out-Null
            Assert-Rejection {Send-Receipt $passive 'meter 77'}
            Assert-Rejection {Send-Receipt $passive 'villageScore 3 100'}
            $ended=Send-Receipt $passive 'done'
            if($state.GetValue($ended).ToString() -cne 'FinalUnavailable' -or
                $event.GetField('Text',$instance).GetValue($ended) -notlike '*66%*68%*Excluded from learning*'){
                throw 'Panel conflict lost or promoted to a confirmed score.'
            }
            continue
        }
        $ended=Send-Receipt $passive $ending
        $text=$event.GetField('Text',$instance).GetValue($ended)
        $receipt=$state.GetValue($ended).ToString()
        switch($ending){
            'done' {
              if($receipt -cne 'FinalUnavailable' -or $text -notlike '*Final score unavailable*'){
                  throw 'A live meter or dispatch cannot stand in for a final score.'
              }
            }
            'blocked 39' {
              if($receipt -cne 'None' -or $text -notlike '*Result observation*after control was released*'){
                  throw 'Passive read failure was not distinguished from deployment.'
              }
            }
            'blocked 5' {
              if($receipt -cne 'None' -or $text -notlike '*stop or window change*'){
                  throw 'Requested stop lost its terminal classification.'
              }
            }
        }
        Assert-Rejection {Send-Receipt $passive 'villageScore 3 100'}
    }
    foreach($engine in 1,2,3){
        $test=New-Request Here
        Assert-Rejection {$contract.GetProperty('Engine',$instance).SetValue($test,$engine)}
        $contract.GetProperty('Assault',$instance).SetValue($test,1)
        $contract.GetProperty('Engine',$instance).SetValue($test,$engine)
        $contract.GetProperty('NativeOnly',$instance).SetValue($test,($engine -lt 2))
        foreach($part in 'phase 1','phase 2','phase 3','phase 4','onField 0','assault 1 7 8 25000 2'){
            Send-Receipt $test $part|Out-Null
        }
        foreach($row in 0..15){Send-Receipt $test "line $row 0 0 1 $(if($row -eq 6){1}else{0})"|Out-Null}
        Send-Receipt $test 'order 1 8 4'|Out-Null
        Send-Receipt $test 'pocket 0 0 0'|Out-Null
        Assert-Rejection {Send-Receipt $test 'sectors 3 180 6'}
        if($engine -eq 1){Assert-Rejection {Send-Receipt $test 'sectors 2 150 3'}}
        else{
            Assert-Rejection {Send-Receipt $test 'sectors 0 0 4'}
            $model=Send-Receipt $test "sectors $engine 235 2"
            if($event.GetField('Text',$instance).GetValue($model) -notlike '*CLIP*2/5*'){throw 'Missing model receipt'}
            Assert-Rejection {Send-Receipt $test 'sectors 1 100 1'}
            $compact=Send-Receipt $test 'hand 4 5 16383 0'
            if($event.GetField('Text',$instance).GetValue($compact) -notlike '*Troops 4/4*Spells 5/5*Heroes 4/4*'){
                throw 'Expected a centered five-spell hand'
            }
        }
    }
    $normal=New-VillageRequest
    foreach($row in 0..15){Send-Receipt $normal "line $row 4 8 3 $(if($row -eq 6){3}else{0})"|Out-Null}
    Assert-Rejection {Send-Receipt $normal 'order 1 8 1'}
    $type=$asm.GetType('ReflexCore.Studio.AssaultMemory',$true)
    $m=$type.GetConstructors($instance)[0].Invoke(@('profile'))
    $next=$type.GetProperty('Next',$instance)
    foreach($p in 1,2,1,2){
        if($next.GetValue($m) -ne $p){throw 'Did not compare both openings'}
        $type.GetMethod('Record',$instance).Invoke($m,@($p,1,(50+$p*20)))
    }
    if($next.GetValue($m) -ne 2){throw 'Did not prefer better completed attacks'}
}
# An identity failure happens before the first image, regardless of scenery.
$boot=New-Request Random
$contract.GetProperty('NativeOnly',$instance).SetValue($boot,$true)
Send-Receipt $boot 'phase 1'|Out-Null
Send-Receipt $boot 'phase 2'|Out-Null
$fail=Send-Receipt $boot 'blocked 0'
if($event.GetField('Text',$instance).GetValue($fail) -notlike '*controller and runtime*'){
    throw 'Startup failure confused with a field recognition failure.'
}
# A dense scan that missed a formation must not be reported as a missing edge.
foreach($kind in 0,1,2,3,4,5){
    $trial=New-Request Here
    $contract.GetProperty('NativeOnly',$instance).SetValue($trial,$true)
    foreach($part in 'phase 1','phase 2','phase 3','phase 4','onField 17'){
        Send-Receipt $trial $part | Out-Null
    }
    Assert-Rejection { Send-Receipt $trial 'survey 1' }
    Send-Receipt $trial 'survey 0 16 17'|Out-Null
    Send-Receipt $trial 'scanInfo 45 374 81 49 32 700'|Out-Null
    Assert-Rejection { Send-Receipt $trial 'survey 6' }
    if($kind){ Send-Receipt $trial "survey $kind"|Out-Null }
    $failure=Send-Receipt $trial 'blocked 30'
    $why=$event.GetField('Text',$instance).GetValue($failure)
    if($why -like '*Zoom out*' -or ($kind -eq 0 -and $why -notlike '*700*') -or
       ($kind -eq 4 -and $why -notlike '*allocation*')){throw 'Wrong dense field diagnosis'}
}
# A request for an open field must never be treated as permission to
# navigate home, reconnect, or buy a new match.
$here=New-Request Here
Assert-Rejection { Send-Receipt $here 'phase 1' }
$contract.GetProperty('NativeOnly',$instance).SetValue($here,$true)
$random=New-Request Random
$contract.GetProperty('NativeOnly',$instance).SetValue($random,$true)
foreach($p in 1..4){
    Send-Receipt $here "phase $p"|Out-Null
    Send-Receipt $random "phase $p"|Out-Null
}
foreach($bad in 'navigation 1','army 17','search','reconnect','onField 1','onField 61'){
    Assert-Rejection { Send-Receipt $here $bad }
}
Assert-Rejection { Send-Receipt $random 'onField 17' }
# A campaign may only enter the verified solo field after a visible
# selection. Ordinary search, reconnect and re-selection stay distinct.
$solo=New-Request Goblins
$contract.GetProperty('NativeOnly',$instance).SetValue($solo,$true)
foreach($p in 1..4){Send-Receipt $solo "phase $p"|Out-Null}
foreach($bad in 'navigation 1','army 8','onField 8','search','campaign 0 0','campaign 2 3','campaign 13 1'){
    Assert-Rejection {Send-Receipt $solo $bad}
}
foreach($q in $random,$here){Assert-Rejection {Send-Receipt $q 'campaign 3 2'}}
Send-Receipt $solo 'campaign 3 2'|Out-Null
foreach($bad in 'campaign 3 1','reconnect','navigation 1','army 8','search'){Assert-Rejection {Send-Receipt $solo $bad}}
Send-Receipt $solo 'onField 8'|Out-Null
Assert-Rejection {Send-Receipt $solo 'search'}
Send-Receipt $here 'onField 17'|Out-Null
Assert-Rejection { Send-Receipt $here 'onField 17' }
Assert-Rejection { Send-Receipt $here 'search' }
Assert-Rejection { Send-Receipt $here 'survey 3 6' }
Assert-Rejection { Send-Receipt $here 'label' }
Send-Receipt $here 'approach 2 7 28 800 4 17'|Out-Null
foreach($y in 0..15){Send-Receipt $here "line $y 4 8 3 $(if($y -eq 1){3}else{0})"|Out-Null}
Send-Receipt $here 'deployed 1 16'|Out-Null
foreach($n in 1..3){ Send-Receipt $here 'label'|Out-Null }
Assert-Rejection { Send-Receipt $here 'label' }
Assert-Rejection { Send-Receipt $here 'response 1 16 101' }
Assert-Rejection { Send-Receipt $here 'deployed 4 13' }
Send-Receipt $here 'deployed 5 12'|Out-Null
foreach($part in 'deployed 17 0','meter 7','monitor','meter 29','pulse 1 1'){
    Send-Receipt $here $part | Out-Null
}
Assert-Rejection { Send-Receipt $here 'villageScore 0 28' }
Assert-Rejection { Send-Receipt $here 'villageScore 2 29' }
$defeat=Send-Receipt $here 'villageScore 0 29'
if ($event.GetField('Text',$instance).GetValue($defeat) -notlike '*29%*0/3 stars*') {throw 'Zero-star result lost'}
Send-Receipt $here 'done'|Out-Null
$air=New-VillageRequest
foreach($y in 0..15){Send-Receipt $air "line $y 4 8 3 $(if($y -eq 1){3}else{0})"|Out-Null}
foreach($bad in 'flight 3 0 0 0','flight 31 2 0 0','flight 31 0 96 1','flight 7 1 1 0','aid 3 1'){
    Assert-Rejection { Send-Receipt $air $bad }
}
Send-Receipt $air 'flight 15 1 1 0'|Out-Null
Assert-Rejection { Send-Receipt $air 'flight 31 1 1 0' }
Assert-Rejection { Send-Receipt $air 'aid 1 1' }
Assert-Rejection { Send-Receipt $air 'shortcut 2' }
Send-Receipt $air 'deployed 5 12'|Out-Null
Send-Receipt $air 'shortcut 2'|Out-Null
Send-Receipt $air 'shortcut 1'|Out-Null
foreach($bad in 'shortcut 0','shortcut 2','shortcut 1','shortcut 3','shortcut 4','shortcut 1 1',
 'shortcut 4 2','shortcut 4 27','shortcut 4 64','shortcut 4 86','shortcut 4 91','shortcut 4 321',
 'shortcut 5 83','shortcut 6 87','shortcut 1 65','shortcut 3 81','shortcut 4 65 1'){
    Assert-Rejection { Send-Receipt $air $bad }
}
Send-Receipt $air 'shortcut 4 65'|Out-Null
Assert-Rejection { Send-Receipt $air 'shortcut 4 70' }
Assert-Rejection { Send-Receipt $air 'aid 4 1' }
Assert-Rejection { Send-Receipt $air 'aid 3 2' }
foreach($bad in 'aid 3 0 0','aid 3 0 7','aid 3 1 4','aid 2 0 3','aid 3 0 360 270 57 411 18','aid 3 1 199 270 57 411 18','aid 3 1 360 270 131 411 18',
 'aid 3 1 360 270 57 18000 18','aid 3 1 360 270 57 411 12','aid 2 1 360 270 57 400 12'){
    Assert-Rejection { Send-Receipt $air $bad }
}
$cast=Send-Receipt $air 'aid 3 1 360 270 57 411 18'
$zone=$cast.GetType().GetField('Zone',$instance).GetValue($cast)
if(!$zone -or $cast.GetType().GetField('Numbers',$instance).GetValue($cast).Count -ne 2){throw 'Live projection leaked into history.'}
$seconds=$zone.GetType().GetMethod('Seconds',$instance)
$start=$zone.GetType().GetField('received',$instance).GetValue($zone)
if($seconds.Invoke($zone,@([long]$start)) -ne 18 -or
   $seconds.Invoke($zone,@([long]($start+[Diagnostics.Stopwatch]::Frequency*18))) -ne 0){throw 'Stale projection.'}
Assert-Rejection { Send-Receipt $air 'aid 3 1' }
$push=New-VillageRequest
foreach($y in 0..15){Send-Receipt $push "line $y 4 8 3 $(if($y -eq 1){3}else{0})"|Out-Null}
foreach($part in 'flight 31 0 0 0','deployed 5 12','meter 5','tracking 3'){Send-Receipt $push $part|Out-Null}
foreach($part in 'tracking 3','push 2 1 1','hero 1 1'){ Assert-Rejection {Send-Receipt $push $part} }
foreach($part in 'aid 3 1','deployed 17 0','meter 9','push 2 1 1','tracking 4','aid 4 1'){Send-Receipt $push $part|Out-Null}
foreach($part in 'push 2 1 1','tracking 4','hero 1 1'){Assert-Rejection {Send-Receipt $push $part}}
Send-Receipt $push 'hero 2 1'|Out-Null
Assert-Rejection {Send-Receipt $push 'hero 2 1'}
Send-Receipt $push 'hero 1 2'|Out-Null
Assert-Rejection {Send-Receipt $push 'hero 4 1'}
Send-Receipt $push 'monitor'|Out-Null
Assert-Rejection {Send-Receipt $push 'hero 3 1'}
$guard=New-VillageRequest
foreach($y in 0..15){Send-Receipt $guard "line $y 4 8 3 $(if($y -eq 1){3}else{0})"|Out-Null}
foreach($part in 'flight 31 0 0 0','deployed 17 0','meter 9','push 2 1 2'){
    Send-Receipt $guard $part|Out-Null
}
Assert-Rejection { Send-Receipt $guard 'vanguard 2 0' }
Send-Receipt $guard 'aid 4 0 2'|Out-Null
foreach($bad in 'hero 2 1','follow 2 2 0','vanguard 1 0','vanguard 2 12','monitor'){
    Assert-Rejection {Send-Receipt $guard $bad}
}
Send-Receipt $guard 'vanguard 2 0'|Out-Null
foreach($bad in 'vanguard 2 0','follow 2 0 1','follow 1 2 0','aid 2 1','monitor'){
    Assert-Rejection {Send-Receipt $guard $bad}
}
Send-Receipt $guard 'meter 14'|Out-Null
Send-Receipt $guard 'follow 2 0 0'|Out-Null
Assert-Rejection { Send-Receipt $guard 'follow 2 2 0' }
foreach($bad in 'aid 2 0 0 0 0 2','aid 2 1 1 0 7 7','aid 2 0 0 0 7 2','aid 2 0 1 0 7 7'){
    Assert-Rejection {Send-Receipt $guard $bad}
}
Send-Receipt $guard 'aid 2 0 0 0 7 7'|Out-Null
Assert-Rejection { Send-Receipt $guard 'guard 2 0' }
Assert-Rejection { Send-Receipt $guard 'aid 2 1' }
Send-Receipt $guard 'monitor'|Out-Null
# Only an explicitly covered rising front can place the primary before
# healing. The early choice is locked to the lane that passed the probe.
# Confirm the entire stack before the first hero. A final reserve
# locks the entry even without a damage reading or a moving front.
$direct=New-VillageRequest
foreach($y in 0..15){Send-Receipt $direct "line $y 4 8 3 $(if($y -eq 1){3}else{0})"|Out-Null}
foreach($part in 'flight 31 0 0 0','deployed 15 2','response 2 2 101'){Send-Receipt $direct $part|Out-Null}
Assert-Rejection {Send-Receipt $direct 'push 2 0 4'}
Send-Receipt $direct 'deployed 17 0'|Out-Null
foreach($bad in 'push 2 1 4','push 1 0 4','push 0 0 4'){Assert-Rejection {Send-Receipt $direct $bad}}
Send-Receipt $direct 'push 2 0 4'|Out-Null
foreach($bad in 'push 2 0 4','hero 1 1 81','vanguard 1 0 2','monitor'){Assert-Rejection {Send-Receipt $direct $bad}}
foreach($part in 'shortcut 6 87','vanguard 2 0','follow 2 1 0','hero 1 1 81','hero 4 1 82','hero 3 1 69','aid 4 1'){
    Send-Receipt $direct $part|Out-Null
}
Assert-Rejection {Send-Receipt $direct 'hero 3 1 69'}
# Health can be missing on the first and third orders. Any power must
# still belong to its own confirmed slot, never to the last key pressed.
$gaps=New-VillageRequest
foreach($y in 0..15){Send-Receipt $gaps "line $y 4 8 3 $(if($y -eq 1){3}else{0})"|Out-Null}
foreach($part in 'flight 31 0 0 0','deployed 17 0','push 1 0 4','shortcut 6 87','vanguard 1 0','follow 1 0 0'){
    Send-Receipt $gaps $part|Out-Null
}
foreach($bad in 'hero 1 1 87','hero 4 1 82','guard 1 0','shortcut 6 87'){Assert-Rejection {Send-Receipt $gaps $bad}}
foreach($part in 'hero 1 1 81','hero 4 2 82','hero 3 1 69','aid 4 1','aid 2 0 0 0 7 7','guard 1 0'){
    Send-Receipt $gaps $part|Out-Null
}
foreach($bad in 'guard 1 4 35 23','guard 1 4 35 23 2','guard 1 4 35 23 4'){Assert-Rejection {Send-Receipt $gaps $bad}}
foreach($part in 'guard 1 4 35 23 3','guard 1 5 3','guard 1 1'){Send-Receipt $gaps $part|Out-Null}
# An isolated hold on the lead cannot grant a follow-up or a power for it.
foreach($reason in 12,13,14,15,16){
    $held=New-VillageRequest
    foreach($y in 0..15){Send-Receipt $held "line $y 4 8 3 $(if($y -eq 1){3}else{0})"|Out-Null}
    foreach($part in 'flight 31 0 0 0','deployed 17 0','push 1 0 4',"vanguard 1 $reason 1"){
        Send-Receipt $held $part|Out-Null
    }
    foreach($bad in 'follow 1 1 0','guard 1 0','vanguard 1 0','hero 4 1 82'){
        Assert-Rejection {Send-Receipt $held $bad}
    }
    if ($reason -in 12,16) {Assert-Rejection {Send-Receipt $held 'hero 1 1 0'}; continue}
    foreach($part in 'hero 1 1 0','hero 4 2 82','hero 3 2 0','aid 4 1','aid 2 0 0 0 7 7','guard 1 0'){
        Send-Receipt $held $part|Out-Null
    }
    Assert-Rejection {Send-Receipt $held 'guard 1 4 33 22 2'}
    Send-Receipt $held 'guard 1 4 33 22 1'|Out-Null
}
# Skip one uncertain slot without losing the next measured portrait.
$isolated=New-VillageRequest
foreach($y in 0..15){Send-Receipt $isolated "line $y 4 8 3 $(if($y -eq 1){3}else{0})"|Out-Null}
foreach($part in 'flight 31 0 0 0','deployed 17 0','push 1 0 4','shortcut 6 87','vanguard 1 0','follow 1 0 0'){
    Send-Receipt $isolated $part|Out-Null
}
foreach($bad in 'hero 1 0 0 0','hero 1 0 0 33','hero 1 1 0 13','hero 4 0 0 13'){
    Assert-Rejection {Send-Receipt $isolated $bad}
}
foreach($part in 'hero 1 0 0 13','hero 4 1 0','hero 3 2 69','aid 4 1','aid 2 0 0 0 7 7','guard 1 0'){
    Send-Receipt $isolated $part|Out-Null
}
Assert-Rejection {Send-Receipt $isolated 'guard 1 4 33 22 1'}
Send-Receipt $isolated 'guard 1 4 33 22 4'|Out-Null
$mode=New-VillageRequest
foreach($y in 0..15){Send-Receipt $mode "line $y 4 8 3 $(if($y -eq 1){3}else{0})"|Out-Null}
foreach($part in 'flight 31 0 0 0','deployed 17 0','push 1 0 4','shortcut 6 87','vanguard 1 0','follow 1 0 0','hero 1 1 0'){
    Send-Receipt $mode $part|Out-Null
}
$skip=Send-Receipt $mode 'hero 4 0 0 11'
if($event.GetField('Text',$instance).GetValue($skip) -notlike '*Mode shortcut unclear*'){throw 'Missing mode hold'}
Send-Receipt $mode 'hero 3 1 0'|Out-Null
$opening=New-VillageRequest
foreach($y in 0..15){Send-Receipt $opening "line $y 4 8 3 $(if($y -eq 1){3}else{0})"|Out-Null}
foreach($part in 'flight 31 0 0 0','deployed 17 0','meter 9'){Send-Receipt $opening $part|Out-Null}
Assert-Rejection {Send-Receipt $opening 'push 2 2 3'}
Send-Receipt $opening 'push 2 1 3'|Out-Null
foreach($bad in 'tracking 4','aid 4 1','vanguard 1 0 2','shortcut 5 83','monitor'){
    Assert-Rejection {Send-Receipt $opening $bad}
}
foreach($part in 'shortcut 6 87','vanguard 2 0','follow 2 3 0'){Send-Receipt $opening $part|Out-Null}
Assert-Rejection {Send-Receipt $opening 'hero 1 1 81'}
foreach($part in 'tracking 4','shortcut 5 83','aid 4 1','hero 1 1 81'){
    Send-Receipt $opening $part|Out-Null
}
Assert-Rejection {Send-Receipt $opening 'vanguard 2 0'}
# A rejected entry can become viable on a later advance. This is
# observation only until both a new meter and a selection are reported.
$escort=New-VillageRequest
foreach($y in 0..15){Send-Receipt $escort "line $y 4 8 3 $(if($y -eq 1){3}else{0})"|Out-Null}
foreach($part in 'flight 31 0 0 0','deployed 17 0','meter 9','push 2 1 2'){Send-Receipt $escort $part|Out-Null}
Assert-Rejection {Send-Receipt $escort 'escort 2'}
Send-Receipt $escort 'aid 4 1'|Out-Null
Assert-Rejection {Send-Receipt $escort 'escort 1'}
$pending=Send-Receipt $escort 'escort 2'
if($event.GetField('Text',$instance).GetValue($pending) -notlike '*fresh cover*'){throw 'Missing hero wait status'}
foreach($bad in 'escort 2','shortcut 6 87','vanguard 2 0','monitor'){
    Assert-Rejection {Send-Receipt $escort $bad}
}
Send-Receipt $escort 'meter 11'|Out-Null
Assert-Rejection {Send-Receipt $escort 'vanguard 2 0'}
Send-Receipt $escort 'shortcut 6 87'|Out-Null
Assert-Rejection {Send-Receipt $escort 'escort 2'}
foreach($part in 'vanguard 2 0','follow 2 3 0'){Send-Receipt $escort $part|Out-Null}
Assert-Rejection {Send-Receipt $escort 'escort 2'}
# Current formation events are ordered by bound portrait. No legacy
# sender, duplicate key or unverified deployment can advance the group.
foreach($lost in $false,$true){
    $squad=New-VillageRequest
    foreach($y in 0..15){Send-Receipt $squad "line $y 4 8 3 $(if($y -eq 1){3}else{0})"|Out-Null}
    foreach($part in 'flight 31 0 0 0','deployed 17 0','meter 9','push 2 1 2','aid 4 1','shortcut 6 87','vanguard 2 0'){
        Send-Receipt $squad $part|Out-Null
    }
    Assert-Rejection { Send-Receipt $squad 'hero 1 1 81' }
    Send-Receipt $squad 'follow 2 3 0'|Out-Null
    foreach($bad in 'hero 1 1','hero 1 1 87','hero 4 1 81','hero 1 0 81','hero 1 1 0'){
        Assert-Rejection { Send-Receipt $squad $bad }
    }
    Send-Receipt $squad 'hero 1 1 81'|Out-Null
    Assert-Rejection { Send-Receipt $squad 'hero 4 1 81' }
    if($lost){
        Send-Receipt $squad 'hero 4 2 82'|Out-Null
        Assert-Rejection { Send-Receipt $squad 'hero 3 1 69' }
        Send-Receipt $squad 'aid 2 0 0 0 7 7'|Out-Null
    }else{
        Send-Receipt $squad 'hero 4 1 82'|Out-Null
        Send-Receipt $squad 'hero 3 1 69'|Out-Null
        Send-Receipt $squad 'aid 2 0 0 0 0 2'|Out-Null
    }
    Assert-Rejection { Send-Receipt $squad 'hero 1 1 65' }
    Send-Receipt $squad 'guard 2 0'|Out-Null
    if($lost){Assert-Rejection {Send-Receipt $squad 'guard 2 4 34 23 4'}}
    Send-Receipt $squad 'guard 2 4 35 22 1'|Out-Null
    foreach($bad in 'guard 2 4 34 23 2','guard 2 5 2','guard 2 1','monitor'){
        Assert-Rejection { Send-Receipt $squad $bad }
    }
    Send-Receipt $squad 'guard 2 5 1'|Out-Null
    Assert-Rejection {Send-Receipt $squad 'guard 2 4 35 22 1'}
    Send-Receipt $squad 'guard 2 4 34 23 2'|Out-Null
    Send-Receipt $squad 'guard 2 6 2'|Out-Null
    Assert-Rejection {Send-Receipt $squad 'guard 2 4 34 23 4'}
    Send-Receipt $squad 'guard 2 2'|Out-Null
    Send-Receipt $squad 'monitor'|Out-Null
}
# Live-only changes must name the initial entry. A fallback from a flat
# meter cannot switch back to the lane that was deliberately left behind.
foreach($kind in 1,2){
    $recheck=New-VillageRequest
    foreach($y in 0..15){Send-Receipt $recheck "line $y 4 8 3 $(if($y -eq 1){3}else{0})"|Out-Null}
    foreach($part in 'flight 31 0 0 0','deployed 17 0','meter 9',"push 2 $kind 2",'aid 4 1'){
        Send-Receipt $recheck $part|Out-Null
    }
    foreach($bad in 'vanguard 1 0 1','vanguard 0 0 2','vanguard 2 0 2','vanguard 1 17 2','vanguard 2 12 1'){
        Assert-Rejection {Send-Receipt $recheck $bad}
    }
    if($kind -eq 1){
        $update=Send-Receipt $recheck 'vanguard 1 0 2'
        if($event.GetField('Text',$instance).GetValue($update) -notlike '*Entry 2*1*'){throw 'Missing changed entry'}
        Assert-Rejection {Send-Receipt $recheck 'follow 2 2 0'}
        Send-Receipt $recheck 'follow 1 2 0'|Out-Null
        Assert-Rejection {Send-Receipt $recheck 'guard 1 0'}
        Send-Receipt $recheck 'aid 2 0 0 0 1 2'|Out-Null
        foreach($bad in 'guard 2 0','guard 1 4 34 24','guard 1 5'){
            Assert-Rejection {Send-Receipt $recheck $bad}
        }
        Send-Receipt $recheck 'guard 1 0'|Out-Null
        foreach($bad in 'guard 1 0','guard 1 4','guard 1 4 34 29','guard 1 4 12 4','guard 1 5','monitor'){
            Assert-Rejection {Send-Receipt $recheck $bad}
        }
        Send-Receipt $recheck 'meter 15'|Out-Null
        Send-Receipt $recheck 'guard 1 4 34 24'|Out-Null
        Assert-Rejection {Send-Receipt $recheck 'guard 1 4 34 22'}
        Assert-Rejection {Send-Receipt $recheck 'guard 1 1'}
        Send-Receipt $recheck 'guard 1 5'|Out-Null
        Assert-Rejection {Send-Receipt $recheck 'guard 1 0'}
        Send-Receipt $recheck 'monitor'|Out-Null
    }else{
        Assert-Rejection {Send-Receipt $recheck 'vanguard 1 0 2'}
        $update=Send-Receipt $recheck 'vanguard 2 14 2'
        if($event.GetField('Text',$instance).GetValue($update) -notlike '*health bar*'){throw 'Missing hold detail'}
        Assert-Rejection {Send-Receipt $recheck 'follow 2 2 0'}
    }
}
$back=New-VillageRequest
foreach($y in 0..15){Send-Receipt $back "line $y 4 8 3 $(if($y -eq 1){3}else{0})"|Out-Null}
foreach($part in 'flight 31 0 0 0','deployed 17 0','meter 9','push 2 1 2','aid 4 1','vanguard 2 0','follow 2 4 1'){
    Send-Receipt $back $part|Out-Null
}
foreach($bad in 'aid 2 2 1 2 5 0','aid 2 1 1 0 0 5','aid 2 2 1 0 5 0','aid 2 1 1 0 5 3','aid 2 1 1 0 5 7','aid 2 2 1 1 5 6'){
    Assert-Rejection {Send-Receipt $back $bad}
}
Send-Receipt $back 'aid 2 1 1 0 5 6'|Out-Null
Assert-Rejection {Send-Receipt $back 'guard 2 0'}
Assert-Rejection {Send-Receipt $back 'aid 2 1 1 0 5 6'}
$privateRequest=New-VillageRequest
Assert-Rejection { Send-Receipt $privateRequest 'deployed 1 16' }
foreach($y in 0..15){
    $rowEvent=Send-Receipt $privateRequest "line $y 4 8 3 $(if($y -eq 1){3}else{0})"
    if(($null -eq $rowEvent) -ne ($y -ne 15)){throw 'Incomplete private field display.'}
}
Assert-Rejection { Send-Receipt $privateRequest 'field 1' }
Assert-Rejection { Send-Receipt $privateRequest 'done' }
Assert-Rejection { Send-Receipt $privateRequest 'deployed 1 15' }
Send-Receipt $privateRequest 'deployed 1 16' | Out-Null
Assert-Rejection { Send-Receipt $privateRequest 'pulse 1 0' }
Assert-Rejection { Send-Receipt $privateRequest 'deployed 1 16' }
foreach($part in @('deployed 13 4','meter 22','response 1 4 22','deployed 17 0','monitor','meter 71')){
    Send-Receipt $privateRequest $part | Out-Null
}
Assert-Rejection { Send-Receipt $privateRequest 'pulse 2 0' }
Assert-Rejection { Send-Receipt $privateRequest 'pulse 1 2' }
Send-Receipt $privateRequest 'pulse 1 1' | Out-Null
Assert-Rejection { Send-Receipt $privateRequest 'pulse 1 1' }
Send-Receipt $privateRequest 'pulse 2 0' | Out-Null
Assert-Rejection { Send-Receipt $privateRequest 'meter 71' }
Assert-Rejection { Send-Receipt $privateRequest 'score 1 71' }
Assert-Rejection { Send-Receipt $privateRequest 'villageScore 3 71' }
Send-Receipt $privateRequest 'villageScore 2 71'|Out-Null
Assert-Rejection { Send-Receipt $privateRequest 'pulse 3 1' }
$closed=Send-Receipt $privateRequest 'done'
if ($event.GetField('Numbers',$instance).GetValue($closed).Length) {throw 'Private result leaked into practice scoring.'}
Assert-Rejection { Send-Receipt $privateRequest 'search' }
Assert-Rejection { Send-Receipt (New-Request Play) 'army 17' }
$armyCheck=New-Request Check
foreach($part in @('phase 1','phase 2','phase 3','phase 4','armyReady 17','done')){
    Send-Receipt $armyCheck $part|Out-Null
}
Assert-Rejection { Send-Receipt (New-Request Play) 'armyReady 17' }
foreach($offline in $true,$false){
    $reload=New-Request Reload
    foreach($part in 'phase 1','phase 2','phase 3','phase 4'){Send-Receipt $reload $part|Out-Null}
    if($offline){
        Send-Receipt $reload 'reconnect'|Out-Null
        Assert-Rejection { Send-Receipt $reload 'village' }
        Send-Receipt $reload 'resumed'|Out-Null
        Assert-Rejection { Send-Receipt $reload 'reconnect' }
    }
    foreach($bad in 'done','tabs','practice','target 1','armyReady 17','field 2','executing','search'){
        Assert-Rejection {Send-Receipt $reload $bad}
    }
    Send-Receipt $reload 'village'|Out-Null
    Assert-Rejection {Send-Receipt $reload 'village'}
    $receipt=Send-Receipt $reload 'done'
    if(($event.GetField('Text',$instance).GetValue($receipt) -match 'Game reloaded') -ne $offline){
        throw 'An already connected game was reported as a reload or vice versa'
    }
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
$suffix=$gameProfile.GetMethod('InputSuffix',$static)
$carry=$gameProfile.GetMethod('TrainingSuffix',$static)
$matchAction=[Enum]::Parse($action,'Random')
if($carry.Invoke($null,@($matchAction,2,1,0,278,$true)) -cne ' R278' -or
   $carry.Invoke($null,@($matchAction,0,0,0,-1,$false)) -cne ''){throw 'Training handoff'}
foreach($argsRow in @(@(1,1,0,278,$true),@(2,0,0,278,$true),@(2,1,1,278,$true),@(2,1,0,278,$false),
                      @(2,1,0,404,$true),@(2,1,0,77,$true),@(2,1,0,302,$true))){
    Assert-Rejection { $carry.Invoke($null,(@($matchAction)+$argsRow)) }
}
foreach($other in 'Here','Play','Goblins','Reload'){
    Assert-Rejection { $carry.Invoke($null,@([Enum]::Parse($action,$other),2,1,0,278,$true)) }
}
foreach ($name in [Enum]::GetNames($action)) {
    $goal=[Enum]::Parse($action,$name)
    if ($suffix.Invoke($null,@($goal,0,$false)) -cne '') { throw 'Legacy input contract changed' }
    Assert-Rejection { $suffix.Invoke($null,@($goal,2,$false)) }
    Assert-Rejection { $suffix.Invoke($null,@($goal,3,$true)) }
    foreach ($touch in 1,2) {
        if ($name -cin 'Random','Here','Goblins') {
            if ($suffix.Invoke($null,@($goal,$touch,$true)) -cne " T$touch") { throw 'Guest request lost its input mode' }
        } else { Assert-Rejection { $suffix.Invoke($null,@($goal,$touch,$true)) } }
    }
}
$worker=$gameProfile.GetMethod('WorkerStart',$static).Invoke($null,@($root,$null))
if($worker.EnvironmentVariables.ContainsKey('PSModulePath') -or $env:PSModulePath -cne $hostPath -or
    $worker.EnvironmentVariables.ContainsKey('REFLEX_GAME_X_MENU_CONTRAST') -or
    $worker.EnvironmentVariables['REFLEX_GAME_X_GROUND'] -cne '1' -or
    $worker.EnvironmentVariables['REFLEX_GAME_X_POWER_READBACK'] -cne '1' -or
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
foreach($part in 1..4){
    $probe=New-Request Check
    foreach($step in 1..$part){Send-Receipt $probe "phase $step"|Out-Null}
    $halt=Send-Receipt $probe 'blocked 0'
    $reason=$event.GetField('Text',$instance).GetValue($halt)
    if($event.GetField('ReaderUnavailable',$instance).GetValue($halt) -ne ($part -eq 2) -or
        $event.GetField('Numbers',$instance).GetValue($halt)[0] -ne 94 -or
        $reason -notlike @('*before capture*','*reader did not finish*','*Capture did not finish*','*screen recognition*')[$part-1]){
        throw 'A stopped worker lost its last stage or looked successful.'
    }
    Assert-Rejection { Send-Receipt $probe 'done' }
}
foreach($mode in 'Check','Plan','Play','Again','Find','Open'){
    foreach($code in 0,1,2,5,17){
        $stage=New-Request $mode
        Send-Receipt $stage 'phase 1' | Out-Null
        Send-Receipt $stage 'phase 2' | Out-Null
        $blocked=Send-Receipt $stage "blocked $code"
        if ($mode -eq 'Check' -and $code -eq 2 -and
            $event.GetField('Text',$instance).GetValue($blocked) -notlike '*Private session not confirmed*Watch in Oracle*'){
            throw 'The scan must explain the stopped session and the separate read-only option.'
        }
        if ($event.GetField('ReaderUnavailable',$instance).GetValue($blocked) -ne ($mode -eq 'Check' -and $code -eq 0)){
            throw 'Observation recovery was offered for the wrong mode or reason.'
        }
    }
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
$browse=New-Request Find 1
Assert-Rejection { Send-Receipt $browse 'scroll 1 1' }
Send-Receipt $browse 'practice'|Out-Null
Assert-Rejection { Send-Receipt $browse 'scroll 2 0' }
foreach($part in 1..12){Send-Receipt $browse "scroll $part 1"|Out-Null}
Assert-Rejection { Send-Receipt $browse 'scroll 13 0' }
Send-Receipt $browse 'blocked 24'|Out-Null
$passive=New-Request Check
Send-Receipt $passive 'practice'|Out-Null
Assert-Rejection { Send-Receipt $passive 'scroll 1 0' }
Assert-Rejection { Send-Receipt $passive 'blocked 25' }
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
$lost=New-Request Check
Send-Receipt $lost 'result 2'|Out-Null
foreach($bad in 'score 0 0','defeat 1 32','defeat 0 50','defeat 0 100','ended 3'){
    Assert-Rejection { Send-Receipt $lost $bad }
}
if($null -ne (Send-Receipt $lost 'defeat 0 0')){throw 'Uncommitted defeat escaped.'}
$zero=Send-Receipt $lost done
if(($event.GetField('Numbers',$instance).GetValue($zero) -join ',') -cne '0,0'){throw 'Lost zero-star result.'}
foreach($terminal in 'blocked 10','score 3 100','defeat 0 39'){
    $early=New-Request Play 2
    Send-Receipt $early 'field 2'|Out-Null
    New-Board|ForEach-Object {Send-Receipt $early $_|Out-Null}
    foreach($part in 'routes 357 256 289','thinking','ranked 2 0 0 0 0 1 0'){Send-Receipt $early $part|Out-Null}
    New-Board 3|ForEach-Object {Send-Receipt $early $_|Out-Null}
    Send-Receipt $early executing|Out-Null
    Assert-Rejection { Send-Receipt $early 'ended 1' }
    Send-Receipt $early 'wave 1 10'|Out-Null
    Send-Receipt $early 'applied 5'|Out-Null
    foreach($bad in 'ended 4','ended 10','ended 11','ended 26','score 3 100'){
        Assert-Rejection { Send-Receipt $early $bad }
    }
    Send-Receipt $early 'ended 7'|Out-Null
    foreach($bad in 'wave 2 1','applied 10','ended 8','progress 3 100','done'){
        Assert-Rejection { Send-Receipt $early $bad }
    }
    $last=Send-Receipt $early $terminal
    if($terminal -ne 'blocked 10'){$last=Send-Receipt $early done}
    if(!$last){throw 'Missing terminal result.'}
}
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
$vp=[IO.Path]::Combine($root,'private-villages.v2')
$legacy=[IO.Path]::ChangeExtension($vp,'v1')
$attemptPath=[IO.Path]::Combine($root,'practice-attempts.v1')
$policyPath=[IO.Path]::Combine($root,'policy.v1')
[void][IO.Directory]::CreateDirectory($root)
try{
    # Check the real diagnostic with inert scratch files and two in-memory pin lines.
    & {
        $check=$gameProfile.GetMethod('CheckRuntime',$static)
        $problem=$asm.GetType('ReflexCore.Studio.GameXProfile+RuntimeMismatch',$true)
        function Assert-RuntimeCheck([string]$Pins,[string]$Title,[string]$Message){
            $stream=[IO.MemoryStream]::new([Text.Encoding]::ASCII.GetBytes($Pins))
            try { $check.Invoke($null,@($stream,$root)) }
            catch {
                $diagnosis=$_.Exception.GetBaseException()
                if(!$Title -or $diagnosis.GetType() -ne $problem){throw}
                if($diagnosis.Message.Contains($root)){throw 'Runtime diagnosis disclosed a local path.'}
                if($problem.GetField('Title',$instance).GetValue($diagnosis) -cne $Title -or
                   $diagnosis.Message -cnotlike $Message){
                    throw "Unexpected runtime diagnosis: $($diagnosis.Message)"
                }
                return
            } finally { $stream.Dispose() }
            if($Title){throw 'Runtime check accepted missing or mismatched components.'}
        }
        $empty='E3B0C44298FC1C149AFBF4C8996FB92427AE41E4649B934CA495991B7852B855'
        $one='Pin "$Studio\target\release\reflexcore.exe" '''+$empty+''''
        $both=$one+"`n"+'Pin "$Studio\target\release\reflex-vision-capture.exe" '''+$empty+''''
        $target=Join-Path $root 'target'
        $release=Join-Path $target 'release'
        $core=Join-Path $release 'reflexcore.exe'
        $capture=Join-Path $release 'reflex-vision-capture.exe'
        [void][IO.Directory]::CreateDirectory($release)
        try {
            Assert-RuntimeCheck $one 'Studio repair needed' '*missing reflexcore.exe.*'
            Assert-RuntimeCheck $both 'Studio repair needed' '*missing reflexcore.exe and reflex-vision-capture.exe.*'
            [IO.File]::WriteAllText($core,'x')
            Assert-RuntimeCheck $one 'Controller update needed' '*does not match reflexcore.exe.*'
            Assert-RuntimeCheck $both 'Studio repair needed' '*missing reflex-vision-capture.exe.*does not match reflexcore.exe.*'
            [IO.File]::WriteAllText($capture,'x')
            $locked=[IO.File]::Open($capture,[IO.FileMode]::Open,[IO.FileAccess]::Read,[IO.FileShare]::None)
            try {
                Assert-RuntimeCheck $both 'Controller update needed' '*does not match reflexcore.exe.*Could not read reflex-vision-capture.exe.*file lock*recheck.*'
            } finally { $locked.Dispose() }
            Assert-RuntimeCheck $both 'Controller update needed' '*does not match reflexcore.exe and reflex-vision-capture.exe.*'
            [IO.File]::Delete($core)
            Assert-RuntimeCheck $both 'Studio repair needed' '*missing reflexcore.exe.*does not match reflex-vision-capture.exe.*'
            [IO.File]::WriteAllText($core,'')
            Assert-RuntimeCheck $one # Older profiles may omit the capture pin.
            Assert-RuntimeCheck $both 'Controller update needed' '*does not match reflex-vision-capture.exe.*'
            [IO.File]::WriteAllText($capture,'')
            Assert-RuntimeCheck $both
        } finally {
            [IO.File]::Delete($core)
            [IO.File]::Delete($capture)
            [IO.Directory]::Delete($release,$false)
            [IO.Directory]::Delete($target,$false)
        }
    }
    # A failed run must not erase the previous final or earn its provisional reading.
    $axType=$asm.GetType('ReflexCore.Studio.AssaultResult',$true)
    $axPath=[IO.Path]::Combine($root,'experimental-results.v1')
    try {
        $axRead=$axType.GetMethod('Read',$static)
        $axSave=$axType.GetMethod('Save',$instance)
        $axFinish=$axType.GetMethod('Finish',$instance)
        $axObserve=$axType.GetMethod('Observe',$instance)
        $axRoute=[Enum]::Parse($action,'Goblins')
        $axCtor=$axType.GetConstructors($instance)[0]
        $axEvent=[Activator]::CreateInstance($event,$true)
        $event.GetField('Kind',$instance).SetValue($axEvent,'order')
        $event.GetField('Numbers',$instance).SetValue($axEvent,[int[]]@(16,4,0))
        $firstId=[Guid]::NewGuid()
        foreach($i in 0..24){
            $axId=if($i -eq 0){$firstId}else{[Guid]::NewGuid()}
            $ax=$axCtor.Invoke(@($axId,[DateTime]::UtcNow,('A'*24),'abc1234',$axRoute,0,1))
            $numbers=if($i -eq 23){16,4,2,9}else{16,4,0}
            $event.GetField('Numbers',$instance).SetValue($axEvent,[int[]]$numbers)
            $axObserve.Invoke($ax,@($axEvent))
            $exitCode=if($i -eq 24){5}else{0}
            $axFinish.Invoke($ax,@($exitCode,[int[]]@(3,100)))
            $axSave.Invoke($ax,@($axPath))
        }
        $outcomes=$axRead.Invoke($null,@($axPath))
        $axSummary=$axType.GetMethod('Summary',$static).Invoke($null,@($outcomes,$outcomes))
        if($outcomes.Count -ne 24 -or [IO.File]::ReadAllText($axPath).Contains($firstId.ToString('N')) -or
           $axSummary -notmatch '23 final screens in 24 attempts' -or
           $axSummary -notmatch 'Abilities 4 sent, 2 dimmed with health visible' -or
           $axSummary -notmatch '(?s)GX-05 . No final.*Abilities 4 sent, effect unverified.*100% . 3/3 stars'){
            throw 'Unexpected Experimental history, command count or score after a later stop'
        }
        Assert-Rejection {$axSave.Invoke($ax,@($axPath))}
        [IO.File]::WriteAllText($axPath,'interrupted')
        Assert-Rejection {$axSave.Invoke($ax,@($axPath))}
        if([IO.File]::ReadAllText($axPath) -cne 'interrupted'){throw 'Damaged Experimental history was overwritten'}
    } finally { if([IO.File]::Exists($axPath)){[IO.File]::Delete($axPath)} }
    # A sequence of independent runs. Only matched troop changes and
    # a confirmed score may advance a series or inform the next opening.
    & {
        $route=[Enum]::Parse($action,'Random')
        $profile='A'*24
        $learn=$asm.GetType('ReflexCore.Studio.AssaultLesson',$true)
        $batch=$asm.GetType('ReflexCore.Studio.AssaultSeries',$true)
        $memory=$asm.GetType('ReflexCore.Studio.AssaultMemory',$true)
        $fresh=[Array]::CreateInstance($learn,1)
        $path=[IO.Path]::Combine($root,'lesson-test')
        function New-Series { $batch.GetConstructors($instance)[0].Invoke(@(5,$profile)) }
        function Series-Value($who,$name){ $batch.GetProperty($name,$instance).GetValue($who) }
        function Make-Lesson([Guid]$id,[int]$plan,[int]$damage,[int]$role=1,[int]$seen=1,[int]$issue=0){
            $outcome=$axCtor.Invoke(@($id,[DateTime]::UtcNow,$profile,'abc1234',$route,0,$plan))
            $event.GetField('Numbers',$instance).SetValue($axEvent,[int[]]@($role,1,$seen))
            $null=$axObserve.Invoke($outcome,@($axEvent))
            $null=$axFinish.Invoke($outcome,@($issue,[int[]]@([int]($damage -ge 50),$damage)))
            $axType.GetProperty('Lesson',$instance).GetValue($outcome)
        }
        foreach($sample in @(@(16,1,0),@(10,1,0),@(1,0,0),@(1,1,5),@(19,1,0))){
            if(Make-Lesson ([Guid]::NewGuid()) 1 77 $sample[0] $sample[1] $sample[2]){
                throw "Unconfirmed attack entered the training set $sample"
            }
        }
        $begin=$batch.GetMethod('Begin',$instance);$finish=$batch.GetMethod('Complete',$instance)
        $save=$learn.GetMethod('Save',$instance);$recall=$learn.GetMethod('Recall',$static)
        try{
            $series=New-Series
            foreach($plan in 1,2,1,2,2){
                if(!(Series-Value $series Ready)){throw 'Stopped before limit'}
                $choice=$recall.Invoke($null,@($path,$profile,$route,0,$fresh))
                if($memory.GetProperty('Next',$instance).GetValue($choice) -ne $plan){throw 'Lost learned opening after reload'}
                $id=[Guid]::NewGuid()
                $begin.Invoke($series,@($id))
                if(Series-Value $series Ready){throw 'Overlapping attempt'}
                $value=if($plan -eq 1){33}else{81}
                $lesson=Make-Lesson $id $plan $value
                $save.Invoke($lesson,@($path))
                $finish.Invoke($series,@($lesson))
                $fresh.SetValue($lesson,0)
                if((Series-Value $series Previous) -ne (101*[int]($value -ge 50)+$value)){throw 'Stale final carried forward'}
            }
            if((Series-Value $series Ready) -or (Series-Value $series Completed) -ne 5){throw 'Series exceeded bound'}
            foreach($ctx in @(@($profile,$route,0,5),@(('B'*24),$route,0,0),@($profile,$axRoute,0,0),@($profile,$route,3,0))){
                $choice=$recall.Invoke($null,@($path,$ctx[0],$ctx[1],$ctx[2],$fresh))
                if($memory.GetProperty('Summary',$instance).GetValue($choice) -notlike "$($ctx[3]) final scores*"){
                    throw 'Cross-profile, mode, route or duplicate score'
                }
            }
            foreach($bad in 'stopped','wrong','missing'){
                $series=New-Series
                $begin.Invoke($series,@($id))
                if($bad -eq 'stopped'){$batch.GetMethod('Stop',$instance).Invoke($series,@())}
                $row=if($bad -eq 'wrong'){Make-Lesson ([Guid]::NewGuid()) 1 52}elseif($bad -eq 'stopped'){$lesson}else{$null}
                $finish.Invoke($series,(,$row))
                if((Series-Value $series Ready) -or (Series-Value $series Completed)){throw "Resumed after $bad"}
            }
            Assert-Rejection {$save.Invoke($lesson,@($path))}
            [IO.File]::WriteAllText($path,'partial')
            Assert-Rejection {$save.Invoke($lesson,@($path))}
            if([IO.File]::ReadAllText($path) -cne 'partial'){throw 'Overwrote unrecognized lessons'}
        }finally{if([IO.File]::Exists($path)){[IO.File]::Delete($path)}}
    }
    $vm=$asm.GetType('ReflexCore.Studio.VillageRecord',$true)
    & {
        $file=[IO.Path]::Combine($root,'army-review.txt')
        $vr=$vm.GetConstructors($instance)[0].Invoke(@([Guid]::NewGuid(),[DateTime]::UtcNow,('F'*24)))
        $vc=New-Request Random
        $contract.GetProperty('NativeOnly',$instance).SetValue($vc,$true)
        foreach($part in 'phase 1','phase 2','phase 3','phase 4'){ Send-Receipt $vc $part|Out-Null }
        $vm.GetMethod('Observe',$instance).Invoke($vr,@((Send-Receipt $vc 'navigation 2'),[long]120))
        $vm.GetMethod('Save',$instance).Invoke($vr,@($file,45))
        $summary=$vm.GetMethod('Summary',$static).Invoke($null,@($file))
        if($summary -notmatch 'Troop count unclear.*GX-45'){throw 'Missing army issue in private history'}
        [IO.File]::Delete($file)
    }
    $vr=$vm.GetConstructors($instance)[0].Invoke(@([Guid]::NewGuid(),[DateTime]::UtcNow,('F'*24)))
    $vc=New-Request Random
    $contract.GetProperty('NativeOnly',$instance).SetValue($vc,$true)
    $dialog=@('phase 1','phase 2','phase 3','phase 4','army 17','search','approach 2 7 28 800 4 17')
    $dialog+=@(0..15 |ForEach-Object {"line $_ 4 8 3 $(if($_ -eq 1){3}else{0})"})
    $dialog+=@('deployed 13 4','meter 22','response 1 4 22','deployed 14 3','meter 24','deployed 17 0',
        'monitor','meter 27','meter 62','villageScore 2 71')
    $clock=[long]45
    foreach($part in $dialog) {
        $change=Send-Receipt $vc $part
        if($part -ceq 'meter 27'){$clock+=1200}
        if($change){$vm.GetMethod('Observe',$instance).Invoke($vr,@($change,$clock))}
        if($part -ceq 'deployed 14 3' -and $vm.GetProperty('ReserveStatus',$instance).GetValue($vr) -notmatch '1/4 observed\z'){throw 'Unconfirmed reserve reported'}
    }
    $vm.GetMethod('Save',$instance).Invoke($vr,@($vp,0))
    $restored=$vm.GetMethod('Summary',$static).Invoke($null,@($vp))
    if($restored -notmatch '2/3 stars.*71%' -or $restored -notmatch '4/4 observed.+24%.+27%.+1[.]2s after release'){
        throw 'Final result and first rise after the confirmed reserve must remain separate.'
    }
    # An installed rollback can still read its own untouched RV1 history.
    $prior=[IO.File]::ReadAllText($vp).Replace('RV2 ','RV1 ')
    [IO.File]::WriteAllText($legacy,$prior)
    [IO.File]::Delete($vp)
    if($vm.GetMethod('Summary',$static).Invoke($null,@($vp)) -cne $restored){throw 'Legacy summary lost'}
    # A wide formation starts on the open field. It has a boost but no Heal.
    $wide=New-Request Here
    $contract.GetProperty('NativeOnly',$instance).SetValue($wide,$true)
    foreach($part in ($dialog[0..3]+@('onField 8','approach 2 7 28 800 0 8')+$dialog[7..22])){
        Send-Receipt $wide $part | Out-Null
    }
    Assert-Rejection {Send-Receipt $wide 'flight 31 0 0 0 5 3'}
    foreach($part in 'flight 15 0 0 0 5 3','deployed 8 0','push 1 0 5','shortcut 6 69','vanguard 1 0','follow 1 1 0'){
        Send-Receipt $wide $part | Out-Null
    }
    Assert-Rejection {Send-Receipt $wide 'tracking 4'}
    foreach($bad in 'aid 1 7','aid 3 6','aid 2 6'){Assert-Rejection {Send-Receipt $wide $bad}}
    Send-Receipt $wide 'aid 1 6'|Out-Null
    Assert-Rejection {Send-Receipt $wide 'aid 1 1'}
    Assert-Rejection {Send-Receipt $wide 'monitor 32 1'}
    Send-Receipt $wide 'meter 4'|Out-Null
    foreach($bad in 'monitor 32 0','monitor 32 5','monitor 31 1'){Assert-Rejection {Send-Receipt $wide $bad}}
    $gap=Send-Receipt $wide 'monitor 32 3'
    if($event.GetField('Text',$instance).GetValue($gap) -notmatch 'Input off'){throw 'Missing score-only status'}
    foreach($bad in 'aid 3 1','hero 2 1 0','monitor'){Assert-Rejection {Send-Receipt $wide $bad}}
    Send-Receipt $wide 'meter 31'|Out-Null
    Send-Receipt $wide 'villageScore 0 33'|Out-Null
    $varied=New-Request Here
    $contract.GetProperty('NativeOnly',$instance).SetValue($varied,$true)
    foreach($part in ($dialog[0..3]+@('onField 8','approach 2 7 28 800 0 8')+$dialog[7..22])){
        Send-Receipt $varied $part | Out-Null
    }
    Assert-Rejection {Send-Receipt $varied 'flight 7 1 0 0 5 3'}
    $line=Send-Receipt $varied 'flight 7 0 0 0 5 3'
    if($event.GetField('Text',$instance).GetValue($line) -notmatch 'No boost'){throw 'Unobserved spell announced'}
    foreach($part in 'deployed 8 0','siege 2','push 1 0 5','shortcut 6 69','vanguard 1 0','follow 1 1 0','aid 1 6'){
        Send-Receipt $varied $part | Out-Null
    }
    foreach($part in 'tracking 3','aid 3 1','shortcut 4 65'){
        Assert-Rejection {Send-Receipt $varied $part}
    }
    # A full line reports its spread live and keeps the mode picker first.
    $row=$vm.GetConstructors($instance)[0].Invoke(@([Guid]::NewGuid(),[DateTime]::UtcNow,('F'*24)))
    $front=New-Request Random
    $contract.GetProperty('NativeOnly',$instance).SetValue($front,$true)
    $open=$dialog[0..22]
    $open[6]='approach 2 7 28 800 0 17'
    foreach($part in $open){
        $change=Send-Receipt $front $part
        if($change){$vm.GetMethod('Observe',$instance).Invoke($row,@($change,$clock))}
    }
    foreach($bad in 'flight 31 0 0 0 1 1','flight 31 0 0 0 8 2','flight 31 0 0 0 4 5'){
        Assert-Rejection {Send-Receipt $front $bad}
    }
    foreach($part in 'flight 31 0 0 0 5 3','deployed 5 12','reframe','deployed 17 0','push 1 0 5',
        'shortcut 6 82','vanguard 1 0','follow 1 1 0','hero 2 1 0','hero 1 0 0 13','hero 3 2 0',
        'shortcut 4 65','aid 3 1','shortcut 2','aid 1 2','aid 4 1 320 165 55 320 12','relief 4 1 614 239 55 312 12','aid 2 0'){
        if($part -like 'aid 4 1 *'){Assert-Rejection {Send-Receipt $front 'relief 4 1 614 239 55 312 12'}}
        if($part -like 'relief *'){
            foreach($bad in 'relief 4 1 330 155 55 312 12','relief 4 1 614 239 35 312 12','relief 4 0 1'){
                Assert-Rejection {Send-Receipt $front $bad}
            }
        }
        if($part -eq 'aid 2 0'){Assert-Rejection {Send-Receipt $front 'relief 4 0 5'}}
        if($part -eq 'deployed 17 0'){
            foreach($early in 'response 1 12 0','reframe','shortcut 2','aid 1 2','shortcut 4 65','tracking 3','aid 3 1'){
                Assert-Rejection {Send-Receipt $front $early}
            }
        }
        if($part -eq 'push 1 0 5'){Assert-Rejection {Send-Receipt $front 'push 1 0 4'}}
        if($part -eq 'shortcut 6 82'){Assert-Rejection {Send-Receipt $front 'vanguard 1 0'}}
        if($part -eq 'hero 2 1 0'){Assert-Rejection {Send-Receipt $front 'hero 1 1 0'}}
        $change=Send-Receipt $front $part
        if($change){$vm.GetMethod('Observe',$instance).Invoke($row,@($change,$clock))}
    }
    if($vm.GetProperty('SupportStatus',$instance).GetValue($row) -notlike '*Key R*1 Held*2 Health*3 Sent*4 Health*'){
        throw 'Line changed the visible position of the support hero'
    }
    if($vm.GetProperty('SupportStatus',$instance).GetValue($row) -notlike '*Heal 2*'){throw 'Missing second Heal'}
    $linePath=[IO.Path]::Combine($root,'line.v1')
    try {
        $vm.GetMethod('Save',$instance).Invoke($row,@($linePath,34))
        if([IO.File]::ReadAllText($linePath) -notmatch 'flight,31,0,0,0;'){throw 'Lost the original RV1 flight format'}
        if([IO.File]::ReadAllText($linePath) -match 'reframe|relief' -or
           [IO.File]::ReadAllText($linePath) -notmatch 'aid,4,1;'){throw 'Changed the RV1 charge format'}
    } finally { if([IO.File]::Exists($linePath)){[IO.File]::Delete($linePath)} }
    # Each portrait stays in its screen position, even before a spell receipt.
    $cards=$vm.GetConstructors($instance)[0].Invoke(@([Guid]::NewGuid(),[DateTime]::UtcNow,('F'*24)))
    $squadView=New-Request Random
    $contract.GetProperty('NativeOnly',$instance).SetValue($squadView,$true)
    $events=$dialog[0..22]+@('flight 31 0 0 0','deployed 17 0','push 1 0 4','shortcut 6 87','vanguard 1 0',
        'follow 1 1 0','hero 1 0 0 13','hero 4 1 0','hero 3 2 0')
    foreach($part in $events){
        $change=Send-Receipt $squadView $part
        if($change){$vm.GetMethod('Observe',$instance).Invoke($cards,@($change,$clock))}
    }
    $panel=$vm.GetProperty('SupportStatus',$instance).GetValue($cards)
    if($panel -notlike '*Key W*Hero orders 3/4*Health bars 2/4*1 Held*2 Health*3 Sent*4 Health*Hero 1 skipped*'){
        throw 'Lost a portrait or attributed a skipped slot to a later hero.'
    }
    $attached=$vm.GetConstructors($instance)[0].Invoke(@([Guid]::NewGuid(),[DateTime]::UtcNow,('F'*24)))
    $cur=New-Request Here
    $contract.GetProperty('NativeOnly',$instance).SetValue($cur,$true)
    foreach($part in 'phase 1','phase 2','phase 3','phase 4','onField 11'){
        $change=Send-Receipt $cur $part
        $vm.GetMethod('Observe',$instance).Invoke($attached,@($change,$clock))
    }
    $vm.GetMethod('Save',$instance).Invoke($attached,@($vp,30))
    $restored=$vm.GetMethod('Summary',$static).Invoke($null,@($vp))
    if($restored -notlike '*Current field*' -or $restored -notlike '*71%*'){throw 'Mixed village history failed to replay.'}
    # Reuse a timing only after both the cast and the independent final are present.
    $learn=$vm.GetMethod('CompletedAirRuns',$static)
    if($learn.Invoke($null,@($vp,('F'*24)))){throw 'History without a cast was admitted.'}
    # After the camera no longer registers, the final panel is still
    # useful. This partial support sequence cannot inform future timings.
    $row=$vm.GetConstructors($instance)[0].Invoke(@([Guid]::NewGuid(),[DateTime]::UtcNow,('F'*24)))
    $session=New-Request Random
    $contract.GetProperty('NativeOnly',$instance).SetValue($session,$true)
    $events=$dialog[0..22]+@('flight 31 0 0 0','deployed 5 12','aid 1 0','aid 3 1','deployed 13 4',
        'meter 33','response 1 4 33','deployed 17 0','meter 40','monitor 34','meter 93','villageScore 3 100')
    foreach($part in $events) {
        if($part -eq 'deployed 17 0'){Assert-Rejection {Send-Receipt $session 'monitor 34'}}
        $change=Send-Receipt $session $part
        if($change){$vm.GetMethod('Observe',$instance).Invoke($row,@($change,$clock))}
        if($part -eq 'monitor 34'){
            foreach($bad in 'monitor 34','aid 2 1','push 1 1 3','shortcut 5 83','tracking 4'){
                Assert-Rejection {Send-Receipt $session $bad}
            }
        }
    }
    $vm.GetMethod('Save',$instance).Invoke($row,@($vp,0))
    if($vm.GetMethod('Summary',$static).Invoke($null,@($vp)) -notlike '*Support incomplete*3/3 stars*100%*' -or
        $learn.Invoke($null,@($vp,('F'*24))) -or [IO.File]::ReadAllText($vp).Contains(':monitor,')){
        throw 'Lost the observed score, changed RV1 or reused incomplete tactics.'
    }
    foreach($case in @('no-cast','no-result','stopped','complete','campaign')){
        $row=$vm.GetConstructors($instance)[0].Invoke(@([Guid]::NewGuid(),[DateTime]::UtcNow,('F'*24)))
        $session=if($case -eq 'campaign'){New-Request Goblins}else{New-Request Random}
        $contract.GetProperty('NativeOnly',$instance).SetValue($session,$true)
        $events=$dialog[0..22]+@('flight 31 1 1 0','deployed 4 13','shortcut 2 1','aid 1 2','shortcut 1 2',
            'shortcut 4 65',$(if($case -eq 'no-cast'){'aid 3 0 5'}else{'aid 3 1'}),
            'deployed 13 4','response 1 4 21','deployed 17 0','meter 21','push 2 2 2','tracking 4','shortcut 5 83',
            $(if($case -eq 'no-result'){'aid 4 0 6'}else{'aid 4 1'}))
        if($case -eq 'no-result'){$events+='vanguard 2 4'}
        else{$events+=@('shortcut 6 87','vanguard 2 0','follow 2 2 0')}
        $events+=@('shortcut 3 70',$(if($case -eq 'no-result'){'aid 2 0 0 0 0 2'}else{'aid 2 2 2 1 2 0'}),'monitor','meter 24','pulse 1 1')
        if($case -ne 'no-result'){$events+='villageScore 1 53'}
        if($case -eq 'campaign'){
            $events[4]='campaign 3 2'
            $events[5]='onField 17'
            $events[-1]='villageScore 1 57'
        }
        foreach($part in $events){
            $change=Send-Receipt $session $part
            if($change){$vm.GetMethod('Observe',$instance).Invoke($row,@($change,$clock))}
        }
        $detail=$vm.GetProperty('SupportStatus',$instance).GetValue($row)
        if($detail -notlike '*Selected*Key 2*Key 1*Key F*Key A*Key S*' -or $detail -like '*Key 3*' -or
           ($detail -like '*Key W*') -ne ($case -ne 'no-result')){
            throw 'Lost or invented a confirmed shortcut.'
        }
        if(($case -eq 'no-cast' -and $detail -notlike '*Lost the moving group*') -or
           ($case -eq 'no-result' -and $detail -notlike '*Order sent*No retry*')){throw 'Wrong spell outcome.'}
        $vm.GetMethod('Save',$instance).Invoke($row,@($vp,$(if($case -eq 'stopped'){5}else{0})))
        if(([IO.File]::ReadAllText($vp)).Contains('shortcut') -or $vm.GetMethod('Summary',$static).Invoke($null,@($vp)) -match 'Key [1-3A-Z]'){
            throw 'Saved a live shortcut.'
        }
        if(($case -eq 'no-result' -and $detail -notlike '*Hero held*Boundary too active*') -or
           ($case -ne 'no-result' -and $detail -notlike '*Hero order*Health appeared*Activity moved deeper*')){
            throw 'Wrong hero feedback.'
        }
        if(($case -eq 'no-result' -and $detail -notlike '*No clear approach*') -or
           ($case -ne 'no-result' -and $detail -notlike '*Archers*Entries 2*1*Follow the advance*')){
            throw 'Lost the cleanup decision.'
        }
        if([IO.File]::ReadAllText($vp) -match ':(pulse|hero|tracking|push|vanguard|follow),|:aid,[234],\d+,'){throw 'Live details leaked into history.'}
    }
    $campaignRuns=$vm.GetMethod('MatchedAirRuns',$static)
    if($learn.Invoke($null,@($vp,('F'*24))) -cne '31,17,2,1,53' -or
       $campaignRuns.Invoke($null,@($vp,('F'*24),$true)) -cne '31,17,2,1,57' -or
       $vm.GetMethod('Summary',$static).Invoke($null,@($vp)) -notlike '*Random goblins*57%*' -or
       $learn.Invoke($null,@($vp,('B'*24))) -or $vm.GetMethod('Summary',$static).Invoke($null,@($vp)) -notlike '*Rage 1*'){
        throw 'Training comparison crossed a result or profile boundary.'
    }
    if([IO.File]::ReadAllText($legacy) -cne $prior -or [IO.File]::ReadAllText($vp) -match 'RV1 '){
        throw 'Overwrote or duplicated a legacy row.'
    }
    [IO.File]::Delete($legacy)
    [IO.File]::Delete($vp)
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
    $trialType=$asm.GetType('ReflexCore.Studio.PracticeAttempt',$true)
    $newTrial=[Activator]::CreateInstance($trialType,$true)
    $observe=$trialType.GetMethod('Observe',$instance)
    $end=$trialType.GetMethod('End',$instance)
    $store=$trialType.GetMethod('Save',$instance)
    $restore=$trialType.GetMethod('Load',$static)
    $run=[Guid]::NewGuid()
    $trialType.GetField('Run',$instance).SetValue($newTrial,$run)
    $trialType.GetField('Utc',$instance).SetValue($newTrial,[DateTime]::UtcNow)
    $visual=$asm.GetType('ReflexCore.Studio.PracticePresentation',$true)
    $live=[Activator]::CreateInstance($visual,$true)
    $begin=$visual.GetMethod('Begin',$instance)
    $begin.Invoke($live,@($true,$false))
    function Read-Step([string]$Name){$visual.GetProperty($Name,$instance).GetValue($live)}
    # The forecast consumes existing typed events and cannot create evidence.
    $forecastType=$asm.GetType('ReflexCore.Studio.PracticeForecast',$true)
    $intentType=$asm.GetType('ReflexCore.Studio.PracticeIntent',$true)
    $indexType=[Collections.Generic.Dictionary`2].MakeGenericType([Guid],$intentType)
    $forecast=$forecastType.GetConstructors($instance)[0].Invoke(@($newTrial,$false,
        [Array]::CreateInstance($trialType,0),[Array]::CreateInstance($state,0),[Activator]::CreateInstance($indexType)))
    $notify=$forecastType.GetMethod('Observe',$instance)
    $message=$forecastType.GetProperty('Text',$instance)
    # Six sealed attempts on the same exercise. A damaged request or an
    # unobserved exercise must not change the default planner.
    $session=$asm.GetType('ReflexCore.Studio.PracticeRun',$true)
    $paired=[Array]::CreateInstance($trialType,6)
    $outcomes=[Array]::CreateInstance($state,6)
    $intents=[Activator]::CreateInstance($indexType)
    $origin=[DateTime]::UtcNow.AddMinutes(-20)
    foreach($k in 0..5){
        $native=$k % 2 -eq 0
        $id=[Guid]::NewGuid()
        $row=$session.GetConstructors($instance)[0].Invoke(@($id,[Enum]::Parse($action,'Play'),2,$native,('A'*24),[uint32]0,$false))
        try {
            $intent=$session.GetField('Intent',$instance).GetValue($row)
            $start=$origin.AddMinutes(2*$k)
            $intentType.GetField('Utc',$instance).SetValue($intent,$start)
            $trialType.GetField('Utc',$instance).SetValue($session.GetField('Attempt',$instance).GetValue($row),$start)
            $intentType.GetMethod('Reserve',$instance).Invoke($intent,@($policyPath))
            $flow=New-Request Play 2
            $decision=if($native){'ranked 2 0 0 1 1 1 0'}else{'plan 2 1 0 1 1 1 10'}
            $finish=if($native){'score 3 100'}else{'defeat 0 39'}
            foreach($line in (@('field 2')+@(New-Board)+@('routes 75 54 100','thinking',$decision)+
                @(New-Board 3)+@('executing','wave 1 10','applied 5','ended 7',$finish))){
                $change=Send-Receipt $flow $line
                if($null -eq $change){continue}
                $event.GetField('Profile',$instance).SetValue($change,('A'*24))
                $session.GetMethod('Observe',$instance).Invoke($row,@($change))
            }
            $session.GetMethod('FinishReading',$instance).Invoke($row,@((Send-Receipt $flow done)))
            $paired[$k]=$session.GetField('Attempt',$instance).GetValue($row)
            $outcomes[$k]=$session.GetProperty('Reading',$instance).GetValue($row)
            $state.GetField('Utc',$instance).SetValue($outcomes[$k],$start.AddSeconds(50))
            $end.Invoke($paired[$k],@($outcomes[$k],$false,0,60000L))
            $intentType.GetMethod('Seal',$instance).Invoke($intent,@($policyPath,$paired[$k]))
            $intents.Add($id,$intent)
        } finally { $row.Dispose() }
    }
    $history=$forecastType.GetConstructors($instance)[0].Invoke(@($null,$false,$paired,$outcomes,$intents))
    $experience=$forecastType.GetMethod('Experience',$instance)
    $coverage=$experience.Invoke($history,@(('A'*24),2))
    if($coverage.Item1 -ne 6 -or $coverage.Item2 -ne 0 -or
       $experience.Invoke($history,@(('B'*24),0)).Item1 -ne 0 -or
       $experience.Invoke($history,@(('A'*24),1)).Item1 -ne 0){throw 'Wrong experience coverage.'}
    $study=$forecastType.GetMethod('Study',$instance)
    $routeType=$asm.GetType('ReflexCore.Studio.RouteStudy',$true)
    $inputFor=$routeType.GetMethod('Request',$instance)
    $parse=$routeType.GetMethod('Read',$instance)
    # Of six attempts, only the first shares the held third run's policy
    # and settled before it. The held answer and later outcomes are absent.
    $blind=$study.Invoke($history,@($paired[2]))
    if($inputFor.Invoke($blind,@()) -cne '{"costs":[75,54,100],"earlier":[[2,3,100]]}' -or
       $inputFor.Invoke($study.Invoke($history,@($paired[0])),@()) -cne '{"costs":[75,54,100],"earlier":[]}'){
        throw 'Study included an answer key, a later result or a different policy.'
    }
    $choice=$parse.Invoke($blind,@('RR1 75 54 100 2 1 -1'))
    if($choice.Item1 -ne 2 -or $choice.Item2 -ne -1 -or $choice.Item3 -ne 1){throw 'Wrong blind ranking.'}
    foreach($bad in 'RR1 74 54 100 2 1 -1','RR1 75 54 100 2 1 100','RR1 75 54 100 3 0 -1','RR1 75 54 100 2 0 -1'){
        Assert-Rejection { $parse.Invoke($blind,@($bad)) }
    }
    $state.GetField('Damage',$instance).SetValue($outcomes[0],99)
    Assert-Rejection { $study.Invoke($history,@($paired[0])) }
    if($inputFor.Invoke($study.Invoke($history,@($paired[2])),@()) -cne '{"costs":[75,54,100],"earlier":[]}'){
        throw 'Unmatched score influenced route evidence.'
    }
    $state.GetField('Damage',$instance).SetValue($outcomes[0],100)
    $prefer=$forecastType.GetMethod('PreferRust',$instance)
    if(!$prefer.Invoke($history,@(('A'*24),2)) -or $prefer.Invoke($history,@(('A'*24),0)) -or
        $prefer.Invoke($history,@(('B'*24),2))){throw 'Planner selection crossed profiles or exercises.'}
    $intentType.GetField('Stop',$instance).SetValue($intent,'local')
    if($prefer.Invoke($history,@(('A'*24),2))){throw 'Unbound intent influenced a planner choice.'}
    Assert-Rejection { $study.Invoke($history,@($paired[5])) }
    $coverage=$experience.Invoke($history,@(('A'*24),0))
    if($coverage.Item1 -ne 5 -or $coverage.Item2 -ne 0){throw 'A mismatched request counted as experience.'}
    [void]$intents.Remove($id)
    $coverage=$experience.Invoke($history,@(('A'*24),0))
    if($coverage.Item1 -ne 5 -or $coverage.Item2 -ne 1){throw 'Legacy results were mixed with applied plans.'}
    $flow=New-Request Play 2
    foreach($line in (@('field 2')+@(New-Board)+@('routes 75 54 100','thinking','ranked 2 0 0 1 1 1 0')+
        @(New-Board 3)+@('executing','wave 1 10','applied 5','ended 7'))){
        $change=Send-Receipt $flow $line
        if($null -ne $change){
            $event.GetField('Profile',$instance).SetValue($change,('A'*24))
            $observe.Invoke($newTrial,@($change))
            $visual.GetMethod('Observe',$instance).Invoke($live,@($change))
            $notify.Invoke($forecast,@($change,0L))
            if($line -eq 'applied 5'){
                if($message.GetValue($forecast) -notlike '*No comparable*'){throw 'Invented a prior result.'}
                foreach($n in 1..4){
                    $point=Send-Receipt $flow ("progress 0 "+($n*5))
                    $notify.Invoke($forecast,@($point,[long]($n*1000)))
                    if($n -lt 4 -and $message.GetValue($forecast) -like '*pace*'){throw 'Too few samples for a projection.'}
                }
                if($message.GetValue($forecast) -notlike '*~16s*pace*'){throw 'Visible pace was lost.'}
                $forecastType.GetMethod('Expire',$instance).Invoke($forecast,@(17000L))
                if($message.GetValue($forecast) -like '*pace*'){throw 'A stale estimate was retained.'}
            }
            if($line -like 'ranked *' -and ((Read-Step Stage) -ne 1 -or (Read-Step Comparison) -notlike 'Rust chose 2 groups*21 below*')){
                throw 'Native comparison did not reflect the closest alternative.'
            }
            if($line -like 'wave *' -and ((Read-Step Stage) -ne 2 -or (Read-Step Observed) -ne 0)){
                throw 'A planned wave became an observed effect.'
            }
        }
    }
    if((Read-Step Stage) -ne 3 -or (Read-Step Observed) -ne 7 -or (Read-Step Total) -ne 26){
        throw 'Early stop changed the observed fraction.'
    }
    $visual.GetMethod('End',$instance).Invoke($live,@($false,$false,$false))
    if((Read-Step Stage) -ne -1 -or (Read-Step Status) -ne 'No final confirmation'){throw 'Missing score became a result.'}
    $begin.Invoke($live,@($false,$true))
    if((Read-Step Observed) -ne 0 -or (Read-Step Total) -ne 0 -or (Read-Step Comparison) -ne '' -or
        (Read-Step Status) -ne 'Read only'){throw 'Previous operation leaked into a read-only request.'}
    $zeroScore=[Activator]::CreateInstance($state,$true)
    $attrs=@{Utc=[DateTime]::UtcNow;Run=$run;Exercise=2;Damage=39;Stars=0;Kind=[Enum]::Parse($kind,'Final')}
    foreach($key in $attrs.Keys){$state.GetField($key,$instance).SetValue($zeroScore,$attrs[$key])}
    Assert-Rejection {$end.Invoke($newTrial,@($item,$false,0,1802L))}
    $end.Invoke($newTrial,@($zeroScore,$false,0,1802L))
    $store.Invoke($newTrial,@($attemptPath))|Out-Null
    $store.Invoke($newTrial,@($attemptPath))|Out-Null
    $trials=$restore.Invoke($null,@($attemptPath))
    if($trials.Count -ne 1 -or $trialType.GetField('Result',$instance).GetValue($trials[0]).ToString() -cne 'Defeat' -or
        $trialType.GetField('Confirmed',$instance).GetValue($trials[0]) -ne 7 -or
        $trialType.GetField('Layout',$instance).GetValue($trials[0]) -cnotmatch '^[A-F0-9]{24}$'){throw 'Defeat or partial deployment lost.'}
    $end.Invoke($newTrial,@($null,$true,5,700L))
    Assert-Rejection {$store.Invoke($newTrial,@($attemptPath))}
    foreach($part in 1..96){
        $lastId=[Guid]::NewGuid()
        $trialType.GetField('Run',$instance).SetValue($newTrial,$lastId)
        $store.Invoke($newTrial,@($attemptPath))|Out-Null
    }
    $trials=$restore.Invoke($null,@($attemptPath))
    if($trials.Count -ne 96 -or $trialType.GetField('Run',$instance).GetValue($trials[0]) -ne $lastId -or
        $trialType.GetField('Result',$instance).GetValue($trials[0]).ToString() -cne 'Interrupted' -or
        [IO.File]::ReadAllText($attemptPath).Contains($run.ToString('N'))){throw 'Rolling retention or interrupted attempt lost.'}
    $row=[IO.File]::ReadAllText($attemptPath)
    [IO.File]::WriteAllText($attemptPath,$row.Replace(' native ',' corrupt '))
    Assert-Rejection {$store.Invoke($newTrial,@($attemptPath))}
    if(![IO.File]::ReadAllText($attemptPath).Contains(' corrupt ')){throw 'Invalid trace overwritten.'}
    $reader=$asm.GetType('ReflexCore.Studio.PracticeReview',$true).GetMethod('Read',$static)
    $clipPath=[IO.Path]::Combine($root,'field-review.v1')
    try {
        $frames=@(
            'FS1 3'
            ('0 0 75 0 0 0 0 0 0 0 330 1 0 0 0 0 0 0'+(' 7 0 0 0'*16))
            ('240 0 75 0 0 0 0 0 0 0 330 2 0 0 0 0 0 0'+(' 7 0 0 0'*16))
            ('500 440 75 4 2 4 90 0 0 10 339 3 0 4100 4100 4100 1 1 7 15 3 2'+(' 7 0 0 0'*15))
        )
        $clip=$frames -join [Environment]::NewLine
        [IO.File]::WriteAllText($clipPath,($clip+[Environment]::NewLine+$clip))
        $view=$reader.Invoke($null,@($clipPath))
        if($view.Count -ne 2 -or $view[0].Count -ne 3 -or
            $view[0][2].GetType().GetProperty('Distribution',$instance).GetValue($view[0][2]) -ne '90%'){
            throw 'The second recording or proposed distribution did not survive.'
        }
        $replan=$asm.GetType('ReflexCore.Studio.FieldStudy',$true)
        $pixels=$replan.GetMethod('Request',$static)
        $verify=$replan.GetMethod('Read',$static)
        $targetClip=$view[0]
        $payload=$pixels.Invoke($null,(,$targetClip))
        $other=$clip.Replace('7 15 3 2','7 15 3 1').Replace('90 0 0 10 339','80 0 0 20 335')
        [IO.File]::WriteAllText($clipPath,$other)
        $another=$reader.Invoke($null,@($clipPath))
        if($pixels.Invoke($null,(,$another[0])) -cne $payload -or !$payload.Contains('[7,15,3]')){
            throw 'The saved choice or original runtime leaked into the geometry request.'
        }
        $sha=[Security.Cryptography.SHA256]::Create()
        try{$hash=[BitConverter]::ToString($sha.ComputeHash([Text.Encoding]::UTF8.GetBytes($payload))).Replace('-','')}
        finally{$sha.Dispose()}
        $drawing=@('[0,7,15,3,1]')+@(1..15|ForEach-Object {"[$_,7,0,0,0]"})
        $estimate='{"reviewed":2,"shares":[90,0,0,10],"bearings":[5,0,0],"selected":[31,82],"single":[31,82],"beam":[31,82],"diagram":['+($drawing -join ',')+']}'
        $wire='{"digest":"'+$hash+'","estimates":[null,null,'+$estimate+']}'
        if($verify.Invoke($null,@($targetClip,$wire)).Count -ne 3){throw 'Missing offline comparison'}
        # A hypothetical quantity must never masquerade as an observed stack.
        # This response uses just one of the two legal cells and one held unit.
        $adjusted=$estimate.Replace('"reviewed":2','"reviewed":2,"recovery":{"features":4,"held":0,"initial":0,"covered":0,"compared":1,"fallback":[0,0,0],"shares":[90,0,0,10],"work":[31,82]},"adjustment":{"count":2,"held":1,"groups":[1,0,0],"cells":[1,0,0],"bearings":[5,0,0],"solo":1,"compared":1,"chosen":[44,95,2]}')
        $parse=$replan.GetMethod('Parse',$static)
        $case='{"hypothetical_count":2,"recording":'+$payload+'}'
        $sha=[Security.Cryptography.SHA256]::Create()
        try{$key=[BitConverter]::ToString($sha.ComputeHash([Text.Encoding]::UTF8.GetBytes($case))).Replace('-','')}
        finally{$sha.Dispose()}
        $simulated=$wire.Replace($hash,$key).Replace($estimate,$adjusted)
        if($parse.Invoke($null,@($targetClip,$simulated,$false,2)).Count -ne 3){throw 'Missing count rehearsal'}
        Assert-Rejection {$verify.Invoke($null,@($targetClip,$wire.Replace($estimate,$adjusted)))}
        foreach($forged in @(
            $simulated.Replace('"count":2','"label":3,"count":2')
            $simulated.Replace('"cells":[1','"cells":[3')
            $simulated.Replace('"groups":[1','"groups":[2')
            $simulated.Replace('"chosen":[44,95,2]','"chosen":[44,95,5]')
            $simulated.Replace('"solo":1','"solo":1,"incoming":[44,95,2]')
        )) {Assert-Rejection {$parse.Invoke($null,@($targetClip,$forged,$false,2))}}
        # The base can survive the recheck but yield to a reserve revision.
        $serializer=New-Object System.Web.Script.Serialization.JavaScriptSerializer
        # Keep the first view distinct from the five-second observation.
        # With three points needed and two gained, risk 2 of the original 6.
        $readingType=$asm.GetType('ReflexCore.Studio.WindowTextReader+Reading',$true)
        $reserveWire=@'
{"labels":[{"text":"Battle"},{"text":"ends"},{"left":110,"right":147,"top":476,"bottom":505,"text":"x12"},{"left":290,"right":327,"top":476,"bottom":505,"text":"x27"},{"left":710,"right":780,"top":345,"bottom":370,"text":"Overall"},{"left":790,"right":890,"top":345,"bottom":370,"text":"Damage"},{"left":802,"right":840,"top":393,"bottom":419,"text":"32%"}],
"spatial":{"anchors":[{"seen":6},{"seen":6},{"seen":6},{"seen":6},{"seen":6},{"seen":6,"right_of":5},{"seen":6}]},
"field":{"state":"partial","context":{"words":[1,2],"phase":"battle","battle_ms":163000,"pitch_tenths":600,"quantities":[3,4],"meter":{"labels":[5,6,7]},
"reserve":{"change":{"label":3,"anchor":4,"before":27,"span_ms":300,"age_ms":7000,
"follow":{"seen":10,"next":11,"before":20,"at_change":30,"after":30,"elapsed_ms":400,"quiet_ms":2500,"advice":"review","probe":6,"goal":33,"expected":37}},"checked":21,"elapsed_ms":5150,"observed":32,"probe":2}}}}
'@
        $afterDrop=$serializer.Deserialize($reserveWire,$readingType)
        $check=$afterDrop.field.context.GetType().GetMethod('ValidFor',$instance)
        if(!$check.Invoke($afterDrop.field.context,@($afterDrop,960,540))){throw 'Missing pace check'}
        # A previous offer, a five-second decision and two later observations
        # describe one remaining count. Missing future data carries no zero.
        $response='"response":{"previous":{"frame":20,"age_ms":4300,"probe":6},"revised":0,"target":33,"first":{"frame":22,"age_ms":5500,"value":32},"later":{"frame":25,"age_ms":7150,"value":32,"probe":2},"active":2}'
        $reviewWire=$reserveWire.Replace('"checked":21',($response+',"checked":21')).Replace('"age_ms":7000','"age_ms":7150').
            Replace('"battle_ms":163000','"battle_ms":162850').Replace('"quiet_ms":2500','"quiet_ms":2000')
        $envelope=New-Object System.Web.Script.Serialization.JavaScriptSerializer
        $envelope.RecursionLimit=8
        $messageType=$asm.GetType('ReflexCore.Studio.WindowTextReader+Message',$true)
        $accepted=$envelope.Deserialize(('{"reading":'+$reviewWire+'}'),$messageType).reading
        if(!$check.Invoke($accepted.field.context,@($accepted,960,540)) -or $accepted.field.context.reserve.response.active -ne 2){
            throw 'No follow-up on an independently measured reserve.'
        }
        foreach($bad in @(
            $reviewWire.Replace('"frame":22','"frame":21')
            $reviewWire.Replace('"frame":20','"frame":21')
            $reviewWire.Replace('"age_ms":4300','"age_ms":3600')
            $reviewWire.Replace('"target":33','"target":35')
            $reviewWire.Replace('"age_ms":5500','"age_ms":5150')
            $reviewWire.Replace('"age_ms":5500','"age_ms":6451')
            $reviewWire.Replace('"frame":25,"age_ms":7150','"frame":25,"age_ms":7149')
            $reviewWire.Replace('"value":32,"probe":2','"value":31,"probe":2')
            $reviewWire.Replace('"probe":6},"revised"','"probe":7},"revised"')
            $reviewWire.Replace('"active":2','"active":6')
            $reviewWire.Replace(',"active":2','')
            $reviewWire.Replace('"revised":0','"revised":6')
        )){
            $invalid=$serializer.Deserialize($bad,$readingType)
            if($check.Invoke($invalid.field.context,@($invalid,960,540))){throw 'Invalid reserve follow-up accepted.'}
        }
        # Reconstruct the reading sequence independently. Every reply below
        # can pass a static check, including a different but valid companion.
        $historyType=$asm.GetType('ReflexCore.Studio.WindowTextReader+ReserveHistory',$true)
        $bind=$historyType.GetMethod('Observe',$instance)
        function Read-ReserveFrame([int]$Age){
            $r=$serializer.Deserialize($reviewWire,$readingType)
            $ctx=$r.field.context
            $r.spatial.boundary='compared'
            $id=0
            foreach($a in $r.spatial.anchors){$a.first=5;$a.ordinal=++$id}
            $ctx.battle_ms=170000-$Age
            $change=$ctx.reserve.change
            $change.age_ms=$Age
            $change.follow.quiet_ms=$Age-5150
            if($Age -lt 7150){$ctx.reserve.response.later=$null;$ctx.reserve.response.active=$null}
            if($Age -lt 5500){$ctx.reserve.response.first=$null}
            if($Age -lt 5150){
                $ctx.reserve=$null;$ctx.change=$change;$r.labels[6].text='30%'
                $change.follow.quiet_ms=$Age
            }elseif($Age -lt 7150){
                $change.follow.advice='hold';$change.follow.probe=0;$ctx.reserve.probe=0
            }
            if(!$check.Invoke($ctx,@($r,960,540))){throw "Missing review at $Age"}
            return $r
        }
        # A previous 800 ms wait needs no offer. A 1400 ms rise gives both
        # forecasts a 600 ms error. Prove the reader checks the actual frames
        # even if a later message is internally consistent on its own.
        $gainType=$asm.GetType('ReflexCore.Studio.WindowTextReader+GainHistory',$true)
        $timingType=$asm.GetType('ReflexCore.Studio.WindowTextReader+GainTiming',$true)
        $gainRead=$gainType.GetMethod('Observe',$instance)
        function Read-GainFrame([int]$Seq,[int]$Age,[int]$Meter) {
            $r=Read-ReserveFrame 4300
            $ctx=$r.field.context
            $c=$ctx.change
            $c.age_ms=$Age
            $ctx.battle_ms=170000-$Age
            $r.labels[6].text="$Meter%"
            $base=30
            if($Seq -ge 12){
                $base=32
                $r.labels[2].text='x8'
                $r.spatial.anchors[2].first=12
                $c.before=12
                $c.timing=$serializer.Deserialize('{"seen":12,"previous":10,"fixed_ms":2000,"prior_ms":800}',$timingType)
                if($Meter -gt 32){
                    $c.timing.observed_ms=1400
                    $c.timing.prior_error_ms=600
                    $c.timing.fixed_error_ms=600
                }
            }
            if(!$Age){$c.follow=$null}
            else{
                $f=$c.follow
                $f.goal=$null;$f.expected=$null;$f.probe=0
                $f.before=$base;$f.at_change=$base;$f.quiet_ms=$Age;$f.advice='wait'
                if($Seq -eq 11){$f.after=32;$f.elapsed_ms=800}
                else{$f.seen=12;$f.next=13;$f.after=32;$f.elapsed_ms=700}
                if($Meter -gt $base){$f.advice='hold';$f.quiet_ms=0}
            }
            if(!$check.Invoke($ctx,@($r,960,540))){throw "Invalid timing control $Seq"}
            return $r
        }
        foreach($variant in 'tie','rewritten','companion','early','gap','repeat','error','later'){
            $series=[Activator]::CreateInstance($gainType,$true)
            $gainRead.Invoke($series,@((Read-GainFrame 10 0 30),10L,1000L))
            $gainRead.Invoke($series,@((Read-GainFrame 11 800 32),11L,1800L))
            $gainRead.Invoke($series,@((Read-GainFrame 12 0 32),12L,2100L))
            $gainRead.Invoke($series,@((Read-GainFrame 13 700 32),13L,2800L))
            $entry=Read-GainFrame 14 1400 34
            $pair=$entry.field.context.change.timing
            $seq=14L;$now=3500L
            switch($variant){
                'tie' {
                    $gainRead.Invoke($series,@($entry,$seq,$now))
                    $totals=$gainType.GetProperty('Summary',$instance).GetValue($series)
                    if($totals.Item1 -ne 1 -or $totals.Item2 -ne 0 -or $totals.Item3 -or $totals.Item4.observed_ms -ne 1400){
                        throw 'Incorrect count for tied forecasts'
                    }
                }
                'rewritten' {$pair.prior_ms=1400;$pair.prior_error_ms=0}
                'companion' {$entry.spatial.anchors[3].first=4}
                'early' {$pair.observed_ms=1200;$pair.prior_error_ms=400;$pair.fixed_error_ms=800}
                'gap' {$now=4200L;$entry.field.context.change.age_ms=2100}
                'repeat' {$seq=13L}
                'error' {$pair.fixed_error_ms=0}
                'later' {
                    $gainRead.Invoke($series,@($entry,$seq,$now))
                    $entry=Read-GainFrame 15 1800 36
                    $seq=15L;$now=3900L
                    $pair=$entry.field.context.change.timing
                    $pair.observed_ms=1800;$pair.fixed_error_ms=200;$pair.prior_error_ms=1000
                }
            }
            if($variant -ne 'tie'){Assert-Rejection {$gainRead.Invoke($series,@($entry,$seq,$now))}}
        }
        $chain=[Activator]::CreateInstance($historyType,$true)
        foreach($sampleAt in @(@(20,4300),@(21,5150),@(22,5500),@(23,6000),@(24,6600))){
            $item=Read-ReserveFrame $sampleAt[1]
            $bind.Invoke($chain,@($item,[long]$sampleAt[0],[long]$sampleAt[1]))
        }
        $changed=Read-ReserveFrame 7150
        $changed.spatial.anchors[3].first=4
        Assert-Rejection {$bind.Invoke($chain,@($changed,25L,7150L))}
        $updated=Read-ReserveFrame 7150
        $updated.field.context.reserve.response.first.frame=23
        Assert-Rejection {$bind.Invoke($chain,@($updated,25L,7150L))}
        $last=Read-ReserveFrame 7150
        $current=$last.field.context.reserve.GetType().GetProperty('CurrentLimit',$instance)
        if($current.GetValue($last.field.context.reserve) -ne 2){throw 'Fresh comparison did not replace the five-second offer.'}
        Assert-Rejection {$bind.Invoke($chain,@($last,24L,7150L))}
        Assert-Rejection {$bind.Invoke([Activator]::CreateInstance($historyType,$true),@($last,25L,7150L))}
        $bind.Invoke($chain,@($last,25L,7150L))
        Assert-Rejection {$bind.Invoke($chain,@($last,25L,7150L))}
        $stale=Read-ReserveFrame 8600
        Assert-Rejection {$bind.Invoke($chain,@($stale,26L,8600L))}
        # A gain at 4000 ms reached a quiet interval by 6000 ms. The raw
        # five-second formula would now allow two, before the next check.
        $pending=Read-ReserveFrame 6000
        $waiting=$pending.field.context.reserve
        $waiting.change.follow.advice='review';$waiting.change.follow.quiet_ms=2000
        $waiting.change.follow.probe=6;$waiting.probe=2;$waiting.response.previous.probe=0
        if(!$check.Invoke($pending.field.context,@($pending,960,540)) -or $current.GetValue($waiting) -ne 0){
            throw 'An interim offer increased before its independent comparison.'
        }
        $earlyWire=$reserveWire.Replace('"reserve":{"change":','"change":').
            Replace(',"checked":21,"elapsed_ms":5150,"observed":32,"probe":2}','').
            Replace('"age_ms":7000','"age_ms":4000').
            Replace('"battle_ms":163000','"battle_ms":166000').
            Replace('"expected":37','"expected":37,"interim_probe":2')
        $early=$serializer.Deserialize($earlyWire,$readingType)
        if(!$check.Invoke($early.field.context,@($early,960,540))){throw 'Missing early limit'}
        # A visible six-unit limit followed by a drop of four can leave two.
        # Bind it to the last observed frame even when a different limit
        # would be internally consistent in the new message alone.
        $carryWire=$earlyWire.Replace('"x12"','"x8"').Replace('"before":27','"before":12').
            Replace('"seen":10,"next":11,"before":20','"seen":21,"next":22,"before":30').
            Replace('"32%"','"30%"').Replace('"age_ms":4000','"age_ms":2400').
            Replace('"quiet_ms":2500','"quiet_ms":2400').Replace('"battle_ms":166000','"battle_ms":163000').
            Replace('"probe":6','"probe":4').Replace('"expected":37','"previous_offer":{"frame":20,"limit":6}')
        $carry=$envelope.Deserialize(('{"reading":'+$carryWire+'}'),$messageType).reading
        $carry.spatial.boundary='compared'
        $id=0
        foreach($a in $carry.spatial.anchors){$a.first=5;$a.ordinal=++$id}
        $carry.spatial.anchors[2].first=21
        if(!$check.Invoke($carry.field.context,@($carry,960,540))){throw 'Missing unspent limit'}
        $history=[Activator]::CreateInstance($historyType,$true)
        $bind.Invoke($history,@((Read-ReserveFrame 4300),20L,4300L))
        Assert-Rejection {$bind.Invoke($history,@($carry,26L,7001L))}
        $carry.field.context.change.follow.previous_offer.frame=19
        Assert-Rejection {$bind.Invoke($history,@($carry,26L,7000L))}
        $carry.field.context.change.follow.previous_offer.frame=20
        $bind.Invoke($history,@($carry,26L,7000L))
        # No progress value was visible before the opening. The changed count is new,
        # its companion predates the preview, and the saved reserve limits use.
        $openingWire=$earlyWire.Replace('{"seen":6},{"seen":6},{"seen":6},{"seen":6},',
            '{"seen":6},{"seen":6},{"seen":6,"first":9},{"seen":8,"first":3},').
            Replace('"before":20,','').Replace('"before":27,','"before":27,"opening":{"frame":8,"held":9},').
            Replace('"probe":6','"probe":3').Replace('"expected":37,','').Replace('"interim_probe":2','"interim_probe":1')
        $opening=$serializer.Deserialize($openingWire,$readingType)
        if(!$check.Invoke($opening.field.context,@($opening,960,540))){throw 'Missing opening assessment'}
        # A later drop needs the original slot, a distinct change and a
        # measured prior percentage. At the reserve there is no spare count.
        $linkedWire=$openingWire.Replace('"x12"','"x9"').Replace('"before":27','"before":12').
            Replace('"first":9','"first":16').Replace('"held":9','"held":9,"prior":10').
            Replace('"seen":10,"next":11','"seen":17,"next":18,"before":29').
            Replace('"advice":"review","probe":3','"advice":"hold","probe":0').Replace(',"interim_probe":1','')
        $linked=$serializer.Deserialize($linkedWire,$readingType)
        if(!$check.Invoke($linked.field.context,@($linked,960,540))){throw 'Missing later reserve check'}
        foreach($unsafe in @(
            $carryWire.Replace('"interim_probe":2','"interim_probe":4')
            $carryWire.Replace('"limit":6','"limit":6,"first_gain_ms":3100')
            $carryWire.Replace('"limit":6','"limit":7')
            $linkedWire.Replace('"prior":10','"prior":8')
            $linkedWire.Replace('"prior":10','"prior":16')
            $linkedWire.Replace('"before":29,','')
            $linkedWire.Replace('"advice":"hold","probe":0','"advice":"review","probe":3')
            $openingWire.Replace('"frame":8','"frame":9')
            $openingWire.Replace('"first":3','"first":9')
            $openingWire.Replace('"held":9','"held":10')
            $openingWire.Replace('"probe":3','"probe":6')
            $openingWire.Replace('"at_change":30','"before":0,"at_change":30')
            $openingWire.Replace('"at_change":30','"expected":30,"at_change":30')
            $earlyWire.Replace('"interim_probe":2','"interim_probe":6')
            $earlyWire.Replace('"interim_probe":2','"interim_probe":0')
            $earlyWire.Replace('"goal":33,"expected":37,','')
            $reserveWire.Replace('"expected":37','"expected":37,"interim_probe":2')
            $reserveWire.Replace('"goal":33','"goal":32')
            $reserveWire.Replace('"probe":2','"probe":6')
            $reserveWire.Replace('"observed":32','"observed":33')
            $reserveWire.Replace('"checked":21','"checked":11')
            $reserveWire.Replace('"elapsed_ms":5150','"elapsed_ms":5651')
            $reserveWire.Replace('"quiet_ms":2500','"quiet_ms":1800')
            $reserveWire.Replace('"before":27','"before":16')
        )){
            $sample=$serializer.Deserialize($unsafe,$readingType)
            if($check.Invoke($sample.field.context,@($sample,960,540))){throw 'Invalid reserve assessment passed'}
        }
        $compareType=$asm.GetType('ReflexCore.Studio.WindowTextReader+Comparison',$true)
        # On the next view a changed route may no longer fit while the split
        # it replaced still does. Never substitute the newly chosen estimate.
        $one=$serializer.Deserialize($adjusted,$compareType)
        $checkSplit=$one.adjustment.GetType().GetMethod('ValidFor',$instance)
        $nextCheck=$replan.GetMethod('NextCheck',$static)
        $link='"recheck":[31,82],"frozen":{"anchor":3,"previous":3,"work":[31,82]},'
        $linked=$adjusted.Replace('"reviewed":2',$link+'"reviewed":2')
        $swap=$linked.Replace('"cells":[1','"cells":[2').Replace('"solo":1','"solo":2')
        $swap=$swap.Replace('"chosen":[44,95,2]','"chosen":[43,80,2],"incoming":[44,95,2],"single":[44,95,2]')
        $two=$serializer.Deserialize($swap,$compareType)
        $remaining=$linked.Replace('"previous":3','"previous":4').Replace('7,15,3,1','7,15,5,4')
        $remaining=$remaining.Replace('"cells":[1','"cells":[3').Replace('"solo":1','"solo":3')
        $keptOnly=$remaining.Replace('"chosen":[44,95,2]','"chosen":[44,95,2],"displaced":[41,88,3]')
        $three=$serializer.Deserialize($keptOnly,$compareType)
        if(!$checkSplit.Invoke($one.adjustment,@($one,2,$null,$null)) -or
           !$checkSplit.Invoke($two.adjustment,@($two,2,$null,$one.adjustment)) -or
           !$checkSplit.Invoke($three.adjustment,@($three,2,$null,$two.adjustment))){
            throw 'Lost a valid one-sided follow-up.'
        }
        $samples=[Array]::CreateInstance($compareType,3)
        $samples[0]=$one;$samples[1]=$two;$samples[2]=$three
        $text=$nextCheck.Invoke($null,@($samples,1))
        if($text -notlike '*Adjusted route unavailable*Kept*Work 88*3/4*' -or $text.Contains('95') -or
            $nextCheck.Invoke($null,@($samples,2)) -notlike '*No later observation*'){
            throw 'Missing or misleading score for a displaced route.'
        }
        $samples[2]=$one
        if($nextCheck.Invoke($null,@($samples,1)) -notlike '*New sequence*'){throw 'Cross-sequence comparison.'}
        $samples[2]=$null
        if($nextCheck.Invoke($null,@($samples,1)) -notlike '*No usable observation*'){throw 'A gap was treated as a lost route.'}
        foreach($badSplit in $remaining,$keptOnly.Replace('7,15,5,4','7,15,4,4')){
            $invalid=$serializer.Deserialize($badSplit,$compareType)
            if($checkSplit.Invoke($invalid.adjustment,@($invalid,2,$null,$two.adjustment))){
                throw 'Accepted a missing score or an estimate for an absent entry.'
            }
        }
        # A switch counts only against its own displaced split. A missing
        # comparison or a final change must never count as a loss or a tie.
        $workSummary=$replan.GetMethod('Summary',$static)
        foreach($lastView in $three,$one,$null){
            $samples[2]=$lastView
            if($workSummary.Invoke($null,(,$samples)) -notlike '*Switch vs keep*0 lower*0 tied*0 higher*1 unrated*'){
                throw 'An unpaired switch contributed to a result.'
            }
        }
        $samples[2]=$two
        $samples[1]=$one
        if($workSummary.Invoke($null,(,$samples)) -notlike '*Switch vs keep*1 unrated*'){
            throw 'Lost the final switch from the denominator.'
        }
        $samples[1]=$two
        $compared=$swap.Replace('"chosen":[43,80,2]','"displaced":[40,92,3],"chosen":[44,95,2]')
        $samples[2]=$serializer.Deserialize($compared,$compareType)
        if(!$checkSplit.Invoke($samples[2].adjustment,@($samples[2],2,$null,$two.adjustment)) -or
           $workSummary.Invoke($null,(,$samples)) -notlike '*Switch vs keep*0 lower*0 tied*1 higher*0 unrated*'){
            throw 'A tie with the single site concealed a worse result against the kept route.'
        }
        $reconsidered=$estimate.Replace('"reviewed":2','"reviewed":2,"retained":true,"recheck":[31,82],"recovery":{"features":4,"held":1,"initial":1,"covered":2,"compared":2,"fallback":[1,0,0],"shares":[80,0,0,20],"work":[32,84]}')
        $testSplit=$serializer.Deserialize($reconsidered,$compareType)
        if(!$compareType.GetProperty('Valid',$instance).GetValue($testSplit) -or
           $compareType.GetProperty('Kept',$instance).GetValue($testSplit)){throw 'Reserve revision misidentified as retained.'}
        $pair=$reconsidered.Replace('"reviewed":2','"reviewed":2,"frozen":{"anchor":3,"previous":3,"work":[31,82]}')
        $bound=$compareType.GetMethod('BoundTo',$instance)
        $proposal=$serializer.Deserialize($pair,$compareType)
        if(!$bound.Invoke($proposal,@(4L)) -or $bound.Invoke($proposal,@(3L)) -or
             $bound.Invoke($serializer.Deserialize($pair.Replace('"work":[31,82]','"work":[31,83]'),$compareType),@(4L))){
            throw 'The first adaptive comparison must match the fixed plan on a later frame.'
        }
        # Compare with the choice displaced one view earlier, never the
        # proposal just chosen. An initial identity check cannot be a change.
        $follow=$pair.Replace('"previous":3','"previous":4').Replace('"work":[31,82]','"work":[31,82],"hold":[33,91]')
        $next=$serializer.Deserialize($follow,$compareType)
        $feedback=$compareType.GetProperty('HoldComparison',$instance)
        if(!$bound.Invoke($next,@(5L)) -or $feedback.GetValue($next) -notlike '*Switched 82 vs kept 91*' -or
           $bound.Invoke($serializer.Deserialize($follow.Replace('"previous":4','"previous":3'),$compareType),@(5L)) -or
           $bound.Invoke($serializer.Deserialize($follow.Replace('[33,91]','[0,91]'),$compareType),@(5L)) -or
           $feedback.GetValue($serializer.Deserialize($follow.Replace('[33,91]','[0,0]'),$compareType)) -notlike '*unavailable*'){
            throw 'Invalid follow-up to a revision.'
        }
        # A deferred route keeps its own counterfactual. The following
        # observation must not confuse it with a displaced route.
        $held=$reconsidered.Replace('"covered":2','"covered":1').Replace('[1,0,0]','[0,0,0]').Replace('[80,0,0,20]','[90,0,0,10]').Replace('[32,84]','[31,82]')
        $wait='"confirmation":{"confirmed":false,"shares":[80,0,0,20],"work":[32,84],"covered":2}'
        $testWait=$serializer.Deserialize($held.Replace('"reviewed":2','"reviewed":2,'+$wait),$compareType)
        $accept=$follow.Replace('"hold":[33,91]','"deferred":[32,84]').Replace('"reviewed":2','"reviewed":2,'+$wait.Replace('false','true'))
        $testConfirm=$serializer.Deserialize($accept,$compareType)
        $valid=$compareType.GetProperty('Valid',$instance)
        $follows=$compareType.GetMethod('Follows',$instance)
        $pending=$testWait.confirmation
        if(!$valid.GetValue($testWait) -or !$valid.GetValue($testConfirm) -or
            !$follows.Invoke($testConfirm,@($false,$pending)) -or $follows.Invoke($testConfirm,@($false,$null)) -or
            !$compareType.GetProperty('Waited',$instance).GetValue($testWait) -or
            $feedback.GetValue($testConfirm) -notlike '*Kept 82 vs alternative 84*'){
            throw 'Missing second-view reserve evidence.'
        }
        foreach($bad in $accept.Replace('"deferred":[32,84]','"deferred":[32,83]'),
            $accept.Replace('"deferred":','"hold":[33,91],"deferred":'),$accept.Replace('"confirmed":true,',''),
            $accept.Replace('"covered":2','"covered":1'),$accept.Replace('[32,84]','[32,82]')){
            if($valid.GetValue($serializer.Deserialize($bad,$compareType))){throw 'Invalid reserve decision accepted.'}
        }
        # Two different incoming routes at frame five. Compare only the
        # common later view. Lower work can coincide with lower coverage.
        $waitPair=$accept.Replace('"previous":4','"previous":4,"prior_coverage":1')
        $nowPair=$follow.Replace('"previous":4','"previous":4,"prior_coverage":2').Replace('"retained":true','"retained":false').Replace('"recheck":[31,82]','"recheck":[32,84]')
        $nowViews=[Array]::CreateInstance($compareType,5)
        $waitViews=[Array]::CreateInstance($compareType,5)
        $nowViews[3]=$testSplit; $nowViews[4]=$serializer.Deserialize($nowPair,$compareType)
        $waitViews[3]=$testWait; $waitViews[4]=$serializer.Deserialize($waitPair,$compareType)
        $score=$replan.GetMethod('Compare',$static)
        $summary=$score.Invoke($null,@($nowViews,$waitViews))
        if(!$valid.GetValue($nowViews[4]) -or !$valid.GetValue($waitViews[4]) -or
            $summary -notlike '*1 lower*Wait 1 vs immediate 2 of 4*' -or
            $valid.GetValue($serializer.Deserialize($waitPair.Replace('"prior_coverage":1','"prior_coverage":2'),$compareType))){
            throw 'Mismatched timing comparison.'
        }
        $nowViews[4]=$null
        if($score.Invoke($null,@($nowViews,$waitViews)) -notlike 'No later views*'){throw 'Unpaired view scored.'}
        foreach($bad in $wire.Replace($hash,'F'*64),$wire.Replace('0,7,15,3,1','0,6,15,3,1'),
            $wire.Replace('0,7,15,3,1','0,7,15,3,4'),$wire.Replace('"reviewed"', '"recheck":[31,82],"reviewed"'),
            $wire.Replace('null,null,','null,')){
            Assert-Rejection {$verify.Invoke($null,@($targetClip,$bad))}
        }
        foreach($bad in @(
            $clip.Replace('500 440','240 440')
            $clip.Replace('7 15 3 2','7 15 3 4')
            $clip.Replace(' 7 0 0 0',' 1073741824 0 0 0')
            $clip.Replace('90 0 0','89 0 0')
            $clip.Replace(' 2 4 90',' 2 4 0')
            $clip.Replace('FS1 3','FS1 257')
            $clip.Substring(0,$clip.Length-2)
            ($clip+[Environment]::NewLine+'done')
            $clip.Replace('FS1','GX1')
        )){
            [IO.File]::WriteAllText($clipPath,$bad)
            Assert-Rejection {$reader.Invoke($null,@($clipPath))}
        }
    } finally { if([IO.File]::Exists($clipPath)){[IO.File]::Delete($clipPath)} }
    if([IO.File]::ReadAllText($path) -cne 'interrupted'){throw 'Attempt storage touched original scores.'}
}finally{
    if([IO.File]::Exists($legacy)){[IO.File]::Delete($legacy)}
    if([IO.File]::Exists($vp)){[IO.File]::Delete($vp)}
    if([IO.File]::Exists($attemptPath)){[IO.File]::Delete($attemptPath)}
    if([IO.File]::Exists($policyPath)){[IO.File]::Delete($policyPath)}
    if([IO.File]::Exists($path)){[IO.File]::Delete($path)}
    [IO.Directory]::Delete($root,$false)
}
# Compile the actual worker helpers together. Never start, bind or arm them.
& {
    $tree=[IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
    $source=[IO.File]::ReadAllText((Join-Path $tree 'games/strategy/lab/controller.ps1.in'))
    $at=$source.IndexOf('function New-ControllerAssembly(', [StringComparison]::Ordinal)
    $end=$source.IndexOf('$null=New-ControllerAssembly ', [StringComparison]::Ordinal)
    if($at -lt 0 -or $end -le $at){throw 'Missing controller compiler'}
    . ([scriptblock]::Create($source.Substring($at,$end-$at)))
    $combined=New-ControllerAssembly $tree $asm.Location
    foreach($part in 'PracticeHud','ReadOnlyCapture','RegionReader','ReflexCore.SharedControl.OraclePointer'){
        $null=$combined.GetType($part,$true)
    }
    # The cheapest two regions must admit the exact private result thresholds.
    $reader=[Activator]::CreateInstance($combined.GetType('ReadOnlyCapture',$true))
    $reader.width=960;$reader.height=540
    $px=[byte[]]::new(4*960*540)
    $reader.snapshot=$px
    $px[4*(420*960+580)+2]=225
    for($i=0;$i -lt 1600;$i++){$px[4*((350+[math]::Floor($i/100))*960+416+$i%100)+1]=190}
    for($x=451;$x -lt 500;$x++){$px[4*(76*960+$x)+1]=158}
    if($reader.Outcome()[4] -ne 0){throw 'Scanned the ribbon before the green total.'}
    $px[4*(76*960+500)+1]=158
    $px[4*(76*960+500)+2]=129 # Green exceeds red by 29 and blue by more than 45.
    $signal=$reader.Outcome()
    if($signal[0] -ne 1600 -or $signal[2] -ne 50 -or $signal[4] -ne 1){throw 'Dropped a borderline result.'}
    $px[4*(350*960+416)+1]=0
    if($reader.Outcome()[4] -ne 0){throw 'Scanned the ribbon without the return button.'}
}
'PASS: Strategy Games private protocol, complete field maps, score provenance and bounded local history.'
