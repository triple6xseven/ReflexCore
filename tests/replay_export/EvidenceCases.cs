using System;
using System.IO;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Threading;
using System.Threading.Tasks;

// Loaded with Windows PowerShell 5.1 Add-Type. Virtual time tests the receipt
// boundaries. The cancellation cases use the production file worker and real
// Windows handles. Neither test sends input or substitutes a capture source.
public sealed class ReplayEvidenceCases
{
    const BindingFlags Instance = BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic;
    const BindingFlags Static = BindingFlags.Static | BindingFlags.Public | BindingFlags.NonPublic;
    const long Ms = 10000, Start = 10000000;
    readonly Type receiptType, outputType, readerType, frameType, leaseType;
    long clock;
    int checks;

    ReplayEvidenceCases(Assembly studio)
    {
        receiptType = studio.GetType("ReflexCore.Studio.ReplayEvidenceReceipt", true);
        leaseType = studio.GetType("ReflexCore.Studio.ReplayCaptureLease", true);
        outputType = studio.GetType("ReflexCore.Studio.ReplayOutput", true);
        readerType = studio.GetType("ReflexCore.Studio.ReplayFileReadback", true);
        frameType = studio.GetType("ReflexCore.Vision.VisionFrameInfo", true);
    }

    static object Make(Type type, params object[] args)
    {
        return Activator.CreateInstance(type, Instance, null, args, null);
    }

    static object Call(object owner, string method, params object[] args)
    {
        return owner.GetType().GetMethod(method, Instance).Invoke(owner, args);
    }

    static object Get(object owner, string property)
    {
        return owner.GetType().GetProperty(property, Instance).GetValue(owner, null);
    }

    void Check(bool success, string reason)
    {
        if (!success) throw new InvalidOperationException("Replay evidence: " + reason);
        checks++;
    }

    static long At(int milliseconds) { return Start + milliseconds * Ms; }
    long RealTime() { return (long)frameType.GetMethod("Now100ns", Static).Invoke(null, null); }

    object Open()
    {
        clock = Start;
        var receipt = Make(receiptType, Guid.NewGuid(), clock, new Func<long>(() => clock));
        Call(receipt, "OpenSource", clock);
        return receipt;
    }

    void Frame(object receipt, long sequence, int captured, bool matches, long generation = 1,
        int delay = 1, int deliveryDelay = 0)
    {
        clock = At(captured + delay + deliveryDelay);
        Call(receipt, "Frame", generation, sequence, At(captured), At(captured + delay), matches);
    }

    void FileSample(object receipt, int from, bool? matches, bool sameRevision, int deliveryDelay = 0)
    {
        clock = At(from + 1 + deliveryDelay);
        Call(receipt, "BeginFileRead");
        Call(receipt, "FileSample", At(from), At(from + 1), matches, sameRevision, "Absent");
    }

    static Array Events(object receipt) { return (Array)Get(receipt, "Observations"); }

    bool Has(object receipt, string witness, string reason, string state)
    {
        foreach (var e in Events(receipt))
            if (Get(e, "Witness").ToString() == witness && (string)Get(e, "Reason") == reason &&
                Get(e, "State").ToString() == state) return true;
        return false;
    }

    void End(object receipt, string screen, string file, bool overlap)
    {
        Check(!(bool)Get(receipt, "SampledOverlap"), "unfinished window produced a joint result");
        Check(((string)Call(receipt, "PlaybackSummary", true)).Contains("incomplete"), "premature playback verdict");
        clock = At(5500);
        Call(receipt, "Finish", clock, false);
        Check(Get(receipt, "Screen").ToString() == screen, "terminal screen " + screen);
        Check(Get(receipt, "File").ToString() == file, "terminal file " + file);
        Check((bool)Get(receipt, "SampledOverlap") == overlap, "terminal sampled overlap");
        string summary = (string)Call(receipt, "PlaybackSummary", true);
        Check(overlap ? summary.Contains("between matching file reads") && summary.Contains("author unknown")
            : summary.Contains("No joint result"), "playback overclaimed its evidence");
        Check(((string)Call(receipt, "PlaybackSummary", false)).Contains("Screen unverified (button changed)"),
            "changed button kept the screen claim");
        var events = Events(receipt);
        long previous = Start;
        foreach (var e in events)
        {
            long from = (long)Get(e, "From100ns"), to = (long)Get(e, "To100ns");
            long available = (long)Get(e, "Available100ns");
            Check(from >= Start && to >= from && available >= to && available >= previous,
                "monotonic event delivery");
            previous = available;
        }
        Check(Get(events.GetValue(events.Length - 2), "Witness").ToString() == "Screen" &&
            Get(events.GetValue(events.Length - 1), "Witness").ToString() == "File",
            "terminal witness order");
    }

