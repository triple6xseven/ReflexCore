# Called only by Test-StudioBatch.ps1 -WithCollections in its isolated STA.
param([Parameter(Mandatory)][string]$ExpectedStamp)
$ErrorActionPreference='Stop'
if ($ExpectedStamp -cnotmatch '^[0-9a-f]{32}$' -or
    $scratch -cne (Join-Path $base "studio-batch-$ExpectedStamp") -or
    $env:LOCALAPPDATA -cne $scratch -or $env:REFLEXCORE_FILE_INTELLIGENCE_DISABLED -cne '1' -or
    [IO.File]::ReadAllText($marker) -cne $ExpectedStamp -or (Test-Path "$scratch\ReflexCore")) {
    throw 'Only run in a new, isolated Batch acceptance profile.'
}

function Invoke-ShelfControl([string]$Name) {
    $button = Wait-BatchControl $panel $Name
    $button.RaiseEvent([Windows.RoutedEventArgs]::new([Windows.Controls.Button]::ClickEvent))
    if ($Name -ne 'Close Shelf') { [void](Wait-BatchControl $panel 'Refresh Shelf') }
}
function Open-OwnedShelf {
    $button = Wait-BatchControl $section 'Show Shelf'
    $button.RaiseEvent([Windows.RoutedEventArgs]::new([Windows.Controls.Button]::ClickEvent))
    $owned = @($window.OwnedWindows | Where-Object Title -ceq 'Reflex Shelf')
    if ($owned.Count -ne 1 -or $owned[0].ShowActivated) { throw 'Expected one non-activating Shelf.' }
    [void](Wait-BatchControl $owned[0] 'Refresh Shelf')
    return $owned[0]
}
function Assert-ShelfRows([string[]]$Names) {
    $rows = (Wait-BatchControl $panel 'Shelf files').Items
    if ($rows.Count -ne $Names.Count) { throw "Unexpected row count $($rows.Count). $($feedback.Text)" }
    for ($i=0; $i -lt $Names.Count; $i++) {
        if (![Windows.Automation.AutomationProperties]::GetName($rows[$i]).StartsWith($Names[$i]+' ')) {
            throw 'Unexpected item or order.'
        }
    }
}

function Assert-ShelfPicture([byte[]]$Pixels) {
    if (Find-BatchControl $panel 'Selected image preview') { throw 'Previewed without a request.' }
    Invoke-ShelfControl 'Preview image'
    $view = Wait-BatchControl $panel 'Selected image preview'
    $bitmap = $view.Source
    if (!$bitmap.IsFrozen -or $bitmap.PixelWidth -ne 2 -or $bitmap.PixelHeight -ne 1 -or
        $bitmap.Format -ne [Windows.Media.PixelFormats]::Pbgra32 -or
        !$feedback.Text.Contains('Preview checked')) { throw 'Unexpected Shelf image.' }
    $actual = [byte[]]::new(8)
    $bitmap.CopyPixels($actual, 8, 0)
    if ([Convert]::ToBase64String($actual) -cne [Convert]::ToBase64String($Pixels)) {
        throw 'Incorrect premultiplied thumbnail colors.'
    }
    return $view
}

