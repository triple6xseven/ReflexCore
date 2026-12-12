# Windows PowerShell 5.1 -STA. Use built or installed protected main on an interactive desktop.
param([Parameter(Mandatory)][string]$RuntimeRoot)
$ErrorActionPreference = 'Stop'
if ([Threading.Thread]::CurrentThread.ApartmentState -ne 'STA') { throw 'Start with -STA.' }
$root = (Resolve-Path -LiteralPath $RuntimeRoot).ProviderPath
$studio = Join-Path $root 'ui\bin\Release\net48\ReflexCore.Studio.dll'
if (!(Test-Path -LiteralPath $studio)) { $studio = Join-Path $root 'tools\bin\Release\net48\ReflexCore.Studio.dll' }
$exe = Join-Path $root 'target\release\reflexcore.exe'
$hashes = @(Get-FileHash -LiteralPath $studio,$exe)
$base = Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'ReflexCore\testing'
foreach ($dir in @((Split-Path -Parent $base), $base)) {
    if ((Get-Item -LiteralPath $dir).Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'Redirected test root.' }
}
$scratch = Join-Path $base ('media-priority-' + [guid]::NewGuid().ToString('N'))
$ownedHome = Join-Path $scratch 'ReflexCore'
$queue = Join-Path $ownedHome 'MediaHunter'
$settings = Join-Path $scratch 'companion3d'
$old = @{}
foreach ($key in 'LOCALAPPDATA','APPDATA','TEMP','TMP','REFLEXCORE_COMPANION_DIRECTORY','REFLEXCORE_FILE_INTELLIGENCE_DISABLED') {
    $old[$key] = [Environment]::GetEnvironmentVariable($key)
}

function Invoke-PausedQueue([string]$Operation, [string]$Name) {
    $start = [Diagnostics.ProcessStartInfo]::new($exe, "browser $Operation")
    $start.WorkingDirectory = $scratch
    $start.UseShellExecute = $false
    $start.CreateNoWindow = $true
    $start.RedirectStandardInput = $start.RedirectStandardOutput = $true
    $child = [Diagnostics.Process]::Start($start)
    try {
        if ($Name) {
            $data = @{ url="http://127.0.0.1:49152/$Name"; output=(Join-Path $scratch $Name); width=64; height=32 }
            $line = [Text.Encoding]::UTF8.GetBytes(($data | ConvertTo-Json -Compress) + [Environment]::NewLine)
            $child.StandardInput.BaseStream.Write($line, 0, $line.Length)
        }
        $child.StandardInput.Close()
        $output = $child.StandardOutput.ReadToEndAsync()
        if (!$child.WaitForExit(10000) -or $child.ExitCode -ne 0) { throw "Failed $Operation." }
        $state = $output.GetAwaiter().GetResult() | ConvertFrom-Json
        if ($state.status -ne 'ok' -or !$state.paused -or $state.active) { throw "Unexpected state after $Operation." }
        return $state
    } finally {
        if (!$child.HasExited -and $child.Path -ieq $exe) { $child.Kill(); $child.WaitForExit() }
        $child.Dispose()
    }
}

function Find-MediaControl($Node, [string]$Name) {
    if ($Node -is [Windows.UIElement] -and $Node.IsVisible -and
        ([Windows.Automation.AutomationProperties]::GetName($Node) -ceq $Name -or
        ($Node -is [Windows.Controls.Expander] -and $Node.Header -ceq $Name))) { return $Node }
    for ($i=0; $i -lt [Windows.Media.VisualTreeHelper]::GetChildrenCount($Node); $i++) {
        $child = Find-MediaControl ([Windows.Media.VisualTreeHelper]::GetChild($Node, $i)) $Name
        if ($child) { return $child }
    }
}

function Wait-MediaControl($Parent, [string]$Name) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    do {
        [void]$Parent.Dispatcher.Invoke([Windows.Threading.DispatcherPriority]::ApplicationIdle, [Action]{})
        $item = Find-MediaControl $Parent $Name
        if ($item -and $item.IsEnabled -and $item.ActualWidth -gt 0) { return $item }
        Start-Sleep -Milliseconds 40
    } while ($clock.Elapsed.TotalSeconds -lt 14)
    throw "No ready control for $Name."
}

function Select-MediaPriority($Button, [string]$Level) {
    $Button.BringIntoView()
    $Button.RaiseEvent([Windows.RoutedEventArgs]::new([Windows.Controls.Button]::ClickEvent))
    $menu = $Button.ContextMenu
    if (!$menu.IsOpen) { throw 'No priority menu.' }
    $item = Wait-MediaControl $menu "$Level priority"
    $item.RaiseEvent([Windows.RoutedEventArgs]::new([Windows.Controls.MenuItem]::ClickEvent))
    $menu.IsOpen = $false
}

function Assert-MediaOrder([string]$Level, [int]$Position) {
    $state = Invoke-PausedQueue 'media-status'
    $job = @($state.jobs | Where-Object { $_.id -ceq $apple })
    if ($job.Count -ne 1 -or $job[0].priority -cne $Level -or $job[0].position -ne $Position -or
        $state.jobs[1].position -ne (3-$Position)) { throw "Unexpected native priority or order for $Level." }
}

