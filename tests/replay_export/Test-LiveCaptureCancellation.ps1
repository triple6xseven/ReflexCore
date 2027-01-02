# Windows PowerShell 5.1. Opens one no-activation Forms fixture and observes
# only its window. Use an existing local scratch parent and a built Studio
# root containing target/release/reflex-vision-capture.exe.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Assembly,
    [Parameter(Mandatory)][string]$StudioRoot,
    [Parameter(Mandatory)][string]$ScratchParent,
    [switch]$Interactive
)
$ErrorActionPreference = 'Stop'
if (!$Interactive -or ![Environment]::UserInteractive) { throw 'An interactive Windows desktop and -Interactive are required.' }
if ($PSVersionTable.PSEdition -ne 'Desktop' -or $PSVersionTable.PSVersion.Major -ne 5) { throw 'Use Windows PowerShell 5.1.' }
$parent = (Resolve-Path -LiteralPath $ScratchParent).ProviderPath
$base = [IO.Path]::GetFullPath($env:LOCALAPPDATA).TrimEnd('\') + '\'
if (!$parent.StartsWith($base,[StringComparison]::OrdinalIgnoreCase) -or !(Test-Path -LiteralPath $parent -PathType Container)) {
    throw 'Select an existing scratch directory beneath LocalAppData.'
}
for ($item = Get-Item -LiteralPath $parent; $null -ne $item; $item = $item.Parent) {
    if ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'The scratch path contains a reparse point.' }
}
$root = (Resolve-Path -LiteralPath $StudioRoot).ProviderPath
$dll = (Resolve-Path -LiteralPath $Assembly).ProviderPath
$helper = (Resolve-Path -LiteralPath (Join-Path $root 'target/release/reflex-vision-capture.exe')).ProviderPath
$fixtureScripts = Join-Path $PSScriptRoot 'fixtures'
$id = [guid]::NewGuid().ToString('N')
$temp = Join-Path $parent ('wgc-' + $id)
$receipt = Join-Path $parent ('wgc-' + $id + '.json')
if ([IO.Directory]::Exists($temp) -or [IO.File]::Exists($receipt)) { throw 'Run identity already exists.' }
$bin = Join-Path $temp 'bin'
$session = Join-Path $temp 'fixture'
$drive = [IO.DriveInfo]::new([IO.Path]::GetPathRoot($temp))
$metrics = [ordered]@{
    schema = 'reflexcore.replay.live-capture-cancellation.v1'; run = $id
    scheduled = 100; opens = 0; checkpoint_frames = 0; cancelled_during_borrow = 0
    cross_session_rejections = 0; closed_checkpoints = 0; retired_helpers = 0; retired_readers = 0
    accepted_export = $null; accepted_preview = $null
    stop_ms_p50 = $null; stop_ms_p95 = $null; stop_ms_max = $null
    coverage = 'active reader task and actual borrowed WGC pixels; OS pipe syscall phase unmeasured'
    fixture_sha256 = $null; studio_sha256 = (Get-FileHash -LiteralPath $dll).Hash
    capture_sha256 = (Get-FileHash -LiteralPath $helper).Hash; script_sha256 = (Get-FileHash -LiteralPath $PSCommandPath).Hash
    free_before = $drive.AvailableFreeSpace; free_after = $null; scratch_removed = $false
    started_utc = [DateTime]::UtcNow.ToString('o'); elapsed_ms = $null; passed = $false
    failure_stage = $null; failed_cycle = $null; cleanup_error = $null
}
Write-Output "Temporary fixture build and session: $temp. Retire after all owned readers and processes exit. Receipt: $receipt"
$clock = [Diagnostics.Stopwatch]::StartNew()
$raw = [Collections.Generic.List[double]]::new()
$processes = [Collections.Generic.List[Diagnostics.Process]]::new()
$readers = [Collections.Generic.List[Threading.Tasks.Task]]::new()
$keys = [Collections.Generic.HashSet[string]]::new()
$stage = 'build'; $cycle = 0; $checkpoint = $null; $fixture = $null; $failure = $null
$previousSession = $null; $previousFrame = $null
$flags = [Reflection.BindingFlags]'Instance,NonPublic,Public'
$static = [Reflection.BindingFlags]'Static,NonPublic,Public'
function Field($owner,[string]$name) { $owner.GetType().GetField($name,$flags).GetValue($owner) }
function Assert-PlainDirectory([string]$path) {
    if ((Get-Item -LiteralPath $path -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'Unexpected link in scratch.' }
}
function Remove-RunScratch {
    if (!(Test-Path -LiteralPath $temp)) { return }
    if ((Resolve-Path -LiteralPath $temp).ProviderPath -ne (Join-Path $parent ('wgc-' + $id))) { throw 'Scratch identity changed.' }
    Assert-PlainDirectory $temp
    foreach ($entry in @(Get-ChildItem -LiteralPath $temp -Force)) {
        if (!$entry.PSIsContainer -or ($entry.FullName -ne $bin -and $entry.FullName -ne $session)) { throw 'Unknown scratch entry retained.' }
        Assert-PlainDirectory $entry.FullName
        $allowed = if ($entry.FullName -eq $bin) { @('ReplayFormsFixture.exe','ReplayWpfFixture.exe') }
            else { @('ack.txt','truth.tsv','command.txt') }
        foreach ($file in @(Get-ChildItem -LiteralPath $entry.FullName -Force)) {
            if ($file.PSIsContainer -or $file.Name -notin $allowed -or ($file.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
                throw 'Unknown scratch file retained.'
            }
            [IO.File]::Delete($file.FullName)
        }
        [IO.Directory]::Delete($entry.FullName,$false)
    }
    [IO.Directory]::Delete($temp,$false)
}

try {
    [void][IO.Directory]::CreateDirectory($temp)
    & (Join-Path $fixtureScripts 'Build-Fixtures.ps1') -OutputDirectory $bin | Out-Null
    $exe = Join-Path $bin 'ReplayFormsFixture.exe'
    $metrics.fixture_sha256 = (Get-FileHash -LiteralPath $exe).Hash
    $studio = [Reflection.Assembly]::LoadFrom($dll)
    if ($studio.Location -ne $dll) { throw 'Another Studio assembly is already loaded. Use a fresh process.' }
    Add-Type -AssemblyName System.Drawing
    $checkpointType = $studio.GetType('ReflexCore.Studio.ReplayCheckpoint',$true)
    $frameType = $studio.GetType('ReflexCore.Vision.VisionFrameInfo',$true)
    $captureType = $studio.GetType('ReflexCore.Vision.VisionFrameSession',$true)
    $open = $checkpointType.GetMethod('ForExportBaseline',$static)
    $step = $checkpointType.GetMethod('Step',$flags)
    $borrow = $captureType.GetMethod('WithPendingPreview',$flags)
    $current = $captureType.GetMethod('IsCurrentFrame',$flags)
    $now = $frameType.GetMethod('Now100ns',$static)
    $callbackType = $borrow.GetParameters()[1].ParameterType

    $stage = 'launch'
    $launch = [Diagnostics.ProcessStartInfo]::new()
    $launch.FileName = $exe; $launch.WorkingDirectory = $bin
    $launch.Arguments = '--root "' + $session + '" --layout original --effect both --seed 41'
    $launch.UseShellExecute = $false
    $fixture = [Diagnostics.Process]::Start($launch)
    $startup = [Diagnostics.Stopwatch]::StartNew()
    do {
        $fixture.Refresh()
        if ($fixture.HasExited) { throw 'Fixture exited before its window was ready.' }
        if ($fixture.MainWindowHandle -ne [IntPtr]::Zero -and (Test-Path -LiteralPath (Join-Path $session 'ack.txt'))) { break }
        Start-Sleep -Milliseconds 25
    } while ($startup.ElapsedMilliseconds -lt 10000)
    if ($fixture.MainWindowHandle -eq [IntPtr]::Zero) { throw 'No owned fixture window.' }
    $source = $captureType.GetMethod('Bind',$static).Invoke($null,@([int]$fixture.Id,$fixture.MainWindowHandle,'Owned replay fixture'))
    for ($cycle = 1; $cycle -le 100; $cycle++) {
        $stage = 'open'
        $threshold = $now.Invoke($null,@())
        $checkpoint = $open.Invoke($null,@($root.PSObject.BaseObject,$source,[Drawing.RectangleF]::Empty))
        $capture = Field $checkpoint 'session'
        $child = Field $capture 'child'
        $receive = Field $capture 'receive'
        $owned = [Diagnostics.Process]::GetProcessById($child.Id)
        # Keep an independent handle before the session disposes its own
        # Process wrapper. A PID reused later cannot count as this retirement.
        [void]$owned.Handle
        # The module list can be incomplete during process startup. Pin
        # the launch now, then independently check the live image below.
        if ($owned.StartTime -ne $child.StartTime -or $child.StartInfo.FileName -ne $helper -or
            !$keys.Add(('{0}/{1}' -f $owned.Id,$owned.StartTime.ToUniversalTime().Ticks))) {
            $owned.Dispose()
            throw 'Capture helper identity did not match a fresh launch.'
        }
        $processes.Add($owned); $readers.Add($receive); $metrics.opens++
        $stage = 'read'
        $wait = [Diagnostics.Stopwatch]::StartNew()
        $frame = $null
        do {
            $done = $step.Invoke($checkpoint,@())
            if (![object]::ReferenceEquals((Field $checkpoint 'session'),$capture)) { throw 'Collector replaced the tracked helper before cancellation.' }
            $frame = Field $checkpoint 'latest'
            if ($null -ne $frame) { break }
            if ($done -or $receive.IsCompleted -or $owned.HasExited) { throw 'Capture ended without a real checkpoint frame.' }
            Start-Sleep -Milliseconds 10
        } while ($wait.ElapsedMilliseconds -lt 5500)
        if ($null -eq $frame -or $frame.Sequence -le 0 -or $frame.Generation -le 0 -or
            $frame.Captured100ns -le $threshold -or !$current.Invoke($capture,@($frame,[double]650))) {
            throw 'Missing, stale or foreign checkpoint frame.'
        }
        $owned.Refresh()
        if ($owned.MainModule.FileName -ne $helper) { throw 'Unexpected capture helper image.' }
        $metrics.checkpoint_frames++
        if ($null -ne $previousSession) {
            if ($current.Invoke($capture,@($previousFrame,[double]650)) -or
                $current.Invoke($previousSession,@($frame,[double]650))) { throw 'A retired capture frame crossed an attempt boundary.' }
            $metrics.cross_session_rejections++
        }

        $stage = 'cancel'
        $observed = @{ count=0; ms=0.0 }
        # The borrow callback executes synchronously on this PowerShell thread.
        # It validates the actual frame from the helper before stopping the
        # checkpoint while its capture session still lends the pixel buffer.
        $action = {
            param($live,$pixels)
            if ($live.Sequence -lt $frame.Sequence -or $live.Generation -ne $frame.Generation -or
                $live.Captured100ns -le $threshold -or !$current.Invoke($capture,@($live,[double]650)) -or
                $pixels.Length -ne ($live.Stride * $live.Height) -or $receive.IsCompleted -or $owned.HasExited) {
                throw 'Could not observe an active, fresh capture borrow.'
            }
            $stopWatch = [Diagnostics.Stopwatch]::StartNew()
            $checkpoint.Dispose()
            $stopWatch.Stop()
            $observed.ms = $stopWatch.Elapsed.TotalMilliseconds
            $observed.count++
        }
        $callback = [Management.Automation.LanguagePrimitives]::ConvertTo($action,$callbackType)
        $borrowed = $borrow.Invoke($capture,@([long]0,$callback))
        if (!$borrowed -or $observed.count -ne 1) { throw 'No cancellation during an actual frame borrow.' }
        $raw.Add([double]$observed.ms); $metrics.cancelled_during_borrow++
        if ($null -ne (Field $checkpoint 'session') -or !$step.Invoke($checkpoint,@()) -or
            $checkpointType.GetProperty('IsCurrent',$flags).GetValue($checkpoint,$null) -or
            ![object]::ReferenceEquals((Field $checkpoint 'latest'),$frame)) {
            throw 'The stopped checkpoint still accepted observations.'
        }
        $metrics.closed_checkpoints++
        $previousFrame = $frame; $previousSession = $capture
        $checkpoint = $null
        # Immediately open the next collector. Some helper exits can complete
        # before this point. Use the independent handles for the final count.
    }
    $stage = 'fixture_assessor'
    $truth = & (Join-Path $fixtureScripts 'Fixture.ps1') -Root $session -Evaluate
    $metrics.accepted_export = $truth.Export; $metrics.accepted_preview = $truth.Preview
    if ($truth.Export -ne 0 -or $truth.Preview -ne 0 -or $truth.Bytes -ne 'absent') { throw 'Fixture recorded an input or output during observation.' }
    $metrics.passed = $true
}
catch {
    $failure = $_
    $metrics.failure_stage = $stage; $metrics.failed_cycle = $cycle
}
finally {
    if ($null -ne $checkpoint) { $checkpoint.Dispose() }
    foreach ($p in $processes) {
        try {
            if ($p.WaitForExit(3000)) { $metrics.retired_helpers++ }
            else {
                $metrics.cleanup_error = 'capture_retirement_timeout'
                $p.Kill()
                if (!$p.WaitForExit(3000)) { throw 'Owned helper did not exit after cleanup.' }
            }
        } catch { $metrics.cleanup_error = 'capture_cleanup_failed' }
        finally { $p.Dispose() }
    }
    foreach ($worker in $readers) {
        try { if ($worker.Wait(3000)) { $metrics.retired_readers++ } else { $metrics.cleanup_error = 'reader_retirement_timeout' } }
        catch { $metrics.cleanup_error = 'reader_failed' }
    }
    if ($null -ne $fixture) {
        try {
            if (!$fixture.HasExited) {
                & (Join-Path $fixtureScripts 'Fixture.ps1') -Root $session -Sequence 1 -Command 'close' | Out-Null
                if (!$fixture.WaitForExit(5000)) { throw 'Fixture close timed out.' }
            }
        } catch {
            $metrics.cleanup_error = 'fixture_cleanup'
            if (!$fixture.HasExited) { $fixture.Kill(); [void]$fixture.WaitForExit(3000) }
        } finally { $fixture.Dispose() }
    }
    if ($raw.Count) {
        $sorted = @($raw | Sort-Object)
        $metrics.stop_ms_p50 = [Math]::Round($sorted[[int][Math]::Ceiling($sorted.Count * 0.50)-1],3)
        $metrics.stop_ms_p95 = [Math]::Round($sorted[[int][Math]::Ceiling($sorted.Count * 0.95)-1],3)
        $metrics.stop_ms_max = [Math]::Round($sorted[-1],3)
    }
    try { Remove-RunScratch; $metrics.scratch_removed = !(Test-Path -LiteralPath $temp) }
    catch { $metrics.cleanup_error = 'unknown_or_locked_scratch_retained' }
    $metrics.elapsed_ms = $clock.ElapsedMilliseconds; $metrics.free_after = $drive.AvailableFreeSpace
    if ($metrics.cleanup_error -or $metrics.opens -ne 100 -or $metrics.checkpoint_frames -ne 100 -or
        $metrics.cancelled_during_borrow -ne 100 -or $metrics.cross_session_rejections -ne 99 -or
        $metrics.closed_checkpoints -ne 100 -or $metrics.retired_helpers -ne 100 -or $metrics.retired_readers -ne 100) {
        $metrics.passed = $false
    }
    $json = [Text.Encoding]::UTF8.GetBytes(($metrics | ConvertTo-Json -Compress))
    $stream = [IO.File]::Open($receipt,'CreateNew','Write','None')
    try { $stream.Write($json,0,$json.Length) } finally { $stream.Dispose() }
    [pscustomobject]$metrics
}
if ($null -ne $failure) { throw $failure }
if (!$metrics.passed) { throw 'Live capture cancellation qualification failed. See the receipt.' }
