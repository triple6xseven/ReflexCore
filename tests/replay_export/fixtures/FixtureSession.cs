using System;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Text;
using ReflexCore.Studio;
[assembly: System.Runtime.Versioning.TargetFramework(".NETFramework,Version=v4.8")]

// Only the lab controller and independent assessor read the protocol and truth files.
internal sealed class FixtureSession : IDisposable
{
    internal const string Ready = "Report 042 ready", Stale = "Report 043 ready",
        Success = "Exported 042", Wrong = "Exported 043";
    internal static readonly byte[] Expected = Encoding.ASCII.GetBytes("Report 042\r\n");
    static readonly byte[] Different = Encoding.ASCII.GetBytes("Report 043\r\n");
    static readonly string[] Layouts = { "original", "swapped", "duplicate", "absent", "disabled",
        "decoy", "stale", "moved", "stacked" };
    static readonly string[] Effects = { "both", "screen-only", "file-only", "neither",
        "overwrite", "early-banner", "non-overlap", "missing", "locked" };

    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    static extern bool CreateDirectory(string path, IntPtr security);

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    static extern bool SetProp(IntPtr window, string name, IntPtr data);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    static extern IntPtr RemoveProp(IntPtr window, string name);

    internal static int Run(string app, string[] args, Action<FixtureSession> show)
    {
        try
        {
            string root = null, layout = "original", effect = "both";
            int seed = 0;
            if (args.Length % 2 != 0) return 2;
            for (int i = 0; i < args.Length; i += 2)
            {
                string v = args[i + 1];
                switch (args[i])
                {
                    case "--root": if (root != null) return 2; root = v; break;
                    case "--layout": layout = v; break;
                    case "--effect": effect = v; break;
                    case "--seed": seed = ParseSeed(v); break;
                    default: return 2;
                }
            }
            if (!Valid(layout, effect) || root == null) return 2;
            root = root.Replace('/', '\\');
            if (root.Length < 4 || root[1] != ':' || root[2] != '\\' ||
                root.IndexOf(':', 2) >= 0 || Path.GetFullPath(root) != root ||
                root.Substring(3).Split('\\').Any(s => s.Length == 0 || s.EndsWith(".") ||
                    s.EndsWith(" ") || s.IndexOfAny(Path.GetInvalidFileNameChars()) >= 0)) return 2;
            string parent = Path.GetDirectoryName(root);
            if (parent == Path.GetPathRoot(root)) return 2;
            var completed = OrdinaryFile.WithFolder(parent, false, unused =>
            {
                if (!CreateDirectory(root, IntPtr.Zero)) throw new IOException("New fixture root required.");
                return OrdinaryFile.WithFolder(root, false, pinned =>
                {
                    using (var session = new FixtureSession(root, app, layout, effect, seed))
                        show(session);
                    return "done";
                });
            });
            return completed == null ? 3 : 0;
        }
        catch (Exception ex) when (ex is IOException || ex is ArgumentException ||
                                   ex is UnauthorizedAccessException || ex is InvalidDataException)
        { return 3; }
    }

    static bool Valid(string layout, string effect) =>
        Array.IndexOf(Layouts, layout) >= 0 && Array.IndexOf(Effects, effect) >= 0;

    static int ParseSeed(string value)
    {
        if (!int.TryParse(value, NumberStyles.None, CultureInfo.InvariantCulture, out int result) ||
            result < 0 || result > 65535) throw new InvalidDataException();
        return result;
    }

    internal string Layout { get; private set; }
    internal string Effect { get; private set; }
    internal int Seed { get; private set; }
    internal int Trial { get; private set; }
    internal Action ResetView, SwapView, ReferenceView, CloseView;
    readonly string root, run = Guid.NewGuid().ToString("N");
    readonly FileStream ack;
    readonly StreamWriter log;
    int seq, archives;
    OrdinaryFile.HandleInfo? published;
    FileStream locked;
    IntPtr window;
    string notice;
    string Report => Path.Combine(root, "report.txt");

    FixtureSession(string root, string app, string layout, string effect, int seed)
    {
        this.root = root;
        Layout = layout;
        Effect = effect;
        Seed = seed;
        ack = NewWriter("ack.txt");
        log = new StreamWriter(NewWriter("truth.tsv"), Encoding.ASCII) { AutoFlush = true };
        Record("start", app + " " + Process.GetCurrentProcess().Id + " " + Stopwatch.Frequency);
        Record("trial", layout + " " + effect + " " + seed);
    }

    FileStream NewWriter(string name) =>
        new FileStream(Path.Combine(root, name), FileMode.CreateNew, FileAccess.Write, FileShare.Read);

    internal void Record(string kind, string value)
    {
        log.WriteLine(string.Join("\t", run, Trial.ToString(CultureInfo.InvariantCulture),
            Stopwatch.GetTimestamp().ToString(CultureInfo.InvariantCulture), kind, value));
    }

    internal void SignalReady(IntPtr handle)
    {
        if (handle == IntPtr.Zero) throw new InvalidOperationException();
        window = handle;
        Ack(true);
    }

    internal void Detach()
    {
        if (notice != null) RemoveProp(window, notice);
        notice = null;
    }

    void Ack(bool ok)
    {
        var bytes = Encoding.ASCII.GetBytes(seq.ToString(CultureInfo.InvariantCulture) + (ok ? " ok\n" : " error\n"));
        ack.Position = 0;
        ack.Write(bytes, 0, bytes.Length);
        ack.SetLength(bytes.Length);
        ack.Flush();
    }