Write-Host "Owned media priority profile: $scratch"
[void](New-Item -ItemType Directory -Path $scratch)
try {
    $env:LOCALAPPDATA = $env:APPDATA = $env:TEMP = $env:TMP = $scratch
    $env:REFLEXCORE_COMPANION_DIRECTORY = $settings
    $env:REFLEXCORE_FILE_INTELLIGENCE_DISABLED = '1'
    [void](Invoke-PausedQueue 'pause-media')
    [void](Invoke-PausedQueue 'queue-png' 'zebra.png')
    $apple = (Invoke-PausedQueue 'queue-png' 'apple.png').jobs[0].id
    Assert-MediaOrder 'normal' 2
    Add-Type -AssemblyName WindowsBase,PresentationCore,PresentationFramework,System.Xaml,System.Windows.Forms,WindowsFormsIntegration
    [void][Reflection.Assembly]::LoadFrom($studio)
    $app = [Windows.Application]::new()
    $app.ShutdownMode = 'OnExplicitShutdown'
    $priorContext = [Threading.SynchronizationContext]::Current
    [Threading.SynchronizationContext]::SetSynchronizationContext([Windows.Threading.DispatcherSynchronizationContext]::new())
    $tabs = [Windows.Forms.TabControl]::new()
    for ($i=0; $i -lt 8; $i++) { [void]$tabs.TabPages.Add([Windows.Forms.TabPage]::new()) }
    $window = [ReflexCore.Studio.StudioWindow]::new($tabs, '', [Action[string]]{param($s)}, [Action]{},
        [Func[string]]{'Idle'}, $root, [ReflexCore.Studio.StudioActions]::new(), $false, $false)
    $window.ShowActivated = $window.ShowInTaskbar = $false
    $window.Show()
    $agent = Wait-MediaControl $window 'Agent'
    $agent.RaiseEvent([Windows.RoutedEventArgs]::new([Windows.Controls.Button]::ClickEvent))
    $section = Wait-MediaControl $window 'Media Hunter queue'
    $section.IsExpanded = $true
    $section.BringIntoView()
    Select-MediaPriority (Wait-MediaControl $section 'Priority for apple.png, Normal, queue position 2') 'High'
    [void](Wait-MediaControl $section 'Priority for apple.png, High, queue position 1')
    Assert-MediaOrder 'high' 1

    # Load the same expanded WPF widget against the disposable profile.
    $flags = [Reflection.BindingFlags]'Instance,NonPublic'
    $theme = $window.GetType().GetField('current', $flags).GetValue($window)
    $type = $window.GetType().GetNestedType('MediaWidget', [Reflection.BindingFlags]::NonPublic)
    $constructor = $type.GetConstructor($flags, $null, [Type[]]@([string], [string], $theme.GetType()), $null)
    $widget = $constructor.Invoke([object[]]@($root.PSObject.BaseObject, $ownedHome.PSObject.BaseObject, $theme.PSObject.BaseObject))
    $widget.Show()
    [void](Wait-MediaControl $widget 'Priority for apple.png, High, queue position 1')
    $table = Wait-MediaControl $widget 'Recent media jobs'
    $table.Items.SortDescriptions.Add([ComponentModel.SortDescription]::new('Name', 'Descending'))
    if ($table.Items[0].Name -cne 'zebra.png') { throw 'The display sort did not change.' }
    Assert-MediaOrder 'high' 1
    Select-MediaPriority (Wait-MediaControl $widget 'Priority for apple.png, High, queue position 1') 'Low'
    [void](Wait-MediaControl $widget 'Priority for apple.png, Low, queue position 2')
    Assert-MediaOrder 'low' 2
    $widget.Close()
    $widget = $null

    # A stale Studio row must never retarget the same filename on a new job.
    [void](Invoke-PausedQueue 'stop-media')
    $replacement = (Invoke-PausedQueue 'queue-png' 'apple.png').jobs[0].id
    Select-MediaPriority (Wait-MediaControl $section 'Priority for apple.png, High, queue position 1') 'Low'
    [void](Wait-MediaControl $section 'Priority for apple.png, Normal, queue position 1')
    $state = Invoke-PausedQueue 'media-status'
    if ($apple -ceq $replacement -or $state.jobs[0].id -cne $replacement -or $state.jobs[0].priority -cne 'normal' -or
        $state.jobs[1].status -cne 'cancelled' -or (Test-Path -LiteralPath "$scratch\apple.png") -or
        (Test-Path -LiteralPath "$scratch\zebra.png")) {
        throw 'Stale ID affected another job or downloads started.'
    }
    foreach ($artifact in $hashes) {
        if ((Get-FileHash -LiteralPath $artifact.Path).Hash -cne $artifact.Hash) { throw 'Build changed.' }
    }
} finally {
    if ($widget) { $widget.Close() }
    if ($window) { $window.Close() }
    if ($tabs) { $tabs.Dispose() }
    if ($app) { $app.Shutdown(); [Threading.SynchronizationContext]::SetSynchronizationContext($priorContext) }
    foreach ($key in $old.Keys) { [Environment]::SetEnvironmentVariable($key, $old[$key]) }
    foreach ($dir in $scratch,$ownedHome,$queue,$settings) {
        if ((Test-Path -LiteralPath $dir) -and ((Get-Item -LiteralPath $dir).Attributes -band [IO.FileAttributes]::ReparsePoint)) {
            throw 'Fixture path was redirected. Retaining scratch.'
        }
    }
    foreach ($path in "$ownedHome\media-widget.json","$queue\queue.bin","$queue\journal.lock","$queue\manual.lock","$queue\worker.lock") {
        if (Test-Path -LiteralPath $path -PathType Leaf) { Remove-Item -LiteralPath $path }
    }
    foreach ($dir in $queue,$ownedHome,$settings,$scratch) {
        if (Test-Path -LiteralPath $dir) { [IO.Directory]::Delete($dir, $false) }
    }
}
[ordered]@{ studio=$hashes[0].Hash; native=$hashes[1].Hash; promoted=$true; demoted=$true; sorted=$true;
    stale_id_refused=$true; paused=$true; scratch_removed=!(Test-Path -LiteralPath $scratch) } | ConvertTo-Json
