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

internal enum ReplayFileLessonMode { ExactBytes, Columns, TableData }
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
    const int MaxBytes = 4 * 1024 * 1024, HorizonMs = 5500;
    static readonly SemaphoreSlim workers = new(1, 1);

    readonly struct FileKey
    {
        readonly uint volume, low, high;
        internal FileKey(HandleInfo info) { volume = info.Volume; low = info.IndexLow; high = info.IndexHigh; }
        internal bool Same(FileKey other) => volume == other.volume && low == other.low && high == other.high;
    }

    sealed class Sample
    {
        internal FileKey Folder, File;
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

    readonly FileKey original;
    readonly byte[] pathFingerprint, expected;
    readonly ReplayTableShape table;
    internal ReplayFileLessonMode Mode { get; }

    ReplayFileLesson(ReplayFileLessonMode mode, Sample sample, byte[] pathFingerprint)
    {
        Mode = mode;
        original = sample.File;
        expected = mode == ReplayFileLessonMode.ExactBytes ? sample.Bytes : null;
        table = sample.Table;
        this.pathFingerprint = pathFingerprint;
    }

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
        if (mode is not (ReplayFileLessonMode.ExactBytes or ReplayFileLessonMode.Columns or ReplayFileLessonMode.TableData) ||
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

    static Sample Read(string path, ReplayFileLessonMode mode, FileKey? forbidden, Stopwatch clock, CancellationToken stop)
    {
        CheckTime(clock, stop);
        return WithFolder(Path.GetDirectoryName(path), false, parent =>
        {
            using var handle = CreateFile(path, 0x80000000u, 1u, IntPtr.Zero, 3, OpenLink, IntPtr.Zero);
            if (handle.IsInvalid) throw new IOException();
            var info = Validate(handle, false);
            var id = new FileKey(info);
            if (forbidden.HasValue && id.Same(forbidden.Value)) throw new InvalidDataException();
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
                Folder = new FileKey(parent), File = id, Written = ((long)end.WrittenHigh << 32) | end.WrittenLow,
                Bytes = Hash(data),
                Table = mode == ReplayFileLessonMode.ExactBytes ? null :
                    ReplayTableShape.Read(data, ReplayTableShape.Delimiter(path), mode == ReplayFileLessonMode.TableData, clock, stop),
            };
            CheckTime(clock, stop);
            return result;
        }) ?? throw new IOException();
    }

    static async Task<ReadResult> Pair(string path, ReplayFileLessonMode mode, FileKey? forbidden,
        byte[] forbiddenPath, CancellationToken stop)
    {
        if (stop.IsCancellationRequested) return new(ReplayFileLessonResult.Cancelled);
        var clock = Stopwatch.StartNew();
        if (!workers.Wait(0)) return new(ReplayFileLessonResult.Unknown);
        var work = Task.Run(async () =>
        {
            try
            {
                if (!Allowed(path, mode) || (forbiddenPath != null &&
                    forbiddenPath.SequenceEqual(Hash(Encoding.Unicode.GetBytes(path.ToUpperInvariant())))))
                    return new ReadResult(ReplayFileLessonResult.Refused);
                // The digest and identity establish stability. Only decode the second read.
                var first = Read(path, ReplayFileLessonMode.ExactBytes, forbidden, clock, stop);
                long completed = clock.ElapsedTicks;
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
                var second = Read(path, mode, forbidden, clock, stop);
                CheckTime(clock, stop);
                return first.SameRevision(second) ? new ReadResult(ReplayFileLessonResult.Confirmed, second) :
                    new ReadResult(ReplayFileLessonResult.Unknown);
            }
            catch (OperationCanceledException) { return new ReadResult(ReplayFileLessonResult.Cancelled); }
            catch (Exception ex) when (ex is InvalidDataException or ArgumentException or NotSupportedException)
            { return new ReadResult(ReplayFileLessonResult.Refused); }
            catch (Exception) { return new ReadResult(ReplayFileLessonResult.Unknown); }
            finally { workers.Release(); }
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
        var read = await Pair(samplePath, mode, null, null, stop).ConfigureAwait(false);
        stop.ThrowIfCancellationRequested();
        if (read.Sample == null || read.Sample.Table?.Error != null)
            throw new IOException("The reference could not be qualified for this lesson.");
        return new ReplayFileLesson(mode, read.Sample, Hash(Encoding.Unicode.GetBytes(samplePath.ToUpperInvariant())));
    }

    internal async Task<ReplayFileCheck> CheckAsync(string candidatePath, CancellationToken stop)
    {
        var read = await Pair(candidatePath, Mode, original, pathFingerprint, stop).ConfigureAwait(false);
        if (stop.IsCancellationRequested) return new(ReplayFileLessonResult.Cancelled);
        if (read.Sample == null) return new(read.State);
        string error = Mode != ReplayFileLessonMode.ExactBytes
            ? table.Difference(read.Sample.Table)
            : expected.SequenceEqual(read.Sample.Bytes) ? null : "Contents differ.";
        return error == null ? new(ReplayFileLessonResult.Confirmed) : new(ReplayFileLessonResult.Mismatch, error);
    }
}
