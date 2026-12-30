using System;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Security.Cryptography;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using static ReflexCore.Studio.OrdinaryFile;

namespace ReflexCore.Studio;

internal enum ReplayFileLessonMode { ExactBytes, Columns, TableData, StableColumns }
internal enum ReplayFileLessonResult { Confirmed, Mismatch, Unknown, Cancelled, Refused }

internal readonly struct ReplayFileCheck
{
    public ReplayFileLessonResult State { get; }
    public string Detail { get; }
    internal ReplayFileCheck(ReplayFileLessonResult state, string detail = null) { State = state; Detail = detail; }
}

// An operator-selected reference for a file comparison. No path, contents or
// permission is transferred to a candidate. The selected mode has one meaning.
internal sealed class ReplayFileLesson
{
    internal const int FileLimit = 12;
    const int MaxBytes = 4 * 1024 * 1024, HorizonMs = 5500;
    static readonly SemaphoreSlim reader = new(1, 1);

    readonly struct FileKey
    {
        readonly uint volume, low, high;
        internal FileKey(HandleInfo info) { volume = info.Volume; low = info.IndexLow; high = info.IndexHigh; }
        internal bool Same(FileKey other) => volume == other.volume && low == other.low && high == other.high;
    }

    sealed class Sample
    {
        internal FileKey Folder, File;
        internal uint Length;
        internal long Written;
        internal byte[] Bytes;
        internal ReplayTableShape Table;

        internal bool SameRevision(Sample other) => File.Same(other.File) && Folder.Same(other.Folder) &&
            Written == other.Written && Bytes.SequenceEqual(other.Bytes);
    }

    sealed class ReadResult
    {
        internal readonly ReplayFileLessonResult State;
        internal readonly Sample Sample;
        internal ReadResult(ReplayFileLessonResult state, Sample sample = null) { State = state; Sample = sample; }
    }

    readonly (FileKey File, byte[] PathHash)[] originals;
    readonly byte[] expected;
    readonly ReplayTableShape table;
    readonly ReplayColumnRule rule;
    internal ReplayFileLessonMode Mode { get; }
    internal string Description => rule?.Description;

    ReplayFileLesson(ReplayFileLessonMode mode, string[] paths, Sample[] samples, ReplayColumnRule rule = null)
    {
        Mode = mode;
        originals = samples.Select((s, i) => (s.File, PathHash(paths[i]))).ToArray();
        expected = mode == ReplayFileLessonMode.ExactBytes ? samples[0].Bytes : null;
        table = samples[0].Table;
        this.rule = rule;
    }

    static byte[] PathHash(string path) => Hash(Encoding.Unicode.GetBytes(path.ToUpperInvariant()));

    static byte[] Hash(byte[] bytes)
    {
        using var sha = SHA256.Create();
        return sha.ComputeHash(bytes);
    }

    static bool DeviceName(string name)
    {
        var stem = name.Split('.')[0].TrimEnd(' ').ToUpperInvariant();
        return stem is "CON" or "NUL" or "AUX" or "PRN" or "CONIN$" or "CONOUT$" or "CLOCK$" ||
            (stem.Length == 4 && (stem.StartsWith("COM", StringComparison.Ordinal) ||
                stem.StartsWith("LPT", StringComparison.Ordinal)) && "0123456789\u00b9\u00b2\u00b3".Contains(stem[3]));
    }

    static bool Allowed(string path, ReplayFileLessonMode mode)
    {
        if (mode is not (ReplayFileLessonMode.ExactBytes or ReplayFileLessonMode.Columns or ReplayFileLessonMode.TableData or ReplayFileLessonMode.StableColumns) ||
            string.IsNullOrEmpty(path) || path.Length < 4 || path.Length > 32767 || !char.IsLetter(path[0]) ||
            path[1] != ':' || path[2] != '\\' || path.IndexOf(':', 2) >= 0 ||
            path != Path.GetFullPath(path) ||
            (mode != ReplayFileLessonMode.ExactBytes && ReplayTableShape.Delimiter(path) == '\0'))
            return false;
        var invalid = Path.GetInvalidFileNameChars();
        return path.Substring(3).Split('\\').All(p => p.Length != 0 && p.Length <= 255 && !p.EndsWith(".") &&
            !p.EndsWith(" ") && p.IndexOfAny(invalid) < 0 && !DeviceName(p));
    }

    internal static void CheckTime(Stopwatch clock, CancellationToken stop)
    {
        stop.ThrowIfCancellationRequested();
        if (clock.ElapsedMilliseconds >= HorizonMs) throw new TimeoutException();
    }

