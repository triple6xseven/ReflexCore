using System;
using System.Collections.ObjectModel;
using System.Globalization;
using System.Reflection;
using Job = ReflexCore.Studio.StudioWindow.MediaQueueJob;
using Snapshot = ReflexCore.Studio.StudioWindow.MediaQueueSnapshot;

// Runs without WPF, files, downloads, a browser or executable workers.
public static class MediaQueueReuseFixture
{
    static void Check(bool ok, string description)
    {
        if (!ok) throw new InvalidOperationException(description);
    }

    static Job Create(int i) => new Job {
        Id = i.ToString("x56", CultureInfo.InvariantCulture), Name = "synthetic-" + i + ".png",
        Status = "queued", Reason = "fixture", Priority = "normal", Format = "PNG", Channel = "Queue",
        Width = 96, Height = 64, Bytes = 0, Position = i + 1, Recent = i, Received = null, Expected = null
    };

    static Job[] Jobs(int n)
    {
        var result = new Job[n];
        for (int i = 0; i < n; i++) result[i] = Create(i);
        return result;
    }

    static Job Clone(Job job)
    {
        var result = new Job();
        foreach (var field in typeof(Job).GetFields(BindingFlags.Instance | BindingFlags.Public))
            field.SetValue(result, field.GetValue(job));
        return result;
    }

    static void EveryFieldChanges()
    {
        var initial = Create(1);
        var fields = typeof(Job).GetFields(BindingFlags.Instance | BindingFlags.Public);
        Check(fields.Length >= 14, "fixture lost fields");
        foreach (var field in fields)
        {
            var candidate = Clone(initial);
            object before = field.GetValue(initial);
            object after;
            if (field.FieldType == typeof(string)) after = (string)before + "-changed";
            else if (field.FieldType == typeof(int)) after = (int)before + 1;
            else if (field.FieldType == typeof(int?)) after = 0;
            else throw new InvalidOperationException("Add a mutation for " + field.Name);
            field.SetValue(candidate, after);
            Check(!Snapshot.CanReuse("media-status", new[] { initial }, new[] { candidate }), field.Name);
        }
        var upper = Clone(initial); upper.Name = upper.Name.ToUpperInvariant();
        Check(!Snapshot.CanReuse("media-status", new[] { initial }, new[] { upper }), "ordinal name");
        var progress = Clone(initial); progress.Received = 10; progress.Expected = 100;
        var changed = Clone(progress); changed.Received = 11;
        Check(!Snapshot.CanReuse("media-status", new[] { progress }, new[] { changed }), "progress changed");
        changed = Clone(progress); changed.Expected = null;
        Check(!Snapshot.CanReuse("media-status", new[] { progress }, new[] { changed }), "unknown expected");
    }

    sealed class Row
    {
        internal readonly Job Captured;
        internal Row(Job job) { Captured = job; }
    }

    sealed class Model
    {
        Job[] rendered;
        readonly ObservableCollection<Row> rows = new ObservableCollection<Row>();
        internal int Builds, Filters, Metadata, Notifications, Sequence;
        internal bool Closed;
        internal Model() { rows.CollectionChanged += (_, _) => ++Notifications; }
        internal int Begin() => ++Sequence;
        internal void Complete(int request, string op, Job[] incoming)
        {
            if (Closed || request != Sequence) return;
            ++Metadata;
            if (!Snapshot.CanReuse(op, rendered, incoming))
            {
                rendered = null;
                rows.Clear();
                foreach (var item in incoming) { rows.Add(new Row(item)); ++Builds; }
                rendered = incoming;
            }
            ++Filters;
        }
        internal void Display(string op, Job[] incoming) => Complete(Begin(), op, incoming);
        internal void Fail(int request)
        {
            if (Closed || request != Sequence) return;
            rendered = null;
            rows.Clear();
        }
        internal bool Contains(Row row) => rows.Contains(row);
        internal Row Captured(int index) => rows[index];
        internal int Count => rows.Count;
    }

    public static void Run()
    {
        EveryFieldChanges();
        Check(!Snapshot.CanReuse("media-status", null, Jobs(0)), "first empty receipt");
        Check(Snapshot.CanReuse("media-status", Jobs(0), Jobs(0)), "identical empty receipt");
        Check(!Snapshot.CanReuse("media-status", Jobs(1), Jobs(0)), "removed row");
        Check(!Snapshot.CanReuse("media-status", Jobs(0), Jobs(1)), "inserted row");
        Check(!Snapshot.CanReuse("media-status", new[] { Create(0), Create(1) }, new[] { Create(1), Create(0) }), "reorder");
        Check(!Snapshot.CanReuse("media-status", new Job[] { null }, new Job[] { null }), "invalid null row");
        Check(!Snapshot.CanReuse("media-priority", Jobs(1), Jobs(1)), "action always rebuilds");
        Check(!Snapshot.CanReuse("MEDIA-STATUS", Jobs(1), Jobs(1)), "exact operation");
        var model = new Model();
        var first = Jobs(50);
        model.Display("media-status", first);
        int initialNotifications = model.Notifications;
        var retained = model.Captured(10);
        for (int i = 0; i < 60; i++) model.Display("media-status", Jobs(50));
        Check(model.Builds == 50 && model.Metadata == 61 && model.Filters == 61 && model.Notifications == initialNotifications,
            "60 polls: zero additional row constructions/collection mutations; still refresh metadata/filter");
        Check(Object.ReferenceEquals(first[10], retained.Captured) && Object.ReferenceEquals(retained, model.Captured(10)) && model.Contains(retained), "identical rows preserve exact captured job");
        var altered = Jobs(50); altered[10].Priority = "high";
        int prior = model.Begin(), latest = model.Begin();
        model.Complete(latest, "media-status", altered);
        Check(model.Builds == 100 && model.Captured(10).Captured.Priority == "high" && !model.Contains(retained), "changed callback snapshot replaces old");
        model.Complete(prior, "media-status", first); model.Fail(prior);
        Check(model.Builds == 100 && model.Count == 50 && model.Captured(10).Captured.Priority == "high", "stale completion cannot publish or clear");
        var beforeAction = model.Captured(10);
        model.Display("resume-media", altered);
        Check(model.Builds == 150 && !model.Contains(beforeAction), "explicit action rebuild");
        var beforeError = model.Captured(10);
        model.Fail(model.Begin()); Check(model.Count == 0 && !model.Contains(beforeError), "error clears rows");
        model.Display("media-status", altered);
        Check(model.Builds == 200 && model.Count == 50 && !model.Contains(beforeError), "recovery rebuild after error");
        var current = model.Captured(10); model.Closed = true;
        model.Display("media-status", first);
        Check(Object.ReferenceEquals(current, model.Captured(10)) && model.Builds == 200, "close blocks late results");
        Console.WriteLine("MediaQueueReuseFixture: PASS; initial 50 + 60 unchanged polls: old=3050 new=50 row constructions, baseline 3060 additional collection mutations vs 0; exact fields, reorder, action, error and recovery passed.");
    }
}
