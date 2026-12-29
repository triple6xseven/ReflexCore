# Exercise the private reader without enrollment, a live screen or any input.
$ErrorActionPreference = 'Stop'
$source = [IO.File]::ReadAllText((Join-Path $PSScriptRoot '../games/strategy/lab/controller.ps1.in'))
function Section([string]$from, [string]$until) {
    $a = $source.IndexOf($from, [StringComparison]::Ordinal)
    $b = $source.IndexOf($until, [StringComparison]::Ordinal)
    if ($a -lt 0 -or $b -le $a) { throw "Missing reader boundary $from" }
    $source.Substring($a, $b - $a)
}

& {
    # Never attempt a search on an unmatched or stale final. Simulate
    # only the final-to-home transition. There is no game or input.
    $go=(Section 'function Leave-TrainingResult' 'function Wait-PrivateOutcome').Replace(
        '[ReflexCore.SharedControl.Solo]::Menu($geometry,$script:mark,$report.Age(),1,480,460)',"'home'")
    . ([scriptblock]::Create($go))
    function Confirm-Private { $report.checked++ }
    function Check-Peer { $report.peer++ }
    function Check-Stop {}
    function Confirm-VillageInput($operation){
        if($operation -cne 'home' -or $report.seq -ne 2 -or $report.checked -ne 1 -or $report.peer -ne 1){throw 'Early return'}
        $report.actions++
    }
    function Read-PrivateResult([switch]$ForReturn){
        if(!$ForReturn -or $case -eq 'noButton'){return}
        return @{key=if($case -eq 'changed' -and $report.seq -eq 2){277}else{278}}
    }
    function New-Observation {
        if($case -ne 'stale'){$report.seq++}
        if($case -eq 'stream' -and $report.seq -eq 2){$report.generation++}
    }
    $cancel=[PSCustomObject]@{}
    Add-Member -InputObject $cancel -MemberType ScriptMethod -Name WaitOne -Value {return $false}
    foreach($case in 'changed','noButton','stale','stream','ok'){
        $phase=@{};$report=@{seq=0;generation=1;SourceWidth=960;SourceHeight=540;actions=0;checked=0;peer=0}
        $ok=$true
        try{Leave-TrainingResult 278}catch{$ok=$false}
        if($ok -ne ($case -eq 'ok') -or $report.actions -ne [int]$ok){throw "Unexpected return for $case"}
    }
}
# A sparse field can still have a proven route. The camera must not
# discard its third observation or change while a plan is available.
. ([scriptblock]::Create((Section 'function Test-WiderField' 'function Read-NewVillage')))
$view = @{pitch=44;edge=120;points=1;card=$true;plan=$null;compared=0}
if ((Test-WiderField $view 2) -or (Test-WiderField $view 3) -or !(Test-WiderField $view 4)) {
    throw 'Sparse survey must have a bounded opportunity to converge'
}
$view.plan = ,@(220,250,10)
$view.compared = 3
if (Test-WiderField $view 5) { throw 'Moved away from a complete single-entry plan' }
$view.widths=@(1,1);$view.drops=,@(220,250)
if(!(Test-WiderField $view 4 -inspectEdge $true) -or (Test-WiderField $view 2 -inspectEdge $true)){
    throw 'Solo field needs one wider comparison only after three matching observations'
}
$view.points = 0
if (!(Test-WiderField $view 2)) { throw 'Lost recovery on an empty field' }
$view.points=16;$view.edge=337;$view.compared=700;$view.issue=3
if(Test-WiderField $view 12 $true){throw 'Moved a complete dense plan'}
$view.plan=$null
if((Test-WiderField $view 12) -or !(Test-WiderField $view 12 $true)){throw 'Dense edge recovery was not bounded'}
foreach($viewIssue in 2,4,5){
    $view.issue=$viewIssue
    if(Test-WiderField $view 12 $true){throw 'Moved the camera for an unrelated issue'}
}
$view.pitch = 0
if (Test-WiderField $view 4) { throw 'Zoomed with a missing ruler' }
& {
    # Only an uncommitted opening may move the camera. The scoped
    # transport can acknowledge a wheel the target did not consume.
    $scriptText=(Section 'function Expand-AssaultField' 'function Send-AssaultGroup').Replace(
       '[ReflexCore.SharedControl.OraclePointer]::Wider($geometry,$script:mark,$report.Age())',"'wheel'")
    . ([scriptblock]::Create($scriptText))
    function Confirm-Private {}
    function Check-Peer {}
    function Confirm-VillageInput($reply){if($reply -cne 'wheel'){throw 'Not a zoom'};$battle.steps++}
    function Receive-AssaultFrame($delay,[switch]$BeforeZoom){
        if(($delay -eq 40) -ne [bool]$BeforeZoom){throw 'Missing or repeated pre-zoom check'}
        return $true
    }
    function Test-AssaultEntryBlocked($point){return $point[0] -eq 241}
    function Read-Survey($step){
        if($step -ne 25){throw 'Changed route while widening'}
        if($battle.steps -eq $found){return @{row=@(@(241,192),@(317,134))}}
        return @{row=,@(241,192)}
    }
    $report=@{snapshot=[byte[]]::new(1)}
    Add-Member -InputObject $report -MemberType ScriptMethod -Name Difference -Value {return $this.motion}
    foreach($case in @(@(0,0,500,2,2),@(0,0,12,2,1),@(0,0,500,8,4),@(1,0,500,2,0),@(0,20001,500,2,0))){
        $sent,$elapsed,$report.motion,$found,$want=$case
        $battle=@{clock=@{ElapsedMilliseconds=$elapsed};zoom=0;sent=$sent;steps=0}
        $result=Expand-AssaultField @{row=@()} 2
        if($battle.steps -ne $want -or $battle.zoom -ne $want -or
           $result.row.Count -ne (2*[int]($found -eq $want))){throw "Incorrect camera recovery $case"}
    }
}
& {
    function Emit($line) { if($line -cnotmatch '^survey [1-6] [1-6]$'){throw 'Not a vote'} }
    $action='Random'
    $review=@{start=-1;note=-1}
    $sample=@{votes=@(1,1);deck=15;heroes=$true;drops=,@(220,210);widths=@(4,3)}
    if(Test-EntryReview $review $sample 3000){throw 'Single vote'}
    $sample.votes=@(2,2)
    if(!(Test-EntryReview $review $sample 3240)){throw 'Held matching line'}
    $sample.widths=@(1,1)
    if(Test-EntryReview $review $sample 3250){throw 'Thin edge needs one more view'}
    $sample.votes=@(3,3)
    if(!(Test-EntryReview $review $sample 3400)){throw 'Held a stable narrow opening'}
    $sample.heroes=$false
    if((Test-EntryReview $review $sample 3500) -or !(Test-EntryReview $review $sample 5600)){
       throw 'Uncertain portraits need a bounded comparison'
    }
    $sample.votes=@(3,6)
    if((Test-EntryReview $review $sample 5599) -or !(Test-EntryReview $review $sample 5600)){
       throw 'An unsettled lane needs a bounded wait'
    }
    $action='Here';$battle=@{openMeter=$false}
    if(!(Test-EntryReview $review $sample 100)){throw 'Delayed a manually opened field'}
    $action='Goblins';$battle.openMeter=$true
    if(Test-EntryReview @{start=-1} $sample 1400){throw 'Unsettled solo field'}
}

# An unreadable opening frame can be retried without another map action.
& {
    . ([scriptblock]::Create((Section 'function Read-OpenField' 'function Open-NewField')))
    function Confirm-Private {}
    function Check-Peer {}
    function New-Observation {$report.seq++}
    function Confirm-OpenField {return $true}
    function Confirm-FieldHud {return $true}
    function Emit($line) {$report.receipt=$line}
    function Read-Survey($step) {
        $report.steps+=$step
        if($step -eq 5 -and $battle.stock -ne 0){throw 'Stale inventory'}
        if($mode -eq 'changed' -and $step -eq 6){return @{count=7;card=$true}}
        return @{count=8;card=$mode -ne 'absent' -and $report.steps.Count -notin 1,3}
    }
    function Read-Stack($item) {if(!$item.card){return -1};return $item.count}
    foreach($mode in 'slide','absent','changed'){
        $phase=@{};$battle=@{};$report=@{generation=1;steps=@();seq=0}
        try{Read-OpenField}
        catch{
            if($mode -eq 'absent' -and $_.Exception.Message -ceq 'First troop count unreadable' -and
               $report.steps.Count -eq 5 -and !$report.receipt){continue}
            if($mode -eq 'changed' -and $_.Exception.Message -ceq 'Inventory changed' -and
               $report.steps.Count -eq 3 -and !$report.receipt){continue}
            throw
        }
        if($mode -ne 'slide' -or ($report.steps -join '') -cne '55656' -or $report.receipt -cne 'onField 8'){
            throw 'Unexpected first card retry'
        }
    }
}

# The field clock starts once, only after the actual HUD. The search
# cannot consume hero time, dispatch an order, change owner or loop forever.
& {
    $cancel=[pscustomobject]@{}
    $cancel|Add-Member ScriptMethod WaitOne {param($delay) return $false}
    function Check-Stop {if($case -eq 'cancel'){throw 'Stopped'}}
    function Confirm-FieldHud {return $report.now.ElapsedMilliseconds -ge $arrive}
    function Confirm-OpenField {$report.reads++;return $case -ne 'unknown'}
    function Confirm-Private {$report.bound++}
    function Check-Peer {if($case -eq 'peer'){throw 'Peer changed'}}
    function New-Observation {$report.seq++;if($case -eq 'drift'){$report.generation++}}
    foreach($case in @('quick','late','empty','stale','expire','unknown','peer','drift','cancel','repeated')){
        $phase=@{}
        $battle=@{}
        $arrive=if($case -eq 'quick'){3000}elseif($case -eq 'expire'){150000}else{72000}
        $report=[pscustomobject]@{now=@{ElapsedMilliseconds=0};seq=0;generation=3;reads=0;bound=0;width=960;height=540}
        $report|Add-Member ScriptMethod Bright {param($x,$y,$w,$h,$t)
            if($case -eq 'empty'){return $w*$h}
            if($x -eq 14){return 380}
            if($x -eq 387){return 2400}
            return $w*$h
        }
        $report|Add-Member ScriptMethod Red {param($x,$y,$w,$h) return 300}
        $report|Add-Member ScriptMethod Next {param($gen,$timeout)
            $this.now.ElapsedMilliseconds+=500
            if($case -eq 'stale' -and $this.now.ElapsedMilliseconds -gt 51000){return $false}
            if($case -ne 'repeated'){$this.seq++}
            return $true
        }
        try {
            Wait-PrivateSearch $report.now
            if($case -notin 'quick','late' -or $battle.clock -isnot [Diagnostics.Stopwatch] -or
               $report.now.ElapsedMilliseconds -ne $arrive -or $report.reads -ne 2*[int]($case -eq 'late') -or
               $report.bound -ne [int]($case -eq 'late')){throw "Wrong admission for $case"}
        } catch {
            $reason=switch($case){'cancel'{'Stopped'} 'peer'{'Peer changed'} default{'No stable field before the deadline'}}
            if($case -in 'quick','late' -or $battle.clock -or $_.Exception.Message -cne $reason){throw}
            if($report.now.ElapsedMilliseconds -gt 150000 -or
               ($case -eq 'empty' -and $report.now.ElapsedMilliseconds -gt 50000)){throw "Search overrun for $case"}
        }
    }
}

# A stale focus in the last unresponsive-app report must never identify the live app.
. ([scriptblock]::Create((Section 'function Test-CurrentDisplay' 'function Confirm-Private')))
$heading = 'WINDOW MANAGER DISPLAY CONTENTS (dumpsys window displays)'
$display = '  Display: mDisplayId=0'
$focus = '  mCurrentFocus=Window{f042 u0 lab.sample/.View}'
$expected = 'lab\.sample/\.View'
$valid = @($heading, $display, $focus)
if (!(Test-CurrentDisplay $valid $expected)) { throw 'Refused a current foreground window' }
foreach ($bad in @(
    @('WINDOW MANAGER LAST ANR (dumpsys window lastanr)', $heading, $display, $focus, $heading, $display, $focus),
    @($heading, $display, $focus, 'WINDOW MANAGER WINDOWS (dumpsys window windows)'),
    @($heading, $display, $focus, $focus),
    @($heading, $display, $focus, '  mCurrentFocus=null'),
    @($heading, $display, $focus, $focus.Replace('lab.sample','other.app')),
    @($heading, $display, $focus, '  Display: mDisplayId=1'),
    @($heading, '  Display: mDisplayId=1', $focus),
    @($heading, $display, $focus.Replace('u0','u1')),
    @($heading, $display, $focus.Replace('View','ViewExtra')),
    @($heading, $focus, $display),
    @($heading, $display)
)) {
    if (Test-CurrentDisplay $bad $expected) { throw 'Ambiguous, missing or historical focus admitted' }
}

$hud = Section 'public sealed class PracticeHud' 'public class ReadOnlyCapture'
$field = Section 'public static int[] Stationary(' 'public int[] Outcome('
$gray = Section 'public static byte[] Gray(' 'public static int[] Shape('
$buttonSource = Section 'public static bool ArmyCloseCross(' '$units=[string[]]@($hudSrc'
$gray += $buttonSource.Substring(0,$buttonSource.LastIndexOf('}'))
$cardScan = Section 'public static ushort CardScan(' '  // Select one unspent card.'
$words = Section 'public static int[] Shape(' 'public static int[] Match('
$touch = Section 'internal sealed class GuestTouch' 'public static class OraclePointer'
$fixtureSource = "using System; using System.Diagnostics; using System.IO; $hud public class ReadOnlyCapture { $field $cardScan } public class RegionReader { $gray } public class CaptionCheck { $words } $touch" + @'
public static class GuestFixture {
 public static bool Accept(string[] lines,string activity) {
   var guest=new GuestTouch(Path.GetFullPath("fixture"),1,2,"lab.sample",activity,78,1920,1080,true);
   return guest.Matches(lines) && GuestTouch.Scale(480,960,1920)==961 && GuestTouch.Scale(493,540,1080)==987 &&
          GuestTouch.Scale(953,960,1280)==1271 && GuestTouch.Scale(3,540,540)==3;
 }
}
'@
Add-Type -TypeDefinition $fixtureSource
$current = '  init=1920x1080 213dpi cur=1920x1080 app=1920x1080'
$screen = [string[]]@('78',$heading,$display,$current,$focus)
if (![GuestFixture]::Accept($screen,$expected)) { throw 'Guest viewport or touch scaling failed' }
foreach ($change in @(@(0,'81'),@(2,'Display: mDisplayId=1'),@(3,$current.Replace('cur=1920','cur=1280')),
    @(3,$current.Replace('app=1920','app=1280')),@(4,$focus.Replace('View','Changed')),@(4,$display))) {
    $wrong=$screen.Clone()
    $wrong[$change[0]]=$change[1]
    if ([GuestFixture]::Accept($wrong,$expected)) { throw 'Guest input accepted a changed target' }
}
if ([GuestFixture]::Accept(($screen+$focus),$expected)) { throw 'Duplicate guest focus accepted' }
& {
    # First pixel of the 1280 x 719 dialog in a padded stream. Do not copy
    # the whole frame or include the margin when the client is taller.
    $pixels=[byte[]]::new(4*1280*799)
    $i=4*((40+249)*1280+436)
    $pixels[$i]=$pixels[$i+1]=$pixels[$i+2]=255
    $crop=[RegionReader+IdleText]::new($pixels,1280,799,0,40,1280,719)
    $pixels[$i]=$pixels[$i+1]=$pixels[$i+2]=0
    $gray=$crop.Render(2)
    if ($gray.Length -ne 4*408*193 -or $gray[0] -ne 0 -or $gray[4] -ne 255) { throw 'Native dialog crop' }
    $fine=$crop.Render(3)
    if ($fine.Length -ne 9*408*193 -or $fine[0] -ne 0 -or $fine[1] -ne 85 -or $fine[2] -ne 170 -or
        $fine[3] -ne 255 -or $fine[3*408] -ne 85) { throw 'Disconnected text lost its source samples' }
    $small=[byte[]]::new(4*882*496)
    $at=4*([int](187*496/540)*882+[int](327*882/960))
    $small[$at]=$small[$at+1]=$small[$at+2]=100
    $compact=[RegionReader+IdleText]::new($small,882,496,0,0,882,496)
    if ($compact.Render(2)[0] -ne 155 -or $compact.Render(3)[0] -ne 155) { throw 'Small dialog ink clipped' }
    . ([scriptblock]::Create((Section 'function Read-IdleDialog {' 'function Resume-Idle {')))
    . ([scriptblock]::Create((Section 'function Label-Center(' '$refAttack=Label-Center')))
    $report=@{snapshot=@();SourceWidth=1280;SourceHeight=719;DialogText=$crop}
    $anchors=@('anyone 358 227','there 413 227','due 515 253','inactivity 552 253','reload 358 305','game 399 305')
    function Read-LocalRegion($px,$x,$y,$w,$h,$scale,$cut,$gw,$gh,$raster) {
        if ($null -ne $raster -and ($gw -ne 1280 -or $gh -ne 719 -or $scale -notin 2,3 -or $cut -ne 90 -or
            $raster.Length -ne 408*193*$scale*$scale -or $raster[0] -ne 0)) { throw 'Different dialog frame' }
        $words=if ($scale -eq 3) {$smoothWords} elseif ($scale -eq 2) {$nativeWords} else {$normalWords}
        foreach ($a in $words) {
            $word,$ax,$ay=$a.Split(' ')
            [pscustomobject]@{label=$word;x=[int]$ax;y=[int]$ay;width=34;height=10}
        }
    }
    $smoothWords=$anchors; $nativeWords=@(); $normalWords=@()
    if (!(Read-IdleDialog)) { throw 'Interpolated dialog labels lost' }
    $smoothWords=@(); $nativeWords=$anchors
    $hit=Read-IdleDialog
    if ($hit.x -ne 375 -or $hit.y -ne 310) { throw 'Native label center' }
    $normalWords=$anchors[0..3];$nativeWords=$anchors[2..5];$smoothWords=$anchors[0..4]
    if (Read-IdleDialog) { throw 'Mixed disconnected labels across passes' }
    $nativeWords=$anchors+$anchors[4]
    if (Read-IdleDialog) { throw 'Duplicate reconnect button' }
    $nativeWords=$anchors.Clone();$nativeWords[4]='reload 370 305'
    if (Read-IdleDialog) { throw 'Shifted dialog label' }
    $report.DialogText=$null;$normalWords=$anchors
    if (!(Read-IdleDialog)) { throw 'Original dialog lookup lost' }
}
& {
    # Full-frame geometry, native text and client mapping now run against the
    # shared Studio transform in Test-StrategyViewport.ps1.
    # Synthetic ink counts in 32 bins per word. No images or live OCR.
    function Draw-Caption($px,$left,$bins) {
        $remaining = $bins.Clone()
        for ($y=0; $y -lt 21; $y++) {
            for ($x=0; $x -lt 66; $x++) {
                $c = 8*[int][math]::Floor(4*$y/21)+[int][math]::Floor(8*$x/66)
                if ($remaining[$c] -gt 0) {
                    $i = (960*(508+$y)+$left+$x)*4
                    $px[$i]=$px[$i+1]=$px[$i+2]=240
                    $remaining[$c]--
                }
            }
        }
    }
    $left = @(0,0,0,0,0,0,0,0, 0,33,9,23,20,19,18,0, 0,22,24,20,8,12,22,0, 0,0,0,0,0,0,0,0)
    $right = @(0,0,6,1,2,1,3,0, 0,0,25,17,16,15,19,0, 0,0,19,26,21,15,14,0, 0,0,0,0,0,0,0,0)
    $px = [byte[]]::new(4*960*540)
    Draw-Caption $px 20 $left
    if ([CaptionCheck]::HomeWords($px)) { throw 'Trusted only one caption' }
    Draw-Caption $px 872 $right
    if (![CaptionCheck]::HomeWords($px)) { throw 'Lost paired compact captions' }
    $px = [byte[]]::new(4*960*540)
    Draw-Caption $px 20 $right
    Draw-Caption $px 872 $left
    if ([CaptionCheck]::HomeWords($px)) { throw 'Accepted reversed captions' }
}
# Compile only the keyboard mapping. This fixture never dispatches input.
$bindings=@{1=2;2=3;3=4;81=16;87=17;69=18;82=19;65=30;83=31;68=32;70=33;71=34;72=35}
foreach($binding in -1..256){
    if([ReadOnlyCapture]::CardScan($binding) -ne [int]$bindings[$binding]){throw "Wrong physical binding $binding"}
}

