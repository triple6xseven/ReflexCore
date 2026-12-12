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
$stamp = [guid]::NewGuid().ToString('N')
$scratch = Join-Path $base ('studio-batch-' + $stamp)
$marker = Join-Path $scratch '.owner'
$inputs = Join-Path $scratch 'inputs'
$first = Join-Path $scratch 'first destination'
$second = Join-Path $scratch 'second destination'
$alpha = Join-Path $inputs 'alpha.webp'
$plain = Join-Path $inputs 'plain.webp'
$collision = Join-Path $first 'alpha.png'
$settings = Join-Path $scratch 'companion3d'
$old = @{}
foreach ($key in 'LOCALAPPDATA','APPDATA','TEMP','TMP','REFLEXCORE_COMPANION_DIRECTORY','REFLEXCORE_FILE_INTELLIGENCE_DISABLED') {
    $old[$key] = [Environment]::GetEnvironmentVariable($key)
}

function Find-BatchControl($Node, [string]$Name) {
    if ($Node -is [Windows.UIElement] -and $Node.IsVisible -and
        ([Windows.Automation.AutomationProperties]::GetName($Node) -ceq $Name -or
        ($Node -is [Windows.Controls.Expander] -and $Node.Header -ceq $Name))) { return $Node }
    for ($i=0; $i -lt [Windows.Media.VisualTreeHelper]::GetChildrenCount($Node); $i++) {
        $child = Find-BatchControl ([Windows.Media.VisualTreeHelper]::GetChild($Node, $i)) $Name
        if ($child) { return $child }
    }
}

function Wait-BatchControl($Parent, [string]$Name) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    do {
        [void]$Parent.Dispatcher.Invoke([Windows.Threading.DispatcherPriority]::ApplicationIdle, [Action]{})
        $item = Find-BatchControl $Parent $Name
        if ($item -and $item.IsEnabled -and $item.ActualWidth -gt 0) { return $item }
        Start-Sleep -Milliseconds 40
    } while ($clock.Elapsed.TotalSeconds -lt 14)
    throw "No ready control for $Name."
}

function Invoke-BatchButton([string]$Name) {
    $button = Wait-BatchControl $section $Name
    $button.BringIntoView()
    $button.RaiseEvent([Windows.RoutedEventArgs]::new([Windows.Controls.Button]::ClickEvent))
    [void](Wait-BatchControl $section 'Preview conversion')
}

function Assert-BatchReady {
    Invoke-BatchButton 'Preview conversion'
    if (!$convert.IsEnabled -or !$status.Text.StartsWith('2 ready.') -or
        $firstRow.Text -cnotlike 'Ready * alpha.png * alpha * 44 B' -or
        $secondRow.Text -cnotlike 'Ready * plain.png * 42 B' -or
        [IO.Directory]::GetFileSystemEntries($destination.Text).Length) {
        throw "Expected two previews without writes. $($status.Text) $($firstRow.Text) $($secondRow.Text)"
    }
}

function Assert-BatchPixels([string]$Name, [byte[]]$Expected, [string]$Row, [int]$SourceLength) {
    # Decode the published files with WIC, independently of the Rust PNG verifier.
    $stream = [IO.File]::OpenRead((Join-Path $second $Name))
    try {
        $decoder = [Windows.Media.Imaging.PngBitmapDecoder]::new($stream,
            [Windows.Media.Imaging.BitmapCreateOptions]'PreservePixelFormat,IgnoreColorProfile',
            [Windows.Media.Imaging.BitmapCacheOption]::OnLoad)
        if ($decoder.Frames.Count -ne 1 -or $decoder.Frames[0].PixelWidth -ne 2 -or $decoder.Frames[0].PixelHeight -ne 1) {
            throw "Unexpected PNG dimensions for $Name."
        }
        $view = [Windows.Media.Imaging.FormatConvertedBitmap]::new($decoder.Frames[0], [Windows.Media.PixelFormats]::Bgra32, $null, 0)
        $pixels = [byte[]]::new(8)
        $view.CopyPixels($pixels, 8, 0)
        if ([Convert]::ToBase64String($pixels) -cne [Convert]::ToBase64String($Expected) -or
            $Row -cnotlike "Verified * $Name * $SourceLength B * $($stream.Length) B") {
            throw "Pixel or displayed byte count mismatch for $Name."
        }
    } finally { $stream.Dispose() }
}