    void Timelines()
    {
        for (int mask = 0; mask < 4; mask++)
        {
            bool screen = (mask & 1) != 0, file = (mask & 2) != 0;
            var receipt = Open();
            for (int i = 0; i <= 10; i++)
            {
                Frame(receipt, i + 1, 100 + i * 500, screen);
                FileSample(receipt, 110 + i * 500, file, i != 0);
            }
            End(receipt, screen ? "Confirmed" : "Mismatch", file ? "Confirmed" : "Mismatch", screen && file);
        }

        // A brief banner qualifies, disappears, and the file then appears.
        var disjoint = Open();
        for (int i = 0; i <= 10; i++)
        {
            Frame(disjoint, i + 1, 100 + i * 500, i <= 3);
            FileSample(disjoint, 110 + i * 500, i < 4 ? (bool?)null : true, i > 4);
        }
        Check(Has(disjoint, "Screen", "MatchesExpected", "Confirmed"), "transient screen actually qualified");
        End(disjoint, "Mismatch", "Confirmed", false);
        Check(((string)Call(disjoint, "PlaybackSummary", true)).StartsWith("Screen no longer matches · File matches"),
            "a stale success banner looked like an export");

        var rewrite = Open();
        for (int i = 0; i <= 10; i++)
        {
            Frame(rewrite, i + 1, 100 + i * 500, true);
            FileSample(rewrite, 110 + i * 500, i < 7, i != 0 && i != 7);
        }
        Check(Has(rewrite, "File", "MatchesExpected", "Confirmed"), "early file actually qualified");
        End(rewrite, "Confirmed", "Mismatch", false);
        Check(((string)Call(rewrite, "PlaybackSummary", true)).Contains("File no longer matches"),
            "a rewritten file looked like a valid export");

        // Both channels qualify near the deadline. The only *qualified*
        // screen sample came after the last file read, outside the bracket.
        var unbracketed = Open();
        for (int t = 150; t <= 3650; t += 500) FileSample(unbracketed, t, true, t != 150);
        Frame(unbracketed, 1, 3750, true);
        FileSample(unbracketed, 4150, true, true);
        Frame(unbracketed, 2, 4300, true);
        FileSample(unbracketed, 4650, true, true);
        Frame(unbracketed, 3, 4850, true);
        FileSample(unbracketed, 4950, true, true);
        Frame(unbracketed, 4, 5200, true);
        End(unbracketed, "Confirmed", "Confirmed", false);
        Check(((string)Call(unbracketed, "PlaybackSummary", true)).StartsWith("Screen matches · File matches · No joint result"),
            "two individual observations claimed overlap");
    }

