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
    LobbyLanPortsUnknown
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
        var (severity, message) = evt switch
        {
            OperationalEvent.StudioStarted => ("INFO", "Studio started."),
            OperationalEvent.LobbyStarting => ("INFO", "Starting the owned local lobby."),
            OperationalEvent.LobbyReady => ("INFO", "The owned local lobby reported ready."),
            OperationalEvent.LobbyStopRequested => ("INFO", "Stop requested for the owned local lobby."),
            OperationalEvent.LobbyStopped => ("INFO", "The owned local lobby reported stopped."),
            OperationalEvent.LobbyLaunchFailed => ("ERROR", "Studio could not launch the local lobby worker."),
            OperationalEvent.LobbyWorkerFailed => ("ERROR", "The owned local lobby reported failure. See the server status for details."),
            OperationalEvent.LobbyFilesystemMountAssertion => ("ERROR", "HLDS stopped during startup on a filesystem_stdio.dll assertion (line 84, !m_bMounted)."),
            OperationalEvent.LobbyWorkerLost => ("ERROR", "The lobby worker exited without a terminal result."),
            OperationalEvent.LobbyHeartbeatLost => ("WARN", "The lobby worker stopped publishing fresh status."),
            OperationalEvent.LobbyLanUnavailable => ("ERROR", "No eligible local LAN address is available."),
            OperationalEvent.LobbyLanPortsBusy => ("ERROR", "The requested LAN server ports are occupied."),
            OperationalEvent.LobbyLanPortsUnknown => ("ERROR", "Windows could not verify the LAN server ports."),
            _ => throw new ArgumentOutOfRangeException(nameof(evt))
        };
        if (retained.Count == Capacity)
        {
            retained.Dequeue();
            Dropped++;
        }
        retained.Enqueue(new LogEntry(++Version, DateTime.UtcNow, severity,
            evt == OperationalEvent.StudioStarted ? "Studio" : "CS 1.6", evt, message, session, durationMs));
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
