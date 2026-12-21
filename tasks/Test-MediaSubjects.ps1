# Windows PowerShell 5.1 -STA. Studio checks use a protected main build.
# -NativeOnly qualifies the CLI and never loads or opens Studio.
# Optional -Photographs points to the pinned public test dataset, never a personal photo library.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$RuntimeRoot,
    [Parameter(Mandatory)][string]$ModelSource,
    [string]$Photographs,
    [string]$ViewEvidence,
    [string]$ReferenceNative,
    [switch]$NativeOnly,
    [switch]$Uhd
)
$ErrorActionPreference = 'Stop'
if ([Threading.Thread]::CurrentThread.ApartmentState -ne 'STA') { throw 'Start with -STA.' }
. (Join-Path $PSScriptRoot 'MediaViewHelpers.ps1')
$root = (Resolve-Path -LiteralPath $RuntimeRoot).ProviderPath
$studio = Join-Path $root 'ui\bin\Release\net48\ReflexCore.Studio.dll'
if (!(Test-Path -LiteralPath $studio)) { $studio = Join-Path $root 'tools\bin\Release\net48\ReflexCore.Studio.dll' }
$exe = Join-Path $root 'target\release\reflexcore.exe'
$hashes = @(Get-FileHash -LiteralPath $exe)
if (!$NativeOnly) { $hashes += Get-FileHash -LiteralPath $studio }
elseif ($ViewEvidence) { throw 'View evidence requires the Studio fixture.' }
$source = (Resolve-Path -LiteralPath $ModelSource).ProviderPath
$base = Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'ReflexCore\testing'
foreach ($dir in @((Split-Path -Parent $base), $base, $source)) {
    if ((Get-Item -LiteralPath $dir).Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'Redirected test root.' }
}
$scratch = Join-Path $base ('media-subjects-' + [guid]::NewGuid().ToString('N'))
$approved = Join-Path $scratch 'ReflexCore'
$models = Join-Path $approved 'Models\media-clip-multi-v1'
$journal = Join-Path $approved 'MediaHunter\queue.bin'
$cache = Join-Path $approved 'MediaHunter\subject-cache.bin'
$assets = @('vision_model_quantized.onnx','model_quint8_avx2.onnx','model.safetensors','vocab.txt')
$old = @{}
foreach ($key in 'LOCALAPPDATA','APPDATA','TEMP','TMP','REFLEXCORE_COMPANION_DIRECTORY','REFLEXCORE_FILE_INTELLIGENCE_DISABLED','REFLEX_TEST_PHOTOS') {
    $old[$key] = [Environment]::GetEnvironmentVariable($key)
}
$timings = [Collections.Generic.List[object]]::new()
$uhdTimings = [Collections.Generic.List[object]]::new()
$results = [Collections.Generic.List[object]]::new()
$utf8 = [Text.UTF8Encoding]::new($false,$true)
$server = $null
$window = $tabs = $app = $null
$before = (Get-PSDrive C).Free