# Generate small labels on a blank surface. No game images or private bindings.
$px = New-Object byte[] (960*540*4)
# A blank badge should not lock out another slot. Exercise the actual
# controller on an inert transport, including the zero-stock Here entry.
& {
    $dispatch=(Section 'function Set-AssaultAnchor' 'function Start-PrivateVillage').Replace(
        '[ReflexCore.SharedControl.OraclePointer]::TapsLeft()','(70-$calls.Count)')
    . ([scriptblock]::Create($dispatch))
    # The observed batch uses only existing frames. A press index is not
    # a hero identity. The third portrait loses its bar, the second is blank.
    & {
        . ([scriptblock]::Create($dispatch.Replace('$env:REFLEX_GAME_X_POWER_READBACK',"'1'")))
        $report=@{snapshot=[byte[]]::new(4*960*540);captureTick=0L}
        $battle=@{opening=@{cards=@(@(240,56),@(300,56),@(360,56),@(420,56))};observedTroops=3;lit=$true;sent=0}
        $powerClicks=[System.Collections.Generic.List[int]]::new()
        $messages=[System.Collections.Generic.List[string]]::new()
        function Emit($line){$messages.Add($line)}
        function Receive-AssaultFrame($delay){if($delay -ne 106){throw 'Extra read'};return $true}
        function Send-PrivateChoice($x,$y,$card){if(!$card){throw 'Unexpected landing'};$powerClicks.Add([int]$x)}
        function Draw-PowerCard([int]$x,[bool]$dim,[bool]$alive,[bool]$flat=$false){
            $pixels=$report.snapshot
            for($y=480;$y -lt 532;$y++){
                $v=if($flat){70}elseif($y -lt 504){40}else{168}
                for($u=$x-24;$u -le $x+24;$u++){
                    $k=4*(960*$y+$u)
                    $pixels[$k]=$v+60*[int](!$dim)
                    $pixels[$k+1]=$v-30*[int](!$dim)
                    $pixels[$k+2]=$v
                }
            }
            foreach($u in ($x-13)..($x+13)){$pixels[4*(960*452+$u)+1]=220*[int]$alive}
        }
        foreach($x in 240,300,360,420){Draw-PowerCard $x $false $true}
        Send-AssaultAbilities @(0,1,2,3)
        if(($powerClicks -join ',') -cne '240,300,360,420' -or $messages.Count -or !$battle.powers){throw 'Receipt before evidence'}
        $t=[Diagnostics.Stopwatch]::GetTimestamp()
        $gap=[long]([Diagnostics.Stopwatch]::Frequency/10)
        Draw-PowerCard 240 $true $true
        Draw-PowerCard 300 $true $true $true
        Draw-PowerCard 360 $true $false
        $report.captureTick=$t+$gap
        Complete-AssaultPowers
        Complete-AssaultPowers
        if($messages.Count -or $battle.powers.Dimmed){throw 'Repeated a frame'}
        Draw-PowerCard 420 $true $true
        $report.captureTick+=$gap
        Complete-AssaultPowers
        if($battle.powers.Mask -ne 1){throw 'Blank card, missing health or one dim frame counted'}
        $report.captureTick+=$gap
        Complete-AssaultPowers
        Complete-AssaultPowers -Final
        if(($messages -join ',') -cne 'order 16 4 2 9' -or $powerClicks.Count -ne 4 -or $battle.powers){throw "Wrong evidence: $messages"}
        $expired=[PracticeHud+AbilityReadback]::new()
        Draw-PowerCard 240 $false $true
        $expired.SentAt($report.snapshot,240,56,$t)
        Draw-PowerCard 240 $true $true
        foreach($n in -1,1,7,19,20){$expired.Observe($report.snapshot,($t+$n*$gap))}
        if($expired.Pending -or $expired.Dimmed){throw 'Combined stale or widely separated readings'}
    }
    # Each successful drop moves the hero follow point, not the troop line.
    # The last alternate is outside both spreads even after several drops.
    $report=@{snapshot=$px}
    $row=@(@(240,190),@(275,190),@(310,190),@(345,190),@(380,190),@(420,190))
    foreach($style in 1,2){
        $battle=@{opening=@{row=$row};experimental=$style;probe=0;land=$null}
        $line=@{}
        $hits=foreach($i in 0..7){
            $hit=Get-AssaultEntry $line $true
            $battle.follow=$hit; $battle.land=$row[$hit]
            $hit
        }
        $want=if($style -eq 1){'01234012'}else{'01201201'}
        if(($hits -join '') -cne $want -or (Get-AssaultEntry @{} $false) -ne $hits[-1]){
            throw 'Skipped a nearby entry, drifted to the alternate or lost hero cover'
        }
        $battle.land=$null; $battle.probe=5
        if((Get-AssaultEntry $line $true) -ne 5 -or $null -ne $line.origin){throw 'Stale line after a failed landing'}
        $battle.probe=0
        foreach($slope in -1,1){
            # A newly exposed diagonal outside the point vetoes that
            # site on this frame. Once it clears it can be used again.
            foreach($gap in 0,6,7){
                foreach($dx in -12..12){
                    if($dx -ge -3 -and $dx -lt $gap-3){continue}
                    $y=190+$slope*26+[int][Math]::Truncate($slope*$dx*3/4)
                    $px[4*(960*$y+240+$dx)+2]=206
                }
                $battle.probe=0
                if((Get-AssaultEntry $line $true) -ne [int]($gap -le 6)){throw "Wrong boundary vote with $gap columns missing"}
                [Array]::Clear($px,0,$px.Length)
            }
            $battle.probe=0
            if((Get-AssaultEntry $line $true) -ne 0){throw 'Temporary ridge became a permanent miss'}
        }
        foreach($i in 0..5){Reject-AssaultEntry $i $line}
        if((Get-AssaultEntry $line $true) -ne -1){throw 'An exhausted line wrapped into rejected space'}
    }
    $model=0,30,0,20,1
    $motion=900,0,0,800,0
    if((Select-AssaultSector $model $motion 2) -ne 1 -or
       (Select-AssaultSector $model $motion 3) -ne 3){throw 'Visual mode did not change area ranking'}
    $rgb=New-Object byte[] 276484
    $pt=4*(960*152+252)
    $px[$pt]=19;$px[$pt+2]=72
    [PracticeHud]::Pair($rgb,0,$px,$px,300,200)
    if([Text.Encoding]::ASCII.GetString($rgb,0,4) -cne 'VSC1' -or
       $rgb[4] -ne 72 -or $rgb[27654] -ne 19){throw 'Sector packet was not RGB'}
    $px[$pt]=$px[$pt+2]=0
    $report=@{snapshot=$px}
    $phase=@{}
    function Emit($line){$events.Add($line)}
    function Observe-VillageDamage {}
    function Receive-AssaultFrame($delay){return $calls.Count -lt $cutoffAt}
    function Send-PrivateChoice($x,$y,$card){
        if($card -and ($y -lt 464 -or $y -ge 528)){throw 'Outside hand'}
        if(!$card -and ($x -lt 192 -or $x -gt 768 -or $y -lt 54 -or $y -gt 426)){throw 'Outside field'}
        $calls.Add([int]$x)
    }
    function Read-Survey($step){
        if($step -eq 27){
            return @{activity=@(25,10,5,4,0);aim=@(@(243,214),@(310,270),@(366,287),@(398,304),@(424,306))}
        }
        if($step -ne 23+$mode){throw 'Wrong opening'}
        $n=if($shortHand){14}else{15}
        $cards=1..$n|ForEach-Object {,@(($_*60-20),57)}
        return @{cards=$cards;wide=$true;visible=$liveHand;row=@(@(241,192),@(317,134));map=0..15
                 aim=@(@(243,214),@(310,270),@(366,287),@(398,304),@(424,306));edge=1;us=824;routes=7}
    }
    $liveHand=@()
    $shortHand=$false
    foreach($cutoffAt in 70,12){
        $mode=if($cutoffAt -eq 70){1}else{2}
        $calls=New-Object 'Collections.Generic.List[int]'
        $events=New-Object 'Collections.Generic.List[string]'
        $battle=@{experimental=$mode;engine=0;stock=0;sent=0;zoom=0}
        Send-Assault
        $orders=@($events|Where-Object {$_ -like 'order *'})
        if($null -ne $battle.follow){throw 'A blank badge changed the next landing'}
        if($events[0] -cne "assault $mode 2 8 824 1" -or $orders[0] -cne 'order 1 8 0' -or
           $events -cnotcontains 'estimate 1 0' -or $orders[1] -cne 'order 2 1 0' -or
           $calls[0] -ne 160 -or $calls[1] -eq $calls[2] -or $calls[9] -ne 280 -or $calls[11] -ne 460){
            throw 'Lost main wave, siege or support hero priority'
        }
        if($cutoffAt -eq 70){
            if($events -cnotcontains 'hand 4 6 0 32767' -or $orders.Count -ne 16 -or $battle.sent -ne 37 -or $orders -cnotcontains 'order 16 4 0' -or
                $orders[-1] -cne 'order 15 2 0' -or ($orders -cnotmatch ' 0$') -or
                ($orders[0..8] -notmatch '^order [1-9] ') -or $events -cnotcontains 'sectors 0 0 1'){
                throw 'Expected all troops and heroes before the six spells'
            }
        }elseif(!$battle.ended -or $calls.Count -ne 12 -or $orders.Count -ne 2){
            throw 'Orders continued after losing the field'
        }
    }
    # Read the same 15 slots after hero abilities dim their portraits.
    # A lit troop remains, a spell changes between frames, and the five
    # earlier bar sightings survive. The check must never touch input.
    $battle.lit=$true
    $battle.bars=496
    $calls.Clear();$events.Clear()
    function Receive-AssaultFrame($delay){
        foreach($y in 490..518){
            foreach($x in 30..49){$px[4*(960*$y+$x)]=255}
            if($delay -eq 100){foreach($x in 870..889){$px[4*(960*$y+$x)]=255}}
        }
        return $true
    }
    Read-AssaultHand 4
    if($calls.Count -or ($events -join ',') -cne 'hand 4 6 16382 16384'){throw "Unstable hand ($events)"}
    [Array]::Clear($px,0,$px.Length)
    function Receive-AssaultFrame($delay){return $calls.Count -lt $cutoffAt}
    # A centered 14-card wide bar has five spells. No sixth card or
    # clipped reinforcement may be inferred from its previous layout.
    $shortHand=$true
    $battle=@{experimental=$mode;engine=0;stock=0;sent=0;zoom=0}
    $cutoffAt=70
    $events.Clear()
    Send-Assault
    $spells=@($events|Where-Object {$_ -match '^order 1[0-5] '})
    if(($spells -join ',') -cne 'order 14 1 0,order 12 1 0,order 11 1 0,order 10 3 0,order 13 1 0' -or
       $events -cnotcontains 'hand 4 5 0 16383' -or $calls -contains 880 -or $calls -contains 953){
        throw "Expected five available spells ($spells)"
    }
    $shortHand=$false
    # The current strip wins over the previous stock and the nominal layout.
    # An unlabelled portrait gets a turn, an exhausted neighbor does not.
    foreach($mode in 1,2){
        $calls.Clear();$events.Clear()
        $liveHand=@(@(169,54),@(229,54),@(297,55),@(364,55))
        foreach($cx in 169,297,364){
            foreach($y in 490..518){foreach($x in ($cx-10)..($cx+10)){$px[4*(960*$y+$x)]=255}}
        }
        $battle=@{experimental=$mode;engine=0;stock=17;sent=0;zoom=0}
        Send-Assault
        if($events -cnotcontains 'estimate 2 4' -or
           (@($events|Where-Object {$_ -like 'order *'}) -join ',') -cne 'order 19 1 0,order 21 1 0,order 22 1 0' -or
           $calls.Count -ne 6 -or ($calls[0,2,4] -join ',') -cne '169,297,364' -or
           @($calls[1,3,5]|Where-Object {$_ -notin 241,317}).Count){throw "Unexpected live hand $calls ($events)"}
        [Array]::Clear($px,0,$px.Length)
    }
    # A border may appear only after choosing the first card. Rebuild
    # the row before the first drop, without reselecting or replaying.
    & {
        . ([scriptblock]::Create($dispatch.Replace('[PracticeHud]::CardSignal($report.snapshot,$x,$w)','1')))
        $survey=${function:Read-Survey}
        function Read-Survey($step){
            $view=& $survey $step
            if($calls.Count){
                if($calls.Count -ne 1 -or $battle.reread){throw 'Repeated a committed opening'}
                $battle.reread=1
                $view.row=,@(411,166);$view.us=981
            }
            return $view
        }
        function Test-AssaultEntryBlocked($point){return $calls.Count -and $point[0] -ne 411}
        $cutoffAt=2
        foreach($fixed in $false,$true){
            $calls.Clear();$events.Clear()
            if($fixed){$liveHand=@()}
            $battle=@{experimental=$mode;engine=0;stock=0;sent=0;zoom=0}
            Send-Assault
            $expected=if($fixed){'160,411'}else{'169,411'}
            if(($calls -join ',') -cne $expected -or $battle.sent -ne 1 -or $battle.blocked -or
               (@($events -clike 'assault *') -join ',') -cnotmatch '^assault 2 1 (4|8) 981 1'){
               throw "Late boundary stopped the first card or reported stale entries ($calls / $events)"
            }
        }
    }
    # First landing misses once. Re-read all visible slots twice and
    # retry only the positive remainder, never the active health bar.
    & {
        $calls.Clear();$events.Clear()
        $cutoffAt=70
        $liveHand=@(@(169,54),@(229,54),@(297,55),@(364,55))
        $state=@{left=3;attempts=0}
        $measured=$dispatch.Replace('$env:REFLEX_GAME_X_OPENINGS',"'1'").
            Replace('[PracticeHud]::CardStock($report.snapshot,$x,534,$w)','(Quantity $x)').
            Replace('[PracticeHud]::CardStock($report.snapshot,$cell[0],534,$cell[1])','(Quantity $cell[0])').
            Replace('[PracticeHud]::CardSignal($report.snapshot,$x,$w)','(Signal $x)').
            Replace('[PracticeHud]::CardSignal($report.snapshot,$cell[0],$cell[1])','(Signal $cell[0])').
            Replace('[PracticeHud]::CardSignal($report.snapshot,$c[0],$c[1])','(Signal $c[0])')
        function Quantity([int]$x) { if($x -eq 169){return $state.left};return -1 }
        function Signal([int]$x) { if($x -eq 169){return [int]($state.left -gt 0)};if($x -eq 297){return 2};return 0 }
        function Send-PrivateChoice($x,$y,$card){
            if($card -and $x -ne 169){throw 'Retried a spent or active card'}
            if(!$card){
                if($x -notin 241,317){throw 'Used a point outside the measured entries'}
                $state.attempts++
                if($state.attempts -gt 1){$state.left--}
            }
            $calls.Add([int]$x)
        }
        . ([scriptblock]::Create($measured))
        $battle=@{experimental=$mode;engine=0;stock=17;sent=0;zoom=0}
        Send-Assault
        if($events[0] -cne "assault $mode 2 4 824 1 7" -or $state.left -ne 0 -or $state.attempts -ne 4 -or
           ($calls -join ',') -cne '169,241,317,317,169,317' -or
           $events -cnotcontains 'order 19 3 2' -or $events -cnotcontains 'order 17 1 1' -or
           $events -cnotcontains 'pocket 1 0 0'){throw "Unfamiliar hand did not clear its remainder: $events"}
        # Later noise must not turn a single unidentified portrait into
        # a stack, even if a number appears after the first selection.
        $calls.Clear();$events.Clear()
        $state=@{left=3;attempts=0}
        function Quantity([int]$x) { if($x -eq 169 -and $state.attempts){return 3};return -1 }
        $battle=@{experimental=$mode;engine=0;stock=17;sent=0;zoom=0}
        Send-Assault
        if($state.attempts -ne 1 -or @($events | Where-Object {$_ -like 'order 17 *'}).Count){
            throw 'Retried a card without an initial stack count'
        }

        # A campaign field with a single measured card must not visit
        # any of the fifteen positions in the fallback template.
        $calls.Clear();$events.Clear()
        $liveHand=,@(169,54)
        $state=@{left=20;attempts=0}
        function Quantity([int]$x) {
            if($x -ne 169){throw 'Read stock at a template position'}
            return $state.left
        }
        function Send-PrivateChoice($x,$y,$card){
            if($card -and $x -ne 169){throw 'Selected a template card'}
            if(!$card){
                if($x -notin 241,317){throw 'Left the measured boundary'}
                $state.left--
                $state.attempts++
            }
            $calls.Add([int]$x)
        }
        $battle=@{experimental=$mode;engine=0;stock=17;sent=0;zoom=0}
        Send-Assault
        if($events[0] -cne "assault $mode 2 1 824 1 7" -or $events -cnotcontains 'estimate 2 1' -or
           $state.left -ne 0 -or $state.attempts -ne 20 -or $calls.Count -ne 21 -or
           @($events | Where-Object {$_ -like 'order *'}).Count -ne 1){
            throw "Single campaign stack was not isolated: $events"
        }
    }
    # A previously unknown hand can reveal its formation in combat. Use
    # the real colour/bar reader and an inert transport with numeric stock.
    & {
        $scriptText=$dispatch.Replace('$env:REFLEX_GAME_X_FRONT',"'1'").
            Replace('$env:REFLEX_GAME_X_OPENINGS',"'1'")
        foreach($var in '$x,534,$w','$cell[0],534,$cell[1]','$card[0],534,$card[1]','$c[0],534,$c[1]'){
            $scriptText=$scriptText.Replace('[PracticeHud]::CardStock($report.snapshot,'+$var+')',
                ('(Stock '+$var.Split(',')[0]+')'))
        }
        . ([scriptblock]::Create($scriptText))
        $liveHand=@(0..12|ForEach-Object {,@((100+60*$_),56)})
        $mode=1
        $cutoffAt=70
        function Stock($x){$state.count[[int](($x-100)/60)]}
        function Paint([int]$k,[bool]$lit,[bool]$bar){
            $x=$liveHand[$k][0]
            foreach($y in 490..518){
                foreach($u in ($x-13)..($x+13)){$px[4*(960*$y+$u)]=255*[int]$lit}
            }
            foreach($u in ($x-14)..($x+14)){$px[4*(960*452+$u)+1]=220*[int]$bar}
        }
        function Read-Survey($step){
            if($step -eq 24){
                return @{cards=@();visible=$liveHand;wide=$true;row=@(@(241,192),@(317,134));map=0..15
                    aim=1..5;edge=0;us=824;routes=7}
            }
            if($step -notin 27,28){throw 'Unknown follow point'}
            $state.scans++
            return @{activity=@(25,10,5,4,0);aim=@(@((400+$state.scans),220),@(480,240),@(560,260),@(622,290),@(670,310))}
        }
        function Receive-AssaultFrame($delay){
            if($delay -eq 350){$state.waits++}
            if($delay -eq 100 -and $state.miss){Paint 6 $true $false}
            return $true
        }
        function Observe-VillageDamage {if($state.progress){$battle.damage+=2}}
        function Send-PrivateChoice($x,$y,$card){
            $calls.Add([int]$x)
            if($card){
                $state.slot=[int](($x-100)/60)
                if($state.active[$state.slot]){$state.abilities+=$state.slot}
                return
            }
            $k=$state.slot
            if($k -lt 8 -or $state.miss){
                if($x -notin 241,317){throw 'Used a spell point without proof'}
            }elseif($x -lt 400){throw 'A spell went to the troop boundary'}
            if($k -in 3..7){
                if($state.active[$k]){throw 'Deployed an actor twice'}
                $state.active[$k]=$true
                Paint $k $true $true
            }else{
                $state.count[$k]--
                Paint $k ($state.count[$k] -gt 0) $false
            }
        }
        foreach($sample in 0,1,2){
            $events.Clear();$calls.Clear()
            $state=@{count=@(2,6,8,-1,-1,-1,-1,-1,3,1,1,1,1);scans=0;waits=0;abilities=@();active=@{}
                     progress=$sample -eq 1;miss=$sample -eq 2}
            foreach($k in 0..12){Paint $k $true $false}
            $battle=@{experimental=1;engine=0;stock=0;sent=0;zoom=0;damage=0}
            Send-Assault
            if($calls.Count -gt 70 -or ($state.count -contains 1)){throw 'Skipped a slot or exceeded tap budget'}
            if($state.miss){
                if($state.scans -or $state.abilities.Count -or $events -cnotcontains 'order 31 1 1'){
                    throw 'One frame of green bars was treated as a formation'
                }
            }elseif($state.scans -ne 7 -or $state.waits -ne $(if($state.progress){18}else{54}) -or
                ($state.abilities -join ',') -cne '6,5,4,7' -or
                $events -cnotcontains 'sectors 0 0 1 3' -or $events -cnotcontains 'hand 3 5 8191 0' -or
                $events -cnotcontains 'order 16 4 0' -or $events -cnotcontains 'order 10 3 3'){
                throw "Measured support failed: $($state.scans) scans, $($state.waits) waits, $events"
            }
        }
        [Array]::Clear($px,0,$px.Length)
    }
    $liveHand=@()
    # A resumed field with exactly two leftover troops. The retry uses
    # another confirmed entry and never sends an extra hero or spell.
    $again=$dispatch.Replace('[PracticeHud]::CardSignal($report.snapshot,$cell[0],$cell[1])','[int]($stockLeft -gt 0)').
        Replace('[PracticeHud]::CardStock($report.snapshot,$cell[0],534,$cell[1])','$stockLeft').
        Replace('[PracticeHud]::CardSignal($report.snapshot,$x,$w)','[int]($stockLeft -gt 0)').
        Replace('[PracticeHud]::CardStock($report.snapshot,$x,534,$w)','$stockLeft')
    $state=@{left=2}
    $cutoffAt=70
    $calls.Clear();$events.Clear()
    $battle=@{opening=(Read-Survey (23+$mode));experimental=1;follow=0;land=@(241,192);lit=$true
        spellBudget=21;sent=8;probe=0;start=@(1,1,1);deployed=@{}}
    function Send-PrivateChoice($x,$y,$card){
        if(!$card){
            if($x -notin 241,317){throw 'Unchecked offset'}
            $state.left--
        }
        $calls.Add([int]$x)
    }
    . ([scriptblock]::Create($again.Replace('$stockLeft','$state.left')))
    $queue=,@(1,2,8)
    Send-AssaultPocket $queue
    if(($calls -join ',') -cne '160,317,317' -or ($events -join ',') -cne 'order 17 2 2,pocket 2 0 0'){
        throw "Unspent stack retry failed ($calls / $events)"
    }
    $calls.Clear()
    Send-AssaultPocket $queue
    if($calls.Count){throw 'Retried an empty stack'}
    # The initial x2 may be unreadable. A later x1 in a leading troop
    # slot can still be used once. Never infer a stack or an actor tap.
    $events.Clear()
    $state.left=2
    Send-AssaultPocket (,@(19,0,0))
    $state.left=1
    Send-AssaultPocket (,@(23,4,0))
    if($calls.Count){throw 'Guessed a count or retried a support slot'}
    $events.Clear()
    Send-AssaultPocket (,@(19,0,0))
    if($calls.Count -ne 2 -or $state.left -ne 0 -or ($events -join ',') -cne 'order 17 1 1,pocket 1 0 0'){
        throw "Missed a verified last troop after an unreadable opening ($calls / $events)"
    }
    # Do not mistake the adjacent card's selection border for a wing spell.
    for($y=456;$y -lt 527;$y++){
        foreach($x in (@(940)+(946..959))){
            $i=4*(960*$y+$x)
            if($x -eq 940){$px[$i]=$px[$i+1]=$px[$i+2]=240}
            elseif($y -lt 465){$px[$i+2]=231;$px[$i+1]=163}
            else{$px[$i]=136;$px[$i+1]=28;$px[$i+2]=73}
        }
    }
    if([PracticeHud]::RightSpell($px) -ne 1){throw 'Neighbor was marked selected'}
    for($y=456;$y -lt 527;$y++){$i=4*(960*$y+943);$px[$i]=$px[$i+1]=$px[$i+2]=238}
    if([PracticeHud]::RightSpell($px) -ne 2){throw 'Missing wing selection'}
    [Array]::Clear($px,0,$px.Length)
    if([PracticeHud]::RightSpell($px) -ne 0){throw 'Empty hand showed a reinforcement'}
}
# A retry must identify the entire menu on one grid. A label on a
# different pass or a ranked action on the left cannot fill a gap.
& {
    $startup=[byte[]]::new(4*960*540)
    $startup[2]=255
    if([RegionReader]::Painted($startup,960,540)){throw 'Blank client locked the initial viewport'}
    $startup[4*(270*960+480)+1]=110
    if(![RegionReader]::Painted($startup,960,540)){throw 'First painted guest frame lost'}
    foreach($d in -5..5){
        foreach($offset in @($d,(-$d))){
            $at=4*(960*(75+$d)+880+$offset)
            $px[$at]=$px[$at+1]=$px[$at+2]=185
        }
    }
    if(![RegionReader]::ArmyCloseCross($px)){throw 'Faint diagonal close icon missed'}
    foreach($d in 2..5){[Array]::Clear($px,4*(960*(75+$d)+880+$d),4)}
    if([RegionReader]::ArmyCloseCross($px)){throw 'A partial cross passed'}
    $strict=[RegionReader]::Colors($px,865,59,31,31)
    $soft=[RegionReader]::Colors($px,865,59,31,31,$true)
    if($strict[2] -ne 0 -or $soft[2] -ne 17 -or $soft[6] -ne 0){throw 'Caption changed an unrelated colour gate'}
    [Array]::Clear($px,0,$px.Length)
    . ([scriptblock]::Create((Section 'function Match-Anchor' 'function Start-FieldCapture')))
    $menu = (Section 'function Read-OrdinaryBattle' 'function Wait-ArmyFrame').Replace(
        '[RegionReader]::Colors($px,35,351,170,54,$true)', '@(6000,0,$inkCount)').Replace(
        '[RegionReader]::NeutralSurface($px,266,351,170,54)', '$muted')
    $army = (Section 'function Read-ArmyPanel(' 'function Resolve-HomeBar').Replace(
        '[RegionReader]::Colors($px,865,59,31,31)', '@(0,0,120,0,0,200,600)').Replace(
        '[RegionReader]::Colors($px,724,428,174,55,!$Editor)', '@(0,0,300,0,2500,0)')
    . ([scriptblock]::Create($menu))
    . ([scriptblock]::Create($army))
    $report=@{snapshot=$px;SourceWidth=640;SourceHeight=360}
    function Word($name,$cx,$cy) {
        [pscustomobject]@{label=$name;x=$cx-5;y=$cy-4;width=10;height=8}
    }
    & {
        function Read-LocalRegion($pixels,$x,$y,$w,$h,$scale,$cut,$gw,$gh,[switch]$Smooth) {
            if ($scale -ne 3 -or $Smooth) { throw 'Unexpected change of text grid' }
            if ($y -eq 52) { Word my 200 79; Word army 238 78 }
            if ($y -eq 48) { Word saved 452 78; Word recipes 502 78 }
            if ($y -eq 428 -and $cut -eq 202) { Word $caption 824 457 }
        }
        $caption='attack'
        if (!(Test-ArmyText $px $false $false 3 960 540)) { throw 'Missed a bright Attack label' }
        $caption='battle'
        if (Test-ArmyText $px $false $true 3 960 540) { throw 'Accepted grey Battle as Attack' }
    }
    & {
        $bar=(Section 'function Resolve-HomeBar(' 'function Observe-Menu').Replace(
            '[RegionReader]::Colors($px,8,445,93,91)', '@(2200,0,110)').Replace(
            '[RegionReader]::Colors($px,859,444,93,92)', '@(2100,0,95)')
        . ([scriptblock]::Create($bar))
        . ([scriptblock]::Create((Section 'function Label-Center(' '$refAttack=Label-Center')))
        function Read-LocalRegion($pixels,$x,$y,$w,$h,$scale,$cut,$gw,$gh) {
            $report.reads++
            if($cut -ne $expectedInk){return}
            if($y -ne 502 -or $h -ne 32 -or $scale -ne 4 -or $gw -ne $width -or $gh -ne $height){throw 'Wrong home caption grid'}
            if($x -eq 13 -and $side -ne 'right'){Word battle 53 518}
            if($x -eq 866 -and $side -ne 'left'){Word build 905 517}
        }
        foreach($size in @(@(480,270,[RegionReader]::SmallInk,6),@(960,540,[RegionReader]::LinearInk,4))){
            $width,$height,$expectedInk,$limit=$size
            foreach($side in 'both','left','right'){
                $report=@{SourceWidth=$width;SourceHeight=$height;reads=0}
                if([bool](Resolve-HomeBar $px) -ne ($side -eq 'both') -or $report.reads -gt $limit){
                    throw "Home pair or read budget changed at $width ($side)"
                }
            }
        }
    }
    $nativeOnly=$false; $inkCount=500; $compactCase=''; $price=''; $smallGuest=$false; $faint=''
    function Read-LocalRegion($pixels,$x,$y,$w,$h,$scale,$cut,$gw,$gh,[switch]$Smooth) {
        if ($faint) {
            if ($scale -ne 4) { return }
            if ($y -eq 52) {
                if ($cut -eq [RegionReader]::WhiteInk) { Word my 200 79 }
                elseif ($cut -eq [RegionReader]::TitleCut($pixels)) {
                    if ($faint -ne 'split') { Word my 200 79 }
                    Word army 238 78
                }
            }
            if ($y -eq 48) { Word saved 452 78; Word recipes 502 78 }
            if ($y -eq 428 -and $faint -ne 'no-action') { Word attack 824 457 }
            return
        }
        if ($price) {
            if ($cut -ne [RegionReader]::LinearInk -or $scale -ne 4) { return }
            if ($w -eq 430) {
                Word battle 122 332; Word ranked 307 332; Word battle 392 332
                Word match 143 366
            } elseif ($x -eq 44 -and $w -eq 148 -and $h -eq 76) {
                Word find 91 366
                if ($price -ne 'partial') { Word match 143 366 }
                if ($price -eq 'conflict') { Word ranked 67 332 }
            }
            return
        }
        if ($compactCase) {
            if ($gw -eq 480) {
                if ($gh -ne 270 -or $scale -ne 4 -or $cut -ne $tinyCut) { throw 'Wrong small caption pass' }
            } elseif ($gw -ne 752 -or $gh -ne 423 -or $cut -ne [RegionReader]::WhiteInk -or $scale -ne 2) {
                throw 'Expected a single native caption pass'
            }
            if ($compactCase -ne 'no-heading') { Word battle 122 332 }
            if ($compactCase -eq 'ranked-left') { Word ranked 65 332 }
            if ($compactCase -ne 'no-find') { Word find 95 366 }
            if ($compactCase -eq 'duplicate') { Word find 94 366 }
            if ($compactCase -eq 'other-row') { Word match 143 373 }
            elseif ($compactCase -ne 'no-match') { Word match 143 366 }
            Word ranked 307 332; Word battle 392 332
            if ($compactCase -eq 'two-actions') { Word find 319 370; Word match 370 370 }
            return
        }
        if ($nativeOnly) {
            if ($smallGuest -and $y -eq 428) {
                if ($gw -eq 640 -and $gh -eq 360 -and $scale -eq 3 -and $cut -eq 182 -and !$missing) {
                    Word attack 824 457
                }
                return
            }
            if ($cut -ne [RegionReader]::LinearInk) { return }
            if ($gw -ne $report.SourceWidth -or $gh -ne $report.SourceHeight -or $scale -ne 3 -or $Smooth) { throw 'Wrong native ink grid' }
            if ($y -eq 302) {
                if ($conflict) { Word ranked 90 332 }
                Word battle 122 332; Word find 86 366
                if ($w -eq 430) { Word ranked 307 332; Word battle 392 332 }
            }
            if ($y -eq 52) { Word my 200 79; Word army 238 78 }
            if ($y -eq 48) { Word saved 452 78; Word recipes 502 78 }
            if ($y -eq 428 -and !$missing) { Word attack 824 457 }
            return
        }
        if ($Smooth -and $softOnly) {
            if ($gw -ne 960 -or $gh -ne 540 -or $scale -ne 4) { throw 'Wrong smoothed crop' }
            if ($y -eq 52) { Word my 200 79; Word army 238 78 }
            if ($y -eq 48 -and $cut -eq 169) { Word saved 452 78; Word recipes 502 78 }
            if ($y -eq 428 -and !$missing) { Word attack 824 457 }
            return
        }
        if ($gw -eq 960) {
            if ($capped) {
                if ($gh -ne 540 -or $Smooth) { throw 'Reprojected capped menu' }
                if ($cut -eq [RegionReader]::WhiteInk) {
                    if ($y -eq 302 -and $scale -eq 4) {
                        Word battle 122 332; Word find 86 366
                        if ($w -eq 430) { Word ranked 307 332 }
                    }
                    if ($x -eq 346 -and $y -eq 306 -and !$missing) { Word battle 392 332 }
                    if ($y -eq 48) { Word saved 452 78; Word recipes 502 78 }
                    if ($y -eq 428) { Word attack 824 457 }
                }
                if ($y -eq 52 -and $scale -eq 3 -and $cut -eq 145) {
                    Word my 200 79; Word army 238 78
                }
                return
            }
            if ($fine -and $scale -eq 2 -and !$Smooth) {
                if ($y -eq 52 -and $cut -eq [RegionReader]::WhiteInk) { Word my 200 79; Word army 238 78 }
                if ($y -eq 48 -and $cut -eq [RegionReader]::WhiteInk) { Word saved 452 78; Word recipes 502 78 }
                if ($y -eq 428 -and $cut -eq 192 -and !$missing) { Word attack 824 457 }
                return
            }
            if ($large -and $scale -eq 4) {
                if ($gh -ne 540 -or $Smooth) { throw 'Larger source was projected twice' }
                if ($y -eq 302 -and $cut -eq 220) {
                    if ($conflict) { Word ranked 90 332 }
                    Word battle 122 332; Word find 86 366
                    if ($w -eq 430) { Word ranked 307 332; Word battle 392 332 }
                    if ($right) { Word find 323 370 }
                    if ($right -eq 2) { Word match 372 370 }
                }
                if ($y -eq 52) { Word my 200 79; Word army 238 78 }
                if ($y -eq 48 -and $cut -eq [RegionReader]::WhiteInk) { Word saved 452 78; Word recipes 502 78 }
                if ($y -eq 428 -and !$missing) { Word attack 824 457 }
                return
            }
            if ($conflict) { Word ranked 90 332 }
            if ($y -eq 302) { Word find 86 366 }
            if ($y -eq 428) { Word attack 824 457 }
            return
        }
        if ($gw -ne 640 -or $gh -ne 360 -or $scale -notin 3,4) { throw 'Wrong caption grid' }
        if ($y -eq 302) {
            if ($brightOnly -and $cut -lt 200) { return }
            if ($conflict) { Word ranked 90 332 }
            Word battle 122 332
            if (!$missing) { Word find 86 366 }
            if ($w -eq 430) { Word ranked 307 332; Word battle 392 332 }
        }
        if ($y -eq 52) { Word my 200 79; Word army 238 78 }
        if ($y -eq 48 -and $cut -eq $tabCut) { Word saved 452 78; Word recipes 502 78 }
        if ($y -eq 428 -and !$missing) { Word attack 824 457 }
    }
    $large=$false; $missing=$false; $conflict=$false; $muted=6000; $tabCut=0; $brightOnly=$false; $fine=$false; $capped=$false
    if (!(Read-OrdinaryBattle) -or !(Read-ArmyPanel $px -AnyArmy)) { throw 'Compact panel missed' }
    $brightOnly=$true
    if ((Read-OrdinaryBattle) -or !(Read-OrdinaryBattle $true)) { throw 'Pale panel retry' }
    $brightOnly=$false
    if (Read-ArmyPanel $px) { throw 'Missing adjacent tab accepted' }
    $tabCut=135
    if (!(Read-ArmyPanel $px)) { throw 'Faint adjacent tab missed' }
    $missing=$true
    if ((Read-OrdinaryBattle) -or (Read-ArmyPanel $px -AnyArmy)) { throw 'Mixed passes' }
    $softOnly=$true; $tabCut=0
    if (Read-ArmyPanel $px) { throw 'Missing smoothed action accepted' }
    $missing=$false
    if (!(Read-ArmyPanel $px)) { throw 'Smoothed panel missed' }
    $softOnly=$false
    $missing=$false; $conflict=$true
    if ((Read-OrdinaryBattle) -or (Read-OrdinaryBattle $true)) { throw 'Ranked label ignored on retry' }
    $conflict=$false; $muted=0
    if (Read-OrdinaryBattle) { throw 'Unconfirmed tournament state' }
    $large=$true; $muted=6000; $right=0
    foreach($width in 961,1323,1920) {
        $report.SourceWidth=$width; $report.SourceHeight=[int]($width*9/16)
        if ((Read-OrdinaryBattle) -or !(Read-OrdinaryBattle $true) -or !(Read-ArmyPanel $px)) {
            throw "Large window lost its caption retries at $width"
        }
        $conflict=$true; $missing=$true
        if ((Read-OrdinaryBattle $true) -or (Read-ArmyPanel $px)) { throw 'Mixed or ranked large menu' }
        $conflict=$false; $missing=$false
    }
    $muted=0; $right=1
    if (Read-OrdinaryBattle $true) { throw 'Offset right Find without Match' }
    $right=2
    if (!(Read-OrdinaryBattle $true)) { throw 'Narrow right-hand words lost the left Battle card' }
    $conflict=$true
    if (Read-OrdinaryBattle $true) { throw 'Right-hand caption hid a ranked left card' }
    $fine=$true; $large=$false; $conflict=$false
    if (!(Read-ArmyPanel $px)) { throw 'Small type did not recover at 2x' }
    $missing=$true
    if (Read-ArmyPanel $px) { throw 'Small type borrowed a different action' }
    $fine=$false; $capped=$true; $muted=6000
    foreach($size in @(@(1323,744),@(1600,900))) {
        $report.SourceWidth=960
        $report.SourceHeight=[math]::Floor(960*$size[1]/$size[0])
        $missing=$false
        if (!(Read-OrdinaryBattle) -or !(Read-ArmyPanel $px)) { throw 'Lost a capped caption' }
        $missing=$true
        if (Read-OrdinaryBattle) { throw 'Accepted a missing right-side heading' }
    }
    $faint='title'
    if (!(Read-ArmyPanel $px)) { throw 'Faint title missed on a reduced client' }
    foreach($faint in 'split','no-action'){
        if (Read-ArmyPanel $px -AnyArmy) { throw 'Borrowed a title word or accepted a missing action' }
    }
    $faint=''
    $nativeOnly=$true; $missing=$false
    $report.SourceWidth=768; $report.SourceHeight=432
    if (!(Read-OrdinaryBattle $true) -or !(Read-ArmyPanel $px)) { throw 'Missed interpolated words' }
    $conflict=$true; $missing=$true
    if ((Read-OrdinaryBattle $true) -or (Read-ArmyPanel $px)) { throw 'Interpolated a different menu' }
    $smallGuest=$true; $report.SourceWidth=640; $report.SourceHeight=360
    if (Read-ArmyPanel $px) { throw 'Missing compact attack action' }
    $missing=$false
    if (!(Read-ArmyPanel $px)) { throw 'Lost a small action inside a large client' }
    $report.SourceWidth=752; $report.SourceHeight=423
    $inkCount=284; $muted=6000; $compactCase='one-action'
    if (!(Read-OrdinaryBattle)) { throw 'Lost a narrow complete label' }
    foreach ($compactCase in 'no-heading','no-find','no-match','duplicate','other-row','ranked-left') {
        if (Read-OrdinaryBattle) { throw "Accepted an incomplete or conflicting label $compactCase" }
    }
    $muted=0; $compactCase='one-action'
    if (Read-OrdinaryBattle) { throw 'Unidentified other card' }
    $compactCase='two-actions'
    if (!(Read-OrdinaryBattle)) { throw 'Lost the ordinary half of two full labels' }
    $report.SourceWidth=480; $report.SourceHeight=270
    foreach($bright in $false,$true) {
        $tinyCut=if($bright){[RegionReader]::LinearInk}else{[RegionReader]::SmallInk}
        $compactCase='two-actions'
        if (!(Read-OrdinaryBattle $bright)) { throw 'Small menu pair lost' }
        foreach($compactCase in 'ranked-left','no-match','other-row') {
            if (Read-OrdinaryBattle $bright) { throw 'Small menu needs both words on the ordinary card' }
        }
    }
    $inkCount=150
    if (Read-OrdinaryBattle) { throw 'Action surface missing' }
    $report.SourceWidth=960; $report.SourceHeight=540; $inkCount=450; $muted=6000
    $price='visible'
    if (!(Read-OrdinaryBattle)) { throw 'Price obstructed the action caption' }
    foreach ($price in 'partial','conflict') {
        if (Read-OrdinaryBattle) { throw 'Accepted a mismatched price-free caption' }
    }
}