    void Gaps()
    {
        var stream = Open();
        for (int i = 0; i < 4; i++) Frame(stream, i + 1, 100 + i * 500, true);
        Check(Get(stream, "Screen").ToString() == "Confirmed", "qualified source before rollover");
        Frame(stream, 5, 1700, true, 2);
        Frame(stream, 6, 1800, true);
        Check(Get(stream, "Screen").ToString() == "Unknown", "old generation stayed fenced");
        clock = At(2000);
        Call(stream, "OpenSource", clock);
        Frame(stream, 12, 1950, true, 1, 100);
        Check(Get(stream, "Screen").ToString() == "Unknown", "old sample after reopen rejected");
        for (int i = 0; i < 4; i++) Frame(stream, i + 1, 2150 + i * 500, true);
        Check(Get(stream, "Screen").ToString() == "Confirmed", "fresh reopened source can recover");
        Frame(stream, 4, 3750, true);
        Check(Get(stream, "Screen").ToString() == "Unknown", "duplicate screen sequence");
        Frame(stream, 3, 3800, true);
        Check(Get(stream, "Screen").ToString() == "Unknown", "reordered screen sequence");
        Frame(stream, 6, 3900, true);
        Check(Has(stream, "Screen", "SequenceGap", "Unknown"), "dropped sequence recorded");
        Frame(stream, 7, 4700, true);
        Check(Has(stream, "Screen", "CaptureGap", "Unknown"), "interval gap recorded");
        Frame(stream, 8, 4800, true, 1, 2, 650);
        End(stream, "Unknown", "Unknown", false);

        var absent = Open();
        for (int i = 0; i < 4; i++) FileSample(absent, 100 + i * 500, true, i > 0);
        FileSample(absent, 2000, null, false);
        Check(Get(absent, "File").ToString() == "Unknown", "missing is unknown");
        // A reordered worker completion cannot become the first sample of
        // a new stable revision after an absence.
        FileSample(absent, 1700, true, false, 350);
        Check(Has(absent, "File", "InvalidOrLateRead", "Unknown"), "file reorder across absence");
        FileSample(absent, 2800, true, false);
        FileSample(absent, 3500, true, true);
        Check(Has(absent, "File", "FileReadGap", "Unknown"), "missing file checks reset the streak");
        FileSample(absent, 4300, true, true, 660);
        Check(Get(absent, "File").ToString() == "Unknown", "late worker delivery");
        FileSample(absent, 5450, true, true, 49);
        Check(Get(absent, "File").ToString() == "Unknown", "arrival on the deadline");
        End(absent, "Unknown", "Unknown", false);

        var expired = Open();
        for (int i = 0; i < 4; i++)
        {
            Frame(expired, i + 1, 100 + i * 500, true);
            FileSample(expired, 110 + i * 500, true, i > 0);
        }
        End(expired, "Unknown", "Unknown", false);
        int sealedCount = Events(expired).Length;
        Call(expired, "FileGap", "Unreadable", clock);
        Call(expired, "ScreenGap", "CaptureUnavailable", clock);
        Call(expired, "Expire", clock);
        Call(expired, "Finish", clock, true);
        Check(Events(expired).Length == sealedCount &&
            (string)Get(expired, "StopReason") == "ObservationWindowEnded", "finished receipt is immutable");
    }

    void Reject(Action operation, string reason)
    {
        bool refused = false;
        try { operation(); }
        catch (TargetInvocationException ex) { refused = ex.InnerException is InvalidOperationException; }
        Check(refused, reason);
    }

    void Budgets()
    {
        var limited = Open();
        Call(limited, "OpenSource", Start);
        Call(limited, "OpenSource", Start);
        Reject(() => Call(limited, "OpenSource", Start), "fourth capture open");
        for (int i = 0; i < 32; i++) Frame(limited, i + 1, 25 + i * 150, true);
        Reject(() => Frame(limited, 33, 4900, true), "thirty-third screen read");
        for (int i = 0; i < 20; i++) Call(limited, "BeginFileRead");
        Reject(() => Call(limited, "BeginFileRead"), "twenty-first file read");
        Reject(() => Call(limited, "Finish", At(5499), false), "early completion");
        Call(limited, "Finish", At(4901), true);
        Reject(() => Call(limited, "OpenSource", At(4902)), "reopen after cancellation");

        var late = Open();
        clock = At(5502);
        Call(late, "FileGap", "InvalidOrLateRead", clock);
        Call(late, "Finish", At(5500), false);
        var lastDelivery = Events(late).GetValue(Events(late).Length - 3);
        Check((long)Get(late, "Ended100ns") >= (long)Get(lastDelivery, "Available100ns"),
            "final timestamp covers late harvest before sealing");

        var before = Make(receiptType, Guid.NewGuid(), Start, new Func<long>(() => Start));
        Call(before, "Finish", Start, true);
        Check((int)Get(before, "SourceOpens") == 0 && (int)Get(before, "FileReads") == 0 &&
            Get(before, "Screen").ToString() == "Cancelled" && Get(before, "File").ToString() == "Cancelled",
            "cancellation before first read");
    }

