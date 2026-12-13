# Windows PowerShell 5.1 -STA. Use built or installed protected main on an interactive desktop.
param([Parameter(Mandatory)][string]$RuntimeRoot, [switch]$RequireSuppression)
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
        if ($Name -or $Operation -eq 'auto-enable') {
            $data = if ($Operation -eq 'auto-enable') {
                @{ origin='http://127.0.0.1:49152';folder=$scratch;min_width=64;token=('a'*64);extension=('b'*32);
                    filter=@{min_height=1;shape='any';max_images=6};include_photos=$true }
            } else {
                @{ url="http://127.0.0.1:49152/$Name"; output=(Join-Path $scratch $Name); width=64; height=32 }
            }
            $line = [Text.Encoding]::UTF8.GetBytes(($data | ConvertTo-Json -Depth 4 -Compress) + [Environment]::NewLine)
            $child.StandardInput.BaseStream.Write($line, 0, $line.Length)
        }
        $child.StandardInput.Close()
        $output = $child.StandardOutput.ReadToEndAsync()
        if (!$child.WaitForExit(10000) -or $child.ExitCode -ne 0) { throw "Failed $Operation." }
        $state = $output.GetAwaiter().GetResult() | ConvertFrom-Json
        if ($state.status -ne 'ok' -or ($Operation -ne 'auto-filters' -and (!$state.paused -or $state.active))) {
            throw "Unexpected state after $Operation."
        }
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

function Invoke-ViewButton($Control) {
    $Control.RaiseEvent([Windows.RoutedEventArgs]::new([Windows.Controls.Button]::ClickEvent))
    [void]$Control.Dispatcher.Invoke([Windows.Threading.DispatcherPriority]::ApplicationIdle, [Action]{})
}

function Wait-WidgetRows([int]$ExpectedRows = 2) {
    $watch = [Diagnostics.Stopwatch]::StartNew()
    do {
        [void]$section.Dispatcher.Invoke([Windows.Threading.DispatcherPriority]::ApplicationIdle, [Action]{})
        Start-Sleep -Milliseconds 40
    } while ($watch.Elapsed.TotalSeconds -lt 12 -and
        ($table.Items.Count -ne $ExpectedRows -or $type.GetField('updating',$flags).GetValue($widget)))
    if ($table.Items.Count -ne $ExpectedRows) { throw "Expected $ExpectedRows retained widget jobs." }
    if ($RequireSuppression) {
        if ($widget.IsVisible -or !$type.GetField('suppressed',$flags).GetValue($widget)) { throw 'Expected fullscreen suppression.' }
        [void]$type.GetMethod('Reveal',$flags).Invoke($widget,$null)
        if ($widget.IsVisible) { throw 'Reveal ignored fullscreen suppression.' }
    } else {
        [void](Wait-MediaControl $widget 'Recent media jobs')
    }
}

