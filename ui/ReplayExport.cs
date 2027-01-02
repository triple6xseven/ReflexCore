using ReflexCore.Vision;
using System;
using System.Diagnostics;
using System.Threading;
using System.Threading.Tasks;
using Mouse = ReflexCore.Studio.ReplayTarget.Mouse;

namespace ReflexCore.Studio;

// The transferable part has no handle, file path, gesture, image, permission
// or positive reward. Only a fresh, complete demonstration can create it.
internal sealed class ReplayExportLesson
{
    internal const string Id = "export.report042@1";
    internal const string Action = "Export", Before = "Report 042 ready", After = "Exported 042";
    // Link later checks to the exact teaching attempt, without its app
    // signature or pointer trace. The origin is a closed display label.
    internal readonly Guid DemonstrationId;
    internal readonly string Origin;
    ReplayExportLesson(Guid id, string origin) { DemonstrationId = id; Origin = origin; }

    internal static ReplayExportLesson From(Guid id, string fixture, ReplayExportObservation seen, ReplayTake recorded)
    {
        if (id == Guid.Empty || seen?.Fresh != true || !seen.MatchesDemonstration(recorded)) return null;
        string origin = fixture switch
        {
            ReplayExportBinding.FormsDigest => "WinForms",
            ReplayExportBinding.WpfDigest => "WPF",
            _ => null
        };
        if (origin == null) return null;
        recorded.Validate();
        return new ReplayExportLesson(id, origin);
    }
}

// One independently learned goal and one single-use proposal per selected
// fixture. The second fixture must supply its own result and starting view.
internal sealed class ReplayExportGoal
{
    internal readonly ReplayExportLesson Lesson;
    internal readonly ReplayExportObservation Anchor;
    internal readonly ReplayView Result;
    internal readonly ReplayOutput Sample;

    internal ReplayExportGoal(ReplayExportLesson lesson, ReplayExportObservation anchor, ReplayView result, ReplayOutput sample)
    { Lesson = lesson; Anchor = anchor; Result = result; Sample = sample; }
}

internal sealed class ReplayExportProposal
{
    readonly ReplayExportGoal goal;
    internal readonly ReplayExportObservation Button;
    internal readonly ReplayView Start;
    internal ReplayExportProposal(ReplayExportGoal goal, ReplayExportObservation button, ReplayView start)
    { this.goal = goal; Button = button; Start = start; }

    // Exploring an unbound target is read-only. Re-teaching the same
    // action or replacing its local reference invalidates a prior preview.
    internal bool BelongsTo(ReplayExportLesson lesson, ReplayExportGoal current) =>
        lesson != null && goal != null && ReferenceEquals(goal, current) && ReferenceEquals(goal.Lesson, lesson);
}

internal enum ExportMode { Teach = 5, Result, Preview, Send }

// Keep just the last terminal record, never the active target, a file,
// a screenshot or the permission to replay. The lab attaches measured
// binary hashes and independent app-side acceptance to this attempt ID.
internal sealed class ReplayExportRecord
{
    public Guid AttemptId { get; }
    public string Build { get; }
    public string Fixture { get; }
    public string Skill => ReplayExportLesson.Id;
    public Guid DemonstrationId { get; }
    public string DemonstratedIn { get; }
    public string Binding => ReplayExportAttempt.BindingVersion;
    public int Generation { get; }
    public ExportMode Mode { get; }
    public string LastIntent { get; }
    public long Started100ns { get; }
    public long Ended100ns { get; }
    public long Sent100ns { get; }
    public bool Attempted { get; }
    public string Reason { get; }
    public bool Interrupted => Reason == "Cancelled";
    public ReplayEvidenceReceipt Evidence { get; }

