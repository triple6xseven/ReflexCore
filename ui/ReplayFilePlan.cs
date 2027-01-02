using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Threading;
using System.Threading.Tasks;
using static ReflexCore.Studio.OrdinaryFile;
using static ReflexCore.Studio.FilePublication;

namespace ReflexCore.Studio;

// A plan is an in-memory list of specific file versions. Changes to a task
// discard it. No directory enumeration or wildcard evaluation during apply.
internal sealed partial class ReplayFilePlan
{
    internal sealed class Entry
    {
        internal readonly HandleInfo Version;
        internal byte[] ReviewedDigest;
        internal Entry(string path, HandleInfo version, string note)
        {
            Path = path;
            Version = version;
            Note = note;
        }
        public string Path { get; }
        public string Name => System.IO.Path.GetFileName(Path);
        public string OutputName { get; internal set; }
        public string Location { get; internal set; }
        internal bool ShowTime, ShowParent;
        internal string Parent => System.IO.Path.GetDirectoryName(Path);
        internal ulong Written => ((ulong)Version.WrittenHigh << 32) | Version.WrittenLow;
        internal bool KnownTime => Written != 0 && Written <= (ulong)DateTime.SpecifyKind(DateTime.MaxValue, DateTimeKind.Utc).ToFileTimeUtc();
        string Modified => KnownTime ? DateTime.FromFileTime((long)Written).ToString("yyyy-MM-dd HH:mm:ss",
            System.Globalization.CultureInfo.InvariantCulture) : "Unknown";
        public string DisplayPath => Location ?? Path;
        public string Hint => DisplayPath + Environment.NewLine + "Modified   ·   " + Modified;
        public string Note { get; internal set; }
        public long Bytes => ((long)Version.SizeHigh << 32) + Version.SizeLow;
        public bool Available => Note == "";
        public bool Selected { get; set; }
        public string Summary => (ShowParent ? System.IO.Path.GetFileName(Parent) + " / " : "") +
            Name + (OutputName != null && OutputName != Name ? $"   →   {OutputName}" : "") +
            $"   ·   {Size(Bytes)}" + (ShowTime ? "   ·   " + Modified : "") + (Available ? "" : "   ·   " + Note);
    }

    internal const int Limit = 5000;
    internal readonly ReplayRequest Request;
    internal readonly List<Entry> Files = new();
    internal int Skipped, Visited, Found, Verified, Failed;
    internal long Bytes, Free;
    internal bool Partial, Stopped;
    HandleInfo destination;
    int consumed;
    internal ReplayFileLesson ApprovedRule { get; private set; }
    internal string VerifiedColumns { get; private set; }
    internal ReplaySelection SuggestedSelection { get; private set; }
    internal ReplaySelection.Match? Demonstration { get; private set; }
    internal ReplaySelection AppliedSelection { get; private set; }
    ReplayChoiceOffer chosen;

    internal bool CanRank => Request.Intent is ReplayIntent.Copy or ReplayIntent.Find &&
        Request.Selection == null && !Partial && Skipped == 0 && Files.Count >= 3 &&
        Files.All(f => f.Available && f.KnownTime && (f.Version.IndexHigh | f.Version.IndexLow) != 0);

    internal bool CanLearn => Request.Intent == ReplayIntent.Copy && CanRank;

    // Apply the hint to the current list only. No new scan or file operation.
    internal void UseChoice(ReplayChoiceOffer offer)
    {
        if (Volatile.Read(ref consumed) != 0 || !CanLearn || offer != null && offer.Owner != this)
            throw new InvalidOperationException();
        foreach (var f in Files) f.Selected = offer == null || offer.Includes(f);
        chosen = offer;
    }

    internal ReplayRequest Template
    {
        get
        {
            if (Stopped || Partial || Failed != 0 || Files.Count == 0) return null;
            if (Request.Intent == ReplayIntent.Find) return Request;
            if (Request.Intent != ReplayIntent.Copy || Verified == 0) return null;
            var task = ApprovedRule == null ? Request : Request.RequireColumns(ApprovedRule.Columns);
            return AppliedSelection == null ? task : task.Select(AppliedSelection);
        }
    }

    ReplayFilePlan(ReplayRequest request) => Request = request;

    internal static string Size(long bytes)
    {
        string[] units = { "B", "KiB", "MiB", "GiB", "TiB" };
        double n = bytes;
        int i = 0;
        while (n >= 1024 && i < units.Length - 1) { n /= 1024; ++i; }
        return $"{n:0.##} {units[i]}";
    }

