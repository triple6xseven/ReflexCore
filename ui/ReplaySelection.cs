using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using Entry = ReflexCore.Studio.ReplayFilePlan.Entry;

namespace ReflexCore.Studio;

// A portable choice never contains file names, timestamps or a destination.
// There are two hypotheses. Only an unambiguous cut is worth offering.
internal sealed class ReplaySelection : IComparer<Entry>
{
    internal const string Quantity = @"(?:[1-9][0-9]?|100)";
    internal int Count { get; }
    internal bool Newest { get; }
    internal string Code => (Newest ? "newest " : "largest ") + Count.ToString(CultureInfo.InvariantCulture);
    internal string Explanation => Newest ? "by last modification time" : "by file size";

    internal ReplaySelection(string order, int count)
    {
        if (order is not ("newest" or "largest") || count is < 1 or > 100) throw new InvalidDataException();
        Newest = order == "newest";
        Count = count;
    }

    static ulong Length(Entry e) => (ulong)e.Bytes;

    internal static ReplaySelection Infer(IReadOnlyCollection<Entry> files, Entry[] selected)
    {
        if (files.Count < 3 || selected.Length is < 1 or > 100 || selected.Length >= files.Count) return null;
        var chosen = new HashSet<Entry>(selected);
        bool Matches(Func<Entry, ulong> key) =>
            selected.Min(key) > files.Where(f => !chosen.Contains(f)).Max(key);
        bool newest = files.All(f => f.KnownTime) && Matches(f => f.Written), largest = Matches(Length);
        return newest == largest ? null : new ReplaySelection(newest ? "newest" : "largest", selected.Length);
    }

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
        files.Sort(this);
        if (files.Count > Count)
        {
            if (Key(files[Count - 1]) == Key(files[Count]))
                throw new Unclear("Files tie " + Explanation + " at the cutoff. Preview the full list and choose the files yourself.");
            files.RemoveRange(Count, files.Count - Count);
        }
        if (Newest) foreach (var file in files) file.ShowTime = true;
    }
}
