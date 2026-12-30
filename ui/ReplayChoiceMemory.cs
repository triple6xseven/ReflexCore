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

// Keep two independent choices per file family or reviewed column rule. A correction can
// suspend an older rule immediately. Two new demonstrations can replace it.
internal sealed class ReplayChoiceMemory
{
    const int ExampleLimit = 20;
    internal enum Family { Unknown, Package, Archive, Report, CheckedReport, Document, Image, Video, Audio, Design, Log }

    internal sealed class Example
    {
        public Family Kind { get; set; }
        public string Columns { get; set; }
        internal (Family Kind, string Columns) Group => (Kind, Columns);
        public string Batch { get; set; }
        public int Count { get; set; }
        public Match Reasons { get; set; }
    }

    public int Version { get; set; } = 1;
    public Guid Salt { get; set; } = Guid.NewGuid();
    public bool Enabled { get; set; }
    public string ReportColumns { get; set; }
    // Keep v1 until multiple widths or a scoped selection need v2.
    // An older reader must not mix incompatible selection histories.
    public string[] EarlierColumns { get; set; } = Array.Empty<string>();
    internal int CheckCount => ReportColumns == null ? 0 : 1 + EarlierColumns.Length;
    internal string[] SavedChecks => Enabled && ReportColumns != null
        ? new[] { ReportColumns }.Concat(EarlierColumns).ToArray() : null;
    public List<Example> Examples { get; set; } = new();

    // Checked reports have a separate history. Renaming an unchecked
    // batch to a different file type must not give it another vote.
    static (string, bool, string) Context(string batch, (Family Kind, string Columns) group) =>
        (batch, group.Kind == Family.CheckedReport, group.Columns);

    static (Family Kind, string Columns) Group(ReplayFilePlan plan) => (Role(plan), plan.ApprovedRule?.Columns);
    IEnumerable<Example> Matching(ReplayFilePlan plan)
    {
        var group = Group(plan);
        return Examples.Where(e => e.Group == group);
    }

    internal void Validate()
    {
        if (EarlierColumns == null || EarlierColumns.Length >= ReplayColumnRule.CheckLimit ||
            Version is not (1 or 2) || Version == 1 && EarlierColumns.Length != 0 ||
            ReportColumns == null && EarlierColumns.Length != 0 ||
            Salt == Guid.Empty || Examples == null || Examples.Count > ExampleLimit ||
            !Enabled && (Examples.Count != 0 || ReportColumns != null) ||
            Examples.Any(x => x == null || x.Kind == Family.Unknown || !Enum.IsDefined(typeof(Family), x.Kind) ||
                x.Columns != null && (Version == 1 || x.Kind != Family.CheckedReport) ||
                x.Batch?.Length != 44 || Convert.FromBase64String(x.Batch).Length != 32 ||
                x.Count is < 1 or > 100 || (x.Reasons & ~Match.All) != 0 ||
                x.Count < 2 && (x.Reasons & Match.Each) != 0) ||
            Examples.Select(x => Context(x.Batch, x.Group)).Distinct().Count() != Examples.Count ||
            Examples.GroupBy(x => x.Group).Any(g => g.Count() > 2))
            throw new InvalidDataException();
        foreach (var e in Examples)
            if (e.Columns != null) ReplayColumnRule.ParseColumns(e.Columns);
        if (SavedChecks is string[] checks) ReplayColumnRule.CheckWidths(checks);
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
        int width = ReplayColumnRule.ParseColumns(columns).Length;
        // A new teaching replaces the old rule for that width. Never try
        // progressively more permissive rules until a file passes.
        var earlier = (SavedChecks ?? Array.Empty<string>())
            .Where(c => ReplayColumnRule.ParseColumns(c).Length != width).Take(ReplayColumnRule.CheckLimit - 1).ToArray();
        return new ReplayChoiceMemory
        {
            Version = earlier.Length == 0 ? Version : 2, Enabled = true, Salt = Salt,
            ReportColumns = columns, EarlierColumns = earlier,
            Examples = new List<Example>(Examples)
        };
    }

