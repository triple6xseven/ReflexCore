using ReflexCore.Vision;
using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;

namespace ReflexCore.Studio;

internal enum ReplayWitness { Screen, File }
internal enum ReplayWitnessState { Pending, Unknown, Cancelled, Mismatch, Confirmed }

// All times use the same local QPC domain as WGC, in 100 ns units. No
// file identity, path, digest, text, HWND or pixel data enters these rows.
internal sealed class ReplayObservation
{
    public ReplayWitness Witness { get; }
    public ReplayWitnessState State { get; }
    public string Reason { get; }
    public long From100ns { get; }
    public long To100ns { get; }
    // Delivery can lag behind a completed worker read. A projected observer
    // can use the result only from the moment the collector received it.
    public long Available100ns { get; }
    public int SourceAttempt { get; }
    public long Generation { get; }
    public long Sequence { get; }

    internal ReplayObservation(ReplayWitness witness, ReplayWitnessState state, string reason,
        long from, long to, long available, int attempt, long generation, long sequence)
    {
        Witness = witness;
        State = state;
        Reason = reason;
        From100ns = from;
        To100ns = to;
        Available100ns = available;
        SourceAttempt = attempt;
        Generation = generation;
        Sequence = sequence;
    }
}

internal sealed class ReplayEvidenceReceipt
{
    internal const int MaxScreenReads = 32, MaxFileReads = 20, MaxSourceOpens = 3;
    internal const long Ms = 10000, Horizon = 5500 * Ms, Fresh = 650 * Ms;
    const long Settle = PendingReadback.SettleMs * Ms;
    readonly List<ReplayObservation> rows = new(80);
    readonly Func<long> clock;
    readonly bool fileRequested;
    long generation, sequence, lastCapture, screenFrom, opened;
    bool screenMatch, generationChanged, fileMatch;
    int streak;
    long fileFrom, fileTo, fileLastStart, fileRevision, lastFileCompletion;
    int lastFileRead;
    public Guid AttemptId { get; }
    public long Started100ns { get; }
    public long Ended100ns { get; private set; }
    public string StopReason { get; private set; } = "Observing";
    public ReplayWitnessState Screen { get; private set; } = ReplayWitnessState.Pending;
    public ReplayWitnessState File { get; private set; } = ReplayWitnessState.Pending;
    public int ScreenReads { get; private set; }
    public int FileReads { get; private set; }
    public int SourceOpens { get; private set; }
    public ReplayObservation[] Observations => rows.ToArray();

    // A qualified pixel sample inside the interval bracketed by two stable
    // file samples. Neither continuity between samples nor authorship follows.
    public bool SampledOverlap => StopReason == "ObservationWindowEnded" &&
        Screen == ReplayWitnessState.Confirmed && File == ReplayWitnessState.Confirmed &&
        rows.Any(r => r.Witness == ReplayWitness.Screen && r.State == ReplayWitnessState.Confirmed &&
            r.Reason == "MatchesExpected" && r.SourceAttempt == SourceOpens && r.From100ns >= Math.Max(screenFrom, fileFrom) &&
            r.From100ns <= fileLastStart);

    internal string PlaybackSummary(bool maskValid)
    {
        if (StopReason != "ObservationWindowEnded")
            return fileRequested ? "Check incomplete. No joint result." : "Visual check incomplete.";
        if (maskValid && SampledOverlap)
            return "Screen matched between matching file reads. File author unknown.";
        string Describe(ReplayWitness witness, ReplayWitnessState state) => state switch
        {
            ReplayWitnessState.Confirmed => "matches",
            ReplayWitnessState.Mismatch => rows.Any(r => r.Witness == witness && r.Reason == "MatchesExpected")
                ? "no longer matches" : "differs",
            _ => "unverified"
        };
        string screen = maskValid ? Describe(ReplayWitness.Screen, Screen) : "unverified (button changed)";
        if (!fileRequested) return $"Screen {screen} at the end of the check. Verify the task result.";
        return $"Screen {screen} · File {Describe(ReplayWitness.File, File)} · No joint result.";
    }

    internal bool PublicationMissing { get; private set; }

    internal string Progress()
    {
        long now = clock();
        string screen = streak == 0 || now - lastCapture > Fresh ? "waiting for frame" :
            $"last frame {(now - lastCapture) / Ms} ms ago";
        string file = PublicationMissing ? "waiting for app" :
            fileFrom == 0 || now - fileTo > Fresh ? "waiting for file" : "read";
        double left = Math.Max(0, Horizon - (now - Started100ns)) / (1000.0 * Ms);
        if (!fileRequested) return $"Screen · {screen}   {left:0.0}s left";
        return $"Screen · {screen}   File · {file}   {left:0.0}s left";
    }

