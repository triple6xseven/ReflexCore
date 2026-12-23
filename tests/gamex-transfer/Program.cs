// Synthetic callbacks exercise the actual passive exporter without opening
// Studio, a signed profile, any private history, window or game process.
using System;
using System.IO;
using System.Linq;
using System.Text.Json;

namespace ReflexCore.Studio;

internal enum GameXAction { Check, Plan, Play, Random, Here, Goblins }
internal sealed class GameXUpdate
{
    internal string Kind, Profile = "never-export-this-profile", Text = "never-export-this-text";
    internal int[] Numbers;
    internal int[][] Map = new[] { new[] { 777, 888 } };
}
internal static class PracticeRecord
{
    internal static string Location => throw new InvalidOperationException("No live history in tests");
}

internal static class Program
{
    const string OptIn = "REFLEX_TRANSFER_OBSERVE";
    const string Folder = "private-transfer-gamex-v1";
    static int checks;
    static void Check(bool success, string reason)
    {
        if (!success) throw new Exception(reason);
        checks++;
    }

    static void Emit(GameXTransferCapture capture, string kind, long ms, params int[] numbers) =>
        capture.Observe(new GameXUpdate { Kind = kind, Numbers = numbers }, ms);

    static GameXTransferCapture Ready()
    {
        var capture = GameXTransferCapture.TryBegin(GameXAction.Random);
        for (int p = 1; p <= 4; p++) Emit(capture, "phase", p, p);
        return capture;
    }

    static string NewScratch(string root, string name) =>
        Directory.CreateDirectory(Path.Combine(root, name)).FullName;

    static string ReadSingle(string parent) => File.ReadAllText(
        Directory.GetFiles(Path.Combine(parent, Folder), "episode-*.json").Single());

