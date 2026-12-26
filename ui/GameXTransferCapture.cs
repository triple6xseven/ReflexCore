using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Security;
using System.Text;

namespace ReflexCore.Studio;

// Opt-in, passive report only. The existing signed controller, GX1 decoder,
// owner, input checks, histories and skill registry remain independent.
internal sealed class GameXTransferCapture
{
    const int EventLimit = 320, ByteLimit = 64 * 1024, FileLimit = 64;
    const long MaxReceiveMs = 600000;
    const string Schema = "reflexcore.transfer.gamex-observation.v1";
    const string FolderName = "private-transfer-gamex-v1";
    const string WriterLock = ".writer.lock";
    internal enum Terminal { ReportedFinal, Cancelled, Blocked, Unknown }

    readonly List<(long ReceivedMs, string Kind)> events = new(EventLimit);
    // Not the live run ID or signed profile fingerprint. No cross-store join.
    readonly string episode = Guid.NewGuid().ToString("N");
    int phases;
    bool invalid, sealedReport, finalReport;

    static bool ExpectedError(Exception ex) => ex is IOException or UnauthorizedAccessException or
        SecurityException or ArgumentException or InvalidOperationException or NotSupportedException;

    internal static GameXTransferCapture TryBegin(GameXAction action)
    {
        try
        {
            return action is (GameXAction.Random or GameXAction.Here or GameXAction.Goblins) &&
                Environment.GetEnvironmentVariable("REFLEX_TRANSFER_OBSERVE") == "1"
                ? new GameXTransferCapture() : null;
        }
        catch (Exception ex) when (ExpectedError(ex)) { return null; }
    }

    GameXTransferCapture() { }

    // Only the already-authorized, contract-validated GameXView callback
    // calls this. Time is Studio's monotonic receipt time, not capture or
    // action time. No raw fields are retained beyond the generic class.
    internal void Observe(GameXUpdate update, long receivedMs)
    {
        if (sealedReport || invalid) return;
        if (update == null || string.IsNullOrEmpty(update.Profile))
        {
            invalid = true; return;
        }
        string kind;
        switch (update.Kind)
        {
            case "phase":
                if (++phases > 4 || update.Numbers?.Length != 1 || update.Numbers[0] != phases)
                {
                    invalid = true; return;
                }
                kind = "phase_reported"; break;
            case "army": case "onField": case "survey": case "scanInfo": case "approach":
            case "hand": case "pocket":
                kind = "context_reported"; break;
            case "order":
                // One aggregate report, not a row per command.
                kind = "dispatch_reported"; break;
            case "label":
                // Visible change without an exact numeric readback.
                kind = "change_reported"; break;
            case "deployed": kind = "counter_observed"; break;
            case "pulse":
                if (update.Numbers?.Length != 2 || update.Numbers[1] is < 0 or > 1)
                {
                    invalid = true; return;
                }
                kind = update.Numbers[1] == 0 ? "observation_gap" : "observation_reconfirmed";
                break;
            case "meter": kind = "intermediate_observed"; break;
            case "monitor": kind = "monitoring_started"; break;
            case "villageScore":
                // Provisional until the accepted done terminal and child exit.
                finalReport = true; kind = "final_report_received"; break;
            default: return;
        }
        if (kind != "phase_reported" && phases != 4 || events.Count >= EventLimit ||
            receivedMs < 0 || receivedMs > MaxReceiveMs ||
            events.Count > 0 && receivedMs < events[events.Count - 1].ReceivedMs)
        {
            invalid = true; return;
        }
        events.Add((receivedMs, kind));
    }