function Invoke-SubjectWorker([string]$Operation, $Request, [switch]$Cancel, [string]$Native = $exe) {
    $s = [Diagnostics.ProcessStartInfo]::new($Native,"browser $Operation")
    $s.WorkingDirectory = $scratch
    $s.UseShellExecute = $false
    $s.CreateNoWindow = $true
    $s.RedirectStandardInput = $s.RedirectStandardOutput = $s.RedirectStandardError = $true
    $s.StandardOutputEncoding = $utf8
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $proc = [Diagnostics.Process]::Start($s)
    try {
        $line = $proc.StandardOutput.ReadToEndAsync()
        $messages = $proc.StandardError.BaseStream.CopyToAsync([IO.Stream]::Null)
        if ($Request) {
            $bytes = $utf8.GetBytes(($Request | ConvertTo-Json -Depth 6 -Compress) + [Environment]::NewLine)
            $proc.StandardInput.BaseStream.Write($bytes,0,$bytes.Length)
            $proc.StandardInput.BaseStream.Flush()
        }
        if ($Cancel -or $Operation -notin 'media-rank','save-png') { $proc.StandardInput.Close() }
        [long]$peak = [long]$privateBytes = 0
        $largeSave = $Uhd -and $Operation -eq 'save-png' -and $Request.width -eq 3840
        $period = if ($largeSave -or $Operation -eq 'media-thumbnail') { 5 } else { 20 }
        while (!$proc.WaitForExit($period)) {
            if ($clock.Elapsed.TotalSeconds -gt 75) { throw "Timeout for $Operation." }
            $proc.Refresh()
            if (!$proc.HasExited) {
                try {
                    $peak = [Math]::Max($peak,$proc.PeakWorkingSet64)
                    $privateBytes = [Math]::Max($privateBytes,$proc.PrivateMemorySize64)
                } catch [InvalidOperationException] { if (!$proc.HasExited) { throw } }
            }
        }
        $clock.Stop()
        [void]$messages.GetAwaiter().GetResult()
        $body = $line.GetAwaiter().GetResult()
        if ($proc.ExitCode -ne 0 -or $body.Length -gt 131072) {
            throw ('Invalid {0} exit 0x{1:X8}, response length {2}, completed rankings {3}.' -f
                $Operation,$proc.ExitCode,$body.Length,$timings.Count)
        }
        $data = $body | ConvertFrom-Json
        if ($largeSave -or $Operation -eq 'media-thumbnail') {
            $uhdTimings.Add([ordered]@{ action=$Operation; status=$data.status; wall_ms=[Math]::Round($clock.Elapsed.TotalMilliseconds,2);
                process_cpu_ms=$proc.TotalProcessorTime.TotalMilliseconds; peak_ws=$peak; max_sampled_private=$privateBytes;
                sample_interval_ms=$period })
        }
        if ($Operation -eq 'media-rank' -and $data.status -eq 'ok') {
            if ($body.Contains($scratch) -or $body.Contains($Request.include) -or $body.Contains('127.0.0.1') -or
                $data.encoded + $data.reused -ne $data.rows.Count -or
                $data.rows.Count + $data.unavailable.Count -ne $Request.ids.Count) { throw 'Inconsistent or excessive ranking response.' }
            $timings.Add([ordered]@{ encoded=$data.encoded; reused=$data.reused; native_ms=$data.elapsed_ms;
                text_ms=$data.text_ms; wall_ms=[Math]::Round($clock.Elapsed.TotalMilliseconds,2);
                process_cpu_ms=$proc.TotalProcessorTime.TotalMilliseconds; peak_ws=$peak; max_sampled_private=$privateBytes })
        }
        return $data
    } finally {
        if (!$proc.HasExited -and $proc.Path -ieq $Native) { $proc.Kill(); $proc.WaitForExit() }
        $proc.Dispose()
    }
}

function Assert-SubjectScores($Data, $Query) {
    if ($Data.status -cne 'ok' -or $Data.rows.Count -ne $Query.ids.Count -or $Data.unavailable.Count) {
        throw "Scoring failed. $($Data.reason)"
    }
    $seen = @{}
    $last = 1000001
    foreach ($row in $Data.rows) {
        if ($row.id -cnotin $Query.ids -or $seen.ContainsKey($row.id) -or $row.score -gt $last -or
            ($null -ne $row.against) -ne ($null -ne $Query.exclude) -or
            $row.keep -ne ($row.score -ge ($Query.minimum * 1000) -and (!$Query.exclude -or $row.score -gt $row.against))) {
            throw 'Invalid selection, competing score, order or ranking decision.'
        }
        $seen[$row.id] = $true
        $last = $row.score
    }
}

