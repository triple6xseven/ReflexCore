using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using Entry = ReflexCore.Studio.ReplayFilePlan.Entry;

namespace ReflexCore.Studio;

// A portable choice never contains file names, timestamps or a destination.
// There are two hypotheses. Only an unambiguous cut is worth offering.
internal sealed class ReplaySelection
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

    internal void Apply(List<Entry> files, bool partial)
    {
        if (partial) throw new Unclear("Too many matches to rank. Choose a narrower folder.");
        if (Newest && files.Any(f => !f.KnownTime))
            throw new Unclear("A file has no usable modification time. Preview the full list instead.");
        Func<Entry, ulong> key = Newest ? f => f.Written : Length;
        files.Sort((a, b) =>
        {
            int diff = key(b).CompareTo(key(a));
            return diff != 0 ? diff : StringComparer.OrdinalIgnoreCase.Compare(a.Path, b.Path);
        });
        if (files.Count > Count)
        {
            if (key(files[Count - 1]) == key(files[Count]))
                throw new Unclear("Files tie " + Explanation + " at the cutoff. Preview the full list and choose the files yourself.");
            files.RemoveRange(Count, files.Count - Count);
        }
        if (Newest) foreach (var file in files) file.ShowTime = true;
    }
}
