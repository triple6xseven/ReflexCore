using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;

namespace ReflexCore.Studio;

internal enum OperationalEvent
{
    StudioStarted,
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
    VisionUnresponsive
}

internal sealed class OperationalLog
{
    const int Capacity = 512;
    readonly Queue<LogEntry> retained = new();
    internal bool Enabled { get; set; }
    internal long Version { get; private set; }
    internal long Dropped { get; private set; }
    internal LogEntry[] Snapshot() => retained.ToArray();

    // Producers provide typed events. Raw worker text, commands, exception
    // messages, and user values are never accepted by this sink.
    internal void Record(OperationalEvent evt, Guid? session = null, long? durationMs = null)
    {
        if (!Enabled) return;
        var (severity, component, message) = evt switch
        {
            OperationalEvent.StudioStarted => ("INFO", "Studio", "Studio started."),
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
            OperationalEvent.VisionSourceLost => ("WARN", "ReflexVision", "The captured window closed or changed."),
            OperationalEvent.VisionProtocolError => ("ERROR", "ReflexVision", "The capture worker sent invalid frame data."),
            OperationalEvent.VisionUnsupported => ("ERROR", "ReflexVision", "Window capture is unsupported for this source."),
            OperationalEvent.VisionAccessDenied => ("ERROR", "ReflexVision", "Windows denied access to the capture source."),
            OperationalEvent.VisionUnresponsive => ("ERROR", "ReflexVision", "The capture worker did not respond."),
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
        Severity = severity;
        Component = component;
        Line = time.ToString("yyyy-MM-dd HH:mm:ss.fff'Z'", CultureInfo.InvariantCulture) + "  " +
            severity.PadRight(5) + "  " + component + "  " + evt + "  " + message +
            (session.HasValue ? "  session=" + session.Value.ToString("N") : "") +
            (durationMs.HasValue ? "  duration_ms=" + durationMs.Value.ToString(CultureInfo.InvariantCulture) : "");
    }

    internal long Id { get; }
    public string Severity { get; }
    public string Component { get; }
    public string Line { get; }
}