    sealed class Cleanup : IDisposable
    {
        readonly Action close;
        internal Cleanup(Action close) { this.close = close; }
        public void Dispose() { close(); }
    }

    void RetireCaptures()
    {
        // The helper's exit wait belongs to the lease's background worker.
        // Hold both disposals open while the caller tries the next lease.
        using (var started = new CountdownEvent(2))
        using (var release = new ManualResetEventSlim())
        using (var done = new CountdownEvent(2))
        {
            Func<IDisposable> open = () => new Cleanup(() => {
                started.Signal();
                release.Wait(15000);
                done.Signal();
            });
            var first = (IDisposable)Make(leaseType, open);
            var second = (IDisposable)Make(leaseType, open);
            Task stop = Task.Factory.StartNew(() => { first.Dispose(); second.Dispose(); });
            try
            {
                Check(stop.Wait(5000) && started.Wait(5000), "both stops returned during helper retirement");
                bool refused = false;
                int starts = 0;
                Func<IDisposable> extra = () => { starts++; return new Cleanup(() => {}); };
                try { ((IDisposable)Make(leaseType, extra)).Dispose(); }
                catch (TargetInvocationException ex) { refused = ex.InnerException is IOException; }
                Check(refused && starts == 0, "capture pool refused before starting a third helper");
                first.Dispose();
                second.Dispose();
            }
            finally
            {
                release.Set();
                stop.Wait(5000);
                if (!done.Wait(5000)) throw new TimeoutException("Capture cleanup did not finish.");
            }
        }
        // Take and keep both slots after the cleanup workers release them.
        IDisposable a = null, b = null;
        Func<IDisposable> empty = () => new Cleanup(() => {});
        try
        {
            Check(SpinWait.SpinUntil(() => {
                try
                {
                    if (a == null) a = (IDisposable)Make(leaseType, empty);
                    b = (IDisposable)Make(leaseType, empty);
                    return true;
                }
                catch (TargetInvocationException ex)
                {
                    if (!(ex.InnerException is IOException)) throw;
                    return false;
                }
            }, 5000), "both capture slots available after retirement");
        }
        finally
        {
            if (a != null) a.Dispose();
            if (b != null) b.Dispose();
        }
    }

    object Observe(object sample)
    {
        return Call(sample, "Observe", CancellationToken.None, null);
    }

    static bool Exclusive(string path)
    {
        try
        {
            using (File.Open(path, FileMode.Open, FileAccess.ReadWrite, FileShare.None)) return true;
        }
        catch (IOException) { return false; }
    }

    static Task Worker(object reader)
    {
        return (Task)reader.GetType().GetField("pending", Instance).GetValue(reader);
    }

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    static extern IntPtr CreateWindowEx(int ex, string cls, string name, int style,
        int x, int y, int width, int height, IntPtr parent, IntPtr menu, IntPtr instance, IntPtr param);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    static extern bool SetProp(IntPtr hwnd, string key, IntPtr value);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    static extern IntPtr RemoveProp(IntPtr hwnd, string key);
    [DllImport("user32.dll")]
    static extern bool DestroyWindow(IntPtr hwnd);

    void ReadPublication(object sample, IntPtr hwnd, bool published)
    {
        var receipt = Make(receiptType, Guid.NewGuid(), RealTime());
        var watcher = Make(readerType, sample, receipt, null, hwnd);
        using ((IDisposable)watcher)
        {
            long start = RealTime();
            Call(watcher, "Poll", start);
            Check(Worker(watcher).Wait(5000), "worker completed publication read");
            Call(watcher, "Poll", start);
            Check((bool)Get(receipt, "PublicationMissing") == !published &&
                Has(receipt, "File", published ? "MatchesExpected" : "UnpublishedMatch",
                    published ? "Pending" : "Unknown"), "only the announced revision enters the streak");
            Check(((string)Call(receipt, "Progress")).Contains("waiting for app") == !published,
                "progress reflects the publisher gap");
        }
    }