    internal static string Folder(string raw)
    {
        if (string.IsNullOrWhiteSpace(raw) || raw.Length < 3 || raw[1] != ':' || raw[2] != '\\' ||
            raw.IndexOfAny(Path.GetInvalidPathChars()) >= 0 || raw.IndexOf(':', 2) >= 0 ||
            raw.Split('\\').Any(s => s.EndsWith(".") || s.EndsWith(" "))) throw new InvalidDataException();
        string full = Path.GetFullPath(raw);
        if (full.Length > 3) full = full.TrimEnd('\\');
        return full;
    }

    // Only ordinary local folders. A missed subtree stays visible in the count.
    static bool InFolder(string root, Action<HandleInfo> body) =>
        WithFolder(root, false, parent => { body(parent); return root; }) != null;

    static bool Same(string a, string b) => string.Equals(a, b, StringComparison.OrdinalIgnoreCase);
    static bool CannotRead(Exception error) => error is IOException or UnauthorizedAccessException or
        InvalidDataException or NotSupportedException or System.Security.SecurityException or ArgumentException;

    static bool Exists(string path)
    {
        using var file = CreateFile(path, 0x80, 7, IntPtr.Zero, 3, OpenLink | BackupSemantics, IntPtr.Zero);
        return !file.IsInvalid || Marshal.GetLastWin32Error() != 2;
    }

    internal static ReplayFilePlan Preview(ReplayRequest request, IProgress<string> progress, CancellationToken stop) =>
        Scan(request, progress, stop, null);

    internal ReplayFilePlan Follow(ReplayRequest request, CancellationToken stop)
    {
        if (Request.Intent != ReplayIntent.Find || Partial || !request.Writes ||
            !Same(Request.Source, request.Source) || Request.Extension != request.Extension) throw new InvalidDataException();
        return Scan(request, null, stop, this);
    }

