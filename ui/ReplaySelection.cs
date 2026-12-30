using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using Entry = ReflexCore.Studio.ReplayFilePlan.Entry;

namespace ReflexCore.Studio;

// A portable choice never contains file names, timestamps or a destination.
// Rank the whole set or take a winner in each folder. Never break ties by name.
internal sealed class ReplaySelection : IComparer<Entry>
{
    internal const string Quantity = @"(?:[1-9][0-9]?|100)";
    internal int Count { get; }
    internal bool Newest { get; }
    internal bool PerFolder { get; }
    internal string Code => (Newest ? "newest " : "largest ") +
        (PerFolder ? "per folder" : Count.ToString(CultureInfo.InvariantCulture));
    internal string Label => PerFolder || Count > 1 ? Code : Newest ? "newest file" : "largest file";
    internal string Explanation => (Newest ? "by last modification time" : "by file size") +
        (PerFolder ? " in each folder" : "");

    internal ReplaySelection(string order, int count, bool perFolder = false)
    {
        if (order is not ("newest" or "largest") || count is < 1 or > 100 || perFolder && count != 1)
            throw new InvalidDataException();
        Newest = order == "newest";
        Count = count;
        PerFolder = perFolder;
    }

    static ulong Length(Entry e) => (ulong)e.Bytes;

    [Flags]
    internal enum Match
    {
        Neither = 0, Newest = 1, Largest = 2, Both = Newest | Largest,
        NewestEach = 4, LargestEach = 8, Each = NewestEach | LargestEach, All = Both | Each
    }

    static IEnumerable<IGrouping<string, Entry>> Folders(IEnumerable<Entry> files) =>
        files.GroupBy(f => f.Parent, StringComparer.OrdinalIgnoreCase);

    internal static Match Explain(IReadOnlyCollection<Entry> files, Entry[] selected)
    {
        if (files.Count < 3 || selected.Length is < 1 or > 100 || selected.Length >= files.Count) return Match.Neither;
        var chosen = new HashSet<Entry>(selected);
        bool Matches(Func<Entry, ulong> key) =>
            selected.Min(key) > files.Where(f => !chosen.Contains(f)).Max(key);
        var mask = files.All(f => f.KnownTime) && Matches(f => f.Written) ? Match.Newest : Match.Neither;
        if (Matches(Length)) mask |= Match.Largest;
        if (selected.Length < 2) return mask;
        // A directory containing only one file cannot demonstrate a preference.
        // Require independent alternatives in at least two folders.
        var each = Match.Each;
        int comparisons = 0;
        foreach (var group in Folders(files))
        {
            var picked = group.Where(chosen.Contains).Take(2).ToArray();
            if (picked.Length != 1) return mask;
            if (group.Count() < 2) continue;
            comparisons++;
            foreach (var other in group)
            {
                if (other == picked[0]) continue;
                if (!other.KnownTime || !picked[0].KnownTime || other.Written >= picked[0].Written)
                    each &= ~Match.NewestEach;
                if (other.Bytes >= picked[0].Bytes) each &= ~Match.LargestEach;
                if (each == Match.Neither) return mask;
            }
        }
        return comparisons >= 2 ? mask | each : mask;
    }

    internal static ReplaySelection Unique(Match mask, int count) => mask switch
    {
        Match.Newest => new ReplaySelection("newest", count),
        Match.Largest => new ReplaySelection("largest", count),
        Match.NewestEach => new ReplaySelection("newest", 1, true),
        Match.LargestEach => new ReplaySelection("largest", 1, true),
        _ => null
    };

    internal sealed class Unclear : InvalidOperationException
    {
        internal Unclear(string message) : base(message) { }
    }

    ulong Key(Entry e) => Newest ? e.Written : Length(e);

    public int Compare(Entry a, Entry b)
    {
        int diff = Key(b).CompareTo(Key(a));
        return diff != 0 ? diff : StringComparer.OrdinalIgnoreCase.Compare(a.Path, b.Path);
    }

    // Keep one runner-up so a tie at the cutoff survives a long scan.
    // Only the final cutoff matters. Better candidates may still arrive.
    internal void Consider(List<Entry> files, Entry entry)
    {
        if (Newest && !entry.KnownTime) throw MissingTime();
        int index = files.BinarySearch(entry, this);
        if (index < 0) index = ~index;
        if (index > Count) return;
        if (files.Count > Count) files.RemoveAt(Count);
        files.Insert(index, entry);
    }

    static Unclear MissingTime() => new("A file has no usable modification time. Preview the full list instead.");

    internal void Apply(List<Entry> files, bool partial)
    {
        if (partial) throw new Unclear("Too many matches to rank. Choose a narrower folder.");
        if (Newest && files.Any(f => !f.KnownTime)) throw MissingTime();
        if (PerFolder)
        {
            var winners = new List<Entry>();
            foreach (var group in Folders(files))
            {
                if (winners.Count == 100) throw new Unclear("More than 100 folders match. Choose a narrower folder.");
                var pair = group.OrderByDescending(Key).Take(2).ToArray();
                if (pair.Length == 2 && Key(pair[0]) == Key(pair[1]))
                    throw new Unclear("Two files tie in the same folder. Preview all files to choose.");
                winners.Add(pair[0]);
            }
            files.Clear();
            files.AddRange(winners);
            foreach (var file in files) file.ShowParent = true;
        }
        files.Sort(this);
        if (!PerFolder && files.Count > Count)
        {
            if (Key(files[Count - 1]) == Key(files[Count]))
                throw new Unclear("Files tie " + Explanation + " at the cutoff. Preview the full list and choose the files yourself.");
            files.RemoveRange(Count, files.Count - Count);
        }
        if (Newest) foreach (var file in files) file.ShowTime = true;
    }
}