    internal ReplayExportRecord(ReplayExportAttempt attempt)
    {
        if (attempt.Finished == 0) throw new InvalidOperationException();
        AttemptId = attempt.Id;
        DemonstrationId = attempt.Lesson?.DemonstrationId ?? Guid.Empty;
        DemonstratedIn = attempt.Lesson?.Origin;
        Build = attempt.Build;
        Fixture = attempt.FixtureDigest;
        Generation = attempt.Generation;
        Mode = attempt.Mode;
        LastIntent = attempt.Intent;
        Started100ns = attempt.Began;
        Ended100ns = attempt.Finished;
        Sent100ns = attempt.SentAt;
        Attempted = attempt.Attempted;
        Reason = attempt.Reason;
        Evidence = attempt.Receipt;
    }
}

// Held only for the current attempt in the open Replay panel. The separate
// lab assessor binds the immutable evidence to the fixture's trial journal.
internal sealed class ReplayExportAttempt : IDisposable
{
    internal const string BindingVersion = "owned.export.uia.v2";
    internal readonly Guid Id = Guid.NewGuid();
    internal readonly string Build = typeof(ReplayExportAttempt).Module.ModuleVersionId.ToString("N");
    internal readonly string FixtureDigest;
    internal readonly int Generation;
    internal readonly ExportMode Mode;
    internal readonly long Began = VisionFrameInfo.Now100ns();
    internal long Finished { get; private set; }
    internal long SentAt { get; private set; }
    internal bool Attempted { get; private set; }
    internal bool Sent => SentAt != 0;
    internal ReplayEvidenceReceipt Receipt => evidence?.Receipt;
    internal string Intent { get; private set; } = "Wait";
    internal string Status { get; private set; } = "Checking the window…";
    internal string Reason { get; private set; }
    internal ReplayExportLesson Demonstrated { get; private set; }
    internal ReplayExportLesson Lesson => Demonstrated ?? lesson;
    internal ReplayExportGoal Learned { get; private set; }
    internal ReplayExportProposal Located { get; private set; }

    readonly ReplayTarget target;
    readonly string root;
    readonly CancellationTokenSource stop = new();
    readonly ReplayExportProposal preview;
    readonly ReplayExportGoal goal;
    readonly ReplayOutput sample;
    readonly ReplayExportLesson lesson;
    ReplayCheckpoint baseline;
    ReplayEvidence evidence;
    ReplayExportObservation anchor, pressed;
    Task<ReplayExportObservation> observing;
    Task<bool> validFile;
    Task<bool> preflight;
    uint inputMark;
    ReplayTake recording;
    int seenAt;
    int lastProgress;
    bool closed;

    internal ReplayExportAttempt(string root, ReplayTarget target, ExportMode mode, int generation,
        ReplayExportLesson lesson, ReplayExportGoal goal, ReplayExportProposal preview, ReplayOutput sample)
    {
        this.root = root;
        this.target = target;
        Mode = mode;
        Generation = generation;
        this.lesson = lesson;
        this.goal = goal;
        this.preview = preview;
        this.sample = sample;
        FixtureDigest = ReplayExportBinding.Digest(target.Name);
    }

    bool End(string reason, string status)
    {
        Reason = reason;
        Status = status;
        Finished = VisionFrameInfo.Now100ns();
        return true;
    }

    bool Reject(string why) => End("Refused", "Refused  ·  " + why);

    bool Observe(int now)
    {
        Intent = "Reobserve";
        observing = ReplayExportBinding.Observe(target.Source, Generation, stop.Token, Mode == ExportMode.Result);
        seenAt = now;
        return false;
    }