    static ReplayFilePlan Scan(ReplayRequest request, IProgress<string> progress, CancellationToken stop, ReplayFilePlan found)
    {
        stop.ThrowIfCancellationRequested();
        bool measure = request.Intent == ReplayIntent.Measure;
        if (!(measure || request.Writes || request.Intent == ReplayIntent.Find) ||
            !measure && !System.Text.RegularExpressions.Regex.IsMatch(request.Extension ?? "", @"\A\.[a-z0-9]{1,12}\z"))
            throw new InvalidDataException();
        var roots = request.Source == ReplayRequest.Everywhere
            ? DriveInfo.GetDrives().Where(d => d.DriveType == DriveType.Fixed && d.IsReady).Select(d => d.Name).ToArray()
            : new[] { Folder(request.Source) };
        if (roots.Length == 0) throw new DirectoryNotFoundException();
        string dest = request.Writes ? Folder(request.Destination) : "";
        var plan = new ReplayFilePlan(request.WithFolders(request.Source, dest));
        if (measure) plan.PrepareCacheReview(roots);
        if (request.Writes && (roots.Any(r => Same(r, dest)) || !InFolder(dest, h => plan.destination = h)))
            throw new InvalidDataException();
        if (request.Writes) plan.Free = new DriveInfo(Path.GetPathRoot(dest)).AvailableFreeSpace;
        // “Copy them” means these results only. Never widen the scope by
        // rescanning or approving a file that arrived after the search.
        if (found != null)
        {
            // A follow-up still has the exclusions of its original search.
            // Do not infer a folder-wide ranking from an incomplete sample.
            plan.Skipped = found.Skipped;
            foreach (var old in found.Files)
            {
                stop.ThrowIfCancellationRequested();
                plan.Files.Add(new Entry(old.Path, old.Version, ""));
                plan.Found++;
                plan.Bytes += old.Bytes;
            }
            plan.PrepareList(stop);
            return plan;
        }
        var queue = new Stack<string>(roots);
        var timer = Stopwatch.StartNew();
        while (queue.Count != 0 && !plan.Partial)
        {
            stop.ThrowIfCancellationRequested();
            string folder = queue.Pop();
            bool top = roots.Contains(folder, StringComparer.OrdinalIgnoreCase);
            try
            {
                if (!InFolder(folder, _ =>
                {
                    foreach (var item in new DirectoryInfo(folder).EnumerateFileSystemInfos())
                    {
                        stop.ThrowIfCancellationRequested();
                        if (++plan.Visited % 64 == 0 && timer.ElapsedMilliseconds >= 250)
                        {
                            progress?.Report($"Scanned {plan.Visited:N0} items   ·   {plan.Found:N0} found   ·   {Size(plan.Bytes)}");
                            timer.Restart();
                        }
                        try
                        {
                            // Unrelated files (for example desktop.ini) cannot
                            // change a ranking. A missed subtree still can.
                            if (!measure && item is FileInfo && !Same(item.Extension, request.Extension)) continue;
                            if ((item.Attributes & (FileAttributes.ReparsePoint | FileAttributes.Offline |
                                FileAttributes.System | (FileAttributes)0x00440000)) != 0 ||
                                item.Name.EndsWith(".") || item.Name.EndsWith(" ") || item.Name.Contains(":"))
                            { plan.Skipped++; continue; }
                            if (item is DirectoryInfo)
                            {
                                if (!Same(item.FullName, dest)) queue.Push(item.FullName);
                                continue;
                            }
                            using var handle = CreateFile(item.FullName, 0x80, 7, IntPtr.Zero, 3, OpenLink, IntPtr.Zero);
                            var info = Validate(handle, false);
                            var entry = new Entry(item.FullName, info, "");
                            plan.Found++;
                            plan.Bytes += entry.Bytes;
                            // Include every accessible file in cache totals, retaining only the largest rows.
                            if (measure)
                            {
                                plan.ConsiderForCleanup(entry);
                                if (plan.Files.Count < 20 || entry.Bytes > plan.Files[19].Bytes)
                                {
                                    plan.Files.Add(entry);
                                    plan.Files.Sort((a, b) => b.Bytes.CompareTo(a.Bytes));
                                    if (plan.Files.Count > 20) plan.Files.RemoveAt(20);
                                }
                                continue;
                            }
                            if (request.Selection is { PerFolder: false })
                            {
                                request.Selection.Consider(plan.Files, entry);
                                continue;
                            }
                            plan.Files.Add(entry);
                            if (plan.Files.Count == Limit) { plan.Partial = true; break; }
                        }
                        catch (Exception ex) when (CannotRead(ex)) { plan.Skipped++; }
                    }
                })) throw new DirectoryNotFoundException();
            }
            catch (Exception ex) when (CannotRead(ex) && (!top || roots.Length > 1)) { plan.Skipped++; }
        }
        plan.PrepareList(stop);
        return plan;
    }

    void PrepareList(CancellationToken stop)
    {
        stop.ThrowIfCancellationRequested();
        // Rank the candidates first. A conflict at the destination must not
        // cause an older or smaller file to take an approved slot.
        if (Request.Selection != null) Request.Selection.Apply(Files, Partial);
        else Files.Sort((a, b) => b.Bytes.CompareTo(a.Bytes));
        if (Request.Writes) AssignOutputs(stop);
    }

    // Number colliding source names in path order, reserving names such as
    // "app (2).ipa" that are already real inputs. An occupied output is never
    // a reason to increment the suffix on Repeat or to replace a file.
    void AssignOutputs(CancellationToken stop)
    {
        var names = new HashSet<string>(Files.Select(f => f.Name), StringComparer.OrdinalIgnoreCase);
        var counts = new Dictionary<string, int>(StringComparer.OrdinalIgnoreCase);
        foreach (var f in Files.OrderBy(f => f.Path, StringComparer.OrdinalIgnoreCase))
        {
            stop.ThrowIfCancellationRequested();
            f.OutputName = f.Name;
            if (counts.TryGetValue(f.Name, out int number))
            {
                if (Request.Intent == ReplayIntent.Move) f.Note = "Same name in this list";
                else
                {
                    do
                    {
                        f.OutputName = Path.GetFileNameWithoutExtension(f.Name) + " (" + (++number).ToString(
                            System.Globalization.CultureInfo.InvariantCulture) + ")" + Path.GetExtension(f.Name);
                    } while (!names.Add(f.OutputName));
                }
            }
            counts[f.Name] = Math.Max(1, number);
            if ((f.Version.Attributes & FileAttributes.ReadOnly) != 0) f.Note = "Read-only file";
            else if (Request.Intent == ReplayIntent.Move && destination.Volume != f.Version.Volume)
                f.Note = "Different drive · use Copy";
            else if (f.OutputName.Length > 255) f.Note = "Name too long";
            else if (Exists(Path.Combine(Request.Destination, f.OutputName))) f.Note = "Name already in use";
            f.Selected = f.Available;
        }
    }

