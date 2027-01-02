# Windows PowerShell, desktop .NET. No live window, input device or user preset is used.
[CmdletBinding()]
param([string]$Assembly)
$ErrorActionPreference = 'Stop'
if ($PSVersionTable.PSEdition -ne 'Desktop') { throw 'Use Windows PowerShell.' }
if (!$PSBoundParameters.ContainsKey('Assembly')) {
    $Assembly = Join-Path $PSScriptRoot '..\ui\bin\Release\net48\ReflexCore.Studio.dll'
}
$studio = [Reflection.Assembly]::LoadFrom((Resolve-Path -LiteralPath $Assembly).ProviderPath)
$flags = [Reflection.BindingFlags]'Static,Instance,Public,NonPublic'
function New-ReplayObject([string]$Name, [object[]]$Values = @()) {
    $type = $studio.GetType(('ReflexCore.Studio.' + $Name), $true)
    $ctor = $type.GetConstructors([Reflection.BindingFlags]'Public,NonPublic,Instance')[0]
    for ($i=0; $i -lt $Values.Count; $i++) { $Values[$i] = $Values[$i].PSObject.BaseObject }
    $ctor.Invoke($Values)
}
function Invoke-ReplayMember($Item, [string]$Name, [object[]]$Values = @()) {
    for ($i=0; $i -lt $Values.Count; $i++) { $Values[$i] = $Values[$i].PSObject.BaseObject }
    $Item.GetType().GetMethod($Name, $flags).Invoke($Item, $Values)
}
function Assert-Rejected([scriptblock]$Probe) {
    try { & $Probe }
    catch {
        if ($_.Exception.GetBaseException() -is [IO.InvalidDataException] -or
            $_.Exception.GetBaseException() -is [IO.IOException] -or
            $_.Exception.GetBaseException() -is [Security.Cryptography.CryptographicException]) { return }
        throw
    }
    throw 'Invalid replay accepted.'
}

# Old UIA values can outlive a closed Paint dialog or a completed editor
# drag. Only an observed change and a second matching sample may finish.
& {
    function Assert-Observation($Check, [int]$At, [bool]$Old, [string]$Expected, [int]$Delay=0) {
        $actual = Invoke-ReplayMember $Check Observe @($At,$Old)
        if ([string]$actual -cne $Expected -or ($Delay -and
            $Check.GetType().GetProperty('Delay',$flags).GetValue($Check) -ne $Delay)) {
            throw "Incorrect observation after $At ms ($actual, wanted $Expected)."
        }
    }
    $lag = New-ReplayObject ReplayChange
    Assert-Observation $lag 12000 $true Waiting 200
    Assert-Observation $lag 12200 $true Waiting 200
    Assert-Observation $lag 12400 $true Waiting 400
    Assert-Observation $lag 12800 $false Checking 200
    Assert-Observation $lag 13000 $false Confirmed
    $cancel = New-ReplayObject ReplayChange
    Assert-Observation $cancel 100 $true Waiting
    Assert-Observation $cancel 2500 $true Waiting
    Assert-Observation $cancel 2700 $true Unchanged
    Assert-Observation $cancel 3100 $false Unchanged
    $revert = New-ReplayObject ReplayChange
    Assert-Observation $revert 0 $false Checking
    Assert-Observation $revert 200 $true Conflict
    Assert-Observation $revert 400 $false Conflict
    $late = New-ReplayObject ReplayChange
    Assert-Observation $late 0 $true Waiting
    Assert-Observation $late 2700 $false Unchanged
}

# The gate can schedule reads only. An idle sample does not count again.
& {
    $next = $studio.GetType('ReflexCore.Studio.PendingReadback',$true).GetMethod('Next',$flags)
    foreach($ms in -1,0,999,1000,1999,2000,120000,120001){
        foreach($budget in 0,1,32,33){
            foreach($fresh in $false,$true){foreach($alternate in $false,$true){
                $expected = if($ms -lt 0 -or $ms -gt 120000 -or $budget -notin 1..32){'Stop'}
                    elseif($fresh -and $ms -lt 1000){'Wait'}
                    elseif($alternate -and $ms -ge 2000){'AlternateCheck'}
                    else{'Reobserve'}
                if($next.Invoke($null,@([long]$ms,$budget,$fresh,$alternate)).ToString() -cne $expected){
                    throw 'Unexpected pending observation decision.'
                }
            }}
        }
    }

    # The shared screen-only and file readback clock is exercised by
    # tests/replay_export/EvidenceCases.cs through ReplayEvidenceReceipt.
    Add-Type -AssemblyName System.Drawing
    $pixels = New-Object byte[] (120*80*4)
    $mask = [Drawing.RectangleF]::Empty
    function Sample { New-ReplayObject ReplayView @(120,80,$pixels,$mask) }
    $empty = Sample
    if(Invoke-ReplayMember $empty Matches @((Sample))){throw 'Blank view admitted'}
    foreach($i in 0..15){$pixels[4*(120*([int][math]::Floor($i/8)*10)+10*($i%8))]=192}
    $end = Sample
    if(!(Invoke-ReplayMember $end Matches @((Sample))) -or !(Invoke-ReplayMember $end DistinctFrom @($empty))){
        throw 'Distinct view lost'
    }
    if(Invoke-ReplayMember $end DistinctFrom @((Sample))){throw 'Already matched view authorized input'}
    $pixels[40]=0
    $wrong = Sample
    if(Invoke-ReplayMember $end Matches @($wrong)){throw 'One changed stable tile was ignored'}
    Assert-Rejected { Invoke-ReplayMember $end Matches @((New-ReplayObject ReplayView @(80,120,$pixels,$mask))) }
    $mask = [Drawing.RectangleF]::new(0.25,0.5,0.25,0.25)
    $button = Sample
    Assert-Rejected { Invoke-ReplayMember $end Matches @($button) }
    foreach($y in 40..59){foreach($x in 30..59){$pixels[4*(120*$y+$x)]=208}}
    if(!(Invoke-ReplayMember $button Matches @((Sample))) -or (Invoke-ReplayMember $button DistinctFrom @((Sample)))){
        throw 'Hover on a pushbutton changed the result'
    }
    $pixels[4*(120*40+60)]=208
    if(Invoke-ReplayMember $button Matches @((Sample))){throw 'Neighbour masked by button'}
}

