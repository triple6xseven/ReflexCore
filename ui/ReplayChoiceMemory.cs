using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Security.Cryptography;
using System.Threading;
using Entry = ReflexCore.Studio.ReplayFilePlan.Entry;
using Match = ReflexCore.Studio.ReplaySelection.Match;

namespace ReflexCore.Studio;

internal sealed class ReplayChoiceStore : ReplayLocalFile<ReplayChoiceMemory>
{
    internal ReplayChoiceStore(string folder) : base(folder, "replay-choices-v1.bin", false) { }
    protected override void Validate(ReplayChoiceMemory value) => value.Validate();
}

// A hint lives only as long as this preview. It carries no authority to copy.
internal sealed class ReplayChoiceOffer
{
    readonly HashSet<Entry> selected;
    internal ReplayFilePlan Owner { get; }
    internal ReplaySelection Rule { get; }
    internal int Count => selected.Count;
    internal string Evidence { get; }

    internal ReplayChoiceOffer(ReplayFilePlan owner, ReplaySelection rule, List<Entry> files, string evidence)
    {
        Owner = owner;
        Rule = rule;
        selected = new HashSet<Entry>(files);
        Evidence = evidence;
    }

    internal bool Includes(Entry file) => selected.Contains(file);
}

// Keep only the last two independent choices per family. A correction can
// suspend an older rule immediately. Two new demonstrations can replace it.
internal sealed class ReplayChoiceMemory
{
    internal enum Family { Unknown, Package, Archive, Report, CheckedReport, Document, Image, Video, Audio, Design, Log }

    internal sealed class Example
    {
        public Family Kind { get; set; }
        public string Batch { get; set; }
        public int Count { get; set; }
        public Match Reasons { get; set; }
    }

    public int Version { get; set; } = 1;
    public Guid Salt { get; set; } = Guid.NewGuid();
    public bool Enabled { get; set; }
    public string ReportColumns { get; set; }
    public List<Example> Examples { get; set; } = new();

    internal void Validate()
    {
        if (Version != 1 || Salt == Guid.Empty || Examples == null || Examples.Count > 20 ||
            !Enabled && (Examples.Count != 0 || ReportColumns != null) ||
            Examples.Any(x => x == null || x.Kind == Family.Unknown || !Enum.IsDefined(typeof(Family), x.Kind) ||
                x.Batch?.Length != 44 || Convert.FromBase64String(x.Batch).Length != 32 ||
                x.Count is < 1 or > 100 || (x.Reasons & ~Match.All) != 0 ||
                x.Count < 2 && (x.Reasons & Match.Each) != 0) ||
            Examples.Select(x => x.Batch).Distinct().Count() != Examples.Count ||
            Examples.GroupBy(x => x.Kind).Any(g => g.Count() > 2))
            throw new InvalidDataException();
        if (ReportColumns != null) ReplayColumnRule.ParseColumns(ReportColumns);
    }

    // Keep only the roles learned from approved examples. A new task has
    // to supply its own local reference, review it and verify the outputs.
    internal ReplayChoiceMemory LearnCheck(ReplayFilePlan plan) => RememberColumns(plan.VerifiedColumns);

    internal ReplayChoiceMemory LearnExports(ReplayFileCheck[] results)
    {
        if (!Enabled || results == null || results.Length is < 1 or > ReplayFileLesson.FileLimit ||
            results.Any(x => x.State != ReplayFileLessonResult.Confirmed || x.Digest == null ||
                x.VerifiedColumns == null || x.VerifiedColumns != results[0].VerifiedColumns)) return null;
        return RememberColumns(results[0].VerifiedColumns);
    }

    ReplayChoiceMemory RememberColumns(string columns)
    {
        if (!Enabled || columns == null || columns == ReportColumns) return null;
        return new ReplayChoiceMemory
        {
            Enabled = true, Salt = Salt, ReportColumns = columns,
            Examples = new List<Example>(Examples)
        };
    }

    internal ReplayRequest ReuseCheck(ReplayRequest request)
    {
        if (!Enabled || ReportColumns == null || request?.Intent != ReplayIntent.Copy ||
            request.RequiredColumns != null || request.Extension is not (".csv" or ".tsv")) return null;
        return request.RequireColumns(ReportColumns);
    }

    static Family Role(ReplayFilePlan plan) => plan.Request.Extension switch
    {
        ".ipa" or ".apk" or ".msix" or ".msi" or ".aab" => Family.Package,
        ".zip" or ".7z" or ".rar" or ".tar" or ".gz" => Family.Archive,
        ".csv" or ".tsv" => plan.ApprovedRule == null ? Family.Report : Family.CheckedReport,
        ".pdf" or ".doc" or ".docx" or ".xls" or ".xlsx" or ".ppt" or ".pptx" => Family.Document,
        ".jpg" or ".jpeg" or ".png" or ".webp" or ".heic" or ".gif" => Family.Image,
        ".mp4" or ".mov" or ".mkv" or ".avi" => Family.Video,
        ".mp3" or ".wav" or ".flac" => Family.Audio,
        ".psd" or ".blend" or ".obj" or ".stl" => Family.Design,
        ".log" => Family.Log,
        _ => Family.Unknown
    };