    internal string[] ChecksFor(ReplayRequest request)
    {
        if (request?.Intent != ReplayIntent.Copy ||
            request.RequiredColumns != null || request.Extension is not (".csv" or ".tsv")) return null;
        return SavedChecks;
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

    internal bool CanStudy(ReplayFilePlan plan) => Enabled && Role(plan) != Family.Unknown && plan.CanDemonstrate;

    internal (ReplayChoiceMemory Learned, int Count) Study(ReplayFilePlan plan, string folder, CancellationToken stop)
    {
        if (!CanStudy(plan) || !plan.CanCompareCopies) throw new InvalidOperationException();
        return Teach(plan, plan.CompareCopies(folder, stop), stop);
    }

    internal (ReplayChoiceMemory Learned, int Count) StudyOriginals(ReplayFilePlan plan, string[] paths, CancellationToken stop)
    {
        if (!CanStudy(plan)) throw new InvalidOperationException();
        return Teach(plan, plan.PickOriginals(paths, stop), stop);
    }

    (ReplayChoiceMemory Learned, int Count) Teach(ReplayFilePlan plan, Entry[] matches, CancellationToken stop)
    {
        stop.ThrowIfCancellationRequested();
        return (Record(plan, ReplaySelection.Explain(plan.Files, matches), matches.Length), matches.Length);
    }

    ReplayChoiceMemory Record(ReplayFilePlan plan, Match reasons, int count)
    {
        var group = Group(plan);
        string key = Batch(plan);
        var context = Context(key, group);
        var previous = Examples.FirstOrDefault(e => Context(e.Batch, e.Group) == context);
        if (previous != null && previous.Group == group && previous.Count == count && previous.Reasons == reasons)
            return null;
        var other = Examples.Where(e => e != previous).ToList();
        var last = other.FirstOrDefault(e => e.Group == group);
        var next = new ReplayChoiceMemory
        {
            Version = group.Columns == null ? Version : 2, Enabled = true, Salt = Salt, ReportColumns = ReportColumns,
            EarlierColumns = EarlierColumns.ToArray()
        };
        next.Examples.Add(new Example { Kind = group.Kind, Columns = group.Columns, Batch = key, Count = count, Reasons = reasons });
        next.Examples.AddRange(other.Where(e => e.Group != group || e == last).Take(ExampleLimit - 1));
        return next;
    }

    // An ambiguous example can support both hypotheses. Only their intersection
    // with an independent choice can resolve it. A conflict withholds the hint.
    static (Match Reasons, int Count) Common(IEnumerable<Example> group)
    {
        int count = 0;
        Match reasons = Match.All;
        foreach (var e in group)
        {
            if (count != 0 && count != e.Count) reasons &= Match.Each;
            count = e.Count;
            reasons &= e.Reasons;
        }
        return (count == 0 ? Match.Neither : reasons, count);
    }

    static ReplaySelection Resolve(IEnumerable<Example> group)
    {
        var (reasons, count) = Common(group);
        return ReplaySelection.Unique(reasons, count);
    }

    internal ReplaySelection LocalRule(ReplayFilePlan plan) => Resolve(Matching(plan));

    internal string NextExample(ReplayFilePlan plan) => Common(Matching(plan)).Reasons switch
    {
        Match.Both => "Both date and size fit. Try another set where the largest files are older.",
        Match.Neither => "No consistent pattern yet. Suggestions for similar files are paused.",
        _ => "Several rules fit. Try a different number of folders or a different mix of dates and sizes."
    };

    // Ask for another example only on a fresh set where two interpretations
    // make different predictions. Never learn from the predictions themselves.
    internal string Clarify(ReplayFilePlan plan)
    {
        if (!CanStudy(plan) || Examples.Count == 0) return null;
        var (mask, count) = Common(Matching(plan));
        if (mask == Match.Neither || ReplaySelection.Unique(mask, count) != null) return null;
        var context = Context(Batch(plan), Group(plan));
        if (Examples.Any(e => Context(e.Batch, e.Group) == context)) return null;
        ReplayChoiceOffer first = null;
        foreach (var guess in new[] { Match.Newest, Match.Largest, Match.NewestEach, Match.LargestEach })
        {
            if ((guess & mask) == 0) continue;
            var candidate = Predict(plan, ReplaySelection.Unique(guess, count), null);
            if (candidate == null) continue;
            if (first == null) first = candidate;
            else if (plan.Files.Any(f => first.Includes(f) != candidate.Includes(f)))
                return $"Both {first.Rule.Label} and {candidate.Rule.Label} fit before. They differ here. Teach selection to clarify.";
        }
        return null;
    }

    internal string Summary()
    {
        var lines = Examples.GroupBy(e => e.Group).OrderBy(g => g.Key.Kind)
            .Select(g => g.Key.Kind == Family.CheckedReport && g.Key.Columns == null ?
                "\nEarlier checked files   ·   teach again to specify a column rule" :
                "\n" + (g.Key.Kind == Family.CheckedReport ? "Checked " + g.Key.Columns : g.Key.Kind.ToString()) +
                "   ·   " + (Resolve(g)?.Label ?? "waiting for a clearer example"));
        return string.Concat(lines) + CheckSummary();
    }

    internal string CheckSummary() => string.Concat((SavedChecks ?? Array.Empty<string>()).Select(c =>
        $"\n{ReplayColumnRule.ParseColumns(c).Length} columns   ·   {c}"));

    internal ReplayChoiceOffer Suggest(ReplayFilePlan plan)
    {
        if (!Enabled || Examples.Count == 0 || !plan.CanRank) return null;
        var kind = Role(plan);
        if (kind == Family.Unknown) return null;
        var same = Matching(plan).ToArray();
        ReplaySelection rule;
        string evidence;
        if (same.Length != 0)
        {
            rule = Resolve(same);
            evidence = same.Length == 1 ? "One example for similar files" : "Two examples for similar files";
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
        return Predict(plan, rule, evidence);
    }

    static ReplayChoiceOffer Predict(ReplayFilePlan plan, ReplaySelection rule, string evidence)
    {
        if (rule == null || rule.Count >= plan.Files.Count) return null;
        var candidates = new List<Entry>(plan.Files);
        try { rule.Apply(candidates, false); }
        catch (ReplaySelection.Unclear) { return null; }
        if (rule.PerFolder && (candidates.Count < 2 || candidates.Count == plan.Files.Count)) return null;
        return new ReplayChoiceOffer(plan, rule, candidates, evidence);
    }
}
