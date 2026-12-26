using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;

namespace ReflexCore.Studio;

internal enum OperationalEvent
{
    StudioStarted,
    TrayQueueDelayed,
    TrayActivityDelayed,
    TrayShutdownDelayed,
    TrayStatusRetried,
    TrayRecovered,
    ChromeConnecting,
    ChromeRegistered,
    ChromeRepair,
    ChromeRemoved,
    ChromeDisconnected,
    ChromeWaiting,
    ChromeVerified,
    ChromeImage,
    ChromeCancelled,
    ChromeSetupFailed,
    ChromeFailed,
    MediaSave,
    MediaSaved,
    MediaDuplicate,
    MediaQueued,
    MediaRule,
    MediaFailed,
    MediaPriority,
    MediaCancelling,
    MediaCancelled,
    MediaChanged,
    MediaRecovery,
    MediaPaused,
    MediaResumed,
    MediaStopped,
    MediaDisabled,
    BatchPreviewing,
    BatchPreviewed,
    BatchConverting,
    BatchVerified,
    BatchFailed,
    BatchStopped,
    ShelfSaved,
    ShelfChecked,
    ShelfForgotten,
    ShelfUnavailable,
    ShelfInventoryChanged,
    ShelfItemVerified,
    ShelfBatchAdded,
    ShelfPreviewShown,
    ShelfDownloadAdded,
    ShelfIndexedAdded,
    ShelfInventoryFailed,
    DeltaSaved,
    DeltaCompared,
    DeltaForgotten,
    DeltaFailed,
    LobbyStarting,
    LobbyReady,
    LobbyStopRequested,
    LobbyStopped,
    LobbyLaunchFailed,
    LobbyWorkerFailed,
    LobbyFilesystemMountAssertion,
    LobbyWorkerLost,
    LobbyHeartbeatLost,
    LobbyLanUnavailable,
    LobbyLanPortsBusy,
    LobbyLanPortsUnknown,
    VisionStarting,
    VisionFirstFrame,
    VisionDetached,
    VisionStopped,
    VisionGlobalStop,
    VisionLaunchFailed,
    VisionSourceLost,
    VisionProtocolError,
    VisionUnsupported,
    VisionAccessDenied,
    VisionUnresponsive,
    MediaSubjects,
    MediaVectorsCleared,
    MediaFiltersApplied,
    MediaMatchCancelled,
    MediaExitUnknown,
    FieldRequested,
    FieldProposed,
    FieldHighlighted,
    FieldWithheld,
    FieldWithdrawn,
    GameXRequested,
    GameXPlanned,
    GameXFinished,
    GameXStopped,
    GameXWithheld,
    GameXRanked,
    GameXStudied,
    GameXStudyUnavailable,
    GameXFinalUnavailable,
    GameXObservationInterrupted,
    ReplayRecording,
    ReplaySaved,
    ReplayPlaying,
    ReplayDispatched,
    ReplayStopped,
    ReplayWorked,
    ReplayMissed
}

internal sealed class OperationalLog
{
    const int Capacity = 512;
    readonly Queue<LogEntry> retained = new();
    internal bool Enabled { get; set; }
    internal long Version { get; private set; }
    internal long Dropped { get; private set; }
    internal LogEntry[] Snapshot() => retained.ToArray();