    static Sample Read(string path, ReplayFileLessonMode mode, ReplayFileLesson forbidden, Stopwatch clock, CancellationToken stop)
    {
        CheckTime(clock, stop);
        return WithFolder(Path.GetDirectoryName(path), false, parent =>
        {
            using var handle = CreateFile(path, 0x80000000u, 1u, IntPtr.Zero, 3, OpenLink, IntPtr.Zero);
            if (handle.IsInvalid) throw new IOException();
            var info = Validate(handle, false);
            var id = new FileKey(info);
            if (forbidden != null && forbidden.originals.Any(o => id.Same(o.File))) throw new InvalidDataException();
            if (info.SizeHigh != 0 || info.SizeLow == 0 || info.SizeLow > MaxBytes) throw new InvalidDataException();

            using var stream = new FileStream(handle, FileAccess.Read);
            byte[] data = new byte[info.SizeLow];
            int offset = 0;
            while (offset < data.Length)
            {
                CheckTime(clock, stop);
                int count = stream.Read(data, offset, Math.Min(65536, data.Length - offset));
                if (count == 0) throw new IOException();
                offset += count;
            }
            var end = Validate(handle, false);
            if (!id.Same(new FileKey(end)) || info.SizeLow != end.SizeLow || info.SizeHigh != end.SizeHigh ||
                info.WrittenLow != end.WrittenLow || info.WrittenHigh != end.WrittenHigh) throw new IOException();
            var result = new Sample {
                Folder = new FileKey(parent), File = id, Length = end.SizeLow, Written = ((long)end.WrittenHigh << 32) | end.WrittenLow,
                Bytes = Hash(data),
                Table = mode == ReplayFileLessonMode.ExactBytes ? null :
                    ReplayTableShape.Read(data, ReplayTableShape.Delimiter(path), mode, clock, stop),
            };
            CheckTime(clock, stop);
            return result;
        }) ?? throw new IOException();
    }

    // Let each path settle independently. A stalled driver can hold the one
    // reader but cannot keep queued checks alive past their own deadlines.
    static async Task<Sample> ReadOne(string path, ReplayFileLessonMode mode, ReplayFileLesson forbidden,
        Stopwatch clock, CancellationToken stop)
    {
        int left = (int)Math.Max(0L, HorizonMs - clock.ElapsedMilliseconds);
        if (left == 0 || !await reader.WaitAsync(left, stop).ConfigureAwait(false)) throw new TimeoutException();
        try { return Read(path, mode, forbidden, clock, stop); }
        finally { reader.Release(); }
    }

    static async Task<ReadResult> Pair(string path, ReplayFileLessonMode mode, ReplayFileLesson forbidden,
        CancellationToken stop, TaskCompletionSource<bool> next = null)
    {
        if (stop.IsCancellationRequested) return new(ReplayFileLessonResult.Cancelled);
        var clock = Stopwatch.StartNew();
        var work = Task.Run(async () =>
        {
            try
            {
                if (!Allowed(path, mode)) return new ReadResult(ReplayFileLessonResult.Refused);
                if (forbidden != null)
                {
                    var hash = PathHash(path);
                    if (forbidden.originals.Any(o => o.PathHash.SequenceEqual(hash))) return new ReadResult(ReplayFileLessonResult.Refused);
                }
                // The digest and identity establish stability. Only decode the second read.
                var first = await ReadOne(path, ReplayFileLessonMode.ExactBytes, forbidden, clock, stop).ConfigureAwait(false);
                long completed = clock.ElapsedTicks;
                // Even a full batch of these small files fits in one file budget.
                // Only the first digest is kept while the path settles.
                if (first.Length <= MaxBytes / FileLimit) next?.TrySetResult(true);
                // Wait from the first completed read. A timer waking a little
                // early must not shorten the required monotonic interval.
                long settle = (Stopwatch.Frequency * PendingReadback.SettleMs + 999) / 1000;
                long left;
                while ((left = settle - (clock.ElapsedTicks - completed)) > 0)
                {
                    CheckTime(clock, stop);
                    await Task.Delay((int)Math.Max(1L, (left * 1000 + Stopwatch.Frequency - 1) / Stopwatch.Frequency), stop)
                        .ConfigureAwait(false);
                }
                var second = await ReadOne(path, mode, forbidden, clock, stop).ConfigureAwait(false);
                CheckTime(clock, stop);
                return first.SameRevision(second) ? new ReadResult(ReplayFileLessonResult.Confirmed, second) :
                    new ReadResult(ReplayFileLessonResult.Unknown);
            }
            catch (OperationCanceledException) { return new ReadResult(ReplayFileLessonResult.Cancelled); }
            catch (Exception ex) when (ex is InvalidDataException or ArgumentException or NotSupportedException)
            { return new ReadResult(ReplayFileLessonResult.Refused); }
            catch (Exception) { return new ReadResult(ReplayFileLessonResult.Unknown); }
        });

        // A filesystem driver may delay a synchronous read. Stop/timeout can
        // return to the panel while the one worker still owns its handles.
        using var timer = CancellationTokenSource.CreateLinkedTokenSource(stop);
        try
        {
            var limit = Task.Delay(Math.Max(0, HorizonMs - (int)clock.ElapsedMilliseconds), timer.Token);
            var ready = await Task.WhenAny(work, limit).ConfigureAwait(false);
            if (stop.IsCancellationRequested) return new(ReplayFileLessonResult.Cancelled);
            return ready == work && clock.ElapsedMilliseconds < HorizonMs ? await work.ConfigureAwait(false) :
                new ReadResult(ReplayFileLessonResult.Unknown);
        }
        finally { timer.Cancel(); }
    }