    internal bool Step(int now)
    {
        if (closed || Finished != 0) return true;
        if (!target.Foreground || !target.Measure(true) || Mouse.StopKey || Mouse.Modified)
            return Cancel("Focus, input or geometry changed.");
        if (evidence != null)
        {
            if (!evidence.Step())
            {
                Intent = "Reobserve + AlternateCheck";
                if (now - lastProgress >= 250)
                {
                    Status = Receipt.Progress();
                    lastProgress = now;
                }
                return false;
            }
            return End(Receipt.StopReason, Channels + (Receipt.SampledOverlap ?
                "  ·  Screen matched between reads of the file published by this test window." :
                Receipt.PublicationMissing ? "  ·  This window did not confirm the file revision. No joint result." :
                "  ·  Joint result not established."));
        }
        if (now >= (Mode == ExportMode.Teach ? 30000 : 9000)) return Reject("The observation expired.");
        if (FixtureDigest == null || Generation <= 0) return Reject("Choose an owned Replay fixture.");
        if (Mode == ExportMode.Result && (lesson == null || sample == null ||
            !sample.MatchesDigest(ReplayExportBinding.ReportDigest))) return Reject("Select a correct local report sample.");
        if (Mode == ExportMode.Send && (preview?.BelongsTo(lesson, goal) != true || Attempted))
            return Reject("Teach the action, bind a result and preview this window first.");

        if (preflight != null)
        {
            if (ControlWindow.InputMark() != inputMark) return Cancel("Input changed before export.");
            if (!anchor.Fresh || !baseline.IsCurrent) return Reject("Preflight expired. Preview again.");
            if (!preflight.IsCompleted) return false;
            if (!preflight.GetAwaiter().GetResult()) return Reject("Output is occupied or unavailable.");
            return Dispatch(anchor);
        }

        if (recording != null && pressed != null)
            return now - seenAt > 1500 ? Reject("Release the button promptly.") : false;

        if (baseline == null && anchor == null)
        {
            if (observing == null) return Observe(now);
            if (!observing.IsCompleted) return false;
            anchor = observing.GetAwaiter().GetResult();
            observing = null;
            if (anchor.State != ReplayExportState.Ready)
                return End(anchor.State.ToString(), anchor.State + "  ·  " + anchor.Reason);
            if (!anchor.Fresh) return Reject("The control observation expired.");
            if (Mode == ExportMode.Send && (!preview.Button.SameTarget(anchor) || !goal.Anchor.SameTarget(anchor)))
                return Reject("Target changed. Preview the current layout again.");
            if (Mode == ExportMode.Result) validFile = Task.Run(() => sample.CurrentSample());
            baseline = ReplayCheckpoint.ForExportBaseline(root, target.Source, default);
            Status = "Checking three fresh frames of report 042…";
            return false;
        }
        if (recording != null && observing == null)
            return now - seenAt < 100 ? false : Observe(now);

        if (observing == null)
        {
            if (!baseline.Step()) return false;
            if (!baseline.Matched) return Reject("No stable view of the selected report.");
            if (validFile != null)
            {
                if (!validFile.IsCompleted) return false;
                if (!validFile.GetAwaiter().GetResult())
                    return Reject(Mode == ExportMode.Result ? "The sample changed." : "Output is occupied or unavailable.");
            }
            return Observe(now);
        }
        if (!observing.IsCompleted) return false;
        var fresh = observing.GetAwaiter().GetResult();
        observing = null;
        if (fresh.State != ReplayExportState.Ready)
            return End(fresh.State.ToString(), fresh.State + "  ·  " + fresh.Reason);
        if (!anchor.SameTarget(fresh)) return Reject("The selected control changed.");
        anchor = fresh;
        if (recording != null) return false;
        if (!baseline.IsCurrent) return Reject("The last frame is no longer current.");

        switch (Mode)
        {
            case ExportMode.Teach:
                recording = new ReplayTake { App = target.App, Width = target.Width, Height = target.Height };
                baseline.Dispose();
                baseline = null;
                Status = "Ready  ·  Click Export once in report 042 now. Esc cancels.";
                return false;
            case ExportMode.Result:
                Learned = new ReplayExportGoal(lesson, fresh, baseline.View, sample);
                return End("Ready", "Ready  ·  Result bound. Reset this fixture, then preview Export.");
            case ExportMode.Preview:
                if (goal != null && (goal.Lesson != lesson || !goal.Anchor.SameTarget(fresh) || !goal.Result.DistinctFrom(baseline.View)))
                    return Reject("Remember the result in this layout first.");
                Located = new ReplayExportProposal(goal, fresh, baseline.View);
                string direction = fresh.X < fresh.Width / 2 ? "left" : "right";
                return End("Ready", $"Ready  ·  Export report 042  ·  {direction} side ({fresh.X}, {fresh.Y}). No input sent.");
            case ExportMode.Send:
                if (!preview.Button.SameTarget(fresh) || !goal.Anchor.SameTarget(fresh) ||
                    !preview.Start.Matches(baseline.View) || !goal.Result.DistinctFrom(baseline.View))
                    return Reject("The preview or starting view changed.");
                // The path check may encounter a busy filesystem. Keep the
                // dispatcher available for Stop, even during the final check.
                inputMark = ControlWindow.InputMark();
                preflight = Task.Run(() => goal.Sample.IsAbsent(), stop.Token);
                return false;
            default: return Reject("Unknown operation.");
        }
    }

