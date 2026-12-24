using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading;
using Study;
using Key = System.ValueTuple<string,string,int,int,int>;

public static class MediaPreviewScratchFixture
{
    static int checks;
    static void Check(bool value)
    {
        checks++;
        if (!value) throw new Exception("Media preview scratch check " + checks + " failed");
    }

    static Key Of(MediaQueueJob j) => (j.Id, j.Name, j.Bytes, j.Width, j.Height);

    static MediaQueueJob Job(int i, int version = 0, bool verified = true)
    {
        return new MediaQueueJob {
            Id = i.ToString("x56"), Name = "image-" + i + ".png",
            Bytes = 100 + i + version, Width = 96, Height = 64,
            Status = verified ? "verified" : "failed"
        };
    }

    static Dictionary<Key, object> Reference(Dictionary<Key, object> cache, MediaQueueJob[] jobs)
    {
        var result = new Dictionary<Key, object>(cache);
        var valid = new HashSet<Key>(jobs.Where(job => job.Status == "verified").Select(Of));
        foreach (var key in result.Keys.Where(key => !valid.Contains(key)).ToArray()) result.Remove(key);
        return result;
    }

    static void Same(Cache cache, MediaQueueJob[] jobs)
    {
        var expected = Reference(cache.pictures, jobs);
        cache.TrimThumbnails(jobs);
        Check(cache.pictures.Count == expected.Count);
        foreach (var pair in expected)
            Check(cache.pictures.TryGetValue(pair.Key, out var value) && ReferenceEquals(value, pair.Value));
        Check(cache.ValidCount == 0 && cache.StaleCount == 0);
        if (expected.Count == 0) Check(!cache.HasScratch);
    }

    public static void Main()
    {
        var cache = new Cache();
        var report = Enumerable.Range(0, 50).Select(i => Job(i)).ToArray();
        // Empty does not allocate scratch. Negative hits are legitimate keys.
        Same(cache, report);
        for (int i = 0; i < report.Length; i++)
            cache.pictures.Add(Of(report[i]), i % 2 == 0 ? null : new object());
        Same(cache, report);
        Check(cache.HasScratch);
        int validCapacity = cache.ValidCapacity;
        // Exact 50-job same/reorder and one field/state/identity changes.
        Same(cache, report.Reverse().ToArray());
        var changed = report.Select((j, i) => Job(i, i == 2 ? 1 : 0, i != 3)).ToArray();
        changed[4].Name += ".changed";
        changed[5].Width++;
        changed[6].Height++;
        changed[7].Id = "replacement";
        Same(cache, changed);
        Check(cache.ValidCapacity == validCapacity && cache.StaleCapacity > 0);
        // No root to prior snapshots remains in scratch; both are cleared even on error.
        var prior = new Dictionary<Key, object>(cache.pictures);
        try { cache.TrimThumbnails(new[] { changed[0], null }); throw new Exception("expected null rejection"); }
        catch (NullReferenceException) {}
        Check(cache.ValidCount == 0 && cache.StaleCount == 0);
        Check(cache.pictures.Count == prior.Count && prior.All(p => cache.pictures.TryGetValue(p.Key, out var v) && ReferenceEquals(p.Value,v)));
        Same(cache, report);
        // Defensive duplicate reports remain semantically identical; no assumption on parser needed.
        Same(cache, new[] { report[0], report[0], report[8], report[8] });
        // Clear / minimized / hidden route: existing preview cancellation and row clear retained.
        cache.previewWork = new CancellationTokenSource();
        cache.previewDirty = true;
        cache.rows.Add(new FakeRow());
        cache.ClearThumbnails();
        Check(cache.pictures.Count == 0 && !cache.HasScratch);
        Check(cache.pendingPreviews.Stopped && cache.previewWork.IsCancellationRequested && !cache.previewDirty);
        Check(cache.rows[0].Cleared);

        var rng = new Random(72819);
        for (int t = 0; t < 5000; t++)
        {
            for (int i = 0; i < rng.Next(51); i++)
            {
                var j = Job(rng.Next(50), rng.Next(3));
                cache.pictures[Of(j)] = rng.Next(2) == 0 ? null : new object();
            }
            var randomJobs = Enumerable.Range(0, rng.Next(51))
                .Select(i => Job(rng.Next(55), rng.Next(3), rng.Next(4) != 0)).ToArray();
            Same(cache, randomJobs);
        }

        // Explicit release when final entry disappears, and no new scratch on empty.
        cache.pictures.Clear();
        cache.pictures[Of(report[0])] = null;
        Same(cache, Array.Empty<MediaQueueJob>());
        Same(cache, report);
        Console.WriteLine("PASS Media preview scratch: " + checks + " checks; synthetic cache only");
    }
}
