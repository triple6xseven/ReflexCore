# No personal files or network required. Give this test its own empty parent.
[CmdletBinding()]
param([Parameter(Mandatory)][string]$Assembly,[Parameter(Mandatory)][string]$ScratchParent)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path -LiteralPath $ScratchParent).ProviderPath
if (!$root.StartsWith(([IO.Path]::GetFullPath($env:LOCALAPPDATA).TrimEnd('\') + '\'), [StringComparison]::OrdinalIgnoreCase) -or
    ((Get-Item -LiteralPath $root).Attributes -band [IO.FileAttributes]::ReparsePoint)) {throw 'Expected a local scratch parent.'}
$dir = Join-Path $root ('file-actions-' + [guid]::NewGuid().ToString('N'))
Write-Output "File task test $dir. Remove on exit."
$dll = [Reflection.Assembly]::LoadFrom((Resolve-Path -LiteralPath $Assembly).ProviderPath)
$request = $dll.GetType('ReflexCore.Studio.ReplayRequest',$true)
$plan = $dll.GetType('ReflexCore.Studio.ReplayFilePlan',$true)
$i = [Reflection.BindingFlags]'Public,NonPublic,Instance'
$s = [Reflection.BindingFlags]'Public,NonPublic,Static'
$none = [Threading.CancellationToken]::None
function Get-PlanField($a,[string]$name) {return ,$a.GetType().GetField($name,$i).GetValue($a)}
function Read-Request([string]$line,$previous=$null) { $request.GetMethod('Parse',$s).Invoke($null,@($line,$previous)) }
function Read-Value($a,[string]$name) { $a.GetType().GetProperty($name,$i).GetValue($a,$null) }
function Read-Plan([string]$text) {
    $q=Read-Request $text
    if (!$q) {throw 'Valid task was not recognized.'}
    $plan.GetMethod('Preview',$s).Invoke($null,@($q,$null,$none))
}
function Invoke-Plan($a,$token=$none) {
    $null=$plan.GetMethod('Apply',$i).Invoke($a,@($null,$token))
}
function Assert-Task([bool]$ok,[string]$reason) {
    if (!$ok) {throw $reason}
    $script:count++
}
$count=0
$from=Join-Path $dir 'input files'
$nested=Join-Path $from 'nested'
$dest=Join-Path $dir 'output'
if ([IO.Directory]::Exists($dir)) {throw 'Occupied.'}
[void][IO.Directory]::CreateDirectory($dir)
try {
    [void][IO.Directory]::CreateDirectory($nested)
    [void][IO.Directory]::CreateDirectory($dest)
    foreach($line in 'Check README.md','find largest files','find empty files','copy ipa and delete originals',
                     'move *','copy .ipa from downloads to everywhere','copy .ipa and .apk','do not copy ipa') {
        Assert-Task ($null -eq (Read-Request $line)) 'Unrelated or ambiguous request misrouted.'
    }
    $ru=Read-Request 'скопируй все файлы ipa из загрузок на рабочий стол'
    Assert-Task ((Read-Value $ru Intent).ToString() -ceq 'Copy' -and (Read-Value $ru Extension) -ceq '.ipa' -and
                 (Read-Value $ru Destination) -ceq [Environment]::GetFolderPath('DesktopDirectory')) 'Russian copy request.'
    Assert-Task ((Read-Value (Read-Request 'найди все .ipa везде') Source) -ceq 'All local drives') 'Explicit whole PC scope.'
    Assert-Task ((Read-Value (Read-Request 'measure shader cache') Intent).ToString() -ceq 'Measure') 'Wrong cache action.'
    $again=Read-Request 'теперь для .pdf' $ru
    Assert-Task ((Read-Value $again Extension) -ceq '.pdf' -and (Read-Value $again Destination) -ceq (Read-Value $ru Destination)) 'Follow-up lost the destination.'
    Assert-Task ($null -eq (Read-Request 'same for .ipa')) 'Invented a previous task.'
    $filesInFolder=Read-Request 'найди все .ipa в загрузках'
    $follow=Read-Request 'скопируй их на рабочий стол' $filesInFolder
    Assert-Task ((Read-Value $follow Intent).ToString() -ceq 'Copy' -and (Read-Value $follow Source) -ceq
        (Read-Value $filesInFolder Source) -and (Read-Value $follow Destination) -ceq (Read-Value $ru Destination)) 'Follow-up lost the search.'
    Assert-Task ($null -eq (Read-Request 'move them to Downloads') -and $null -eq
        (Read-Request 'move them to Downloads' $ru)) 'Move inferred from an unrelated task.'
    $here=Read-Request 'скопируй сюда все файлы ipa, которые найдешь везде'
    Assert-Task ((Read-Value $here Source) -ceq 'All local drives' -and (Read-Value $here Destination) -ceq '') 'Guessed a destination for here.'
    $photo = Read-Request 'найди мне фото котиков и скачай на рабочий стол'
    foreach($phrase in 'найди мне фото котиков и скачай мне на рабочий стол','скачай фото котиков на рабочий стол',
        'find me cat photos','download pictures of cats to my desktop') {
        Assert-Task ((Read-Value (Read-Request $phrase) Query) -ceq 'cat') 'Photo destination was sent as the search term.'
    }
    Assert-Task ((Read-Value $photo Query) -ceq 'cat' -and (Read-Value $photo Destination) -ceq
        [Environment]::GetFolderPath('DesktopDirectory')) 'A photo search must preview the exact destination and query.'
    Assert-Task ($null -eq (Read-Request 'найди фото котиков и затем открой адрес') -and
        $null -eq (Read-Request 'find photos of https://example.com/') -and
        $null -eq (Read-Request 'same for .ipa' $photo)) 'Unexpected external task.'
    Assert-Task ((Read-Value (Read-Request 'напиши на реддите hello world') Query) -ceq 'hello world') 'Draft changed the title.'
    Assert-Task ((Read-Value (Read-Request 'проанализируй сколько занимает сейчас кеш шейдеров и почисти его') Intent).ToString() -ceq 'Measure') 'Cleanup wording skipped the measurement step.'
    $photos = $dll.GetType('ReflexCore.Studio.StudioWindow+ReplayPhoto',$true)
    $row = @{id=[guid]::NewGuid().ToString('D');license='cc0';category='photograph';source='flickr';
        url='https://live.staticflickr.com/1/9876_abcdef1234_b.jpg';mature=$false;unstable__sensitivity=@();
        license_url='https://creativecommons.org/publicdomain/zero/1.0/';filetype='jpg';width=1024;height=768}
    $data = @($row,$row)
    foreach($invalid in @(@{license='by'},@{url='https://127.0.0.1/not-local.jpg'},@{width=99999},
                           @{mature=$true},@{unstable__sensitivity=@('flag')},@{filetype='png'})) {
        $copy = $row.Clone()
        $copy.id = [guid]::NewGuid().ToString('D')
        $copy.url = 'https://live.staticflickr.com/1/9876_abcdef1235_b.jpg'
        foreach($key in $invalid.Keys) { $copy[$key] = $invalid[$key] }
        $data += $copy
    }
    $sample = @{results=$data}|ConvertTo-Json -Compress -Depth 6
    $matches = $photos.GetMethod('ReadResults',$s).Invoke($null,@([string]$sample))
    Assert-Task ($matches.Length -eq 1 -and (Get-PlanField $matches[0] Url) -ceq $row.url) 'Openverse response filter failed.'
    $a=Join-Path $nested 'A.IPA'
    $b=Join-Path $from 'b.ipa'
    $d=Join-Path $dest 'A.IPA'
    [IO.File]::WriteAllText($a,'report')
    [IO.File]::WriteAllText($b,'other')
    [IO.File]::WriteAllText("$from\ignored.ipa.exe",'unrelated')
    [IO.File]::WriteAllText("$dest\b.ipa",'keep')
    $cmd = 'copy .ipa from "'+$from+'" to "'+$dest+'"'
    $portable=$dll.GetType('ReflexCore.Studio.ReplayTaskFile',$true)
    $taskFile=Join-Path $dir 'task.txt'
    $saveTask=$portable.GetMethod('Save',$s)
    $loadTask=$portable.GetMethod('Read',$s)
    $null=$saveTask.Invoke($null,@([string]$taskFile,$ru))
    $readback=$loadTask.Invoke($null,@([string]$taskFile))
    Assert-Task ([IO.File]::ReadAllText($taskFile).Trim() -ceq ("ReflexReplay 1"+[Environment]::NewLine+"Copy .ipa from Downloads to Desktop") -and
        (Read-Value $readback Source) -ceq (Read-Value $ru Source) -and (Read-Value $readback Destination) -ceq (Read-Value $ru Destination)) 'Known folder transfer failed.'
    try { $null=$saveTask.Invoke($null,@([string]$taskFile,(Read-Request $cmd)));throw 'Replaced existing task.' }
    catch {if ($_.Exception.GetBaseException() -isnot [IO.InvalidDataException] -and $_.Exception.GetBaseException() -isnot [IO.IOException]) {throw}}
    Assert-Task ([IO.File]::ReadAllText($taskFile).Contains('Downloads to Desktop')) 'Overwrote task template.'
    $privateFile=Join-Path $dir 'private.txt'
    $null=$saveTask.Invoke($null,@([string]$privateFile,(Read-Request $cmd)))
    $customTask=$loadTask.Invoke($null,@([string]$privateFile))
    Assert-Task ([IO.File]::ReadAllText($privateFile).Trim() -ceq ("ReflexReplay 1"+[Environment]::NewLine+"Copy .ipa from Choose to Choose") -and
        (Read-Value $customTask Source) -ceq '' -and (Read-Value $customTask Destination) -ceq '') 'Custom paths were not removed.'
    foreach($bad in 'Move .ipa from Downloads to Desktop','Copy .ipa from .. to Desktop','Find .ipa in Everywhere',
        'Open Reddit Hello World',('Copy .ipa from Choose to Desktop'+[Environment]::NewLine+'Find .json in Downloads'),
        'Find .exe in \\test\share','Delete .tmp in Temp','Measure Temp','Copy *.ipa from Downloads to Desktop') {
        [IO.File]::WriteAllText($privateFile,'ReflexReplay 1'+[Environment]::NewLine+$bad)
        try { $null=$loadTask.Invoke($null,@([string]$privateFile)); throw 'Untrusted operation enabled.' }
        catch {if($_.Exception.GetBaseException() -isnot [IO.InvalidDataException]){throw}}
        $count++
    }
    Assert-Task (!(Test-Path -LiteralPath $d)) 'Opening a task triggered a file action.'
    $initial=Read-Plan ('find .ipa in "' + $from + '"')
    $arrived=Join-Path $from 'late.ipa'
    [IO.File]::WriteAllText($arrived,'late item')
    $cmd2=Read-Request ('copy them to "'+$dest+'"') (Get-PlanField $initial Request)
    $bound=$plan.GetMethod('Follow',$i).Invoke($initial,@($cmd2,$none))
    $known=Get-PlanField $bound Files
    Assert-Task ($known.Count -eq 2 -and $known.Name -notcontains 'late.ipa') 'A follow-up silently included new files.'
    [IO.File]::Delete($arrived)
    $s1 = Read-Plan $cmd
    $rows=Get-PlanField $s1 Files
    Assert-Task ($rows.Count -eq 2 -and @($rows|Where-Object Selected).Count -eq 1 -and !(Test-Path -LiteralPath $d)) 'Preview changed data or approved a conflict.'
    [IO.File]::Move($a,"$a.old")
    [IO.File]::WriteAllText($a,'report')
    Invoke-Plan $bound
    Assert-Task ((Get-PlanField $bound Failed) -eq 1 -and !(Test-Path -LiteralPath $d)) 'Follow-up approved a replaced input.'
    Invoke-Plan $s1
    Assert-Task ((Get-PlanField $s1 Failed) -eq 1 -and !(Test-Path -LiteralPath $d)) 'Replaced input accepted.'
    try {Invoke-Plan $s1; throw 'Replayed a consumed plan.'}
    catch {if ($_.Exception.GetBaseException() -isnot [InvalidOperationException]) {throw}}
    $s2 = Read-Plan $cmd
    [IO.File]::WriteAllText($d,'late arrival')
    Invoke-Plan $s2
    Assert-Task ((Get-PlanField $s2 Failed) -eq 1 -and [IO.File]::ReadAllText($d) -ceq 'late arrival') 'Destination changed after preview.'
    [IO.File]::Delete($d)
    $cancel=[Threading.CancellationTokenSource]::new()
    $cancel.Cancel()
    $s3 = Read-Plan $cmd
    Invoke-Plan $s3 $cancel.Token
    $cancel.Dispose()
    Assert-Task ((Get-PlanField $s3 Stopped) -and !(Test-Path -LiteralPath $d)) 'Cancellation left a file.'
    Set-Content -LiteralPath $a -Stream Zone.Identifier -Value '[ZoneTransfer] ZoneId=3' -Encoding Ascii -NoNewline
    $s4 = Read-Plan $cmd
    Invoke-Plan $s4
    Assert-Task ((Get-PlanField $s4 Verified) -eq 1 -and (Test-Path -LiteralPath $d) -and
        [IO.File]::ReadAllText($d) -ceq [IO.File]::ReadAllText($a)) 'No verified output.'
    Assert-Task ((Get-Content -LiteralPath $d -Stream Zone.Identifier -Raw) -ceq '[ZoneTransfer] ZoneId=3') 'Copy lost the source zone.'
    Assert-Task ([IO.File]::ReadAllText("$dest\b.ipa") -ceq 'keep') 'Overwrote pre-existing file.'
    $s5=Read-Plan $cmd
    Assert-Task (@((Get-PlanField $s5 Files) | Where-Object Selected).Count -eq 0) 'Repeat attempted an overwrite.'
    [IO.File]::Delete($d)
    $s6=Read-Plan $cmd.Replace('copy ','move ')
    Invoke-Plan $s6
    Assert-Task ((Get-PlanField $s6 Verified) -eq 1 -and !(Test-Path -LiteralPath $a) -and
        [IO.File]::ReadAllText($d) -ceq 'report') 'Move was not verified.'
    [IO.File]::WriteAllText("$from\app.zip",'first')
    [IO.File]::WriteAllText("$from\app (2).zip",'reserved')
    [IO.File]::WriteAllText("$nested\app.zip",'second')
    $zips=$cmd.Replace('.ipa','.zip')
    $z=Read-Plan $zips
    $pairs=Get-PlanField $z Files
    Assert-Task ($pairs.Count -eq 3 -and $pairs.OutputName -contains 'app (3).zip' -and
        $pairs.OutputName -contains 'app (2).zip') 'Same-name sources lost or occupied a reserved name.'
    Invoke-Plan $z
    Assert-Task ((Get-PlanField $z Verified) -eq 3 -and [IO.File]::ReadAllText("$dest\app.zip") -ceq 'first' -and
        [IO.File]::ReadAllText("$dest\app (2).zip") -ceq 'reserved' -and
        [IO.File]::ReadAllText("$dest\app (3).zip") -ceq 'second') 'Unexpected duplicate copy.'
    $againZips=Get-PlanField (Read-Plan $zips) Files
    Assert-Task (@($againZips|Where-Object Selected).Count -eq 0) 'Repeating a copy created another numbered version.'
    $paths = [string[]]@(1..3 | ForEach-Object {
        $path = Join-Path $dir ("report-$_" + '.csv')
        [IO.File]::WriteAllText($path,"sku,price" + [Environment]::NewLine + "001,$_" + [Environment]::NewLine)
        $path
    })
    $lesson = $dll.GetType('ReflexCore.Studio.ReplayFileLesson',$true)
    $offer = $lesson.GetMethod('ProposeAsync',$s).Invoke($null,@($paths,$none)).GetAwaiter().GetResult()
    $rule = $offer.Approve()
    $csv = $cmd.Replace('.ipa','.csv')
    $new = Join-Path $from 'new.csv'
    $changed = Join-Path $from 'changed.csv'
    [IO.File]::WriteAllText($new,"sku,price" + [Environment]::NewLine + "001,4")
    [IO.File]::WriteAllText($changed,"sku,price" + [Environment]::NewLine + "001,5")
    [IO.File]::WriteAllText("$from\invalid.csv","sku,price" + [Environment]::NewLine + "1,4")
    $rp=Read-Plan $csv
    $plan.GetMethod('RestrictAsync',$i).Invoke($rp,@($rule,$none)).GetAwaiter().GetResult() | Out-Null
    $rows=Get-PlanField $rp Files
    Assert-Task (@($rows|Where-Object Selected).Count -eq 2) 'The approved rule must select only valid reports.'
    $savedTime=[IO.File]::GetLastWriteTimeUtc($changed)
    [IO.File]::WriteAllText($changed,"sku,price" + [Environment]::NewLine + "999,5")
    [IO.File]::SetLastWriteTimeUtc($changed,$savedTime)
    Invoke-Plan $rp
    Assert-Task ((Get-PlanField $rp Verified) -eq 1 -and (Get-PlanField $rp Failed) -eq 1 -and
        [IO.File]::ReadAllText("$dest\new.csv") -ceq [IO.File]::ReadAllText($new) -and
        !(Test-Path -LiteralPath "$dest\invalid.csv") -and !(Test-Path -LiteralPath "$dest\changed.csv")) 'Reused stale approval.'
    Assert-Task ($null -eq (Read-Value $rp Template)) 'Partially failed copy offered a template.'
    [IO.File]::WriteAllText($changed,"sku,price" + [Environment]::NewLine + "001,5")
    $clean=Read-Plan $csv
    $restrict=$plan.GetMethod('RestrictAsync',$i)
    $restrict.Invoke($clean,@($rule,$none)).GetAwaiter().GetResult() | Out-Null
    Assert-Task ($null -eq (Read-Value $clean Template)) 'Unconfirmed preview offered a template.'
    Invoke-Plan $clean
    $recipe=Read-Value $clean Template
    $reportFile=Join-Path $dir 'check.txt'
    $null=$saveTask.Invoke($null,@([string]$reportFile,$recipe))
    $scriptText=[IO.File]::ReadAllText($reportFile)
    $expected=@('ReflexReplay 2','Copy .csv from Choose to Choose','Check columns fixed number-dot','') -join [Environment]::NewLine
    Assert-Task ($scriptText -ceq $expected) 'The portable check lost a role or exposed example data.'
    $imported=$loadTask.Invoke($null,@([string]$reportFile))
    $roles=Read-Value $imported RequiredColumns
    Assert-Task ($roles -ceq 'fixed number-dot' -and !(Read-Request 'same for .txt' $imported)) 'Unfiltered follow-up from a checked copy.'
    $decode=$portable.GetMethod('Decode',$s)
    $pasted=$decode.Invoke($null,@([string]($expected.Trim().Replace([Environment]::NewLine,[string][char]10))))
    Assert-Task ((Read-Value $pasted RequiredColumns) -ceq $roles -and !(Read-Value $pasted Source) -and
                 !(Read-Value $pasted Destination)) 'Pasting a task changed the rule or filled a private folder.'
    $simple=$decode.Invoke($null,@([string]([char]0xfeff+"ReflexReplay 1`r`nFind .ipa in Choose")))
    Assert-Task ((Read-Value $simple Extension) -ceq '.ipa' -and !(Read-Value $simple Source)) 'BOM on a pasted task.'
    try { $null=$decode.Invoke($null,@([string]($expected+'Delete .csv'))); throw 'Extra pasted instruction accepted.' }
    catch {if($_.Exception.GetBaseException() -isnot [IO.InvalidDataException]){throw}}
    $count++
    foreach($bad in 'fixed','fixed fixed','number-dot nonblank','fixed any','fixed  number-dot',('fixed '*256+'number-dot')) {
        [IO.File]::WriteAllText($privateFile,$expected.Replace('fixed number-dot',$bad))
        try { $null=$loadTask.Invoke($null,@([string]$privateFile)); throw 'Invalid roles were accepted.' }
        catch {if($_.Exception.GetBaseException() -isnot [IO.InvalidDataException]){throw}}
        $count++
    }
    foreach($bad in $expected.Replace('.csv','.ipa'),$expected.Replace('2','1'),$expected.Split([char]10)[0],($expected+'Copy .csv from Downloads to Desktop')) {
        [IO.File]::WriteAllText($privateFile,$bad)
        try { $null=$loadTask.Invoke($null,@([string]$privateFile)); throw 'Incomplete or invalid checked task accepted.' }
        catch {if($_.Exception.GetBaseException() -isnot [IO.InvalidDataException]){throw}}
        $count++
    }
    # Bind different names, row count and identifiers from one local TSV.
    $refPath=Join-Path $dir 'reference.tsv'
    $bindRule=$lesson.GetMethod('BindAsync',$s)
    foreach($bad in @("id`tscore`n010`tbroken","a`tb`tc`n01`t2`t3","code`tcount`n`t2")) {
        [IO.File]::WriteAllText($refPath,$bad)
        try { $null=$bindRule.Invoke($null,@([string]$refPath,$roles,$none)).GetAwaiter().GetResult(); throw 'Incompatible reference accepted.' }
        catch {if($_.Exception.GetBaseException() -isnot [IO.InvalidDataException]){throw}}
        $count++
    }
    [IO.File]::WriteAllText($refPath,"code`tcount`n010`t2`n011`t3")
    # A local hint is optional. It cannot change the template or perform the scan.
    $hint=$portable.GetMethod('Suggest',$s)
    [void][IO.Directory]::CreateDirectory("$dir\In")
    Assert-Task (!$hint.Invoke($null,@([string]$reportFile,$imported)) -and !(Test-Path -LiteralPath "$dir\Out")) 'Created a missing folder.'
    [void][IO.Directory]::CreateDirectory("$dir\Out")
    $set=$hint.Invoke($null,@([string]$reportFile,$imported))
    Assert-Task ($set -and (Get-PlanField $set Source) -ceq "$dir\In" -and (Get-PlanField $set Destination) -ceq "$dir\Out" -and
        (Get-PlanField $set Reference) -ieq $refPath -and !(Read-Value $imported Source)) 'Local reference not offered or silently applied.'
    Assert-Task (!$hint.Invoke($null,@($null,$pasted)) -and !$hint.Invoke($null,@([string]$taskFile,$ru))) 'Suggested neighbors for pasted text or standard folders.'
    [IO.File]::WriteAllText("$dir\Reference.csv","code,count`n010,2")
    Assert-Task (!$hint.Invoke($null,@([string]$reportFile,$imported))) 'Ambiguous local reference.'
    $null=$saveTask.Invoke($null,@([string]"$dir\plain.txt",$customTask))
    $plain=$hint.Invoke($null,@([string]"$dir\plain.txt",$customTask))
    Assert-Task ($plain -and !(Get-PlanField $plain Reference)) 'Ordinary copy inherited a report.'
    $proposal=$bindRule.Invoke($null,@([string]$refPath,$roles,$none)).GetAwaiter().GetResult()
    $rebound=$proposal.Approve()
    [IO.File]::WriteAllText("$from\good.csv","code,count`n010,22.5`n011,13")
    [IO.File]::WriteAllText("$from\lost.csv","code,count`n10,22.5`n011,13")
    $task=$request.GetMethod('WithFolders',$i).Invoke($imported,@([string]$from,[string]$dest))
    $fresh=$plan.GetMethod('Preview',$s).Invoke($null,@($task,$null,$none))
    try { Invoke-Plan $fresh;throw 'Unbound template permitted copying.' }
    catch {if($_.Exception.GetBaseException() -isnot [InvalidOperationException]){throw}}
    Assert-Task (!(Test-Path -LiteralPath "$dest\good.csv")) 'Copy before review.'
    $wrong=$bindRule.Invoke($null,@([string]$refPath,'fixed nonblank',$none)).GetAwaiter().GetResult().Approve()
    try { $restrict.Invoke($fresh,@($wrong,$none)).GetAwaiter().GetResult() | Out-Null;throw 'Required rule was weakened.' }
    catch {if($_.Exception.GetBaseException() -isnot [InvalidOperationException]){throw}}
    $restrict.Invoke($fresh,@($rebound,$none)).GetAwaiter().GetResult() | Out-Null
    $accepted=@((Get-PlanField $fresh Files) | Where-Object Selected)
    Assert-Task ($accepted.Count -eq 1 -and $accepted[0].Name -ceq 'good.csv') 'Local reference was ignored.'
    Invoke-Plan $fresh
    Assert-Task ((Get-PlanField $fresh Verified) -eq 1 -and (Read-Value (Read-Value $fresh Template) RequiredColumns) -ceq $roles -and
        [IO.File]::ReadAllText("$dest\good.csv") -ceq [IO.File]::ReadAllText("$from\good.csv") -and
        !(Test-Path -LiteralPath "$dest\lost.csv")) 'The transferred check failed.'
    # A follow-up changes just one input. Read the next app's TSV exports
    # against the same approved CSV check, with a new, empty selection.
    $asTsv=Read-Request 'теперь для .tsv' (Read-Value $fresh Template)
    $otherApp=Read-Request ('теперь из "'+$nested+'"') $asTsv
    Assert-Task ((Read-Value $otherApp Source) -ceq $nested -and (Read-Value $otherApp Destination) -ceq $dest -and
        (Read-Value $otherApp Extension) -ceq '.tsv' -and (Read-Value $otherApp RequiredColumns) -ceq $roles -and
        !(Read-Value $otherApp FromSearch)) 'The second export lost its required comparison.'
    [IO.File]::WriteAllText("$nested\next.tsv","code`tcount`n010`t35.5`n011`t20")
    [IO.File]::WriteAllText("$nested\wrong.tsv","code`tcount`n010`t35.5`n11`t20")
    $retry=$plan.GetMethod('Preview',$s).Invoke($null,@($otherApp,$null,$none))
    try { Invoke-Plan $retry;throw 'The previous copy authorized a new one.' }
    catch {if($_.Exception.GetBaseException() -isnot [InvalidOperationException]){throw}}
    $restrict.Invoke($retry,@($rebound,$none)).GetAwaiter().GetResult() | Out-Null
    $eligible=@((Get-PlanField $retry Files) | Where-Object Selected)
    Assert-Task ($eligible.Count -eq 1 -and $eligible[0].Name -ceq 'next.tsv' -and
        !(Test-Path -LiteralPath "$dest\next.tsv")) 'TSV transfer skipped the review.'
    Invoke-Plan $retry
    Assert-Task ((Get-PlanField $retry Verified) -eq 1 -and !(Test-Path -LiteralPath "$dest\wrong.tsv") -and
        [IO.File]::ReadAllText("$dest\next.tsv") -ceq [IO.File]::ReadAllText("$nested\next.tsv")) 'TSV check transfer failed.'
    $otherOutput=Read-Request ('now to "'+$dir+'\Out"') $otherApp
    Assert-Task ((Read-Value $otherOutput Destination) -ceq "$dir\Out" -and
        (Read-Value $otherOutput RequiredColumns) -ceq $roles -and !(Read-Request 'same for .xlsx' $otherOutput) -and
        !(Read-Request 'now to everywhere' $otherOutput) -and !(Read-Request 'now from Downloads and delete' $otherOutput) -and
        !(Read-Request 'теперь из загрузок')) 'An unsupported continuation widened a check.'
    # Teach an ordering from a verified subset. No names or prior folder bindings travel.
    $box="$dir\In";$target="$dir\Out";$when=[datetime]::UtcNow.AddDays(-2)
    function Add-Version([string]$name,[int]$bytes,[int]$hours) {
        $path=Join-Path $box $name
        [IO.File]::WriteAllBytes($path,[byte[]]::new($bytes))
        [IO.File]::SetLastWriteTimeUtc($path,$when.AddHours($hours))
    }
    Add-Version 'large.ipa' 90 1
    Add-Version 'new.ipa' 10 4
    Add-Version 'middle.ipa' 30 3
    # A system file of a different type cannot affect the IPA ranking.
    $metadata="$box\desktop.ini"
    Add-Version 'desktop.ini' 102 7
    [IO.File]::SetAttributes($metadata,[IO.FileAttributes]::System)
    try { $complete=Read-Plan ('find .ipa in "'+$box+'"') }
    finally { [IO.File]::SetAttributes($metadata,[IO.FileAttributes]::Normal);[IO.File]::Delete($metadata) }
    Assert-Task ((Get-PlanField $complete Skipped) -eq 0 -and (Get-PlanField $complete Found) -eq 3 -and
        (Read-Value $complete CanDemonstrate)) 'Unrelated system metadata suppressed a complete search.'
    # A follow-up may copy listed items, but a search with exclusions
    # cannot teach a ranking over the entire folder.
    $omitted="$box\excluded.ipa"
    Add-Version 'excluded.ipa' 11 5
    [IO.File]::SetAttributes($omitted,[IO.FileAttributes]::System)
    try { $subset=Read-Plan ('find .ipa in "'+$box+'"') }
    finally { [IO.File]::SetAttributes($omitted,[IO.FileAttributes]::Normal);[IO.File]::Delete($omitted) }
    $these=Read-Request ('copy them to "'+$dest+'"') (Get-PlanField $subset Request)
    $scopeCopy=$plan.GetMethod('Follow',$i).Invoke($subset,@($these,$none))
    foreach($row in (Get-PlanField $scopeCopy Files)) { $row.Selected=$row.Name -cne 'large.ipa' }
    Invoke-Plan $scopeCopy
    Assert-Task ((Get-PlanField $subset Skipped) -eq 1 -and (Get-PlanField $scopeCopy Verified) -eq 2 -and
        (Get-PlanField $scopeCopy Skipped) -eq 1 -and !(Read-Value $scopeCopy SuggestedSelection)) 'Copy them forgot the incomplete search and proposed a ranking.'
    $scope=' from "'+$box+'" to "'+$target+'"'
    $lessonPlan=Read-Plan ('copy .ipa'+$scope)
    foreach($row in (Get-PlanField $lessonPlan Files)) { $row.Selected=$row.Name -cne 'large.ipa' }
    Assert-Task (!(Read-Value $lessonPlan SuggestedSelection)) 'Proposed a choice before a verified operation.'
    Invoke-Plan $lessonPlan
    $pick=Read-Value $lessonPlan SuggestedSelection
    Assert-Task ((Read-Value $pick Code) -ceq 'newest 2' -and !(Test-Path -LiteralPath "$target\large.ipa")) 'Learned the wrong ranking.'
    $limitTask=$request.GetMethod('Select',$i).Invoke((Read-Value $lessonPlan Template),@($pick))
    $null=$saveTask.Invoke($null,@([string]"$dir\versions.txt",$limitTask))
    Assert-Task ([IO.File]::ReadAllText("$dir\versions.txt").Trim() -ceq ("ReflexReplay 1"+[Environment]::NewLine+"Copy newest 2 .ipa from Choose to Choose")) 'Selection recipe leaked a name or lost a limit.'
    $picked=$loadTask.Invoke($null,@([string]"$dir\versions.txt"))
    $next=(Read-Request 'теперь для .zip' $picked)
    Assert-Task ((Read-Value (Read-Value $next Selection) Code) -ceq 'newest 2') 'Changing extension widened the selection.'
    $limited=$request.GetMethod('WithFolders',$i).Invoke($picked,@([string]$box,[string]$target))
    $changed=Read-Request ('теперь в "'+$dest+'"') $limited
    Assert-Task ((Read-Value $changed Destination) -ceq $dest -and (Read-Value $changed Source) -ceq $box -and
        (Read-Value (Read-Value $changed Selection) Code) -ceq 'newest 2') 'Changing folders dropped the selection limit.'
    $oldFound=Read-Plan ('find .ipa in "'+$box+'"')
    $top=Read-Plan ('найди 2 последних файла .ipa в "'+$box+'"')
    $view=Get-PlanField $top Files
    Assert-Task ((Get-PlanField $top Found) -eq 3 -and $view.Count -eq 2 -and $view[0].Name -ceq 'new.ipa' -and
        $view[1].Name -ceq 'middle.ipa' -and !($view|Where-Object Selected)) 'Ranked Find selected a file for writing or lost the requested order.'
    $query=Read-Value $top Template
    $null=$saveTask.Invoke($null,@([string]"$dir\latest.txt",$query))
    $restored=$loadTask.Invoke($null,@([string]"$dir\latest.txt"))
    Assert-Task ((Read-Value $restored Intent).ToString() -ceq 'Find' -and (Read-Value $restored Source) -ceq '' -and
        (Read-Value (Read-Value $restored Selection) Code) -ceq 'newest 2') 'The saved search changed its scope or intent.'
    $both=Read-Request ('copy them to "'+$dir+'"') $query
    $one=Read-Request 'copy newest of them to Desktop' $query
    Assert-Task ((Read-Value (Read-Value $one Selection) Count) -eq 1 -and !(Read-Request 'copy newest 3 of them to Desktop' $query) -and
        !(Read-Request 'copy largest of them to Desktop' $query) -and !(Read-Request 'move them to Desktop' $query)) 'A follow-up widened or replaced the search ranking.'
    $prior=Get-PlanField $oldFound Request
    $newest=Read-Request ('скопируй 2 самых новых из них в "'+$target+'"') $prior
    Assert-Task ((Read-Value $newest FromSearch) -and (Read-Value (Read-Value $newest Selection) Code) -ceq 'newest 2') 'Russian refinement lost the search.'
    Add-Version 'arrived.ipa' 100 8
    $copyList=$plan.GetMethod('Follow',$i).Invoke($top,@($both,$none))
    Invoke-Plan $copyList
    Assert-Task ((Get-PlanField $copyList Verified) -eq 2 -and (Read-Value (Read-Value (Read-Value $copyList Template) Selection) Code) -ceq 'newest 2' -and
        (Test-Path "$dir\new.ipa") -and (Test-Path "$dir\middle.ipa") -and !(Test-Path "$dir\arrived.ipa")) 'Ranked Copy changed the list or lost its saved cutoff.'
    $ranked=Get-PlanField (Read-Plan ('find largest 2 .ipa in "'+$box+'"')) Files
    Assert-Task ($ranked.Count -eq 2 -and $ranked[0].Name -ceq 'arrived.ipa' -and $ranked[1].Name -ceq 'large.ipa') 'A fresh search missed a new candidate.'
    $followPlan=$plan.GetMethod('Follow',$i).Invoke($oldFound,@($newest,$none))
    $set=Get-PlanField $followPlan Files
    Assert-Task ($set.Count -eq 2 -and $set[0].Name -ceq 'new.ipa' -and !($set|Where-Object Selected)) 'A follow-up rescanned or substituted a different file for a conflict.'
    $current=$plan.GetMethod('Preview',$s).Invoke($null,@($limited,$null,$none))
    $set=Get-PlanField $current Files
    Assert-Task ($set.Count -eq 2 -and $set[0].Name -ceq 'arrived.ipa' -and $set[0].Selected -and !$set[1].Selected) 'A saved rule must rank current inputs before conflicts.'
    Invoke-Plan $current
    Assert-Task ((Get-PlanField $current Verified) -eq 1 -and !(Read-Value $current SuggestedSelection) -and !(Test-Path "$target\large.ipa")) 'Ranked replay expanded the selection.'
    $big=Get-PlanField (Read-Plan ('скопируй 2 самых больших .ipa'+$scope)) Files
    Assert-Task ($big.Count -eq 2 -and $big[1].Name -ceq 'large.ipa') 'Largest order not respected.'
    $recent=Read-Request 'скопируй 2 последних файла .ipa из загрузок на рабочий стол'
    Assert-Task ((Read-Value (Read-Value $recent Selection) Code) -ceq 'newest 2' -and
                 (Read-Value $recent Destination) -ceq (Read-Value $ru Destination)) 'Lost explicit destination or count.'
    Assert-Task (!(Read-Request 'copy the newest to Desktop') -and !(Read-Request 'move newest 2 .ipa from Downloads to Desktop')) 'Invented a search or a ranked move.'
    Add-Version 'tie.ipa' 19 8
    try { $null=Read-Plan ('copy latest .ipa'+$scope);throw 'Chose between equal timestamps.' }
    catch {if($_.Exception.GetBaseException().GetType().Name -cne 'Unclear'){throw}}
    $count++
    foreach($k in 1,2,3) {Add-Version ("item$k.dat") ($k*7) $k}
    $ambiguous=Read-Plan ('copy .dat'+$scope)
    foreach($row in (Get-PlanField $ambiguous Files)) { $row.Selected=$row.Name -ceq 'item3.dat' }
    Invoke-Plan $ambiguous
    Assert-Task (!(Read-Value $ambiguous SuggestedSelection)) 'The largest file was the newest too. Do not infer either rule.'
    # A verified ranking may be suggested on a new list. It never silently
    # changes a checkbox, grants a copy or learns from following itself.
    function Choice($entry,[string]$action,$argument) {
        $entry.GetType().GetMethod($action,$i).Invoke($entry,@($argument))
    }
    function New-MemoryStore {
        $dll.GetType('ReflexCore.Studio.ReplayChoiceStore',$true).GetConstructors($i)[0].Invoke(@([string]$dir))
    }
    function Load-Choices($store) { $store.GetType().GetMethod('Load',$i).Invoke($store,@()) }
    $memoryStore=New-MemoryStore
    $off=Load-Choices $memoryStore
    Assert-Task (!$off.Enabled -and !(Choice $off Observe $lessonPlan) -and !(Choice $off LearnCheck $clean)) 'Choices must be opt-in.'
    $off.Enabled=$true
    Assert-Task (!(Choice $off LearnCheck $rp)) 'Partially failed copy taught a report check.'
    $taught=Choice $off LearnCheck $clean
    # A previous save can release the mutex before its last handle closes.
    # Having a handle open does not mean a writer is in the critical section.
    $idleGate=[Threading.Mutex]::new($false,'Local\ReflexCore.Replay.Save')
    try { Choice $memoryStore Save $taught }
    finally { $idleGate.Dispose() }
    $taught=Load-Choices $memoryStore
    Assert-Task ($taught.Version -eq 1 -and $taught.ReportColumns -ceq $roles) 'A single check must still use the original format.'
    # A four-column export lesson and then an ordinary file choice must
    # preserve the first two-column task lesson, even across a restart.
    [string[]]$builds=foreach($n in 1..4) {
        $p=Join-Path $dir "build-$n.csv"
        [IO.File]::WriteAllText($p,"project,warnings,errors,elapsed`nStudio,0,0,$n.25")
        $p
    }
    $proposal=$lesson.GetMethod('ProposeAsync',$s).Invoke($null,@([string[]]$builds[0..2],$none)).GetAwaiter().GetResult()
    $outcome=$lesson.GetMethod('CheckAsync',$i).Invoke($proposal.Approve(),@($builds[3],$none)).GetAwaiter().GetResult()
    $batch=[Array]::CreateInstance($outcome.GetType(),1)
    $batch.SetValue($outcome,0)
    $both=$taught.GetType().GetMethod('LearnExports',$i).Invoke($taught,(,$batch))
    $memory=Choice $both Observe $lessonPlan
    Assert-Task ($memory.Examples.Count -eq 1 -and !(Choice $memory Observe $lessonPlan) -and
        !(Choice $memory Observe $scopeCopy) -and !(Choice $memory Observe $current)) 'Counted repetition, an incomplete scope or an explicit limit.'
    Choice $memoryStore Save $memory
    $store2=New-MemoryStore
    $memory=Load-Choices $store2
    $payload=$memory|ConvertTo-Json -Compress -Depth 4
    Assert-Task ($memory.Enabled -and $memory.Examples.Count -eq 1 -and $payload -notmatch '\.ipa|middle\.|[\\/]input files') 'Local choice retained a name or lost a witness.'
    Assert-Task ($memory.ReportColumns -ceq 'fixed fixed fixed number-dot' -and $memory.EarlierColumns.Count -eq 1 -and
        $memory.EarlierColumns[0] -ceq $roles -and $memory.Version -eq 2 -and $memory.Salt -eq $off.Salt) 'The second lesson or a file choice erased the first report check.'
    Assert-Task ($payload -notmatch '"sku"|"price"|\.csv|elapsed|Studio' -and
        !(Choice $memory ChecksFor $imported) -and !(Choice $memory ChecksFor (Read-Request 'copy .ipa'))) 'Stored raw columns or overrode a required rule.'
    $bindSaved=$lesson.GetMethod('BindReferenceAsync',$s)
    [string[]]$available=Read-Value $memory SavedChecks
    $review=$bindSaved.Invoke($null,@($builds[3],$available,$none)).GetAwaiter().GetResult()
    $validReview=$review.GetType().GetMethod('AvailableIn',$i)
    Assert-Task ($validReview.Invoke($review,(,$available)) -and !$validReview.Invoke($review,(,[string[]]@($roles))) -and
        $validReview.Invoke($proposal,(,[string[]]@())) -and (Read-Value $review.Approve() Columns) -ceq $memory.ReportColumns) 'A pending reference survived a replacement or a fresh lesson was lost.'
    foreach($bad in "id,other,score`nA,b,2","id,score`nA,unknown") {
        [IO.File]::WriteAllText("$dir\wrong.csv",$bad)
        try { $null=$bindSaved.Invoke($null,@("$dir\wrong.csv",$available,$none)).GetAwaiter().GetResult(); throw 'Wrong width or invalid numeric value accepted.' }
        catch {if($_.Exception.GetBaseException() -isnot [IO.InvalidDataException]){throw}}
        $count++
    }
    $three=Choice $memory RememberColumns 'fixed nonblank fixed'
    $replaced=Choice $three RememberColumns 'fixed nonblank'
    $bounded=Choice $replaced RememberColumns 'fixed fixed fixed fixed nonblank'
    Assert-Task (((Read-Value $replaced SavedChecks) -join '/') -ceq 'fixed nonblank/fixed nonblank fixed/fixed fixed fixed number-dot' -and
        ((Read-Value $bounded SavedChecks) -join '/') -ceq 'fixed fixed fixed fixed nonblank/fixed nonblank/fixed nonblank fixed') 'Checks were duplicated or the wrong width was evicted.'
    $replaced.EarlierColumns[0]=$roles
    try { $replaced.GetType().GetMethod('Validate',$i).Invoke($replaced,@()); throw 'Conflicting rules for one width accepted.' }
    catch {if($_.Exception.GetBaseException() -isnot [IO.InvalidDataException]){throw}}
    $count++
    # The next application uses a different header, fixed ID and separator.
    # A follow-up still owns only the old search. A new matching file arriving
    # after Find must not slip in when applying the learned check.
    $localReference="$dir\inventory.csv"
    [IO.File]::WriteAllText($localReference,"rack,stock`nA02,44")
    [IO.File]::WriteAllText("$box\stock.tsv","rack`tstock`nA02`t31")
    [IO.File]::WriteAllText("$box\other.tsv","rack`tstock`nB10`t31")
    $searchTsv=Read-Plan ('find .tsv in "'+$box+'"')
    $copyTsv=Read-Request ('copy them to "'+$target+'"') (Read-Value $searchTsv Template)
    [string[]]$checks=Choice $memory ChecksFor $copyTsv
    $inventoryRule=$bindSaved.Invoke($null,@([string]$localReference,$checks,$none)).GetAwaiter().GetResult().Approve()
    $fromExperience=$request.GetMethod('RequireColumns',$i).Invoke($copyTsv,@((Read-Value $inventoryRule Columns)))
    Assert-Task ((Read-Value $fromExperience FromSearch) -and (Read-Value $fromExperience RequiredColumns) -ceq $roles -and
        !(Read-Value $copyTsv RequiredColumns)) 'Reusing a check widened an old search or mutated the first request.'
    [IO.File]::Copy("$box\stock.tsv","$box\new-arrival.tsv")
    $inventory=$plan.GetMethod('Follow',$i).Invoke($searchTsv,@($fromExperience,$none))
    try { Invoke-Plan $inventory; throw 'Remembered columns authorized an unreviewed copy.' }
    catch {if($_.Exception.GetBaseException() -isnot [InvalidOperationException]){throw}}
    $restrict.Invoke($inventory,@($inventoryRule,$none)).GetAwaiter().GetResult() | Out-Null
    Invoke-Plan $inventory
    Assert-Task ((Get-PlanField $inventory Verified) -eq 1 -and !(Choice $memory LearnCheck $inventory) -and
        [IO.File]::ReadAllText("$target\stock.tsv") -ceq [IO.File]::ReadAllText("$box\stock.tsv") -and
        !(Test-Path "$target\other.tsv") -and !(Test-Path "$target\new-arrival.tsv")) 'Checked transfer approved the wrong report or voted for itself.'
    Assert-Task (!(Choice $off LearnCheck $inventory) -and (Read-Value $inventoryRule Columns) -ceq $roles) 'A reused rule must not repopulate empty memory or lose the saved recipe.'
    function New-RankedSet([string]$ext) {
        Add-Version "bulk.$ext" 99 1
        Add-Version "late.$ext" 11 5
        Add-Version "next.$ext" 50 4
        Read-Plan ("copy .$ext"+$scope)
    }
    # The unselected file became the newest after preview. Its size is
    # unchanged. Keep both verified copies without teaching the stale order.
    $stale=New-RankedSet 'psd'
    foreach($row in (Get-PlanField $stale Files)) { $row.Selected=$row.Name -cne 'bulk.psd' }
    [IO.File]::SetLastWriteTimeUtc("$box\bulk.psd",$when.AddHours(6))
    Invoke-Plan $stale
    Assert-Task ((Get-PlanField $stale Verified) -eq 2 -and (Get-PlanField $stale Failed) -eq 0 -and
        (Test-Path "$target\late.psd") -and (Test-Path "$target\next.psd") -and !(Test-Path "$target\bulk.psd") -and
        !(Read-Value $stale SuggestedSelection) -and !(Choice $off Observe $stale)) 'An outdated comparison taught a ranking or lost verified files.'
    # Show Replay a selection made outside the app. A new search can
    # reuse the result without repeating any mouse or keyboard actions.
    $null=New-RankedSet 'pdf'
    $null=New-RankedSet 'docx'
    $finder=Read-Plan ('find .pdf in "'+$box+'"')
    $docs=Read-Plan ('find .docx in "'+$box+'"')
    [IO.File]::Copy("$box\late.pdf","$target\late.pdf")
    [IO.File]::Copy("$box\next.pdf","$target\next.pdf")
    $study=$off.GetType().GetMethod('Study',$i)
    $transfer=$study.Invoke($off,@($finder,[string]$target,$none))
    $shown=$transfer.Item1
    $proposal=Choice $shown Suggest $docs
    Assert-Task ($transfer.Item2 -eq 2 -and $proposal -and !(Test-Path "$target\bulk.pdf") -and
        (Get-PlanField $finder Verified) -eq 0 -and
        !$study.Invoke($shown,@($finder,[string]$target,$none)).Item1) 'External copies wrote data, caused double counting or lost the rule.'
    $focused=Choice $docs FocusSearch $proposal
    Assert-Task ((Get-PlanField $docs Files).Count -eq 3 -and (Get-PlanField $focused Files).Count -eq 2 -and
        !((Get-PlanField $focused Files)|Where-Object Selected) -and !(Choice $shown CanStudy $focused) -and
        (Read-Value (Read-Value (Read-Value $focused Template) Selection) Code) -ceq 'newest 2') 'A suggested view changed the original search or enabled self-teaching.'
    Add-Version 'after.docx' 200 12
    $copyDocs=Read-Request ('copy them to "'+$dest+'"') (Read-Value $focused Template)
    $batch=$plan.GetMethod('Follow',$i).Invoke($focused,@($copyDocs,$none))
    Invoke-Plan $batch
    Assert-Task ((Get-PlanField $batch Verified) -eq 2 -and (Test-Path "$dest\late.docx") -and (Test-Path "$dest\next.docx") -and
        !(Test-Path "$dest\after.docx") -and !(Test-Path "$dest\bulk.docx") -and !(Choice $shown Observe $batch)) 'Copy them escaped the selected search snapshot.'
    try { $null=$study.Invoke($off,@($finder,[string]$target,[Threading.CancellationToken]::new($true)));throw 'Cancelled study became evidence.' }
    catch {if($_.Exception.GetBaseException() -isnot [OperationCanceledException]){throw}}
    $count++
    $different=[IO.File]::ReadAllBytes("$target\late.pdf")
    $different[0]=1
    [IO.File]::WriteAllBytes("$target\late.pdf",$different)
    try { $null=$study.Invoke($off,@($finder,[string]$target,$none));throw 'An unrelated file of the same size was learned.' }
    catch {if($_.Exception.GetBaseException() -isnot [IO.InvalidDataException]){throw}}
    try { $null=$study.Invoke($off,@($finder,[string]$box,$none));throw 'Original folder was learned.' }
    catch {if($_.Exception.GetBaseException().GetType().Name -ne 'Unclear'){throw}}
    $count+=2
    # Explicit teaching uses the current search snapshot. It needs no copy,
    # and looking at the same files twice is still just one example.
    $pick=$off.GetType().GetMethod('StudyOriginals',$i)
    $picked=[string[]]@("$box\late.pdf","$box\next.pdf")
    $lessonOnly=$pick.Invoke($off,@($finder,$picked,$none))
    Assert-Task ($lessonOnly.Item2 -eq 2 -and (Choice $lessonOnly.Item1 Suggest $docs) -and
        !$pick.Invoke($shown,@($finder,$picked,$none)).Item1 -and !(Get-PlanField $finder Verified) -and
        !(Test-Path "$target\bulk.pdf")) 'Picking originals copied, failed to transfer or voted twice.'
    $disabled=Load-Choices (New-MemoryStore)
    $disabled.Enabled=$false
    try { $null=$pick.Invoke($disabled,@($finder,$picked,$none));throw 'Taught while disabled.' }
    catch {if($_.Exception.GetBaseException() -isnot [InvalidOperationException]){throw}}
    try { $null=$pick.Invoke($off,@($finder,$picked,[Threading.CancellationToken]::new($true)));throw 'Cancellation ignored.' }
    catch {if($_.Exception.GetBaseException() -isnot [OperationCanceledException]){throw}}
    $count+=2
    foreach($invalid in @(@("$box\late.pdf","$box\late.pdf"),@("$box\late.pdf","$target\next.pdf"),
        @("$box\late.pdf","$box\next.pdf","$box\bulk.pdf"))) {
        try { $null=$pick.Invoke($off,@($finder,[string[]]$invalid,$none));throw 'Invalid selection was accepted.' }
        catch {if($_.Exception.GetBaseException().GetType().Name -ne 'Unclear'){throw}}
        $count++
    }
    Add-Version "bulk.pdf" 100 8
    try { $null=$pick.Invoke($off,@($finder,$picked,$none));throw 'Changed alternative became evidence.' }
    catch {if($_.Exception.GetBaseException() -isnot [IO.InvalidDataException]){throw}}
    $count++
    # Selecting from an ordinary Find must not replace the independently
    # demonstrated preference for checked exports of the same files.
    $orders=Join-Path $dir 'two contexts'
    [void][IO.Directory]::CreateDirectory($orders)
    foreach($n in 1..3) {
        $path=Join-Path $orders "order$n.csv"
        [IO.File]::WriteAllText($path,"sku,price" + [Environment]::NewLine + "001," + ('1' * (4-$n)))
        [IO.File]::SetLastWriteTimeUtc($path,$when.AddHours($n))
    }
    $checked=Read-Plan ('copy .csv from "'+$orders+'" to "'+$target+'"')
    $restrict.Invoke($checked,@($rule,$none)).GetAwaiter().GetResult() | Out-Null
    foreach($f in (Get-PlanField $checked Files)) { $f.Selected=$f.Name -ceq 'order1.csv' }
    Invoke-Plan $checked
    $strictChoice=Choice $off Observe $checked
    $normal=Read-Plan ('find .csv in "'+$orders+'"')
    Assert-Task ($strictChoice -and !(Choice $strictChoice Suggest $normal)) 'Checked ranking leaked into an ordinary search.'
    # The orders were studied only as checked reports. They can still
    # distinguish size from date for an unrelated ordinary search.
    foreach($n in 1..3) { Add-Version "rank$n.csv" $n $n }
    $correlated=Read-Plan ('find .csv in "'+$box+'"')
    $ambiguousCsv=$pick.Invoke($strictChoice,@($correlated,[string[]]@("$box\rank3.csv"),$none)).Item1
    Assert-Task (!(Choice $ambiguousCsv Suggest $normal) -and (Choice $ambiguousCsv Clarify $normal) -and
        !(Choice $ambiguousCsv Clarify $correlated)) 'A checked lesson hid a useful clarification for regular searches.'
    $contexts=$pick.Invoke($strictChoice,@($normal,[string[]]@("$orders\order3.csv"),$none)).Item1
    Assert-Task ($contexts.Examples.Count -eq 2 -and (Read-Value (Choice $contexts LocalRule $normal) Newest) -and
        !(Read-Value (Choice $contexts LocalRule $checked) Newest)) 'One context erased the other selection.'
    $separate=$memoryStore.GetType().GetConstructors($i)[0].Invoke(@([string]$orders))
    $null=Load-Choices $separate
    Choice $separate Save $contexts
    $reopened=Load-Choices ($memoryStore.GetType().GetConstructors($i)[0].Invoke(@([string]$orders)))
    Assert-Task ($reopened.Examples.Count -eq 2 -and !(Choice $reopened Observe $checked) -and
        !$pick.Invoke($reopened,@($normal,[string[]]@("$orders\order3.csv"),$none)).Item1 -and
        (Read-Value (Choice $reopened LocalRule $normal) Newest) -and
        !(Read-Value (Choice $reopened LocalRule $checked) Newest)) 'Reload changed a preference or learned the same selection twice.'
    # One user chooses the largest checked price list but the newest build.
    # The same two-column table with a text role is a third, unseen context.
    $buildFolder=Join-Path $dir 'timings'
    [void][IO.Directory]::CreateDirectory($buildFolder)
    foreach($n in 1..3) {
        $p=Join-Path $buildFolder "timing$n.csv"
        [IO.File]::WriteAllText($p,"project,warnings,errors,elapsed`nStudio,0,0," + ('1' * (4-$n)))
        [IO.File]::SetLastWriteTimeUtc($p,$when.AddHours($n))
    }
    $timings=Read-Plan ('copy .csv from "'+$buildFolder+'" to "'+$target+'"')
    $restrict.Invoke($timings,@($review.Approve(),$none)).GetAwaiter().GetResult() | Out-Null
    Assert-Task (!(Choice $reopened Suggest $timings)) 'A different checked schema inherited a price list ranking.'
    foreach($f in (Get-PlanField $timings Files)) { $f.Selected=$f.Name -ceq 'timing3.csv' }
    Invoke-Plan $timings
    $rankings=Choice $reopened Observe $timings
    Choice $separate Save $rankings
    $rankings=Load-Choices ($memoryStore.GetType().GetConstructors($i)[0].Invoke(@([string]$orders)))
    $textOnly=$bindRule.Invoke($null,@($paths[0],'fixed nonblank',$none)).GetAwaiter().GetResult().Approve()
    $otherRule=Read-Plan ('copy .csv from "'+$orders+'" to "'+$dest+'"')
    $restrict.Invoke($otherRule,@($textOnly,$none)).GetAwaiter().GetResult() | Out-Null
    Assert-Task ((Read-Value (Choice $rankings LocalRule $timings) Newest) -and
        !(Read-Value (Choice $rankings LocalRule $checked) Newest) -and !(Choice $rankings Suggest $otherRule) -and
        !$rankings.ReportColumns -and $rankings.Examples.Count -eq 3) 'Separate checked rankings mixed, or checking an imported rule made it reusable.'
    # Old checked selections predate the role association. Do not guess.
    $reopened.Version=1
    # Windows PowerShell coerces a direct string assignment to "".
    foreach($e in $reopened.Examples){$e.GetType().GetProperty('Columns').SetValue($e,$null,$null)}
    $reopened.GetType().GetMethod('Validate',$i).Invoke($reopened,@())
    Assert-Task (!(Choice $reopened LocalRule $checked) -and (Read-Value (Choice $reopened LocalRule $normal) Newest)) 'An old checked preference leaked or ordinary choices disappeared.'
    $changedOrder=Read-Plan ('copy .csv from "'+$orders+'" to "'+$dest+'"')
    $restrict.Invoke($changedOrder,@($rule,$none)).GetAwaiter().GetResult() | Out-Null
    foreach($f in (Get-PlanField $changedOrder Files)) { $f.Selected=$f.Name -ceq 'order1.csv' }
    [IO.File]::Delete("$orders\order2.csv")
    Invoke-Plan $changedOrder
    Assert-Task ((Get-PlanField $changedOrder Verified) -eq 1 -and (Get-PlanField $changedOrder Failed) -eq 0 -and
        [IO.File]::ReadAllText("$dest\order1.csv") -ceq [IO.File]::ReadAllText("$orders\order1.csv") -and
        !(Choice $off LearnCheck $changedOrder) -and !(Choice $off Observe $changedOrder) -and
        !(Read-Value $changedOrder SuggestedSelection)) 'A missing alternative taught a checked lesson or invalidated a verified copy.'
    # A useful next example separates predictions. Repeating the same
    # batch, a tie or another correlated batch tells us nothing new.
    foreach($ext in 'wav','mp3','flac') {
        Add-Version "one.$ext" 10 1
        Add-Version "two.$ext" 20 2
        Add-Version "three.$ext" 30 3
    }
    $training=Read-Plan ('find .wav in "'+$box+'"')
    $sound=$pick.Invoke($off,@($training,[string[]]@("$box\three.wav"),$none)).Item1
    $unhelpful=Read-Plan ('find .flac in "'+$box+'"')
    Assert-Task (!(Choice $sound Suggest $training) -and (Choice $sound NextExample $training) -match 'date and size' -and
        !(Choice $sound Clarify $training) -and
        !(Choice $sound Clarify $unhelpful)) 'A repeated or correlated batch prompted a redundant lesson.'
    Add-Version "one.mp3" 30 1
    $tied=Read-Plan ('find .mp3 in "'+$box+'"')
    Assert-Task (!(Choice $sound Clarify $tied)) 'An ambiguous tie requested a lesson.'
    Add-Version "one.mp3" 40 1
    $useful=Read-Plan ('find .mp3 in "'+$box+'"')
    $prompt=Choice $sound Clarify $useful
    Assert-Task ($prompt -match 'newest file' -and $prompt -match 'largest file' -and
        !(Choice $sound Suggest $useful) -and !((Get-PlanField $useful Files) | Where-Object Selected) -and
        $sound.Examples.Count -eq 1) 'Clarification selected a prediction, missed a contrast or taught itself.'
    $decided=$pick.Invoke($sound,@($useful,[string[]]@("$box\one.mp3"),$none)).Item1
    Assert-Task (!(Choice $decided Clarify $unhelpful) -and
        (Read-Value (Read-Value (Choice $decided Suggest $unhelpful) Rule) Code) -ceq 'largest 1') 'Second choice did not resolve the ambiguity.'
    $mobile=New-RankedSet apk
    $archive=New-RankedSet zip
    $hint=Choice $memory Suggest $mobile
    $mobileFiles=Get-PlanField $mobile Files
    Assert-Task ($hint -and !(Choice $memory Suggest $archive) -and
        @($mobileFiles|Where-Object Selected).Count -eq 3 -and !(Test-Path "$target\late.apk")) 'Unexpected preselection or premature transfer.'
    try { Choice $archive UseChoice $hint; throw 'Hint crossed previews.' }
    catch {if($_.Exception.GetBaseException() -isnot [InvalidOperationException]){throw}}
    Choice $mobile UseChoice $hint
    Assert-Task (!(Test-Path "$target\late.apk") -and !($mobileFiles|Where-Object Name -eq 'bulk.apk').Selected) 'A hint wrote data or preferred size.'
    Choice $mobile UseChoice $null
    Assert-Task (@($mobileFiles|Where-Object Selected).Count -eq 3) 'Undo did not restore the full list.'
    Choice $mobile UseChoice $hint
    Invoke-Plan $mobile
    Assert-Task ((Get-PlanField $mobile Verified) -eq 2 -and !(Choice $memory Observe $mobile) -and
        (Read-Value (Read-Value (Read-Value $mobile Template) Selection) Code) -ceq 'newest 2' -and
        !(Test-Path "$target\bulk.apk")) 'Suggested result taught itself or Repeat lost its limit.'
    foreach($row in (Get-PlanField $archive Files)) { $row.Selected=$row.Name -cne 'bulk.zip' }
    Invoke-Plan $archive
    $broad=Choice $memory Observe $archive
    $video=New-RankedSet mp4
    $across=Choice $broad Suggest $video
    Assert-Task ($across -and (Read-Value (Read-Value $across Rule) Code) -ceq 'newest 2') 'Two families did not transfer to a third.'
    Choice $video UseChoice $across
    foreach($row in (Get-PlanField $video Files)){ $row.Selected=$row.Name -ceq 'bulk.mp4' }
    Invoke-Plan $video
    $changedMemory=Choice $broad Observe $video
    $movie=New-RankedSet mov
    $photo=New-RankedSet jpg
    $corrected=Choice $changedMemory Suggest $movie
    Assert-Task (!(Choice $changedMemory Suggest $photo) -and
        (Read-Value (Read-Value $corrected Rule) Code) -ceq 'largest 1') 'Correction failed to specialize a family or leaked into another.'
    foreach($row in (Get-PlanField $movie Files)){ $row.Selected=$row.Name -cne 'bulk.mov' }
    Invoke-Plan $movie
    $conflict=Choice $changedMemory Observe $movie
    $otherMovie=New-RankedSet mkv
    Assert-Task (!(Choice $conflict Suggest $otherMovie)) 'Opposite choices should pause the suggestion.'
    Add-Version 'tie.mkv' 10 4
    Assert-Task (!(Choice $broad Suggest (Read-Plan ('copy .mkv'+$scope)))) 'A tie across the learned cutoff was silently resolved.'
    # A two-project demonstration can also mean "newest 2 overall".
    # With three projects that explanation fails. A fourth, entirely new
    # input tree must yield four winners, including an older project.
    function New-Projects([string]$ext,[int]$projects,[bool]$separate=$false) {
        for ($j=1;$j -le $projects;$j++) {
            [void][IO.Directory]::CreateDirectory("$box\team-$j")
            $hour=if($separate){3*$j}else{1}
            Add-Version "team-$j\old-$j.$ext" 50 $hour
            Add-Version "team-$j\release-$j.$ext" 10 ($hour+1)
        }
        Read-Plan ("copy .$ext"+$scope)
    }
    function Copy-Releases($set) {
        foreach ($row in (Get-PlanField $set Files)) { $row.Selected=$row.Name -like 'release-*' }
        Invoke-Plan $set
    }
    $two=New-Projects 'msi' 2
    $three=New-Projects 'msix' 3
    $four=New-Projects 'aab' 4 $true
    # Each project has the same output names. A flattened copy folder
    # would lose the project, but the selected original paths preserve it.
    foreach($j in 1..2) {
        Add-Version "team-$j\before.heic" 80 ($j*4)
        Add-Version "team-$j\after.heic" 20 ($j*4+1)
    }
    $photos=Read-Plan ('find .heic in "'+$box+'"')
    $photoPicks=[string[]]@("$box\team-1\after.heic","$box\team-2\after.heic")
    $photoMemory=$pick.Invoke($off,@($photos,$photoPicks,$none)).Item1
    $images=New-Projects 'webp' 3 $true
    $photoOffer=Choice $photoMemory Suggest $images
    Assert-Task (!(Read-Value $photos CanCompareCopies) -and (Read-Value $photoOffer Count) -eq 3 -and
        (Read-Value (Read-Value $photoOffer Rule) PerFolder) -and !(Test-Path "$target\after.heic")) 'Repeated file names lost the demonstrated per-folder choice.'
    Copy-Releases $two
    $pair=Choice $off Observe $two
    Assert-Task ($pair -and !(Read-Value $two SuggestedSelection) -and !(Choice $pair Suggest $three)) 'Ambiguous directory choice produced a rule.'
    Copy-Releases $three
    $projects=Choice $pair Observe $three
    $each=Choice $projects Suggest $four
    Assert-Task ($each -and (Read-Value $each Count) -eq 4 -and (Read-Value (Read-Value $each Rule) Code) -ceq 'newest per folder') 'Did not infer a variable project count.'
    Choice $four UseChoice $each
    $chosen=@((Get-PlanField $four Files)|Where-Object Selected)
    Assert-Task ($chosen.Count -eq 4 -and !($chosen|Where-Object Name -like 'old-*') -and !(Test-Path "$target\release-1.aab")) 'The current preview grew or chose across folders.'
    Invoke-Plan $four
    $learned=Read-Value $four Template
    Assert-Task ((Get-PlanField $four Verified) -eq 4 -and !(Choice $projects Observe $four) -and
        (Read-Value (Read-Value $learned Selection) PerFolder)) 'Variable count was confused with an override.'
    $null=$saveTask.Invoke($null,@([string]"$dir\per-project.txt",$learned))
    $restored=$loadTask.Invoke($null,@([string]"$dir\per-project.txt"))
    Assert-Task ((Read-Value (Read-Value $restored Selection) Code) -ceq 'newest per folder' -and
        [IO.File]::ReadAllText("$dir\per-project.txt") -notmatch 'team-|release-') 'Save or reload exposed a project or forgot the folder rule.'
    $largest=Read-Plan ('найди самый большой .msix в каждой папке в "'+$box+'"')
    $newest=Read-Plan ('find newest per folder .msix in "'+$box+'"')
    Assert-Task ((Get-PlanField $largest Files).Count -eq 3 -and !((Get-PlanField $largest Files)|Where-Object Name -like 'release-*') -and
        (Get-PlanField $newest Files).Count -eq 3 -and !((Get-PlanField $newest Files)|Where-Object Name -like 'old-*') -and
        !(Read-Request 'copy newest 2 per folder .ipa from Downloads to Desktop') -and
        !(Read-Request 'copy newest of them to Desktop' (Read-Value $newest Template))) 'Folder selection or follow-up changed the meaning of the task.'
    Add-Version 'team-2\ambiguous.msix' 11 2
    try { $null=Read-Plan ('find newest .msix per folder in "'+$box+'"');throw 'Tie in a single folder was ignored.' }
    catch {if($_.Exception.GetBaseException().GetType().Name -ne 'Unclear'){throw}}
    $count++
    $checkedEach=$decode.Invoke($null,@([string]$expected.Replace('Copy .csv','Copy largest per folder .csv')))
    Assert-Task ((Read-Value $checkedEach RequiredColumns) -ceq $roles -and (Read-Value (Read-Value $checkedEach Selection) PerFolder)) 'Grouping removed the required report check.'
    $plain=[Activator]::CreateInstance($memory.GetType(),$true)
    Choice $store2 Save $plain
    try { Choice $memoryStore Save $memory; throw 'Older session resurrected forgotten choices.' }
    catch {if($_.Exception.GetBaseException() -isnot [IO.IOException]){throw}}
    $afterForget=Load-Choices (New-MemoryStore)
    Assert-Task (!$afterForget.Enabled -and $afterForget.Examples.Count -eq 0 -and !$afterForget.ReportColumns -and !$afterForget.EarlierColumns.Count -and
        $afterForget.Salt -ne $memory.Salt -and
        !(Test-Path "$dir\replay-choices-v1.bin.previous")) 'Forgotten examples survived.'
    Add-Version 'small.log' 1 4
    Add-Version 'medium.log' 5 5
    Add-Version 'large.log' 10 2
    $bySize=Read-Plan ('copy .log'+$scope)
    foreach($row in (Get-PlanField $bySize Files)) { $row.Selected=$row.Name -ceq 'large.log' }
    Invoke-Plan $bySize
    Assert-Task ((Read-Value (Read-Value $bySize SuggestedSelection) Code) -ceq 'largest 1') 'Missed a unique largest file.'
    $contested=Read-Plan ('copy .log'+$scope)
    foreach($row in (Get-PlanField $contested Files)) { $row.Selected=$row.Name -ceq 'medium.log' }
    Invoke-Plan $contested
    Assert-Task (!(Read-Value $contested SuggestedSelection)) 'Learned from a selection with preexisting conflicts.'
    $checkedPick=$decode.Invoke($null,@([string]$expected.Replace('Copy .csv','Copy largest 3 .csv')))
    Assert-Task ((Read-Value $checkedPick RequiredColumns) -ceq $roles -and (Read-Value (Read-Value $checkedPick Selection) Code) -ceq 'largest 3') 'Ranking dropped the report check.'
    foreach($badPick in 'newest 0','newest 101','largest -1','first 2','largest 1 newest 3') {
        try { $null=$decode.Invoke($null,@([string]$expected.Replace('Copy .csv',"Copy $badPick .csv")));throw 'Invalid ranking accepted.' }
        catch {if($_.Exception.GetBaseException() -isnot [IO.InvalidDataException]){throw}}
        $count++
    }

    1..29 | ForEach-Object { [IO.File]::WriteAllBytes("$nested\item-$_",[byte[]]::new($_)) }
    $size = Read-Request 'measure temp'
    $custom = $request.GetConstructors($i)[0].Invoke(@($request.GetProperty('Intent',$i).GetValue($size,$null),'',[string]$nested,'',''))
    $measured = $plan.GetMethod('Preview',$s).Invoke($null,@($custom,$null,$none))
    $items = Get-PlanField $measured Files
    $all = Get-ChildItem -LiteralPath $nested -File
    Assert-Task ((Get-PlanField $measured Bytes) -eq ($all|Measure-Object Length -Sum).Sum -and
        (Get-PlanField $measured Found) -eq $all.Count -and $items.Count -eq 20 -and $items[0].Bytes -eq 29) 'Cache total or largest entries incorrect.'
    $priorTemp = $env:TEMP
    $priorTmp = $env:TMP
    try {
        $env:TMP = $env:TEMP = $from
        $old = [datetime]::UtcNow.AddDays(-31)
        foreach($file in 'select.tmp','keep.tmp','replace.tmp','busy.tmp','nested\skip.tmp','old.txt') {
            $path = Join-Path $from $file
            [IO.File]::WriteAllText($path,'owned temporary fixture')
            [IO.File]::SetCreationTimeUtc($path,$old)
            [IO.File]::SetLastWriteTimeUtc($path,$old)
            [IO.File]::SetLastAccessTimeUtc($path,$old)
        }
        [IO.File]::WriteAllText("$from\recent.tmp",'new')
        $m=Read-Plan 'measure temp'
        $review=Get-PlanField $m Stale
        Assert-Task ($review.Count -eq 4 -and @($review|Where-Object Selected).Count -eq 0 -and
            ($review.Name -contains 'select.tmp') -and ($review.Name -contains 'keep.tmp') -and
            ($review.Name -contains 'replace.tmp') -and ($review.Name -contains 'busy.tmp')) 'Unexpected cleanup selection.'
        foreach($item in $review) {
            if ([IO.Path]::GetDirectoryName($item.Path) -cne $from) {throw 'Expected only the test folder.'}
            $item.Selected = $item.Name -cne 'keep.tmp'
        }
        [IO.File]::WriteAllText("$from\replace.tmp",'newer')
        $busy = [IO.File]::Open("$from\busy.tmp",'Open','Read','None')
        try { $null=$plan.GetMethod('RemoveSelected',$i).Invoke($m,@($none)) }
        finally { $busy.Dispose() }
        Assert-Task ((Get-PlanField $m Verified) -eq 1 -and (Get-PlanField $m Failed) -eq 2 -and
            !(Test-Path -LiteralPath "$from\select.tmp") -and (Test-Path -LiteralPath "$from\keep.tmp") -and
            [IO.File]::ReadAllText("$from\replace.tmp") -ceq 'newer' -and (Test-Path -LiteralPath "$from\busy.tmp")) 'A stale selection removed the wrong file.'
    } finally { $env:TMP=$priorTmp; $env:TEMP=$priorTemp }
    Assert-Task ((Get-ChildItem $dest -Force -Filter '*.part'|Measure-Object).Count -eq 0) 'Staging file left.'
} finally {
    $actual=[IO.Path]::GetFullPath((Resolve-Path -LiteralPath $dir).ProviderPath)
    if ($actual -cne $dir -or [IO.Path]::GetDirectoryName($actual) -cne $root -or
        (Get-Item -LiteralPath $actual).Attributes -band [IO.FileAttributes]::ReparsePoint) {throw 'Unexpected scratch root.'}
    $sources="$dir\In"
    if ([IO.Directory]::Exists($sources) -and
        ((Get-Item -LiteralPath $sources).Attributes -band [IO.FileAttributes]::ReparsePoint)) {throw 'Unexpected input link.'}
    $teams=1..4|ForEach-Object {Join-Path $sources "team-$_"}
    foreach($child in @($nested,$from,$dest)+$teams+@($sources,"$dir\Out","$dir\two contexts","$dir\timings",$dir)) {
        if (![IO.Directory]::Exists($child)) {continue}
        if ((Get-Item -LiteralPath $child).Attributes -band [IO.FileAttributes]::ReparsePoint) {throw 'Unexpected link.'}
        foreach($file in [IO.Directory]::GetFiles($child)) {[IO.File]::Delete($file)}
        [IO.Directory]::Delete($child,$false)
    }
}
"PASS $count file task checks"