    internal bool Demonstrate(int buttons, int now)
    {
        if (closed || Finished != 0 || Mode != ExportMode.Teach) return true;
        if (buttons == 0 && pressed == null) return false;
        if (recording == null || Mouse.StopKey || Mouse.Modified || !target.Foreground)
            return Reject("Wait until Ready, then demonstrate one click.");
        if (buttons == 1 && pressed == null && anchor.Fresh)
        {
            var down = target.Sample(ReplayOp.Press, 0, 0);
            if (down == null || !anchor.Button.Contains(down.X, down.Y) || down.Surface != anchor.Surface)
                return Reject("The click did not start on Export.");
            pressed = anchor;
            recording.Steps.Add(down);
            seenAt = now;
            return false;
        }
        if ((buttons != 0 && buttons != 2) || pressed == null || now < seenAt || now - seenAt > 1500)
            return Reject("Use one plain left click on Export.");
        if (buttons == 0)
        {
            var move = target.Sample(ReplayOp.Move, now - seenAt, 0);
            if (move == null || move.Surface != pressed.Surface || !pressed.Button.Contains(move.X, move.Y) ||
                recording.Steps.Count >= ReplayTake.Limit - 1) return Reject("Keep the click inside Export.");
            recording.Steps.Add(move);
            return false;
        }
        var up = target.Sample(ReplayOp.Release, now - seenAt, 0);
        if (up == null) return Reject("The selected window changed.");
        recording.Steps.Add(up);
        Demonstrated = ReplayExportLesson.From(Id, FixtureDigest, pressed, recording);
        return Demonstrated == null ? Reject("Could not qualify this click.") :
            End("Demonstrated", "Export learned  ·  Bind the correct result separately in each test window.");
    }

    bool Dispatch(ReplayExportObservation fresh)
    {
        // Never retry after entering the transport. Every other transition
        // after this call is read-only, including cancellation and failure.
        if (Attempted || stop.IsCancellationRequested || ControlWindow.InputMark() != inputMark ||
            !baseline.IsCurrent || !ControlWindow.Current(target.Source) || !fresh.Fresh ||
            Mouse.AnyButton || Mouse.Modified || Mouse.StopKey)
            return Reject("The preview expired or the output is occupied.");
        Attempted = true;
        Intent = "ExportOnce";
        if (!target.ExportOnce(fresh, inputMark))
            return End("UncertainDelivery", "Delivery not established. Check the fixture. No retry.");
        SentAt = VisionFrameInfo.Now100ns();
        baseline.Dispose();
        baseline = null;
        evidence = new ReplayEvidence(root, target.Source, goal.Result, goal.Sample, Id, requirePublication: true);
        Status = "Sent once. Checking the screen and file for 5.5 seconds…";
        return false;
    }

    string Channels => $"Screen {Receipt.Screen}  ·  File {Receipt.File}";

    internal bool Cancel(string reason)
    {
        if (Finished != 0) return true;
        evidence?.Cancel();
        return End("Cancelled", (Sent ? "Sent once. Result not established. " : "") + reason);
    }

    public void Dispose()
    {
        if (closed) return;
        closed = true;
        Cancel("Stopped.");
        stop.Cancel();
        stop.Dispose();
        baseline?.Dispose();
        evidence?.Dispose();
        observing = null;
        recording = null;
    }
}