function Test-HeldImage {
    # A generated 64 x 32 RGB PNG. Hold exactly 40 of its 135 bytes while
    # the installed widget and Agent refresh from the real manual worker.
    $png = [Convert]::FromBase64String('iVBORw0KGgoAAAANSUhEUgAAAEAAAAAgCAIAAAAt/+nTAAAATklEQVR4nO3PUQkAIBTAwIehjGT/CIbw4xAGC3Cbtc/XDRc0oAUNaEEDWtCAFjSgBQ1oQQNa0IAWNKAFDWhBA1rQgBY0oAUNaEEDWvDYBXWB8D0gb8WRAAAAAElFTkSuQmCC')
    $destination = Join-Path $scratch 'held.png'
    $listener = [Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback, 0)
    $worker = $client = $null
    try {
        $listener.Start()
        $receive = $listener.AcceptTcpClientAsync()
        $info = [Diagnostics.ProcessStartInfo]::new($exe, 'browser save-png')
        $info.WorkingDirectory = $scratch
        $info.UseShellExecute = $false
        $info.CreateNoWindow = $true
        $info.RedirectStandardInput = $info.RedirectStandardOutput = $true
        $worker = [Diagnostics.Process]::Start($info)
        $request = @{url=("http://127.0.0.1:" + $listener.LocalEndpoint.Port + "/held.png")
            output=$destination; width=64; height=32} | ConvertTo-Json -Compress
        $line = [Text.Encoding]::UTF8.GetBytes($request + [Environment]::NewLine)
        $worker.StandardInput.BaseStream.Write($line, 0, $line.Length)
        $worker.StandardInput.BaseStream.Flush()
        $reply = $worker.StandardOutput.ReadToEndAsync()
        if (!$receive.Wait(6000)) { throw 'No local image request.' }
        $client = $receive.GetAwaiter().GetResult()
        $stream = $client.GetStream()
        $stream.ReadTimeout = 4000
        $reader = [IO.StreamReader]::new($stream, [Text.Encoding]::ASCII)
        if ($reader.ReadLine() -cne 'GET /held.png HTTP/1.1') { throw 'Unexpected request.' }
        for ($count = 0; $reader.ReadLine(); ++$count) {
            if ($count -gt 24) { throw 'Too many headers.' }
        }
        $headers = @('HTTP/1.1 200 OK','Content-Type: image/png','Content-Length: 135','Connection: close','','')
        $wire = [Text.Encoding]::ASCII.GetBytes(($headers -join ([string][char]13 + [char]10)))
        $stream.Write($wire, 0, $wire.Length)
        $stream.Write($png, 0, 40)
        $stream.Flush()
        $clock = [Diagnostics.Stopwatch]::StartNew()
        $status = $type.GetField('status',$flags).GetValue($widget)
        do {
            [void]$section.Dispatcher.Invoke([Windows.Threading.DispatcherPriority]::ApplicationIdle,[Action]{})
            Start-Sleep -Milliseconds 40
            $job = @($table.Items | Where-Object Name -ceq 'held.png')
        } while ($clock.Elapsed.TotalSeconds -lt 9 -and ($job.Count -ne 1 -or $job[0].Percent -ne 29))
        if ($job.Count -ne 1 -or $job[0].Percent -ne 29 -or $null -ne $job[0].Bytes -or
            $job[0].Status -cne 'downloading' -or $status.Text -notmatch '29% received.*40 / 135 bytes' -or
            (Test-Path -LiteralPath $destination)) { throw 'Widget progress did not match the held image.' }
        $sample = [math]::Round($clock.Elapsed.TotalMilliseconds)
        Invoke-ViewButton (Wait-MediaControl $section 'Refresh queue')
        do {
            [void]$section.Dispatcher.Invoke([Windows.Threading.DispatcherPriority]::ApplicationIdle,[Action]{})
            if (Find-TransferText $section) { break }
            Start-Sleep -Milliseconds 40
        } while ($clock.Elapsed.TotalSeconds -lt 14)
        if (!(Find-TransferText $section)) { throw 'Agent did not show the same measured progress.' }
        $stream.Write($png, 40, $png.Length - 40)
        $stream.Flush()
        $client.Close()
        if (!$worker.WaitForExit(7000) -or $worker.ExitCode -ne 0) { throw 'Manual save failed.' }
        $receipt = $reply.GetAwaiter().GetResult() | ConvertFrom-Json
        if ($receipt.status -cne 'verified' -or $receipt.bytes -ne $png.Length -or
            (Get-FileHash -LiteralPath $destination).Hash -ine $receipt.sha256 -or
            [Convert]::ToBase64String([IO.File]::ReadAllBytes($destination)) -cne [Convert]::ToBase64String($png)) {
            throw 'The verified file did not match the held image.'
        }
        $end = [Diagnostics.Stopwatch]::StartNew()
        do {
            [void]$section.Dispatcher.Invoke([Windows.Threading.DispatcherPriority]::ApplicationIdle,[Action]{})
            Start-Sleep -Milliseconds 40
            $job = @($table.Items | Where-Object Name -ceq 'held.png')
        } while ($end.Elapsed.TotalSeconds -lt 8 -and ($job.Count -ne 1 -or $job[0].Status -cne 'verified'))
        if ($job.Count -ne 1 -or $job[0].Status -cne 'verified' -or $job[0].Bytes -ne 135 -or
            $null -ne $job[0].Progress -or $status.Text -match 'received' -or $listener.Pending()) {
            throw 'The verified widget did not replace progress with the final byte count.'
        }
        $readback = $false
        $before = (Get-FileHash -LiteralPath "$queue\queue.bin").Hash
        $column = @($table.Columns | Where-Object Header -ceq 'Thumbnails')[0]
        if ($column.Visibility -ne 'Collapsed' -or $null -ne $job[0].Thumbnail) { throw 'Preview was not opt-in.' }
        if (!$RequireSuppression) {
            $viewButton = $type.GetField('view', $flags).GetValue($widget)
            Invoke-ViewButton $viewButton
            $choice = Wait-MediaControl $viewButton.ContextMenu 'Show Thumbnails'
            $choice.RaiseEvent([Windows.RoutedEventArgs]::new([Windows.Controls.MenuItem]::ClickEvent))
            $viewButton.ContextMenu.IsOpen = $false
            $table.ScrollIntoView($job[0], $column)
            $clock.Restart()
            do {
                [void]$section.Dispatcher.Invoke([Windows.Threading.DispatcherPriority]::ApplicationIdle,[Action]{})
                Start-Sleep -Milliseconds 40
                $job = @($table.Items | Where-Object Name -ceq 'held.png')
            } while ($clock.Elapsed.TotalSeconds -lt 9 -and ($job.Count -ne 1 -or $null -eq $job[0].Thumbnail))
            $bitmap = $job[0].Thumbnail
            if ($column.Visibility -ne 'Visible' -or $bitmap.PixelWidth -ne 64 -or $bitmap.PixelHeight -ne 32 -or
                !$bitmap.IsFrozen -or $null -eq $column.GetCellContent($job[0])) { throw 'No bound visible preview.' }
            $readback = $true
        } else {
            # Keep the protected desktop hidden. Test the exact native reply
            # through the WPF decoder without triggering a visible row.
            $parser = $window.GetType().GetNestedType('ShelfInventory', [Reflection.BindingFlags]::NonPublic)
            $method = $parser.GetMethod('DownloadPreview', [Reflection.BindingFlags]'Static,Public')
            $task = $method.Invoke($null, [object[]]@($root.PSObject.BaseObject, $job[0].Selection, [Threading.CancellationToken]::None))
            $clock.Restart()
            while (!$task.IsCompleted -and $clock.Elapsed.TotalSeconds -lt 12) {
                [void]$section.Dispatcher.Invoke([Windows.Threading.DispatcherPriority]::ApplicationIdle,[Action]{})
                Start-Sleep -Milliseconds 40
            }
            if (!$task.IsCompleted -or $widget.IsVisible -or $null -ne $job[0].Thumbnail) {
                throw 'Expected independent preview decoding while widget stays hidden.'
            }
            $bitmap = $task.GetAwaiter().GetResult()
        }
        if ($bitmap.PixelWidth -ne 64 -or $bitmap.PixelHeight -ne 32 -or !$bitmap.IsFrozen) { throw 'Unexpected frame.' }
        $pixels = [byte[]]::new(64*32*4)
        $bitmap.CopyPixels($pixels, 64*4, 0)
        for ($offset=0; $offset -lt $pixels.Length; $offset+=4) {
            if ($pixels[$offset] -ne 102 -or $pixels[$offset+1] -ne 54 -or
                $pixels[$offset+2] -ne 2 -or $pixels[$offset+3] -ne 255) { throw 'Unexpected pixel content.' }
        }
        if ($listener.Pending() -or (Get-FileHash -LiteralPath "$queue\queue.bin").Hash -cne $before -or
            [Convert]::ToBase64String([IO.File]::ReadAllBytes($destination)) -cne [Convert]::ToBase64String($png)) {
            throw 'Preview changed the queue or source or contacted the page.'
        }
        return [ordered]@{received=40; total=135; widget_ms=$sample; agent=$true; verified=$true; thumbnail_pixels=$true; visible_thumbnail=$readback}
    } finally {
        if ($client) { $client.Close() }
        $listener.Stop()
        if ($worker) {
            $worker.StandardInput.Close()
            if (!$worker.WaitForExit(3000) -and $worker.Path -ieq $exe) { $worker.Kill(); $worker.WaitForExit() }
            $worker.Dispose()
        }
        if (Test-Path -LiteralPath $destination -PathType Leaf) {
            $item = Get-Item -LiteralPath $destination -Force
            if (($item.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
                [Convert]::ToBase64String([IO.File]::ReadAllBytes($destination)) -cne [Convert]::ToBase64String($png)) {
                throw 'Unrecognized output. Retaining fixture.'
            }
            Remove-Item -LiteralPath $destination
        }
    }
}

function Find-TransferText($Node) {
    if ($Node -is [Windows.Controls.TextBlock] -and $Node.Text -match '29% received.*40 / 135 bytes') { return $true }
    for ($i=0; $i -lt [Windows.Media.VisualTreeHelper]::GetChildrenCount($Node); $i++) {
        if (Find-TransferText ([Windows.Media.VisualTreeHelper]::GetChild($Node, $i))) { return $true }
    }
    return $false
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
    [void](Invoke-PausedQueue 'auto-enable')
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
    $initial = Invoke-PausedQueue 'auto-filters'
    Invoke-ViewButton (Wait-MediaControl $section 'Edit filters')
    $width = Wait-MediaControl $section 'Min width (px)'
    $limit = Wait-MediaControl $section 'Max images'
    $apply = Wait-MediaControl $section 'Apply filters'
    if (!$limit.IsReadOnly -or $limit.Text -cne '6' -or $width.Text -cne '64') { throw 'Incorrect original approval.' }
    $width.Text = '63'
    if ($apply.IsEnabled) { throw 'An edit could exceed the original approval.' }
    $width.Text = '128'
    (Wait-MediaControl $section 'Image shape').SelectedIndex = 1
    (Wait-MediaControl $section 'Image formats').SelectedIndex = 1
    (Wait-MediaControl $section 'Min size (kB)').Text = '7'
    (Wait-MediaControl $section 'Skip identical copies').IsChecked = $true
    Invoke-ViewButton (Wait-MediaControl $section 'Apply filters')
    [void](Wait-MediaControl $section 'Edit filters')
    $edited = Invoke-PausedQueue 'auto-filters'
    if ($initial.revision -ceq $edited.revision -or $edited.approved.min_width -ne 64 -or
        $edited.current.min_width -ne 128 -or $edited.current.files.min -ne 7000 -or
        !$edited.current.files.skip_identical -or $edited.current.filter.shape -cne 'landscape' -or
        $edited.current.filter.max_images -ne 6 -or $edited.current.include_photos) {
        throw 'Edited filters were not independently readable.'
    }
    Assert-MediaOrder 'normal' 2
    Invoke-ViewButton (Wait-MediaControl $section 'Edit filters')
    if ((Wait-MediaControl $section 'Min width (px)').Text -cne '128' -or
        (Wait-MediaControl $section 'Min size (kB)').Text -cne '7') { throw 'Lost edits on reopen.' }
    Invoke-ViewButton (Wait-MediaControl $section 'Use original limits')
    if ((Wait-MediaControl $section 'Min width (px)').Text -cne '64') { throw 'Wrong reset limits.' }
    Invoke-ViewButton (Wait-MediaControl $section 'Close filters')
    if ((Invoke-PausedQueue 'auto-filters').revision -cne $edited.revision) { throw 'Unapplied draft changed the rule.' }
    Select-MediaPriority (Wait-MediaControl $section 'Priority for apple.png, Normal, queue position 2') 'High'
    [void](Wait-MediaControl $section 'Priority for apple.png, High, queue position 1')
    Assert-MediaOrder 'high' 1
    $queueDigest = (Get-FileHash -LiteralPath "$queue\queue.bin").Hash
    $query = Wait-MediaControl $section 'Filter media by filename'
    $query.Text = 'APPle'
    $matchesText = Wait-MediaControl $section 'Matching media jobs'
    if ($matchesText.Text -cne '1/2' -or (Find-MediaControl $section 'Priority for zebra.png, Normal, queue position 2')) {
        throw 'Case-insensitive filtering did not narrow the Agent queue.'
    }
    $states = Wait-MediaControl $section 'Filter media by state'
    Invoke-ViewButton $states
    $choice = Wait-MediaControl $states.ContextMenu 'Show Verified'
    $choice.RaiseEvent([Windows.RoutedEventArgs]::new([Windows.Controls.MenuItem]::ClickEvent))
    $states.ContextMenu.IsOpen = $false
    if ($matchesText.Text -cne '0/2') { throw 'The combined filter showed an unverified job.' }
    Invoke-ViewButton (Wait-MediaControl $section 'Clear media filters')
    if ($matchesText.Text -cne '2/2' -or $query.Text) { throw 'Clear did not restore both jobs.' }

    # Load the same expanded WPF widget against the disposable profile.
    $flags = [Reflection.BindingFlags]'Instance,NonPublic'
    $theme = $window.GetType().GetField('current', $flags).GetValue($window)
    $type = $window.GetType().GetNestedType('MediaWidget', [Reflection.BindingFlags]::NonPublic)
    $constructor = $type.GetConstructor($flags, $null, [Type[]]@([string], [string], $theme.GetType()), $null)
    $widget = $constructor.Invoke([object[]]@($root.PSObject.BaseObject, $ownedHome.PSObject.BaseObject, $theme.PSObject.BaseObject))
    $widget.Show()
    $table = $type.GetField('table',$flags).GetValue($widget)
    Wait-WidgetRows
    if ($table.Items[0].Name -cne 'apple.png' -or $table.Items[0].Ratio -cne '2:1' -or
        $table.Items[1].Format -cne 'PNG' -or $table.Items[0].Channel -cne 'Queue') { throw 'Invalid media fields.' }
    $panel = $type.GetField('filter',$flags).GetValue($widget)
    $field = $panel.GetType().GetField('input',$flags).GetValue($panel)
    if (!$RequireSuppression) {
        Invoke-ViewButton (Wait-MediaControl $widget 'Toggle media filters')
        [void](Wait-MediaControl $widget 'Filter media by filename')
    }
    $field.Text = 'eBrA'
    if ($table.Items.Count -ne 1 -or $table.Items[0].Name -cne 'zebra.png') { throw 'Widget filter was ignored.' }
    $field.Text = 'private-query'
    if ($table.Items.Count -ne 0 -or $table.Visibility -ne 'Collapsed') { throw 'Stale rows after a miss.' }
    $panel.Reset()
    $table.Items.SortDescriptions.Add([ComponentModel.SortDescription]::new('Name', 'Descending'))
    if ($table.Items[0].Name -cne 'zebra.png') { throw 'The display sort did not change.' }
    $bytes = @($table.Columns | Where-Object { $_.Header -ceq 'Bytes' })[0]
    $bytes.DisplayIndex = 0
    $bytes.Width = [Windows.Controls.DataGridLength]::new(115.0)
    $field.Text = 'private-query'
    $widget.Close()
    $view = Get-Content "$ownedHome\media-widget.json" -Raw
    if ($view -match 'private-query|zebra|apple' -or ($view | ConvertFrom-Json).sort -cne 'Name') {
        throw 'Missing layout or leaked media text.'
    }
    $widget = $constructor.Invoke([object[]]@($root.PSObject.BaseObject, $ownedHome.PSObject.BaseObject, $theme.PSObject.BaseObject))
    $widget.Show()
    $table = $type.GetField('table',$flags).GetValue($widget)
    Wait-WidgetRows
    $bytes = @($table.Columns | Where-Object { $_.Header -ceq 'Bytes' })[0]
    if ($bytes.DisplayIndex -ne 0 -or $bytes.Width.Value -ne 115 -or $table.Items[0].Name -cne 'zebra.png') {
        throw 'The separate widget did not restore layout and display sort.'
    }
    if ((Get-FileHash -LiteralPath "$queue\queue.bin").Hash -cne $queueDigest) { throw 'View commands mutated the queue.' }
    Assert-MediaOrder 'high' 1
    if (!$RequireSuppression) {
        Select-MediaPriority (Wait-MediaControl $widget 'Priority for apple.png, High, queue position 1') 'Low'
        [void](Wait-MediaControl $widget 'Priority for apple.png, Low, queue position 2')
        Assert-MediaOrder 'low' 2
    }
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
    $current = Wait-MediaControl $section 'Priority for apple.png, Normal, queue position 1'
    Invoke-ViewButton $current
    $cancel = Wait-MediaControl $current.ContextMenu 'Cancel this download'
    $cancel.RaiseEvent([Windows.RoutedEventArgs]::new([Windows.Controls.MenuItem]::ClickEvent))
    $current.ContextMenu.IsOpen = $false
    $clock = [Diagnostics.Stopwatch]::StartNew()
    do {
        [void]$section.Dispatcher.Invoke([Windows.Threading.DispatcherPriority]::ApplicationIdle,[Action]{})
        $after = Invoke-PausedQueue 'media-status'
        if ($after.jobs[0].status -ceq 'cancelled') { break }
        Start-Sleep -Milliseconds 50
    } while ($clock.Elapsed.TotalSeconds -lt 12)
    if ($after.jobs[0].id -cne $replacement -or $after.jobs[0].status -cne 'cancelled' -or
        $after.jobs[1].id -cne $state.jobs[1].id -or $after.jobs[1].status -cne 'cancelled' -or
        (Test-Path -LiteralPath "$scratch\apple.png") -or (Test-Path -LiteralPath "$scratch\zebra.png")) {
        throw 'Individual queue cancellation did not match the selected row.'
    }
    $widget = $constructor.Invoke([object[]]@($root.PSObject.BaseObject, $ownedHome.PSObject.BaseObject, $theme.PSObject.BaseObject))
    $widget.Show()
    $table = $type.GetField('table',$flags).GetValue($widget)
    # Stop retains the first two approvals, even when a new job later uses
    # the same filename. The widget must agree with the entire history.
    if ($after.jobs.Count -ne 3 -or @($after.jobs | Where-Object status -cne 'cancelled').Count) {
        throw 'Expected all three cancelled receipts before the manual save.'
    }
    Wait-WidgetRows 3
    $progress = Test-HeldImage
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
[ordered]@{ path=$scratch; source_script=(Get-FileHash $PSCommandPath).Hash; status="passed"; studio=$hashes[0].Hash; native=$hashes[1].Hash;
    promoted=$true; demoted=!$RequireSuppression; sorted=$true; filters=$true; live_filters=$true; layout_restored=$true; queue_unchanged_by_view=$true;
    fullscreen_suppression=[bool]$RequireSuppression; reveal_suppressed=[bool]$RequireSuppression;
    hidden_rows=$(if ($RequireSuppression) { 2 } else { 0 }); visible_widget_tested=!$RequireSuppression;
    transfer=$progress; stale_id_refused=$true; single_cancel=$true; paused=$true; scratch_removed=!(Test-Path -LiteralPath $scratch) } | ConvertTo-Json
