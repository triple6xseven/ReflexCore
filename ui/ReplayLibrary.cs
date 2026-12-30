using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Security.Cryptography;
using System.Text;
using System.Web.Script.Serialization;

namespace ReflexCore.Studio;

// A demonstration is a local example. Neither its existence nor successful
// delivery to Windows certifies a task outcome.
internal enum ReplayOp { Press, Move, Release, Wheel }

internal sealed class ReplayStep
{
    public ReplayOp Op { get; set; }
    public int Ms { get; set; }
    public int X { get; set; }
    public int Y { get; set; }
    public int Wheel { get; set; }
    public int Surface { get; set; }
}

internal sealed class ReplayTake
{
    internal const int Limit = 1600, MaxTime = 120000;
    public string App { get; set; }
    public int Width { get; set; }
    public int Height { get; set; }
    public List<ReplayStep> Steps { get; set; } = new();
    public int[] Worked { get; set; } = new int[3];
    public int[] Missed { get; set; } = new int[3];

    internal int Duration => Steps[Steps.Count - 1].Ms;
    internal int Gestures => Steps.Count(s => s.Op is ReplayOp.Press or ReplayOp.Wheel);
    internal string GestureText => Count(Gestures, "gesture");
    internal static string Count(int n, string noun) => n + " " + noun + (n == 1 ? "" : "s");
    internal static int Map(int p, int from, int to) =>
        (int)Math.Min(to - 1, (2L * p + 1) * to / (2 * from));

    internal bool Fits(int w, int h) =>
        w > 0 && h > 0 && Math.Abs((long)w * Height - (long)h * Width) <= Math.Max(2L * Width, (long)h * Width / 50);

    internal static int Rate(int pace) => pace switch { 0 => 75, 1 => 100, 2 => 125, _ => throw new InvalidDataException() };

    // Choose only between timings for this very recording. A single miss at
    // normal speed can suggest slowing down. Faster play requires evidence.
    internal int SuggestedPace()
    {
        double Score(int i) => (Worked[i] + 2.0) / (Worked[i] + Missed[i] + 3.0);
        int pace = Score(0) > Score(1) ? 0 : 1;
        if (Worked[2] >= 2 && Score(2) > Score(pace)) pace = 2;
        return pace;
    }

    internal void Validate()
    {
        if (App == null || App.Length != 64 || !App.All(Uri.IsHexDigit) ||
            Width is < 32 or > 32768 || Height is < 32 or > 32768 ||
            Steps == null || Steps.Count is < 1 or > Limit || Steps[0]?.Ms != 0 ||
            Worked?.Length != 3 || Missed?.Length != 3 ||
            Worked.Concat(Missed).Any(n => n is < 0 or > 1000000)) throw new InvalidDataException();
        int last = 0;
        bool pressed = false;
        foreach (var s in Steps)
        {
            if (s == null || s.Ms < last || s.Ms > MaxTime || s.Surface == 0 || (uint)s.X >= Width || (uint)s.Y >= Height ||
                (s.Op != ReplayOp.Wheel && s.Wheel != 0)) throw new InvalidDataException();
            switch (s.Op)
            {
                case ReplayOp.Press when !pressed: pressed = true; break;
                case ReplayOp.Move when pressed: break;
                case ReplayOp.Release when pressed: pressed = false; break;
                case ReplayOp.Wheel when !pressed && s.Wheel is >= -1200 and <= 1200 && s.Wheel != 0: break;
                default: throw new InvalidDataException();
            }
            last = s.Ms;
        }
        if (pressed) throw new InvalidDataException();
    }
}

internal sealed class ReplaySlot
{
    public string Name { get; set; }
    public ReplayTake Take { get; set; }
    public int Speed { get; set; }
    public ReplayTake Previous { get; set; }
}

internal sealed class ReplayLibrary
{
    internal const int Count = 5;
    public int Version { get; set; } = 1;
    public int Active { get; set; }
    public bool Shortcuts { get; set; }
    // Ctrl + Shift + Fn. The three transport keys are followed by direct
    // preset selectors, disabled until explicitly bound.
    public int[] Keys { get; set; } = new[] { 6, 7, 8, 0, 0, 0, 0, 0 };
    public ReplaySlot[] Slots { get; set; } = Enumerable.Range(1, Count)
        .Select(i => new ReplaySlot { Name = "Preset " + i }).ToArray();

    internal ReplaySlot Selected => Slots[Active];

    // Nothing from the recorded trajectory, host window or user-supplied
    // names enters the skill registry, executable flow catalog or telemetry.
    internal string LearningSummary()
    {
        var takes = Slots.Select(s => s.Take).Where(t => t != null).ToArray();
        if (takes.Length == 0) return "No local demonstrations yet. Record one with ReflexReplay.";
        return ReplayTake.Count(takes.Length, "recording") + " · " +
            ReplayTake.Count(takes.Sum(t => t.Gestures), "gesture") + " · " +
            $"{takes.Sum(t => t.Worked.Sum())} worked · {takes.Sum(t => t.Missed.Sum())} missed";
    }