    void CheckPublication(object sample, object first)
    {
        var key = (string)outputType.Assembly.GetType("ReflexCore.Studio.ReplayPublication", true)
            .GetMethod("Key", Static).Invoke(null, new object[] {
                outputType.GetField("file", Instance).GetValue(first),
                outputType.GetField("digest", Instance).GetValue(first) });
        var hwnd = CreateWindowEx(0, "STATIC", "", 0, 0, 0, 0, 0, new IntPtr(-3),
            IntPtr.Zero, IntPtr.Zero, IntPtr.Zero);
        Check(hwnd != IntPtr.Zero, "owned message-only window");
        try
        {
            ReadPublication(sample, hwnd, false);
            Check(SetProp(hwnd, key, new IntPtr(1)), "announce one revision");
            Check((bool)Call(first, "AnnouncedBy", hwnd) && !(bool)Call(sample, "AnnouncedBy", hwnd),
                "different file with identical bytes cannot borrow publication");
            ReadPublication(sample, hwnd, true);
            RemoveProp(hwnd, key);
            ReadPublication(sample, hwnd, false);
        }
        finally
        {
            RemoveProp(hwnd, key);
            DestroyWindow(hwnd);
        }
    }

    void CancelDuringRead(object sample, string path)
    {
        for (int i = 0; i < 100; i++)
        {
            using (var entered = new ManualResetEventSlim())
            using (var release = new ManualResetEventSlim())
            {
                int chunks = 0, firstBytes = 0;
                Action<int> afterChunk = count => {
                    Interlocked.Increment(ref chunks);
                    firstBytes = count;
                    entered.Set();
                    if (!release.Wait(10000)) throw new TimeoutException();
                };
                var receipt = Make(receiptType, Guid.NewGuid(), RealTime());
                var next = Make(receiptType, Guid.NewGuid(), RealTime());
                var reader = Make(readerType, sample, receipt, afterChunk);
                var reopened = Make(readerType, sample, next, null);
                Task oldWorker = null, newWorker = null;
                try
                {
                    Call(reader, "Poll", RealTime());
                    oldWorker = Worker(reader);
                    Check(oldWorker != null && entered.Wait(5000), "worker entered physical file read");
                    Check(firstBytes == 65536 && !Exclusive(path), "read in progress on ordinary file");
                    Call(receipt, "Finish", RealTime(), true);
                    ((IDisposable)reader).Dispose();
                    int sealedCount = Events(receipt).Length;
                    Call(reopened, "Poll", RealTime());
                    Check((int)Get(next, "FileReads") == 0 && Worker(reopened) == null,
                        "second attempt did not queue behind a cancelled reader");
                    release.Set();
                    Check(oldWorker.Wait(5000) && chunks == 1 && Exclusive(path), "cancel stopped hashing and released handle");
                    Call(reader, "Poll", RealTime());
                    Check(Events(receipt).Length == sealedCount && Get(receipt, "File").ToString() == "Cancelled",
                        "cancelled completion did not publish");
                    Call(reopened, "Poll", RealTime());
                    newWorker = Worker(reopened);
                    Check(newWorker != null && newWorker.Wait(5000), "next attempt physically reopened the file");
                    Call(reopened, "Poll", RealTime());
                    Check((int)Get(next, "FileReads") == 1 && Has(next, "File", "MatchesExpected", "Pending") &&
                        Events(receipt).Length == sealedCount, "only new attempt received the new read");
                }
                finally
                {
                    release.Set();
                    ((IDisposable)reader).Dispose();
                    ((IDisposable)reopened).Dispose();
                    if (oldWorker != null) oldWorker.Wait(5000);
                    if (newWorker != null) newWorker.Wait(5000);
                }
            }
        }
    }