    internal void Poll()
    {
        string path = Path.Combine(root, "command.txt");
        using (var command = OrdinaryFile.CreateFile(path, 0x80000000u, 5, IntPtr.Zero, 3,
            OrdinaryFile.OpenLink, IntPtr.Zero))
        {
            if (command.IsInvalid) return;
            var info = OrdinaryFile.Validate(command, false);
            if (info.SizeHigh != 0 || info.SizeLow == 0 || info.SizeLow > 160) return;
            string line;
            using (var stream = new FileStream(command, FileAccess.Read))
            using (var reader = new StreamReader(stream, Encoding.ASCII, false))
                line = reader.ReadToEnd().TrimEnd('\r', '\n');
            var fields = line.Split(' ');
            if (fields.Length < 2 || !int.TryParse(fields[0], NumberStyles.None, CultureInfo.InvariantCulture,
                out var incoming) || incoming != seq + 1 || incoming > 2048) return;
            seq = incoming;
            try
            {
                bool close = Execute(fields);
                Ack(true);
                if (close) CloseView();
            }
            catch (Exception ex) when (ex is IOException || ex is InvalidDataException ||
                                       ex is UnauthorizedAccessException || ex is ArgumentException)
            {
                Record("command-error", seq.ToString(CultureInfo.InvariantCulture));
                Ack(false);
            }
        }
    }

    bool Execute(string[] fields)
    {
        switch (fields[1])
        {
            case "reset" when fields.Length == 5 && Valid(fields[2], fields[3]):
                int seed = ParseSeed(fields[4]);
                RetireOutput();
                Layout = fields[2]; Effect = fields[3]; Seed = seed; Trial++;
                Record("trial", Layout + " " + Effect + " " + Seed);
                ResetView(); return false;
            case "swap" when fields.Length == 2:
                if (Layout != "original" && Layout != "swapped") throw new InvalidDataException();
                Layout = Layout == "original" ? "swapped" : "original";
                SwapView(); Record("layout", Layout); return false;
            case "sample" when fields.Length == 2:
                Publish(true, false); Record("sample", "file"); return false;
            case "reference" when fields.Length == 2:
                Publish(true, false); ReferenceView(); Record("reference", "screen-file"); return false;
            case "close" when fields.Length == 2:
                return true;
            default: throw new InvalidDataException();
        }
    }

    internal void Publish(bool correct, bool lockFile)
    {
        RetireOutput();
        var bytes = correct ? Expected : Different;
        FileStream stream = new FileStream(Report, FileMode.CreateNew, FileAccess.Write,
            lockFile ? FileShare.None : FileShare.Read);
        try
        {
            stream.Write(bytes, 0, bytes.Length);
            stream.Flush(true);
            published = OrdinaryFile.Validate(stream.SafeFileHandle, false);
            if (lockFile) { locked = stream; stream = null; }
        }
        finally { stream?.Dispose(); }
        // Last-write time is final only after closing the writer. Publish
        // neither the expected answer nor a verdict, just this exact revision.
        if (!lockFile)
        {
            using var handle = OrdinaryFile.CreateFile(Report, 0x80000000u, 1, IntPtr.Zero, 3,
                OrdinaryFile.OpenLink, IntPtr.Zero);
            var file = OrdinaryFile.Validate(handle, false);
            var prior = published.Value;
            if (file.Volume != prior.Volume || file.IndexLow != prior.IndexLow || file.IndexHigh != prior.IndexHigh ||
                file.CreatedLow != prior.CreatedLow || file.CreatedHigh != prior.CreatedHigh ||
                file.SizeHigh != 0 || file.SizeLow != bytes.Length) throw new IOException("Publication changed.");
            using var input = new FileStream(handle, FileAccess.Read);
            using var sha = System.Security.Cryptography.SHA256.Create();
            var digest = sha.ComputeHash(input);
            if (!digest.SequenceEqual(sha.ComputeHash(bytes))) throw new IOException("Publication changed.");
            string key = ReplayPublication.Key(file, digest);
            if (!SetProp(window, key, new IntPtr(1))) throw new IOException("Publication unavailable.");
            notice = key;
        }
        Record("file", lockFile ? "locked" : (correct ? "042" : "043"));
    }

    void RetireOutput()
    {
        Detach();
        if (locked != null) { locked.Dispose(); locked = null; }
        if (!published.HasValue) return;
        // Keep the sample's object alive across a reset, preventing NTFS file ID reuse.
        using (var pin = OrdinaryFile.CreateFile(Report, 0x80, 5, IntPtr.Zero, 3, OrdinaryFile.OpenLink, IntPtr.Zero))
        {
            var now = OrdinaryFile.Validate(pin, false);
            var prior = published.Value;
            if (now.Volume != prior.Volume || now.IndexLow != prior.IndexLow || now.IndexHigh != prior.IndexHigh ||
                now.CreatedLow != prior.CreatedLow || now.CreatedHigh != prior.CreatedHigh)
                throw new IOException("Fixture output changed owners.");
            File.Move(Report, Path.Combine(root, "retired-" + (++archives).ToString("D5") + ".bin"));
        }
        published = null;
    }

    public void Dispose()
    {
        Detach();
        locked?.Dispose();
        Record("closed", "process");
        log.Dispose();
        ack.Dispose();
    }
}
