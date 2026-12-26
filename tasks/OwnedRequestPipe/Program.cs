// Run from dotnet run --project tasks/OwnedRequestPipe. The apphost doubles as
// the fixture child in a fresh private runtime root. No installed ReflexCore,
// model, desktop, network or actual operator data is used.
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Text;
using System.Threading;
using System.Threading.Tasks;

namespace ReflexCore.Studio;

// FolderWorker normally gets this enum from the WPF presentation layer.
public enum FolderInspectionStage { Planning, Verifying, Replanning }

public sealed partial class StudioWindow
{
    internal static Task<string> FixtureMedia(string root, string operation, byte[] request,
        int limit, int timeout, CancellationToken token = default) =>
        MediaWorkerTransport.MediaReply(root, operation, request, limit, timeout, token);
}

internal static class Program
{
    static int Child(string[] args)
    {
        string mode = File.ReadAllText("case");
        File.WriteAllText("started", Environment.ProcessId.ToString());
        string line;
        switch (mode)
        {
            case "stalled":
                Thread.Sleep(15000); break;
            case "overflow":
                Console.Out.Write(new string('x', 2 * 1024 * 1024));
                Console.Out.Flush();
                break;
            case "err-overflow":
                Console.Error.Write(new string('x', 2 * 1024 * 1024)); break;
            case "model-rank":
                Console.Error.Write(new string('x', 128 * 1024)); Console.Write("matched"); break;
            case "receipt":
                line = Console.ReadLine();
                File.WriteAllText("sent", line);
                if (Console.In.Read() != -1) return 31;
                Console.Write("terminal"); break;
            case "progress":
                line = Console.ReadLine();
                for (int i = 0; i < 160; ++i) Console.Error.WriteLine("reflexcore-inspection-progress:planning");
                Console.Write(line); break;
            case "error":
                Console.Error.Write("provider unavailable"); return 3;
            case "chunk":
                Console.Write(new string('z', 1024)); break;
            default: return 20;
        }
        File.WriteAllText("finished", "1");
        return 0;
    }

    sealed class Counter : IProgress<FolderInspectionStage>
    {
        internal int Count;
        public void Report(FolderInspectionStage value) { if (value == FolderInspectionStage.Planning) ++Count; }
    }

    static void Check(bool ok, string detail)
    {
        if (!ok) throw new Exception(detail);
        Console.WriteLine("OK " + detail);
    }

