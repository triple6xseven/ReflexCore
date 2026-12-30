using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Threading;
using static ReflexCore.Studio.OrdinaryFile;
using static ReflexCore.Studio.FilePublication;

namespace ReflexCore.Studio;

internal sealed partial class ReplayFilePlan
{
    // A measurement may include an arbitrary folder. Only these two cache
    // locations can also offer deletion. Cleanup never accepts a wildcard.
    internal readonly List<Entry> Stale = new();
    internal string CacheExtension { get; private set; }
    string cacheRoot;
    HandleInfo cacheIdentity;
    long cutoff;

    static string Kind(string root)
    {
        if (Same(root, Folder(ReplayRequest.Shaders))) return ".dxcache";
        if (Same(root, Folder(Path.GetTempPath())) && root.Length > 3) return ".tmp";
        return null;
    }

    void PrepareCacheReview(string[] roots)
    {
        if (roots.Length != 1) return;
        cacheRoot = roots[0];
        CacheExtension = Kind(cacheRoot);
        if (CacheExtension == null) return;
        cutoff = DateTime.UtcNow.AddDays(-14).ToFileTimeUtc();
        if (!InFolder(cacheRoot, h => cacheIdentity = h)) throw new DirectoryNotFoundException();
    }

    bool Eligible(string path, HandleInfo version)
    {
        bool Old(uint hi, uint lo)
        {
            long stamp = ((long)hi << 32) + lo;
            return stamp > 0 && stamp <= cutoff;
        }
        if (CacheExtension == null || !Same(Path.GetExtension(path), CacheExtension) ||
            (version.Attributes & (FileAttributes.System | FileAttributes.ReadOnly |
                                   FileAttributes.Encrypted | FileAttributes.Hidden)) != 0 ||
            !Old(version.WrittenHigh, version.WrittenLow) || !Old(version.CreatedHigh, version.CreatedLow) ||
            !Old(version.AccessHigh, version.AccessLow)) return false;
        // Never offer files inside an application's private temporary subfolders.
        return CacheExtension == ".tmp" ? Same(Path.GetDirectoryName(path), cacheRoot) :
            path.StartsWith(cacheRoot + "\\", StringComparison.OrdinalIgnoreCase);
    }

    void ConsiderForCleanup(Entry file)
    {
        if (!Eligible(file.Path, file.Version) || (Stale.Count == 100 && file.Bytes <= Stale[99].Bytes)) return;
        Stale.Add(file);
        Stale.Sort((a, b) => b.Bytes.CompareTo(a.Bytes));
        if (Stale.Count > 100) Stale.RemoveAt(100);
    }

    internal void RemoveSelected(CancellationToken stop)
    {
        if (Request.Intent != ReplayIntent.Measure || CacheExtension == null ||
            Kind(cacheRoot) != CacheExtension || Interlocked.Exchange(ref consumed, 1) != 0)
            throw new InvalidOperationException();
        var chosen = Stale.Where(f => f.Available && f.Selected).ToArray();
        if (chosen.Length == 0) throw new InvalidOperationException();
        if (!InFolder(cacheRoot, current =>
        {
            if (!IsFile(current, cacheIdentity)) throw new IOException();
            foreach (var file in chosen)
            {
                if (stop.IsCancellationRequested) { Stopped = true; break; }
                try
                {
                    if (!InFolder(Path.GetDirectoryName(file.Path), _ =>
                    {
                        using var handle = CreateFile(file.Path, 0x10080u, 0, IntPtr.Zero, 3, OpenLink, IntPtr.Zero);
                        var now = Validate(handle, false);
                        if (!ReplayOutput.SameFileVersion(file.Version, now) || !Eligible(file.Path, now))
                            throw new IOException();
                        stop.ThrowIfCancellationRequested();
                        Remove(handle);
                    }) || Exists(file.Path)) throw new IOException();
                    file.Note = "Removed";
                    Verified++;
                }
                catch (OperationCanceledException) { Stopped = true; break; }
                catch (Exception ex) when (CannotRead(ex))
                {
                    file.Note = "Changed, busy or removal unconfirmed";
                    Failed++;
                }
            }
        })) throw new DirectoryNotFoundException();
        foreach (var file in Stale.Where(f => f.Available)) file.Note = file.Selected ? "Not processed" : "Not selected";
    }
}