# Retry the loot label only on the active tab, retaining its original anchor.
& {
    . ([scriptblock]::Create((Section 'function Match-Anchor' 'function New-Observation')))
    $tab = (Section 'function Read-CampaignTab' 'function Test-CampaignChoice').Replace(
        '[RegionReader]::Colors($px,174,49,133,5)', '$tabColor')
    . ([scriptblock]::Create($tab))
    $tabColor = @(0,622)
    $cuts = New-Object 'System.Collections.Generic.List[int]'
    function Read-LocalRegion($pixels,$x,$y,$w,$h,$scale,$cut) {
        if ($y -eq 12) { return [pscustomobject]@{label='single';x=204;y=30;width=43;height=12} }
        $cuts.Add($cut)
        if ($cut -eq $legible) {
            [pscustomobject]@{label='available';x=$left;y=440;width=50;height=9}
        }
    }
    $left=197; $legible=180
    if ((Read-CampaignTab $px) -ne 2 -or ($cuts -join ',') -cne '192,180') { throw 'Faint footer missed' }
    $cuts.Clear(); $legible=192
    if ((Read-CampaignTab $px) -ne 2 -or ($cuts -join ',') -cne '192') { throw 'Clear footer read twice' }
    $left=160; $legible=180
    if ((Read-CampaignTab $px) -ne 0) { throw 'Misplaced footer accepted' }
    $left=197; $tabColor=@(0,0); $cuts.Clear()
    if ((Read-CampaignTab $px) -ne 0 -or $cuts.Count) { throw 'Loot label checked on inactive tab' }
}
# Bright dots and plain orange controls are not campaign nodes. The
# overlay must contain a complete dark/white double ring at map scale.
& {
    . ([scriptblock]::Create((Section 'function Test-CampaignChoice' 'function Read-CampaignButton')))
    foreach($rim in $false,$true){
        for($y=-20;$y -le 20;$y++){for($x=-20;$x -le 20;$x++){
            $i=4*((216+$y)*960+240+$x)
            $d=$x*$x+$y*$y
            if($d -le 196){$px[$i+1]=105;$px[$i+2]=239}
            elseif($rim -and $d -ge 256 -and $d -le 324){$px[$i]=$px[$i+1]=$px[$i+2]=244}
        }}
        $sites=[CampaignMap]::Sites($px)
        if((Test-CampaignChoice $sites 241 217) -ne $rim -or (Test-CampaignChoice $sites 246 216) -or
           [CampaignMap]::Selected($px,240,216)){throw 'Invalid campaign binding'}
    }
    [Array]::Clear($px,0,$px.Length)
}
# Exercise the real route with a recording adapter and no input owner.
# A home start must confirm Attack, then Single Player, before any marker.
& {
    . ([scriptblock]::Create((Section 'function Label-Center(' '$refAttack=Label-Center')))
    . ([scriptblock]::Create((Section 'function Enter-Campaign' 'function Enter-PrivateArmy')))
    $phase=@{}
    $report=@{generation=2;snapshot=$px;sent=@();frames=0}
    $cancel=[Threading.ManualResetEvent]::new($false)
    function Confirm-Private {}
    function Check-Peer {}
    function Wait-ArmyFrame {if(++$report.frames -gt 6){throw 'Repeated navigation'}}
    function Read-CampaignTab {return $report.sent.Count}
    function Resolve-HomeBar {return @{x=24;y=490;width=60;height=14}}
    function Send-CampaignMenu($op,$x,$y){$report.sent+="$op/$x/$y"}
    try {
        try {Enter-Campaign;throw 'Accepted an empty map'}
        catch {if($_.Exception.Message -cne 'No available marker'){throw}}
        if($phase.state -ne 41 -or ($report.sent -join ' ') -cne '2/54/497 8/186/36'){
            throw 'Unexpected route to the solo map'
        }
    } finally {$cancel.Dispose()}
}
# Give the opening reader the default-height divider and the real control
# positions relative to it. No clock pixels are available at any point.
& {
    . ([scriptblock]::Create((Section 'function Confirm-FieldHud' 'function Read-Stack')))
    . ([scriptblock]::Create((Section 'function Read-PrivateDamage' 'function Read-OpenField')))
    $action='Goblins'
    $report=[pscustomobject]@{snapshot=$px}
    $report|Add-Member ScriptMethod Red {return 800}
    $report|Add-Member ScriptMethod Bright {param($x) if($x -eq 820){return 240};return 0}
    function Read-IdleDialog {return $case -eq 'disconnect'}
    function Read-LocalRegion($pixels,$x,$y) {
        if($x -eq 8 -and $y -eq 403){
            @{label='battle'}
            if($case -ne 'no-end'){@{label='end'}}
        }
        if($x -eq 814 -and $case -eq 'next'){@{label='next'}}
        if($x -eq 808 -and $y -eq 391 -and $case -ne 'no-label'){@{label='damage';x=889;y=404}}
        if($x -eq 5 -and $case -eq 'practice'){@{label='tutorial'}}
        if($x -eq 888 -and $y -eq 412 -and $case -ne 'unreadable'){
            @{label=$(if($case -eq 'started'){'7%'}else{'0%'});y=420;x=920;width=27}
        }
    }
    for($i=0;$i -lt 960;$i+=4){$px[(454*960+$i)*4+1]=180}
    $battle=@{experimental=1}
    if((Confirm-FieldHud) -or !(Confirm-FieldHud -Searching)){throw 'Timer-free search lost its bar fallback'}
    $battle.experimental=0
    if(Confirm-FieldHud -Searching){throw 'Timer-free fallback outside Experimental'}
    foreach($case in 'disconnect','next','no-end','no-label','practice','unreadable','started','solo'){
        $battle=@{}
        if((Confirm-OpenField) -ne ($case -eq 'solo')){throw "Incorrect solo admission for $case"}
    }
    if(!$battle.openMeter -or $battle.hudY -ne -23 -or !(Confirm-FieldHud)){throw 'Missing timer-free live HUD'}
    # Deployed heroes can obscure the middle of the same divider.
    # This never admits a new field or replaces a missing outer rail.
    for($i=328;$i -lt 420;$i+=4){$px[(454*960+$i)*4+1]=0}
    if((Confirm-FieldHud) -or (Confirm-OpenField)){throw 'Occluded opening admitted'}
    $battle.sealed=$true
    $battle.armyLane=1
    $battle.closed=@{12=$true}
    if(!(Confirm-FieldHud) -or (Confirm-OpenField)){throw 'Lost bound hero divider'}
    for($i=0;$i -lt 960;$i+=4){$px[(470*960+$i)*4+1]=180}
    if(Confirm-FieldHud){throw 'Ambiguous hero divider'}
    [Array]::Clear($px,470*960*4,960*4)
    for($i=640;$i -lt 680;$i+=4){$px[(454*960+$i)*4+1]=0}
    if(Confirm-FieldHud){throw 'Lost outside rail'}
    [Array]::Clear($px,0,$px.Length)
    if((Confirm-FieldHud) -or (Confirm-OpenField)){throw 'Missing divider admitted'}
}
# Compare a projected crop with the same pattern at source resolution.
& {
    $original=New-Object byte[] $px.Length
    for ($y=396; $y -lt 412; $y++) {
        for ($x=377; $x -lt 409; $x++) {
            $p=4*(960*$y+$x)
            $original[$p]=$original[$p+1]=$original[$p+2]=[byte](255*(($x+$y)%2))
        }
    }
    for ($y=430; $y -lt 451; $y++) {
        for ($x=409; $x -lt 446; $x++) {
            $i=960*[Math]::Floor(($y+0.5)*496/540)+[Math]::Floor(($x+0.5)*882/960)
            [Array]::Copy($original,[int](4*$i),$px,(960*$y+$x)*4,4)
        }
    }
    $expected=[RegionReader]::Gray($original,377,396,32,16,4,198,960,540)
    $actual=[RegionReader]::Gray($px,377,396,32,16,4,198,882,496)
    if (![Linq.Enumerable]::SequenceEqual($expected,$actual)) { throw 'Repeated rows in original grid' }
    $copy=$px.Clone()
    $caption=[RegionReader]::Caption($px,882,496,410,431,32,16,182)
    if ($caption.Length -ne 8192 -or $caption -notcontains 0 -or $caption -notcontains 255 -or
        ![Linq.Enumerable]::SequenceEqual($px,$copy)) { throw 'Compact crop damaged the source' }
    foreach ($size in @(@(480,270),@(960,540),@(800,500),@(961,541))) {
        if ([PracticeHud]::Compact($size[0],$size[1])) { throw 'Ineligible caption retry' }
    }
    foreach ($width in 480,481) {
        $corner=[RegionReader]::Gray($px,($width-8),261,8,8,4,198,$width,269)
        if ($corner.Length -ne 1024) { throw 'Truncated native text grid' }
    }
    foreach ($size in @(@(479,269),@(480,268),@(482,269),@(640,269))) {
        if ([RegionReader]::ValidTextGrid($size[0],$size[1])) { throw 'Invalid native text grid' }
    }
    $px[0]=48;$px[1]=212;$px[2]=141
    $white=[RegionReader]::Gray($px,0,0,8,8,3,[RegionReader]::WhiteInk,960,540)
    $green=[RegionReader]::Gray($px,0,0,8,8,3,[RegionReader]::GreenInk,960,540)
    if($white[25] -ne 207 -or $green[25] -ne 113 -or $green[27] -ne 255){throw 'Lost caption antialiasing'}
    $linear=[RegionReader]::Gray($px,0,0,8,8,3,[RegionReader]::LinearInk,960,540)
    if($linear[0] -ne 207 -or $linear[1] -ne 223 -or $linear[24] -ne 223 -or
       $linear[25] -ne 234 -or $linear[3] -ne 255 -or $linear[-1] -ne 255){throw 'Caption sample drift'}
    [Array]::Clear($px,0,$px.Length)
    foreach($point in 7,15) {
        $i=4*(960*$point+$point)
        $px[$i]=$px[$i+1]=$px[$i+2]=255
    }
    $small=[RegionReader]::Gray($px,0,0,8,8,4,[RegionReader]::SmallInk,480,270)
    $mid=12*32+12
    # Halfway from an isolated black stroke to white, the 4-tap weights
    # [-1,5,5,-1]/8 give round(3*255/8) = 96 on either axis.
    if ($small.Length -ne 1024 -or $small[0] -ne 255 -or $small[$mid] -ne 0 -or
        $small[$mid+2] -ne 96 -or $small[$mid+64] -ne 96 -or $small[-1] -ne 0) { throw 'Small caption grid shifted' }
    [Array]::Clear($px,0,$px.Length)
}
function Draw-Ink([int]$x, [int]$y, [int[]]$columns, [byte]$level=245) {
    foreach ($column in $columns) {
        for ($row=0; $row -lt 16; $row++) {
            if ($column -band (1 -shl $row)) {
                $p = 4 * (960 * ($y + $row) + $x)
                $px[$p] = $px[$p+1] = $px[$p+2] = $level
            }
        }
        $x++
    }
}
# At half scale the same x8 used to read as 13 or disappear. The weaker
# strokes in x61 below can resemble x12 if an entire digit is ignored.
& {
    foreach($label in @(
        @{ w=480; h=270; ink=@(195,60,60,60,60,195,195,255,255,204,204,255,255) }
        @{ w=512; h=288; ink=@(254,254,120,120,254,254,134,134,255,255,153,153,255) }
    )){
        [Array]::Clear($px,0,$px.Length)
        Draw-Ink 429 164 $label.ink
        if([PracticeHud]::ArmyStock($px,$label.w,$label.h) -ne 8){throw 'Tiny stack changed value'}
    }
    [Array]::Clear($px,0,$px.Length)
    Draw-Ink 429 164 @(102,102,126,126,126,126,102,102,127,127,121,121,121,121,127,127,127,127) 80
    Draw-Ink 429 164 @(102,102,120,120,126,126,102,102,127,127,121,121,120,120,127,127,126,126) 136
    Draw-Ink 429 164 @(102,102,24,24,102,102,0,0,127,127,121,121,120,120)
    if([PracticeHud]::ArmyStock($px,481,271) -ne -1){throw 'Ambiguous compact stock accepted'}
    # Bilinear neighbours at intensity 200 used to close a gap in 58 and produce 56.
    [Array]::Clear($px,0,$px.Length)
    Draw-Ink 429 164 (@(255)*27) 60
    Draw-Ink 429 164 @(230,230,126,126,126,126,230,255,255,249,249,121,121,0,0,96,255,255,255,255,255,255) 130
    Draw-Ink 429 164 @(230,230,120,120,126,126,134,31,31,153,153,121,121,0,0,0,159,159,159,159,120,120) 180
    Draw-Ink 429 164 @(102,102,120,120,126,126,6,31,31,25,25,97,97,0,0,0,31,31,25,25,96,96) 200
    Draw-Ink 429 164 @(6,6,24,24,126,126,6,0,0,25,25,97,97,0,0,0,31,31,25,25)
    if([PracticeHud]::ArmyStock($px,528,297) -notin @(-1,58)){throw 'Neighbouring strokes changed a count'}
}
# Whole x17 labels resampled through two client grids. In the first,
# the missing column of the leading 1 used to produce 57. Smoothing
# the second label independently can drop the 1 and return 7.
& {
    foreach($label in @(
        @{ w=640; h=360; ink=@(226,124,124,28,238,238,226,255,255,127,1,1,241,31,31,31) }
        @{ w=832; h=468; ink=@(198,254,254,56,124,254,198,0,255,0,0,1,241,249,63,15,3,3) }
    )){
        [Array]::Clear($px,0,$px.Length)
        Draw-Ink 429 164 $label.ink
        if([PracticeHud]::ArmyStock($px,$label.w,$label.h) -ne 17){throw 'Lost first stack tens digit'}
        Draw-Ink 453 164 @(255,255)
        if([PracticeHud]::ArmyStock($px,$label.w,$label.h) -ne -1){throw 'Accepted extra count ink'}
        [Array]::Clear($px,0,$px.Length)
        Draw-Ink 436 164 $label.ink[7..($label.ink.Count-1)]
        if([PracticeHud]::ArmyStock($px,$label.w,$label.h) -ne -1){throw 'Read count without multiplier'}
    }
}
# At default scale the multiplier of the third troop ends one pixel
# later than the first. Its two tips can turn a single 8 into 18.
& {
    $eight = @(126,191,223,153,255,251,114)
    [Array]::Clear($px,0,$px.Length)
    foreach ($y in 174..215) {
        foreach ($x in 434..481) {
            $px[4*(960*$y+$x)+2]=200
            $px[4*(960*$y+$x+138)]=200
        }
    }
    Draw-Ink 575 164 $eight
    if ([PracticeHud]::ArmyStock($px) -ne -1) { throw 'No army multiplier' }
    # Smoothing a crop may not invent the multiplication sign.
    if ([PracticeHud]::ArmyStock($px,800,450) -ne -1) { throw 'Invented compact multiplier' }
    Draw-Ink 567 165 @(99,119,62,28,62,119,99)
    if ([PracticeHud]::ArmyStock($px) -ne 8) { throw 'Third army slot' }
    $wide = $px.Clone()
    Draw-Ink 574 164 @(67)
    if ([PracticeHud]::ArmyStock($px) -ne 8) { throw 'Trailing multiplier stroke' }
    for ($y=164;$y -lt 172;$y++) { [Array]::Clear($px,4*(960*$y+574),48) }
    Draw-Ink 575 164 (@(3,255,255) + $eight)
    if ([PracticeHud]::ArmyStock($px) -ne -1) { throw 'Truncated two-digit stock' }
    foreach ($cw in 480,640,720,800,882) {
        $ch=[int]($cw*9/16)
        if ([PracticeHud]::ArmyStock($px,$cw,$ch) -ne -1) { throw 'Compact retry lost a leading 1' }
    }
    [Array]::Clear($px,0,$px.Length)
    Draw-Ink 429 165 @(99,119,62,28,62,119,99)
    Draw-Ink 436 164 $eight
    if ([PracticeHud]::ArmyStock($px) -ne 8) { throw 'First army slot' }

    . ([scriptblock]::Create((Section 'function Confirm-ArmyReview' 'function Open-NewField')))
    $blank = New-Object byte[] $px.Length
    function Confirm-Private { $report.checks++ }
    function Check-Peer { $report.peers++ }
    function Read-ArmyPanel { return $case -ne 'lost' }
    function New-Observation {
        if ($case -ne 'stale') { $report.seq++ }
        if ($case -eq 'changed') { $report.generation++ }
        $report.snapshot = $px
        if ($report.seq -eq 1 -and $case -in 'gap','switch') { $report.snapshot=$blank }
        if ($case -eq 'switch' -and $report.seq -gt 1) { $report.snapshot=$wide }
        if ($case -eq 'absent') { $report.snapshot=$blank }
    }
    function Read-Survey($step) {
        if ($step -ne 0 -or $battle.stock -ne 8) { throw 'Wrong stock' }
        $report.seeds++
        return @{stock=8;mixed=($case -eq 'disagree')}
    }
    $failure=@{switch=46;lost=44;changed=48;stale=48;absent=45;disagree=47}
    foreach ($case in 'plain','late','gap','switch','lost','changed','stale','absent','disagree') {
        $battle=@{}; $report=@{generation=1;seq=0;snapshot=$px;checks=0;peers=0;seeds=0}
        $phase=@{state=27}
        if ($case -eq 'late') { $report.snapshot=$blank }
        $ok=$true
        try { $null=Confirm-ArmyReview -Search:($case -ne 'late') } catch { $ok=$false }
        $expected=@{plain=1;late=2;gap=3}
        $reason=if($ok){27}else{$failure[$case]}
        if ($ok -ne $expected.ContainsKey($case) -or $phase.state -ne $reason -or
            $report.seeds -ne [int]($ok -or $case -eq 'disagree') -or
            ($ok -and $report.seq -ne $expected[$case]) -or $report.checks -ne $report.peers -or
            (($case -eq 'late') -ne ($report.checks -eq 0))) { throw "Army review $case" }
    }
}
foreach ($amount in 1,2) {
    [Array]::Clear($px,0,$px.Length)
    Draw-Ink 232 484 @(108,56,56,108,76)
    if ($amount -eq 1) { Draw-Ink 239 484 @(127,127) }
    else { Draw-Ink 238 484 @(115,115,91,91,79) }
    if ([PracticeHud]::CardStock($px,226,534,40) -ne $amount) { throw "Compact count $amount" }
    for ($y=484; $y -le 490; $y++) { [Array]::Clear($px,4*(960*$y+232),20) }
    if ([PracticeHud]::CardStock($px,226,534,40) -ne -1) { throw 'Count without multiplier' }
}
# A downsampled one is sometimes a single four-column block. Read a
# pair only when there is an actual gap. Keep a thin six-row one.
foreach ($label in @(
    @{ink=@(127,127,127,127);want=-1}
    @{ink=@(3,127,127,0,3,127,127);want=11}
    @{ink=@(63,63);want=1}
)) {
    [Array]::Clear($px,0,$px.Length)
    Draw-Ink 232 484 @(108,56,56,108,76)
    Draw-Ink 238 484 $label.ink
    if ([PracticeHud]::CardStock($px,226,534,40) -ne $label.want) { throw 'Merged stock digits' }
}
[Array]::Clear($px,0,$px.Length)
Draw-Ink 232 484 @(108,56,56,108,76)
Draw-Ink 238 484 @(1,241,249,63,31,3)
if ([PracticeHud]::CardStock($px,226,534,40) -ne 7) { throw 'Clear seven' }
foreach ($x in 242,243) {
    $pos=4*(960*491+$x)
    $px[$pos]=$px[$pos+1]=$px[$pos+2]=120
}
if ([PracticeHud]::CardStock($px,226,534,40) -ne -1) { throw 'Faded foot read as seven' }
# The final stroke of a 7 is diagonal, not the double upright of a 1.
foreach ($gap in 1,2) {
    [Array]::Clear($px,0,$px.Length)
    Draw-Ink 232 484 @(108,56,56,108,76)
    Draw-Ink 238 484 @(255,255)
    Draw-Ink (240+$gap) 484 @(1,241,249,63,31,3)
    if ([PracticeHud]::CardStock($px,226,534,40) -ne 17) { throw "Narrow 17, gap $gap" }
}
# Small ambiguous glyphs and an empty bottom row beside a multiplier.
foreach ($stub in @(@(113,121,15,15,6), @(96,96,123,123,103), @(49,49,125,111,47,6))) {
    [Array]::Clear($px,0,$px.Length)
    Draw-Ink 232 484 @(108,56,56,108,76)
    Draw-Ink 238 484 $stub
    if ([PracticeHud]::CardStock($px,226,534,40) -in 3,7) { throw "Fragment read as 3 or 7" }
}
[Array]::Clear($px,0,$px.Length)
Draw-Ink 212 460 @(387,455,238,124,56,124,238,455,387)
Draw-Ink 222 460 @(896,966,2023,2023,2039,1599,1599,575,480,1020,2046,2047,1543,1543,2047,2047,2046,504)
if ([PracticeHud]::CardStock($px,218,534,55) -ne 20) { throw 'Open tens digit confused with 6' }
# A rounded corner and a bright side rail beside x2 must never read as 21.
[Array]::Clear($px,0,$px.Length)
Draw-Ink 162 480 ([int[]](@(1)*34))
Draw-Ink 161 481 @(8191)
Draw-Ink 202 482 @(4095,4095)
Draw-Ink 188 481 @(196,252,120,120,252,132)
Draw-Ink 195 481 @(227,251,159,159,134)
foreach ($offset in -5,0,5) {
    if ([PracticeHud]::CardStock($px,(182+$offset),534,47) -ne 2) { throw 'Side rail read as a digit' }
}
# A curved corner on a selected wide card can leave a disconnected
# white stroke just before the right rail, next to the stock digits.
foreach ($amount in 1,2) {
    [Array]::Clear($px,0,$px.Length)
    Draw-Ink 703 457 ([int[]](@(3)*45))
    Draw-Ink 697 462 @(65535)
    Draw-Ink 755 462 @(65535)
    Draw-Ink 752 462 @(3)
    Draw-Ink 735 463 @(387,455,238,124,56,124,238,455,387)
    if ($amount -eq 1) { Draw-Ink 748 463 @(511,511) }
    else { Draw-Ink 746 463 @(451,451,371,315,287) }
    foreach ($width in 52,55,58) {
        if ([PracticeHud]::CardStock($px,725,534,$width) -ne $amount) { throw "Rounded rail $width x$amount" }
    }
}
# A single edge column nearly touches the wide card rail. Neither
# the clipped digit alone nor the rail can substitute for the multiplier.
[Array]::Clear($px,0,$px.Length)
Draw-Ink 79 457 ([int[]](@(1)*45))
Draw-Ink 73 462 @(65535)
Draw-Ink 131 462 @(65535)
Draw-Ink 120 459 @(1539,1795,1911,567,1791,1003,448,1151)
if ([PracticeHud]::CardStock($px,102,534,57) -ne -1) { throw 'Rail alone supplied multiplier' }
Draw-Ink 110 460 @(387,455,238,124,56,124,238,455,387)
if ([PracticeHud]::CardStock($px,102,534,57) -ne 3) { throw 'Lost digit against wide rail' }
# Project a regular percentage at the lower HUD position. Require the
# suffix and keep the training counter and live reading independent.
$glyphs = @{}
foreach ($key in [PracticeHud].GetField('digits','NonPublic,Static').GetValue($null)) {
    if (!$glyphs.ContainsKey($key[0])) { $glyphs[$key[0]] = $key[1..($key.Length-1)] }
}
foreach ($value in 0,7,19,50,78,99) {
    [Array]::Clear($px,0,$px.Length)
    $x=932
    $label=[char[]][string]$value
    [array]::Reverse($label)
    foreach ($ch in $label) {
        $columns=$glyphs[[int]::Parse($ch)]
        $x-=$columns.Count
        Draw-Ink $x 442 $columns
        $x-=2
    }
    if ([PracticeHud]::LivePercent($px) -ne -1) { throw 'Unmarked number accepted' }
    Draw-Ink 934 442 $glyphs[10]
    if ([PracticeHud]::LivePercent($px) -ne $value) { throw "Live damage $value" }
    [Buffer]::BlockCopy($px,442*960*4,$px,419*960*4,17*960*4)
    [Array]::Clear($px,442*960*4,17*960*4)
    for($i=0;$i -lt 960;$i+=4){$px[(454*960+$i)*4+1]=180}
    $bar=[PracticeHud]::BarDivider($px)
    if($bar -ne 455 -or [PracticeHud]::LivePercent($px,($bar-478)) -ne $value){throw "Wide bar damage $value"}
    [Buffer]::BlockCopy($px,454*960*4,$px,475*960*4,960*4)
    if([PracticeHud]::BarDivider($px) -ne -1){throw 'Ambiguous bar'}
}

