using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Threading;
using static ReflexCore.Studio.OrdinaryFile;

namespace ReflexCore.Studio;

internal sealed partial class ReplayFilePlan
{
    internal bool CanDemonstrate => Request.Intent == ReplayIntent.Find && CanRank && Files.Count <= 500 &&
        Files.Select(f => f.Path).Distinct(StringComparer.OrdinalIgnoreCase).Count() == Files.Count;

    // A flat folder of copies needs unique names. An explicit selection
    // can still distinguish identically named originals in different folders.
    internal bool CanCompareCopies => CanDemonstrate &&
        Files.Select(f => f.Name).Distinct(StringComparer.OrdinalIgnoreCase).Count() == Files.Count;

    static bool MatchesPreview(Entry f)
    {
        try
        {
            return WithFolder(f.Parent, false, _ =>
            {
                using var original = CreateFile(f.Path, 0x80, 7, IntPtr.Zero, 3, OpenLink, IntPtr.Zero);
                return ReplayOutput.SameFileVersion(f.Version, Validate(original, false)) ? f : null;
            }) != null;
        }
        catch (Exception ex) when (CannotRead(ex)) { return false; }
    }

    internal Entry[] PickOriginals(string[] paths, CancellationToken stop)
    {
        stop.ThrowIfCancellationRequested();
        if (!CanDemonstrate || paths == null || paths.Length is < 1 or > 100 || paths.Length >= Files.Count)
            throw new ReplaySelection.Unclear("Choose 1–100 original files and leave at least one out.");
        var picked = new HashSet<string>(paths, StringComparer.OrdinalIgnoreCase);
        var matches = Files.Where(f => picked.Contains(f.Path)).ToArray();
        if (matches.Length != paths.Length)
            throw new ReplaySelection.Unclear("Choose original files from this search, each only once.");

        // Never open a dropped path. Check both winners and alternatives
        // against the versions we displayed. Ranking needs no file contents.
        foreach (var f in Files)
        {
            stop.ThrowIfCancellationRequested();
            if (!MatchesPreview(f)) throw DifferentCopy();
        }
        return matches;
    }

    internal Entry[] CompareCopies(string folder, CancellationToken stop)
    {
        if (!CanCompareCopies) throw new InvalidOperationException();
        folder = Folder(folder);
        if (folder.Length <= 3 || Files.Any(f => f.Path.StartsWith(folder + "\\", StringComparison.OrdinalIgnoreCase)))
            throw new ReplaySelection.Unclear("Choose a separate folder containing your selection.");
        var copies = new Dictionary<Entry, HandleInfo>();
        long total = 0;
        stop.ThrowIfCancellationRequested();
        if (!InFolder(folder, _ =>
        {
            // Pin the destination directory. Missing, inaccessible and
            // different are three distinct outcomes, not votes for exclusion.
            foreach (var f in Files)
            {
                stop.ThrowIfCancellationRequested();
                string path = Path.Combine(folder, f.Name);
                using var copy = CreateFile(path, 0x80, 7, IntPtr.Zero, 3, OpenLink, IntPtr.Zero);
                if (copy.IsInvalid && Marshal.GetLastWin32Error() == 2) continue;
                var info = Validate(copy, false);
                if (IsFile(f.Version, info) || info.SizeHigh != f.Version.SizeHigh || info.SizeLow != f.Version.SizeLow)
                    throw DifferentCopy();
                if (copies.Count >= 100 || f.Bytes > 512L * 1024 * 1024 - total)
                    throw new ReplaySelection.Unclear("Choose up to 100 copies totalling 512 MiB or less.");
                total += f.Bytes;
                copies.Add(f, info);
            }
            if (copies.Count == 0 || copies.Count == Files.Count)
                throw new ReplaySelection.Unclear("Choose a folder with some of these files, keeping their original names.");

            foreach (var f in Files)
            {
                stop.ThrowIfCancellationRequested();
                bool chosen = copies.TryGetValue(f, out var saved);
                if (!InFolder(f.Parent, parent =>
                {
                    using var original = CreateFile(f.Path, chosen ? 0x80000000u : 0x80u, 1, IntPtr.Zero, 3, OpenLink, IntPtr.Zero);
                    if (!ReplayOutput.SameFileVersion(f.Version, Validate(original, false))) throw DifferentCopy();
                    if (!chosen) return;
                    using var copy = CreateFile(Path.Combine(folder, f.Name), 0x80000000u, 1, IntPtr.Zero, 3, OpenLink, IntPtr.Zero);
                    if (!ReplayOutput.SameFileVersion(saved, Validate(copy, false))) throw DifferentCopy();
                    using var a = new FileStream(original, FileAccess.Read);
                    using var b = new FileStream(copy, FileAccess.Read);
                    if (!Hash(a, stop).SequenceEqual(Hash(b, stop)) ||
                        !ReplayOutput.SameFileVersion(f.Version, Validate(original, false)) ||
                        !ReplayOutput.SameFileVersion(saved, Validate(copy, false))) throw DifferentCopy();
                })) throw DifferentCopy();
            }
            // A copy in progress must not turn a partial selection into a lesson.
            foreach (var f in Files)
            {
                stop.ThrowIfCancellationRequested();
                using var file = CreateFile(Path.Combine(folder, f.Name), 0x80, 7, IntPtr.Zero, 3, OpenLink, IntPtr.Zero);
                if (copies.TryGetValue(f, out var saved))
                {
                    if (!ReplayOutput.SameFileVersion(saved, Validate(file, false))) throw DifferentCopy();
                }
                else if (!file.IsInvalid || Marshal.GetLastWin32Error() != 2) throw DifferentCopy();
            }
        })) throw new DirectoryNotFoundException();
        return copies.Keys.ToArray();
    }

    static InvalidDataException DifferentCopy() =>
        new("A file changed or does not match. Wait for copying to finish and preview again.");

    internal ReplayFilePlan FocusSearch(ReplayChoiceOffer offer)
    {
        if (Request.Intent != ReplayIntent.Find || !CanRank || offer?.Owner != this) throw new InvalidOperationException();
        var subset = new ReplayFilePlan(Request.Select(offer.Rule)) { Found = Found, Visited = Visited, Bytes = Bytes };
        subset.Files.AddRange(Files.Where(offer.Includes));
        subset.Files.Sort(offer.Rule);
        return subset;
    }
}