$drive = [IO.DriveInfo]::new([IO.Path]::GetPathRoot($scratch))
$before = $drive.AvailableFreeSpace
Write-Host "Owned batch profile: $scratch"
[void](New-Item -ItemType Directory -Path $scratch)
try {
    [IO.File]::WriteAllText($marker, $stamp)
    foreach ($dir in $settings,$inputs,$first,$second) { [void](New-Item -ItemType Directory -Path $dir) }
    [IO.File]::WriteAllText("$settings\settings.json", '{"classic_clickthrough":true}')
    # Two lossless 2x1 fixtures, one with transparency and one opaque.
    [IO.File]::WriteAllBytes($alpha, [Convert]::FromBase64String('UklGRiQAAABXRUJQVlA4TBcAAAAvAQAAEA9wlPwrjHwC6n+AQYsKRPQ/AAA='))
    [IO.File]::WriteAllBytes($plain, [Convert]::FromBase64String('UklGRiIAAABXRUJQVlA4TBYAAAAvAQAAAA9woMgvNF2vfv6DBxWI6H8A'))
    $sources = @(Get-FileHash -LiteralPath $alpha,$plain)
    $env:LOCALAPPDATA = $env:APPDATA = $env:TEMP = $env:TMP = $scratch
    $env:REFLEXCORE_COMPANION_DIRECTORY = $settings
    $env:REFLEXCORE_FILE_INTELLIGENCE_DISABLED = '1'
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
    $agent = Wait-BatchControl $window 'Agent'
    $agent.RaiseEvent([Windows.RoutedEventArgs]::new([Windows.Controls.Button]::ClickEvent))
    $section = Wait-BatchControl $window 'Reflex Batch'
    $section.IsExpanded = $true
    $section.BringIntoView()
    $drop = Wait-BatchControl $section 'WebP input files'
    $destination = Wait-BatchControl $section 'Output folder'
    $status = Wait-BatchControl $section 'Batch status'
    $convert = Find-BatchControl $section 'Convert to PNG'
    if (!$convert -or $convert.IsEnabled) { throw 'Convert must be disabled initially.' }

    # Exercise the WPF drop handler without touching the desktop clipboard.
    $payload = [Windows.DataObject]::new()
    $payload.SetData([Windows.DataFormats]::FileDrop, [string[]]@($alpha,$plain), $false)
    $signature = [Type[]]@([Windows.IDataObject], [Windows.DragDropKeyStates], [Windows.DragDropEffects],
        [Windows.DependencyObject], [Windows.Point])
    $constructor = [Windows.DragEventArgs].GetConstructor([Reflection.BindingFlags]'Instance,NonPublic', $null, $signature, $null)
    $eventArgs = $constructor.Invoke([object[]]@($payload.PSObject.BaseObject, [Windows.DragDropKeyStates]::None,
        [Windows.DragDropEffects]::Copy, $drop.PSObject.BaseObject, [Windows.Point]::new()))
    $eventArgs.RoutedEvent = [Windows.DragDrop]::DropEvent
    $drop.RaiseEvent($eventArgs)
    if ($eventArgs.Effects -ne [Windows.DragDropEffects]::Copy) { throw 'Studio refused the WebP drop.' }
    $destination.Text = $first
    $firstRow = Wait-BatchControl $section 'Batch result alpha.webp'
    $secondRow = Wait-BatchControl $section 'Batch result plain.webp'
    Assert-BatchReady
    (Wait-BatchControl $section 'PNG compression').SelectedItem = 'Small'
    if ($convert.IsEnabled) { throw 'Compression change did not invalidate the preview.' }
    Assert-BatchReady

    # A late collision must stop the batch before the second item.
    [IO.File]::WriteAllText($collision, $stamp)
    Invoke-BatchButton 'Convert to PNG'
    if ($convert.IsEnabled -or !$status.Text.StartsWith('0 of 2 PNG files verified.') -or
        !$firstRow.Text.StartsWith('The PNG already exists') -or $secondRow.Text -cne 'Not processed.' -or
        [IO.File]::ReadAllText($collision) -cne $stamp -or [IO.Directory]::GetFileSystemEntries($first).Length -ne 1) {
        throw "The collision was mishandled. $($status.Text) $($firstRow.Text) $($secondRow.Text)"
    }
    # Manual entry with mixed delimiters must match the verified Windows path.
    $destination.Text = $second.Replace('\', '/') + '//'
    Assert-BatchReady
    Invoke-BatchButton 'Convert to PNG'
    if ($convert.IsEnabled -or $status.Text -cne '2 of 2 PNG files verified. Originals preserved.' -or
        [IO.Directory]::GetFileSystemEntries($second).Length -ne 2 -or [IO.Directory]::GetFileSystemEntries($inputs).Length -ne 2) {
        throw "Unexpected conversion result. $($status.Text) $($firstRow.Text) $($secondRow.Text)"
    }
    Assert-BatchPixels 'alpha.png' @(80,40,10,127,99,33,45,255) $firstRow.Text 44
    Assert-BatchPixels 'plain.png' @(245,64,11,255,111,209,88,255) $secondRow.Text 42
    foreach ($artifact in ($hashes + $sources)) {
        if ((Get-FileHash -LiteralPath $artifact.Path).Hash -cne $artifact.Hash) { throw 'Build or input changed.' }
    }
} finally {
    try {
        if ($window) { $window.Close() }
        if ($tabs) { $tabs.Dispose() }
        if ($app) { $app.Shutdown(); [Threading.SynchronizationContext]::SetSynchronizationContext($priorContext) }
    } finally {
        foreach ($key in $old.Keys) { [Environment]::SetEnvironmentVariable($key, $old[$key]) }
    }
    $paths = @($alpha,$plain,$collision,"$second\alpha.png","$second\plain.png","$settings\settings.json")
    foreach ($path in (@($base,$scratch,$marker,$settings,$inputs,$first,$second) + $paths)) {
        if ((Test-Path -LiteralPath $path) -and ((Get-Item -Force -LiteralPath $path).Attributes -band [IO.FileAttributes]::ReparsePoint)) {
            throw 'Fixture path was redirected. Retaining scratch.'
        }
    }
    if ([IO.File]::ReadAllText($marker) -cne $stamp) { throw 'Fixture ownership changed. Retaining scratch.' }
    foreach ($path in $paths) {
        if (Test-Path -LiteralPath $path -PathType Leaf) { Remove-Item -LiteralPath $path }
    }
    foreach ($dir in $settings,$inputs,$first,$second) {
        if (Test-Path -LiteralPath $dir) { [IO.Directory]::Delete($dir, $false) }
    }
    Remove-Item -LiteralPath $marker
    [IO.Directory]::Delete($scratch, $false)
}
[ordered]@{ studio=$hashes[0].Hash; native=$hashes[1].Hash; preview_no_writes=$true; compression_invalidated=$true;
    late_collision_stopped=$true; originals_preserved=$true; wic_verified=2; free_before=$before; free_after=$drive.AvailableFreeSpace;
    scratch_removed=!(Test-Path -LiteralPath $scratch) } | ConvertTo-Json