    // CopyFileEx keeps alternate streams, including the zone of downloaded
    // files. The temporary file is renamed only after an independent hash.
    delegate uint CopyProgress(long size, long done, long streamSize, long streamDone, uint stream,
        uint reason, IntPtr source, IntPtr target, IntPtr data);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    static extern bool CopyFileEx(string from, string to, CopyProgress callback, IntPtr data, IntPtr cancel, uint flags);

    static byte[] Hash(Stream file, CancellationToken stop)
    {
        using var sha = SHA256.Create();
        byte[] buffer = new byte[128 * 1024];
        int n;
        while ((n = file.Read(buffer, 0, buffer.Length)) != 0)
        {
            stop.ThrowIfCancellationRequested();
            sha.TransformBlock(buffer, 0, n, null, 0);
        }
        sha.TransformFinalBlock(Array.Empty<byte>(), 0, 0);
        return sha.Hash;
    }

    static bool IsFile(HandleInfo a, HandleInfo b) => a.Volume == b.Volume &&
        a.IndexLow == b.IndexLow && a.IndexHigh == b.IndexHigh && a.CreatedLow == b.CreatedLow && a.CreatedHigh == b.CreatedHigh;

    // The operator approves a rule separately. Transfer only the test for a
    // correct output. No path, click, account or write permission is learned.
    internal async Task RestrictAsync(ReplayFileLesson rule, CancellationToken stop)
    {
        if (rule?.Mode != ReplayFileLessonMode.StableColumns || Request.Intent != ReplayIntent.Copy ||
            Request.RequiredColumns != null && Request.RequiredColumns != rule.Columns ||
            Request.Extension is not (".csv" or ".tsv") || Interlocked.CompareExchange(ref consumed, 2, 0) != 0)
            throw new InvalidOperationException();
        var candidates = Files.Where(f => f.Available).ToArray();
        if (candidates.Length > ReplayFileLesson.FileLimit)
            throw new InvalidDataException("Choose a folder with at most 12 reports to check.");
        if (candidates.Length > 0)
        {
            var results = await Task.WhenAll(rule.StartChecks(candidates.Select(f => f.Path).ToArray(), stop))
                .ConfigureAwait(false);
            stop.ThrowIfCancellationRequested();
            for (int i = 0; i < candidates.Length; ++i)
            {
                var f = candidates[i];
                var check = results[i];
                if (check.State == ReplayFileLessonResult.Confirmed && check.Digest != null &&
                    ReplayOutput.SameFileVersion(f.Version, check.Version)) f.ReviewedDigest = check.Digest;
                else
                {
                    f.Selected = false;
                    f.Note = check.Detail ?? "Could not verify with the approved rule";
                }
            }
        }
        ApprovedRule = rule;
        Volatile.Write(ref consumed, 0);
    }

    static void CheckPublished(string path, Microsoft.Win32.SafeHandles.SafeFileHandle original)
    {
        // NTFS can inherit a recently deleted name's creation time on rename.
        // Compare both live handles after publication, not that earlier stamp.
        var current = Validate(original, false);
        using var result = CreateFile(path, 0x80, 7, IntPtr.Zero, 3, OpenLink, IntPtr.Zero);
        if (!ReplayOutput.SameFileVersion(current, Validate(result, false))) throw new IOException();
    }