    internal void Validate()
    {
        if (Version != 1 || (uint)Active >= Count || Slots?.Length != Count || Keys?.Length != Count + 3 ||
            Keys.Any(k => k < 0 || k > 11) || Keys.Where(k => k != 0).Distinct().Count() != Keys.Count(k => k != 0) ||
            Slots.Any(s => s == null || s.Speed is < 0 or > 3 || string.IsNullOrWhiteSpace(s.Name) || s.Name.Length > 32 || s.Name.Any(char.IsControl)))
            throw new InvalidDataException();
        foreach (var s in Slots) { s.Take?.Validate(); s.Previous?.Validate(); }
    }
}

// One user, one encrypted file, one previous generation. The app signature
// contains no window title. No keyboard events, screenshots or clipboard.
internal sealed class ReplayStore : ReplayLocalFile<ReplayLibrary>
{
    internal ReplayStore(string folder) : base(folder, "replay-v1.bin", true) { }
    protected override void Validate(ReplayLibrary library) => library.Validate();
}

// Keep choice evidence separate from the v1 gesture library. Forgetting
// choices must not leave the previous generation in a backup.
internal abstract class ReplayLocalFile<T> where T : class, new()
{
    readonly string path;
    readonly bool keepPrevious;
    readonly JavaScriptSerializer json = new() { MaxJsonLength = 2000000, RecursionLimit = 12 };
    string version;
    const int MaxBytes = 2100000;
    protected ReplayLocalFile(string folder, string name, bool keepPrevious)
    {
        path = Path.Combine(folder, name);
        this.keepPrevious = keepPrevious;
    }

    protected abstract void Validate(T value);

    static void CheckPath(string file)
    {
        if ((File.GetAttributes(file) & FileAttributes.ReparsePoint) != 0) throw new InvalidDataException();
    }

    static string Digest(byte[] bytes)
    {
        using var sha = SHA256.Create();
        return Convert.ToBase64String(sha.ComputeHash(bytes));
    }

    static byte[] Read(string file)
    {
        CheckPath(file);
        using var stream = File.OpenRead(file);
        if (stream.Length is < 1 or > MaxBytes) throw new InvalidDataException();
        using var reader = new BinaryReader(stream);
        return reader.ReadBytes((int)stream.Length);
    }

    internal T Load()
    {
        if (!File.Exists(path))
        {
            if (version != null || File.Exists(path + ".previous")) throw new IOException("Replay is missing.");
            return new T();
        }
        CheckPath(Path.GetDirectoryName(path));
        var bytes = Read(path);
        var plain = ProtectedData.Unprotect(bytes, null, DataProtectionScope.CurrentUser);
        var value = json.Deserialize<T>(Encoding.UTF8.GetString(plain));
        if (value == null) throw new InvalidDataException();
        Validate(value);
        version = Digest(bytes);
        return value;
    }

    internal void Save(T library)
    {
        Validate(library);
        var plain = Encoding.UTF8.GetBytes(json.Serialize(library));
        var bytes = ProtectedData.Protect(plain, null, DataProtectionScope.CurrentUser);
        if (bytes.Length > MaxBytes) throw new InvalidDataException();
        var folder = Directory.CreateDirectory(Path.GetDirectoryName(path));
        CheckPath(folder.FullName);
        var temp = path + "." + Guid.NewGuid().ToString("N") + ".tmp";
        var backup = path + ".previous";
        // Keep the lock shared with older Replay versions. An existing
        // handle does not imply ownership. Allow a short overlap to finish,
        // then compare the on-disk version while we own the mutex.
        using var gate = new System.Threading.Mutex(false, @"Local\ReflexCore.Replay.Save");
        try
        {
            if (!gate.WaitOne(80)) throw new IOException("Replay is being saved.");
        }
        catch (System.Threading.AbandonedMutexException)
        {
            // We now own the lock. The same version check below still applies.
        }
        try
        {
            if (File.Exists(backup)) CheckPath(backup);
            if ((File.Exists(path) ? Digest(Read(path)) : null) != version) throw new IOException("Replay changed.");
            using (var stream = new FileStream(temp, FileMode.CreateNew, FileAccess.Write, FileShare.None))
            {
                stream.Write(bytes, 0, bytes.Length);
                stream.Flush(true);
            }
            if (!Read(temp).SequenceEqual(bytes)) throw new IOException();
            if (version == null) File.Move(temp, path);
            else File.Replace(temp, path, keepPrevious ? backup : null);
            version = Digest(bytes);
        }
        finally
        {
            gate.ReleaseMutex();
            if (File.Exists(temp)) File.Delete(temp);
        }
    }
}
