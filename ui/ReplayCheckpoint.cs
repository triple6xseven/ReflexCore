using ReflexCore.Vision;
using System;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Threading;
using System.Threading.Tasks;

namespace ReflexCore.Studio;

// Managed observation-only adapter for effect.resolve_pending@1. Match the
// Rust FixedPolicy on the unresolved subset. No intent can repeat an input.
internal static class PendingReadback
{
    internal enum Intent { Wait, Reobserve, AlternateCheck, Stop }

    // A window can report success before its export is finished. Apply the
    // same minimum observation span to visual results and output files.
    internal const int SettleMs = 1250;

    internal static Intent Next(long pendingMs, int readsLeft, bool freshPending, bool alternate)
    {
        if (pendingMs is < 0 or > 120000 || readsLeft is <= 0 or > 32) return Intent.Stop;
        if (freshPending && pendingMs < 1000) return Intent.Wait;
        if (alternate && pendingMs >= 2000) return Intent.AlternateCheck;
        return Intent.Reobserve;
    }
}

// Measure the span on the capture clock. Repeated polls, a paused UI thread
// and old frames arriving together cannot make a short flash last longer.
internal sealed class ResultFrames
{
    long first;
    internal int Count { get; private set; }
    internal bool Add(long captured100ns, bool match)
    {
        if (!match) { Count = 0; return false; }
        if (Count == 0) first = captured100ns;
        if (Count < 3) Count++;
        return Count == 3 && captured100ns - first >= PendingReadback.SettleMs * 10000L;
    }
}

// Short-lived fingerprints of the selected client. A changed digit must
// restart the three-frame streak, even during teaching. Do not mask motion.
internal sealed class ReplayView
{
    const int Tile = 10;
    readonly uint[] marks;
    readonly int width, height;
    readonly bool detailed;
    internal readonly RectangleF Button;

    internal ReplayView(int w, int h, byte[] bgra, RectangleF button)
    {
        if (w < 32 || w > 320 || h < 32 || h > VisionFrameInfo.MaxHeight || bgra?.Length != w * h * 4)
            throw new InvalidDataException();
        width = w;
        height = h;
        Button = button;
        int left = (int)(w * button.Left), top = (int)(h * button.Top);
        int right = (int)Math.Ceiling(w * button.Right), bottom = (int)Math.Ceiling(h * button.Bottom);
        marks = new uint[((w + Tile - 1) / Tile) * ((h + Tile - 1) / Tile)];
        int i = 0, textured = 0;
        for (int y = 0; y < h; y += Tile)
            for (int x = 0; x < w; x += Tile)
            {
                uint hash = 2166136261;
                int first = -1;
                bool detail = false;
                for (int row = y; row < Math.Min(h, y + Tile); row++)
                {
                    int p = (row * w + x) * 4;
                    for (int col = x; col < Math.Min(w, x + Tile); col++, p += 4)
                    {
                        if (col >= left && col < right && row >= top && row < bottom) continue;
                        int value = (bgra[p] >> 3) | ((bgra[p + 1] >> 3) << 5) | ((bgra[p + 2] >> 3) << 10);
                        if (first < 0) first = value;
                        else if (value != first) detail = true;
                        hash = unchecked((hash ^ (uint)value) * 16777619);
                    }
                }
                if (detail) textured++;
                marks[i++] = hash;
            }
        detailed = textured >= 6;
    }

    void SameGrid(ReplayView other)
    {
        if (other == null || width != other.width || height != other.height || Button != other.Button)
            throw new InvalidDataException();
    }

    internal bool DistinctFrom(ReplayView before)
    {
        SameGrid(before);
        int changed = 0;
        for (int i = 0; i < marks.Length; i++)
            if (marks[i] != before.marks[i] && ++changed >= 6) return true;
        return false;
    }

    internal bool Matches(ReplayView after)
    {
        SameGrid(after);
        if (!detailed) return false;
        for (int i = 0; i < marks.Length; i++)
            if (marks[i] != after.marks[i]) return false;
        return true;
    }
}

// A capture helper can take up to 500 ms to exit. Reserve a slot before
// launch and keep it through retirement. Stop and reopen detach immediately.
// Two slots allow the result collector to follow a retiring preflight.
internal sealed class ReplayCaptureLease : IDisposable
{
    static readonly SemaphoreSlim slots = new(2, 2);
    IDisposable owned;