# Filtering can spread the edge over two adjacent rows or leave weaker
# segments across all six blocks. A missing side is not a full divider.
[Array]::Clear($px,0,$px.Length)
for ($x=0; $x -lt 960; $x+=4) {
    $px[4*(960*454+$x)+1]=200
    $px[4*(960*455+$x)+1]=96
}
if ([PracticeHud]::BarDivider($px) -ne 456) { throw 'Double-height divider' }
[Array]::Copy($px,454*3840,$px,452*3840,3840)
[Array]::Copy($px,452*3840,$px,453*3840,3840)
[Array]::Copy($px,455*3840,$px,454*3840,3840)
foreach ($heroes in $false,$true) {
    if ([PracticeHud]::BarDivider($px,$heroes,269) -ne 456 -or
        [PracticeHud]::BarDivider($px,$heroes,270) -ne 456 -or
        [PracticeHud]::BarDivider($px,$heroes,540) -ne -1) { throw 'Projected bar ambiguity' }
}
$px[454*3840+9]=1
if ([PracticeHud]::BarDivider($px,$false,270) -ne -1) { throw 'Distinct divider rows merged' }
[Array]::Clear($px,0,$px.Length)
for ($x=0; $x -lt 960; $x+=4) {
    $px[4*(960*455+$x)+1]=if($x%160 -lt 80){96}else{44}
}
if ([PracticeHud]::BarDivider($px) -ne 456) { throw 'Faint scaled divider' }
[Array]::Clear($px,4*960*455,4*160)
if ([PracticeHud]::BarDivider($px) -ne -1) { throw 'Missing outer segment' }