    // Only closed enum/string values, ASCII hex and invariant integers enter
    // the JSON. No user text or arbitrary worker values are serialized.
    byte[] Seal(Terminal terminal, long receivedMs)
    {
        if (sealedReport) return null;
        sealedReport = true;
        if (invalid || phases != 4 || events.Count < 4 ||
            receivedMs < events[events.Count - 1].ReceivedMs || receivedMs > MaxReceiveMs ||
            terminal == Terminal.ReportedFinal && !finalReport) return null;
        string status = terminal switch
        {
            Terminal.ReportedFinal => "reported_final", Terminal.Cancelled => "cancelled",
            Terminal.Blocked => "blocked", Terminal.Unknown => "unknown",
            _ => throw new ArgumentOutOfRangeException(nameof(terminal))
        };
        var json = new StringBuilder(1024);
        json.Append("{\"schema\":\"").Append(Schema).Append("\",\"episode_id\":\"").Append(episode)
            .Append("\",\"receive_time_basis\":\"studio_monotonic_receive_ms\",\"attribution\":\"unknown\",\"events\":[");
        for (int i = 0; i < events.Count; i++)
        {
            if (i != 0) json.Append(',');
            var item = events[i];
            json.Append("{\"seq\":").Append((i + 1).ToString(CultureInfo.InvariantCulture))
                .Append(",\"received_ms\":").Append(item.ReceivedMs.ToString(CultureInfo.InvariantCulture))
                .Append(",\"kind\":\"").Append(item.Kind).Append("\"}");
        }
        json.Append("],\"terminal\":{\"kind\":\"").Append(status)
            .Append("\",\"received_ms\":").Append(receivedMs.ToString(CultureInfo.InvariantCulture)).Append("}}");
        byte[] bytes = Encoding.ASCII.GetBytes(json.ToString());
        return bytes.Length <= ByteLimit ? bytes : null;
    }

    // This directory is separate from all existing histories. Refuse linked
    // directories, unexpected entries and full retention; never replace or
    // evict previous records. A crashed writer's temporary file also blocks
    // further publication until the user resolves it.
    static void CheckDirectory(DirectoryInfo directory)
    {
        for (var current = directory; current != null; current = current.Parent)
            if (!current.Exists || (current.Attributes & FileAttributes.ReparsePoint) != 0)
                throw new IOException("Observation directory unavailable");
    }

    static bool EpisodeName(string name)
    {
        if (name.Length != 45 || !name.StartsWith("episode-", StringComparison.Ordinal) ||
            !name.EndsWith(".json", StringComparison.Ordinal)) return false;
        bool nonzero = false;
        for (int i = 8; i < 40; ++i)
        {
            char c = name[i];
            if (c is not (>= '0' and <= '9') && c is not (>= 'a' and <= 'f')) return false;
            nonzero |= c != '0';
        }
        return nonzero;
    }

    internal bool TryPublish(Terminal terminal, long receivedMs)
    {
        try { return TryPublishAt(Path.GetDirectoryName(PracticeRecord.Location), terminal, receivedMs); }
        catch (Exception ex) when (ExpectedError(ex)) { return false; }
    }

    // Explicit scratch parent in synthetic component tests only. The Studio
    // caller above never accepts caller-supplied paths.
    internal bool TryPublishAt(string parent, Terminal terminal, long receivedMs)
    {
        try
        {
            byte[] bytes = Seal(terminal, receivedMs);
            if (bytes == null) return false;
            var baseDirectory = new DirectoryInfo(parent);
            CheckDirectory(baseDirectory);
            var directory = Directory.CreateDirectory(Path.Combine(baseDirectory.FullName, FolderName));
            CheckDirectory(directory);
            string lockPath = Path.Combine(directory.FullName, WriterLock);
            if (File.Exists(lockPath) && (File.GetAttributes(lockPath) & FileAttributes.ReparsePoint) != 0)
                return false;
            using var lease = new FileStream(lockPath, FileMode.OpenOrCreate, FileAccess.ReadWrite, FileShare.None);
            if (lease.Length != 0) return false;
            int count = 0;
            foreach (var existing in directory.EnumerateFileSystemInfos())
            {
                if ((existing.Attributes & (FileAttributes.Directory | FileAttributes.ReparsePoint)) != 0) return false;
                if (existing.Name == WriterLock) continue;
                if (!EpisodeName(existing.Name) || existing is not FileInfo file ||
                    file.Length < 1 || file.Length > ByteLimit || ++count >= FileLimit) return false;
            }
            string stem = Path.Combine(directory.FullName, "episode-" + episode);
            string temp = stem + ".tmp";
            using (var stream = new FileStream(temp, FileMode.CreateNew, FileAccess.Write, FileShare.None))
            {
                stream.Write(bytes, 0, bytes.Length);
                stream.Flush(true);
            }
            // No overwrite, no retry and no deleting an existing file.
            File.Move(temp, stem + ".json");
            return true;
        }
        catch (Exception ex) when (ExpectedError(ex)) { return false; }
    }
}