    internal ReplayEvidenceReceipt(Guid attemptId, long started)
        : this(attemptId, started, VisionFrameInfo.Now100ns) { }

    internal ReplayEvidenceReceipt(Guid attemptId, long started, Func<long> clock)
        : this(attemptId, started, clock, true) { }

    internal ReplayEvidenceReceipt(Guid attemptId, long started, Func<long> clock, bool fileRequested)
    {
        this.fileRequested = fileRequested;
        this.clock = clock ?? throw new ArgumentNullException(nameof(clock));
        if (attemptId == Guid.Empty || started <= 0) throw new ArgumentOutOfRangeException();
        AttemptId = attemptId;
        Started100ns = started;
    }

    void Record(ReplayWitness witness, string reason, long from, long to, long? available = null)
    {
        // Each read may emit a reset, a sample and an expiry. Two terminal
        // rows and up to three capture opens fit within this fixed ceiling.
        if (rows.Count >= 176) throw new InvalidOperationException();
        rows.Add(new ReplayObservation(witness, witness == ReplayWitness.Screen ? Screen : File, reason,
            from, to, available ?? clock(), witness == ReplayWitness.Screen ? SourceOpens : 1,
            witness == ReplayWitness.Screen ? generation : fileRevision, witness == ReplayWitness.Screen ? sequence : FileReads));
    }

    internal void OpenSource(long now)
    {
        if (Ended100ns != 0 || SourceOpens >= MaxSourceOpens) throw new InvalidOperationException();
        SourceOpens++;
        opened = now;
        generationChanged = false;
        sequence = generation = lastCapture = 0;
        ScreenGap(SourceOpens == 1 ? "CaptureOpened" : "CaptureReopened", now);
    }

    internal void ScreenGap(string reason, long now) => ResetScreen(reason, now, clock());

    void ResetScreen(string reason, long at, long available)
    {
        if (Ended100ns != 0) return;
        if (reason == "GenerationChanged") generationChanged = true;
        streak = 0;
        screenFrom = 0;
        Screen = ReplayWitnessState.Unknown;
        Record(ReplayWitness.Screen, reason, at, at, available);
    }

    internal void RejectFrame(string reason, long now)
    {
        if (Ended100ns != 0 || ScreenReads >= MaxScreenReads) throw new InvalidOperationException();
        ScreenReads++;
        ScreenGap(reason, now);
    }

    internal void Frame(long gen, long seq, long captured, long received, bool match)
    {
        if (Ended100ns != 0 || ScreenReads >= MaxScreenReads) throw new InvalidOperationException();
        ScreenReads++;
        long available = clock();
        if (SourceOpens == 0 || generationChanged || gen <= 0 || seq <= sequence ||
            captured <= lastCapture || captured <= opened || received < captured ||
            available < received || available - captured > Fresh || available - Started100ns >= Horizon ||
            (generation != 0 && gen != generation))
        {
            ResetScreen(generationChanged || (gen != generation && generation != 0)
                ? "GenerationChanged" : "InvalidOrStaleFrame", available, available);
            return;
        }
        if (sequence != 0 && (seq != sequence + 1 || captured - lastCapture > Fresh))
            ResetScreen(seq != sequence + 1 ? "SequenceGap" : "CaptureGap", captured, available);
        generation = gen;
        sequence = seq;
        lastCapture = captured;
        if (streak == 0 || screenMatch != match)
        {
            screenFrom = captured;
            screenMatch = match;
            streak = 0;
        }
        streak++;
        Screen = streak >= 3 && captured - screenFrom >= Settle
            ? (match ? ReplayWitnessState.Confirmed : ReplayWitnessState.Mismatch) : ReplayWitnessState.Pending;
        Record(ReplayWitness.Screen, match ? "MatchesExpected" : "DiffersFromExpected", captured, received, available);
    }

    internal void BeginFileRead()
    {
        if (Ended100ns != 0 || FileReads >= MaxFileReads) throw new InvalidOperationException();
        FileReads++;
    }

    internal void FileGap(string reason, long now) => ResetFile(reason, now, now, clock());