    static void Test(string root)
    {
        Environment.SetEnvironmentVariable(OptIn, null);
        Check(GameXTransferCapture.TryBegin(GameXAction.Random) == null, "Default must be off");
        Environment.SetEnvironmentVariable(OptIn, "true");
        Check(GameXTransferCapture.TryBegin(GameXAction.Random) == null, "Only exact opt-in");
        Environment.SetEnvironmentVariable(OptIn, "1");
        Check(GameXTransferCapture.TryBegin(GameXAction.Play) == null, "Lab only");
        Check(GameXTransferCapture.TryBegin(GameXAction.Here) != null, "Opt-in village");
        Check(GameXTransferCapture.TryBegin(GameXAction.Goblins) != null, "Opt-in village");

        string parent = NewScratch(root, "projection");
        var capture = Ready();
        Emit(capture, "order", 5, 1, 37, 29);
        Emit(capture, "shortcut", 6, 1, 77);
        Emit(capture, "label", 7);
        Emit(capture, "deployed", 8, 29, 8);
        Emit(capture, "monitor", 9);
        Emit(capture, "pulse", 10, 1, 0);
        Emit(capture, "pulse", 11, 2, 1);
        Emit(capture, "meter", 12, 72);
        Emit(capture, "villageScore", 13, 3, 100);
        Check(capture.TryPublishAt(parent, GameXTransferCapture.Terminal.ReportedFinal, 14), "Accepted final");
        Check(!capture.TryPublishAt(parent, GameXTransferCapture.Terminal.ReportedFinal, 14), "No duplicate publication");
        string json = ReadSingle(parent);
        using (var doc = JsonDocument.Parse(json))
        {
            var r = doc.RootElement;
            Check(r.GetProperty("schema").GetString() == "reflexcore.transfer.gamex-observation.v1", "Schema");
            Check(r.GetProperty("episode_id").GetString().Length == 32, "Opaque ID");
            Check(r.GetProperty("attribution").GetString() == "unknown", "Unattributed");
            Check(r.GetProperty("receive_time_basis").GetString() == "studio_monotonic_receive_ms", "Receipt time only");
            var list = r.GetProperty("events").EnumerateArray().ToArray();
            Check(list.Length == 12, "No extra rows from grouped input or private shortcut");
            Check(list[4].GetProperty("kind").GetString() == "dispatch_reported", "Aggregate remains one report");
            Check(list[8].GetProperty("kind").GetString() == "observation_gap", "Unknown observation");
            Check(list[9].GetProperty("kind").GetString() == "observation_reconfirmed", "Confirmed observation");
            Check(list[11].GetProperty("kind").GetString() == "final_report_received", "Report only");
            Check(list.All(x => x.EnumerateObject().Count() == 3), "Closed field set");
            Check(r.GetProperty("terminal").GetProperty("kind").GetString() == "reported_final", "Terminal");
        }
        Check(!json.Contains("never-export") && !json.Contains("shortcut") && !json.Contains("coordinates") &&
            !json.Contains("profile") && !json.Contains("Numbers") && !json.Contains("Map"), "No private payload");
        // Optionally emit one generated packet so a Rust fixture can inspect
        // the cross-language wire; no real/logged inputs enter this process.
        Console.WriteLine(json);

        parent = NewScratch(root, "cancel");
        capture = Ready();
        Emit(capture, "villageScore", 5, 3, 100);
        Check(capture.TryPublishAt(parent, GameXTransferCapture.Terminal.Cancelled, 6), "Cancelled report kept");
        Check(ReadSingle(parent).Contains("\"terminal\":{\"kind\":\"cancelled\""), "Provisional score is not final");
        parent = NewScratch(root, "blocked");
        Check(Ready().TryPublishAt(parent, GameXTransferCapture.Terminal.Blocked, 5), "Blocked report kept");
        Check(ReadSingle(parent).Contains("\"terminal\":{\"kind\":\"blocked\""), "Separate terminal");
        parent = NewScratch(root, "unknown");
        Check(Ready().TryPublishAt(parent, GameXTransferCapture.Terminal.Unknown, 5), "No-final report kept");
        Check(ReadSingle(parent).Contains("\"terminal\":{\"kind\":\"unknown\""), "Unknown terminal");

        parent = NewScratch(root, "refused");
        capture = GameXTransferCapture.TryBegin(GameXAction.Random);
        Emit(capture, "phase", 1, 1);
        Check(!capture.TryPublishAt(parent, GameXTransferCapture.Terminal.Blocked, 2), "No pre-private-phase export");
        Check(!Directory.Exists(Path.Combine(parent, Folder)), "No writes on refusal");
        Check(!Ready().TryPublishAt(parent, GameXTransferCapture.Terminal.ReportedFinal, 5), "No fabricated final");
        capture = Ready();
        Emit(capture, "label", 2);
        Check(!capture.TryPublishAt(parent, GameXTransferCapture.Terminal.Unknown, 5), "Regressing receive clock refused");
        capture = Ready();
        Emit(capture, "label", 600001);
        Check(!capture.TryPublishAt(parent, GameXTransferCapture.Terminal.Unknown, 600001), "Receive clock bound");
        capture = Ready();
        for (int i = 0; i < 317; i++) Emit(capture, "label", 5);
        Check(!capture.TryPublishAt(parent, GameXTransferCapture.Terminal.Unknown, 6), "Overflow refuses whole packet");
        capture = Ready();
        for (int i = 0; i < 316; i++) Emit(capture, "label", 5);
        Check(capture.TryPublishAt(parent, GameXTransferCapture.Terminal.Unknown, 6), "Exactly 320 events allowed");

        parent = NewScratch(root, "retention");
        for (int i = 0; i < 64; i++)
            Check(Ready().TryPublishAt(parent, GameXTransferCapture.Terminal.Unknown, 5), "Retention write");
        string dir = Path.Combine(parent, Folder);
        var before = Directory.GetFiles(dir, "episode-*.json").ToDictionary(p => p, File.ReadAllText);
        Check(before.Count == 64, "Exactly 64 immutable reports");
        Check(!Ready().TryPublishAt(parent, GameXTransferCapture.Terminal.Unknown, 5), "65th refused");
        Check(Directory.GetFiles(dir, "episode-*.json").Length == 64 &&
            before.All(x => File.ReadAllText(x.Key) == x.Value), "No removal or overwrite");
        parent = NewScratch(root, "unexpected");
        dir = Directory.CreateDirectory(Path.Combine(parent, Folder)).FullName;
        string orphan = Path.Combine(dir, "foreign.tmp");
        File.WriteAllText(orphan, "keep");
        Check(!Ready().TryPublishAt(parent, GameXTransferCapture.Terminal.Unknown, 5), "Unknown or orphan file refuses");
        Check(File.ReadAllText(orphan) == "keep", "Never delete unknown files");
        parent = NewScratch(root, "concurrent");
        dir = Directory.CreateDirectory(Path.Combine(parent, Folder)).FullName;
        using (File.Open(Path.Combine(dir, ".writer.lock"), FileMode.CreateNew, FileAccess.ReadWrite, FileShare.None))
            Check(!Ready().TryPublishAt(parent, GameXTransferCapture.Terminal.Unknown, 5), "Concurrent writer refuses");
    }

    static void Main()
    {
        string previous = Environment.GetEnvironmentVariable(OptIn);
        string root = Path.Combine(Path.GetTempPath(), "reflex-transfer-fixture-" + Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(root);
        try { Test(root); Console.WriteLine($"PASS {checks} passive Game X fixture checks"); }
        finally
        {
            Environment.SetEnvironmentVariable(OptIn, previous);
            Directory.Delete(root, true); // Own synthetic scratch only.
        }
    }
}