# Read each unchanged frame once. Changed geometry or phase cannot
# inherit a previous positive result and a missing field never becomes valid.
& {
    . ([scriptblock]::Create((Section 'function Test-AssaultHud' 'function Receive-AssaultFrame')))
    $battle=@{generation=2;bar=455;sent=0}
    $report=[pscustomobject]@{generation=2;seq=7;checks=0;ok=$true}
    $report | Add-Member ScriptMethod Red { $this.checks++; if($this.ok){400}else{0} }
    if(!(Test-AssaultHud 455) -or !(Test-AssaultHud) -or $report.checks -ne 2){throw 'Duplicate field check'}
    $report.ok=$false
    $report.seq++
    if(Test-AssaultHud){throw 'Missing field reused'}
    $report.ok=$true
    if(!(Test-AssaultHud 455)){throw 'Fresh field lost'}
    $battle.sent++
    if(Test-AssaultHud 465){throw 'Earlier phase reused'}
    $battle.sent=0
    $battle.bar=465
    if(Test-AssaultHud 455){throw 'Earlier bar reused'}
    $battle.bar=455
    $report.generation++
    if(Test-AssaultHud){throw 'Different stream'}
    $battle.generation++
    if(Test-AssaultHud 465){throw 'Previous frame in another stream'}
}

# Experimental Fight here can join a battle with the middle of the bar
# obscured. A cached HUD check alone cannot confirm the second divider.
& {
    . ([scriptblock]::Create((Section 'function Test-AssaultHud' 'function Receive-AssaultFrame')))
    . ([scriptblock]::Create((Section 'function Open-Assault' 'function Expand-AssaultField')))
    function Confirm-Private {}
    function Check-Peer {}
    function Open-NewField {}
    function Enter-Campaign {}
    function Read-IdleDialog {return $false}
    function Emit($line) {$report.receipt=$line}
    function New-Observation {if(++$report.reads -gt 1){throw 'End of samples'}}
    function Receive-AssaultFrame($delay) {
        if($delay -ne 65){throw 'Unexpected opening interval'}
        if($case -ne 'repeat'){$report.seq++}
        $battle.hudSample=@{frame=$report.seq;stream=2;bar=455;deployed=$false}
        switch($case){
            'full'    {$report.snapshot=$full}
            'missing' {$report.snapshot=$blank}
            'shift'   {$report.snapshot=$shift}
            'stale'   {$report.ageMs=130}
            'dark'    {$report.meter=139}
            'no-red'  {$report.button=369}
        }
        return $true
    }
    $blank=New-Object byte[] $px.Length
    $full=$blank.Clone()
    for($i=0;$i -lt 960;$i+=4){$full[(454*960+$i)*4+1]=180}
    $partial=$full.Clone()
    [Array]::Clear($partial,4*(454*960+328),4*92)
    $shift=$blank.Clone()
    [Array]::Copy($partial,454*3840,$shift,456*3840,3840)
    foreach($case in 'partial','full','clock','repeat','missing','shift','stale','dark','no-red','Random','Goblins'){
        $action=if($case -in 'Random','Goblins'){$case}else{'Here'}
        $phase=@{};$battle=@{experimental=1}
        $report=[pscustomobject]@{snapshot=$partial;SourceHeight=540;seq=7;generation=2;reads=0;receipt=''
            ageMs=129;button=370;meter=140;timer=94}
        if($case -eq 'clock'){$report.meter=0;$report.timer=95}
        $report|Add-Member ScriptMethod Age {return $this.ageMs}
        $report|Add-Member ScriptMethod Red {return $this.button}
        $report|Add-Member ScriptMethod Bright {param($x) if($x -eq 820){return $this.meter};return $this.timer}
        $expected=$case -in 'partial','full','clock'
        try {Open-Assault}
        catch {
            if($expected -or $_.Exception.Message -cne 'End of samples' -or $report.receipt){throw}
            continue
        }
        if(!$expected -or $report.receipt -cne 'onField 0' -or $battle.bar -ne 455 -or $report.seq -ne 8){
            throw "Incorrect partial divider admission for $case"
        }
    }
}

# A tiny green total can be unreadable by the OS text reader. Check
# centered digits and the percent sign independently of the live meter.
function Draw-Total([int]$value, [int]$offset=0, [int]$suffix=10, [int]$green=205) {
    $digits = @()
    foreach ($ch in [char[]][string]$value) { $digits += $glyphs[[int]::Parse($ch)] + 0 }
    $digits += $glyphs[$suffix]
    [Array]::Clear($px,0,$px.Length)
    $x=480-[int]($digits.Length/2)+$offset
    foreach ($column in $digits) {
        for ($row=0; $row -lt 15; $row++) {
            if ($column -band (1 -shl $row)) {
                $p=4*(960*(79+$row)+$x)
                $px[$p]=55; $px[$p+1]=$green; $px[$p+2]=122
            }
        }
        $x++
    }
}
foreach ($n in 0,1,7,10,16,18,29,30,46,50,78,99) {
    Draw-Total $n
    if ([PracticeHud]::FinalPercent($px) -ne $n) { throw "Centered score $n" }
}
# A bright green fringe can join all the glyphs at the usual cuts.
& {
    . ([scriptblock]::Create((Section 'function Read-VillageTotal(' 'function Wait-PrivateOutcome')))
    Draw-Total 66
    foreach($y in 74..101){foreach($x in 440..520){
        $p=4*(960*$y+$x)
        if(!$px[$p+1]){$px[$p]=55;$px[$p+1]=188;$px[$p+2]=122}
    }}
    $report=[pscustomobject]@{snapshot=$px;SourceWidth=960;SourceHeight=539}
    $report|Add-Member ScriptMethod Outcome { @(4614,11974,391,1657,1054,90,75,0) }
    $battle=@{damage=68}
    function Read-LocalRegion {}
    function Test-ReturnLabel {return $button}
    $button=$true
    $review=Read-PrivateResult -ReviewMeter
    if(!$review -or $review.value -ne 66 -or $review.stars -ne 2){throw 'Missed full panel below the live estimate'}
    if((Read-PrivateResult) -or (Read-PrivateResult -ReviewMeter -ForReturn)){throw 'Meter conflict authorized a final or return'}
    $button=$false
    if(Read-PrivateResult -ReviewMeter){throw 'Unbound panel used for review'}
    [Array]::Clear($px,0,$px.Length)
}
# At 832 x 468 the last row of the sign disappears. Sample both axes
# at pixel centres, including the second projection used by the reader.
& {
    foreach($n in 0,16,56,100){
        Draw-Total $n
        $image=$px.Clone()
        foreach($y in 74..101){
            $v=[math]::Floor(($y+0.5)*468/540)
            $row=[math]::Floor(($v+0.5)*540/468)
            foreach($x in 440..520){
                $u=[math]::Floor(($x+0.5)*832/960)
                $col=[math]::Floor(($u+0.5)*960/832)
                [Array]::Copy($image,[int](4*($row*960+$col)),$px,4*($y*960+$x),4)
            }
        }
        if([PracticeHud]::FinalPercent($px,832,468) -ne $n){throw "Resized final score $n"}
    }
    foreach($y in 74..101){[Array]::Clear($px,4*($y*960+490),4*31)}
    if([PracticeHud]::FinalPercent($px,832,468) -ne -1){throw 'Accepted a clipped percent sign'}
}
# A downscaled full-width frame can grow the green sign by one pixel
# on all four sides. The digits still occupy the central thirteen rows.
$glyphs[14]=@($glyphs[10][0])+$glyphs[10]+$glyphs[10][-1]
foreach($n in 16,51,78) {
    Draw-Total $n 0 14
    $prefix=0
    foreach($d in [char[]][string]$n){$prefix+=$glyphs[[int]::Parse($d)].Count+1}
    $sign=480-[int](($prefix+14)/2)+$prefix
    foreach($y in 80,94){
        $from=if($y -eq 80){81}else{93}
        [Array]::Copy($px,4*(960*$from+$sign),$px,4*(960*$y+$sign),56)
    }
    if([PracticeHud]::FinalPercent($px) -ne $n){throw "Lost a full-width score $n"}
    [Array]::Clear($px,4*(960*80+$sign),56)
    if([PracticeHud]::FinalPercent($px) -ne -1){throw 'Accepted a sign without upper ink'}
}
# Independently project a condensed 4, a regular 5 and the percent sign
# from a narrower source. A duplicate in the digits, not the sign, is decisive.
& {
    [Array]::Clear($px,0,$px.Length)
    $columns=@(foreach($i in 0..9){$glyphs[4][[int][Math]::Floor(($i+0.5)*12/10)]})
    $columns+=@(0)+$glyphs[5]+0+$glyphs[10]
    $start=[int][Math]::Floor(461.5*882/960)
    foreach($x in 461..498){
        $col=$columns[[int][Math]::Floor(($x+0.5)*882/960)-$start]
        foreach($row in 0..14){
            if($col -band (1 -shl $row)){$px[4*(960*(79+$row)+$x)+1]=208}
        }
    }
    if([PracticeHud]::FinalPercent($px,882) -ne 45 -or [PracticeHud]::FinalPercent($px) -ne -1){
        throw 'Final digits require the correct source grid'
    }
    $px[4*(960*80+473)]=1
    if([PracticeHud]::FinalPercent($px,882) -ne -1){throw 'Unequal digit columns were collapsed'}
}
# An internal sign column at 485 is copied on the 882-wide capture grid.
$glyphs[13]=@($glyphs[10][0],$glyphs[10][1])+$glyphs[10][1..11]
$prefix=$glyphs[6].Count+$glyphs[1].Count+2
$shift=484-$prefix-480+[int](($prefix+$glyphs[13].Count)/2)
Draw-Total 61 $shift 13
# Sample the top of the sign one row lower, duplicating the middle row.
foreach($y in 81..87){[Array]::Copy($px,4*(960*($y+1)+484),$px,4*(960*$y+484),52)}
if ([PracticeHud]::FinalPercent($px,882) -ne 61 -or [PracticeHud]::FinalPercent($px) -ne -1 -or
    [PracticeHud]::FinalPercent($px,900) -ne -1) { throw 'Incorrect internal sign projection' }
$pos=4*(960*80+485)
$px[$pos]=$px[$pos] -bxor 1
if ([PracticeHud]::FinalPercent($px,882) -ne -1) { throw 'Nonidentical internal sign columns' }
# A faint extra column can shift the sign. Never discard a dense stroke.
$glyphs[11]=@(0)+$glyphs[10][1..11]+12288
Draw-Total 18 0 11 162
if ([PracticeHud]::FinalPercent($px) -ne 18) { throw 'Lost a narrow score after projection' }
$glyphs[11][-1]=32764
Draw-Total 18 0 11 162
if ([PracticeHud]::FinalPercent($px) -ne -1) { throw 'Discarded a dense trailing stroke' }
# At a narrower source width, the same source column can appear twice
# at both ends of a 12-column sign. A shifted or partial match must fail.
$glyphs[12]=@(0,0,$glyphs[10][0])+$glyphs[10]+$glyphs[10][-1]
$prefix=$glyphs[1].Count+$glyphs[8].Count+2
$shift=485-2-$prefix-480+[int](($prefix+$glyphs[12].Count)/2)
Draw-Total 18 $shift 12
if ([PracticeHud]::FinalPercent($px,882) -ne 18 -or [PracticeHud]::FinalPercent($px) -ne -1 -or
    [PracticeHud]::FinalPercent($px,900) -ne -1) { throw 'Source grid does not explain the sign' }
foreach ($x in 485,498) {
    $pos=4*(960*80+$x)
    $px[$pos]=$px[$pos] -bxor 1
    if ([PracticeHud]::FinalPercent($px,882) -ne -1) { throw 'Nonidentical edge columns' }
    $px[$pos]=$px[$pos] -bxor 1
}
$glyphs[12][8]=0
$glyphs[12][9]=0
$glyphs[12][7]=0
Draw-Total 18 $shift 12
if ([PracticeHud]::FinalPercent($px,882) -ne -1) { throw 'Accepted a split sign' }
Draw-Total 100
if ([PracticeHud]::FinalPercent($px) -ne -1) { throw 'Clipped a three-digit score' }
Draw-Total 16 6
if ([PracticeHud]::FinalPercent($px) -ne -1) { throw 'Shifted total' }
Draw-Total 16 0 8
if ([PracticeHud]::FinalPercent($px) -ne -1) { throw 'Accepted a number without a percent sign' }
[Array]::Clear($px,0,$px.Length)

# A dark end panel can lose the percentage under the usual crop. A
# second read at the same scale cannot corroborate a luminance fallback.
& {
    . ([scriptblock]::Create((Section 'function Read-VillageTotal(' 'function Wait-PrivateOutcome')))
    $battle=@{damage=29}
    $report=[pscustomobject]@{snapshot=$px;stars=@(0,4,0);SourceWidth=882;SourceHeight=496}
    $report|Add-Member ScriptMethod Outcome { @(4498,12331,317,643,779)+$this.stars }
    function Read-LocalRegion($pixels,$x,$y,$w,$h,$scale,$cut,$gridW,$gridH) {
        if ($y -eq 334) {
            $report.wideReads++
            if ($hasHome) { [pscustomobject]@{label='home'} }
            [pscustomobject]@{label='return'}
        } elseif ($y -eq 431) {
            if ($gridW -eq 704 -and $gridH -eq 396 -and $cut -eq [RegionReader]::WhiteInk) { return $originalButton }
            if ($gridW -eq 882 -and $gridH -eq 496 -and $cut -eq 198) { return $originalButton }
            if ($button) { $button }
        } elseif ($gridW -eq 882 -and $gridH -eq 496) {
            if ($sourceScores -and $sourceScores.ContainsKey($scale)) {
                [pscustomobject]@{label=$sourceScores[$scale];x=463;y=79;width=37;height=15}
            }
        } elseif ($scaleFixtures.ContainsKey($cut)) {
            [pscustomobject]@{label=$scaleFixtures[$cut];x=463;y=79;width=37;height=15}
        }
    }
    $report|Add-Member NoteProperty wideReads 0
    $hasHome=$true
    $scaleFixtures=@{85='29%';80='29%'}
    $final=Read-PrivateResult
    if (!$final -or $final.value -ne 29 -or $final.stars -ne 0) { throw 'Zero-star result lost' }
    if ((Read-PrivateResult -ForReturn) -or $report.wideReads -ne 1) { throw 'Wide labels used to navigate' }
    $scaleFixtures=@{95='29%';85='29%'}
    if (Read-PrivateResult) { throw 'Single scale accepted' }
    $scaleFixtures=@{85='28%';80='29%'}
    if (Read-PrivateResult) { throw 'Conflicting scales accepted' }
    $scaleFixtures=@{0='28%'}
    if (Read-PrivateResult) { throw 'Decreasing final accepted' }
    $scaleFixtures=@{0='50%'}
    if (Read-PrivateResult) { throw 'Zero stars at 50 percent' }
    $report.stars=@(82,5,0)
    if ((Read-PrivateResult).stars -ne 1) { throw 'One-star result lost' }
    $hasHome=$false
    if (Read-PrivateResult) { throw 'Incomplete return control accepted' }
    $hasHome=$true
    $report.stars=@(0,4,0)
    $scaleFixtures=@{}
    $battle.damage=9
    $sourceScores=@{4='18%'}
    if(Read-PrivateResult){throw 'Accepted a single source-scale result'}
    $sourceScores[3]='18%'
    if((Read-PrivateResult).value -ne 18){throw 'Lost two aligned native readings'}
    $scaleFixtures=@{105='15%'}
    if(Read-PrivateResult){throw 'Ignored a conflicting projected number'}
    $scaleFixtures=@{}
    $sourceScores[3]='16%'
    if(Read-PrivateResult){throw 'Accepted different native percentages'}
    $sourceScores=$null
    $battle.damage=29
    Draw-Total 16
    if (Read-PrivateResult) { throw 'Final reading decreased' }
    $battle.damage=7
    if ((Read-PrivateResult).value -ne 16) { throw 'Final reading copied the earlier meter' }
    $scaleFixtures=@{0='18%'}
    if (Read-PrivateResult) { throw 'Conflicting text and glyphs' }
    $scaleFixtures=@{85='15%'}
    if (Read-PrivateResult) { throw 'Conflicting partial reading' }
    $scaleFixtures=@{}
    $hasHome=$false
    if (Read-PrivateResult) { throw 'Unbound green percentage' }
    $button=@([pscustomobject]@{label='home';x=459;y=465;width=44;height=11})
    if (Read-PrivateResult) { throw 'Joined two incomplete button reads' }
    $button=@([pscustomobject]@{label='return';x=450;y=450;width=61;height=10})+$button
    if ((Read-PrivateResult).value -ne 16) { throw 'Lost a complete button' }
    $button[1].x=433
    if (Read-PrivateResult) { throw 'Misaligned button label' }
    $originalButton=@([pscustomobject]@{label='return';x=450;y=450;width=61;height=10})
    if (Read-PrivateResult) { throw 'Joined different source grids' }
    $originalButton+=[pscustomobject]@{label='home';x=460;y=464;width=42;height=11}
    if ((Read-PrivateResult).value -ne 16) { throw 'Rejected a complete source grid button' }
    if ((Read-PrivateResult -ForReturn).value -ne 16) { throw 'Missing compact return button' }
    $report.SourceWidth=704;$report.SourceHeight=396
    if ((Read-PrivateResult -ForReturn).value -ne 16) { throw 'Lost small native return button' }
    $originalButton[1].y=454
    if ((Read-PrivateResult) -or (Read-PrivateResult -ForReturn)) { throw 'Overlapping words accepted' }
    $report.SourceWidth=882;$report.SourceHeight=496
    if ((Read-PrivateResult) -or (Read-PrivateResult -ForReturn)) { throw 'Overlapping source labels accepted' }
    [Array]::Clear($px,0,$px.Length)
}

# Once commands end, observation can succeed, expire without a reading,
# or lose the capture. None of these paths can send another command.
& {
    . ([scriptblock]::Create((Section 'function New-Observation{' 'function Reset-ResultCapture')))
    $observe=Section 'function Wait-PrivateOutcome' 'function Read-PrivateDamage'
    . ([scriptblock]::Create($observe.Replace('[ReflexCore.SharedControl.OraclePointer]::DisarmPointer()','$report.stops++')))
    function Emit($line) {$report.receipts+=,$line}
    function Check-Stop {
        if($cancel.WaitOne(0)){$phase.state=5;throw 'Control stopped'}
    }
    function Confirm-FieldHud {return $false}
    function Test-AssaultHud {return $false}
    function Read-PrivateResult {
        if($sample -eq 'confirmed'){return @{key=163;value=62;stars=1}}
        $battle.clock.ElapsedMilliseconds=227000
        return $null
    }
    function Confirm-Private {}
    function Check-Peer {}
    foreach($sample in 'confirmed','unreadable','stalled','stopped'){
        $cancel=[Threading.ManualResetEvent]::new($sample -eq 'stopped')
        try {
            $phase=@{state=32}
            $battle=@{experimental=1;sent=8;clock=@{ElapsedMilliseconds=0}}
            $report=[pscustomobject]@{generation=3;width=960;height=540;polls=0;stops=0;receipts=@();fail=($sample -eq 'stalled')}
            $report|Add-Member ScriptMethod Next {
                param($id,$timeout)
                if($id -ne 3 -or $this.stops -ne 1 -or ($this.fail -and $timeout -ne $(if($this.polls){450}else{800}))){
                    throw 'Observation used a new or still armed stream.'
                }
                $this.polls++
                return !$this.fail
            }
            $errorText=$null
            try {Wait-PrivateOutcome} catch {$errorText=$_.Exception.Message}
            $actual=($report.receipts -join ';')
            if($report.stops -ne 1){throw 'Pointer was not released before observing.'}
            switch($sample){
                'confirmed' {
                    if($errorText -or $phase.state -ne 39 -or $actual -cne 'monitor;villageScore 1 62'){
                        throw 'Verified final lost its observation evidence.'
                    }
                }
                'unreadable' {
                    if($errorText -or $phase.state -ne 39 -or $actual -cne 'monitor'){
                        throw 'Expired observation was confused with a failure or a score.'
                    }
                }
                'stalled' {
                    if($errorText -cne 'Capture stalled' -or $report.polls -ne 3 -or $phase.state -ne 39 -or $actual -cne 'monitor'){
                        throw "Capture stalled outside the passive phase: $errorText"
                    }
                }
                'stopped' {
                    if($errorText -cne 'Control stopped' -or $report.polls -ne 0 -or $phase.state -ne 5 -or $actual -cne 'monitor'){
                        throw 'A hard stop lost its priority during observation.'
                    }
                }
            }
        }finally{$cancel.Dispose()}
    }
}