    // Key by the unordered set of source file identities, not paths or the
    // output folder. Copying one batch twice must not yield two votes.
    string Batch(ReplayFilePlan plan)
    {
        using var buffer = new MemoryStream();
        using var writer = new BinaryWriter(buffer);
        writer.Write(Salt.ToByteArray());
        foreach (var f in plan.Files.Select(f => f.Version).OrderBy(f => f.Volume)
            .ThenBy(f => f.IndexHigh).ThenBy(f => f.IndexLow))
        {
            writer.Write(f.Volume);
            writer.Write(f.IndexHigh);
            writer.Write(f.IndexLow);
        }
        writer.Flush();
        buffer.Position = 0;
        using var sha = SHA256.Create();
        return Convert.ToBase64String(sha.ComputeHash(buffer));
    }

    // Return a new snapshot so a failed encrypted save never updates the live rule.
    internal ReplayChoiceMemory Observe(ReplayFilePlan plan)
    {
        if (!Enabled || plan.Demonstration is not Match reasons || Role(plan) == Family.Unknown) return null;
        return Record(plan, reasons, plan.Verified);
    }

    internal bool CanStudy(ReplayFilePlan plan) => Enabled && Role(plan) != Family.Unknown && plan.CanCompareCopies;

    internal (ReplayChoiceMemory Learned, int Count) Study(ReplayFilePlan plan, string folder, CancellationToken stop)
    {
        if (!CanStudy(plan)) throw new InvalidOperationException();
        var matches = plan.CompareCopies(folder, stop);
        stop.ThrowIfCancellationRequested();
        return (Record(plan, ReplaySelection.Explain(plan.Files, matches), matches.Length), matches.Length);
    }

    ReplayChoiceMemory Record(ReplayFilePlan plan, Match reasons, int count)
    {
        var kind = Role(plan);
        string key = Batch(plan);
        var previous = Examples.FirstOrDefault(e => e.Batch == key);
        if (previous != null && previous.Kind == kind && previous.Count == count && previous.Reasons == reasons)
            return null;
        var other = Examples.Where(e => e.Batch != key).ToList();
        var last = other.FirstOrDefault(e => e.Kind == kind);
        var next = new ReplayChoiceMemory { Enabled = true, Salt = Salt, ReportColumns = ReportColumns };
        next.Examples.Add(new Example { Kind = kind, Batch = key, Count = count, Reasons = reasons });
        next.Examples.AddRange(other.Where(e => e.Kind != kind || e == last));
        return next;
    }

    // An ambiguous example can support both hypotheses. Only their intersection
    // with an independent choice can resolve it. A conflict withholds the hint.
    static ReplaySelection Resolve(IEnumerable<Example> group)
    {
        int count = 0;
        Match reasons = Match.All;
        foreach (var e in group)
        {
            if (count != 0 && count != e.Count) reasons &= Match.Each;
            count = e.Count;
            reasons &= e.Reasons;
        }
        return count == 0 ? null : ReplaySelection.Unique(reasons, count);
    }

    internal ReplaySelection LocalRule(ReplayFilePlan plan) => Resolve(Examples.Where(e => e.Kind == Role(plan)));

    internal string Summary()
    {
        var lines = Examples.GroupBy(e => e.Kind).OrderBy(g => g.Key)
            .Select(g => "\n" + (g.Key == Family.CheckedReport ? "Checked report" : g.Key.ToString()) +
                "   ·   " + (Resolve(g)?.Code ?? "waiting for a clearer example"));
        return string.Concat(lines) + (ReportColumns == null ? "" : "\nReport check   ·   " + ReportColumns);
    }

    internal ReplayChoiceOffer Suggest(ReplayFilePlan plan)
    {
        if (!Enabled || Examples.Count == 0 || !plan.CanRank) return null;
        var kind = Role(plan);
        if (kind == Family.Unknown) return null;
        var same = Examples.Where(e => e.Kind == kind).ToArray();
        ReplaySelection rule;
        string evidence;
        if (same.Length != 0)
        {
            rule = Resolve(same);
            evidence = same.Length == 1 ? "One verified choice for similar files" : "Two verified choices for similar files";
        }
        else
        {
            // Reviewed tables never lend or borrow an unchecked preference.
            if (kind == Family.CheckedReport) return null;
            var groups = Examples.Where(e => e.Kind != Family.CheckedReport).GroupBy(e => e.Kind).ToArray();
            if (groups.Length < 2 || groups.Any(g => Resolve(g) == null)) return null;
            rule = Resolve(groups.SelectMany(g => g));
            evidence = $"Matching choices across {groups.Length} file types";
        }
        if (rule == null || rule.Count >= plan.Files.Count) return null;
        var candidates = new List<Entry>(plan.Files);
        try { rule.Apply(candidates, false); }
        catch (ReplaySelection.Unclear) { return null; }
        if (rule.PerFolder && (candidates.Count < 2 || candidates.Count == plan.Files.Count)) return null;
        return new ReplayChoiceOffer(plan, rule, candidates, evidence);
    }
}
