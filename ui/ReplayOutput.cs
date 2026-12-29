using System;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Threading;
using System.Threading.Tasks;
using static ReflexCore.Studio.OrdinaryFile;

namespace ReflexCore.Studio;

// Optional second witness. Only the exact file selected in this open panel
// can be checked. Never remove the sample, watch its folder, or open a writer.
internal sealed class ReplayOutput
{
    const int Limit = 4 * 1024 * 1024;
    readonly string path;
    readonly HandleInfo folder, file;
    readonly byte[] digest;

    ReplayOutput(string path, HandleInfo folder, HandleInfo file, byte[] digest)
    {
        this.path = path;
        this.folder = folder;
        this.file = file;
        this.digest = digest;
    }

    static bool Same(HandleInfo a, HandleInfo b) =>
        a.Volume == b.Volume && a.IndexLow == b.IndexLow && a.IndexHigh == b.IndexHigh &&
        a.CreatedLow == b.CreatedLow && a.CreatedHigh == b.CreatedHigh;

    static ReplayOutput Read(string path, ReplayOutput sample, bool onlyAbsent,
        CancellationToken cancel = default, Action<int> afterChunk = null)
    {
        var parent = Path.GetDirectoryName(path);
        return WithFolder(parent, false, dir =>
        {
            if (sample != null && !Same(dir, sample.folder)) throw new InvalidDataException();
            using var handle = CreateFile(path, onlyAbsent ? 0x80u : 0x80000000u,
                onlyAbsent ? 7u : 1u, IntPtr.Zero, 3, OpenLink, IntPtr.Zero);
            if (handle.IsInvalid && Marshal.GetLastWin32Error() == 2)
                return new ReplayOutput(path, dir, default, null);
            var id = Validate(handle, false);
            if (onlyAbsent) return sample;
            if (id.SizeHigh != 0 || id.SizeLow is 0 or > Limit || (sample != null && Same(sample.file, id)))
                throw new InvalidDataException();
            using var input = new FileStream(handle, FileAccess.Read);
            using var sha = SHA256.Create();
            byte[] bytes;
            if (!cancel.CanBeCanceled && afterChunk == null) bytes = sha.ComputeHash(input);
            else
            {
                var chunk = new byte[65536];
                int count;
                while (true)
                {
                    cancel.ThrowIfCancellationRequested();
                    count = input.Read(chunk, 0, chunk.Length);
                    if (count == 0) break;
                    if (input.Position > Limit) throw new InvalidDataException();
                    afterChunk?.Invoke(count);
                    cancel.ThrowIfCancellationRequested();
                    sha.TransformBlock(chunk, 0, count, chunk, 0);
                }
                sha.TransformFinalBlock(Array.Empty<byte>(), 0, 0);
                bytes = sha.Hash;
            }
            var end = Validate(handle, false);
            if (!Same(id, end) || input.Position != id.SizeLow || id.SizeHigh != end.SizeHigh || id.SizeLow != end.SizeLow ||
                id.WrittenLow != end.WrittenLow || id.WrittenHigh != end.WrittenHigh) throw new IOException();
            return new ReplayOutput(path, dir, id, bytes);
        }) ?? throw new InvalidDataException();
    }

    internal static ReplayOutput Remember(string path)
    {
        if (string.IsNullOrEmpty(path) || path.Length < 4 || path[1] != ':' || path[2] != '\\' ||
            path.IndexOf(':', 2) >= 0 || path != Path.GetFullPath(path) ||
            path.Substring(3).Split('\\').Any(p => p.Length == 0 || p.EndsWith(".") || p.EndsWith(" ")))
            throw new InvalidDataException();
        var sample = Read(path, null, false);
        return sample.digest == null ? throw new InvalidDataException() : sample;
    }

    internal bool IsAbsent()
    {
        try { return Read(path, this, true).digest == null; }
        catch (Exception) { return false; }
    }

    internal bool CurrentSample()
    {
        try { return SameRevision(Remember(path)); }
        catch (Exception) { return false; }
    }

    // Keep file identities and bytes private. The temporal receipt only sees
    // presence, byte equality and whether two reads identify the same revision.
    internal ReplayOutput Observe(CancellationToken cancel, Action<int> afterChunk = null)
    {
        cancel.ThrowIfCancellationRequested();
        return Read(path, this, false, cancel, afterChunk);
    }

    internal bool Present => digest != null;
    internal bool MatchesDigest(string expected) =>
        Present && BitConverter.ToString(digest).Replace("-", "") == expected;
    internal bool SameBytes(ReplayOutput other) =>
        Present && other?.digest != null && digest.SequenceEqual(other.digest);
    internal bool SameRevision(ReplayOutput other) =>
        SameBytes(other) && Same(file, other.file) &&
        file.WrittenLow == other.file.WrittenLow && file.WrittenHigh == other.file.WrittenHigh;

    internal enum Result { Pending, Matched, Different, Unknown }

    // One bounded, asynchronous read at a time. Space the two reads after
    // the first finishes, not from dispatch. Restart after any rewrite.
    internal sealed class Watch
    {
        readonly ReplayOutput sample;
        readonly Stopwatch clock = Stopwatch.StartNew();
        Task<ReplayOutput> read;
        ReplayOutput previous;
        long next;
        int reads;
        Result result;

        internal Watch(ReplayOutput sample) { this.sample = sample; }

        internal Result Poll()
        {
            if (result != Result.Pending) return result;
            if (clock.ElapsedMilliseconds >= 5500) return result = Result.Unknown;
            if (read != null)
            {
                if (!read.IsCompleted) return Result.Pending;
                var file = read.Result;
                read = null;
                bool stable = file?.SameRevision(previous) == true;
                if (stable)
                {
                    if (sample.SameBytes(file)) return result = Result.Matched;
                    if (clock.ElapsedMilliseconds >= 4000) return result = Result.Different;
                }
                previous = file;
                // A differing pair may still be a partial export. Give the
                // writer until the existing four-second mismatch threshold.
                next = stable ? 4000 : clock.ElapsedMilliseconds +
                    (file?.digest == null ? 260 : PendingReadback.SettleMs);
            }
            if (clock.ElapsedMilliseconds < next) return Result.Pending;
            if (++reads > 20) return result = Result.Unknown;
            read = Task.Run(() =>
            {
                try { return Read(sample.path, sample, false); }
                catch (Exception) { return null; }
            });
            return Result.Pending;
        }
    }
}