    internal static async Task<ReplayFileLesson> LearnAsync(string samplePath, ReplayFileLessonMode mode, CancellationToken stop)
    {
        if (mode == ReplayFileLessonMode.StableColumns) throw new InvalidDataException("This rule requires three examples and review.");
        var read = await Pair(samplePath, mode, null, stop).ConfigureAwait(false);
        stop.ThrowIfCancellationRequested();
        if (read.Sample == null || read.Sample.Table?.Error != null)
            throw new IOException("The reference could not be qualified for this lesson.");
        return new ReplayFileLesson(mode, new[] { samplePath }, new[] { read.Sample });
    }

    // The operator reviews a description. Only approval makes the comparison
    // available, and each set of candidates is still selected separately.
    internal sealed class Proposal
    {
        readonly ReplayFileLesson proposed;
        internal Proposal(ReplayFileLesson lesson) => proposed = lesson;
        public string Description => proposed.Description;
        public ReplayFileLesson Approve() => proposed;
    }

    internal static async Task<Proposal> ProposeAsync(string[] examples, CancellationToken stop)
    {
        const ReplayFileLessonMode mode = ReplayFileLessonMode.StableColumns;
        if (examples?.Length != 3 || examples.Distinct(StringComparer.OrdinalIgnoreCase).Count() != 3)
            throw new InvalidDataException("Choose three separate examples.");
        var paths = (string[])examples.Clone();
        var reads = await Task.WhenAll(paths.Select(p => Pair(p, mode, null, stop))).ConfigureAwait(false);
        stop.ThrowIfCancellationRequested();
        var samples = reads.Select(r => r.Sample).ToArray();
        for (int i = 0; i < samples.Length; i++)
        {
            if (samples[i]?.Table == null) throw new InvalidDataException($"Example {i + 1} could not be verified. Choose three stable local tables.");
            if (samples[i].Table.Error != null) throw new InvalidDataException($"Example {i + 1}. {samples[i].Table.Error}");
            for (int j = 0; j < i; j++)
                if (samples[i].File.Same(samples[j].File)) throw new InvalidDataException("Choose three independent files.");
        }
        var rule = samples[0].Table.Infer(samples[1].Table, samples[2].Table);
        return new Proposal(new ReplayFileLesson(mode, paths, samples, rule));
    }

    internal Task<ReplayFileCheck>[] StartChecks(string[] paths, CancellationToken stop)
    {
        if (paths == null || paths.Length is < 1 or > FileLimit) throw new ArgumentOutOfRangeException(nameof(paths));
        // All reads share one worker. Limit the number of large files whose
        // 5.5 s clocks run together so parsing a full batch cannot eat the last
        // files' budgets. A small first sample releases its place immediately.
        var lanes = new Task[4];
        var checks = new Task<ReplayFileCheck>[paths.Length];
        for (int i = 0; i < paths.Length; ++i)
        {
            int lane = i % lanes.Length;
            var next = new TaskCompletionSource<bool>(TaskCreationOptions.RunContinuationsAsynchronously);
            checks[i] = CheckNext(paths[i], stop, lanes[lane], next);
            lanes[lane] = next.Task;
        }
        return checks;
    }

    internal Task<ReplayFileCheck> CheckAsync(string candidatePath, CancellationToken stop) =>
        CheckNext(candidatePath, stop, null, null);

    async Task<ReplayFileCheck> CheckNext(string candidatePath, CancellationToken stop, Task previous, TaskCompletionSource<bool> next)
    {
        if (previous != null) await previous.ConfigureAwait(false);
        ReadResult read;
        try { read = await Pair(candidatePath, Mode, this, stop, next).ConfigureAwait(false); }
        finally { next?.TrySetResult(true); }
        if (stop.IsCancellationRequested) return new(ReplayFileLessonResult.Cancelled);
        if (read.Sample == null) return new(read.State);
        string error = Mode != ReplayFileLessonMode.ExactBytes
            ? table.Difference(read.Sample.Table) ?? rule?.Difference(read.Sample.Table.Series)
            : expected.SequenceEqual(read.Sample.Bytes) ? null : "Contents differ.";
        return error == null ? new(ReplayFileLessonResult.Confirmed) : new(ReplayFileLessonResult.Mismatch, error);
    }
}