    void OrdinaryFiles(string newRoot)
    {
        if (string.IsNullOrEmpty(newRoot) || newRoot != Path.GetFullPath(newRoot) ||
            Directory.Exists(newRoot) || File.Exists(newRoot))
            throw new ArgumentException("Supply a new absolute scratch directory.", "newRoot");
        Directory.CreateDirectory(newRoot);
        string path = Path.Combine(newRoot, "export.bin"), kept = Path.Combine(newRoot, "sample.bin");
        try
        {
            byte[] data = new byte[3 * 65536];
            data[0] = 71;
            File.WriteAllBytes(path, data);
            var sample = outputType.GetMethod("Remember", Static).Invoke(null, new object[] { path });
            Check(!(bool)Call(sample, "IsAbsent"), "existing destination refused");
            // Keep the original file alive so the filesystem cannot reuse
            // its identity for the exported or rewritten file.
            File.Move(path, kept);
            Check((bool)Call(sample, "IsAbsent") && !(bool)Get(Observe(sample), "Present"), "absent destination");
            File.WriteAllBytes(path, data);
            var first = Observe(sample);
            CheckPublication(sample, first);
            Check((bool)Call(sample, "SameBytes", first) && (bool)Call(first, "SameRevision", Observe(sample)),
                "stable exact new output");
            data[data.Length - 1]++;
            File.WriteAllBytes(path, data);
            var changed = Observe(sample);
            Check(!(bool)Call(sample, "SameBytes", changed) && !(bool)Call(first, "SameRevision", changed),
                "in-place byte rewrite detected");
            data[data.Length - 1]--;
            File.WriteAllBytes(path, data);
            File.SetLastWriteTimeUtc(path, new DateTime(2020, 1, 2, 3, 4, 5, DateTimeKind.Utc));
            var restored = Observe(sample);
            Check((bool)Call(first, "SameBytes", restored) && !(bool)Call(first, "SameRevision", restored),
                "same-byte rewrite is a new revision");
            using (File.Open(path, FileMode.Open, FileAccess.ReadWrite, FileShare.None))
            {
                bool refused = false;
                try { Observe(sample); }
                catch (TargetInvocationException ex) { refused = ex.InnerException is InvalidDataException; }
                Check(refused && !(bool)Call(sample, "IsAbsent"), "exclusive lock refused");
            }
            CancelDuringRead(sample, path);
        }
        finally
        {
            File.Delete(path);
            File.Delete(kept);
            Directory.Delete(newRoot, false);
        }
    }

    void ScreenOnly()
    {
        foreach (bool lateMatch in new[] { false, true })
        {
            clock = Start;
            var receipt = Make(receiptType, Guid.NewGuid(), clock, new Func<long>(() => clock), false);
            Call(receipt, "OpenSource", clock);
            int seq = 0;
            foreach (int ms in new[] { 200, 550, 940, 1450, 1700, 2100, 2500, 2900, 3300, 3349,
                3350, 3700, 4100, 4500, 4900, 5350 })
            {
                Frame(receipt, ++seq, ms, ms < 2100 ? !lateMatch : lateMatch);
                if (ms == 1450 || ms == 3350)
                    Check(Get(receipt, "Screen").ToString() == ((ms == 3350) == lateMatch ? "Confirmed" : "Mismatch"),
                        "screen streak spans 1250ms on the capture clock");
                if (ms == 3349) Check(Get(receipt, "Screen").ToString() == "Pending", "short flash");
                Check(((string)Call(receipt, "PlaybackSummary", true)).Contains("incomplete"),
                    "no screen-only credit before deadline");
            }
            Check(!((string)Call(receipt, "Progress")).Contains("File"), "no phantom file progress");
            clock = At(5500);
            Call(receipt, "Finish", clock, false);
            string summary = (string)Call(receipt, "PlaybackSummary", true);
            Check(summary.StartsWith(lateMatch ? "Screen matches" : "Screen no longer matches") &&
                !summary.Contains("File") && (int)Get(receipt, "FileReads") == 0 && !(bool)Get(receipt, "SampledOverlap"),
                "late reversal controls the screen-only verdict");
            Check(((string)Call(receipt, "PlaybackSummary", false)).Contains("button changed"),
                "mask changes invalidate screen-only results");
        }
    }

    public static int Run(Assembly studio, string newScratchRoot)
    {
        var test = new ReplayEvidenceCases(studio);
        test.Timelines();
        test.ScreenOnly();
        test.Gaps();
        test.Budgets();
        test.RetireCaptures();
        test.OrdinaryFiles(newScratchRoot);
        return test.checks;
    }
}