    void ResetFile(string reason, long from, long to, long available)
    {
        if (Ended100ns != 0) return;
        fileFrom = fileTo = fileLastStart = 0;
        PublicationMissing = reason is "UnpublishedMatch" or "UnpublishedDifference";
        File = ReplayWitnessState.Unknown;
        Record(ReplayWitness.File, reason, from, to, available);
    }

    internal void FileSample(long from, long to, bool? match, bool stableRevision, string unavailable)
    {
        if (Ended100ns != 0 || FileReads <= lastFileRead) throw new InvalidOperationException();
        lastFileRead = FileReads;
        long available = clock();
        if (from < Started100ns || from < lastFileCompletion || to < from || to - from > Fresh ||
            available < to || available - to > Fresh || available - Started100ns >= Horizon)
        {
            ResetFile("InvalidOrLateRead", available, available, available);
            return;
        }
        lastFileCompletion = to;
        if (!match.HasValue)
        {
            ResetFile(unavailable, from, to, available);
            return;
        }
        if (fileFrom != 0 && from - fileTo > Fresh)
        {
            ResetFile("FileReadGap", from, from, available);
            stableRevision = false;
        }
        if (!stableRevision || fileFrom == 0 || fileMatch != match.Value)
        {
            fileRevision++;
            fileFrom = to;
        }
        fileMatch = match.Value;
        PublicationMissing = false;
        fileLastStart = from;
        fileTo = to;
        bool settled = from - fileFrom >= Settle;
        File = !settled ? ReplayWitnessState.Pending : match.Value ? ReplayWitnessState.Confirmed :
            to - Started100ns >= 4000 * Ms ? ReplayWitnessState.Mismatch : ReplayWitnessState.Pending;
        Record(ReplayWitness.File, match.Value ? "MatchesExpected" : "DiffersFromExpected", from, to, available);
    }

    internal void Expire(long now)
    {
        if (Ended100ns != 0) return;
        if (streak > 0 && now - lastCapture > Fresh) ScreenGap("CaptureGap", now);
        if (fileFrom > 0 && now - fileTo > Fresh) FileGap("FileReadGap", now);
    }

    internal void Finish(long now, bool cancelled)
    {
        if (Ended100ns != 0) return;
        if (now < Started100ns || (!cancelled && now - Started100ns < Horizon))
            throw new InvalidOperationException();
        Expire(now);
        // Expiry can publish a final gap. Seal after its actual delivery.
        now = Math.Max(now, clock());
        Ended100ns = now;
        StopReason = cancelled ? "Cancelled" : "ObservationWindowEnded";
        if (cancelled) Screen = File = ReplayWitnessState.Cancelled;
        else
        {
            if (Screen == ReplayWitnessState.Pending) Screen = ReplayWitnessState.Unknown;
            if (File == ReplayWitnessState.Pending) File = ReplayWitnessState.Unknown;
        }
        Record(ReplayWitness.Screen, StopReason, now, now);
        if (fileRequested) Record(ReplayWitness.File, StopReason, now, now);
    }
}

// One bounded worker shared by opt-in attempts. Stop never waits for a
// filesystem call. Its result has no callback or path into a later attempt.
internal sealed class ReplayFileReadback : IDisposable
{
    sealed class Sample
    {
        internal ReplayOutput Output;
        internal long From, To;
    }

    static readonly SemaphoreSlim reader = new(1, 1);
    readonly CancellationTokenSource cancellation = new();
    readonly ReplayOutput sample;
    readonly ReplayEvidenceReceipt receipt;
    readonly Action<int> afterChunk;
    readonly IntPtr publisher;
    Task<Sample> pending;
    ReplayOutput previous;
    long next;
    bool disposed;

    internal ReplayFileReadback(ReplayOutput sample, ReplayEvidenceReceipt receipt, Action<int> afterChunk = null)
        : this(sample, receipt, afterChunk, IntPtr.Zero) { }

    internal ReplayFileReadback(ReplayOutput sample, ReplayEvidenceReceipt receipt, Action<int> afterChunk, IntPtr publisher)
    {
        this.sample = sample ?? throw new ArgumentNullException(nameof(sample));
        this.receipt = receipt ?? throw new ArgumentNullException(nameof(receipt));
        this.afterChunk = afterChunk;
        this.publisher = publisher;
    }

