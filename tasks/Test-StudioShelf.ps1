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

function New-OwnedDownload {
    # Serve exactly one generated WebP on an ephemeral loopback port. The
    # ordinary native writer must create the receipt that Studio later uses.
    $image = [IO.File]::ReadAllBytes($plain)
    $output = Join-Path $inputs 'download.webp'
    $server = [Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback, 0)
    $client = $worker = $null
    try {
        $server.Start(1)
        $incoming = $server.AcceptTcpClientAsync()
        $info = [Diagnostics.ProcessStartInfo]::new($exe,'browser save-png')
        $info.WorkingDirectory = $scratch
        $info.UseShellExecute = $false
        $info.CreateNoWindow = $true
        $info.RedirectStandardInput = $info.RedirectStandardOutput = $info.RedirectStandardError = $true
        $worker = [Diagnostics.Process]::Start($info)
        $request = @{url="http://127.0.0.1:$($server.LocalEndpoint.Port)/download.webp";output=$output;width=2;height=1}
        $wire = [Text.Encoding]::UTF8.GetBytes(($request | ConvertTo-Json -Compress) + [char]10)
        $worker.StandardInput.BaseStream.Write($wire,0,$wire.Length)
        $worker.StandardInput.BaseStream.Flush()
        if (!$incoming.Wait(8000)) { throw 'The local image request did not arrive.' }
        $client = $incoming.Result
        $stream = $client.GetStream()
        $stream.ReadTimeout = $stream.WriteTimeout = 4000
        $reader = [IO.StreamReader]::new($stream,[Text.Encoding]::ASCII)
        if ($reader.ReadLine() -cne 'GET /download.webp HTTP/1.1') { throw 'Unexpected request.' }
        for ($count=0; $count -lt 32; $count++) {
            $line = $reader.ReadLine()
            if ($null -eq $line -or $line -match '^(Cookie|Authorization):') { throw 'Invalid fixture header.' }
            if (!$line.Length) { break }
        }
        if ($count -ge 32) { throw 'Unexpected headers.' }
        $headers = @('HTTP/1.1 200 OK','Content-Type: image/webp',"Content-Length: $($image.Length)",'Connection: close','','')
        $head = [Text.Encoding]::ASCII.GetBytes(($headers -join ([char]13 + [string][char]10)))
        $stream.Write($head,0,$head.Length)
        $stream.Write($image,0,$image.Length)
        $client.Close()
        if (!$worker.WaitForExit(12000) -or $worker.ExitCode) { throw 'The fixture writer did not finish.' }
        $result = $worker.StandardOutput.ReadToEnd() | ConvertFrom-Json
        if ($result.status -cne 'verified' -or (Get-FileHash $output).Hash -cne (Get-FileHash $plain).Hash) {
            throw 'The owned browser download did not verify.'
        }
    } finally {
        $server.Stop()
        if ($client) { $client.Close() }
        if ($worker) {
            if (!$worker.HasExited) { $worker.StandardInput.Close() }
            if (!$worker.WaitForExit(3000)) { $worker.Kill(); $worker.WaitForExit() }
            $worker.Dispose()
        }
    }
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

    $ask = Wait-BatchControl $window 'Ask Reflex'
    $example = Wait-BatchControl $window ("Try: Preview WebP " + [char]0x2192 + " PNG")
    function Request-ShelfPreview($Button = $example) {
        $Button.RaiseEvent([Windows.RoutedEventArgs]::new([Windows.Controls.Button]::ClickEvent))
    }
    function Wait-ShelfProposal([string]$Prefix) {
        $timeout = [Diagnostics.Stopwatch]::StartNew()
        do {
            [void]$window.Dispatcher.Invoke([Windows.Threading.DispatcherPriority]::ApplicationIdle,[Action]{})
            $message = Find-BatchControl $window 'Folder check result'
            if ($message -and $message.Text.StartsWith($Prefix)) { return }
            Start-Sleep -Milliseconds 30
        } while ($timeout.Elapsed.TotalSeconds -lt 9)
        throw "Expected $Prefix. Current message $($message.Text)"
    }
    function Assert-ProposedPng {
        Wait-ShelfProposal 'Review the current checks'
        [void](Wait-BatchControl $section 'Preview conversion')
        $detail = Wait-BatchControl $section 'Batch result plain.webp'
        if (!$convert.IsEnabled -or !$detail.Text.EndsWith("Proposed output $first\plain.png") -or
            (Test-Path "$first\plain.png")) { throw "Unverified Agent preview. $($status.Text) $($detail.Text)" }
        # IsVisible alone includes a row just below a scroll viewport. Check
        # the full wrapped destination and confirmation after layout settles.
        [void]$window.Dispatcher.Invoke([Windows.Threading.DispatcherPriority]::ApplicationIdle,[Action]{})
        foreach ($node in $detail,$convert) {
            $bounds = $node.TransformToAncestor($window).TransformBounds(
                [Windows.Rect]::new(0,0,$node.ActualWidth,$node.ActualHeight))
            $viewport = [Windows.Rect]::new(0,0,$window.ActualWidth,$window.ActualHeight)
            for ($p = $node; $p -and $p -ne $window; $p = [Windows.Media.VisualTreeHelper]::GetParent($p)) {
                if ($p -is [Windows.Controls.ScrollContentPresenter]) {
                    $viewport.Intersect($p.TransformToAncestor($window).TransformBounds(
                        [Windows.Rect]::new(0,0,$p.ActualWidth,$p.ActualHeight)))
                }
            }
            $viewport.Inflate(2,2)
            if (!$node.IsVisible -or !$viewport.Contains($bounds)) {
                throw "Batch review clipped at $($window.ActualWidth) x $($window.ActualHeight)."
            }
        }
    }
    Request-ShelfPreview
    Wait-ShelfProposal 'Keep just one'
    $removeDirect = Wait-BatchControl $section 'Remove from batch alpha.webp'
    $removeDirect.RaiseEvent([Windows.RoutedEventArgs]::new([Windows.Controls.Button]::ClickEvent))
    Request-ShelfPreview
    Wait-ShelfProposal 'Keep just one'
    if ($convert.IsEnabled) { throw 'A picker input substituted for a Shelf reference.' }
    $clear = Wait-BatchControl $section 'Clear list'
    $clear.RaiseEvent([Windows.RoutedEventArgs]::new([Windows.Controls.Button]::ClickEvent))
    Request-ShelfPreview
    Wait-ShelfProposal 'Open Shelf,'
    if ($convert.IsEnabled) { throw 'No selection reached conversion.' }
    Send-ShelfSelection
    $ask.Text = 'Find empty files'
    if (!$convert.IsEnabled) { throw 'A new brief revoked a separate manual Batch preview.' }
    $destination.Clear()
    Request-ShelfPreview
    Wait-ShelfProposal 'Choose an output folder'
    if ($convert.IsEnabled) { throw 'No destination reached conversion.' }
    $destination.Text = $first
    $stopRequest = Wait-BatchControl $window ([string][char]0x25a0 + '  Stop task')
    Request-ShelfPreview
    $stopRequest.RaiseEvent([Windows.RoutedEventArgs]::new([Windows.Controls.Button]::ClickEvent))
    Wait-ShelfProposal 'Preview cancelled.'
    if ($convert.IsEnabled -or (Test-Path "$first\plain.png")) { throw 'Stopped proposal published a result.' }
    Request-ShelfPreview
    # Edit before pumping dispatcher messages. A later selection cannot
    # inherit the original request, even if the spelling returns to $first.
    $destination.Text = $complete
    $destination.Text = $first
    Wait-ShelfProposal 'Batch changed.'
    if ($convert.IsEnabled) { throw 'Reused an outdated selection.' }
    $destination.Text = $complete
    Request-ShelfPreview
    Wait-ShelfProposal 'Review the current checks'
    [void](Wait-BatchControl $section 'Preview conversion')
    if ($convert.IsEnabled -or !$status.Text.StartsWith('0 of 1 ready.')) { throw 'Proposed an existing target.' }
    $destination.Text = $first
    # Keep both the original reference and the original source for exact
    # restoration. The owner key must never be recreated by a preview.
    $key = Join-Path $scratch 'ReflexCore\shelf-owner-v1.bin'
    $pin = (Get-FileHash $key).Hash
    [IO.File]::Move($key, "$key.held")
    try {
        Request-ShelfPreview
        Wait-ShelfProposal 'Review the current checks'
        [void](Wait-BatchControl $section 'Preview conversion')
        if ($convert.IsEnabled -or (Test-Path $key) -or (Test-Path "$first\plain.png")) { throw 'Missing owner accepted or recreated.' }
    } finally { [IO.File]::Move("$key.held", $key) }
    if ((Get-FileHash $key).Hash -cne $pin) { throw 'Owner changed.' }
    [IO.File]::Move($plain, "$plain.held")
    try {
        [IO.File]::Copy("$plain.held", $plain)
        Request-ShelfPreview
        Wait-ShelfProposal 'Review the current checks'
        [void](Wait-BatchControl $section 'Preview conversion')
        if ($convert.IsEnabled -or (Test-Path "$first\plain.png") -or
            !(Wait-BatchControl $section 'Batch result plain.webp').Text.StartsWith('Shelf changed')) {
            throw 'The preview accepted a different input with the same bytes.'
        }
    } finally {
        if ((Get-Item -LiteralPath $plain).Attributes -band [IO.FileAttributes]::ReparsePoint -or
            (Get-FileHash $plain).Hash -cne (Get-FileHash "$plain.held").Hash) { throw 'Unexpected replacement.' }
        Remove-Item -LiteralPath $plain
        [IO.File]::Move("$plain.held", $plain)
    }
    $window.Width = 820
    $window.Height = 590
    $window.UpdateLayout()
    Request-ShelfPreview
    Assert-ProposedPng
    $ask.Text = 'Find empty files'
    if ($convert.IsEnabled) { throw 'An edited request retained its previous approval.' }
    $requestRu = [Text.Encoding]::UTF8.GetString([Convert]::FromBase64String('0J/QvtC00LPQvtGC0L7QstGMIFBORyDQuNC3INCy0YvQsdGA0LDQvdC90L7Qs9C+IFdlYlA='))
    $window.Width = 1280
    $window.Height = 820
    $window.UpdateLayout()
    $ask.Text = $requestRu
    Request-ShelfPreview (Wait-BatchControl $window 'Preview task')
    Assert-ProposedPng
    $panel = Open-OwnedShelf
    $feedback = Wait-BatchControl $panel 'Shelf widget status'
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
    $destination.Clear()
    $destination.Text = $first
    Request-ShelfPreview
    Assert-ProposedPng
    Write-Host 'Verified Agent EN and RU selection, stale input, output collision and separate approval.'
    Invoke-BatchButton 'Convert to PNG'
    $bound = Wait-BatchControl $section 'Batch result plain.webp'
    Assert-BatchPixels 'plain.png' @(245,64,11,255,111,209,88,255) $bound.Text 42 $first
    if ([IO.File]::ReadAllText($collision) -cne $ExpectedStamp) { throw 'Touched unrelated output.' }
    Write-Host 'Shelf to Batch verified. Preview alone wrote nothing. Revocation blocked publication. A fresh selection produced the expected pixels.'
    $panel = Open-OwnedShelf
    # Sending to Batch closes the previous Shelf. Never accept a status
    # from that detached visual tree as evidence for this new transfer.
    $feedback = Wait-BatchControl $panel 'Shelf widget status'
    if ([Windows.Window]::GetWindow($feedback) -ne $panel) { throw 'Wrong Shelf status owner.' }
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

    New-OwnedDownload
    $downloadJournal = "$scratch\ReflexCore\MediaHunter\queue.bin"
    $digest = (Get-FileHash $downloadJournal).Hash
    $queue = Wait-BatchControl $window 'Media Hunter queue'
    $queue.IsExpanded = $true
    $show = Wait-BatchControl $queue 'Add to Shelf: download.webp'
    Invoke-ShelfControl 'Compact'
    $show.RaiseEvent([Windows.RoutedEventArgs]::new([Windows.Controls.Button]::ClickEvent))
    [void](Wait-BatchControl $panel 'Add download to collection')
    if ((Wait-BatchControl $panel 'Pending download').Text -cne 'download.webp') { throw 'Wrong media review.' }
    Invoke-ShelfControl 'Dismiss download'
    Assert-ShelfRows @()
    (Wait-BatchControl $queue 'Add to Shelf: download.webp').RaiseEvent([Windows.RoutedEventArgs]::new([Windows.Controls.Button]::ClickEvent))
    Invoke-ShelfControl 'New collection'
    (Wait-BatchControl $panel 'Collection name').Text = 'Downloads'
    Invoke-ShelfControl 'Create collection'
    Assert-ShelfRows @()
    Invoke-ShelfControl 'Add download to collection'
    Assert-ShelfRows @('download.webp')
    if ($box.SelectedItem -cne 'Downloads' -or !$feedback.Text.StartsWith('Download verified') -or
        (Find-BatchControl $panel 'Pending download')) { throw 'The media offer was not consumed once.' }
    [void](Assert-ShelfPicture @(245,64,11,255,111,209,88,255))
    $box.SelectedItem = 'Empty'
    Assert-ShelfRows @()
    $box.SelectedItem = 'Downloads'
    Assert-ShelfRows @('download.webp')
    $queue.IsExpanded = $false
    if ($digest -cne (Get-FileHash $downloadJournal).Hash -or
        (Get-FileHash "$inputs\download.webp").Hash -cne (Get-FileHash $plain).Hash) { throw 'Media handoff modified the source.' }
    Write-Host 'Shelf download verified. Real queue row, compact offer, dismiss, new collection, explicit confirmation, selected pixels and unchanged publication.'
} finally {
    if ($panel -and $panel.IsVisible) { $panel.Close() }
}
