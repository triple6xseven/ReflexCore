# Windows PowerShell 5.1, interactive desktop. Pass the exact built or installed main root.
param([Parameter(Mandatory)][string]$RuntimeRoot, [ValidateSet(0,1,2)][int]$Mode=1)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes,System.Windows.Forms
$root = (Resolve-Path -LiteralPath $RuntimeRoot).ProviderPath
$bin = Join-Path $root 'ui\bin\Release\net48'
if (!(Test-Path -LiteralPath "$bin\ReflexCore.StudioHost.exe")) {
    $bin = Join-Path $root 'tools\bin\Release\net48'
}
$exe = Join-Path $bin 'ReflexCore.StudioHost.exe'
$artifacts = @($exe, "$bin\ReflexCore.Studio.dll", "$root\target\release\reflexcore.exe")
$hashes = @(foreach ($path in $artifacts) { (Get-FileHash -LiteralPath $path).Hash })
$area = [Windows.Forms.Screen]::PrimaryScreen.WorkingArea
if ($area.Width -lt 1000 -or $area.Height -lt 620) { throw 'A larger primary work area is required.' }
$x = $area.Left + 213
$y = $area.Top + 171
$base = Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'ReflexCore\testing'
foreach ($dir in @((Split-Path -Parent $base), $base)) {
    if ((Get-Item -LiteralPath $dir).Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'Redirected test root.' }
}
$scratch = Join-Path $base ('media-layout-' + [guid]::NewGuid().ToString('N'))
$ownedHome = Join-Path $scratch 'ReflexCore'
$file = Join-Path $ownedHome 'media-widget.json'
$info = New-Object Diagnostics.ProcessStartInfo
$info.FileName = $exe
$info.Arguments = '"' + $root.TrimEnd('\') + '" MediaWidget'
$info.UseShellExecute = $false
$info.CreateNoWindow = $true
$info.WorkingDirectory = $root
foreach ($key in 'LOCALAPPDATA','APPDATA','TEMP','TMP') { $info.EnvironmentVariables[$key] = $scratch }
$info.EnvironmentVariables['REFLEXCORE_COMPANION_DIRECTORY'] = Join-Path $scratch 'companion3d'
$info.EnvironmentVariables['REFLEXCORE_FILE_INTELLIGENCE_DISABLED'] = '1'

function Test-WidgetPosition {
    $child = [Diagnostics.Process]::Start($info)
    try {
        if ($child.Path -ine $exe) { throw 'Unexpected widget process.' }
        $filter = [Windows.Automation.AndCondition]::new(
            [Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::ProcessIdProperty, $child.Id),
            [Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::NameProperty, 'Media Hunter'))
        $hide = [Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::NameProperty, 'Hide')
        $timer = [Diagnostics.Stopwatch]::StartNew()
        do {
            if ($child.HasExited) { throw 'Widget exited before layout.' }
            $window = [Windows.Automation.AutomationElement]::RootElement.FindFirst([Windows.Automation.TreeScope]::Children, $filter)
            if ($window -and !$window.Current.IsOffscreen) {
                $button = $window.FindFirst([Windows.Automation.TreeScope]::Descendants, $hide)
                if ($button -and !$button.Current.IsOffscreen) { break }
            }
            Start-Sleep -Milliseconds 100
        } while ($timer.ElapsedMilliseconds -lt 12000)
        if (!$button -or $button.Current.IsOffscreen) { throw 'No visible widget controls.' }
        # Sample after the initial asynchronous queue read and the first WPF layout pass.
        Start-Sleep -Milliseconds 850
        $frame = $window.Current.BoundingRectangle
        if ([Math]::Abs($frame.Left - $x) -gt 3 -or [Math]::Abs($frame.Top - $y) -gt 3) {
            throw "Expected widget mode $Mode origin ($x,$y), observed ($($frame.Left),$($frame.Top))."
        }
        $button.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
        if (!$child.WaitForExit(7000) -or $child.ExitCode -ne 0) { throw 'Hide did not close the owned widget.' }
        $settings = Get-Content -Raw -LiteralPath $file | ConvertFrom-Json
        if ($settings.mode -ne $Mode -or $settings.height -ne 314 -or !$settings.dim -or
            $settings.seed -or [Math]::Abs($settings.x - $x) -gt 3 -or [Math]::Abs($settings.y - $y) -gt 3) {
            throw 'Saved widget preferences do not match the observed window.'
        }
        [ordered]@{ x=$frame.Left; y=$frame.Top; width=$frame.Width; height=$frame.Height }
    } finally {
        if (!$child.HasExited -and $child.Path -ieq $exe) {
            [void]$child.CloseMainWindow()
            if (!$child.WaitForExit(3000)) { $child.Kill(); $child.WaitForExit() }
        }
        $child.Dispose()
    }
}

Write-Host "Owned widget profile: $scratch"
[void](New-Item -ItemType Directory -Path $scratch)
try {
    [void](New-Item -ItemType Directory -Path $ownedHome)
    @{ x=$x; y=$y; width=438; height=314; mode=$Mode; dim=$true; seed=$true } |
        ConvertTo-Json -Compress | Set-Content -LiteralPath $file -Encoding ASCII
    $first = Test-WidgetPosition
    $second = Test-WidgetPosition
    for ($i=0; $i -lt $artifacts.Count; $i++) {
        if ((Get-FileHash -LiteralPath $artifacts[$i]).Hash -cne $hashes[$i]) { throw 'Artifact changed during qualification.' }
    }
} finally {
    $queue = Join-Path $ownedHome 'MediaHunter'
    foreach ($dir in $scratch,$ownedHome,$queue) {
        if ((Test-Path -LiteralPath $dir) -and ((Get-Item -LiteralPath $dir).Attributes -band [IO.FileAttributes]::ReparsePoint)) {
            throw 'Fixture path was redirected. Retaining scratch.'
        }
    }
    foreach ($path in $file,"$queue\queue.bin","$queue\journal.lock","$queue\manual.lock","$queue\worker.lock") {
        if (Test-Path -LiteralPath $path -PathType Leaf) { Remove-Item -LiteralPath $path }
    }
    foreach ($dir in $queue,$ownedHome,$scratch) {
        if (Test-Path -LiteralPath $dir) { [IO.Directory]::Delete($dir, $false) }
    }
}
[ordered]@{ mode=$Mode; first=$first; restart=$second; host=$hashes[0]; studio=$hashes[1]; native=$hashes[2];
    scratch_removed=!(Test-Path -LiteralPath $scratch) } | ConvertTo-Json