    // Only the latest 32 entries after the opt-in watermark are needed by
    // the passive activity reader. Keep the existing queue/record/full
    // snapshot paths; bound the temporary tail to the public event limit.
    internal LogEntry[] SnapshotRecentAfter(long after)
    {
        const int limit = 32;
        // Versions increase once per admitted event; when the retained
        // range is positive and non-wrapping, a current watermark cannot
        // match any entry. Otherwise keep the exact predicate below.
        if (retained.Count == 0 || (Version >= retained.Count && after >= Version))
            return Array.Empty<LogEntry>();
        // For a large queue and only a handful of newly eligible events,
        // the framework's bulk queue copy was faster than walking all
        // entries. Use its exact suffix in this narrow, monotone case.
        if (retained.Count >= 128 && Version >= retained.Count && after >= Version - 4)
        {
            int recentCount = (int)(Version - after);
            var snapshot = retained.ToArray();
            int start = snapshot.Length - recentCount;
            bool eligible = true;
            // Do not infer consent from counter arithmetic: a failed Record
            // could leave a skipped ID. Check each actual suffix entry.
            for (int i = start; i < snapshot.Length; i++)
                if (snapshot[i].Id <= after) { eligible = false; break; }
            if (eligible)
            {
                var recent = new LogEntry[recentCount];
                Array.Copy(snapshot, start, recent, 0, recentCount);
                return recent;
            }
        }
        LogEntry[] tail = null;
        int next = 0, count = 0;
        foreach (var entry in retained)
        {
            if (entry.Id <= after) continue;
            tail ??= new LogEntry[Math.Min(limit, retained.Count)];
            tail[next++] = entry;
            if (next == tail.Length) next = 0;
            if (count < tail.Length) count++;
        }
        if (tail == null) return Array.Empty<LogEntry>();
        if (count < tail.Length)
        {
            Array.Resize(ref tail, count);
            return tail;
        }
        if (next == 0) return tail;
        // Restore chronological order if the bounded tail wrapped.
        var entries = new LogEntry[count];
        Array.Copy(tail, next, entries, 0, count - next);
        Array.Copy(tail, 0, entries, count - next, next);
        return entries;
    }