function Invoke-SubjectsView {
    $script:app = [Windows.Application]::new()
    $app.ShutdownMode = 'OnExplicitShutdown'
    $script:priorContext = [Threading.SynchronizationContext]::Current
    [Threading.SynchronizationContext]::SetSynchronizationContext([Windows.Threading.DispatcherSynchronizationContext]::new())
    $script:tabs = [Windows.Forms.TabControl]::new()
    for ($i=0; $i -lt 8; $i++) { [void]$tabs.TabPages.Add([Windows.Forms.TabPage]::new()) }
    $script:window = [ReflexCore.Studio.StudioWindow]::new($tabs, '', [Action[string]]{param($s)}, [Action]{},
        [Func[string]]{'Idle'}, $root, [ReflexCore.Studio.StudioActions]::new(), $false, $false)
    $window.ShowActivated = $window.ShowInTaskbar = $false
    $window.Show()
    Invoke-ViewButton (Wait-MediaControl $window 'Agent')
    $section = Wait-MediaControl $window 'Media Hunter queue'
    $section.IsExpanded = $true
    $section.BringIntoView()
    $filter = Wait-MediaControl $section 'Filter media by filename'
    $filter.Text = 's1.png'
    $area = Wait-MediaControl $section 'Match by subject'
    $area.IsExpanded = $true
    $area.BringIntoView()
    $text = Wait-MediaControl $area 'Find images of'
    $exclude = Wait-MediaControl $area 'Exclude (optional)'
    $remember = Wait-MediaControl $area 'Remember image vectors'
    $status = Wait-MediaControl $area 'Subject match status'
    if ($remember.IsChecked) { throw 'Persistent cache must be explicit.' }
    $text.Text = $fixture.expected[1].words[0]
    $exclude.Text = $fixture.expected[0].words[0]
    $remember.IsChecked = $true
    $match = Wait-MediaControl $area 'Match images'
    # Use the actual Studio header. The test callback for unrelated
    # operator work is inert, and all image receipts are profile-local.
    $headerStop = Wait-MediaControl $window ([string][char]0x25a0 + '  Stop task')
    $beforeStop = (Get-FileHash -LiteralPath $cache).Hash
    Invoke-ViewButton $match
    if ($match.IsEnabled -or !(Find-MediaControl $area 'Cancel matching')) { throw 'No active comparison to stop.' }
    $stopping = [Diagnostics.Stopwatch]::StartNew()
    Invoke-ViewButton $headerStop
    [void](Wait-MediaControl $area 'Match images')
    $stopMs = $stopping.ElapsedMilliseconds
    if ($status.Text -cne 'Matching cancelled.' -or (Find-MediaControl $area 'Subject match: s1.png') -or
        (Get-FileHash -LiteralPath $cache).Hash -cne $beforeStop) { throw 'Global Stop allowed a late result or cache publication.' }
    $clock = [Diagnostics.Stopwatch]::StartNew()
    Invoke-ViewButton $match
    try { $label = Wait-MediaControl $area 'Subject match: s1.png' } catch { throw "Missing subject preview. $($status.Text)" }
    $latency = $clock.ElapsedMilliseconds
    $offer = Wait-MediaControl $area 'Add subject match to Shelf: s1.png'
    if ($label.Text -notmatch 'Exclusion' -or $label.Parent.Children[0].Source.PixelWidth -le 0 -or
        $status.Text -notmatch '1 scored' -or $status.Text -notmatch '1 encoded' -or
        $status.Text -notmatch '0 reused' -or !$offer.IsEnabled) { throw 'Missing cold text and image match or unexpected candidate count.' }
    if ($ViewEvidence) {
        # Render only the owned control tree, with a generated input and no window capture.
        $area.BringIntoView()
        $area.UpdateLayout()
        $width = [int][Math]::Ceiling($area.ActualWidth)
        $height = [int][Math]::Ceiling($area.ActualHeight)
        $art = [Windows.Media.DrawingVisual]::new()
        $drawing = $art.RenderOpen()
        $rect = [Windows.Rect]::new(0,0,$width,$height)
        $drawing.DrawRectangle($window.Background,$null,$rect)
        $drawing.DrawRectangle([Windows.Media.VisualBrush]::new($area),$null,$rect)
        $drawing.Close()
        $bitmap = [Windows.Media.Imaging.RenderTargetBitmap]::new($width,$height,96,96,[Windows.Media.PixelFormats]::Pbgra32)
        $bitmap.Render($art)
        $png = [Windows.Media.Imaging.PngBitmapEncoder]::new()
        $png.Frames.Add([Windows.Media.Imaging.BitmapFrame]::Create($bitmap))
        $file = [IO.File]::Open($ViewEvidence,'CreateNew','Write','None')
        try { $png.Save($file) } finally { $file.Dispose() }
    }
    Invoke-ViewButton $offer
    $shelves = @($window.OwnedWindows | Where-Object Title -ceq 'Reflex Shelf')
    if ($shelves.Count -ne 1) { throw 'Expected an owned Shelf.' }
    $shelf = $shelves[0]
    if ((Wait-MediaControl $shelf 'Pending download').Text -cne 's1.png') { throw 'Incorrect offered receipt.' }
    (Wait-MediaControl $shelf 'Collection name').Text = 'Reviewed matches'
    Invoke-ViewButton (Wait-MediaControl $shelf 'Create collection')
    $accept = Wait-MediaControl $shelf 'Add download to collection'
    if ((Wait-MediaControl $shelf 'Shelf files').Items.Count) { throw 'A score added a file before approval.' }
    Invoke-ViewButton $accept
    [void](Wait-MediaControl $shelf 'Refresh Shelf')
    $entries = (Wait-MediaControl $shelf 'Shelf files').Items
    if ($entries.Count -ne 1 -or ![Windows.Automation.AutomationProperties]::GetName($entries[0]).StartsWith('s1.png ') -or
        !(Wait-MediaControl $shelf 'Shelf widget status').Text.StartsWith('Download verified')) { throw 'Shelf did not verify the selected image.' }
    Invoke-ViewButton (Wait-MediaControl $shelf 'Preview image')
    $bitmap = (Wait-MediaControl $shelf 'Selected image preview').Source
    $expectedPreview = if ($Uhd) { '224x126' } else { '160x160' }
    if (!$bitmap.IsFrozen -or "$($bitmap.PixelWidth)x$($bitmap.PixelHeight)" -cne $expectedPreview) { throw 'Wrong independently decoded Shelf preview.' }
    $shelf.Close()
    $warmMs = $null
    if ($ReferenceNative) {
        # The same request should reuse the text encoder result but still
        # recheck the selected file on every invocation, even on a cache hit.
        $clock.Restart()
        Invoke-ViewButton $match
        [void](Wait-MediaControl $area 'Subject match: s1.png')
        $warmMs = $clock.ElapsedMilliseconds
        if ($status.Text -notmatch 'Model and query reused' -or $status.Text -notmatch '1 reused') {
            throw "No warm refinement. $($status.Text)"
        }
        $original = Join-Path $scratch 's1.png'
        $other = Join-Path $scratch 'original-s1.png'
        [IO.File]::Move($original,$other)
        try {
            [IO.File]::Copy($other,$original,$false)
            Invoke-ViewButton $match
            [void](Wait-MediaControl $area 'Match images')
            if ($status.Text -notmatch '1 unavailable' -or (Find-MediaControl $area 'Subject match: s1.png') -or
                $status.Text -notmatch 'Model and query reused') { throw 'Warm request trusted a replacement.' }
        } finally {
            if ((Test-Path -LiteralPath $original) -and (Get-FileHash $original).Hash -ieq $fixture.expected[1].sha256) {
                Remove-Item -LiteralPath $original
            }
            [IO.File]::Move($other,$original)
        }
        Invoke-ViewButton $match
        [void](Wait-MediaControl $area 'Subject match: s1.png')
    }
    $filter.Text = 's2.png'
    if ((Find-MediaControl $area 'Subject match: s1.png') -or $status.Text -notmatch 'selection changed') {
        throw 'A completed match survived a different selection.'
    }
    # A Russian query under Strict misses the car. A tree is close to
    # the positive text but scores higher for the excluded subject.
    $minimum = Wait-MediaControl $area 'Minimum similarity'
    $minimum.SelectedIndex = 2
    $filter.Text = 's'
    $text.Text = $fixture.expected[0].words[1]
    $exclude.Text = $fixture.expected[2].words[1]
    Invoke-ViewButton $match
    $review = Wait-MediaControl $area 'Show closest'
    if ($status.Text -notmatch '0 matches' -or $status.Text -notmatch '12 scored' -or
        (Find-MediaControl $area 'Subject suggestion: s0.png') -or (Find-MediaControl $area 'Subject match: s0.png')) {
        throw 'A suggestion appeared as a match or before review.'
    }
    $unload = Find-MediaControl $area 'Unload model'
    if ($ReferenceNative -and (!$unload -or $status.Text -notmatch 'Model reused')) {
        throw 'Edited description did not reuse the model independently of text.'
    }
    if ($unload) {
        Invoke-ViewButton $unload
        $review = Wait-MediaControl $area 'Show closest'
        if ((Find-MediaControl $area 'Unload model') -or $status.Text -notmatch 'Model unloaded') {
            throw 'No explicit unload confirmation.'
        }
    }
    # Block the isolated vocabulary for reading while reviewing. The
    # saved ranking must suffice. Each preview still requires fresh bytes.
    $pin = [IO.File]::Open((Join-Path $models 'vocab.txt'),'Open','Read','None')
    try {
        $reviewClock = [Diagnostics.Stopwatch]::StartNew()
        Invoke-ViewButton $review
        $candidate = Wait-MediaControl $area 'Subject suggestion: s0.png'
        $reviewMs = $reviewClock.ElapsedMilliseconds
    } finally { $pin.Dispose() }
    $suggestions = $candidate.Parent.Parent.Children
    if ($suggestions.Count -ne 3 -or $suggestions[0] -ne $candidate.Parent -or
        $status.Text -notmatch '0 matches' -or $candidate.Text -notmatch 'Below 0\.30' -or
        (Find-MediaControl $area 'Subject match: s0.png') -or (Find-MediaControl $area 'Subject suggestion: s2.png') -or
        (Find-MediaControl $area 'Show closest') -or !(Find-MediaControl $area 'Add suggestion to Shelf: s0.png')) {
        throw 'Review dropped the threshold label, ordering, count or exclusion.'
    }
    $text.Text = $fixture.expected[1].words[0]
    if ((Find-MediaControl $area 'Subject suggestion: s0.png') -or (Find-MediaControl $area 'Show closest')) {
        throw 'Edited text retained a prior suggestion.'
    }
    $filter.Text = 's0.png'
    $exclude.Text = $fixture.expected[0].words[0]
    Invoke-ViewButton $match
    [void](Wait-MediaControl $area 'Match images')
    if ($status.Text -notmatch '0 matches' -or (Find-MediaControl $area 'Show closest')) {
        throw 'An excluded file became available for review.'
    }
    $minimum.SelectedIndex = 1
    $filter.Text = ''
    Invoke-ViewButton $match
    Invoke-ViewButton (Wait-MediaControl $area 'Cancel matching')
    [void](Wait-MediaControl $area 'Match images')
    if ($status.Text -cne 'Matching cancelled.') { throw "Cancellation unconfirmed. $($status.Text)" }
    Invoke-ViewButton $match
    $filter.Text = 's0.png'
    [void](Wait-MediaControl $area 'Match images')
    if ($status.Text -notmatch 'selection changed' -or (Find-MediaControl $area 'Subject match: s1.png')) {
        throw 'Stale in-flight selection accepted.'
    }
    Invoke-ViewButton (Wait-MediaControl $area 'Clear saved vectors')
    [void](Wait-MediaControl $area 'Match images')
    if ($remember.IsChecked -or $status.Text -notmatch 'No saved vectors remain') { throw 'Cache clearing unconfirmed.' }
    [ordered]@{ preview=$true; cold_pair=$true; shelf_offer=$true; shelf_verified=$true; stale_view_refused=$true; stale_inflight_refused=$true;
        unloaded=[bool]$unload; warm_preview_ms=$warmMs; warm_replacement_refused=[bool]$ReferenceNative;
        manual_review=$true; exclusion_preserved=$true; review_no_model=$true; review_ms=$reviewMs; review_cleared_on_edit=$true;
        cancelled=$true; global_stop_ms=$stopMs; cleared=$true; input_to_preview_ms=$latency; shelf_size=$expectedPreview }
}