    static void Transfer(Entry entry, string dest, bool move, CancellationToken stop)
    {
        stop.ThrowIfCancellationRequested();
        using var input = CreateFile(entry.Path, move ? 0x10080u : 0x80000000u, 1, IntPtr.Zero, 3, OpenLink, IntPtr.Zero);
        var before = Validate(input, false);
        if (!ReplayOutput.SameFileVersion(entry.Version, before) || Exists(dest) ||
            (before.Attributes & (FileAttributes.ReadOnly | FileAttributes.System)) != 0) throw new IOException();
        if (move)
        {
            stop.ThrowIfCancellationRequested();
            Publish(input, dest, false);
            CheckPublished(dest, input);
            if (Exists(entry.Path)) throw new IOException();
            return;
        }
        string temp = Path.Combine(Path.GetDirectoryName(dest), ".replay-" + Guid.NewGuid().ToString("N") + ".part");
        if (!CopyFileEx(entry.Path, temp, (a,b,c,d,e,f,g,h,i) => stop.IsCancellationRequested ? 1u : 0u,
            IntPtr.Zero, IntPtr.Zero, 1))
        {
            stop.ThrowIfCancellationRequested();
            throw new IOException();
        }
        using var output = CreateFile(temp, 0x80010080, 1, IntPtr.Zero, 3, OpenLink, IntPtr.Zero);
        Validate(output, false);
        using var source = new FileStream(input, FileAccess.Read);
        using var target = new FileStream(output, FileAccess.Read);
        bool published = false;
        try
        {
            var digest = Hash(source, stop);
            if (entry.ReviewedDigest != null && !digest.SequenceEqual(entry.ReviewedDigest) ||
                source.Length != target.Length || !digest.SequenceEqual(Hash(target, stop)) ||
                !ReplayOutput.SameFileVersion(before, Validate(input, false))) throw new IOException();
            stop.ThrowIfCancellationRequested();
            Publish(output, dest, false);
            published = true;
            CheckPublished(dest, output);
        }
        finally { if (!published) Remove(output); }
    }

    internal void Apply(IProgress<string> progress, CancellationToken stop)
    {
        if (!Request.Writes || Request.RequiredColumns != null && ApprovedRule?.Columns != Request.RequiredColumns ||
            Interlocked.Exchange(ref consumed, 1) != 0) throw new InvalidOperationException();
        var selected = Files.Where(f => f.Available && f.Selected).ToArray();
        if (selected.Length == 0 || ApprovedRule != null && selected.Any(f => f.ReviewedDigest == null))
            throw new InvalidDataException();
        bool learn = CanLearn && selected.Length < Files.Count && selected.Length <= 100;
        if (!InFolder(Request.Destination, current =>
        {
            if (!IsFile(current, destination)) throw new IOException();
            var timer = Stopwatch.StartNew();
            var drive = new DriveInfo(Path.GetPathRoot(Request.Destination));
            foreach (var f in selected)
            {
                if (stop.IsCancellationRequested) { Stopped = true; break; }
                if (Verified + Failed == 0 || timer.ElapsedMilliseconds >= 200)
                {
                    progress?.Report($"{(Request.Intent == ReplayIntent.Move ? "Moving" : "Copying")} {Verified + Failed + 1} of {selected.Length}   ·   {f.Name}");
                    timer.Restart();
                }
                try
                {
                    if (Request.Intent == ReplayIntent.Copy && f.Bytes > drive.AvailableFreeSpace)
                    {
                        f.Note = "Not enough free space";
                        Failed++;
                        continue;
                    }
                    string output = Path.Combine(Request.Destination, f.OutputName);
                    if (!InFolder(Path.GetDirectoryName(f.Path), _ => Transfer(f, output,
                        Request.Intent == ReplayIntent.Move, stop))) throw new IOException();
                    f.Location = output;
                    f.Note = Request.Intent == ReplayIntent.Move ? "Move verified" : "Copy verified";
                    Verified++;
                }
                catch (OperationCanceledException) { Stopped = true; break; }
                catch (Exception ex) when (CannotRead(ex))
                {
                    f.Note = "Could not verify · check both folders";
                    Failed++;
                }
            }
        })) throw new DirectoryNotFoundException();
        foreach (var f in Files.Where(f => f.Available)) f.Note = f.Selected ? "Not processed" : "Not selected";
        if (Stopped || stop.IsCancellationRequested || Failed != 0 || Verified != selected.Length) return;
        if (learn && chosen != null && selected.Length == chosen.Count && selected.All(chosen.Includes))
        {
            // Repeat keeps the accepted limit, but the suggestion cannot teach itself.
            AppliedSelection = chosen.Rule;
        }
        else if (learn)
        {
            // Transfer already verified the winners. An outdated alternative
            // invalidates only this lesson, never the successful copies.
            foreach (var f in Files)
            {
                if (stop.IsCancellationRequested) return;
                if (f.Selected || MatchesPreview(f)) continue;
                f.Note = "Not selected · source changed or unavailable · lesson skipped";
                return;
            }
            if (stop.IsCancellationRequested) return;
            Demonstration = ReplaySelection.Explain(Files, selected);
            SuggestedSelection = ReplaySelection.Unique(Demonstration.Value, selected.Length);
        }
        if (!Partial && Skipped == 0) VerifiedColumns = ApprovedRule?.LearnableColumns;
    }
}