    internal void Poll(long now)
    {
        if (disposed || receipt.Ended100ns != 0) return;
        if (pending != null)
        {
            if (!pending.IsCompleted) return;
            var result = pending.Result;
            pending = null;
            var output = result.Output;
            bool? match = output?.Present == true ? sample.SameBytes(output) : (bool?)null;
            bool missing = match.HasValue && publisher != IntPtr.Zero && !output.AnnouncedBy(publisher);
            string gap = missing ? (match.Value ? "UnpublishedMatch" : "UnpublishedDifference") :
                output == null ? "Unreadable" : "Absent";
            receipt.FileSample(result.From, result.To, missing ? null : match, output?.SameRevision(previous) == true, gap);
            previous = missing ? null : output;
            next = result.To + 290 * ReplayEvidenceReceipt.Ms;
        }
        if (now < next || receipt.FileReads >= ReplayEvidenceReceipt.MaxFileReads ||
            now - receipt.Started100ns >= ReplayEvidenceReceipt.Horizon - 75 * ReplayEvidenceReceipt.Ms) return;
        // A cancelled reader can still be releasing an OS handle; never queue
        // a backlog of 4 MiB hashes behind it.
        if (!reader.Wait(0)) return;
        var token = cancellation.Token;
        receipt.BeginFileRead();
        try
        {
            pending = Task.Run(() =>
            {
                var result = new Sample { From = VisionFrameInfo.Now100ns() };
                try { result.Output = sample.Observe(token, afterChunk); }
                catch (Exception) { /* Unavailable to this reader. */ }
                finally
                {
                    result.To = VisionFrameInfo.Now100ns();
                    reader.Release();
                }
                return result;
            });
        }
        catch
        {
            reader.Release();
            throw;
        }
    }

    internal ReplayOutput End(long now)
    {
        Poll(now);
        if (pending != null) receipt.FileGap("ReadPendingAtDeadline", now);
        else if (receipt.FileReads == 0) receipt.FileGap("NoReadAvailable", now);
        var observed = previous;
        Dispose();
        return observed;
    }

    public void Dispose()
    {
        if (disposed) return;
        disposed = true;
        cancellation.Cancel();
        cancellation.Dispose();
        pending = null;
        previous = null;
    }
}

// Opt-in observation only. The caller owns consent, binding and the single
// dispatch. The fixture journal is unavailable here.
internal sealed class ReplayEvidence : IDisposable
{
    readonly ReplayFileReadback file;
    ReplayCheckpoint screen;
    internal ReplayEvidenceReceipt Receipt { get; }
    internal ReplayOutput StableOutput { get; private set; }

    internal ReplayEvidence(string root, VisionWindowSource source, ReplayView expected, ReplayOutput sample, Guid attemptId,
        bool requirePublication = false)
    {
        if (expected == null) throw new ArgumentNullException(nameof(expected));
        if (requirePublication && (sample == null || source == null || source.Window == IntPtr.Zero))
            throw new ArgumentException();
        Receipt = new ReplayEvidenceReceipt(attemptId, VisionFrameInfo.Now100ns(), VisionFrameInfo.Now100ns, sample != null);
        if (sample != null)
            file = new ReplayFileReadback(sample, Receipt, null, requirePublication ? source.Window : IntPtr.Zero);
        try { screen = ReplayCheckpoint.ForExportResult(root, source, expected, Receipt); }
        catch (Exception) { Receipt.ScreenGap("CaptureUnavailable", VisionFrameInfo.Now100ns()); }
    }

    internal bool Step()
    {
        if (Receipt.Ended100ns != 0) return true;
        long now = VisionFrameInfo.Now100ns();
        if (screen != null)
        {
            try { screen.Step(); }
            catch (Exception)
            {
                Receipt.ScreenGap("CaptureUnavailable", now);
                screen.Dispose();
                screen = null;
            }
        }
        now = VisionFrameInfo.Now100ns();
        if (now - Receipt.Started100ns >= ReplayEvidenceReceipt.Horizon)
        {
            var observed = file?.End(now);
            Receipt.Finish(VisionFrameInfo.Now100ns(), false);
            // A stable mismatch can still be a valid price update. Carry only
            // this revision into a separate comparison, never a playback verdict.
            if (Receipt.File is ReplayWitnessState.Confirmed or ReplayWitnessState.Mismatch)
                StableOutput = observed;
            Release();
            return true;
        }
        file?.Poll(now);
        Receipt.Expire(now);
        return false;
    }

    void Release()
    {
        file?.Dispose();
        screen?.Dispose();
        screen = null;
    }

    internal void Cancel()
    {
        if (Receipt.Ended100ns != 0) return;
        Receipt.Finish(VisionFrameInfo.Now100ns(), true);
        Release();
    }

    public void Dispose() => Cancel();
}
