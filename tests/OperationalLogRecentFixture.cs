using System;
using System.Collections.Generic;
using System.Linq;
using ReflexCore.Studio;

public static class OperationalLogRecentFixture
{
    static int checks;
    static void Check(bool value)
    {
        checks++;
        if (!value) throw new Exception("Operational log recent check " + checks + " failed");
    }

    static void Recent(OperationalLog log, long after)
    {
        // This is the old selection, including reference identity and order.
        var expected = log.Snapshot().Where(e => e.Id > after).Reverse().Take(32).Reverse().ToArray();
        var actual = log.SnapshotRecentAfter(after);
        Check(actual.Length == expected.Length);
        for (int i = 0; i < actual.Length; i++)
            Check(ReferenceEquals(actual[i], expected[i]) && actual[i].Id > after);
        Check(actual.Length <= 32);
        if (actual.Length != 0)
        {
            actual[0] = null;
            Check(log.SnapshotRecentAfter(after)[0] == expected[0]);
        }
    }

    public static void Main()
    {
        var log = new OperationalLog();
        var model = new Queue<long>();
        long version = 0, dropped = 0;
        var random = new Random(92731);
        var retainedSnapshots = new List<(LogEntry[] snapshot, long[] ids)>();
        Recent(log, -1);
        Check(log.Snapshot().Length == 0 && log.Version == 0 && log.Dropped == 0);

        for (int step = 0; step < 3000; step++)
        {
            log.Enabled = step % 9 != 0;
            log.Record(step % 2 == 0 ? OperationalEvent.MediaChanged : OperationalEvent.DeltaSaved);
            if (log.Enabled)
            {
                version++;
                if (model.Count == 512) { model.Dequeue(); dropped++; }
                model.Enqueue(version);
            }
            Check(log.Version == version && log.Dropped == dropped);
            var full = log.Snapshot();
            Check(full.Select(e => e.Id).SequenceEqual(model));
            if (step % 41 == 0) retainedSnapshots.Add((full, model.ToArray()));
            if (step % 17 == 0 || step == 511 || step == 512 || step == 513)
            {
                foreach (long after in new [] { -1L, 0, version, version - 1, version - 4, version - 5, version - 31,
                         version - 32, version - 33, version - 512, version - 513, version + 1,
                         (long)random.Next((int)version + 1) })
                    Recent(log, after);
            }
            if (full.Length > 0) Check(full[full.Length - 1].Id == version);
        }
        foreach (var old in retainedSnapshots) Check(old.snapshot.Select(e => e.Id).SequenceEqual(old.ids));

        // Opt-in captures the current Version. Not one earlier record may
        // appear, even if the ring wraps while sharing is enabled.
        log.Enabled = true;
        long shareAfter = log.Version;
        Check(log.SnapshotRecentAfter(shareAfter).Length == 0);
        for (int i = 1; i <= 560; i++)
        {
            log.Record(OperationalEvent.StudioStarted);
            var entries = log.SnapshotRecentAfter(shareAfter);
            Check(entries.Length == Math.Min(i, 32));
            Check(entries.All(e => e.Id > shareAfter && e.Event == OperationalEvent.StudioStarted));
        }
        // Revocation and new opt-in apply a new watermark, not a cached tail.
        shareAfter = log.Version;
        Check(log.SnapshotRecentAfter(shareAfter).Length == 0);
        log.Enabled = false;
        log.Record(OperationalEvent.MediaChanged);
        Check(log.SnapshotRecentAfter(shareAfter).Length == 0);
        log.Enabled = true;
        log.Record(OperationalEvent.DeltaSaved);
        Check(log.SnapshotRecentAfter(shareAfter).Single().Event == OperationalEvent.DeltaSaved);
        long oldVersion = log.Version, oldDropped = log.Dropped;
        try { log.Record((OperationalEvent)(-1)); throw new Exception("expected invalid event refusal"); }
        catch (ArgumentOutOfRangeException) {}
        Check(log.Version == oldVersion && log.Dropped == oldDropped);
        // Full export still contains retained lines in exact chronological order.
        var final = log.Snapshot();
        Check(final.Length == 512);
        Check(OperationalLog.Format(final) == string.Join(Environment.NewLine, final.Select(e => e.Line)));
        Check(final[0].Id == log.Version - 511 && final[511].Id == log.Version);
        // A failed entry constructor/enqueue may advance Version before
        // a record is retained. The suffix must never copy by ID arithmetic
        // alone: inject a gap to model that otherwise rare failure.
        var gap = new OperationalLog { Enabled = true };
        for (int i = 0; i < 128; i++) gap.Record(OperationalEvent.StudioStarted);
        var gapVersion = typeof(OperationalLog).GetProperty("Version",
            System.Reflection.BindingFlags.Instance | System.Reflection.BindingFlags.NonPublic);
        gapVersion.SetValue(gap, gap.Version + 1);
        Check(gap.SnapshotRecentAfter(128).Length == 0);
        Recent(gap, 127);
        gap.Record(OperationalEvent.StudioStarted);
        Recent(gap, 128);
        Check(gap.SnapshotRecentAfter(128).Single().Id == 130);

        var replay = new OperationalLog();
        replay.Record(OperationalEvent.ReplayRecording);
        Check(replay.Version == 0);
        replay.Enabled = true;
        replay.Record(OperationalEvent.ReplayRecording);
        replay.Record(OperationalEvent.ReplaySaved);
        var watermark = replay.Version;
        var stream = new[] {
            OperationalEvent.ReplayPlaying, OperationalEvent.ReplayStopped,
            OperationalEvent.ReplayPlaying, OperationalEvent.ReplayDispatched, OperationalEvent.ReplayMissed,
            OperationalEvent.ReplayPlaying, OperationalEvent.ReplayDispatched, OperationalEvent.ReplayWorked
        };
        foreach (var e in stream) replay.Record(e);
        var seen = replay.SnapshotRecentAfter(watermark);
        Check(seen.All(e => e.Component == "ReflexReplay") && seen.Select(e => e.Event).SequenceEqual(stream));
        Check(seen.Where(e => e.Event == OperationalEvent.ReplayDispatched)
            .All(e => e.Line.Contains("outcome is unknown")));
        Check(replay.SnapshotRecentAfter(replay.Version).Length == 0);

        // Artificial counter boundary: the ordinary monotone fast path
        // must not hide a matching positive ID once the counter wraps.
        var wrap = new OperationalLog { Enabled = true };
        var versionProperty = typeof(OperationalLog).GetProperty("Version",
            System.Reflection.BindingFlags.Instance | System.Reflection.BindingFlags.NonPublic);
        versionProperty.SetValue(wrap, long.MaxValue - 2);
        for (int i = 0; i < 10; i++) wrap.Record(OperationalEvent.StudioStarted);
        Check(wrap.Version < 0);
        foreach (long after in new[] { long.MinValue, -1, 0, long.MaxValue - 2, long.MaxValue })
            Recent(wrap, after);
        Console.WriteLine("PASS Operational log recent: " + checks + " checks; synthetic events only");
    }
}