    internal ReplayCaptureLease(Func<IDisposable> open)
    {
        if (!slots.Wait(0)) throw new IOException("Previous export captures are still closing.");
        try { owned = open() ?? throw new InvalidOperationException(); }
        catch { slots.Release(); throw; }
    }

    public void Dispose()
    {
        var retiring = Interlocked.Exchange(ref owned, null);
        if (retiring == null) return;
        Task.Run(() =>
        {
            try { retiring.Dispose(); }
            finally { slots.Release(); }
        });
    }
}

// Game X's three fresh terminal readings, applied to a visible postcondition.
// A new collector starts after the last gesture. It has no input interface.
internal sealed class ReplayCheckpoint : IDisposable
{
    readonly string root;
    readonly VisionWindowSource source;
    readonly ReplayView expected;
    readonly RectangleF button;
    readonly Stopwatch clock = Stopwatch.StartNew();
    VisionFrameSession session;
    ReplayCaptureLease captureLease;
    long seq, generation, barrier, lastCapture, lastRead;
    int remaining = 32, restarts;
    int baselineCount;
    readonly bool export;
    readonly ReplayEvidenceReceipt evidence;
    VisionFrameInfo latest;
    bool closed, captureEnded;
    internal long LastCapture100ns => latest?.Captured100ns ?? 0;
    internal long SourceGeneration => latest?.Generation ?? 0;
    internal long LastSequence => latest?.Sequence ?? 0;

    // Right before dispatch, remeasure the latest real frame, including a
    // newly arrived frame of this source. A heartbeat never adds a reading.
    internal bool IsCurrent
    {
        get
        {
            if (!export || closed || captureEnded || !Matched || latest == null ||
                !session.IsCurrentFrame(latest, 650)) return false;
            bool same = false;
            session.WithPendingPreview(0, (frame, pixels) =>
            {
                if (frame.Generation != latest.Generation || frame.Sequence < latest.Sequence ||
                    frame.Sequence > latest.Sequence + 1 || !frame.IsFresh(650)) return;
                same = View.Matches(new ReplayView(frame.Width, frame.Height, pixels, button));
                if (same) latest = frame;
            });
            return same && session.IsCurrentFrame(latest, 650);
        }
    }
    readonly ResultFrames result;
    internal int Count => expected == null ? baselineCount : result.Count;
    internal ReplayView View { get; private set; }
    internal bool Matched { get; private set; }

    internal ReplayCheckpoint(string root, VisionWindowSource source, ReplayView expected = null, RectangleF button = default)
        : this(root, source, expected, button, false, null) { }

    internal static ReplayCheckpoint ForExportBaseline(string root, VisionWindowSource source, RectangleF button) =>
        new ReplayCheckpoint(root, source, null, button, true, null);

    internal static ReplayCheckpoint ForExportResult(string root, VisionWindowSource source, ReplayView expected,
        ReplayEvidenceReceipt receipt) => new ReplayCheckpoint(root, source, expected, expected.Button, true, receipt);

    ReplayCheckpoint(string root, VisionWindowSource source, ReplayView expected, RectangleF button,
        bool export, ReplayEvidenceReceipt evidence)
    {
        this.export = export;
        this.evidence = evidence;
        this.root = root;
        this.source = source;
        this.expected = expected;
        this.button = expected?.Button ?? button;
        if (expected != null) result = new ResultFrames();
        Open();
    }

    void Open()
    {
        CloseSession();
        seq = generation = 0;
        barrier = VisionFrameInfo.Now100ns();
        if (export)
        {
            latest = null;
            View = null;
            Matched = false;
            baselineCount = 0;
        }
        if (export)
        {
            captureLease = new ReplayCaptureLease(() => session = new VisionFrameSession(root, source, 5, 320));
            evidence?.OpenSource(barrier);
        }
        else session = new VisionFrameSession(root, source, 10, 320);
        lastRead = clock.ElapsedMilliseconds;
    }

