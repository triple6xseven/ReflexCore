using ReflexCore.Vision;
using System;
using System.Diagnostics;
using System.Drawing;
using System.IO;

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
    long seq, generation, barrier, lastCapture, lastRead;
    int remaining = 32, restarts;
    int baselineCount;
    readonly ResultFrames result;
    internal int Count => expected == null ? baselineCount : result.Count;
    internal ReplayView View { get; private set; }
    internal bool Matched { get; private set; }

    internal ReplayCheckpoint(string root, VisionWindowSource source, ReplayView expected = null, RectangleF button = default)
    {
        this.root = root;
        this.source = source;
        this.expected = expected;
        this.button = expected?.Button ?? button;
        if (expected != null) result = new ResultFrames();
        Open();
    }

    void Open()
    {
        session?.Dispose();
        seq = generation = 0;
        barrier = VisionFrameInfo.Now100ns();
        session = new VisionFrameSession(root, source, 10, 320);
        lastRead = clock.ElapsedMilliseconds;
    }

    // An idle desktop can stop producing frames. Rebind the same client
    // and require a later QPC sample. Never count a heartbeat as a frame.
    internal bool Step()
    {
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

    public void Dispose() => session.Dispose();
}