& {
    . ([scriptblock]::Create((Section 'function Fit-Window {' ([char]10+'Fit-Window'))))
    $inputGranted=$true; $phase=@{state=26;peer='test'}
    function Check-Stop {throw 'Entered the practice resize path'}
    foreach($action in 'Random','Here','Goblins','Reload'){
        Fit-Window
        if ($phase.state -ne 26 -or $phase.fitted){throw 'Menu changed the window'}
    }
}

# If an army panel takes time to settle after Find, keep the same
# navigation state on the same stream. The original tap stays spent.
& {
    $entry=(Section 'function Enter-PrivateArmy' 'function Open-Survey').Replace(
        '[ReflexCore.SharedControl.Solo]::Ordinary($geometry,$script:mark,$report.Age(),$false)', "'ordinary'")
    . ([scriptblock]::Create($entry))
    $action='Random'; $phase=@{}; $battle=@{}; $report=@{generation=1;reads=0;orders=0;labels=0}
    $cancel=[pscustomobject]@{}
    $cancel|Add-Member ScriptMethod WaitOne { return $false }
    function Check-Peer {}
    function Confirm-Private {}
    function New-Observation {}
    function Emit {}
    function Resolve-HomeBar {}
    function Wait-ArmyFrame($wait,$id) {
        if ($id -ne $report.generation -or ++$report.reads -gt 9) { throw 'Menu did not recover' }
    }
    function Read-ArmyPanel($pixels,[switch]$Editor,[switch]$AnyArmy) { return $report.reads -ge 8 }
    # Miss the second read. Only a new, complete pair may send Find.
    function Read-OrdinaryBattle { return (++$report.labels -ne 2) }
    function Confirm-VillageInput($step) {
        if ($report.labels -ne 4 -or $step -ne 'ordinary' -or ++$report.orders -gt 1) { throw 'Unconfirmed or repeated navigation' }
    }
    function Reset-ResultCapture($restore) { throw 'Changed stream for a slow caption' }
    Enter-PrivateArmy
    if ($report.generation -ne 1 -or $report.orders -ne 1) { throw 'Lost menu transition' }
}

