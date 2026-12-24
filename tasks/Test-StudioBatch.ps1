# Windows PowerShell 5.1 -STA. Use built or installed protected main on an interactive desktop.
param([Parameter(Mandatory)][string]$RuntimeRoot, [switch]$WithCollections)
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
$partial = Join-Path $scratch 'interrupted list'
$complete = Join-Path $scratch 'saved list'
$named = Join-Path $scratch 'named copies'
$alpha = Join-Path $inputs 'alpha.webp'
$plain = Join-Path $inputs 'plain.webp'
$collision = Join-Path $first 'alpha.png'
$settings = Join-Path $scratch 'companion3d'
$shelf = Join-Path $settings 'batch-shelf-v1.json'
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
    if ($Name -in 'Check saved results','Forget references') {
        [void](Wait-BatchControl $section 'Check saved results')
    } else {
        [void](Wait-BatchControl $section 'Preview conversion')
    }
}

function Read-BatchShelf([int]$Count) {
    $item = Get-Item -LiteralPath $shelf
    if ($item.Length -gt 132KB -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw 'Unexpected Shelf storage.'
    }
    $saved = [IO.File]::ReadAllText($shelf) | ConvertFrom-Json
    if (@($saved.PSObject.Properties).Count -ne 2 -or $saved.run -cnotmatch '^[a-f0-9]{64}$' -or
        $saved.references.Count -ne $Count) { throw 'Unexpected Shelf structure.' }
    foreach ($ref in $saved.references) {
        if ($ref.Length -gt 8192 -or $ref.Length % 2 -or $ref -cnotmatch '^[a-f0-9]+$') {
            throw 'Unexpected Shelf data.'
        }
    }
    return $saved.run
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

function Assert-BatchPixels([string]$Name, [byte[]]$Expected, [string]$Row, [int]$SourceLength, [string]$Folder=$second) {
    # Decode the published files with WIC, independently of the Rust PNG verifier.
    $stream = [IO.File]::OpenRead((Join-Path $Folder $Name))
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
    foreach ($dir in $settings,$inputs,$first,$second,$partial,$complete,$named) { [void](New-Item -ItemType Directory -Path $dir) }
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
    $actions = [ReflexCore.Studio.StudioActions]::new()
    $actions.Preview = [Action[string]]{param($text) throw 'A registered request fell back to the legacy composer.'}
    $window = [ReflexCore.Studio.StudioWindow]::new($tabs, '', [Action[string]]{param($s)}, [Action]{},
        [Func[string]]{'Idle'}, $root, $actions, $false, $false)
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
    $keep = Wait-BatchControl $section 'Keep verified results on Shelf for 24 hours'
    $shelfStatus = Wait-BatchControl $section 'Shelf status'
    if ($keep.IsChecked -or (Test-Path -LiteralPath $shelf)) { throw 'Shelf must be opt-in.' }
    $convert = Find-BatchControl $section 'Convert to PNG'
    if (!$convert -or $convert.IsEnabled) { throw 'Convert must be disabled initially.' }

    # Exercise the WPF drop handler without touching the desktop clipboard.
    $payload = [Windows.DataObject]::new()
    $payload.SetData([Windows.DataFormats]::FileDrop, [string[]]@($alpha,$plain), $false)
    $signature = [Type[]]@([Windows.IDataObject], [Windows.DragDropKeyStates], [Windows.DragDropEffects],
        [Windows.DependencyObject], [Windows.Point])
    $constructor = [Windows.DragEventArgs].GetConstructor([Reflection.BindingFlags]'Instance,NonPublic', $null, $signature, $null)
    $eventArgs = $constructor.Invoke([object[]]@($payload.PSObject.BaseObject, [Windows.DragDropKeyStates]::None,
        [Windows.DragDropEffects]::Copy, $drop.PSObject.BaseObject, [Windows.Point]::new(0.0, 0.0)))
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
    if (Test-Path -LiteralPath $shelf) { throw 'An ordinary conversion saved references.' }

    $destination.Text = $named
    $names = Wait-BatchControl $section 'PNG names'
    if ($names.SelectedItem -cne 'Original name') { throw 'Naming must be opt-in.' }
    $names.SelectedItem = 'Custom'
    $pattern = Wait-BatchControl $section 'PNG name template'
    $pattern.Text = 'page'
    Invoke-BatchButton 'Preview conversion'
    if ($convert.IsEnabled -or !$firstRow.Text.Contains('page.png') -or !$secondRow.Text.Contains('page.png') -or
        !$status.Text.StartsWith('0 of 2 ready.')) { throw 'A duplicate output name was accepted.' }
    $pattern.Text = '{name}-{width}x{height}'
    Invoke-BatchButton 'Preview conversion'
    if (!$convert.IsEnabled -or !$firstRow.Text.Contains('alpha-2x1.png') -or !$secondRow.Text.Contains('plain-2x1.png')) {
        throw 'Dimension preview did not match the two sources.'
    }
    $pattern.Text = 'page-{n}-{name}'
    if ($convert.IsEnabled) { throw 'An edited template retained approval.' }
    Invoke-BatchButton 'Preview conversion'
    if (!$convert.IsEnabled -or !$firstRow.Text.Contains('page-01-alpha.png')) { throw 'Missing indexed preview.' }
    Invoke-BatchButton 'Move earlier plain.webp'
    if ($convert.IsEnabled) { throw 'Reordering retained an approval.' }
    $firstRow = Wait-BatchControl $section 'Batch result alpha.webp'
    $secondRow = Wait-BatchControl $section 'Batch result plain.webp'
    Invoke-BatchButton 'Preview conversion'
    if (!$convert.IsEnabled -or !$firstRow.Text.Contains('page-02-alpha.png') -or
        !$secondRow.Text.Contains('page-01-plain.png') -or [IO.Directory]::GetFileSystemEntries($named).Length) {
        throw 'Unexpected order or a preview wrote an output.'
    }
    Invoke-BatchButton 'Convert to PNG'
    Assert-BatchPixels 'page-02-alpha.png' @(80,40,10,127,99,33,45,255) $firstRow.Text 44 $named
    Assert-BatchPixels 'page-01-plain.png' @(245,64,11,255,111,209,88,255) $secondRow.Text 42 $named
    if ([IO.Directory]::GetFileSystemEntries($named).Length -ne 2) { throw 'Unplanned files.' }
    Invoke-BatchButton 'Move later plain.webp'
    $firstRow = Wait-BatchControl $section 'Batch result alpha.webp'
    $secondRow = Wait-BatchControl $section 'Batch result plain.webp'
    $names.SelectedItem = 'Original name'
    Write-Host 'Batch names verified. Duplicate refused, order and template changes invalidated approval, both named outputs passed WIC.'

    # A collision on item 2 interrupts the list. Only item 1 may reach Shelf.
    $destination.Text = $partial
    $keep.IsChecked = $true
    Assert-BatchReady
    if (Test-Path -LiteralPath $shelf) { throw 'Preview issued a reference.' }
    [IO.File]::WriteAllText("$partial\plain.png", $stamp)
    Invoke-BatchButton 'Convert to PNG'
    if ($keep.IsChecked -or !$status.Text.StartsWith('1 of 2 PNG files verified.') -or
        [IO.File]::ReadAllText("$partial\plain.png") -cne $stamp) { throw 'Incorrect partial run.' }
    $firstRun = Read-BatchShelf 1
    Invoke-BatchButton 'Check saved results'
    if (!$shelfStatus.Text.StartsWith('1 of 1 verified at ') -or
        !(Wait-BatchControl $section 'Shelf item 1').Text.Contains("$partial\alpha.png")) {
        throw "The verified prefix was unavailable. $($shelfStatus.Text)"
    }

    # Another explicitly enabled run must replace the list without merging.
    $destination.Text = $complete
    $keep.IsChecked = $true
    Assert-BatchReady
    if ((Read-BatchShelf 1) -cne $firstRun) { throw 'Preview changed the prior Shelf.' }
    Invoke-BatchButton 'Convert to PNG'
    if ($keep.IsChecked -or (Read-BatchShelf 2) -ceq $firstRun) { throw 'Run identity was reused.' }
    Invoke-BatchButton 'Check saved results'
    if (!$shelfStatus.Text.StartsWith('2 of 2 verified at ') -or
        !(Wait-BatchControl $section 'Shelf item 1').Text.Contains("$complete\alpha.png") -or
        !(Wait-BatchControl $section 'Shelf item 2').Text.Contains("$complete\plain.png")) {
        throw "Did not verify both saved files. $($shelfStatus.Text)"
    }
    if ($WithCollections) {
        & "$PSScriptRoot\Test-StudioShelf.ps1" -ExpectedStamp $stamp
    }
    # Move the old object aside so its ID cannot be reused. Substitute the same bytes.
    [IO.File]::Move("$complete\alpha.png","$complete\original.png")
    [IO.File]::Copy("$complete\original.png","$complete\alpha.png")
    $outputs = @(Get-FileHash -LiteralPath "$complete\alpha.png","$complete\plain.png","$complete\original.png","$partial\alpha.png")
    if ($outputs[0].Hash -cne $outputs[2].Hash) { throw 'Replacement bytes differ.' }
    Invoke-BatchButton 'Check saved results'
    if (!$shelfStatus.Text.StartsWith('1 of 2 verified at ') -or
        !(Wait-BatchControl $section 'Shelf item 1').Text.StartsWith('Item 1 unavailable.') -or
        !(Wait-BatchControl $section 'Shelf item 2').Text.Contains("$complete\plain.png")) {
        throw "Same-name substitution went undetected. $($shelfStatus.Text)"
    }
    Invoke-BatchButton 'Forget references'
    if ((Test-Path -LiteralPath $shelf) -or $shelfStatus.Text -cne 'References forgotten. Files preserved.') {
        throw "References were not forgotten. $($shelfStatus.Text)"
    }
    Invoke-BatchButton 'Check saved results'
    if ($shelfStatus.Text -cne 'No saved references.' -or (Find-BatchControl $section 'Shelf item 1')) {
        throw 'Forgotten references reappeared.'
    }
    foreach ($artifact in $outputs) {
        if ((Get-FileHash -LiteralPath $artifact.Path).Hash -cne $artifact.Hash) { throw 'Shelf changed an output.' }
    }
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
    $paths = @($alpha,$plain,$collision,"$second\alpha.png","$second\plain.png","$settings\settings.json",$shelf,
        "$complete\alpha.png","$complete\plain.png","$complete\original.png","$partial\alpha.png","$partial\plain.png")
    $paths += @("$named\page-02-alpha.png","$named\page-01-plain.png")
    $extra = @()
    if ($WithCollections) {
        $media = "$scratch\ReflexCore\MediaHunter"
        $extra = @("$scratch\ReflexCore\Shelf",$media,"$scratch\ReflexCore")
        $paths += @("$inputs\download.webp","$media\queue.bin","$media\worker.lock","$media\manual.lock","$media\journal.lock")
        $paths += "$first\plain.png"
        $paths += @("$scratch\ReflexCore\shelf-owner-v1.bin","$scratch\ReflexCore\Shelf\inventory.lock","$scratch\ReflexCore\Shelf\inventory-observe.lock",
            "$scratch\ReflexCore\Shelf\inventory-0.bin","$scratch\ReflexCore\Shelf\inventory-1.bin")
    }
    foreach ($path in (@($base,$scratch,$marker,$settings,$inputs,$first,$second,$partial,$complete,$named) + $extra + $paths)) {
        if ((Test-Path -LiteralPath $path) -and ((Get-Item -Force -LiteralPath $path).Attributes -band [IO.FileAttributes]::ReparsePoint)) {
            throw 'Fixture path was redirected. Retaining scratch.'
        }
    }
    if ([IO.File]::ReadAllText($marker) -cne $stamp) { throw 'Fixture ownership changed. Retaining scratch.' }
    foreach ($path in $paths) {
        if (Test-Path -LiteralPath $path -PathType Leaf) { Remove-Item -LiteralPath $path }
    }
    foreach ($dir in $extra) { if (Test-Path -LiteralPath $dir) { [IO.Directory]::Delete($dir, $false) } }
    foreach ($dir in $settings,$inputs,$first,$second,$partial,$complete,$named) {
        if (Test-Path -LiteralPath $dir) { [IO.Directory]::Delete($dir, $false) }
    }
    Remove-Item -LiteralPath $marker
    [IO.Directory]::Delete($scratch, $false)
}
[ordered]@{ studio=$hashes[0].Hash; native=$hashes[1].Hash; preview_no_writes=$true; compression_invalidated=$true;
    late_collision_stopped=$true; originals_preserved=$true; wic_verified=2; free_before=$before; free_after=$drive.AvailableFreeSpace;
    shelf_opt_in=$true; partial_retained=$true; shelf_replaced=$true; same_bytes_refused=$true; forget_preserves_files=$true;
    collections=[bool]$WithCollections; agent_shelf_preview=[bool]$WithCollections
    scratch_removed=!(Test-Path -LiteralPath $scratch) } | ConvertTo-Json