$watch = [Diagnostics.Stopwatch]::StartNew()
$inputsAndPngs = @(Get-FileHash -LiteralPath $alpha,$plain,"$complete\alpha.png","$complete\plain.png")
$panel = Open-OwnedShelf
$openMs = $watch.ElapsedMilliseconds
try {
    $feedback = Wait-BatchControl $panel 'Shelf widget status'
    (Wait-BatchControl $panel 'Collection name').Text = 'Design review'
    Invoke-ShelfControl 'Create collection'
    $box = Wait-BatchControl $panel 'Collection'
    if ($box.SelectedItem -cne 'Design review') { throw "Create failed. $($feedback.Text)" }
    $target = Wait-BatchControl $panel 'Drop local files'
    $selection = [Windows.DataObject]::new()
    $selection.SetData([Windows.DataFormats]::FileDrop, [string[]]@($plain,$alpha), $false)
    $dropEvent = $constructor.Invoke([object[]]@($selection.PSObject.BaseObject, [Windows.DragDropKeyStates]::None,
        [Windows.DragDropEffects]::Copy, $target.PSObject.BaseObject, [Windows.Point]::new(0.0, 0.0)))
    $dropEvent.RoutedEvent = [Windows.DragDrop]::PreviewDropEvent
    $target.RaiseEvent($dropEvent)
    [void](Wait-BatchControl $panel 'Refresh Shelf')
    if ($dropEvent.Effects -ne [Windows.DragDropEffects]::Copy) { throw 'File drop refused.' }
    Assert-ShelfRows @('alpha.webp','plain.webp')
    Invoke-ShelfControl 'Import last Batch'
    Assert-ShelfRows @('alpha.png','alpha.webp','plain.png','plain.webp')
    $search = Wait-BatchControl $panel 'Filter files'
    $search.Text = 'ALPHA.PNG'
    Assert-ShelfRows @('alpha.png')
    if ((Find-BatchControl $panel 'Add to Batch').IsVisible) { throw 'Batch offered an incompatible PNG.' }
    Invoke-ShelfControl 'Check file'
    if (!$feedback.Text.StartsWith('File verified.')) { throw 'Unconfirmed PNG.' }
    $picture = Assert-ShelfPicture @(40,20,5,127,99,33,45,255)
    $search.Text = 'plain.webp'
    if ($picture.Source -or $picture.IsVisible) { throw 'Stale preview after a selection change.' }
    $picture = Assert-ShelfPicture @(245,64,11,255,111,209,88,255)
    Invoke-ShelfControl 'Hide image preview'
    if ($picture.Source -or $picture.IsVisible) { throw 'Hidden preview retained its bitmap.' }
    $picture = Assert-ShelfPicture @(245,64,11,255,111,209,88,255)
    Invoke-ShelfControl 'Refresh Shelf'
    if ($picture.Source -or $picture.IsVisible) { throw 'Refresh retained the previous bitmap.' }
    $search.Text = 'plain.webp'
    $request = Wait-BatchControl $panel 'Preview image'
    $request.RaiseEvent([Windows.RoutedEventArgs]::new([Windows.Controls.Button]::ClickEvent))
    # No dispatcher yield. Change selection while the native check is outstanding.
    $list = Find-BatchControl $panel 'Shelf files'
    $list.SelectedIndex = -1
    [void](Wait-BatchControl $panel 'Refresh Shelf')
    if ($picture.Source -or $picture.IsVisible) { throw 'Superseded preview painted late.' }
    Write-Host 'Shelf previews verified. Explicit PNG and WebP, premultiplied pixels, hide, refresh and superseded request.'
    $search.Clear()
    Invoke-ShelfControl 'Compact'
    [void](Wait-BatchControl $panel 'Expand')
    if (Find-BatchControl $panel 'Preview image') { throw 'Compact view should retain space for file selection.' }
    if ($panel.Width -gt 368 -or $panel.Height -gt 270) { throw 'Compact size mismatch.' }
    Invoke-ShelfControl 'Expand'
    Invoke-ShelfControl 'New collection'
    (Wait-BatchControl $panel 'Collection name').Text = 'Empty'
    Invoke-ShelfControl 'Create collection'
    if ($box.SelectedItem -cne 'Empty' -or (Wait-BatchControl $panel 'Shelf files').Items.Count) {
        throw 'Second collection inherited an item.'
    }
    Invoke-ShelfControl 'Close Shelf'
    $panel = Open-OwnedShelf
    $feedback = Wait-BatchControl $panel 'Shelf widget status'
    $box = Wait-BatchControl $panel 'Collection'
    if ($box.Items.Count -ne 2) { throw 'Collections lost on reopen.' }
    $box.SelectedItem = 'Design review'
    Assert-ShelfRows @('alpha.png','alpha.webp','plain.png','plain.webp')
    (Wait-BatchControl $panel 'Filter files').Text = 'plain.webp'
    Assert-ShelfRows @('plain.webp')
    function Send-ShelfSelection {
        $button = Wait-BatchControl $panel 'Add to Batch'
        $button.RaiseEvent([Windows.RoutedEventArgs]::new([Windows.Controls.Button]::ClickEvent))
        $elapsed = [Diagnostics.Stopwatch]::StartNew()
        while ($panel.IsVisible -and $elapsed.Elapsed.TotalSeconds -lt 12) {
            [void]$section.Dispatcher.Invoke([Windows.Threading.DispatcherPriority]::ApplicationIdle,[Action]{})
            Start-Sleep -Milliseconds 40
        }
        if ($panel.IsVisible -or !$section.IsExpanded -or $convert.IsEnabled) { throw 'Unexpected Shelf transfer state.' }
        $destination.Text = $first
        Invoke-BatchButton 'Preview conversion'
        if (!$convert.IsEnabled -or (Test-Path "$first\plain.png")) { throw "Shelf preview did not verify. $($status.Text)" }
    }

    $clear = Wait-BatchControl $section 'Clear list'
    $clear.RaiseEvent([Windows.RoutedEventArgs]::new([Windows.Controls.Button]::ClickEvent))
    Send-ShelfSelection
    $panel = Open-OwnedShelf
    (Wait-BatchControl $panel 'Collection').SelectedItem = 'Design review'
    (Wait-BatchControl $panel 'Filter files').Text = 'plain.webp'
    Assert-ShelfRows @('plain.webp')
    Invoke-ShelfControl 'Remove reference'
    Invoke-BatchButton 'Convert to PNG'
    if ((Test-Path "$first\plain.png") -or $convert.IsEnabled -or
        !(Wait-BatchControl $section 'Batch result plain.webp').Text.StartsWith('Shelf changed')) {
        throw 'A revoked input could still publish or did not show a clear refusal.'
    }
    $clear.RaiseEvent([Windows.RoutedEventArgs]::new([Windows.Controls.Button]::ClickEvent))
    $selection.SetData([Windows.DataFormats]::FileDrop, [string[]]@($plain), $false)
    $target = Wait-BatchControl $panel 'Drop local files'
    $dropEvent = $constructor.Invoke([object[]]@($selection.PSObject.BaseObject, [Windows.DragDropKeyStates]::None,
        [Windows.DragDropEffects]::Copy, $target.PSObject.BaseObject, [Windows.Point]::new(0.0, 0.0)))
    $dropEvent.RoutedEvent = [Windows.DragDrop]::PreviewDropEvent
    $target.RaiseEvent($dropEvent)
    [void](Wait-BatchControl $panel 'Refresh Shelf')
    (Wait-BatchControl $panel 'Filter files').Text = 'plain.webp'
    Assert-ShelfRows @('plain.webp')
    Send-ShelfSelection
    Invoke-BatchButton 'Convert to PNG'
    $bound = Wait-BatchControl $section 'Batch result plain.webp'
    Assert-BatchPixels 'plain.png' @(245,64,11,255,111,209,88,255) $bound.Text 42 $first
    if ([IO.File]::ReadAllText($collision) -cne $ExpectedStamp) { throw 'Touched unrelated output.' }
    Write-Host 'Shelf to Batch verified. Preview alone wrote nothing. Revocation blocked publication. A fresh selection produced the expected pixels.'
    $panel = Open-OwnedShelf
    $box = Wait-BatchControl $panel 'Collection'
    $box.SelectedItem = 'Design review'
    (Wait-BatchControl $panel 'Filter files').Text = 'plain.webp'
    Invoke-ShelfControl 'Remove reference'
    (Wait-BatchControl $panel 'Filter files').Clear()
    Assert-ShelfRows @('alpha.png','alpha.webp','plain.png')
    Invoke-ShelfControl 'Delete collection'
    Invoke-ShelfControl 'Confirm delete collection'
    if ($box.SelectedItem -cne 'Empty' -or $box.Items.Count -ne 1) { throw 'Wrong collection removed.' }
    foreach ($asset in $inputsAndPngs) {
        if ((Get-FileHash -LiteralPath $asset.Path).Hash -cne $asset.Hash) { throw 'Shelf changed an input or output.' }
    }
    Write-Host "Shelf controls verified. Open to ready $openMs ms. Two collections, four references, filter, check, compact, reopen, remove, preservation."
} finally {
    if ($panel -and $panel.IsVisible) { $panel.Close() }
}