    // Producers provide typed events. Raw worker text, commands, exception
    // messages, and user values are never accepted by this sink.
    internal void Record(OperationalEvent evt, Guid? session = null, long? durationMs = null)
    {
        if (!Enabled) return;
        var (severity, component, message) = evt switch
        {
            OperationalEvent.StudioStarted => ("INFO", "Studio", "Studio started."),
            OperationalEvent.TrayQueueDelayed => ("WARN", "Tray", "A queue check failed. Review Queue & History for task results."),
            OperationalEvent.TrayActivityDelayed => ("WARN", "Tray", "Tray activity or notification display was interrupted."),
            OperationalEvent.TrayShutdownDelayed => ("WARN", "Tray", "The tray could not confirm Studio shutdown."),
            OperationalEvent.TrayStatusRetried => ("INFO", "Tray", "Tray status was published after a delay."),
            OperationalEvent.TrayRecovered => ("INFO", "Tray", "Tray checks resumed."),
            OperationalEvent.ChromeConnecting => ("INFO", "Chrome", "Registering the current-user link and waiting for profile approval."),
            OperationalEvent.ChromeRegistered => ("INFO", "Chrome", "Verified the native host registration. Profile approval is still required."),
            OperationalEvent.ChromeRepair => ("INFO", "Chrome", "Checked and registered the local Chrome link."),
            OperationalEvent.ChromeRemoved => ("INFO", "Chrome", "Removed the current Chrome link."),
            OperationalEvent.ChromeDisconnected => ("INFO", "Chrome", "Forgot the local profile pairing."),
            OperationalEvent.ChromeWaiting => ("INFO", "Chrome", "Waiting for an approved browser observation."),
            OperationalEvent.ChromeVerified => ("INFO", "Chrome", "Verified a signed Chrome window summary."),
            OperationalEvent.ChromeImage => ("INFO", "Chrome", "Verified the signed selection. A download still needs approval."),
            OperationalEvent.ChromeCancelled => ("INFO", "Chrome", "Browser check cancelled or expired."),
            OperationalEvent.ChromeSetupFailed => ("WARN", "Chrome", "Host setup did not verify. Check Extension setup and repair."),
            OperationalEvent.ChromeFailed => ("WARN", "Chrome", "The browser operation was not confirmed. Check the profile and pairing."),
            OperationalEvent.MediaSave => ("INFO", "Media Hunter", "Saving and verifying a reviewed image."),
            OperationalEvent.MediaDuplicate => ("INFO", "Media Hunter", "Verified an identical existing image. Nothing replaced."),
            OperationalEvent.MediaSaved => ("INFO", "Media Hunter", "Verified the saved image."),
            OperationalEvent.MediaQueued => ("INFO", "Media Hunter", "Received approval for a queued image."),
            OperationalEvent.MediaRule => ("INFO", "Media Hunter", "Registered a bounded rule. Waiting for page approval."),
            OperationalEvent.MediaFiltersApplied => ("INFO", "Media Hunter", "Updated filters and rechecked waiting automatic images."),
            OperationalEvent.MediaSubjects => ("INFO", "Media Hunter", "Compared selected image receipts with a local model."),
            OperationalEvent.MediaMatchCancelled => ("INFO", "Media Hunter", "Image matching stopped. No result was shown."),
            OperationalEvent.MediaExitUnknown => ("WARN", "Media Hunter", "Image worker exit unconfirmed. No result was shown."),
            OperationalEvent.MediaVectorsCleared => ("INFO", "Media Hunter", "Verified that the local image vector cache is empty."),
            OperationalEvent.MediaFailed => ("WARN", "Media Hunter", "Media operation unconfirmed. Check the queue before retrying."),
            OperationalEvent.MediaPriority => ("INFO", "Media Hunter", "Updated a waiting download priority."),
            OperationalEvent.MediaCancelling => ("INFO", "Media Hunter", "Requested cancellation of one active download."),
            OperationalEvent.MediaCancelled => ("INFO", "Media Hunter", "Cancelled one waiting download before it started."),
            OperationalEvent.MediaChanged => ("INFO", "Media Hunter", "Observed a change in the download queue."),
            OperationalEvent.MediaRecovery => ("INFO", "Media Hunter", "Checked interrupted publications. Inspect individual receipts."),
            OperationalEvent.MediaPaused => ("INFO", "Media Hunter", "Pending downloads paused."),
            OperationalEvent.MediaResumed => ("INFO", "Media Hunter", "Approved pending downloads can resume."),
            OperationalEvent.MediaStopped => ("INFO", "Media Hunter", "Stop requested. Check final download receipts."),
            OperationalEvent.MediaDisabled => ("INFO", "Media Hunter", "Automatic collection disabled."),
            OperationalEvent.BatchPreviewing => ("INFO", "Batch", "Checking the selected WebP files and destination."),
            OperationalEvent.BatchPreviewed => ("INFO", "Batch", "Preview ready. Review the proposed PNG files before converting."),
            OperationalEvent.BatchConverting => ("INFO", "Batch", "Converting the approved files and checking each PNG."),
            OperationalEvent.BatchVerified => ("INFO", "Batch", "All published PNG files passed independent readback."),
            OperationalEvent.BatchFailed => ("WARN", "Batch", "Some items did not pass. Review the Batch results before retrying."),
            OperationalEvent.BatchStopped => ("INFO", "Batch", "Stopped processing the list. Review any published files in Batch."),
            OperationalEvent.ShelfSaved => ("INFO", "Shelf", "Saved references to verified Batch results."),
            OperationalEvent.ShelfChecked => ("INFO", "Shelf", "Finished checking the saved references. Review individual results in Batch."),
            OperationalEvent.ShelfForgotten => ("INFO", "Shelf", "Removed saved references. Original files remain in place."),
            OperationalEvent.ShelfUnavailable => ("WARN", "Shelf", "Could not confirm all references. Check the Shelf status in Batch."),
            OperationalEvent.ShelfInventoryChanged => ("INFO", "Shelf", "Saved a change to the local collection inventory."),
            OperationalEvent.ShelfItemVerified => ("INFO", "Shelf", "Verified the selected file against its saved identity and digest."),
            OperationalEvent.ShelfBatchAdded => ("INFO", "Shelf", "Added a checked Shelf item to Batch for review."),
            OperationalEvent.ShelfPreviewShown => ("INFO", "Shelf", "Displayed a verified local image preview."),
            OperationalEvent.ShelfDownloadAdded => ("INFO", "Shelf", "Rechecked a Media Hunter download and added its reference."),
            OperationalEvent.ShelfIndexedAdded => ("INFO", "Shelf", "Rechecked an indexed selection and added its file reference."),
            OperationalEvent.ShelfInventoryFailed => ("WARN", "Shelf", "Could not confirm the Shelf operation. Refresh before retrying."),
            OperationalEvent.DeltaSaved => ("INFO", "Delta", "Saved the selected committed metadata checkpoint."),
            OperationalEvent.DeltaCompared => ("INFO", "Delta", "Compared the saved checkpoint with a later observation."),
            OperationalEvent.DeltaForgotten => ("INFO", "Delta", "Removed checkpoint metadata from the index."),
            OperationalEvent.DeltaFailed => ("WARN", "Delta", "Comparison or checkpoint unavailable. Check the selected scope and generation."),
            OperationalEvent.LobbyStarting => ("INFO", "CS 1.6", "Starting the owned local lobby."),
            OperationalEvent.LobbyReady => ("INFO", "CS 1.6", "The owned local lobby reported ready."),
            OperationalEvent.LobbyStopRequested => ("INFO", "CS 1.6", "Stop requested for the owned local lobby."),
            OperationalEvent.LobbyStopped => ("INFO", "CS 1.6", "The owned local lobby reported stopped."),
            OperationalEvent.LobbyLaunchFailed => ("ERROR", "CS 1.6", "Studio could not launch the local lobby worker."),
            OperationalEvent.LobbyWorkerFailed => ("ERROR", "CS 1.6", "The owned local lobby reported failure. See the server status for details."),
            OperationalEvent.LobbyFilesystemMountAssertion => ("ERROR", "CS 1.6", "HLDS stopped during startup on a filesystem_stdio.dll assertion (line 84, !m_bMounted)."),
            OperationalEvent.LobbyWorkerLost => ("ERROR", "CS 1.6", "The lobby worker exited without a terminal result."),
            OperationalEvent.LobbyHeartbeatLost => ("WARN", "CS 1.6", "The lobby worker stopped publishing fresh status."),
            OperationalEvent.LobbyLanUnavailable => ("ERROR", "CS 1.6", "No eligible local LAN address is available."),
            OperationalEvent.LobbyLanPortsBusy => ("ERROR", "CS 1.6", "The requested LAN server ports are occupied."),
            OperationalEvent.LobbyLanPortsUnknown => ("ERROR", "CS 1.6", "Windows could not verify the LAN server ports."),
            OperationalEvent.VisionStarting => ("INFO", "ReflexVision", "Starting window capture."),
            OperationalEvent.VisionFirstFrame => ("INFO", "ReflexVision", "First fresh frame displayed."),
            OperationalEvent.VisionDetached => ("INFO", "ReflexVision", "Opened the detached preview window."),
            OperationalEvent.VisionStopped => ("INFO", "ReflexVision", "Window capture stopped."),
            OperationalEvent.VisionGlobalStop => ("INFO", "ReflexVision", "Window capture stopped by global stop."),
            OperationalEvent.VisionLaunchFailed => ("ERROR", "ReflexVision", "Could not start window capture. See the preview status."),
            OperationalEvent.VisionSourceLost => ("WARN", "ReflexVision", "The selected capture stream ended."),
            OperationalEvent.VisionProtocolError => ("ERROR", "ReflexVision", "The capture worker sent invalid frame data."),
            OperationalEvent.VisionUnsupported => ("ERROR", "ReflexVision", "Window capture is unsupported for this source."),
            OperationalEvent.VisionAccessDenied => ("ERROR", "ReflexVision", "Windows denied access to the capture source."),
            OperationalEvent.VisionUnresponsive => ("ERROR", "ReflexVision", "The capture worker did not respond."),
            OperationalEvent.FieldRequested => ("INFO", "ReflexVision", "Oracle requested a local field proposal."),
            OperationalEvent.FieldProposed => ("INFO", "ReflexVision", "The model proposed a reviewed field."),
            OperationalEvent.FieldHighlighted => ("INFO", "ReflexVision", "Highlighted the proposed field in a newer reading."),
            OperationalEvent.FieldWithheld => ("WARN", "ReflexVision", "No usable field proposal. Check World State."),
            OperationalEvent.FieldWithdrawn => ("INFO", "ReflexVision", "Withdrew the pending field proposal."),
            OperationalEvent.GameXRequested => ("INFO", "ReflexVision", "Started a Strategy Games request."),
            OperationalEvent.GameXPlanned => ("INFO", "ReflexVision", "The local model selected a practice plan."),
            OperationalEvent.GameXRanked => ("INFO", "ReflexVision", "Rust ranked the practice routes."),
            OperationalEvent.GameXStudied => ("INFO", "ReflexVision", "Compared saved routes offline in Rust."),
            OperationalEvent.GameXStudyUnavailable => ("WARN", "ReflexVision", "No offline comparison returned. Check Strategy Games."),
            OperationalEvent.GameXFinished => ("INFO", "ReflexVision", "Strategy Games confirmed the requested end state."),
            OperationalEvent.GameXFinalUnavailable => ("WARN", "ReflexVision", "Strategy Games released control; no final score was confirmed."),
            OperationalEvent.GameXObservationInterrupted => ("WARN", "ReflexVision", "Strategy Games result observation was interrupted after control was released."),
            OperationalEvent.GameXStopped => ("INFO", "ReflexVision", "Stopped Strategy Games control."),
            OperationalEvent.GameXWithheld => ("WARN", "ReflexVision", "Check Strategy Games for the last confirmed step."),
            OperationalEvent.ReplayRecording => ("INFO", "ReflexReplay", "Recording gestures in one window."),
            OperationalEvent.ReplaySaved => ("INFO", "ReflexReplay", "Saved a demonstration on this PC."),
            OperationalEvent.ReplayPlaying => ("INFO", "ReflexReplay", "Started one playback."),
            OperationalEvent.ReplayDispatched => ("INFO", "ReflexReplay", "Sent the recorded gestures. The outcome is unknown."),
            OperationalEvent.ReplayStopped => ("INFO", "ReflexReplay", "Stopped before completing the operation."),
            OperationalEvent.ReplayWorked => ("INFO", "ReflexReplay", "The user marked a playback as worked."),
            OperationalEvent.ReplayMissed => ("INFO", "ReflexReplay", "The user marked a playback as missed."),
            _ => throw new ArgumentOutOfRangeException(nameof(evt))
        };
        if (retained.Count == Capacity)
        {
            retained.Dequeue();
            Dropped++;
        }
        retained.Enqueue(new LogEntry(++Version, DateTime.UtcNow, severity, component, evt, message, session, durationMs));
    }

    internal static string Format(IEnumerable<LogEntry> entries) =>
        String.Join(Environment.NewLine, entries.Select(entry => entry.Line));
}

internal sealed class LogEntry
{
    internal LogEntry(long id, DateTime time, string severity, string component, OperationalEvent evt,
        string message, Guid? session, long? durationMs)
    {
        Id = id;
        Event = evt;
        Utc = time;
        Severity = severity;
        Component = component;
        Line = time.ToString("yyyy-MM-dd HH:mm:ss.fff'Z'", CultureInfo.InvariantCulture) + "  " +
            severity.PadRight(5) + "  " + component + "  " + evt + "  " + message +
            (session.HasValue ? "  session=" + session.Value.ToString("N") : "") +
            (durationMs.HasValue ? "  duration_ms=" + durationMs.Value.ToString(CultureInfo.InvariantCulture) : "");
    }

    internal long Id { get; }
    internal OperationalEvent Event { get; }
    internal DateTime Utc { get; }
    public string Severity { get; }
    public string Component { get; }
    public string Line { get; }
}