Write-Host "Owned subject profile: $scratch"
[void](New-Item -ItemType Directory -Path $scratch)
try {
    $env:LOCALAPPDATA = $env:APPDATA = $env:TEMP = $env:TMP = $scratch
    $env:REFLEXCORE_COMPANION_DIRECTORY = Join-Path $scratch 'companion3d'
    $env:REFLEXCORE_FILE_INTELLIGENCE_DISABLED = '1'
    $env:REFLEX_TEST_PHOTOS = $Photographs
    $node = (Get-Command node.exe -CommandType Application | Select-Object -First 1).Source
    $start = [Diagnostics.ProcessStartInfo]::new($node, ('"' + (Join-Path $PSScriptRoot 'Test-MediaSubjects.mjs') + '"'))
    if ($Uhd) { $start.Arguments += ' --uhd' }
    $start.UseShellExecute = $false
    $start.CreateNoWindow = $true
    $start.WorkingDirectory = $scratch
    $start.RedirectStandardInput = $start.RedirectStandardOutput = $true
    $start.StandardOutputEncoding = $utf8
    $server = [Diagnostics.Process]::Start($start)
    $ready = $server.StandardOutput.ReadLineAsync()
    if (!$ready.Wait(12000)) { throw 'Owned source did not start.' }
    $fixture = $ready.Result | ConvertFrom-Json
    if ($fixture.port -lt 1024 -or $fixture.port -gt 65535 -or $fixture.expected.Count -notin 13,21) { throw 'Invalid source.' }
    foreach ($example in $fixture.expected) {
        if ($example.name -cnotmatch '^(s[0-9]{1,2}|p[0-7]|copy)\.(png|jpg)$') { throw 'Unexpected example.' }
        $dest = Join-Path $scratch $example.name
        $data = @{url="http://127.0.0.1:$($fixture.port)/$($example.name)";output=$dest;width=$example.width;height=$example.height}
        $reply = Invoke-SubjectWorker 'save-png' $data
        if ($reply.status -cne 'verified' -or $reply.sha256 -cne $example.sha256 -or
            (Get-FileHash -LiteralPath $dest).Hash -ine $example.sha256) { throw "Original $($example.name) failed verification. $($reply.reason)" }
    }
    $queue = Invoke-SubjectWorker 'media-status'
    $imageBytes = (Get-Item -LiteralPath (Join-Path $scratch 's1.png')).Length
    $journalBefore = (Get-FileHash -LiteralPath $journal).Hash
    $byName = @{}
    foreach ($job in $queue.jobs) {
        if ($job.status -cne 'verified' -or $byName.ContainsKey($job.name)) { throw 'Queue receipt not unique.' }
        $byName[$job.name] = $job.id
        if ($Uhd -and $job.name -ceq 's1.png') {
            if ($job.width -ne 3840 -or $job.height -ne 2160) { throw 'The verified queue lost the full resolution.' }
            $preview = Invoke-SubjectWorker 'media-thumbnail' @{id=$job.id;name=$job.name;bytes=$job.bytes;width=3840;height=2160}
            if ($preview.status -cne 'preview' -or $preview.id -cne $job.id -or $preview.width -ne 96 -or $preview.height -ne 54 -or
                $preview.source_width -ne 3840 -or $preview.source_height -ne 2160 -or
                [Convert]::FromBase64String($preview.pbgra).Length -ne 96*54*4) { throw 'Wrong queue preview or receipt.' }
        }
    }
    if ($Uhd -and $uhdTimings.Count -ne 3) { throw 'Missing 4K readback.' }
    $drawingIds = @($fixture.expected[0..12] | ForEach-Object { $byName[$_.name] })
    $query = @{ids=$drawingIds; include=$fixture.expected[1].words[0]; exclude=$null; minimum=270; remember=$true}
    $missing = Invoke-SubjectWorker 'media-rank' $query
    if ($missing.status -cne 'failed' -or $missing.reason -notmatch 'image model') { throw 'Unexpected success without the model.' }
    [void](New-Item -ItemType Directory -Path $models)
    $sourceHashes = @{}
    foreach ($name in $assets) {
        $path = Join-Path $source $name
        if (!(Test-Path -LiteralPath $path)) {
            $part = if ($name -eq $assets[0]) { 'b32' } else { 'mult' }
            $path = Join-Path (Join-Path $source $part) $name
        }
        $sourceHashes[$path] = (Get-FileHash -LiteralPath $path).Hash
        $link = Join-Path $models $name
        if ($name -ceq 'vocab.txt') {
            # Same length, deliberately wrong digest. Never open a hard link for writing.
            $bytes = [byte[]]::new((Get-Item -LiteralPath $path).Length)
            [IO.File]::WriteAllBytes($link,$bytes)
            $bad = Invoke-SubjectWorker 'media-rank' $query
            if ($bad.status -cne 'failed' -or $bad.reason -notmatch 'image model') { throw 'Model identity not verified.' }
            Remove-Item -LiteralPath $link
            # Only the small owned copy will be locked during suggestion review.
            [IO.File]::Copy($path,$link,$false)
            continue
        }
        [void](New-Item -ItemType HardLink -Path $link -Target $path)
    }
    $cancel = Invoke-SubjectWorker 'media-rank' $query -Cancel
    if ($cancel.status -cne 'failed' -or $cancel.reason -notmatch 'cancel' -or (Test-Path -LiteralPath $cache)) {
        throw 'Owner EOF did not stop comparison before cache publication.'
    }
    $first = Invoke-SubjectWorker 'media-rank' $query
    Assert-SubjectScores $first $query
    if (!$first.remembered -or $first.encoded -ne 12 -or $first.reused -ne 1 -or
        $first.rows[0].id -cne $drawingIds[1] -or $first.rows[1].id -cne $drawingIds[12] -or
        !$first.rows[0].keep -or $first.rows[0].score -ne $first.rows[1].score) {
        throw 'Unexpected first match, duplicate order or cache contents.'
    }
    $positive = @{}
    foreach ($row in $first.rows) { $positive[$row.id] = $row.score }
    $query.include = $fixture.expected[0].words[0]
    $second = Invoke-SubjectWorker 'media-rank' $query
    Assert-SubjectScores $second $query
    $negative = @{}
    foreach ($row in $second.rows) { $negative[$row.id] = $row.score }
    $query.include = $fixture.expected[1].words[0]
    $query.exclude = $fixture.expected[0].words[0]
    $query.minimum = 200
    $third = Invoke-SubjectWorker 'media-rank' $query
    Assert-SubjectScores $third $query
    $competing = 0
    foreach ($row in $third.rows) {
        if ([Math]::Abs($row.score - $positive[$row.id]) -gt 50 -or [Math]::Abs($row.against - $negative[$row.id]) -gt 50) {
            throw 'Separate queries disagree with the paired scores.'
        }
        if ($row.score -ge 200000 -and !$row.keep) { $competing++ }
    }
    if (!$competing -or $third.encoded -or $third.reused -ne 13) { throw 'No witnessed exclusion or cache reuse.' }
    $session = $null
    $photoSessions = [Collections.Generic.List[object]]::new()
    if ($ReferenceNative) {
        . (Join-Path $PSScriptRoot 'Measure-MediaRankSession.ps1')
        $session = Compare-SubjectRequests $ReferenceNative
    }
    $copy = Join-Path $scratch 'copy.png'
    $held = Join-Path $scratch 'held.png'
    [IO.File]::Move($copy,$held)
    try {
        [IO.File]::Copy($held,$copy,$false)
        $stale = Invoke-SubjectWorker 'media-rank' $query
        if ($stale.status -cne 'ok' -or $stale.unavailable.Count -ne 1 -or
            $stale.unavailable[0] -cne $byName['copy.png'] -or $stale.rows.Count -ne 12) { throw 'Cache trusted a replacement.' }
    } finally {
        if ((Test-Path -LiteralPath $copy) -and (Get-FileHash $copy).Hash -ieq $fixture.expected[12].sha256) {
            Remove-Item -LiteralPath $copy
        }
        [IO.File]::Move($held,$copy)
    }
    $cacheBytes = (Get-Item -LiteralPath $cache).Length
    if ($Photographs) {
        $photos = @($fixture.expected | Where-Object name -like 'p*')
        if ($photos.Count -ne 8) { throw 'Missing held-out set.' }
        $query.ids = @($photos | ForEach-Object { $byName[$_.name] })
        $query.minimum = 270
        $query.exclude = $null
        if ($ReferenceNative) { $query.remember = $false }
        $trials = [Collections.Generic.List[object]]::new()
        foreach ($lang in 0..3) {
            foreach ($example in $photos) {
                $query.include = $example.words[$lang]
                $reference = if ($ReferenceNative) { $ReferenceNative } else { $exe }
                $run = Invoke-SubjectWorker 'media-rank' $query -Native $reference
                if ($ReferenceNative) {
                    $trials.Add(@{request=$query.Clone(); expected=$run; baseline=$timings[$timings.Count-1]; hit=$false})
                    if ($trials.Count -eq 16) {
                        $photoSessions.Add((Measure-SubjectSession $ReferenceNative $trials.ToArray()))
                        $trials.Clear()
                    }
                }
                Assert-SubjectScores $run $query
                $expected = $byName[$example.name]
                $answers = @($run.rows | Where-Object keep)
                $results.Add([ordered]@{
                    language=@('en','ru','uk','pl')[$lang]; sample=$example.name;
                    top1=$run.rows[0].id -ceq $expected; top3=$expected -cin $run.rows[0..2].id;
                    retained=$expected -cin $answers.id; kept=$answers.Count;
                    scores=@($query.ids | ForEach-Object { $key=$_; ($run.rows | Where-Object id -CEQ $key).score })
                })
            }
        }
    }

    # Force Studio through both model loads in one worker, even after CLI ranking warmed the cache.
    $cleared = Invoke-SubjectWorker 'media-forget-vectors'
    if ($cleared.status -cne 'cleared') { throw 'Could not prepare an uncached Studio match.' }
    $view = if (!$NativeOnly) {
        Add-Type -AssemblyName WindowsBase,PresentationCore,PresentationFramework,System.Xaml,System.Windows.Forms,WindowsFormsIntegration
        [void][Reflection.Assembly]::LoadFrom($studio)
        Invoke-SubjectsView
    }
    $query.ids = @($drawingIds[0])
    $query.include = $fixture.expected[0].words[0]
    $query.exclude = $null
    $query.remember = $true
    $probe = Invoke-SubjectWorker 'media-rank' $query
    Assert-SubjectScores $probe $query
    if ($probe.encoded -ne 1 -or $probe.reused) { throw 'An embedding survived cache clearing.' }
    $server.StandardInput.Close()
    if (!$server.WaitForExit(5000) -or $server.ExitCode -ne 0) { throw 'Source did not close.' }
    $received = ($server.StandardOutput.ReadLine() | ConvertFrom-Json).requests
    if (($received -join ',') -cne ($fixture.expected.name -join ',') -or
        (Get-FileHash -LiteralPath $journal).Hash -cne $journalBefore) { throw 'Unexpected HTTP request or queue change.' }
    foreach ($sample in $fixture.expected) {
        if ((Get-FileHash -LiteralPath (Join-Path $scratch $sample.name)).Hash -ine $sample.sha256) { throw 'Source changed.' }
    }
    foreach ($path in $sourceHashes.Keys) {
        if ((Get-FileHash -LiteralPath $path).Hash -cne $sourceHashes[$path]) { throw 'Model asset changed.' }
    }
    foreach ($artifact in $hashes) {
        if ((Get-FileHash -LiteralPath $artifact.Path).Hash -cne $artifact.Hash) { throw 'Build changed.' }
    }
} finally {
    if ($server) {
        if (!$server.HasExited -and $server.Path -ieq $node) { $server.Kill(); $server.WaitForExit() }
        $server.Dispose()
    }
    if ($window) { $window.Close() }
    if ($tabs) { $tabs.Dispose() }
    if ($app) { $app.Shutdown(); [Threading.SynchronizationContext]::SetSynchronizationContext($priorContext) }
    foreach ($key in $old.Keys) { [Environment]::SetEnvironmentVariable($key,$old[$key]) }
    if ((Resolve-Path -LiteralPath $scratch).ProviderPath -cne $scratch -or (Split-Path -Parent $scratch) -cne $base -or
        (Split-Path -Leaf $scratch) -cnotmatch '^media-subjects-[0-9a-f]{32}$' -or
        ((Get-Item -LiteralPath $scratch -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) -or
        (Get-ChildItem -LiteralPath $scratch -Force -Recurse -Attributes ReparsePoint)) {
        throw 'Refusing to clean a redirected profile.'
    }
    Remove-Item -LiteralPath $scratch -Recurse -Force
}
[ordered]@{
    path=$scratch; status='passed'; studio=if (!$NativeOnly) { $hashes[1].Hash }; native=$hashes[0].Hash;
    session=$session; photo_sessions=$photoSessions.ToArray(); worker_samples=$timings.ToArray(); photo_results=$results.ToArray(); view=$view;
    uhd=$Uhd.IsPresent; image_sha256=$fixture.expected[1].sha256; image_bytes=$imageBytes;
    uhd_samples=$uhdTimings.ToArray();
    verified=$received.Count; cache_bytes=$cacheBytes; competing_exclusions=$competing;
    model_mismatch_refused=$true; owner_eof_cancelled=$true; queue_unchanged=$true; files_unchanged=$true;
    extra_requests=0; cached_replacement_refused=$true; cache_reset_confirmed=$true;
    scratch_removed=!(Test-Path -LiteralPath $scratch); free_before=$before; free_after=(Get-PSDrive C).Free
} | ConvertTo-Json -Depth 9