    // An idle desktop can stop producing frames. Rebind the same client
    // and require a later QPC sample. Never count a heartbeat as a frame.
    internal bool Step()
    {
        if (export) return StepExport();
        long now = clock.ElapsedMilliseconds;
        if (now >= 5500) return true;
        var state = session.State;
        if (state is not (VisionCaptureState.Starting or VisionCaptureState.Live or VisionCaptureState.NoNewFrame))
            throw new IOException();
        if (state == VisionCaptureState.Starting) return false;
        var action = PendingReadback.Next(now, remaining,
            state == VisionCaptureState.NoNewFrame && Count > 0,
            state == VisionCaptureState.NoNewFrame && restarts < 2 && now - lastRead >= 850 && (Count > 0 || seq == 0));
        if (action == PendingReadback.Intent.Stop) return true;
        if (action == PendingReadback.Intent.Wait) return false;
        if (action == PendingReadback.Intent.AlternateCheck) { restarts++; Open(); return false; }
        session.WithLatest(seq, (frame, pixels) =>
        {
            if (generation != 0 && frame.Generation != generation) throw new IOException();
            generation = frame.Generation;
            seq = frame.Sequence;
            // Spread the 32 result reads across the whole deadline. Teaching
            // and the preflight still take the first three fresh frames.
            if (!frame.IsFresh(650) || frame.Captured100ns <= barrier ||
                frame.Captured100ns - lastCapture < (expected == null ? 900000 : 1700000)) return;
            lastCapture = frame.Captured100ns;
            lastRead = clock.ElapsedMilliseconds;
            remaining--;
            var view = new ReplayView(frame.Width, frame.Height, pixels, button);
            if (expected != null)
                Matched = result.Add(frame.Captured100ns, expected.Matches(view));
            else
            {
                if (View != null && View.Matches(view)) baselineCount++;
                else { View = view; baselineCount = 1; }
                Matched = baselineCount == 3;
            }
        });
        return Matched;
    }

    bool StepExport()
    {
        if (closed || captureEnded) return true;
        long now = clock.ElapsedMilliseconds;
        var state = session.State;
        if (generation != 0 && session.Generation != generation) return EndCapture("GenerationChanged");
        if (state is not (VisionCaptureState.Starting or VisionCaptureState.Live or VisionCaptureState.NoNewFrame))
            return EndCapture(state.ToString());
        if (now >= 5500 || (evidence != null &&
            VisionFrameInfo.Now100ns() - evidence.Started100ns >= ReplayEvidenceReceipt.Horizon)) return true;
        if (remaining <= 0) return EndCapture("ScreenReadLimit");
        if (state == VisionCaptureState.Starting) return false;
        if (state == VisionCaptureState.NoNewFrame && restarts < 2 && now - lastRead >= 850 &&
            PendingReadback.Next(now, remaining, false, true) == PendingReadback.Intent.AlternateCheck)
        {
            restarts++;
            Open();
            return false;
        }
        session.WithPendingPreview(seq, (frame, pixels) =>
        {
            remaining--;
            long received = VisionFrameInfo.Now100ns();
            bool valid = frame.IsFresh(650) && frame.Captured100ns > barrier && frame.Captured100ns > lastCapture &&
                frame.Sequence > seq && (generation == 0 || frame.Generation == generation);
            bool gap = seq != 0 && (frame.Sequence != seq + 1 ||
                frame.Captured100ns - lastCapture > ReplayEvidenceReceipt.Fresh);
            if (!valid)
            {
                if (frame.Generation != generation && generation != 0)
                {
                    captureEnded = true;
                    Matched = false;
                    evidence?.RejectFrame("GenerationChanged", received);
                }
                else
                {
                    seq = Math.Max(seq, frame.Sequence);
                    baselineCount = 0;
                    Matched = false;
                    latest = null;
                    evidence?.RejectFrame("InvalidOrStaleFrame", received);
                }
                return;
            }
            var view = new ReplayView(frame.Width, frame.Height, pixels, button);
            seq = frame.Sequence;
            generation = frame.Generation;
            lastCapture = frame.Captured100ns;
            lastRead = clock.ElapsedMilliseconds;
            latest = frame;
            if (evidence != null)
                evidence.Frame(generation, seq, lastCapture, received, expected.Matches(view));
            else
            {
                if (!gap && View != null && View.Matches(view)) baselineCount++;
                else baselineCount = 1;
                View = view;
                Matched = baselineCount >= 3;
            }
        });
        return captureEnded || Matched;
    }

    bool EndCapture(string reason)
    {
        captureEnded = true;
        Matched = false;
        evidence?.ScreenGap(reason, VisionFrameInfo.Now100ns());
        return true;
    }

    void CloseSession()
    {
        if (export)
        {
            session = null;
            captureLease?.Dispose();
            captureLease = null;
        }
        else session?.Dispose();
    }

    public void Dispose()
    {
        closed = true;
        CloseSession();
    }
}
