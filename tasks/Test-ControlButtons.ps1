#Requires -Version 5.1
# Interactive Windows acceptance. Only the child of this test can receive an invocation.
param([Parameter(Mandatory)][string]$Scratch,
      [string]$Assembly = "$PSScriptRoot\..\ui\bin\Release\net48\ReflexCore.Studio.dll",
      [switch]$Child)
$ErrorActionPreference='Stop'
$root=[IO.Path]::GetFullPath($Scratch)
$click=Join-Path $root 'effect'
if($Child){
    Add-Type -AssemblyName PresentationFramework
    $window=[Windows.Window]::new()
    $window.Title='Owned ReflexCore button test'
    $window.Width=440
    $window.Height=310
    $window.WindowStartupLocation='CenterScreen'
    $stack=[Windows.Controls.StackPanel]::new()
    $window.Content=$stack
    foreach($name in 'Test again','Duplicate','Duplicate','Disabled','https://invalid.invalid/'){
        $b=[Windows.Controls.Button]::new()
        $b.Content=$name
        $b.Margin=8
        $b.Height=33
        $b.IsEnabled=$name -ne 'Disabled'
        $b.Add_Click({
            [IO.File]::AppendAllText($click, $this.Content + [Environment]::NewLine)
            $this.IsEnabled=$false
        })
        [void]$stack.Children.Add($b)
    }
    $window.Add_ContentRendered({[void]$window.Activate();[IO.File]::WriteAllText((Join-Path $root 'ready'),'1')})
    [void]$window.ShowDialog()
    return
}
if(Test-Path -LiteralPath $root){throw 'Use an empty new fixture path'}
if([Threading.Thread]::CurrentThread.GetApartmentState() -ne 'MTA'){throw 'Run Windows PowerShell with -MTA'}
$asm=[Reflection.Assembly]::LoadFrom([IO.Path]::GetFullPath($Assembly))
$source=$asm.GetType('ReflexCore.Vision.VisionFrameSession',$true)
$target=$asm.GetType('ReflexCore.Studio.ControlWindow',$true)
$button=$asm.GetType('ReflexCore.Studio.ControlButton',$true)
$static=[Reflection.BindingFlags]'Static,NonPublic'
$instance=[Reflection.BindingFlags]'Instance,NonPublic'
$childProcess=$null
$tag=[Guid]::NewGuid().ToString('N')
[void][IO.Directory]::CreateDirectory($root)
$marker=Join-Path $root 'owner'
[IO.File]::WriteAllText($marker,$tag)
try{
    $childProcess=Start-Process -FilePath "$PSHOME\powershell.exe" -WindowStyle Hidden -PassThru -ArgumentList (
        '-NoProfile -STA -File "'+$PSCommandPath+'" -Child -Scratch "'+$root+'"')
    $timer=[Diagnostics.Stopwatch]::StartNew()
    while(!(Test-Path -LiteralPath "$root\ready")){
        if($childProcess.HasExited -or $timer.ElapsedMilliseconds -gt 10000){throw 'Owned fixture window not ready'}
        Start-Sleep -Milliseconds 80
    }
    $childProcess.Refresh()
    $bound=$source.GetMethod('Bind',$static).Invoke($null,@([int]$childProcess.Id,[IntPtr]$childProcess.MainWindowHandle,'test'))
    $token=[Threading.CancellationToken]::None
    $options=$button.GetMethod('Discover',$static).Invoke($null,@($bound,$token))
    if($options.Count -ne 1 -or $button.GetField('Name',$instance).GetValue($options[0]) -cne 'Test again'){
        throw ('Expected only one unique, enabled, shareable caption. Discovered '+$options.Count)
    }
    $mark=$target.GetMethod('InputMark',$static)
    $focus=$target.GetMethod('Focus',$static).Invoke($null,@($bound,$mark.Invoke($null,@()),$token))
    if(!$focus.GetAwaiter().GetResult()){throw 'Could not focus owned fixture'}
    $invoke=$button.GetMethod('Press',$instance)
    $original=$mark.Invoke($null,@())
    $other=[uint32]($original -bxor 1)
    if($invoke.Invoke($options[0],@($bound,$other,$token)) -cne 'blocked' -or (Test-Path $click)){throw 'Input takeover missed'}
    $result=$invoke.Invoke($options[0],@($bound,$original,$token))
    if($result -notin 'button_changed','effect_unknown'){throw ('Missing eligible invocation: '+$result)}
    while(!(Test-Path -LiteralPath $click) -and $timer.ElapsedMilliseconds -lt 15000){Start-Sleep -Milliseconds 60}
    if($invoke.Invoke($options[0],@($bound,$original,$token)) -cne 'blocked' -or
       ![IO.File]::Exists($click) -or [IO.File]::ReadAllText($click) -cne ('Test again'+[Environment]::NewLine)){
        throw 'Missing click or replay on a disabled button'
    }
    "PASS: real UI Automation, $result, independent single click, takeover, disabled, duplicate and private caption exclusions."
}finally{
    if($childProcess){
        if(!$childProcess.HasExited){
            [void]$childProcess.CloseMainWindow()
            if(!$childProcess.WaitForExit(1500)){$childProcess.Kill();$childProcess.WaitForExit()}
        }
        $childProcess.Dispose()
    }
    if((Resolve-Path -LiteralPath $root).ProviderPath -cne $root -or [IO.File]::ReadAllText($marker) -cne $tag -or
      ((Get-Item -LiteralPath $root).Attributes -band [IO.FileAttributes]::ReparsePoint)){
        throw 'Check owned paths'
    }
    foreach($leaf in 'effect','ready','owner'){
        $item=Join-Path $root $leaf
        if([IO.File]::Exists($item)){[IO.File]::Delete($item)}
    }
    [IO.Directory]::Delete($root)
}