# No real capture, profile or pointer adapter is loaded in this test.
& {
    . ([scriptblock]::Create((Section 'function Wait-ArmyFrame(' 'function Enter-PrivateArmy')))
    function Check-Stop {}
    $report=[pscustomobject]@{generation=3;seq=20;width=960;height=540;polls=0}
    $report|Add-Member ScriptMethod Next {
        param($id,$timeout)
        if ($id -ne 3 -or $timeout -ne 800) {throw 'Capture ownership changed'}
        $this.polls++
        if ($this.polls -eq 1) {return $false}
        $this.seq++
        return $true
    }
    Wait-ArmyFrame ([Diagnostics.Stopwatch]::StartNew()) 3
    if ($report.polls -ne 2 -or $report.seq -ne 21) {throw 'No fresh menu after transition'}
    try {Wait-ArmyFrame ([Diagnostics.Stopwatch]::StartNew()) 4; throw 'New stream accepted'}
    catch {if ($_.Exception.Message -cne 'Menu stream changed') {throw}}
}
. ([scriptblock]::Create((Section 'function Check-PrivateField(' 'function Send-PrivateChoice')))
. ([scriptblock]::Create((Section 'function Read-SupportCard(' 'function Use-Support')))
$anchor=New-Object byte[] $px.Length
[Random]::new(29).NextBytes($anchor)
$battle=@{sealed=$true;generation=3;anchor=$anchor;plan=@{plan=@(1,2)};clock=[Diagnostics.Stopwatch]::StartNew()}
$report=@{generation=3;seq=1;snapshot=$px}
$phase=@{state=0}
$cancel=[Threading.ManualResetEvent]::new($false)
function Check-Stop { if ($cancel.WaitOne(0)) {throw 'Cancelled'} }
function Confirm-FieldHud { return $true }
function New-Observation {
    $report.seq++
    $report.snapshot=if ($report.seq -ge $recoverAt) {,$anchor} else {,$px}
}
function Read-Survey([int]$step) {
    if ($step -eq 3 -and $case -in 'alternating','healing') {
        $a=@(1,21,280,150,320,165)
        $b=@(2,27,630,260,614,239)
        if ($case -eq 'healing') {return @{lanes=@($a,$b);front=$b;heal=1}}
        if ($report.seq -eq 2) {return @{lanes=@($a,$b);front=$a}}
        return @{lanes=@($a,$b);front=$b}
    }
    if ($step -eq 11) {
        $count = if ($report.sent -and $case -eq 'drop') { 1 } else { 2 }
        return @{aligned=$true;card=$true;x=595;y=514;stroke=100*[int]$report.selected;stock=$count;shortcut=83}
    }
    $front = if ($report.selected -and $case -eq 'lost') { @(0,0,0,0,0,0) }
             elseif ($report.seq -eq 2) { @(1,20,280,150,320,165) }
             else { @(2,25,630,260,614,239) }
    return @{front=$front}
}
function Read-Stack($card) { return $card.stock }
function Confirm-Private {}
function Check-Peer {}
function Observe-VillageDamage {}
function Emit([string]$message) {
    if ($message -ceq 'shortcut 5 83' -and $report.selected -eq 1 -and !$report.sent) {$report.switched++;return}
    if ($message -cne 'reinforced 1') { throw 'Unexpected legacy confirmation' }
}
function Send-PrivateChoice($x,$y,$card,$keyCode=0) {
    if ($card) {
        if ($keyCode -ne 83) {throw 'Expected the S label on Heal'}
        $report.selected++;return
    }
    if ($x -ne 614 -or $y -ne 239) { throw 'Stale spell location' }
    $report.sent++
}
function Assert-ViewStop([switch]$Dispatch) {
    try { Check-PrivateField -Dispatch:$Dispatch }
    catch { if ($phase.state -eq 34 -and $_.Exception.Message -ceq 'View changed') { return }; throw }
    throw 'Changed field accepted'
}
# A stable pan changes the field coordinates once. Neither the card bar
# nor the anchor moves with it. No pan is accepted at dispatch time.
& {
    $action='Random'
    $battle=@{sealed=$true;line=$true;liveLine=$true;generation=3;anchor=$anchor;clock=[Diagnostics.Stopwatch]::StartNew()}
    function Emit($message) {if($message -cne 'reframe' -or $report.aligned){throw 'Duplicate alignment'};$report.aligned=$true}
    $capture=$px.Clone()
    for($y=50;$y -lt 438;$y++){
        [Buffer]::BlockCopy($anchor,4*($y*960+152),$capture,4*(($y-11)*960+171),4*656)
    }
    $report=@{generation=3;seq=1;snapshot=$capture}
    $next=$capture.Clone()
    function New-Observation {$report.seq++;$report.snapshot=$next}
    Assert-ViewStop -Dispatch
    if($report.seq -ne 1 -or $battle.panX){throw 'Changed target mid-dispatch'}
    Check-PrivateField
    if(!$report.aligned -or $battle.panX -ne 19 -or $battle.panY -ne -11 -or $report.seq -ne 2){throw 'Unregistered camera pan'}
    $view=[ReadOnlyCapture]::FieldView($report.snapshot,$battle.panX,$battle.panY)
    if(![ReadOnlyCapture]::SameField([ReadOnlyCapture]::Stationary($anchor,$view)) -or
       [Convert]::ToBase64String($px,960*4*465,960*4) -cne [Convert]::ToBase64String($view,960*4*465,960*4)){
        throw 'Field compensation moved the HUD'
    }
    $land=Section 'function Send-PrivateChoice(' 'function Test-WiderField('
    $land=$land.Replace('Confirm-VillageInput ([ReflexCore.SharedControl.Solo]::Land($geometry,$script:mark,$report.Age(),960,540,$x,$y))','$report.land=@($x,$y)')
    . ([scriptblock]::Create($land))
    Send-PrivateChoice 433 225 $false
    if(($report.land -join ',') -cne '452,214'){throw 'Shift not applied exactly once'}
    try{Send-PrivateChoice 760 225 $false;throw 'Accepted a clipped entry'}
    catch{if($_.Exception.Message -cne 'View changed'){throw}}
    $report.snapshot=$anchor
    Assert-ViewStop -Dispatch
    $next=$anchor
    Check-PrivateField
    if($battle.panX -or $battle.panY -or ![Object]::ReferenceEquals($battle.anchor,$anchor)){throw 'Camera drifted'}
    $report.snapshot=$capture
    $next=$px
    Assert-ViewStop
    if($battle.panX -or $battle.panY){throw 'Reused a one-frame shift'}
    $battle.line=$false
    $report.snapshot=$next=$capture
    Assert-ViewStop

    # Experimental consumes fresh frames. The first displaced sample only
    # nominates a shift. The held card and its numeric badge stay on the HUD.
    . ([scriptblock]::Create((Section 'function Receive-AssaultFrame' 'function Open-Assault')))
    . ([scriptblock]::Create((Section 'function Set-AssaultAnchor' 'function Assert-AssaultLine')))
    . ([scriptblock]::Create((Section 'function Get-AssaultAim' 'function Send-AssaultGroup')))
    $land=$land.Replace('Confirm-VillageInput ([ReflexCore.SharedControl.Solo]::VillageCard($geometry,$script:mark,$report.Age(),$x,$y))','$report.card=@($x,$y)')
    . ([scriptblock]::Create($land))
    function Test-AssaultHud {return $true}
    $battle=@{generation=3;experimental=1;engine=2;nextPeer=2500;sent=2;clock=@{ElapsedMilliseconds=0}}
    $report.snapshot=$anchor;$report.seq=0
    Add-Member -InputObject $report -MemberType ScriptMethod -Name Age -Value {return 8}
    Set-AssaultAnchor
    if(!(Receive-AssaultFrame 0) -or $report.seq -ne 2){throw 'Unconfirmed experimental shift'}
    Send-PrivateChoice 433 225 $false
    Send-PrivateChoice 212 497 $true
    if(($report.land -join ',') -cne '452,214' -or ($report.card -join ',') -cne '212,497'){throw 'Shift moved hand or missed ground'}
    $pair=New-Object byte[] 276484
    [PracticeHud]::Pair($pair,0,$battle.initial,$capture,433,225,$battle.panX,$battle.panY)
    if([Convert]::ToBase64String($pair,4,27648) -cne [Convert]::ToBase64String($pair,27652,27648)){throw 'Camera motion scored as activity'}
    $battle.areas=@{aim=@(@(764,150),@(690,220),@(450,280),@(252,320),@(334,255))}
    if(((Get-AssaultAim 0) -join ',') -cne '690,220'){throw 'Clipped spell target'}
    $next=$anchor
    if(!(Receive-AssaultFrame 0) -or $report.seq -ne 4 -or $battle.panX -or $battle.panY){throw 'Offsets accumulated'}
    $next=$px
    if(Receive-AssaultFrame 0){throw 'Reused coordinates after field loss'}
}
$originalKeys=$env:REFLEX_GAME_X_KEYS
try {
    $env:REFLEX_GAME_X_KEYS='1'
    foreach ($bad in 0,4,27,64,86,91,112,321,'83',([double]83),$true) {
        if (Read-CardKey @{shortcut=$bad}) {throw 'Accepted an unsupported key'}
    }
    $recoverAt=3
    Assert-ViewStop -Dispatch
    if ($report.seq -ne 1) { throw 'Dispatch changed the approved frame' }
    Check-PrivateField
    if ($report.seq -ne 4 -or ![Object]::ReferenceEquals($battle.anchor,$anchor)) { throw 'Camera recovery lost its anchor' }
    $report.generation++
    Assert-ViewStop
    if ($report.seq -ne 4) { throw 'Crossed capture generation' }
    $report.generation=3
    $report.seq=1
    $recoverAt=1
    $spot=Read-Front 11 -AfterSelection
    if ($report.seq -ne 4 -or $spot.lane -ne 2 -or $spot.x -ne 614 -or $spot.y -ne 239) {
        throw 'Support did not wait for two fresh observations on one lane'
    }
    $case='alternating'
    $report.seq=1
    $spot=Read-Front 11 -AfterSelection
    if ($report.seq -ne 3 -or $spot.lane -ne 2 -or $spot.x -ne 614) {throw 'Lost simultaneous moving groups'}
    $case='healing'
    $report.seq=1
    $spot=Read-Front 11 -AfterSelection
    if ($report.seq -ne 3 -or $spot.lane -ne 1 -or $spot.x -ne 320) {throw 'Heal followed the boost target'}
    $battle.plan.deck=31
    # A wide line may use all six escorts, without guessing a landing or
    # retrying a missing decrement. A different roster keeps the old cap.
    & {
        function Check-PrivateField {}
        function New-Observation {$report.seq++}
        function Emit {}
        function Read-Survey($step) {
            if($step -ne 8){throw 'Wrong escort'}
            $count=if($case -eq 'stale' -and $report.sent.Count -ge 3){4}else{6-$report.sent.Count}
            return @{card=$true;aligned=$true;x=101;y=506;stock=$count;dim=!$count;stroke=94}
        }
        function Send-PrivateChoice($x,$y,$card) {
            if($card -or $y -ne 230){throw 'Unexpected selection or point'}
            $report.sent+=@($x)
        }
        foreach($case in 'full','no-boost','stale','old','short'){
            $phase=@{}
            $report=@{seq=1;sent=@()}
            $battle=@{left=0;confirmed=0;stock=8;line=$true;support=0;closed=@{};clock=[Diagnostics.Stopwatch]::StartNew()
               plan=@{deck=15;drops=@(0..7|ForEach-Object {,@((220+42*$_),230)})}}
            if($case -eq 'old'){$battle.stock=17;$battle.plan.deck=31}
            if($case -eq 'no-boost'){$battle.plan.deck=7}
            $reason=Send-Support 8 @(514,230,8) 2 $(if($case -eq 'short'){8}else{12})
            $result="$reason $($battle.support) "+($report.sent -join ',')
            $expect=switch($case){
                'full' {'0 6 220,262,346,388,472,514'}
                'no-boost' {'0 6 220,262,346,388,472,514'}
                'stale' {'6 2 220,262,346'}
                'old' {'0 2 514,514'}
                'short' {'1 0 '}
            }
            if($result -cne $expect){throw "Escort $case gave $result"}
        }
    }
    $battle.plan.radius=55
    $battle.confirmed=$battle.left=0
    $battle.stock=17
    foreach ($case in 'lost','unclear','drop') {
        $battle.closed=@{}
        $battle.support=$report.sent=$report.selected=0
        $battle.zone=$null
        $report.seq=1
        $report.switched=0
        $reason=Send-Support 11 $null 1 4
        if ($report.switched -ne 1) {throw 'Unconfirmed spell selection'}
        if ($report.selected -ne 1 -or $report.sent -ne [int]($case -ne 'lost')) { throw 'Duplicate or missing order' }
        if (($case -eq 'lost' -and $reason -ne 5) -or ($case -eq 'unclear' -and $reason -ne 6) -or
            ($case -eq 'drop' -and $reason -ne 0) -or $battle.support -ne [int]($case -eq 'drop') -or
            [bool]$battle.zone -ne ($case -eq 'drop')) { throw "Wrong outcome for $case" }
        if ((Send-Support 11 $null 1 4) -ne 1 -or $report.selected -ne 1) { throw 'Role reopened' }
    }
    # One verified primary charge, then a different group or no second tap.
    & {
        $priorFlight=$env:REFLEX_GAME_X_FLIGHT
        $priorHud=$env:REFLEX_GAME_X_HUD
        try {
            $env:REFLEX_GAME_X_HUD=$env:REFLEX_GAME_X_FLIGHT='1'
            $code=(Section 'function Use-Support(' 'function Send-Lead(').Replace('[ReflexCore.SharedControl.OraclePointer]::TapsLeft()','8')
            . ([scriptblock]::Create($code))
            function Emit($message) {$report.receipts+=@($message)}
            function Send-PrivateChoice($x,$y,$card,$keyCode=0) {
                if($card){$report.selected++;return}
                if($x -ne @(320,614)[$report.sent]){throw 'Wrong group for paired heal'}
                $report.sent++
            }
            function Read-Survey($step) {
                if($step -eq 11){
                    return @{aligned=$true;card=$true;x=595;y=514;stroke=100*$report.selected
                        stock=2-$report.sent;dim=$report.sent -eq 2 -and $case -ne 'unclear';shortcut=83}
                }
                $a=@(1,21,280,150,320,165)
                $b=@(2,27,630,260,614,239)
                if($case -eq 'near'){$b[4]=356;$b[5]=176}
                if($case -eq 'single'){$b=@(0,0,0,0,0,0)}
                return @{lanes=@($a,$b);front=$b;heal=1}
            }
            foreach($case in 'apart','near','single','unclear'){
                $battle=@{left=0;confirmed=0;stock=17;sealed=$true;liveLine=$true;closed=@{};support=0
                    generation=3;anchor=$anchor;clock=[Diagnostics.Stopwatch]::StartNew()
                    plan=@{deck=31;plan=@(1,2);radius=55}}
                $report=@{generation=3;seq=10;snapshot=$anchor;sent=0;selected=0;receipts=@()}
                Use-Support 11 $null 1
                $outcome=switch($case){'apart'{'relief 4 1 614 239 55 * 12'} 'unclear'{'relief 4 0 6'} default{'relief 4 0 5'}}
                if($report.sent -ne 1+[int]($case -in 'apart','unclear') -or $report.selected -ne 1 -or
                   $battle.support -ne 1+[int]($case -eq 'apart') -or $report.receipts.Count -ne 3 -or
                   $report.receipts[1] -notlike 'aid 4 1 320 165 55 * 12' -or $report.receipts[2] -notlike $outcome){
                    throw "Wrong paired heal $case ($($report.receipts))"
                }
            }
        }finally{$env:REFLEX_GAME_X_FLIGHT=$priorFlight;$env:REFLEX_GAME_X_HUD=$priorHud}
    }
    & {
        . ([scriptblock]::Create((Section 'function Read-PushWindow' 'function Send-AirColumn')))
        $battle.plan.heroes=$true
        $battle.plan.plan=@(@(639,283,12),@(241,151,3))
        $battle.damage=5
        function Observe-VillageDamage {
            if ($case -ne 'old-meter' -or $report.seq -eq 1) {$battle.meterFrame=$report.seq}
            $battle.sameMeter=$case -ne 'no-meter'
            if ($report.seq -gt 1) {$battle.damage=9}
            if ($report.sent) {$battle.damage=25} # Even an unconfirmed dispatch can coincide with damage.
        }
        function Read-Survey([int]$step) {
            if ($step -eq 3) {return @{front=@(2,24,336,173,345,179);alternate=1}}
            if ($step -ne 12) {throw 'Unexpected hero'}
            $battle.clock.ElapsedMilliseconds+=120
            $pose=1;$advice=4;$depth=34;$side=1;$issue=0;$alt=0
            if ($case -eq 'pressure' -or
                ($case -in 'old-meter','repeated-edge','shallow','new-lane','edge','brief' -and $report.seq -eq 1) -or
                ($case -eq 'repeated-edge' -and $report.seq -eq 3)) {$advice=1}
            if ($case -eq 'shallow' -and $report.seq -gt 1) {$depth=12}
            if ($case -eq 'new-lane' -and $report.seq -gt 1) {$advice=1;$alt=1}
            if ($case -eq 'boundary') {$depth=12}
            if ($case -eq 'moving' -and $report.seq -ge 2) {$depth=56}
            if ($case -eq 'active') {$pose=3}
            if ($case -eq 'unclear') {$pose=0;$issue=5}
            if ($case -eq 'blocked' -or ($case -eq 'blink' -and $report.seq -eq 1)) {$pose=0;$issue=1}
            if ($case -eq 'short' -and $report.seq -eq 1) {$pose=0;$issue=3}
            if ($case -in 'changed','flicker') {
                $advice=1
                if ($case -eq 'changed' -or $report.seq%2) {$alt=1}
            }
            if ($report.selected) {
                $pose=2
                if ($case -eq 'lost') {$advice=0;$depth=0}
                if ($case -eq 'retreat') {$depth=12}
                if ($case -eq 'cross') {$side=2}
                if ($case -eq 'not-selected') {$pose=1}
                if ($case -eq 'late-blink' -and $report.seq -eq 3) {$pose=0;$issue=1}
                if ($case -eq 'late-switch') {$advice=1;$alt=1}
                if ($case -eq 'moving-outline' -and $report.seq -eq 4) {$pose=0;$issue=4}
                if ($case -eq 'short-after-key' -and $report.seq -eq 4) {$pose=0;$issue=3}
            }
            if ($report.sent) {
                $pose=3
                if ($case -eq 'advance') {$depth=56}
                if ($case -eq 'mute') {$pose=4;$depth=12}
                if ($case -eq 'other-group') {$depth=56;$side=0}
                if ($case -eq 'no-health') {$pose=2}
                if ($case -eq 'no-motion') {$advice=0;$depth=0}
            }
            $keyCode=if ($case -eq 'changed-key' -and $report.seq -eq 1) {81} else {87}
            return @{seq=$report.seq;x=414;y=515;stance=$pose;issue=$issue;shortcut=$keyCode;health=@(0,0,0);alternate=$alt;corridors=@(@(4,34,1),@($advice,$depth,$side))}
        }
        function Send-PrivateChoice($x,$y,$card,$keyCode=0) {
            if ($card) {
                # A later ability press must target the portrait, never the hotkey.
                if ($keyCode -ne $(if ($report.sent -or $case -eq 'changed-key') {0} else {87})) {throw "Wrong hero key for $case ($keyCode)"}
                if ($x -ne 414 -or $y -ne 515) {throw 'Unbound hero card'}
                if ($case -eq 'moving' -and $report.seq -ne 2) {throw 'Lost an advancing screen'}
                if ($case -in 'blink','changed' -and $report.seq -ne 3) {throw 'Premature card choice'}
                if ($case -in 'edge','new-lane' -and $report.seq -ne 4) {throw 'Expected three new readings after exposure'}
                $report.selected++;return
            }
            if ($case -eq 'moving-outline' -and $report.seq -ne 6) {throw 'Stale selection vote'}
            if ($case -eq 'new-lane') {
                if ($x -ne 639 -or $y -ne 283 -or $report.seq -ne 6) {throw 'Lost the new post-burst route'}
            } elseif ($case -eq 'changed') {
                if ($x -ne 639 -or $y -ne 283 -or $report.seq -ne 5) {throw 'Wrong new route'}
            } elseif ($x -ne 241 -or $y -ne 151) {throw 'Unbound hero placement'}
            $report.sent++
        }
        # Losing one quadrant cannot authorize another action. A completed
        # reserve can still observe the original panel on the same stream.
        & {
            $savedFlight=$env:REFLEX_GAME_X_FLIGHT
            $savedTactics=$env:REFLEX_GAME_X_TACTICS
            try {
                $env:REFLEX_GAME_X_FLIGHT=$env:REFLEX_GAME_X_TACTICS='1'
                $code=Section 'function Send-AirColumn' 'function Follow-Reserve'
                . ([scriptblock]::Create($code.Replace('[ReflexCore.SharedControl.OraclePointer]::DisarmPointer()','$report.stops++')))
                $partial=$anchor.Clone()
                for($y=240;$y -lt 420;$y++){[array]::Clear($partial,4*($y*960+468),4*330)}
                if([ReadOnlyCapture]::SameField([ReadOnlyCapture]::Stationary($anchor,$partial))){throw 'Input still permitted'}
                function New-Observation {
                    if ($case -ne 'stale') {$report.seq++}
                    if ($case -eq 'changed') {$report.snapshot=$px}
                }
                function Confirm-FieldHud {return $case -ne 'lost'}
                function Read-PushWindow {
                    $phase.state=34
                    if($case -eq 'cancel'){$phase.state=5;throw 'Control stopped'}
                    throw 'View changed'
                }
                function Follow-Reserve {throw 'Sent reserve twice'}
                function Send-Lead {}
                function Emit {}
                function Use-Support($step) {if($step -in 9,11){throw 'Support resumed after loss'}}
                foreach ($case in 'valid','lost','changed','partial','stale','stream','cancel') {
                    $report=@{generation=3;seq=10;stops=0;snapshot=$partial}
                    $battle=@{clock=@{ElapsedMilliseconds=12000};generation=3;sealed=$true;anchor=$anchor;damage=40
                        stock=17;confirmed=0;left=0;plan=@{plan=@(@(610,290,13),@(245,166,2));choice=@(0,0,0);deck=31;reserve=2}}
                    if($case -eq 'partial'){
                        $battle.confirmed=1
                        if(Test-ScoreContinuity){throw 'Unconfirmed reserve entered score-only mode'}
                        continue
                    }
                    if($case -eq 'stream'){$report.generation++}
                    try{Send-AirColumn}
                    catch{
                        if($case -eq 'cancel' -and $_.Exception.Message -ceq 'Control stopped' -and !$report.stops){continue}
                        if($case -notin 'valid','cancel' -and $_.Exception.Message -ceq 'View changed' -and $report.stops -eq 1){continue}
                        throw
                    }
                    if($case -ne 'valid' -or $battle.sealed -or !$battle.scoreOnly -or
                        $report.stops -ne 1 -or $report.seq -ne 11){throw "Invalid score continuation $case"}
                }
            } finally {
                $env:REFLEX_GAME_X_FLIGHT=$savedFlight
                $env:REFLEX_GAME_X_TACTICS=$savedTactics
            }
        }
        # Run the real stop guard inside the reserve decision. A stub missed
        # PowerShell resolving a damage counter as the global stop time.
        $push = & {
            . ([scriptblock]::Create((Section '$ErrorActionPreference=' '$first=[Console]::ReadLine()')))
            . ([scriptblock]::Create((Section 'function Check-Stop {' 'function Check-Peer')))
            $inputGranted=$false
            $pausePath=$null
            $stop=$PSCommandPath
            $report.sent=$report.seq=0
            $battle.damage=8
            $choice=Read-PushWindow
            if ($choice.kind -ne 1 -or $choice.lane -ne 2) {throw 'Missed reserve response'}
            # Use this fixture's timestamp as a stop signal after an earlier
            # start. No write to the real stop file or desktop input.
            $script:stopBaselineUtc=[IO.File]::GetLastWriteTimeUtc($stop).AddTicks(-1)
            $phase.state=0
            $report.seq=0
            $battle.damage=8
            try {Read-PushWindow; throw 'Missed a new stop during the reserve decision'}
            catch {if ($phase.state -ne 5 -or $_.Exception.Message -cne 'Control stopped') {throw}}
            $choice
        }
        $battle.clock=@{ElapsedMilliseconds=0}
        $cancel=[pscustomobject]@{}
        $cancel|Add-Member ScriptMethod WaitOne {param($delay) return $false}
        function Emit([string]$message) {$report.receipts+=$message}
        foreach ($sample in @(
            @('unclear',0,0,'16 2'), @('blocked',0,0,'12 2'), @('short',0,0,'14 2'),
            @('changed-key',1,1,'0|follow 2 3 0'),
            @('moving-outline',1,1,'0|follow 2 3 0'), @('short-after-key',1,0,'14 2'),
            @('blink',1,1,'0|follow 2 3 0'), @('late-blink',1,0,'12 2'),
            @('changed',1,1,'0 2|follow 1 3 0'), @('flicker',0,0,'4'), @('late-switch',1,0,'4'),
            @('active',0,0,'2'), @('pressure',0,0,'4'), @('no-meter',0,0,'11'),
            @('boundary',0,0,'5'), @('moving',1,1,'0|follow 2 3 0'),
            @('edge',1,1,'0|follow 2 3 0'), @('new-lane',1,1,'0 2|follow 1 3 0'),
            @('repeated-edge',0,0,'4'), @('shallow',0,0,'4'), @('old-meter',0,0,'11'),
            @('lost',1,0,'3'), @('retreat',1,0,'7'), @('not-selected',1,0,'8'),
            @('cross',1,0,'7'), @('other-group',1,1,'0|follow 2 1 0'),
            @('no-health',1,1,'0|follow 2 0 0'), @('no-motion',1,1,'0|follow 2 1 0'),
            @('advance',1,1,'0|follow 2 2 0'), @('flat',1,1,'0|follow 2 3 0'), @('mute',1,1,'0|follow 2 4 1')
        )) {
            $case=$sample[0]
            $battle.closed=@{}
            $report.sent=$report.selected=$report.seq=0
            $report.receipts=@()
            Send-Vanguard $push 6
            $lane=if($case -in 'changed','new-lane'){1}else{2}
            $prefix=if ($sample[2] -and $case -ne 'changed-key') {'shortcut 6 87|'} else {''}
            if ($report.sent -ne $sample[2] -or $report.selected -ne $sample[1] -or
                ($report.receipts -join '|') -cne ($prefix+"vanguard $lane "+$sample[3])) {throw "Wrong decision for $case ($($report.receipts))"}
            $mode = switch ($case) {'advance'{2} 'mute'{5} 'no-health'{7} default{0}}
            if ([int]$battle.finishMode -ne $mode) {throw "Wrong follow-up context for $case"}
            $battle.finishMode=0
            try {Send-Vanguard $push 6;throw 'Repeated hero'}
            catch {if ($_.Exception.Message -cne 'Unbound hero') {throw}}
        }
        # A confirmed meter rise may precede the last stock read. Hold
        # the two clocks apart and alternate the best spell target.
        & {
            $battle=$battle.Clone()
            $report=$report.Clone()
            $battle.clock=@{ElapsedMilliseconds=33575}
            $battle.reserveStart=@{damage=9;at=31745;seq=10}
            $battle.damage=12
            $battle.meterFrame=11
            $battle.sameMeter=$true
            $report.seq=12
            function Observe-VillageDamage {
                if($report.seq -eq 14){$battle.meterFrame=14}
            }
            $block='ok'
            function Read-Survey([int]$step) {
                if($step -ne 3 -or $report.seq -gt 15){throw 'Lost reserve progress'}
                $battle.clock.ElapsedMilliseconds+=120
                $lane=1+$report.seq%2
                $cover=switch($block){
                    'swap' {$lane}
                    'missing' {0}
                    'outside' {3}
                    'type' {'2'}
                    default {2}
                }
                return @{seq=$report.seq;front=@($lane,42,335,184,340,185);screened=$cover;alternate=3-$lane}
            }
            $p=Read-PushWindow
            if($battle.reserveStart -or $p.kind -ne 1 -or $p.lane -ne 2 -or $report.seq -ne 14){throw 'Wrong cover behind the reserve'}
            foreach($block in 'gap','future','no-update','weak','swap','missing','outside','type'){
                $battle.clock.ElapsedMilliseconds=33575
                $battle.reserveStart=@{damage=9;at=31745;seq=10}
                $battle.meterFrame=11
                $battle.sameMeter=$true
                $report.seq=12
                if($block -eq 'gap'){$battle.reserveStart.at=20000}
                if($block -eq 'future'){$battle.reserveStart.seq=13}
                if($block -eq 'no-update'){$battle.sameMeter=$false}
                if($block -eq 'weak'){$battle.reserveStart.damage=12}
                try { $null=Read-PushWindow;throw "Stale opening for $block" }
                catch { if($_.Exception.Message -cne 'Lost reserve progress'){throw} }
            }
        }
        # A rising approach can win the race with healing. Probe failure
        # never sends a key. Health and identity vetoes survive the spell.
        & {
            $battle=$battle.Clone()
            $report=$report.Clone()
            . ([scriptblock]::Create((Section 'function Send-FrontSupport' 'function Send-AirColumn').Replace('[ReflexCore.SharedControl.OraclePointer]::TapsLeft()','24')))
            function Use-Support($step,$entry,$limit) {
                if($step -ne 11 -or $entry -or $limit -ne 1){throw 'Wrong support order'}
                Emit 'heal'
            }
            foreach($test in @(
                @('flat',1,1,'push 2 1 3|shortcut 6 87|vanguard 2 0|follow 2 3 0|heal'),
                @('brief',1,1,'push 2 1 2|heal|shortcut 6 87|vanguard 2 0|follow 2 3 0'),
                @('pressure',0,0,'push 2 1 2|heal|vanguard 2 4'),
                @('short',0,0,'push 2 1 2|heal|vanguard 2 14 2'),
                @('late-switch',1,0,'push 2 1 3|vanguard 2 4|heal'),
                @('retreat',1,0,'push 2 1 3|vanguard 2 7|heal')
            )){
                $case=$test[0]
                $battle.closed=@{}
                $battle.clock=@{ElapsedMilliseconds=0}
                $report.sent=$report.selected=$report.seq=0
                $report.receipts=@()
                Send-FrontSupport $push
                if($report.selected -ne $test[1] -or $report.sent -ne $test[2] -or
                   ($report.receipts -join '|') -cne $test[3]){throw "Unexpected support choice for $case ($($report.receipts))"}
            }
        }
        # Once the busy approach has been abandoned, the initial progress
        # and all prior votes expire. A new advance can open a fresh route.
        & {
            $battle=$battle.Clone()
            $report=$report.Clone()
            $action='Here'
            function Observe-VillageDamage {
                $battle.sameMeter=$true
                if($case -ne 'no-sample' -or $report.seq -le 3){$battle.meterFrame=$report.seq}
                if($case -ne 'flat' -and $report.seq -ge 5){$battle.damage=13}
            }
            function Read-Survey([int]$step) {
                if($step -ne 12){throw 'Wrong card'}
                $i=$report.seq
                $battle.clock.ElapsedMilliseconds+=150
                $pose=1;$advice=if($i -le 4){1}else{4}
                $key=81;$issue=0;$alt=0
                if($i -gt 4){
                    switch($case){
                        'busy' {$advice=1}
                        'lost' {$pose=0;$issue=3}
                        'deployed' {$pose=3}
                        'switch' {if($i%2){$key=87}}
                        'expired' {$battle.clock.ElapsedMilliseconds=94001}
                        'redirect' {if(!$report.selected){$advice=1;$alt=1}}
                        'late' {if($i -le 15){$advice=1}}
                    }
                }
                if($report.selected){
                    $pose=2
                    if($case -eq 'blocked'){ $advice=1 }
                }
                if($report.sent){$pose=3}
                return @{seq=$i;x=414;y=515;stance=$pose;issue=$issue;shortcut=$key;health=@(0,0,0);
                         alternate=$alt;corridors=@(@(4,34,1),@($advice,34,1))}
            }
            function Send-PrivateChoice($x,$y,$card,$keyCode=0) {
                if($card){
                    $min=if($case -eq 'late'){18}else{7}
                    if($keyCode -ne 81 -or $report.seq -lt $min -or $report.selected){throw "Early or duplicate shortcut for $case"}
                    $report.selected=$report.seq
                    return
                }
                $target=if($case -eq 'redirect'){639}else{241}
                if($x -ne $target -or $report.sent -or $report.seq -lt $report.selected+2){throw 'Unconfirmed cover'}
                $report.sent++
            }
            foreach($case in 'advance','redirect','late','flat','busy','lost','deployed','switch','no-sample','expired','blocked'){
                $battle.closed=@{}
                $battle.clock=@{ElapsedMilliseconds=34000}
                $battle.damage=9
                $battle.sameMeter=$true
                $battle.meterFrame=0
                $report.sent=$report.selected=$report.seq=0
                $report.receipts=@()
                Send-Vanguard $push 7
                $expected=$case -in 'advance','redirect','late'
                if($report.receipts[0] -cne 'escort 2' -or [bool]$report.selected -ne ($expected -or $case -eq 'blocked') -or
                   [bool]$report.sent -ne $expected -or $battle.clock.ElapsedMilliseconds -gt 47500 -and $case -ne 'expired'){
                   throw "Bad new approach for $case ($($report.receipts))"
                }
            }
        }
        # Reuse the actual commander. Only the observations, time and input
        # counter are simulated. A press never implies a confirmed effect.
        & {
            $battle=$battle.Clone()
            $report=$report.Clone()
            $battle.clock=@{ElapsedMilliseconds=0}
            $saved=$env:REFLEX_GAME_X_ABILITY
            $savedGroup=$env:REFLEX_GAME_X_FORMATION
            $env:REFLEX_GAME_X_FORMATION='1'
            $env:REFLEX_GAME_X_ABILITY='1'
            $action='Here'
            try {
                foreach($trial in @(
                    @('drop',1,'4 34 24|guard 2 5'),
                    @('fast-fall',1,'4 34 17|guard 2 5'),
                    @('brief-fall',0,'1'), @('stale-peer',0,'1'),
                    @('uncertain',1,'4 34 24|guard 2 6'),
                    @('healed',0,'1'), @('same',0,'1'), @('no-meter',0,'1'),
                    @('moved',0,'2'), @('faded',0,'3'), @('expired',0,'1')
                )){
                    $case='flat'
                    $battle.closed=@{}
                    $battle.clock.ElapsedMilliseconds=0
                    $battle.heroGuard=$null
                    $report.sent=$report.selected=$report.seq=0
                    $report.receipts=@()
                    Send-Vanguard $push 6
                    if(!$battle.heroGuard -or $report.sent -ne 1 -or $report.selected -ne 1){throw 'Missing deployed hero'}
                    $scriptCase=$trial[0]
                    if($scriptCase -eq 'expired'){$battle.clock.ElapsedMilliseconds=108000}
                    & {
                        $report.samples=0
                        $report.checks=@()
                        function Check-Peer { $report.checks+=$report.samples }
                        function Read-Survey([int]$step) {
                            if($step -ne 23){throw 'Unexpected ability probe'}
                            $report.samples++
                            $battle.clock.ElapsedMilliseconds+=120
                            $hp=@(34,24,1)
                            $pose=3;$x=414
                            if($scriptCase -eq 'same' -or ($scriptCase -eq 'healed' -and $report.samples -gt 2)){$hp=@(34,32,0)}
                            if($scriptCase -in 'fast-fall','brief-fall','stale-peer'){
                                # Rust has already seen three aligned low samples
                                # when it first raises risk. Keep only two such
                                # frames before the last 16 pixels disappear.
                                $offset=if($scriptCase -eq 'stale-peer'){21}else{0}
                                $i=$report.samples-$offset
                                $hp=@(34,30,0)
                                if($i -eq 2){$hp=@(34,21,1)}
                                if($i -eq 3 -and $scriptCase -ne 'brief-fall'){$hp=@(34,17,1)}
                                if($i -gt 3){$hp=@(0,0,0);$pose=0;$x=0}
                                if($report.selected -gt 1){$hp=@(0,0,0);$pose=4;$x=414}
                            }
                            if($scriptCase -eq 'moved'){$x=422}
                            if($scriptCase -eq 'faded' -or ($scriptCase -eq 'drop' -and $report.selected -gt 1)){$pose=4;$hp=@(0,0,0)}
                            $y=if($pose){515}else{0}
                            return @{seq=$report.seq;bars=@((@(2,$pose,$x,$y)+$hp),@(1,0,0,0,0,0,0),@(4,0,0,0,0,0,0),@(3,0,0,0,0,0,0))}
                        }
                        $case=$scriptCase
                        Watch-Ability 1
                        Watch-Ability 1
                    }
                    if($scriptCase -eq 'fast-fall' -and ($report.checks -join ',') -cne '1'){
                        throw 'Expected one owner check before the risk vote'
                    }
                    $want='guard 2 0|guard 2 '+$trial[2]
                    if($report.sent -ne 1 -or $report.selected -ne 1+$trial[1] -or
                        ($report.receipts -join '|') -cne ('shortcut 6 87|vanguard 2 0|follow 2 3 0|'+$want)){
                        throw "Ability state $scriptCase $($report.receipts)"
                    }
                }
                # A non-admitted card is even lower. It must not be used.
                # Observe the second hero first, then the primary after readback.
                foreach($groupCase in 'one','two','missing-primary'){
                    $limit=if($groupCase -eq 'two'){2}else{1}
                    $battle.closed=@{12=$true;20=$true}
                    $battle.clock.ElapsedMilliseconds=0
                    $battle.heroGuard=@{lane=2;x=414;y=515;at=0;seq=0}
                    $battle.members=@(@{lane=2;x=369;y=515;at=0;seq=0})
                    $battle.armyCards=$null
                    if($groupCase -eq 'missing-primary'){
                        $battle.heroGuard=$battle.members[0]
                        $battle.armyCards=@($null,$battle.heroGuard,$null,$null)
                        $battle.members=@()
                    }
                    $report.receipts=@()
                    $report.order=@()
                    $report.seq=0
                    $case='group'
                    & {
                        function Read-Survey([int]$step) {
                            if($step -ne 23){throw 'Expected shared watch'}
                            $battle.clock.ElapsedMilliseconds+=120
                            $lead=if($report.order -contains 414){@(2,4,414,515,0,0,0)}else{@(2,3,414,515,34,25,1)}
                            if($groupCase -eq 'missing-primary'){$lead=@(2,3,414,515,35,16,1)}
                            $other=if($report.order -contains 369){@(1,4,369,515,0,0,0)}else{@(1,3,369,515,35,22,1)}
                            return @{seq=$report.seq;bars=@($lead,$other,@(4,3,502,515,35,20,1),@(3,0,0,0,0,0,0))}
                        }
                        function Send-PrivateChoice($x,$y,$card,$keyCode=0) {
                            if(!$card -or $keyCode -or $y -ne 515){throw 'Expected portrait only'}
                            $report.order+=@($x)
                        }
                        Watch-Ability $limit
                        Watch-Ability $limit
                    }
                    $want='guard 2 0|guard 2 4 35 22 1|guard 2 5 1'
                    if($limit -eq 2){$want+='|guard 2 4 34 25 2|guard 2 5 2'}
                    if(($report.order -join ',') -cne ((@(369,414)|Select-Object -First $limit) -join ',') -or
                        ($report.receipts -join '|') -cne ($want+'|guard 2 1')){
                        throw "Wrong group protection $limit ($($report.receipts))"
                    }
                }
            } finally { $env:REFLEX_GAME_X_ABILITY=$saved; $env:REFLEX_GAME_X_FORMATION=$savedGroup }
        }
        # Reacquire the counter after a support selection. Only a stable
        # reading can send the single switch. A gap after it cannot replay it.
        & {
            . ([scriptblock]::Create((Section 'function Select-LeadCard' 'function Observe-VillageDamage')))
            function Get-CurrentStack {
                $report.seq++
                $stock=if($case -eq 'changed' -or ($case -eq 'lost' -and $report.sent)){14}
                    elseif($report.seq -in 1,4){-1}else{15}
                return @{card=$true;stock=$stock;stroke=80*$report.sent;x=239;y=513}
            }
            function Read-Stack($card) {return $card.stock}
            function Read-CardKey {return 1}
            function Send-PrivateChoice {if($report.seq -ne 3){throw 'Early or repeated switch'};$report.sent++}
            function Report-CardKey {$report.verified++}
            foreach($case in 'gap','changed','lost'){
                $phase=@{state=0};$battle=@{left=15;reselect=$true};$report=@{seq=0;sent=0;verified=0}
                try{Select-LeadCard}
                catch{
                    if($case -eq 'changed' -and !$report.sent -and $_.Exception.Message -ceq 'Changed inventory'){continue}
                    if($case -eq 'lost' -and $report.sent -eq 1 -and !$report.verified -and $_.Exception.Message -ceq 'No active card'){continue}
                    throw
                }
                if($case -ne 'gap' -or $report.seq -ne 6 -or $report.sent -ne 1 -or $report.verified -ne 1){
                    throw 'Accepted an unstable switch'
                }
            }
        }
        # Run the real owner with a scripted troop counter and an exposed
        # edge, no meter and no moving front. Only the cards can authorize
        # a hero. The last confirmed reserve entry wins over the main lane.
        & {
            $saved=@($env:REFLEX_GAME_X_FORMATION,$env:REFLEX_GAME_X_ABILITY,$env:REFLEX_GAME_X_TACTICS,$env:REFLEX_GAME_X_VANGUARD)
            try {
                $env:REFLEX_GAME_X_FORMATION=$env:REFLEX_GAME_X_ABILITY=$env:REFLEX_GAME_X_TACTICS=$env:REFLEX_GAME_X_VANGUARD='1'
                . ([scriptblock]::Create((Section 'function Send-AirColumn' 'function Follow-Reserve').Replace('[ReflexCore.SharedControl.OraclePointer]::TapsLeft()','24').Replace('[ReflexCore.SharedControl.OraclePointer]::DisarmPointer()','$report.stops++')))
                function Read-PushWindow {throw 'Waited for movement'}
                function Observe-VillageDamage {}
                function New-Observation {$report.seq++}
                function Use-Support($step) {if($step -eq 11){$report.heal=$report.sent}}
                function Send-Lead($entry,$count) {$battle.left-=$count;$battle.confirmed=$battle.left}
                function Follow-Reserve {
                    if($battle.left -ne 2){throw 'Missing main army'}
                    $battle.confirmed=$battle.left=0
                    $battle.lastLane=2
                }
                function Watch-Ability {
                    $report.watch=@(foreach($c in $battle.armyCards){if($c){$c.x}})
                }
                function Read-Survey([int]$step) {
                    $k=[array]::IndexOf(@(12,20,21,22),$step)
                    if($k -lt 0){throw 'Wrong card'}
                    $battle.clock.ElapsedMilliseconds+=98
                    $visible=$case -ne 'no-bar' -and !($case -eq 'gaps' -and $k -in 0,2)
                    $slot=if($case -eq 'no-mode' -and $k -eq 3){2}else{$k}
                    $omitted=[int]($case -eq 'fragment' -and $k -gt 0)
                    $stance=if($report.sent+$omitted -gt $slot -and $visible){3}elseif($report.selected -gt $slot -and $case -ne 'no-lift'){2}else{1}
                    if($case -eq 'already'){$stance=3}
                    $issue=0
                    if($k -eq 0 -and $stance -eq 2){
                        $report.lift++
                        if($case -eq 'fragment' -or ($case -eq 'flash' -and $report.lift -eq 2)){
                            $issue=3
                            $stance=0
                        }
                    }
                    $label=if($case -eq 'card'){@(87,0,70,69)[$k]}elseif($case -eq 'no-mode' -and $k -eq 2){0}else{@(87,81,82,69)[$k]}
                    return @{seq=$report.seq;x=@(414,369,502,458)[$k];y=515;stance=$stance;issue=$issue;alternate=0
                      hero=@(2,1,4,3)[$k];alert=$false;health=@(0,0,0);shortcut=$label
                      corridors=@(@(0,0,1),@(1,12,1))}
                }
                function Send-PrivateChoice($x,$y,$card,$keyCode=0) {
                    if($battle.left -or $battle.confirmed){throw 'Hero ahead of troops'}
                    $prior=$report.sent+[int]($case -eq 'fragment' -and $report.selected -gt 0)
                    if($card){
                        $target=if($case -eq 'no-mode'){@(414,369,458)[$prior]}else{@(414,369,502,458)[$prior]}
                        $wanted=if(!$prior){87}elseif($target -ne 502){0}elseif($case -eq 'card'){70}else{82}
                        if($prior -ne $report.selected -or $keyCode -ne $wanted -or $x -ne $target){throw 'Wrong key or portrait'}
                        $report.selected++
                    }else{
                        if($x -ne 241 -or $y -ne 151 -or $report.selected -ne $prior+1){throw 'Not behind reserve'}
                        $report.sent++
                    }
                }
                foreach($sample in @(@('Random','clear',4,4),@('Random','card',4,4),@('Random','no-mode',3,3),@('Here','clear',4,4),@('Here','no-lift',1,0),@('Random','no-bar',4,4),@('Here','gaps',4,4),@('Here','already',0,0),@('Here','flash',4,4),@('Random','fragment',4,3))){
                    $action=$sample[0];$case=$sample[1]
                    $battle=@{sealed=$true;left=17;confirmed=17;damage=-1;anchor=$anchor;generation=3;clock=@{ElapsedMilliseconds=12000}
                        plan=@{plan=@(@(639,283,12),@(241,151,3));choice=@(0,0,0);heroes=$true;deck=31}}
                    $report=@{generation=3;seq=10;snapshot=$anchor;sent=0;selected=0;lift=0;receipts=@()}
                    Send-AirColumn
                    if($report.selected -ne $sample[2] -or $report.sent -ne $sample[3] -or
                       $report.heal -ne $sample[3] -or $report.receipts -cnotcontains 'push 2 0 4'){
                       throw "Wrong army order $action $case ($($report.receipts))"
                    }
                    if($case -eq 'flash' -and $report.lift -ne 4){throw 'Expected two new votes after a transient fragment'}
                    if($case -eq 'fragment' -and (($report.watch -join ',') -cne '369,502,458' -or
                       $report.receipts -cnotcontains 'vanguard 2 14 2')){throw 'The held hero must not block or join its peers'}
                    if($case -in 'clear','card','no-mode'){
                        $mode=if($case -eq 'no-mode'){'hero 4 0 0 11'}elseif($case -eq 'card'){'hero 4 1 70'}else{'hero 4 1 82'}
                        foreach($expected in 'hero 1 1 0',$mode,'hero 3 1 0'){
                            if($report.receipts -cnotcontains $expected){throw "Missing mixed selection $expected"}
                        }
                    }
                    if($case -eq 'no-bar' -and ($report.watch -or $report.receipts -cnotcontains 'follow 2 0 0' -or
                       $report.receipts -cnotcontains 'hero 3 2 0')){throw 'Unconfirmed orders must not enable abilities'}
                    if($case -eq 'gaps' -and (($report.watch -join ',') -cne '369,458' -or
                       $report.receipts -cnotcontains 'hero 4 2 82')){throw 'Mixed readbacks must retain their own slots'}
                }
                $order=@(502,414,369,458)
                $action='Random'
                $case='line'
                function Follow-Reserve {throw 'Held part of the full line'}
                function Send-Lead($entry,$count) {
                    if($count -ne 17 -or $battle.left -ne 17){throw 'Split the measured line'}
                    $battle.confirmed=$battle.left=0
                }
                function Use-Support($step) {
                    if($battle.left -or $battle.confirmed -or $report.sent -ne 4-$skip){throw 'Interrupted the line or heroes'}
                    $report.order+=@($step)
                }
                function Send-PrivateChoice($x,$y,$card,$keyCode=0) {
                    if($battle.left -or $battle.confirmed){throw 'Hero ahead of line'}
                    if($card){
                        $n=$report.sent+$skip
                        if($x -ne $order[$n] -or $keyCode -ne @(82,0,0,0)[$n]){throw 'Wrong support order'}
                        $report.selected++
                    }else{
                        if($x -ne 639 -or $y -ne 283 -or $report.selected -ne $report.sent+1){throw 'Lost the center'}
                        $report.sent++
                    }
                }
                function Read-Survey([int]$step) {
                    $k=[array]::IndexOf(@(12,20,21,22),$step)
                    $battle.clock.ElapsedMilliseconds+=98
                    $stance=if($report.sent+$skip -gt $k -and $k -ge $skip){3}elseif($report.selected+$skip -gt $k -and $k -ge $skip){2}else{1}
                    $label=if($skip -and !$k){0}else{@(82,87,81,69)[$k]}
                    return @{seq=$report.seq;x=$order[$k];y=515;stance=$stance;issue=0;alternate=0
                      hero=@(4,2,1,3)[$k];alert=$false;health=@(0,0,0);shortcut=$label
                      corridors=@(@(0,0,1),@(1,12,1))}
                }
                foreach($skip in 0,1){
                    $drops=@(for($i=0;$i -lt 17;$i++){if($i%2){,@(610,341)}else{,@(639,283)}})
                    $battle=@{sealed=$true;stock=17;left=17;confirmed=17;damage=-1;anchor=$anchor;generation=3;clock=@{ElapsedMilliseconds=12000}
                        plan=@{plan=@(@(639,283,9),@(610,341,8));choice=@($skip,0,0);heroes=$true;deck=31;reserve=0;drops=$drops;widths=@(2,2)}}
                    $battle.line=Test-AirLine $battle.plan $battle.stock
                    $report=@{generation=3;seq=10;snapshot=$anchor;sent=0;selected=0;receipts=@();order=@()}
                    Send-AirColumn
                    $expected=if($skip){'8,10,11,9'}else{'10,8,11,9'}
                    if(($report.order -join ',') -cne $expected){throw 'Lost support timing after heroes'}
                    if($report.sent -ne 4-$skip -or $report.receipts -cnotcontains 'push 1 0 5' -or
                       (!$skip -and $report.receipts -cnotcontains 'shortcut 6 82') -or
                       ($skip -and $report.receipts -cnotcontains 'vanguard 1 11')){
                       throw "Wrong center deployment $skip ($($report.receipts))"
                    }
                    $drops[16]=@(610,341)
                    try{Test-AirLine $battle.plan 17;throw 'Accepted a detached handoff'}
                    catch{if($_.Exception.Message -cne 'Missing center handoff'){throw}}
                }
                # A transient portrait mismatch must not skip the next
                # hero, carry a stale selection vote or trigger a replay.
                & {
                    $battle=@{sealed=$true;armyLane=1;line=$true;stock=8;clock=@{ElapsedMilliseconds=12000}}
                    function Read-Vanguard {
                        $report.seq++
                        $battle.clock.ElapsedMilliseconds+=98
                        $moving=$report.seq -eq 2 -or $bad
                        return @{lane=1;seq=$report.seq;at=$battle.clock.ElapsedMilliseconds;x=540
                          state=if($moving){0}else{2};issue=if($moving){2}else{0}}
                    }
                    $selected=@{seq=0;x=540}
                    foreach($bad in $false,$true){
                        $report=@{seq=0}
                        $proof=Get-ArmyCard 1 $selected 1
                        if($bad){
                            if($proof.reason -ne 13){throw 'Persistent portrait mismatch accepted'}
                        }elseif($proof.reason -or $proof.card.seq -ne 4){throw 'Missing two fresh portrait votes'}
                    }
                    $report=@{seq=0}
                    if((Get-ArmyCard 1 $null 1).reason -ne 13 -or $report.seq -ne 1){throw 'Unselected drift'}
                }
                # A spent wide line may still read its final score. Losing
                # the peer, a fresh observation or the field must stop it.
                & {
                    $priorFlight=$env:REFLEX_GAME_X_FLIGHT
                    try{
                        $env:REFLEX_GAME_X_FLIGHT='1'
                        function Send-Lead {$battle.confirmed=$battle.left=0}
                        function Send-Vanguard {$battle.closed[12]=$true;$battle.armyCards=@($null,$null,$null,$null)}
                        function Send-Reinforcements {
                            $phase.state=if($reason -eq 'cancel'){5}else{32}
                            throw 'Capture stalled'
                        }
                        function Use-Support {throw 'Sent after score-only handoff'}
                        function New-Observation {if($reason -ne 'stale'){$report.seq++}}
                        function Confirm-FieldHud {return $reason -ne 'lost'}
                        foreach($reason in 'cancel','stale','lost','watch'){
                            $phase=@{state=0}
                            $battle=@{sealed=$true;line=$true;stock=8;left=8;confirmed=8;damage=4;anchor=$anchor;generation=3
                                plan=@{plan=@(,@(639,283,8));choice=@(0,0,0);heroes=$true;deck=15;reserve=0;widths=@(3,2)}}
                            $report=@{generation=3;seq=10;snapshot=$anchor;stops=0;receipts=@()}
                            try{Send-AirColumn}
                            catch {
                                if($reason -eq 'watch' -or $_.Exception.Message -cne 'Capture stalled' -or
                                    $report.stops -ne [int]($reason -ne 'cancel') -or $battle.lineStop){throw}
                                continue
                            }
                            if($reason -ne 'watch' -or $report.stops -ne 1 -or $report.seq -ne 12 -or
                                $battle.sealed -or $battle.lineStop -ne 1){throw "Wrong score handoff $reason"}
                        }
                    }finally{$env:REFLEX_GAME_X_FLIGHT=$priorFlight}
                }
            } finally {
                $env:REFLEX_GAME_X_FORMATION,$env:REFLEX_GAME_X_ABILITY,$env:REFLEX_GAME_X_TACTICS,$env:REFLEX_GAME_X_VANGUARD=$saved
            }
        }
        # Run the formation through the actual owner. The keys are deliberately
        # reassigned. A missing transition must end the sequence, not skip ahead.
        & {
            $battle=$battle.Clone()
            $report=$report.Clone()
            $saved=$env:REFLEX_GAME_X_FORMATION
            $env:REFLEX_GAME_X_FORMATION='1'
            $action='Here'
            try {
                function Read-Survey([int]$step) {
                    if ($step -notin 20,21,22) {throw 'Wrong wing card'}
                    $battle.clock.ElapsedMilliseconds+=98
                    $k=$step-20
                    $pose=if($report.sent -gt $k -and $case -ne 'lost-health'){3}elseif($report.selected -gt $k){2}else{1}
                    $advice=if($case -eq 'exposed' -and $pose -eq 2){1}else{4}
                    $key=if($case -eq 'missing'){0}else{@(82,69,81)[$k]}
                    return @{seq=$report.seq;x=367+44*$k;y=515;stance=$pose;hero=@(1,4,3)[$k]
                             shortcut=$key;alert=($case -eq 'danger');issue=0;alternate=0
                             corridors=@(@(4,34,1),@($advice,34,1))}
                }
                function Send-PrivateChoice($x,$y,$card,$keyCode=0) {
                    $k=$report.sent
                    if($card){
                        if($report.selected -ne $k -or $keyCode -ne @(82,69,81)[$k] -or $x -ne 367+44*$k){throw 'Wrong slot or repeated key'}
                        $report.selected++
                    }else{
                        if($report.selected -ne $k+1 -or $keyCode -or $x -ne 241 -or $y -ne 151){throw 'Off route'}
                        $report.sent++
                    }
                }
                foreach($inputCase in @(
                    @('ready',3,3,'hero 1 1 82|hero 4 1 69|hero 3 1 81'),
                    @('exposed',1,0,'hero 1 0 0'), @('lost-health',1,1,'hero 1 2 82'),
                    @('missing',0,0,'hero 1 0 0'), @('danger',0,0,'hero 1 0 0'), @('retreat',0,0,'')
                )){
                    $case=$inputCase[0]
                    $battle.closed=@{12=$true}
                    $battle.heroGuard=@{hp=@(33,31,0);lane=2}
                    $battle.clock=@{ElapsedMilliseconds=0}
                    $battle.finishMode=if($case -eq 'retreat'){5}else{0}
                    $report.sent=$report.selected=$report.seq=0
                    $report.receipts=@()
                    Send-Reinforcements 10
                    if($report.sent -ne $inputCase[2] -or $report.selected -ne $inputCase[1] -or
                        ($report.receipts -join '|') -cne $inputCase[3] -or ($battle.finishMode -eq 7) -ne ($case -eq 'lost-health')){
                        throw "Wrong reinforcement decision $case ($($report.receipts))"
                    }
                }
            } finally { $env:REFLEX_GAME_X_FORMATION=$saved }
        }
        # Replace only the host's tap budget. Selection, preflight, readback
        # and wire receipts come from the same functions as the live owner.
        $text=(Section 'function Use-Support(' 'function Send-Lead(').Replace('[ReflexCore.SharedControl.OraclePointer]::TapsLeft()','5')
        . ([scriptblock]::Create($text))
        function Observe-VillageDamage { $battle.sameMeter=$case -ne 'no-meter' }
        function Read-Survey([int]$step) {
            $battle.clock.ElapsedMilliseconds+=98
            $stock=2-$report.sent
            if ($case -eq 'no-drop') {$stock=2}
            $reading=@{seq=$report.seq;x=271;y=515;aligned=$true;card=$true;dim=(!$stock)
              stock=$stock;stroke=100*[int]$report.selected}
            if($case -eq 'keys'){$reading.shortcut=3}
            if($case -eq 'remapped'){$reading.shortcut=70}
            if($case -eq 'unreadable'){$reading.shortcut=4}
            if ($step -eq 9) {return $reading}
            if ($step -ne (13+$battle.finishMode)) {throw 'Wrong motion request'}
            $lane=if($report.sent -and $case -eq 'switch'){2}else{1}
            if ($report.sent -and $case -eq 'unstable') {$lane=1+$report.seq%2}
            $reading.finish=@($lane,34,1)
            if ($case -eq 'quiet') {$reading.finish=@(0,0,0)}
            if ($case -eq 'lost' -and $report.selected) {$reading.finish=@(0,0,0)}
            return $reading
        }
        function Send-PrivateChoice($x,$y,$card,$digit=0) {
            if ($card) {
                if ($digit -ne $(if($case -eq 'keys'){3}elseif($case -eq 'remapped'){70}else{0})){throw 'Unexpected selection'}
                if ($x -ne 271 -or $y -ne 515) {throw 'Wrong selection'}
                $report.selected++;return
            }
            $lane=if($report.sent -and $case -eq 'switch'){1}else{0}
            $p=$battle.plan.plan[$lane]
            if ($x -ne $p[0] -or $y -ne $p[1]) {throw 'Wrong follow-up entry'}
            $report.sent++
        }
        $flags=@('REFLEX_GAME_X_FLIGHT','REFLEX_GAME_X_TACTICS','REFLEX_GAME_X_FINISH','REFLEX_GAME_X_KEYS')
        $original=@{}
        try {
            foreach($key in $flags){$original[$key]=[Environment]::GetEnvironmentVariable($key);[Environment]::SetEnvironmentVariable($key,'1')}
            foreach($t in @(
                @('keys',0,1,2,'2 1 1 0 0'), @('remapped',0,1,2,'2 1 1 0 0'), @('unreadable',0,1,2,'2 1 1 0 0'),
                @('freeze',7,0,0,'0 0 0 7 7'), @('quiet',0,0,0,'0 0 0 0 2'),
                @('no-meter',0,0,0,'0 0 0 0 2'), @('lost',0,1,0,'0 0 0 0 5'),
                @('avoid',5,1,2,'2 1 1 5 0'), @('switch',1,1,2,'2 1 2 1 0'),
                @('unstable',0,1,1,'1 1 0 0 5'), @('no-drop',0,1,1,'0 0 0 0 6')
            )){
                $case=$t[0]
                $battle.finishMode=$t[1]
                $battle.finishLanes=@(0,0)
                $battle.closed=@{}
                $battle.support=$report.selected=$report.sent=0
                $report.receipts=@()
                Use-Support 9 $null 2
                $prefix=if($case -eq 'keys'){'shortcut 3|'}elseif($case -eq 'remapped'){'shortcut 3 70|'}else{''}
                if ($report.selected -ne $t[2] -or $report.sent -ne $t[3] -or
                    ($report.receipts -join '|') -cne ($prefix+'aid 2 '+$t[4])) {throw "Wrong pair for $case ($($report.receipts))"}
                if ((Send-Support 9 $null 2 5) -notin 1,7) {throw 'Reopened the pair'}
            }
        }finally{
            foreach($key in $original.Keys){[Environment]::SetEnvironmentVariable($key,$original[$key])}
        }
    }
} finally { $env:REFLEX_GAME_X_KEYS=$originalKeys;$cancel.Dispose() }
'PASS: compact counts, live damage, terminal totals, camera recovery, target tracking, charges, hero feedback and adaptive follow-up.'