$root = [IO.Path]::GetFullPath([IO.Path]::GetTempPath())
$leaf = 'rc-replay-' + [guid]::NewGuid().ToString('N')
$dir = Join-Path $root $leaf
Write-Host "Replay scratch $dir"
$null = New-Item -ItemType Directory -Path $dir
try {
    $export = [IO.Path]::Combine($dir,'export.txt')
    $remember = $studio.GetType('ReflexCore.Studio.ReplayOutput',$true).GetMethod('Remember',$flags)
    [IO.File]::WriteAllBytes($export,[byte[]]@())
    Assert-Rejected { $remember.Invoke($null,@($export)) }
    [IO.File]::WriteAllText($export,'record-A')
    $proof = $remember.Invoke($null,@($export))
    if(Invoke-ReplayMember $proof IsAbsent){throw 'A retained sample would look like a fresh export'}
    [IO.File]::Move($export,(Join-Path $dir 'sample.txt'))
    if(!(Invoke-ReplayMember $proof IsAbsent)){throw 'Missing export path was not available'}
    function Confirm-ReplayFile([string]$Text,[string]$Expected) {
        # Exercise the same bounded file reader as both Replay modes.
        $now = $studio.GetType('ReflexCore.Vision.VisionFrameInfo',$true).GetMethod('Now100ns',$flags)
        $start = $now.Invoke($null,$null)
        $type = $studio.GetType('ReflexCore.Studio.ReplayEvidenceReceipt',$true)
        $receipt = [Activator]::CreateInstance($type,$flags,$null,@([guid]::NewGuid(),$start),$null)
        $type = $studio.GetType('ReflexCore.Studio.ReplayFileReadback',$true)
        $reader = [Activator]::CreateInstance($type,$flags,$null,@($proof,$receipt,$null),$null)
        try {
            Invoke-ReplayMember $reader Poll @($start)
            if($receipt.File.ToString() -cne 'Pending'){throw 'One read confirmed an export'}
            [IO.File]::WriteAllText($export,'record-A')
            $timer = [Diagnostics.Stopwatch]::StartNew()
            $changed = $false
            do {
                Start-Sleep -Milliseconds 50
                if(!$changed -and $Expected -eq 'Mismatch' -and $timer.ElapsedMilliseconds -ge 950) {
                    [IO.File]::WriteAllText($export,$Text)
                    $changed = $true
                }
                $tick = $now.Invoke($null,$null)
                Invoke-ReplayMember $reader Poll @($tick)
                if($timer.ElapsedMilliseconds -lt 1250 -and $receipt.File.ToString() -ceq 'Confirmed'){
                    throw 'File matched before the observation span'
                }
            } while ($tick - $start -lt 55000000 -and $timer.ElapsedMilliseconds -lt 7000)
            if ($tick - $start -lt 55000000) { throw 'Readback clock did not advance.' }
            $observed = Invoke-ReplayMember $reader End @($tick)
            Invoke-ReplayMember $receipt Finish @($now.Invoke($null,$null),$false)
            $result = $receipt.File.ToString()
            if($result -cne $Expected -or [IO.File]::ReadAllText($export) -cne $Text){throw "Output readback: $result"}
            $current = $remember.Invoke($null,@($export))
            if(!$observed -or !(Invoke-ReplayMember $observed SameRevision @($current))) {
                throw 'The playback handoff lost the last stable revision.'
            }
        } finally { $reader.Dispose() }
    }
    Confirm-ReplayFile 'record-A' 'Confirmed'
    [IO.File]::Delete($export)
    Confirm-ReplayFile 'record-B' 'Mismatch'

    $store = New-ReplayObject ReplayStore @($dir)
    $lib = Invoke-ReplayMember $store Load
    if ($lib.Shortcuts -or $lib.Slots.Count -ne 5 -or $lib.Keys.Count -ne 8) { throw 'Wrong defaults.' }
    $lib.Keys[3] = 6
    Assert-Rejected { Invoke-ReplayMember $store Save @($lib) }
    $lib.Keys[3] = 4
    $lib.Shortcuts = $true
    $lib.Active = 2
    $lib.Slots[2].Name = 'Scroll and drag'
    $lib.Slots[2].Speed = 4
    Assert-Rejected { Invoke-ReplayMember $store Save @($lib) }
    $lib.Slots[2].Speed = 2
    $take = New-ReplayObject ReplayTake
    $take.App = 'A' * 64
    $take.Width = 1765
    $take.Height = 993
    $lib.Slots[2].Take = $take
    $ms = 0
    foreach ($op in 'Press','Move','Release','Wheel') {
        $s = New-ReplayObject ReplayStep
        $s.Op = $op
        $s.X = 882 + $ms
        $s.Y = 496
        $s.Ms = $ms
        $s.Surface = 1234
        if ($op -eq 'Wheel') { $s.Wheel = -120 }
        $take.Steps.Add($s)
        $ms += 60
    }
    if (!(Invoke-ReplayMember $take Fits @(960,540)) -or (Invoke-ReplayMember $take Fits @(900,600))) {
        throw 'Window fit mismatch.'
    }
    $map = $take.GetType().GetMethod('Map', $flags)
    foreach ($p in 0,882,1764) {
        $x = $map.Invoke($null, @($p,1765,960))
        if ($x -ne @{'0'=0;'882'=480;'1764'=959}["$p"]) { throw 'Position mapping failed.' }
    }
    if ((Invoke-ReplayMember $take SuggestedPace) -ne 1) { throw 'Unexpected timing for a new recording.' }
    $take.Missed[1] = 1
    if ((Invoke-ReplayMember $take SuggestedPace) -ne 0) { throw 'Slow timing was not suggested.' }
    $take.Worked[2] = 1
    if ((Invoke-ReplayMember $take SuggestedPace) -eq 2) { throw 'One vote should not speed up replay.' }
    $take.Worked[2] = 2
    if ((Invoke-ReplayMember $take SuggestedPace) -ne 2) { throw 'Feedback was ignored.' }
    $take.Steps[1].Surface = 0
    Assert-Rejected { Invoke-ReplayMember $store Save @($lib) }
    $take.Steps[1].Surface = 1234
    $take.Steps[2].Op = 'Move'
    Assert-Rejected { Invoke-ReplayMember $store Save @($lib) }
    $take.Steps[2].Op = 'Release'
    $take.Steps[1].X = 1765
    Assert-Rejected { Invoke-ReplayMember $store Save @($lib) }
    $take.Steps[1].X = 942
    $take.Steps[3].Ms = 120001
    Assert-Rejected { Invoke-ReplayMember $store Save @($lib) }
    $take.Steps[3].Ms = 180
    Invoke-ReplayMember $store Save @($lib)
    $file = Join-Path $dir 'replay-v1.bin'
    if ([Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($file)).Contains($lib.Slots[2].Name)) {
        throw 'Preset label persisted as plain text.'
    }
    $reader = New-ReplayObject ReplayStore @($dir)
    $copy = Invoke-ReplayMember $reader Load
    if ((Invoke-ReplayMember $copy LearningSummary) -notlike '1 recording*2 gestures*2 worked*1 missed') {
        throw 'Private demonstration summary is missing or inconsistent.'
    }
    if (!$copy.Shortcuts -or $copy.Slots[2].Speed -ne 2 -or $copy.Active -ne 2 -or $copy.Keys[3] -ne 4 -or
        $copy.Slots[2].Take.Steps[3].Wheel -ne -120 -or $copy.Slots[2].Take.Worked[2] -ne 2) {
        throw 'Round-trip failed.'
    }
    $original = (Get-FileHash $file).Hash
    $copy.Slots[2].Previous = $copy.Slots[2].Take
    $copy.Slots[2].Take = $null
    Invoke-ReplayMember $reader Save @($copy)
    if ((Get-FileHash "$file.previous").Hash -cne $original) { throw 'Rollback mismatch.' }
    Assert-Rejected { Invoke-ReplayMember $store Save @($lib) }
    $again = Invoke-ReplayMember $reader Load
    if ($again.Slots[2].Previous.Steps.Count -ne 4 -or $again.Slots[2].Take) { throw 'Replacement was lost.' }
    [IO.File]::WriteAllBytes($file, [byte[]](42,42,42))
    Assert-Rejected { Invoke-ReplayMember $reader Load }
    Assert-Rejected { Invoke-ReplayMember $reader Save @($lib) }
    # App lessons share the store implementation, never the preset file.
    # Reopen through a second reader before correcting a preference.
    $appStore = New-ReplayObject ReplayAppStore @($dir)
    $appMemory = Invoke-ReplayMember $appStore Load
    $kind = $studio.GetType('ReflexCore.Studio.ReplayAppAction', $true)
    $case = [Enum]::Parse($kind, 'MatchCase')
    $word = [Enum]::Parse($kind, 'WholeWord')
    foreach ($n in 1,2) {
        [void](Invoke-ReplayMember $appMemory Teach @($case,$true,5))
        [void](Invoke-ReplayMember $appMemory Teach @($word,$true,773))
    }
    Invoke-ReplayMember $appStore Save @($appMemory)
    $second = New-ReplayObject ReplayAppStore @($dir)
    $loaded = Invoke-ReplayMember $second Load
    if ($loaded.Entries.Count -ne 2 -or $loaded.Habits.Count -ne 2) { throw 'App lessons were lost.' }
    foreach ($n in 1,2) { [void](Invoke-ReplayMember $loaded Teach @($word,$true,5)) }
    Invoke-ReplayMember $second Save @($loaded)
    Assert-Rejected { Invoke-ReplayMember $appStore Save @($appMemory) }
    $latest = Invoke-ReplayMember $appStore Load
    $choice = @($latest.Entries, 5, $false)
    $pick = $latest.GetType().GetMethod('Choose',$flags).Invoke($latest,$choice)
    if (!$choice[2] -or $pick.Action -ne $word) { throw 'Correction did not survive reloading.' }
    Invoke-ReplayMember $latest Forget @($pick)
    Invoke-ReplayMember $appStore Save @($latest)
    $kept = Invoke-ReplayMember $second Load
    if ($kept.Entries.Count -ne 1 -or $kept.Entries[0].Action -ne $case -or $kept.Habits.Count -ne 1 -or
        (Test-Path -LiteralPath (Join-Path $dir 'replay-apps-v1.bin.previous'))) { throw 'Wrong app lesson retained.' }

    # Keep the published app file readable and byte-identical across navigation changes.
    $appFile = Join-Path $dir 'replay-apps-v1.bin'
    $navFile = Join-Path $dir 'replay-navigation-v1.bin'
    $appHash = (Get-FileHash -LiteralPath $appFile).Hash
    $navStore = Invoke-ReplayMember $appStore For @($dir,$true)
    $navigation = Invoke-ReplayMember $navStore Load
    if ($navigation.Sequence -ne 0 -or $navigation.Entries.Count -ne 0 -or (Test-Path -LiteralPath $navFile)) {
        throw 'Navigation lessons did not start independently.'
    }
    $settings = [Enum]::Parse($kind,'SettingsTab')
    $wrap = [Enum]::Parse($kind,'WrapSearch')
    $pair = Invoke-ReplayMember $navigation TeachPair @($settings,$true,$wrap,$true,5)
    Assert-Rejected { Invoke-ReplayMember $second Save @($navigation) }
    $ordinary = New-ReplayObject ReplayAppMemory
    [void](Invoke-ReplayMember $ordinary TeachPair @($case,$true,$settings,$true,0))
    Assert-Rejected { Invoke-ReplayMember $navStore Save @($ordinary) }
    Assert-Rejected { Invoke-ReplayMember $navigation Confirm @($pair,5,$true) }
    Invoke-ReplayMember $navigation Confirm @($pair,5,$false)
    [void](Invoke-ReplayMember $navigation TeachPair @($settings,$true,$wrap,$true,5))
    $left = [Enum]::Parse($kind,'LeftmostTab')
    $right = [Enum]::Parse($kind,'RightmostTab')
    [void](Invoke-ReplayMember $ordinary Teach @($left,$true,0))
    Assert-Rejected { Invoke-ReplayMember $second Save @($ordinary) }
    [void](Invoke-ReplayMember $navigation Teach @($left,$true,5))
    [void](Invoke-ReplayMember $navigation Teach @($right,$true,773))
    Invoke-ReplayMember $navStore Save @($navigation)
    $navReader = New-ReplayObject ReplayNavigationStore @($dir)
    $reopened = Invoke-ReplayMember $navReader Load
    $savedPair = $reopened.Entries[2]
    if ($reopened.Sequence -ne 4 -or $reopened.Entries.Count -ne 3 -or $reopened.Habits.Count -ne 0 -or
        $reopened.Entries[0].Action -ne $right -or $reopened.Entries[1].Action -ne $left -or
        $savedPair.Steps[0].Action -ne $settings -or $savedPair.Steps[0].State -ne $true -or
        $savedPair.Steps[1].Action -ne $wrap -or $savedPair.Steps[1].State -ne $true -or
        $savedPair.Demonstrations -ne 2 -or $savedPair.Verified -ne 1 -or $savedPair.SuggestedVerifications -ne 0) {
        throw 'Navigation lessons or their evidence did not survive reloading.'
    }
    Invoke-ReplayMember $reopened Forget @($reopened.Entries[0])
    Invoke-ReplayMember $navReader Save @($reopened)
    Assert-Rejected { Invoke-ReplayMember $navStore Save @($navigation) }
    $remaining = Invoke-ReplayMember $navStore Load
    $oldReader = Invoke-ReplayMember $appStore For @($dir,$false)
    $unchanged = Invoke-ReplayMember $oldReader Load
    if ($remaining.Entries.Count -ne 2 -or $remaining.Entries[0].Action -ne $left -or
        $remaining.Sequence -ne 4 -or $remaining.Habits.Count -ne 0 -or
        !(Test-Path -LiteralPath $navFile -PathType Leaf) -or (Test-Path -LiteralPath "$navFile.previous") -or
        $unchanged.Sequence -ne $kept.Sequence -or $unchanged.Entries[0].Action -ne $case -or
        (Get-FileHash -LiteralPath $appFile).Hash -cne $appHash) { throw 'Navigation and app histories overlapped.' }

    # The operation is explicit in the Calculator display. Never infer one
    # from a result alone or persist the original operands as a lookup table.
    & {
        $read = $studio.GetType('ReflexCore.Studio.ReplayCalculation',$true).GetMethod('Read',$flags)
        $example = $read.Invoke($null,@("Expression is 7 $([char]0xd7) 4 =", '28'))
        $ru = [regex]::Unescape('\u0412\u044b\u0440\u0430\u0436\u0435\u043d\u0438\u0435 \u2014 ')
        foreach ($sample in @(@("7 $([char]0x2212) 4 =", '3','14'), @('7 + 4 =','11','22'),
                              @("${ru}8 $([char]0xf7) 2 =", '4','9'), @('7 * 4 =','28','72'))) {
            $op = $read.Invoke($null,@($sample[0],$sample[1]))
            if (!$op -or (Invoke-ReplayMember $op Apply @('18')) -cne $sample[2]) { throw 'Operation did not transfer.' }
        }
        foreach ($bad in '28','7 * 4','07 * 4 =','7.0 * 4 =','7 * 4 + 0 =','7 * 4% =',
                         '28 + 0 =','28 / 0 =','28028 - 28000 =','2 8 + 0 =','7 * 3 =','-7 * -4 =','') {
            if ($read.Invoke($null,@($bad,'28'))) { throw 'Invalid calculation demonstration.' }
        }
        $divide = $read.Invoke($null,@('8 / 2 =','4'))
        $options = $read.DeclaringType.GetMethod('Candidates',$flags)
        $infer = $read.DeclaringType.GetMethod('Infer',$flags)
        if ($options.Invoke($null,@('36','18')).Length -ne 2) { throw 'Ambiguous example lost an alternative.' }
        foreach ($sample in @(@('36','18','72','36','144','72'), @('36','18','72','54','144','126'),
                              @('20','40','4','24','11','31'), @('20','40','4','8','11','22'),
                              @('12','9','24','18','36','27'), @('12','9','24','21','36','33'),
                              @('12','15','24','30','36','45'), @('12','4','24','8','36','12'),
                              @('800000000','600000000','24','18','400000000','300000000'))) {
            $op = $infer.Invoke($null,$sample[0..3])
            $reverse = $infer.Invoke($null,($sample[2,3,0,1]))
            if (!$op -or !(Invoke-ReplayMember $op Same @($reverse)) -or
                (Invoke-ReplayMember $op Apply @($sample[4])) -cne $sample[5]) { throw 'Two examples did not generalize.' }
        }
        foreach ($bad in @(@('36','18','36','18'), @('36','18','36','24'), @('36','18','72','37'),
                           @('036','18','72','36'), @('36','18','72','036'), @('36','18','0','0'),
                           @('4','4','8','8'), @('4','-2','9','3'), @('1','1000','2','2000'),
                           @('1000000000','500000000','36','18'), @('12','9','24','19'),
                           @('3','2','6','4'), @('100','9','200','18'), @('100','801','200','1602'))) {
            if ($infer.Invoke($null,$bad)) { throw 'Unsupported or conflicting number pairs were accepted.' }
        }
        $minus = $read.Invoke($null,@('7 - 4 =','3'))
        $paint = $studio.GetType('ReflexCore.Studio.ReplayAppSurface+PaintScale',$true)
        $appPrompt = $studio.GetType('ReflexCore.Studio.StudioWindow+ReplayDesk',$true).GetMethod('AppRequest',$flags)
        foreach ($sample in @('  Size from text  ','SizeFromText'),@('Resize Paint from selection','SizeFromText'),
            @('Size by file','SizeByFile'),@('Resize by file code','SizeByFile'),@('Size by file and save','None'),
            @('Next size','NextSize'),@('Next size and save','None'),@('Size from text 200x100','None')) {
            if ([string]$appPrompt.Invoke($null,@($sample[0])) -cne $sample[1]) { throw 'Incorrect Paint request route.' }
        }
        $canvas = $paint.GetMethod('Parse',$flags)
        $scale = $paint.GetMethod('Scale',$flags)
        $ratio = $studio.GetType('ReflexCore.Studio.ReplayCalculation',$true).GetMethod('FromPercent',$flags)
        $first = $canvas.Invoke($null,@("320 $([char]0xd7) 180px"))
        $second = $scale.Invoke($null,@($first,$example))
        $check = $studio.GetType('ReflexCore.Studio.ReplayAppSurface+PaintScale+ResultCheck',$true)
        $describe = $check.GetMethod('Describe',[Reflection.BindingFlags]'Static,NonPublic')
        foreach ($sample in @($first,'Still at the original size'),@($second,'Matches the requested size'),
            @([Drawing.Size]::new($second.Width,$first.Height),'Different size')) {
            $message = $describe.Invoke($null,@($sample[0],$first,$second))
            if (!$message.StartsWith($sample[1]) -or !$message.EndsWith('Read only. History unchanged.')) {
                throw 'An interrupted Paint action cannot earn a verified change.'
            }
        }
        if ($second.Width -ne 1280 -or $second.Height -ne 720 -or
            !$scale.Invoke($null,@($second,$divide)).Equals([Drawing.Size]::new(640,360))) { throw 'Paint scale.' }
        foreach ($size in '12x34','0x20','100%','2, 4px',"12 $([char]0xd7) 13","0 $([char]0xd7) 7px") {
            if (!$canvas.Invoke($null,@($size)).IsEmpty) { throw 'Mistook a coordinate or zoom for the canvas.' }
        }
        # A selected brief is input only. It cannot replace Paint's own status readback.
        $requested = $paint.GetMethod('Requested',$flags)
        $fit = $paint.GetMethod('Fit',$flags)
        $wholeSize = $paint.GetMethod('WholeSize',$flags)
        $desired = [Drawing.Size]::new(324,162)
        foreach ($sample in '324x162','324 X 162px',"324 $([char]0xd7) 162 px`r`n","324$([char]0x445)162`n") {
            if (!$requested.Invoke($null,@($sample)).Equals($desired)) { throw 'Valid selected size rejected.' }
        }
        foreach ($bad in '0324x162','324 x 0','324 x 162 cm','324.0x162','324x162x2','324x162%','8193x12','8000x2001',
            "324x`n162","324x162`r`n`r`n","324x162`n540x270",(' ' * 33)) {
            if (!$requested.Invoke($null,@($bad)).IsEmpty) { throw 'Ambiguous or oversized image request.' }
        }
        foreach ($edge in @('1324x162',1),@('324x1620',0),@('324x162 cm',0),@('9.324x162',2),@("1$([char]0xd7)324x162",2)) {
            if ($wholeSize.Invoke($null,@($edge[0],$edge[1],($edge[1]+7)))) { throw 'Accepted a partial image size.' }
        }
        # A two-axis selection can look complete while the same line supplies a third axis.
        foreach ($axis in 'x','X',[char]0x445,[char]0x425,[char]0xd7,'*') {
            $prefix = "10 $axis  "
            $suffix = "$([char]0xa0)$axis 2"
            if ($wholeSize.Invoke($null,@(($prefix+'324x162'),$prefix.Length,($prefix.Length+7))) -or
                $wholeSize.Invoke($null,@(('324x162 px'+$suffix),0,10))) {
                throw 'Accepted a partial three-axis measurement.'
            }
        }
        if (!$wholeSize.Invoke($null,@('Box 324x162 px',4,14)) -or
            !$wholeSize.Invoke($null,@("x`n324x162 px`tx 2",2,12)) -or
            $wholeSize.Invoke($null,@((' '*8+'324x162'),8,15))) {
            throw 'Lost a normal label, crossed a row or column, or guessed across an unbounded gap.'
        }
        $original = [Drawing.Size]::new(270,135)
        if (!$wholeSize.Invoke($null,@("w 324x162`n",2,9)) -or
            !(Invoke-ReplayMember ($fit.Invoke($null,@($original,$desired))) Same @($ratio.Invoke($null,@(120)))) -or
            $null -ne $fit.Invoke($null,@($original,$original)) -or
            $null -ne $fit.Invoke($null,@($original,[Drawing.Size]::new(324,161))) -or
            $null -ne $fit.Invoke($null,@($original,[Drawing.Size]::new(320,160)))) { throw 'Incorrect size-to-rule transfer.' }
        foreach ($percent in 10,20,50,75,120,125,200,800) {
            $basis = [Drawing.Size]::new(200,100)
            $rule = $ratio.Invoke($null,@($percent))
            $goal = $scale.Invoke($null,@($basis,$rule))
            if (!(Invoke-ReplayMember ($fit.Invoke($null,@($basis,$goal))) Same @($rule))) { throw 'Size round trip failed.' }
        }
        foreach ($value in -1,0,9,100,801,900) {
            if ($null -ne $ratio.Invoke($null,@($value))) { throw 'Ambiguous or unsupported ratio.' }
        }
        foreach ($value in 10,20,24,25,49,50,75,99,101,125,150,200,799,800) {
            $rule = $ratio.Invoke($null,@($value))
            $learned = $infer.Invoke($null,@('100',[string]$value,'200',[string](2*$value)))
            if (!$rule -or (Invoke-ReplayMember $rule get_ScalePercent) -ne $value -or
                !(Invoke-ReplayMember $rule Same @($learned))) { throw "Different scale for $value%." }
        }
        $threeQuarters = $ratio.Invoke($null,@(75))
        $number = $read.DeclaringType.GetMethod('SelectedNumber',$flags)
        foreach ($ending in '',"`r","`n","`r`n") {
            if ($number.Invoke($null,@("123456789$ending")) -cne '123456789') { throw 'Whole numeric line rejected.' }
        }
        foreach ($bad in '',"`n","35`r`n`r`n","15`n5","35 `r","`n35","035`r","35.5`n",'1234567890') {
            if ($null -ne $number.Invoke($null,@($bad))) { throw 'Non-numeric or multiple lines accepted.' }
        }
        if ((Invoke-ReplayMember $threeQuarters FailureHint @('35')) -notlike '*multiple of 4 *' -or
            (Invoke-ReplayMember $divide FailureHint @('7')) -notlike '*multiple of 2 *' -or
            (Invoke-ReplayMember $minus FailureHint @('3')) -like '*multiple*') { throw 'Incorrect numeric guidance.' }
        if ($options.Invoke($null,@('12','9')).Length -ne 2 -or
            (Invoke-ReplayMember $threeQuarters get_Label) -cne '75%' -or
            !$scale.Invoke($null,@($first,$threeQuarters)).Equals([Drawing.Size]::new(240,135)) -or
            !$scale.Invoke($null,@([Drawing.Size]::new(320,181),$threeQuarters)).IsEmpty -or
            $null -ne (Invoke-ReplayMember $threeQuarters Apply @('35')) -or
            $null -ne (Invoke-ReplayMember ($ratio.Invoke($null,@(150))) Apply @('800000000'))) { throw 'Inexact or overflowing percent.' }
        $half = $ratio.Invoke($null,@(50))
        if (!(Invoke-ReplayMember $half Same @($divide)) -or
            (Invoke-ReplayMember $half Apply @('72')) -cne '36' -or
            !$scale.Invoke($null,@([Drawing.Size]::new(1024,577),$half)).IsEmpty -or
            !$scale.Invoke($null,@([Drawing.Size]::new(2000,2000),$example)).IsEmpty -or
            !$scale.Invoke($null,@([Drawing.Size]::new(2049,10),$example)).IsEmpty -or
            !$scale.Invoke($null,@($first,$minus)).IsEmpty) { throw 'Unsafe or inexact resize.' }
        if ($null -ne (Invoke-ReplayMember $divide Apply @('7')) -or $null -ne (Invoke-ReplayMember $minus Apply @('3')) -or
            (Invoke-ReplayMember $minus Apply @('4')) -cne '0') { throw 'Inexact or signed calculation.' }
        foreach ($bad in '036','-1','1.2','2 5','250000000','1e2','') {
            if ($null -ne (Invoke-ReplayMember $example Apply @($bad))) { throw 'Ambiguous or oversized calculation.' }
        }
        $operations = New-ReplayObject ReplayCalculationStore @($dir)
        $empty = Invoke-ReplayMember $operations Load
        $fraction = Invoke-ReplayMember $operations Replace @($empty,$threeQuarters)
        $loaded = Invoke-ReplayMember $operations Load
        if (!(Invoke-ReplayMember $fraction Same @($loaded)) -or $loaded.Version -ne 2 -or
            (Invoke-ReplayMember $loaded Apply @('36')) -cne '27') { throw 'Percentage was lost on reload.' }
        foreach ($alias in 9,10,25,50,100,200,801) {
            $loaded.Operand = $alias
            Assert-Rejected { Invoke-ReplayMember $operations Replace @($fraction,$loaded) }
        }
        $loaded.Operand = 75
        $loaded.Version = 1
        Assert-Rejected { Invoke-ReplayMember $operations Replace @($fraction,$loaded) }
        $stored = Invoke-ReplayMember $operations Replace @($fraction,$example)
        $another = New-ReplayObject ReplayCalculationStore @($dir)
        $current = Invoke-ReplayMember $another Load
        if (!(Invoke-ReplayMember $stored Same @($current)) -or (Invoke-ReplayMember $current Apply @('36')) -cne '144' -or
            [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes((Join-Path $dir 'replay-calculation-v1.bin'))).Contains('Operand')) {
            throw 'Calculation storage round trip failed.'
        }
        Assert-Rejected { Invoke-ReplayMember $operations Replace @($empty,$minus) }
        $kind = $studio.GetType('ReflexCore.Studio.ReplayTextRequest+Input',$true)
        $make = $studio.GetType('ReflexCore.Studio.ReplayTextRequest',$true).GetMethod('Calculate',$flags)
        $req = $make.Invoke($null,@([Enum]::Parse($kind,'Selection'),$current.PSObject.BaseObject))
        $ctor = $studio.GetType('ReflexCore.Vision.VisionWindowSource',$true).GetConstructors($flags)[0]
        $src = $ctor.Invoke(@(18,[IntPtr]1,[long]100,'src'))
        $dest = $ctor.Invoke(@(18,[IntPtr]2,[long]100,'other'))
        # A demonstrated Calculator input can feed a numeric search directly.
        # Changing a live reader later still goes through the normal picker.
        $calc = $make.Invoke($null,@([Enum]::Parse($kind,'Calculator'),$current.PSObject.BaseObject))
        $typed = Invoke-ReplayMember $calc Bind @($src)
        $livePlan = Invoke-ReplayMember $typed Compose @((New-ReplayObject ReplayAppMemory))
        if ((Invoke-ReplayMember $livePlan LocateValue @('72.5 720 amount 72','72')).Item1 -ne 1 -or
            $typed.GetType().GetField('Calculation',$flags).GetValue($typed) -ne $current.PSObject.BaseObject) {
            throw 'Direct numeric lookup lost the saved operation.'
        }
        $bound = Invoke-ReplayMember $req Bind @($src)
        $plan = Invoke-ReplayMember $bound Compose @((New-ReplayObject ReplayAppMemory))
        $choice = Invoke-ReplayMember (New-ReplayObject ReplayMatchStore @($dir)) Load
        $plan = Invoke-ReplayMember $plan WithChoice @($choice)
        $copies = '72 | 18 | 72 | 18 | 72 | 720'
        $preferLast = Invoke-ReplayMember $plan WithChoice @((Invoke-ReplayMember $choice Update @($true)))
        if ($true -ne (Invoke-ReplayMember $plan CorrectionOf @($copies,'72',20,2)) -or
            $false -ne (Invoke-ReplayMember $preferLast CorrectionOf @($copies,'72',0,2))) {
            throw 'The other end of the current numeric lookup should be teachable.'
        }
        foreach ($at in 0,10,15,25) {
            if ($null -ne (Invoke-ReplayMember $plan CorrectionOf @($copies,'72',$at,2))) {
                throw 'Accepted the original, middle, unrelated or partial number as a correction.'
            }
        }
        $text = "172 -72 72% 72.8 .72 72px 72,00 A-72 72 000`nTotal 72."
        $hit = Invoke-ReplayMember $plan LocateValue @($text,'72')
        $file = [Enum]::Parse($kind,'ExplorerNumber')
        $swapped = Invoke-ReplayMember $plan ChangeInput @($file,$dest)
        if ($hit.Item1 -ne 1 -or $hit.Item2 -ne $text.LastIndexOf('72') -or $hit.Item3 -ne 2 -or
            (Invoke-ReplayMember $plan ChangeInput @($file,$src)) -or
            (Invoke-ReplayMember $plan ChangeInput @([Enum]::Parse($kind,'Calculator'),$dest)) -or
            !(Invoke-ReplayMember $swapped ChoiceCurrent @($dir))) { throw 'Incorrect numeric lookup or switch.' }
        $cleared = $another.GetType().GetMethod('Replace',$flags).Invoke($another,@($current.PSObject.BaseObject,$null))
        if ($cleared.Operator -or $cleared.Operand -or (Invoke-ReplayMember $swapped ChoiceCurrent @($dir)) -or
            (Test-Path -LiteralPath (Join-Path $dir 'replay-calculation-v1.bin.previous'))) { throw 'Forgotten rule survived.' }
        $null = Invoke-ReplayMember $another Replace @($cleared,$example)
        if (Invoke-ReplayMember $plan ChoiceCurrent @($dir)) { throw 'Saving the same operation revived an old approval.' }
    }

    # Independent examples in two contexts may serve a new request without
    # inventing a paired lesson or reinforcing what Replay selected itself.
    & {
        $parse = $studio.GetType('ReflexCore.Studio.ReplayTextRequest', $true).GetMethod('Parse', $flags)
        $lessons = New-ReplayObject ReplayAppMemory
        $quote = [regex]::Unescape('\u00abRETRY\u00bb')
        $show = [regex]::Unescape('\u041f\u043e\u043a\u0430\u0436\u0438 \u043f\u043e\u0441\u043b\u0435\u0434\u043d\u0435\u0435 ')
        $request = $parse.Invoke($null, @($show + $quote))
        foreach ($bad in 'Show last ""','Count "x" now','Show last "a" "b"','Count " x"',("Count " + $quote + '"'),
                          ('Count "' + ('x' * 97) + '"'),('Count "x' + [char]10 + 'y"')) {
            if ($null -ne $parse.Invoke($null, @($bad))) { throw 'Ambiguous document search accepted.' }
        }
        $text = [regex]::Unescape('RETRY RETRYING\r\nDoNotRETRY\rRETRY\nRetry')
        function Check-Match($plan, $inputText, $n, $at, $line) {
            $hit = Invoke-ReplayMember $plan Locate @($inputText)
            if ($hit.Item1 -ne $n -or $hit.Item2 -ne $at -or $hit.Item3 -ne $line) { throw "Unexpected match $hit" }
        }
        function Compose-Search($ask) { Invoke-ReplayMember $ask Compose @($lessons) }
        $demo = Compose-Search ($request.GetType().GetProperty('Demonstration',$flags).GetValue($null))
        $amounts = '136 | 36 | 36 | 360 | 36.5 | -36 | 36% | B-36'
        if ($false -ne (Invoke-ReplayMember $demo DirectionOf @($amounts,6,2)) -or
            $true -ne (Invoke-ReplayMember $demo DirectionOf @($amounts,11,2)) -or
            $null -ne (Invoke-ReplayMember $demo DirectionOf @($amounts,16,2)) -or
            $null -ne (Invoke-ReplayMember $demo DirectionOf @('36 | 360',0,2))) {
            throw 'The match lesson counted a numeric fragment as another answer.'
        }
        Check-Match (Compose-Search ($parse.Invoke($null, @('Count "36"')))) '36 | 360' 2 0 1
        $basic = Compose-Search $request
        Check-Match $basic $text 5 ($text.LastIndexOf('Retry')) 4
        [void](Invoke-ReplayMember $lessons Teach @($case,$true,5))
        Check-Match (Compose-Search $request) $text 4 ($text.LastIndexOf('RETRY')) 3
        [void](Invoke-ReplayMember $lessons Teach @($word,$true,773))
        $combined = Compose-Search $request
        Check-Match $combined $text 2 ($text.LastIndexOf('RETRY')) 3
        Check-Match $combined ('RETRY_' + 'RETRY' + [char]0x301 + ' RETRY2') 0 -1 0
        Check-Match $combined ('RETRY ' + ('RETRY2 ' * 128)) 1 0 1
        Check-Match (Compose-Search ($parse.Invoke($null, @('Show first "RETRY"')))) $text 2 0 1
        if ($lessons.Entries.Count -ne 2 -or $lessons.Sequence -ne 2 -or ($lessons.Entries | Where-Object Verified) -or
            (Invoke-ReplayMember $basic Current @($lessons))) { throw 'Search changed lessons or retained stale plan.' }
        [void](Invoke-ReplayMember $lessons Teach @($case,$false,5))
        if (Invoke-ReplayMember $combined Current @($lessons)) { throw 'Correction did not expire preview.' }
        Check-Match (Compose-Search $request) $text 3 ($text.LastIndexOf('Retry')) 4
        [void](Invoke-ReplayMember $lessons TeachPair @($case,$true,$word,$true,0))
        if ($null -ne (Compose-Search $request)) { throw 'Conflicting lessons silently combined.' }
        [void](Invoke-ReplayMember $lessons TeachPair @($case,$false,$word,$true,0))
        Check-Match (Compose-Search ($parse.Invoke($null, @('Count "[x]"')))) '[x] x [X]' 2 0 1
        $auto = Compose-Search ($parse.Invoke($null, @('Show "RETRY"')))
        $identity = $studio.GetType('ReflexCore.Vision.VisionWindowSource',$true).GetConstructors($flags)[0]
        $selection = Invoke-ReplayMember ($parse.Invoke($null, @('Find selection'))) Bind @(
            $identity.Invoke(@(18,[IntPtr]1,[long]100,'src')))
        $repeated = Compose-Search $selection
        if ($true -ne (Invoke-ReplayMember $repeated CorrectionOf @('fox FoX foxes','fox',4,3)) -or
            $null -ne (Invoke-ReplayMember $repeated CorrectionOf @('fox FoX foxes','fox',8,3)) -or
            $null -ne (Invoke-ReplayMember $auto CorrectionOf @('fox fox','fox',4,3))) {
            throw 'Live correction ignored its search options or accepted a standalone literal.'
        }
        $examples = 'fox fox fox'
        if ($false -ne (Invoke-ReplayMember $auto DirectionOf @($examples,0,3)) -or
            $true -ne (Invoke-ReplayMember $auto DirectionOf @($examples,8,3)) -or
            $null -ne (Invoke-ReplayMember $auto DirectionOf @($examples,4,3)) -or
            $null -ne (Invoke-ReplayMember $auto DirectionOf @($examples,1,2)) -or
            $null -ne (Invoke-ReplayMember $auto DirectionOf @('unique',0,6))) { throw 'Ambiguous match lesson.' }
        $pref = New-ReplayObject ReplayMatchStore @($dir)
        $empty = Invoke-ReplayMember $pref Load
        $lastChoice = Invoke-ReplayMember $pref Change @($empty,$true)
        $reopen = New-ReplayObject ReplayMatchStore @($dir)
        # A literal Last returns a lowercase decoy. A correction to an
        # interior result teaches only the order among complete codes.
        $codes = "RX-913 | waiting`nRX-913-A`nRX-913 | shipped`nRX-9130`nrx-913"
        $lookup = Invoke-ReplayMember $selection Compose @((New-ReplayObject ReplayAppMemory))
        $initial = Invoke-ReplayMember $lookup WithChoice @($lastChoice)
        $at = $codes.IndexOf('RX-913 | shipped')
        $wrong = Invoke-ReplayMember $initial LocateValue @($codes,'RX-913')
        if ($wrong.Item1 -ne 5 -or $wrong.Item3 -ne 5 -or
            $true -ne (Invoke-ReplayMember $initial CodeCorrection @($codes,'RX-913',$at,6)) -or
            $null -ne (Invoke-ReplayMember $repeated CodeCorrection @($codes,'RX-913',$at,6))) {
            throw 'Lost the exact identifier correction or overrode an explicit option.'
        }
        foreach ($skip in 0,$codes.IndexOf('RX-913-A'),$codes.IndexOf('RX-9130'),$codes.IndexOf('rx-913')) {
            if ($null -ne (Invoke-ReplayMember $initial CodeCorrection @($codes,'RX-913',$skip,6))) {
                throw 'Ordinary edge, partial code or wrong case taught a code lesson.'
            }
        }
        foreach ($id in '9','abc','A-','1-3','AB/30','1.2','A 42',('A' * 32 + '1')) {
            if (Invoke-ReplayMember $initial CanCorrectCode @($id)) { throw 'Unrelated search classified as an identifier.' }
        }
        $savedCode = Invoke-ReplayMember $pref ChangeCode @($lastChoice,$true)
        # A file label supplies the complete code. Ignore general Last and
        # case-insensitive editor choices until an exact-code order exists.
        function From-FileCode([string]$task, $choice) {
            $request = Invoke-ReplayMember ($parse.Invoke($null,@($task))) Bind @(
                $identity.Invoke(@(18,[IntPtr]3,[long]100,'src')))
            Invoke-ReplayMember (Compose-Search $request) WithChoice @($choice)
        }
        $status = From-FileCode 'Find file status' $lastChoice
        $rows = "ready | B-43`nignore | b-43`nignore | B-430`nB-43 ; sent today`nignore | B-43-1"
        $where = $rows.IndexOf('sent today')
        $key = Invoke-ReplayMember $status LocateValue @($rows,'B-43')
        if ($key.Item1 -ne 2 -or $key.Item3 -ne 1 -or !(Invoke-ReplayMember $status NeedsOrder @(2)) -or
            $false -ne (Invoke-ReplayMember $status CodeCorrection @($rows,'B-43',0,5)) -or
            $true -ne (Invoke-ReplayMember $status CodeCorrection @($rows,'B-43',$where,10)) -or
            $null -ne (Invoke-ReplayMember $status CodeCorrection @($rows,'B-43',$where,4)) -or
            $null -ne (Invoke-ReplayMember $status CodeCorrection @($rows,'B-43',$rows.IndexOf('ignore'),6)) -or
            $null -ne (Invoke-ReplayMember $status CodeCorrection @("B-43 | ok`nB-43 | bad | row",'B-43',10,4))) {
            throw 'An ambiguous status silently chose a record or learned an invalid correction.'
        }
        $status = From-FileCode ([regex]::Unescape('\u0421\u0442\u0430\u0442\u0443\u0441 \u0444\u0430\u0439\u043b\u0430')) $savedCode
        $key = Invoke-ReplayMember $status LocateValue @($rows,'B-43')
        $span = Invoke-ReplayMember $status ResultRange @($rows,'B-43',$key.Item1,$key.Item2)
        if ($key.Item1 -ne 2 -or $key.Item3 -ne 4 -or (Invoke-ReplayMember $status NeedsOrder @(2)) -or
            $rows.Substring($span.Item1,$span.Item2) -cne 'sent today' -or
            $false -ne (Invoke-ReplayMember $status CodeCorrection @($rows,'B-43',0,5)) -or
            $null -ne (Invoke-ReplayMember $status CodeCorrection @($rows,'B-43',$where,10))) {
            throw 'An exact-code correction did not transfer to a status with reversed columns.'
        }
        # A correction on the status list transfers to a different code and
        # list. The code can be on the right, and only the other cell is a size.
        $sizeList = Invoke-ReplayMember $status UseAnswer @($identity.Invoke(@(19,[IntPtr]4,[long]101,'list')))
        $sizes = "Q-750 | 81x40`nQ-75 | 648x324`nq-75 | 648x324`n162x81 px | Q-75"
        $hit = Invoke-ReplayMember $sizeList LocateReference @($sizes,'Q-75')
        $cell = Invoke-ReplayMember $sizeList ResultRange @($sizes,'Q-75',$hit.Item1,$hit.Item2)
        $paint = $studio.GetType('ReflexCore.Studio.ReplayAppSurface+PaintScale',$true)
        $targetSize = $paint.GetMethod('Requested',$flags).Invoke($null,@($sizes.Substring($cell.Item1,$cell.Item2)))
        if ($hit.Item1 -ne 2 -or $hit.Item3 -ne 4 -or !$targetSize.Equals([Drawing.Size]::new(162,81))) {
            throw 'Lost the demonstrated code order or misread the Paint size.'
        }
        # A resize correction changes the shared code order only when the
        # opposite complete value is demonstrated. A duplicate on its own
        # cannot reverse the stored choice.
        $changeSize = Invoke-ReplayMember $sizeList ReviewHistory
        if ($false -ne (Invoke-ReplayMember $changeSize SizeCorrection @($sizes,'Q-75',$sizes.IndexOf('648x324'),7)) -or
            $null -ne (Invoke-ReplayMember $changeSize SizeCorrection @($sizes,'Q-75',$sizes.IndexOf('162x81 px'),9)) -or
            $null -ne (Invoke-ReplayMember $changeSize SizeCorrection @($sizes,'Q-75',$sizes.LastIndexOf('648x324'),7)) -or
            $null -ne (Invoke-ReplayMember $changeSize SizeCorrection @('Q-75 | 648x324','Q-75',7,7))) {
            throw 'Accepted an unchanged, wrong-case or unique size as a correction, or missed the opposite row.'
        }
        $sizeOrder = From-FileCode 'Find file status' $lastChoice
        $sizeKeys = "20x10 | 600x300 px`n20x10 | 404x202`n300x150 | 20x10"
        if ($false -ne (Invoke-ReplayMember $sizeOrder SizeCorrection @($sizeKeys,'20x10',8,10)) -or
            $true -ne (Invoke-ReplayMember $sizeOrder SizeCorrection @($sizeKeys,'20x10',$sizeKeys.IndexOf('300x150'),7)) -or
            $null -ne (Invoke-ReplayMember $sizeOrder SizeCorrection @($sizeKeys,'20x10',0,5)) -or
            $null -ne (Invoke-ReplayMember $sizeOrder SizeCorrection @($sizeKeys,'20x10',8,7)) -or
            $null -ne (Invoke-ReplayMember $sizeOrder SizeCorrection @($sizeKeys,'20x10',$sizeKeys.IndexOf('404x202'),7)) -or
            $null -ne (Invoke-ReplayMember $sizeOrder SizeCorrection @($rows,'B-43',$where,10))) {
            throw 'Size demonstration accepted a key, partial or middle value, or rejected a valid complete endpoint.'
        }
        $picker = From-FileCode 'Find file code' $lastChoice
        $counter = From-FileCode 'Count file code' $savedCode
        if ((Invoke-ReplayMember $picker LocateValue @($rows,'B-43')).Item3 -ne 1 -or
            (Invoke-ReplayMember $counter LocateValue @($rows,'B-43')).Item1 -ne 2 -or
            $true -ne (Invoke-ReplayMember $picker CodeCorrection @($rows,'B-43',$rows.IndexOf('B-43 ;'),4)) -or
            $null -ne (Invoke-ReplayMember $counter CodeCorrection @($rows,'B-43',$rows.IndexOf('B-43 ;'),4))) {
            throw 'Explicit file code requests used substring or ordinary match rules.'
        }
        $strict = Invoke-ReplayMember $lookup WithChoice @((Invoke-ReplayMember $reopen Load))
        $otherCodes = "AB_7`nAB_7-X`ncode=#AB_7 | sent`nAB_70`nab_7"
        $actual = Invoke-ReplayMember $strict LocateValue @($otherCodes,'AB_7')
        if ($actual.Item1 -ne 2 -or $actual.Item3 -ne 3 -or
            $false -ne (Invoke-ReplayMember $strict CodeCorrection @($otherCodes,'AB_7',0,4)) -or
            $null -ne (Invoke-ReplayMember $strict CorrectionOf @($otherCodes,'AB_7',0,4)) -or
            (Invoke-ReplayMember $strict LocateValue @('RX-913-A rx-913','RX-913')).Item1 -ne 0 -or
            (Invoke-ReplayMember $strict LocateValue @('task TASK','task')).Item2 -ne 5 -or
            (Invoke-ReplayMember $initial ChoiceCurrent @($dir))) { throw 'A code correction leaked, went stale or matched a decoy.' }
        $firstCode = Invoke-ReplayMember $pref ChangeCode @($savedCode,$false)
        $strict = Invoke-ReplayMember $lookup WithChoice @($firstCode)
        $revisedSize = Invoke-ReplayMember $sizeList WithChoice @($firstCode)
        if ((Invoke-ReplayMember $sizeList ChoiceCurrent @($dir)) -or
            (Invoke-ReplayMember $revisedSize LocateReference @($sizes,'Q-75')).Item3 -ne 2 -or
            (Invoke-ReplayMember $revisedSize LocateReference @($rows,'B-43')).Item3 -ne 1) {
            throw 'A corrected order did not replace the old choice for new size and status requests.'
        }
        if ((Invoke-ReplayMember $strict LocateValue @($codes,'RX-913')).Item3 -ne 1 -or !$firstCode.Last) {
            throw 'Reversing code order changed the general direction.'
        }
        $lastChoice = $pref.GetType().GetMethod('ChangeCode',$flags).Invoke($pref,@($firstCode.PSObject.BaseObject,$null))
        if ($null -ne $lastChoice.CodeLast -or !$lastChoice.Last -or $lastChoice.Version -ne 1) {
            throw 'Forgetting code order did not restore the original format.'
        }
        $lastPlan = Invoke-ReplayMember $auto WithChoice @((Invoke-ReplayMember $reopen Load))
        Check-Match $lastPlan $text 3 ($text.LastIndexOf('Retry')) 4
        $display = $studio.GetType('ReflexCore.Studio.ReplayAppSurface+SearchInput',$true).GetMethod('DisplayNumber',$flags)
        $positions = $studio.GetType('ReflexCore.Studio.ReplayTarget',$true).GetMethod('PositionHints',$flags)
        function Get-ReplayPositions([long[]]$x,[long[]]$y) {
            $positions.Invoke($null,@($x,$y)) -join ','
        }
        if ((Get-ReplayPositions @(120,10) @(0,0)) -cne 'Right,Left' -or
            (Get-ReplayPositions @(220,-22,100) @(40,10,20)) -cne 'Right,Left,Middle' -or
            (Get-ReplayPositions @(80,80,440) @(100,150,50)) -cne 'Middle,Lower,Upper' -or
            (Get-ReplayPositions @(0,30,150) @(0,4,70)) -cne '') { throw 'Ambiguous or incorrect picker order.' }
        $guidePositions = $studio.GetType('ReflexCore.Studio.ReplayTarget',$true).GetMethod('GuidePositions',$flags)
        function Get-GuideRoles([int[]]$x,[int[]]$y) {
            $frames = [System.Drawing.Rectangle[]]@(foreach ($i in 0..2) {
                [System.Drawing.Rectangle]::new($x[$i],$y[$i],300,200)
            })
            $guidePositions.Invoke($null,(,$frames)) -join ','
        }
        if ((Get-GuideRoles @(0,-290,310) @(0,20,0)) -cne 'Middle,Left,Right' -or
            (Get-GuideRoles @(15,0,10) @(400,0,200)) -cne 'Lower,Upper,Middle' -or
            (Get-GuideRoles @(0,50,100) @(0,20,30)) -cne '' -or
            (Get-GuideRoles @(0,300,600) @(0,190,0)) -cne '') { throw 'Wrong or ambiguous guide layout.' }
        $previousRoles = $studio.GetType('ReflexCore.Studio.ReplayTarget',$true).GetMethod('PreviousRoles',$flags)
        $ctor = $studio.GetType('ReflexCore.Vision.VisionWindowSource',$true).GetConstructors($flags)[0]
        $open = [ReflexCore.Vision.VisionWindowSource[]]@(foreach ($i in 1..3) {
            $ctor.Invoke(@(18,[IntPtr]$i,[long]100,'editor'))
        })
        $again = [ReflexCore.Vision.VisionWindowSource[]]@($open[2],$open[0],$open[1])
        if (($previousRoles.Invoke($null,@($open,$again)) -join ',') -cne '1,2,0') { throw 'Reordered windows lost their roles.' }
        $again[1] = $ctor.Invoke(@(18,[IntPtr]1,[long]101,'editor'))
        if ($null -ne $previousRoles.Invoke($null,@($open,$again))) { throw 'A replaced window inherited a role.' }
        foreach ($label in '72','Display is 72',([regex]::Unescape('\u041e\u0442\u043e\u0431\u0440\u0430\u0436\u0430\u0442\u044c \u043a\u0430\u043a 72'))) {
            if ($display.Invoke($null,@($label)) -cne '72') { throw 'Calculator result not understood.' }
        }
        foreach ($label in '','-72','72.0','Display is 7,200','72 000','72+2','72 units','12345678901234567') {
            if ($null -ne $display.Invoke($null,@($label))) { throw 'Partial display interpreted as an integer.' }
        }
        $number = $studio.GetType('ReflexCore.Studio.ReplayAppSurface+SearchInput',$true).GetMethod('ItemNumber',$flags)
        $code = $studio.GetType('ReflexCore.Studio.ReplayAppSurface+SearchInput',$true).GetMethod('ItemCode',$flags)
        foreach ($label in 'Q-07','Q-07.txt','Test batch Q-07.pdf',([regex]::Unescape('\u041a\u043e\u0434 Q-07'))) {
            if ($code.Invoke($null,@($label)) -cne 'Q-07') { throw 'Explorer dropped part of the code.' }
        }
        foreach ($label in '','72','abc.txt','Q-07.zip.exe','Batch 23 Q-07','B-43 Q-75.txt','Q-07.2',
                'X7/zip','Q-07.txt ','Q-07-','-Q-07',('Q-07'+[char]0x202e),('A' * 32 + '1')) {
            if ($null -ne $code.Invoke($null,@($label))) { throw 'Ambiguous name supplied a code.' }
        }
        foreach ($label in '036','Invoice-036.pdf','Delivery note #036',([regex]::Unescape('\u0421\u0447\u0451\u0442 \u2116 036.txt'))) {
            if ($number.Invoke($null,@($label)) -cne '036') { throw 'Explorer selection lost its identifier.' }
        }
        foreach ($label in '','-72','72.0','720 045','72 + 2','Invoice 72-1','Order 43 ref 72.txt',
                           'Order 72.pdf.exe','12345678901234567','/folder/12',('72'+[char]0x202e)) {
            if ($null -ne $number.Invoke($null,@($label))) { throw 'Ambiguous name supplied a number.' }
        }
        foreach ($pair in @(@('Find Explorer number','ExplorerNumber',2),@('Count Explorer number','ExplorerNumber',1),
                            @('Find calculator result','Calculator',2),@('\u041d\u0430\u0439\u0434\u0438 \u0432\u044b\u0434\u0435\u043b\u0435\u043d\u043d\u043e\u0435','Selection',2),
                            @('Count selection','Selection',1),@('\u041f\u043e\u0441\u0447\u0438\u0442\u0430\u0439 \u0441\u043e\u0432\u043f\u0430\u0434\u0435\u043d\u0438\u044f \u0440\u0435\u0437\u0443\u043b\u044c\u0442\u0430\u0442\u0430 \u043a\u0430\u043b\u044c\u043a\u0443\u043b\u044f\u0442\u043e\u0440\u0430','Calculator',1))) {
            $linked = $parse.Invoke($null,@([regex]::Unescape($pair[0])))
            if ($linked.GetType().GetField('From',$flags).GetValue($linked).ToString() -cne $pair[1]) { throw 'Unexpected source.' }
            $derived = Invoke-ReplayMember (Compose-Search $linked) WithChoice @($lastChoice)
            $hit = Invoke-ReplayMember $derived LocateValue @("72 72B 1722 720`n72",'72')
            if ($hit.Item1 -ne 2 -or $hit.Item3 -ne $pair[2]) { throw 'Lost word or direction lesson across apps.' }
        }
        if ($parse.Invoke($null,@('Find calculator result in all editors')) -or
            $parse.Invoke($null,@('Find selection "72"'))) { throw 'Overbroad source request.' }
        if (!(Invoke-ReplayMember $lastPlan ChoiceCurrent @($dir))) { throw 'Direction did not survive reopen.' }
        $newChoice = Invoke-ReplayMember $pref Change @($lastChoice,$false)
        if ($newChoice.Examples -ne 1 -or (Invoke-ReplayMember $lastPlan ChoiceCurrent @($dir))) { throw 'Old direction survived.' }
        Check-Match (Invoke-ReplayMember $auto WithChoice @($newChoice)) $text 3 0 1
        Check-Match (Compose-Search $request) $text 3 ($text.LastIndexOf('Retry')) 4
        $forgot = $pref.GetType().GetMethod('Change', $flags).Invoke($pref, @($newChoice.PSObject.BaseObject,$null))
        if ($forgot.Examples -ne 0 -or $null -ne $forgot.Last) { throw 'Preference was not forgotten.' }

        # A field example and the match preference survive separate corrections.
        $ref = $studio.GetType('ReflexCore.Studio.ReplayReference',$true)
        $infer = $ref.GetMethod('Infer',$flags)
        $resolve = $ref.GetMethod('Resolve',$flags)
        $batch = $infer.Invoke($null,@('Batch 5217 / paid',6,4))
        if ($batch.ToString() -cne 'Batch') { throw 'Expected a batch lesson.' }
        foreach ($sample in @(@('Batch 5217',6,3),@('Batch 5217 Batch 8000',6,4),@('Text 123',5,3),
                              @('Order 44.99',6,2),@('Batch 1,200',6,1),@('ID abc',3,3))) {
            if ($infer.Invoke($null,$sample).ToString() -cne 'None') { throw 'Ambiguous key accepted.' }
        }
        $key = Invoke-ReplayMember $pref ChangeField @($forgot,$batch)
        $both = Invoke-ReplayMember $pref Change @($key,$true)
        $trace = Compose-Search ($parse.Invoke($null,@([regex]::Unescape('\u0421\u0432\u044f\u0436\u0438 \u00ab72\u00bb'))))
        $linkedPlan = Invoke-ReplayMember $trace WithChoice @((Invoke-ReplayMember $reopen Load))
        $rows = [regex]::Unescape('Batch 18    72\r\npaid 72 | \u041f\u0430\u0440\u0442\u0438\u044f \u2116 RX-913\nBatch 44    720')
        Check-Match $linkedPlan $rows 2 ($rows.IndexOf('paid') + 5) 2
        $field = $both.Field
        $code = $resolve.Invoke($null,@($rows,($rows.IndexOf('paid') + 5),2,$field.PSObject.BaseObject))
        if ($code -cne 'RX-913') { throw 'Field did not transfer to a different position and language.' }
        $dest = [regex]::Unescape('RX-913\nrx-913\n#RX-913\nRX-913-A\nRX-9134\nXX-RX-913')
        $hit = Invoke-ReplayMember $linkedPlan LocateReference @($dest,$code)
        if ($hit.Item1 -ne 2 -or $hit.Item3 -ne 3) { throw 'Unexpected reference match.' }
        foreach ($sample in '72 Batch 2 Batch 3','72 Batch missing','72 Batch 72','72 Order 9',
            ([regex]::Unescape('72\nBatch 555')),('72' + (' ' * 1024) + 'Batch 4')) {
            if ($null -ne $resolve.Invoke($null,@($sample,0,2,$field.PSObject.BaseObject))) { throw 'Unsafe field fallback.' }
        }
        $order = $infer.Invoke($null,@('Order #R-9',7,3))
        $changed = Invoke-ReplayMember $pref ChangeField @($both,$order)
        if ($changed.Field.ToString() -cne 'Order' -or $changed.FieldExamples -ne 1 -or !$changed.Last -or
            (Invoke-ReplayMember $linkedPlan ChoiceCurrent @($dir))) { throw 'Key change did not expire an old plan.' }
        $none = $infer.Invoke($null,@('unknown',0,7))
        $clearKey = Invoke-ReplayMember $pref ChangeField @($changed,$none)
        if (!$clearKey.Last -or $clearKey.FieldExamples -ne 0) { throw 'Forgetting a key affected direction.' }

        # A link example is evidence about the journal, independent of the
        # occurrence chosen in the destination or another search control.
        $lessons = New-ReplayObject ReplayAppMemory
        $blank = $pref.GetType().GetMethod('Change', $flags).Invoke($pref, @($clearKey.PSObject.BaseObject,$null))
        function New-LinkPlan($prompt) {
            $ask = $parse.Invoke($null,@($prompt))
            Invoke-ReplayMember (Compose-Search $ask) WithChoice @((Invoke-ReplayMember $reopen Load))
        }
        function Assert-LinkStopped($plan,$journal,$amount) {
            try { [void](Invoke-ReplayMember $plan LinkedRecord @($journal,$amount)) }
            catch {
                if ($_.Exception.GetBaseException().GetType().FullName -ceq 'ReflexCore.Studio.ReplayAppSurface+Document+Problem') { return }
                throw
            }
            throw 'Conflicting lookup produced a record.'
        }
        $teach = New-LinkPlan 'Teach calculator link'
        $all = Invoke-ReplayMember $teach Explain @('Batch AB-1 35','35',6,4,$batch)
        if ($all.ToString() -cne 'All') { throw 'One example suggested a direction without evidence.' }
        $one = Invoke-ReplayMember $pref LearnLink @($teach,$batch,$all)
        $partial = New-LinkPlan 'Trace selection'
        $agreed = Invoke-ReplayMember $partial LinkedRecord @('Batch 12 21','21')
        if ($agreed.Item1 -cne '12' -or $agreed.Item2 -ne 1) { throw 'Compatible rules blocked a common result.' }
        Assert-LinkStopped $partial $rows '72'
        Assert-LinkStopped $partial "Batch A-1 72`nBatch A-1 72" '72'
        Assert-Rejected { Invoke-ReplayMember $pref LearnLink @($teach,$batch,$all) }
        $showLink = New-LinkPlan 'Teach link "72"'
        $rule = Invoke-ReplayMember $showLink Explain @($rows,'72',$rows.IndexOf('RX-913'),6,$batch)
        if ($rule.ToString() -cne 'LastWhole') { throw 'Expected the last whole amount.' }
        $two = Invoke-ReplayMember $pref LearnLink @($showLink,$batch,$rule)
        if ($two.Version -ne 2 -or $two.FieldExamples -ne 2 -or $null -ne $two.Last -or
            (Invoke-ReplayMember $partial ChoiceCurrent @($dir))) { throw 'Link learning contaminated another lesson or kept a stale preview.' }
        $fresh = New-LinkPlan 'Trace calculator result'
        $live = "Batch J-4 144`n144 | Batch TX-9`nBatch J-8 1440"
        $selected = Invoke-ReplayMember $fresh LinkedRecord @($live,'144')
        $final = Invoke-ReplayMember $fresh LocateReference @("TX-9`nTX-9",'TX-9')
        if ($selected.Item1 -cne 'TX-9' -or $selected.Item2 -ne 2 -or $final.Item3 -ne 1) {
            throw 'The lookup rule leaked into destination order or missed the new value.'
        }
        $again = New-LinkPlan 'Teach selection link'
        $conflict = Invoke-ReplayMember $again Explain @($live,'144',6,3,$batch)
        Assert-Rejected { Invoke-ReplayMember $pref LearnLink @($again,$batch,$conflict) }
        $wrong = Invoke-ReplayMember $again Explain @("Batch A-1 5`nBatch A-1 6",'5',18,3,$batch)
        if ($wrong.ToString() -cne 'None') { throw 'Accepted identical code on a different row.' }
        Assert-Rejected { Invoke-ReplayMember $pref LearnLink @($again,$order,$all) }
        Assert-LinkStopped $fresh '144 | Batch A-1 | Batch A-2' '144'
        [void](Invoke-ReplayMember $lessons Teach @($word,$false,773))
        Assert-LinkStopped (New-LinkPlan 'Trace selection') $live '144'
        $lessons = New-ReplayObject ReplayAppMemory
        $shipment = "TX-9 | waiting`nTX-9-A | skip`nTX-9 | shipped"
        if ((Invoke-ReplayMember $fresh OffersAnswer @('TX-9 | sent | held','TX-9',1,0)) -or
            !(Invoke-ReplayMember $fresh OffersAnswer @("TX-9`nTX-9 | shipped",'TX-9',2,0))) {
            throw 'Teach answer must be offered only when a first or last record has a usable answer.'
        }
        $lastRow = Invoke-ReplayMember $fresh AnswerOf @($shipment,'TX-9',$shipment.IndexOf('shipped'),7)
        $only = Invoke-ReplayMember $fresh AnswerOf @('TX-9 | waiting','TX-9',7,7)
        $firstRow = Invoke-ReplayMember $fresh AnswerOf @($shipment,'TX-9',7,7)
        if ($lastRow.ToString() -cne 'Last' -or $firstRow.ToString() -cne 'First' -or $only.ToString() -cne 'Only') {
            throw 'Unexpected record choice.'
        }
        foreach ($sample in @(@('TX-9 | ready',7,4),@('TX-9 | done | 5',7,4),@('TX-9 | TX-9',7,4),
                              @('TX-9-A | late',9,4),@("TX-9 | one`nTX-9 | two`nTX-9 | end",18,3))) {
            $badAnswer = Invoke-ReplayMember $fresh AnswerOf @($sample[0],'TX-9',$sample[1],$sample[2])
            if ($badAnswer.ToString() -cne 'None') { throw 'Invalid result demonstration.' }
        }
        $picked = Invoke-ReplayMember $pref ChangeAnswer @($two,$lastRow)
        $otherSource = New-LinkPlan 'Trace Explorer number'
        $otherText = "Batch Z-2 | amount 036`nBatch A-5 | amount 036`nBatch B-1 | amount 0360"
        $otherLink = Invoke-ReplayMember $otherSource LinkedRecord @($otherText, $number.Invoke($null,@('Invoice 036.txt')))
        if ($otherLink.Item1 -cne 'A-5' -or $otherLink.Item2 -ne 2) { throw 'Lookup did not transfer to Explorer.' }
        $learnedAnswer = New-LinkPlan 'Trace selection'
        # A new source may reuse the journal and the learned rule, never the
        # previous term. These are inert identities, not real Windows handles.
        & {
            $ctor = $studio.GetType('ReflexCore.Vision.VisionWindowSource',$true).GetConstructors($flags)[0]
            function New-ReplayIdentity([int]$id) { $ctor.Invoke(@(18,[IntPtr]$id,[long]100,'sample')) }
            $src = New-ReplayIdentity 1
            $index = New-ReplayIdentity 2
            $folder = New-ReplayIdentity 3
            $start = Invoke-ReplayMember ($parse.Invoke($null,@('Trace calculator result'))) Bind @($src)
            $bound = Invoke-ReplayMember $start Bind @($index)
            $plan = Invoke-ReplayMember (Compose-Search $bound) WithChoice @($picked)
            $kind = $studio.GetType('ReflexCore.Studio.ReplayTextRequest+Input',$true)
            $explorer = [Enum]::Parse($kind,'ExplorerNumber')
            # A status guide skips the numeric journal entirely. Keep the
            # chosen log and order when changing the kind of input.
            $fromLabel = [Enum]::Parse($kind,'ExplorerCode')
            $fromText = [Enum]::Parse($kind,'Selection')
            foreach ($task in 'Explain file status','Explain selected code',
                    ([regex]::Unescape('\u041e\u0431\u044a\u044f\u0441\u043d\u0438 \u0441\u0442\u0430\u0442\u0443\u0441 \u0444\u0430\u0439\u043b\u0430'))) {
                $firstWindow = Invoke-ReplayMember ($parse.Invoke($null,@($task))) Bind @($src)
                if (!(Invoke-ReplayMember $firstWindow get_NeedsWindow) -or (Compose-Search $firstWindow)) {
                    throw 'A guide request proceeded before binding a status log.'
                }
                $secondWindow = Invoke-ReplayMember $firstWindow Bind @($index)
                $paired = Invoke-ReplayMember $firstWindow BindPair @($index,$folder)
                if (!(Compose-Search $paired) -or (Invoke-ReplayMember $paired get_NeedsWindow) -or
                    (Invoke-ReplayMember $secondWindow BindPair @($index,$folder)) -or
                    (Invoke-ReplayMember $firstWindow BindPair @($src,$folder)) -or
                    (Invoke-ReplayMember $firstWindow BindPair @($index,(New-ReplayIdentity 1))) -or
                    (Invoke-ReplayMember $firstWindow BindPair @($index,(New-ReplayIdentity 2)))) {
                    throw 'Reuse must bind a distinct log and guide exactly once, after the source.'
                }
                $directStatus = Invoke-ReplayMember (Compose-Search $secondWindow) WithChoice @($savedCode)
                $replaceBy = if ($task -ceq 'Explain selected code') { $fromLabel } else { $fromText }
                $changedStatus = Invoke-ReplayMember $directStatus ChangeInput @($replaceBy,$folder)
                $events = "queued | Q-75`nQ-750 | sent`nreceived | Q-75"
                $found = Invoke-ReplayMember $changedStatus LocateReference @($events,'Q-75')
                $range = Invoke-ReplayMember $changedStatus ResultRange @($events,'Q-75',$found.Item1,$found.Item2)
                $value = $events.Substring($range.Item1,$range.Item2)
                $meaning = Invoke-ReplayMember $changedStatus Definition @("queued | wait`ncomplete | received",$value)
                $back = Invoke-ReplayMember $changedStatus ReviewHistory
                if ($found.Item1 -ne 2 -or $value -cne 'received' -or $meaning.Item2 -ne 8 -or $meaning.Item3 -ne 2 -or
                    (Invoke-ReplayMember $changedStatus ChangeInput @($fromLabel,$index)) -or
                    (Invoke-ReplayMember $changedStatus ChangeInput @($explorer,$src)) -or
                    (Invoke-ReplayMember $changedStatus get_CanUseAnswer) -or
                    !(Invoke-ReplayMember $back UseAnswer @($index)) -or (Invoke-ReplayMember $back UseAnswer @($folder)) -or
                    (Invoke-ReplayMember $back ChangeInput @([Enum]::Parse($kind,'Calculator'),$src))) {
                    throw 'Status guide lost the log, the code lesson, or the boundary between source types.'
                }
            }
            $next = Invoke-ReplayMember $plan ChangeInput @($explorer,$folder)
            $switched = $next.GetType().GetField('Request',$flags).GetValue($next)
            $hit = Invoke-ReplayMember $next LinkedRecord @($otherText,'036')
            if ($hit.Item1 -cne 'A-5' -or !(Invoke-ReplayMember $next get_DestinationLast) -or
                $switched.GetType().GetField('Through',$flags).GetValue($switched) -ne $index -or
                $switched.GetType().GetField('Source',$flags).GetValue($switched) -ne $folder -or
                $switched.GetType().GetField('From',$flags).GetValue($switched) -ne $explorer) {
                throw 'Changing input lost the sites or the learned answer rule.'
            }
            if ((Invoke-ReplayMember $plan ChangeInput @($explorer,(New-ReplayIdentity 1))) -or
                (Invoke-ReplayMember $plan ChangeInput @($explorer,(New-ReplayIdentity 2))) -or
                (Invoke-ReplayMember $plan ChangeInput @([Enum]::Parse($kind,'Literal'),$folder)) -or
                (Invoke-ReplayMember $linkedPlan ChangeInput @($explorer,$folder)) -or
                (Invoke-ReplayMember $fresh ChangeInput @($explorer,$folder))) { throw 'Invalid source switch.' }

            # Only the history uses the taught first/last order. The guide
            # requires a unique whole cell, even after changing input.
            $history = New-ReplayIdentity 4
            # Combine independent lessons. The numeric boundary applies only
            # to the journal. Alphanumeric keys keep exact reference rules.
            & {
                $ops = Invoke-ReplayMember (New-ReplayObject ReplayCalculationStore @($dir)) Load
                $make = $studio.GetType('ReflexCore.Studio.ReplayTextRequest',$true).GetMethod('Calculate',$flags)
                $ask = $make.Invoke($null,@([Enum]::Parse($kind,'Selection'),$ops.PSObject.BaseObject))
                $amount = Invoke-ReplayMember $ops Apply @('36')
                $search = Compose-Search (Invoke-ReplayMember $ask Bind @($src))
                $ready = Invoke-ReplayMember $search WithChoice @($picked)
                $uncertain = Invoke-ReplayMember $search WithChoice @($one)
                $journal = "Batch J-4 | amount 144`n144 | Batch TX-9`nBatch J-8 | amount 1440`n144.5 | Batch TX-5"
                if ((Invoke-ReplayMember $ready LocateValue @($journal,$amount)).Item1 -ne 2) { throw 'Expected two standalone amounts.' }
                if ((Invoke-ReplayMember $ready CalculationLinkLine @($journal,$amount)) -ne 2 -or
                    (Invoke-ReplayMember $ready CalculationLinkLine @('144 | Batch A-1 | Batch A-2',$amount)) -or
                    (Invoke-ReplayMember $ready CalculationLinkLine @('144.5 | Batch A-1',$amount))) {
                    throw 'Incorrect projection offer.'
                }
                if ((Invoke-ReplayMember $uncertain CalculationLinkLine @($journal,$amount)) -or
                    (Invoke-ReplayMember $ready TraceCalculation @($src)) -or
                    (Invoke-ReplayMember $search TraceCalculation @($index))) { throw 'Invalid projection context.' }
                $trace = Invoke-ReplayMember $ready TraceCalculation @($index)
                $record = Invoke-ReplayMember $trace LinkedRecord @($journal,$amount)
                $rows = "TX-9 | before`nTX-9-1 | skip`nafter | TX-9"
                $key = Invoke-ReplayMember $trace LocateReference @($rows,$record.Item1)
                $span = Invoke-ReplayMember $trace ResultRange @($rows,$record.Item1,$key.Item1,$key.Item2)
                $four = Invoke-ReplayMember $trace UseAnswer @($history)
                # Direct guide mode must lower to the same plan, including
                # the arithmetic, order and control identities, without a
                # selectable intermediate value or a second guide step.
                foreach ($first in $ask,($parse.Invoke($null,@('Trace selection')))) {
                    if (Invoke-ReplayMember $first ToGuide @($two)) { throw 'No answer lesson yet.' }
                    $direct = Invoke-ReplayMember $first ToGuide @($picked)
                    foreach ($window in $src,$index,$history) {
                        $pairRoute = Invoke-ReplayMember $direct BindPair @($history,$folder)
                        if (($null -ne $pairRoute) -ne ($window -eq $history) -or
                            (Invoke-ReplayMember $direct BindPair @($index,$folder)) -or
                            (Invoke-ReplayMember $direct BindPair @($history,$index))) {
                            throw 'A guide pair skipped a source or reused a journal window.'
                        }
                        if (!(Invoke-ReplayMember $direct get_NeedsWindow) -or (Compose-Search $direct)) {
                            throw 'Incomplete guide pick accepted.'
                        }
                        $direct = Invoke-ReplayMember $direct Bind @($window)
                    }
                    $guided = Compose-Search $direct
                    $pairedHit = Invoke-ReplayMember (Compose-Search $pairRoute) LinkedRecord @($journal,$amount)
                    if ($pairedHit.Item1 -cne 'TX-9') { throw 'Reusing a pair changed the upstream calculation or key.' }
                    $request = $guided.GetType().GetField('Request',$flags).GetValue($guided)
                    $directHit = Invoke-ReplayMember $guided LinkedRecord @($journal,$amount)
                    if ($directHit.Item1 -cne 'TX-9') { throw "Guide matched the wrong amount on line $($directHit.Item2)." }
                    foreach ($fragment in '144,5','144%','-144','144-k','A-144','1440') {
                        Assert-LinkStopped $guided "Batch X-1 | amount $fragment" $amount
                    }
                    if ((Invoke-ReplayMember $direct get_NeedsWindow) -or
                        $guided.GetType().GetField('History',$flags).GetValue($guided) -ne $history -or
                        $request.GetType().GetField('Through',$flags).GetValue($request) -ne $index -or
                        $request.GetType().GetField('Source',$flags).GetValue($request) -ne $src -or
                        $request.GetType().GetField('Calculation',$flags).GetValue($request) -ne
                            $first.GetType().GetField('Calculation',$flags).GetValue($first) -or
                        !(Invoke-ReplayMember $guided get_DestinationLast) -or (Invoke-ReplayMember $guided get_CanUseAnswer) -or
                        !(Invoke-ReplayMember $guided ReviewHistory)) { throw 'Direct guide composition changed a lesson.' }
                }
                $other = Invoke-ReplayMember $four ChangeInput @($explorer,$folder)
                $switched = $other.GetType().GetField('Request',$flags).GetValue($other)
                if ($record.Item1 -cne 'TX-9' -or $key.Item1 -ne 2 -or $key.Item3 -ne 3 -or
                    $rows.Substring($span.Item1,$span.Item2) -cne 'after' -or
                    (Invoke-ReplayMember $trace TraceCalculation @($history)) -or
                    (Invoke-ReplayMember $four ChangeInput @([Enum]::Parse($kind,'Calculator'),$folder)) -or
                    $switched.GetType().GetField('Calculation',$flags).GetValue($switched) -ne $ops -or
                    $switched.GetType().GetField('Through',$flags).GetValue($switched) -ne $index -or
                    $other.GetType().GetField('History',$flags).GetValue($other) -ne $history -or
                    !(Invoke-ReplayMember $other ChoiceCurrent @($dir))) { throw 'Composed route lost a lesson or document.' }
            }
            $guide = Invoke-ReplayMember $plan UseAnswer @($history)
            $guide = Invoke-ReplayMember $guide ChangeInput @($explorer,$folder)
            if ($guide.GetType().GetField('History',$flags).GetValue($guide) -ne $history -or
                (Invoke-ReplayMember $guide UseAnswer @((New-ReplayIdentity 5))) -or
                (Invoke-ReplayMember $guide ChangeInput @($explorer,(New-ReplayIdentity 4))) -or
                (Invoke-ReplayMember $plan UseAnswer @((New-ReplayIdentity 1))) -or
                (Invoke-ReplayMember $plan UseAnswer @($index)) -or (Invoke-ReplayMember $fresh UseAnswer @($history))) {
                throw 'Lookup lost an editor or allowed a cycle.'
            }
            $review = Invoke-ReplayMember $guide ReviewHistory
            if (!(Invoke-ReplayMember $review get_DestinationLast) -or
                (Invoke-ReplayMember $review ReviewHistory) -or
                (Invoke-ReplayMember $review LinkedRecord @($otherText,'036')).Item1 -cne 'A-5' -or
                !(Invoke-ReplayMember $review UseAnswer @($history))) { throw 'Returning to history lost a lesson.' }
            foreach ($pair in 'picked up | Collected'," Collected`tpicked up ",'Collected; picked up') {
                $text = "not picked up | ignored`r`nPicked up | other`n$pair`rpicked up today | not exact"
                $def = Invoke-ReplayMember $guide Definition @($text,'picked up')
                $absent = Invoke-ReplayMember $guide Definition @($text,'missing')
                if ($def.Item3 -ne 3 -or $def.Item4 -or $text.Substring($def.Item1,$def.Item2) -cne 'Collected' -or
                    $absent.Item2 -ne 0 -or $absent.Item4) { throw 'Wrong guide entry.' }
            }
            foreach ($bad in "A|x`nB|x",'x|x','x | ','x|y|z',('x|' + ('a' * 97))) {
                $blocked = Invoke-ReplayMember $guide Definition @($bad,'x')
                if ($blocked.Item1 -ne 0 -or $blocked.Item2 -ne 0 -or $blocked.Item3 -ne 0 -or !$blocked.Item4) {
                    throw 'Ambiguous or malformed guide produced a selection or lost its explanation.'
                }
            }
        }
        if ($picked.Version -ne 3 -or $picked.Rules -ne $rule -or (Invoke-ReplayMember $fresh ChoiceCurrent @($dir)) -or
            (Invoke-ReplayMember $learnedAnswer OffersAnswer @($shipment,'TX-9',2,0))) {
            throw 'Answer failed to bind to the updated lookup.'
        }
        foreach ($record in 'RX-4 | picked up',"picked up`tRX-4",'picked up; RX-4') {
            $swapped = "RX-4 | pending`r`n$record`nRX-4_B | wrong"
            $last = Invoke-ReplayMember $learnedAnswer LocateReference @($swapped,'RX-4')
            $selection = Invoke-ReplayMember $learnedAnswer ResultRange @($swapped,'RX-4',$last.Item1,$last.Item2)
            if ($last.Item3 -ne 2 -or $swapped.Substring($selection.Item1,$selection.Item2) -cne 'picked up') {
                throw 'Result failed to transfer to a different layout or length.'
            }
        }
        Assert-Rejected { Invoke-ReplayMember $pref ChangeAnswer @($picked,$firstRow) }
        $noAnswer = Invoke-ReplayMember $pref ChangeAnswer @($picked,$badAnswer)
        $single = Invoke-ReplayMember $pref ChangeAnswer @($noAnswer,$only)
        $singlePlan = New-LinkPlan 'Trace selection'
        foreach ($sample in @(@($shipment,2),@('TX-9 | ready | later',1),@('TX-9 |',1))) {
            try { [void](Invoke-ReplayMember $singlePlan ResultRange @($sample[0],'TX-9',$sample[1],0)) }
            catch {
                if ($_.Exception.GetBaseException().GetType().FullName -ceq 'ReflexCore.Studio.ReplayAppSurface+Document+Problem') { continue }
                throw
            }
            throw 'Unexpected or ambiguous record produced an answer.'
        }
        # A unique example says nothing about first vs last. Require a second
        # complete demonstration, keeping the lookup, then transfer its order.
        if (!(Invoke-ReplayMember $singlePlan OffersAnswer @($shipment,'TX-9',2,0)) -or
            (Invoke-ReplayMember $singlePlan OffersAnswer @('TX-9 | waiting','TX-9',1,0)) -or
            (Invoke-ReplayMember $singlePlan OffersAnswer @("TX-9 | x | y`nTX-9",'TX-9',2,0)) -or
            (Invoke-ReplayMember $singlePlan AnswerOf @('TX-9 | waiting','TX-9',7,7)) -ne $badAnswer -or
            (Invoke-ReplayMember $singlePlan AnswerOf @("TX-9 | one`nTX-9 | two`nTX-9 | end",'TX-9',18,3)) -ne $badAnswer -or
            (Invoke-ReplayMember $singlePlan AnswerOf @($shipment,'TX-9',7,7)) -ne $firstRow) {
            throw 'Unexpected opportunity to refine a unique example.'
        }
        $shown = Invoke-ReplayMember $singlePlan AnswerOf @($shipment,'TX-9',$shipment.IndexOf('shipped'),7)
        $refined = Invoke-ReplayMember $pref ChangeAnswer @($single,$shown)
        $refinedPlan = New-LinkPlan 'Trace Explorer number'
        $transfer = "QA-8 | waiting`nready for pickup | QA-8`nQA-8-B | ignore"
        $hit = Invoke-ReplayMember $refinedPlan LocateReference @($transfer,'QA-8')
        $answerRange = Invoke-ReplayMember $refinedPlan ResultRange @($transfer,'QA-8',$hit.Item1,$hit.Item2)
        if ($refined.Answer -ne $lastRow -or $refined.Version -ne 3 -or $refined.Field -ne $single.Field -or
            $refined.Rules -ne $single.Rules -or $refined.FieldExamples -ne $single.FieldExamples -or
            $refined.Revision -ne ($single.Revision + 1) -or (Invoke-ReplayMember $singlePlan ChoiceCurrent @($dir)) -or
            $transfer.Substring($answerRange.Item1,$answerRange.Item2) -cne 'ready for pickup') {
            throw 'Answer refinement changed the lookup or failed to transfer.'
        }
        Assert-Rejected { Invoke-ReplayMember $pref ChangeAnswer @($single,$firstRow) }
        Assert-Rejected { Invoke-ReplayMember $pref ChangeAnswer @($refined,$firstRow) }
        $explicit = Invoke-ReplayMember $pref Change @($refined,$true)
        if ($explicit.Rules -ne $rule -or $explicit.FieldExamples -ne 2) { throw 'Direction reset the lookup rule.' }
        $reset = Invoke-ReplayMember $pref ChangeField @($explicit,$none)
        if (!$reset.Last -or $reset.Rules.ToString() -cne 'None' -or $reset.Version -ne 1) { throw 'Forgot the wrong skill.' }
    }

    $probe = Join-Path $PSScriptRoot '../tests/replay_apps/Test-PreferenceTransfer.ps1'
    $evidence = & $probe -Assembly $Assembly | ConvertFrom-Json
    if ($evidence.scope -ne 'synthetic_suggestions_only') { throw 'App preference check did not run.' }
    'PASS ReflexReplay: timing, mapping, shortcuts, gestures, ratings, storage, app lessons, pending effects, view and export checks.'
}
finally {
    if ((Resolve-Path -LiteralPath $dir).ProviderPath -ieq (Join-Path $root $leaf) -and
        !((Get-Item -LiteralPath $dir).Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        foreach ($name in 'replay-v1.bin','replay-v1.bin.previous','replay-apps-v1.bin','replay-apps-v1.bin.previous',
                          'replay-navigation-v1.bin','replay-navigation-v1.bin.previous','replay-match-v1.bin',
                          'replay-calculation-v1.bin','sample.txt','export.txt') {
            $item = Join-Path $dir $name
            if (Test-Path -LiteralPath $item -PathType Leaf) { Remove-Item -LiteralPath $item }
        }
        [IO.Directory]::Delete($dir)
    }
}