    static async Task Main(string[] args)
    {
        if (args.Length != 0) { Environment.ExitCode = Child(args); return; }
        string root = Path.Combine(Path.GetTempPath(), "reflex-pipe-" + Guid.NewGuid().ToString("N"));
        var exe = Path.Combine(root, "target", "release", "reflexcore.exe");
        string bin = Path.GetDirectoryName(exe);
        Directory.CreateDirectory(bin);
        try
        {
            foreach (string file in Directory.EnumerateFiles(AppContext.BaseDirectory, "OwnedRequestPipe.*"))
                File.Copy(file, Path.Combine(bin, Path.GetFileName(file)));
            File.Copy(Environment.ProcessPath, exe);
            if (!OperatingSystem.IsWindows()) File.SetUnixFileMode(exe, UnixFileMode.UserRead | UnixFileMode.UserExecute);
            void Mode(string value)
            {
                foreach (var name in new[] { "started", "finished", "sent" }) File.Delete(Path.Combine(root, name));
                File.WriteAllText(Path.Combine(root, "case"), value);
            }
            bool Finished() => File.Exists(Path.Combine(root, "finished"));
            var line = Encoding.UTF8.GetBytes("{}\n");
            async Task<bool> Rejected(Task<string> request)
            {
                try { await request; return false; }
                catch (Exception e) when (e is IOException or InvalidDataException) { return true; }
            }
            Mode("chunk");
            var exact = await StudioWindow.FixtureMedia(root, "media-status", null, 1024, 5000);
            Check(exact.Length == 1024, "exact response limit is accepted");
            Mode("overflow");
            var timer = Stopwatch.StartNew();
            bool rejected = await Rejected(StudioWindow.FixtureMedia(root, "media-status", null, 1024, 5000));
            Check(rejected && Finished(), "2 MiB over-limit stdout rejected whole and child finished its write");
            Console.WriteLine("overflow elapsed_ms=" + timer.ElapsedMilliseconds);
            Mode("err-overflow");
            Check(await Rejected(StudioWindow.FixtureMedia(root, "media-status", null, 1024, 5000)) && Finished(),
                "2 MiB stderr rejected whole and fully drained");
            Mode("model-rank");
            Check(await StudioWindow.FixtureMedia(root, "media-rank", line, 16, 5000) == "matched", "rank diagnostics privately discarded");
            Mode("progress");
            var counter = new Counter();
            string echo = FolderWorker.Request(root, "handoff --inspect-folder", "{}", default, counter, out string error);
            Check(echo == "{}" && error == null && counter.Count == 160, "real FolderWorker route reports all 160 progress lines");
            Mode("error");
            Check(FolderWorker.Request(root, "handoff --check-folder", "{}", default, null, out error) == null &&
                error == "provider unavailable", "bounded failure diagnostic preserved");
            Mode("chunk");
            Check(FolderWorker.Request(root, "custom", "{}", default, null, out _) == null &&
                FolderWorker.Request(root, "handoff --check-folder", "{}\n{}", default, null, out _) == null &&
                !File.Exists(Path.Combine(root, "started")), "unknown route and multiline payload rejected before launch");
            Mode("receipt");
            Check(await StudioWindow.FixtureMedia(root, "media-status", line, 64, 5000) == "terminal" && Finished(),
                "queue-style command closes input after sending");
            Mode("receipt");
            using (var stop = new CancellationTokenSource())
            {
                var foreground = StudioWindow.FixtureMedia(root, "save-png", line, 64, 5000, stop.Token);
                var seen = Stopwatch.StartNew();
                while (!File.Exists(Path.Combine(root, "sent")) && !foreground.IsCompleted && seen.ElapsedMilliseconds < 3000)
                    await Task.Delay(10);
                Check(File.Exists(Path.Combine(root, "sent")) && !foreground.IsCompleted, "foreground save retains owner pipe");
                stop.Cancel();
                Check(await foreground == "terminal" && Finished(), "cooperative cancel permits final publication receipt");
            }
            Mode("stalled");
            // More than the OS pipe capacity: the synthetic child never reads.
            var payload = new byte[160 * 1024];
            timer.Restart();
            Check(await Rejected(StudioWindow.FixtureMedia(root, "shelf-inventory", payload, 64, 1500)) &&
                timer.ElapsedMilliseconds < 8000 && !Finished(), "request deadline covers blocked input writer");
            Console.WriteLine("blocked elapsed_ms=" + timer.ElapsedMilliseconds);
            int pid = int.Parse(File.ReadAllText(Path.Combine(root, "started")));
            bool retired;
            try { using var child = Process.GetProcessById(pid); retired = child.HasExited; }
            catch (ArgumentException) { retired = true; }
            Check(retired, "owned stalled process confirmed gone");
            Mode("stalled");
            using (var stopWrite = new CancellationTokenSource())
            {
                var blocked = StudioWindow.FixtureMedia(root, "shelf-inventory", payload, 64, 10000, stopWrite.Token);
                var seen = Stopwatch.StartNew();
                while (!File.Exists(Path.Combine(root, "started")) && !blocked.IsCompleted && seen.ElapsedMilliseconds < 5000)
                    await Task.Delay(10);
                Check(File.Exists(Path.Combine(root, "started")), "owned child active before cancellation");
                stopWrite.Cancel();
                bool cancelled = false;
                try { await blocked; }
                catch (OperationCanceledException) { cancelled = true; }
                Check(cancelled && !Finished(), "cancellation releases a blocked submit without accepting a reply");
            }
            Mode("chunk");
            Check((await StudioWindow.FixtureMedia(root, "media-status", null, 1024, 5000)).Length == 1024,
                "next request still works after timeout");
        }
        finally { Directory.Delete(root, true); } // Only the freshly created fixture directory.
    }
}
