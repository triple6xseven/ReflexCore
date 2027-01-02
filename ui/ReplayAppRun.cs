using ReflexCore.Vision;
using System;
using System.Diagnostics;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using NumberPair = ReflexCore.Studio.ReplayAppSurface.SearchInput.NumberPair;

namespace ReflexCore.Studio;

// A transferable lesson is a desired UI state. Only this one-use, short-lived
// preview can refer to an actual control, in one chosen window.
internal sealed class ReplayAppPreview
{
    readonly Stopwatch age = Stopwatch.StartNew();
    internal Stopwatch Age => age;
    internal readonly ReplayAppLesson Lesson;
    internal readonly ReplayAppPlan Plan;
    internal readonly VisionWindowSource Source;
    internal readonly ReplayAppSurface[] State;
    internal readonly ReplayAppPosition Position, Restore;
    internal readonly ReplayAppSurface.Document Document;
    internal readonly ReplayAppPreview Alongside;
    internal readonly ReplayCalculation Calculation;
    internal readonly NumberPair Example;
    internal readonly ReplayAppSurface.NumberSites NumberWindows;
    internal readonly ReplayAppSurface.PaintScale Paint;
    internal readonly int Profile;
    internal readonly bool Suggested;

    internal ReplayAppPreview(VisionWindowSource source, ReplayAppSurface.Document document,
        ReplayAppPreview alongside = null)
    { Source = source; Document = document; Alongside = alongside; }

    internal ReplayAppPreview(VisionWindowSource source, ReplayCalculation rule, ReplayAppSurface.NumberSites sites = null)
    { Source = source; Calculation = rule; NumberWindows = sites; }

    internal ReplayAppPreview(VisionWindowSource source, NumberPair example)
    { Source = source; Example = example; NumberWindows = example.Sites; }

    internal ReplayAppPreview(VisionWindowSource source, ReplayAppSurface.PaintScale scale)
    { Source = source; Paint = scale; }

    internal string PlacementHint
    {
        get
        {
            if (Alongside == null || !Alongside.Position.TryGoal(Alongside.Lesson.Horizontal.Value,
                Alongside.Lesson.Vertical.Value, out var goal)) return "";
            var request = Document.Plan.Request;
            string input = request.From == ReplayTextRequest.Input.Selection ? "the source window" : request.SourceName;
            return $"Show + move selects first, then moves this window {Alongside.Position.Side(goal)} {input}. Both sizes stay the same.";
        }
    }

    internal ReplayAppPreview(ReplayAppLesson lesson, VisionWindowSource source, ReplayAppPosition position,
                              ReplayAppPosition restore = null)
    {
        Lesson = lesson;
        Source = source;
        Position = position;
        Restore = restore;
    }

    internal ReplayAppPreview(ReplayAppPlan plan, VisionWindowSource source, ReplayAppSurface[] state,
        int profile, bool suggested, Stopwatch originalDeadline = null)
    {
        if (originalDeadline != null) age = originalDeadline;
        Lesson = plan.Lesson;
        Plan = plan;
        Source = source;
        State = state;
        Profile = profile;
        Suggested = suggested;
    }

    internal bool Fits(ReplayAppLesson lesson, VisionWindowSource source) =>
        (Document != null || Calculation != null || Example != null || Paint != null || ReferenceEquals(lesson, Lesson)) &&
        (NumberWindows == null || ReplayTarget.WindowPresent(NumberWindows.Input.Window)) &&
        Source.SameWindow(source) && age.ElapsedMilliseconds < 60000;

    internal bool CanPlace(ReplayAppLesson lesson, VisionWindowSource source) => Alongside != null &&
        lesson?.Revision == Alongside.Lesson.Revision && lesson.SameGoal(Alongside.Lesson) &&
        Alongside.Fits(Alongside.Lesson, source);

    internal ReplayAppSurface.RepeatSearch NextDocument(VisionWindowSource source) =>
        Fits(null, source) ? Document?.Repeat(age)?.NextDocument(source) : null;

    internal ReplayAppSurface.RepeatSearch Correction() => Document?.Correctable != null ? Document.Repeat(age) : null;

    internal ReplayAppSurface.RepeatSearch RetryInput(ReplayAppSurface.SearchSite input) =>
        Document?.Repeat(age)?.CorrectInput(Source, input);

    internal bool Current(ReplayAppMemory memory)
    {
        if (Example != null || Calculation != null || Paint != null) return false; // Not an app action.
        if (Document != null) return Document.Plan.Current(memory);
        if (!memory.Contains(Lesson) || Plan?.Route != null && !memory.Contains(Plan.Route)) return false;
        if (Plan?.FollowUp == null) return true;
        // A new manual vote can invalidate the sequence without changing
        // either lesson's revision. Recheck before each dispatch.
        var next = memory.FollowUp(Lesson, Profile, out int intermediate);
        return next != null && next.Revision == Plan.FollowUp.Revision &&
            next.SameGoal(Plan.FollowUp) && intermediate == Plan.IntermediateProfile;
    }

    internal bool MatchesView(ReplayAppSurface step, ReplayAppSurface[] current)
    {
        // The stored profile deliberately groups all interior scroll positions.
        // During a sequence keep the exact live view that was reviewed.
        bool continuing = Plan.FilterPair && step != Plan.Start;
        if (Plan.FollowUp != null && step == Plan.Second)
        {
            if (ReplayAppSurface.Profile(current) != Plan.IntermediateProfile) return false;
        }
        else if (!continuing && ReplayAppSurface.Profile(current) != Profile) return false;
        return (!Plan.FilterPair && !Plan.ResumedPair) ||
            ReplayAppSurface.SameView(State, current, continuing ? Plan.First : null);
    }
}

internal enum ReplayAppMode { Teach, TeachPair, Position, Preview, Suggest, Apply, TeachTabEdge, Extend, TeachAnswer, ReadCalculation, ReadScale, PreviewScale, ReadNumbers, CheckScale }

// Only a single demonstrated or verified first action can start a pair.
// The second gesture needs a new opt-in. The first is never dispatched again.
internal sealed class ReplayAppStart
{
    readonly Stopwatch age = Stopwatch.StartNew();
    readonly VisionWindowSource window;
    internal readonly ReplayAppLesson Lesson;
    internal readonly ReplayAppSurface[] Before, After;
    internal readonly ReplayAppSurface Changed;

    internal ReplayAppStart(ReplayAppLesson lesson, VisionWindowSource source, ReplayAppSurface[] before,
        ReplayAppSurface[] after, ReplayAppSurface changed)
    { Lesson = lesson; window = source; Before = before; After = after; Changed = changed; }

    internal bool Matches(ReplayAppLesson lesson, VisionWindowSource source) =>
        ReferenceEquals(lesson, Lesson) && window.SameWindow(source);
    internal bool Fits(ReplayAppLesson lesson, VisionWindowSource source) =>
        Matches(lesson, source) && age.ElapsedMilliseconds < 60000;
}

// The provider can still expose the pre-gesture value for several reads.
// Only that exact value can wait. Once a change is seen, require the next
// observation to confirm it. This object cannot dispatch or repeat input.
internal sealed class ReplayChange
{
    internal enum Result { Initial, Waiting, Checking, Confirmed, Unchanged, Conflict }
    internal Result State { get; private set; }
    internal int Delay { get; private set; } = 200;
    int since = -1;

    internal Result Observe(int now, bool previous)
    {
        if (State is Result.Confirmed or Result.Conflict or Result.Unchanged) return State;
        if (since < 0) since = now;
        int elapsed = now - since;
        if (elapsed < 0) return State = Result.Conflict;
        if (State == Result.Checking)
            return State = previous ? Result.Conflict : Result.Confirmed;
        if (elapsed >= 2600) return State = Result.Unchanged;
        if (!previous) { Delay = 200; return State = Result.Checking; }
        Delay = elapsed < 400 ? 200 : 400;
        return State = Result.Waiting;
    }
}

internal sealed class ReplayAppRun : IDisposable
{
    internal readonly ReplayAppMode Mode;
    internal ReplayAppLesson Lesson { get; private set; }
    readonly ReplayAppLesson[] examples;
    readonly ReplayAppMemory memory;
    internal readonly VisionWindowSource Source;
    internal ReplayAppPreview Preview { get; private set; }
    internal ReplayAppStart UnchangedStart { get; private set; }
    internal bool Passive => Mode is ReplayAppMode.Preview or ReplayAppMode.Position or ReplayAppMode.Suggest
        or ReplayAppMode.ReadCalculation or ReplayAppMode.ReadScale or ReplayAppMode.PreviewScale or ReplayAppMode.ReadNumbers
        or ReplayAppMode.CheckScale;
    readonly ReplayAppSurface.PaintScale.Session paint;
    internal bool Resizing => paint != null;
    internal ReplayAppSurface.SizeSource VerifiedSizeSource => paint?.VerifiedSource;
    internal ReplayAppSurface.SizeSource RetrySize { get; private set; }
    internal bool PaintDialog(IntPtr front) => paint?.Applying == true && Attempted && !sent &&
        ReplayAppSurface.PaintScale.Owned(Source, front);
    internal bool Teaching => Mode is ReplayAppMode.Teach or ReplayAppMode.TeachPair or ReplayAppMode.TeachTabEdge
        or ReplayAppMode.Extend or ReplayAppMode.TeachAnswer;
    readonly ReplayAppStart prior;
    ReplayAppSurface[] after;
    bool ByTabPosition => Mode == ReplayAppMode.TeachTabEdge ||
        (Mode is ReplayAppMode.Preview or ReplayAppMode.Apply && Lesson?.IsTabEdge == true);
    internal VisionWindowSource TabContent => Mode == ReplayAppMode.TeachTabEdge ? before?.FirstOrDefault()?.TabContent : null;
    internal bool CoversControl(System.Windows.Rect popup) =>
        (after ?? pageReading ?? before ?? permission?.State)?.Any(control => control.UnderNotice(popup)) == true;
    internal ReplayAppPart FirstExample { get; private set; }
    internal bool PairStarted => permission?.Plan?.TwoSteps == true && permission.Plan.NeedFirst && Attempted;
    internal bool Composed => permission?.Plan?.Route != null;
    internal bool OnlyOpened => Composed && pageAlreadySet;
    internal bool Navigation => Learned ? FirstExample?.Action == ReplayAppAction.SettingsTab || ByTabPosition :
        Lesson?.IsNavigation == true;
    internal string PageFailure { get; private set; }
    bool pageAlreadySet;
    internal bool PlacingResult { get; private set; }
    bool Placement => PlacingResult || Mode == ReplayAppMode.Position ||
        (Mode is ReplayAppMode.Preview or ReplayAppMode.Apply && Lesson?.Action == ReplayAppAction.Position);
    internal readonly VisionWindowSource KeepClear;
    internal bool MayMove => Placement && Attempted;
    internal bool Restoring => permission?.Restore != null;
    internal bool Suggested => permission?.Suggested == true;
    internal ReplayAppLesson FollowUp => permission?.Plan?.FollowUp;
    internal bool RemainingOnly => permission?.Plan?.RemainingOnly == true;
    internal string VerifiedGoal => permission?.Plan?.Goal ?? Lesson.Description;
    internal string PairResult => Composed ? "Opened Settings using the separate lesson." :
        permission.Plan.DirectOption ? "Used the visible option. No tab change needed." :
        !permission.Plan.NeedFirst ? "Step 1 already set. Step 2 verified." :
        (permission.Plan.Reveal ? pageAlreadySet : !permission.Plan.NeedSecond) ?
            "Step 1 verified. Step 2 already set." : "Both steps checked in order.";
    readonly bool recheckingSuggestion;
    // The option was hidden in the approved view. This is not a vote for
    // that option in other windows that happen to have a Settings tab.
    internal int Profile => Navigation || Composed ? 0 : Teaching ? ReplayAppSurface.Profile(initialPair ?? before) : permission?.Profile ?? 0;
    internal ReplayAppPosition Position { get; private set; }
    internal ReplayAppAction Action => Placement ? ReplayAppAction.Position : observed.Action;
    internal bool Desired { get; private set; }
    internal bool Learned { get; private set; }
    internal bool Verified { get; private set; }
    internal string Status { get; private set; }
    internal bool Attempted => Volatile.Read(ref attempted) != 0;
    ReplayAppPlan.ResultCheck settledPage;
    internal ReplayAppPlan.ResultCheck UnconfirmedOptions => Attempted && !Verified ?
        settledPage ?? ReplayAppPlan.ResultCheck.For(permission, observed) : null;
    internal ReplayAppSurface.PaintScale.ResultCheck UnconfirmedCanvas =>
        Attempted && !Verified && permission?.Paint != null ? new(permission.Paint) : paint?.PendingCheck;
    readonly ReplayAppPlan.ResultCheck recheck;
    readonly ReplayTextPlan textPlan;
    readonly ReplayAppSurface.RepeatSearch repeat;
    internal ReplayAppSurface.RepeatSearch NextSearch { get; private set; }
    ReplayAppSurface.Document firstDocument, beforeSelection;
    ReplayChange selectionChange;
    ReplayStep selectionEnd;
    internal bool ReadingDocument => textPlan != null;
    internal ReplayTextPlan DocumentPlan => textPlan;
    internal ReplayField TaughtField { get; private set; }
    internal ReplayLinkRule TaughtRules { get; private set; }
    readonly ReplayAppPreview answerExample;
    internal ReplayAnswer TaughtAnswer { get; private set; }
    internal bool CorrectingMatch => Mode == ReplayAppMode.Teach && repeat?.Correctable != null;
    internal bool TaughtCode => Learned && CorrectingMatch && firstDocument.TeachingCode;
    internal ReplayAppSurface.RepeatSearch RecheckLesson(ReplayMatchChoice saved) =>
        Learned && (answerExample != null || CorrectingMatch) ? firstDocument.RecheckLesson(saved, repeat?.SizeCanvas) : null;
    internal ReplayAppSurface.RepeatSearch FollowLink(ReplayMatchChoice saved) =>
        Learned && textPlan.Request.TeachLink ? firstDocument.Follow(Source, saved) : null;

    static int providerBusy;
    internal static bool DispatchPending => Volatile.Read(ref providerBusy) == 2;
    readonly string folder;
    readonly CancellationTokenSource cancel = new();
    readonly ReplayAppPreview permission;
    readonly ReplayAppPreview alongside;
    readonly ReplayAppLesson positionLesson;
    ReplayAppPosition firstPair;
    ReplayAppSurface.SearchInput.CalculationExample firstCalculation;
    readonly VisionWindowSource numberSource;
    readonly ReplayAppPreview previousExample;
    NumberPair firstNumbers;
    sealed class Reading
    {
        internal ReplayAppSurface[] Controls;
        internal ReplayAppPosition Placement;
        internal ReplayAppSurface.Document Document;
        internal ReplayAppSurface.SearchInput.CalculationExample Calculation;
        internal NumberPair Numbers;
        internal bool PaintDone;
        internal bool WrongControl;
    }
    Task<Reading> work;
    internal Task InFlight => Mode == ReplayAppMode.Apply && !sent && work?.IsCompleted == false ? work : null;
    ReplayAppSurface[] before, initialPair;
    ReplayAppSurface[] pageReading;
    int pageSeenAt, initialReads;
    ReplayAppSurface observed, partner;
    ReplayStep down;
    int began, lastGesture = -1, nextRead, confirmedAt = -1, attempted, progressAt;
    int scaleReadyAt = -1;
    const string PaintExpired = "Paint lesson expired. Nothing saved. Check the canvas or click Read scale again if the dialog is still open.";
    double bestScroll;
    bool started, sent;
    uint mark;

    internal ReplayAppRun(ReplayAppMode mode, VisionWindowSource source,
                          ReplayAppLesson lesson, ReplayAppPreview preview, string folder,
                          ReplayAppLesson[] examples, ReplayAppMemory memory, bool recheckingSuggestion, ReplayAppStart start,
                          ReplayAppPlan.ResultCheck recheck = null, ReplayTextPlan text = null,
                          ReplayAppSurface.RepeatSearch repeat = null, VisionWindowSource keepClear = null,
                          bool showBeside = false, ReplayCalculation scale = null, VisionWindowSource inputWindow = null,
                          ReplayAppSurface.SizeSource sizeSource = null, ReplayAppSurface.PaintScale.ResultCheck canvasCheck = null)
    {
        Mode = mode;
        Source = source;
        Lesson = lesson;
        this.examples = examples;
        this.memory = memory;
        this.recheckingSuggestion = recheckingSuggestion;
        this.recheck = mode == ReplayAppMode.Preview ? recheck : null;
        prior = mode is ReplayAppMode.Extend or ReplayAppMode.Preview ? start : null;
        permission = mode == ReplayAppMode.Apply ? preview : null;
        if (mode == ReplayAppMode.ReadNumbers)
        {
            previousExample = inputWindow == null ? preview : null;
            numberSource = inputWindow ?? previousExample.Example.Window;
        }
        if (mode == ReplayAppMode.CheckScale)
            paint = new ReplayAppSurface.PaintScale.Session(canvasCheck);
        else if (mode is ReplayAppMode.ReadScale or ReplayAppMode.PreviewScale || permission?.Paint != null)
            paint = new ReplayAppSurface.PaintScale.Session(scale, permission?.Paint, sizeSource, folder);
        if (Placement && !Restoring)
            KeepClear = mode == ReplayAppMode.Preview ? keepClear : permission?.Position?.Neighbor;
        if (mode == ReplayAppMode.TeachAnswer)
        {
            if (preview?.Document?.CanTeachAnswer != true) throw new ArgumentException("Expected a result preview.");
            answerExample = preview;
        }
        textPlan = (permission ?? answerExample)?.Document?.Plan ?? text;
        if (mode is ReplayAppMode.Preview or ReplayAppMode.Apply && textPlan?.Request.Source != null)
            positionLesson = memory?.Entries.FirstOrDefault(e => e.Action == ReplayAppAction.Position);
        if (showBeside)
        {
            alongside = permission?.Alongside;
            if (permission?.Document?.CanShow != true || alongside?.Position?.Neighbor == null ||
                !alongside.Source.SameWindow(Source) || !alongside.Position.Neighbor.SameWindow(textPlan.Request.Source))
                throw new ArgumentException("Expected a selection and placement preview.");
            KeepClear = alongside.Position.Neighbor;
        }
        this.repeat = mode is ReplayAppMode.Preview or ReplayAppMode.Teach ? repeat : null;
        this.folder = folder;
        Status = Resizing ? "Checking the Paint canvas…" :
            Mode == ReplayAppMode.ReadNumbers ? "Checking the selected input and answer…" :
            Mode == ReplayAppMode.ReadCalculation ? "Checking the expression against the Calculator result…" :
            ReadingDocument ? textPlan.Request.Source == null ? "Checking the text in the selected editor…" :
            "Checking the source and searching the chosen editor…" :
            this.recheck != null ? "Checking current settings. No input will be sent." :
            KeepClear != null ? "Checking the size and position of both windows…" :
            mode == ReplayAppMode.Position ? "Checking the window position…" :
            Teaching ? "Reading the starting state. Wait for Ready." :
            mode == ReplayAppMode.Suggest ? "Checking which learned actions fit this window…" :
            mode == ReplayAppMode.Preview ? "Looking for the same action…" : "Checking the selected control…";
    }

    bool End(string message) { Status = message; return true; }

    static bool NewSetting(ReplayAppSurface c, ReplayAppSurface[] start, ReplayAppSurface[] page) =>
        c.OnSettingsPage && c.Enabled && !start.Any(s => s.Action == c.Action) &&
        page.Count(s => s.Action == c.Action) == 1;

    static bool CanContinue(ReplayAppAction action, ReplayAppSurface[] start, ReplayAppSurface[] end) =>
        action == ReplayAppAction.SettingsTab ? end.Any(c => NewSetting(c, start, end)) :
        ReplayAppLesson.Search(action) && end.Any(c => c.Enabled && c.Action != action &&
            end.Count(x => x.Action == c.Action) == 1 && c.StillPresent(start) &&
            (!c.IsTab || !c.Checked && c.OtherOptionsStable(start, end)));

    internal ReplayAppStart Extension(ReplayAppLesson saved)
    {
        if (Mode is not (ReplayAppMode.Teach or ReplayAppMode.Apply) || Composed || Suggested || after == null ||
            saved == null || saved.Action != Action || Desired != saved.Desired || !CanContinue(saved.Action, before, after))
            return null;
        var changed = after.Single(c => c.Action == saved.Action);
        return new ReplayAppStart(saved, Source, before, after, changed);
    }

    internal bool PreviousStepCurrent(ReplayAppMemory memory) =>
        Mode != ReplayAppMode.Extend || prior?.Matches(Lesson, Source) == true && memory.Contains(Lesson) &&
        FirstExample?.Action == Lesson.Action && FirstExample.State == Lesson.State;

    // Rank only goals this window can still satisfy unambiguously.
    // The suggestion itself is a preview and cannot count as experience.
    bool Offer(ReplayAppSurface[] controls)
    {
        before = controls;
        if (recheck != null)
        {
            string status = recheck.Read(controls, Lesson, memory, out var remaining);
            if (remaining != null)
                Preview = new ReplayAppPreview(remaining, Source, controls,
                    remaining.ResumedPair ? ReplayAppSurface.Profile(controls) : recheck.InitialProfile, true, recheck.Age);
            return End(status);
        }
        int profile = ReplayAppSurface.Profile(controls);
        bool suggesting = Mode == ReplayAppMode.Suggest, familiar = false;
        ReplayAppAction? omitted = null;
        if (suggesting)
        {
            var candidates = examples.Where(e => e.CanSuggest &&
                new ReplayAppPlan(e, controls).Pending).ToArray();
            if (candidates.Length == 0) return End("No pending action has a single match here.");
            Lesson = memory.ChooseForPreview(candidates, profile, out familiar, out omitted);
            if (Lesson == null) return End("No clear preference. Choose an action and preview it.");
        }
        var plan = suggesting ? ReplayAppPlan.Suggest(Lesson, controls, memory, profile) :
            new ReplayAppPlan(Lesson, controls, recheckingSuggestion ? null : memory);
        if (plan.Problem != null) return End(plan.Problem);
        if (!plan.Pending)
        {
            if (prior?.Fits(Lesson, Source) == true && ReplayAppSurface.SameView(prior.After, controls))
                UnchangedStart = prior; // Keep the original deadline.
            return End($"Already set · {plan.Goal}. " +
                (UnchangedStart == null ? "No action needed." : "Add a step to show what comes next."));
        }
        Preview = new ReplayAppPreview(plan, Source, controls, profile, suggesting || recheckingSuggestion);
        string prefix = familiar ? memory.IsExact(Lesson, profile) ? "Suggested from your recent choices · " :
            "Suggested from similar windows · " : Preview.Suggested ? "Suggested · " : "";
        string reason = omitted switch
        {
            ReplayAppAction.MatchCase => " You chose this with Match case on and off.",
            ReplayAppAction.WholeWord => " You chose this with Whole word on and off.",
            ReplayAppAction.WrapSearch => " You chose this with Wrap search on and off.",
            ReplayAppAction.Regex => " You chose this with Regular expressions on and off.",
            ReplayAppAction.Scroll => " You chose this at different scroll positions.",
            ReplayAppAction.PreviewTab => " You chose this both on and off the Preview tab.",
            ReplayAppAction.SettingsTab => " You chose this both on and off the Settings tab.",
            ReplayAppAction.HistoryTab => " You chose this both on and off the History tab.",
            _ => ""
        };
        if (plan.FollowUp != null) return End($"{prefix}{plan.Description}{reason}");
        return End($"{prefix}{plan.Description}{reason} Apply once to confirm.");
    }

    // Nothing crosses the raw input hook except the position of a click or
    // wheel tick. A second click, drag, direction change or competing result
    // never becomes a lesson.
    internal bool Demonstrate(ReplayStep step, int buttons)
    {
        if (!Teaching) return End("User input. Stopped.");
        if (buttons == 0) return false;
        if (ReadingDocument) return DragSelection(step, buttons);
        if (before == null) return End("Wait for Ready before demonstrating.");
        if (buttons is not (1 or 2 or 3 or 0x400))
            return End("Show one plain click or scroll in one direction.");
        bool scroll = buttons == 0x400;
        if (step == null) return End("The pointer left the selected window.");
        int now = step.Ms, wheel = step.Wheel;
        var hits = before.Where(s => (s.Action == ReplayAppAction.Scroll) == scroll && s.Hit(step.X, step.Y)).ToArray();
        if (hits.Length != 1 || before.Count(s => s.Action == hits[0].Action) != 1)
            return End(ByTabPosition ? "Click the leftmost or rightmost tab." : "Choose one supported option, tab or scroll area.");
        var hit = hits[0];
        if (Mode == ReplayAppMode.TeachPair && FirstExample == null && !ReplayAppLesson.Search(hit.Action) &&
            hit.Action != ReplayAppAction.SettingsTab)
            return End("Start with a search option or open Settings. Nothing learned.");
        if (hit.Action == FirstExample?.Action) return End("Show a different action for step 2.");
        if (FirstExample?.Action == ReplayAppAction.SettingsTab)
        {
            if (!NewSetting(hit, initialPair, before))
                return End("Choose a search option that appeared inside Settings.");
        }
        else if (FirstExample != null && (!hit.StillPresent(initialPair) || hit.IsTab && !hit.OtherOptionsStable(initialPair, before)))
            return End("Both controls must be available before step 1. Nothing learned.");
        if (hit.IsTab && hit.Checked) return End("That tab is already open. Choose a different tab.");
        if (observed != null && hit != observed) return End("Use one control per lesson.");
        observed = hit;
        if (scroll)
        {
            // Precision wheels can report a large delta. The semantic skill
            // uses its sign only and never replays the original magnitude.
            if (wheel == 0 || (lastGesture >= 0 && Desired != (wheel < 0)))
                return End("Scroll in one direction to the top or bottom.");
            Desired = wheel < 0;
            if (lastGesture < 0) bestScroll = hit.Percent;
            if (hit.AtGoal(Desired)) return End("Start away from the destination, then scroll to it.");
        }
        else
        {
            if (lastGesture >= 0) return End("Show just one click.");
            if ((buttons & 1) != 0)
            {
                if (down != null) return End("Show just one click.");
                down = step;
            }
            if ((buttons & 2) == 0) return false;
            if (down == null || Math.Abs(step.X - down.X) > 5 || Math.Abs(step.Y - down.Y) > 5 ||
                down.Surface != step.Surface || now - down.Ms > 2500)
                return End("Click the option once without dragging.");
            Desired = !hit.Checked;
        }
        lastGesture = now;
        nextRead = now + 200;
        confirmedAt = -1;
        Status = scroll ? "Keep scrolling to the edge, then pause." : "Checking what changed…";
        return false;
    }

    ReplayAppPreview MovePreview => PlacingResult ? alongside : permission;
    int GoalX => permission?.Restore?.Horizontal ?? (PlacingResult ? alongside.Lesson : Lesson).Horizontal.Value;
    int GoalY => permission?.Restore?.Vertical ?? (PlacingResult ? alongside.Lesson : Lesson).Vertical.Value;

    internal ReplayAppPreview UndoMove(ReplayAppLesson current) =>
        Verified && Placement && !Restoring ? new ReplayAppPreview(current, Source, Position, MovePreview.Position) : null;

    // Both the example and the resulting placement must stay still. Remember
    // the space around the window, not any source pixels or monitor ID.
    bool ReadPosition(ReplayAppPosition current, int now)
    {
        if (Mode == ReplayAppMode.Preview)
        {
            if (!current.TryGoal(GoalX, GoalY, out var goal))
                return End("No room on the same monitor. Move the other window closer to an edge or make one smaller.");
            if (current.At(goal)) return End("Already in position. No action needed.");
            Preview = new ReplayAppPreview(Lesson, Source, current);
            if (KeepClear != null)
                return End($"Move {Source.Label} {current.DescribeGoal(goal)}. Both sizes stay the same.");
            return End($"{Source.Label} · {current.Description} → {Lesson.Description}. Size stays the same.");
        }
        if (sent && !MovePreview.Position.Reached(current, GoalX, GoalY, permission.Restore))
            return End("The window did not settle in the requested position.");
        if (Position != null && !Position.Same(current)) return End("The window moved. Choose a stable position.");
        Position = current;
        if (confirmedAt < 0)
        {
            confirmedAt = now;
            nextRead = now + (sent ? 650 : 380);
            return false;
        }
        Verified = sent;
        Learned = !sent;
        return true;
    }

    // A changed source can produce a fresh, unapproved preview on the same
    // bindings. Both observations must see the same fit, just as on first use.
    Reading ObserveResult(ReplayAppSurface.Document document) => new()
    {
        Document = document,
        Placement = PlacingResult ? ReplayAppPosition.Read(Source, KeepClear) :
            !sent && document.CanShow ? ReplayAppPosition.Offer(Source, textPlan.Request.Source, positionLesson) : null
    };

    // One UIA worker at a time, including a provider that didn't return
    // before cancellation. Never queue another invocation behind it.
    bool Start(int now, bool apply)
    {
        if (Interlocked.CompareExchange(ref providerBusy, apply ? 2 : 1, 0) != 0)
            return End("A previous window is still responding. Try again later.");
        began = now;
        var token = cancel.Token;
        // A separate button can sit inside the label and cause the same
        // change. Verify the demonstrated click for every single or paired
        // option, as for tab headers. A wheel gesture has no button-down.
        var target = Teaching && lastGesture >= 0 && down != null ? observed : null;
        var click = target == null ? null : down;
        work = Task.Run(() =>
        {
            try
            {
                token.ThrowIfCancellationRequested();
                if (Mode == ReplayAppMode.ReadCalculation)
                    return new Reading { Calculation = new ReplayAppSurface.SearchInput.CalculationExample(Source) };
                if (Mode == ReplayAppMode.ReadNumbers)
                    return new Reading { Numbers = new NumberPair(numberSource, Source, previousExample?.Example, token) };
                if (paint != null)
                {
                    if (!apply) return new Reading { PaintDone = paint.Read(Source, token, now) };
                    using var limit = CancellationTokenSource.CreateLinkedTokenSource(token);
                    limit.CancelAfter(3200);
                    paint.Apply(Source, mark, limit.Token, () => permission.Fits(null, Source),
                        () => Interlocked.Exchange(ref attempted, 1));
                    return new Reading();
                }
                if (apply)
                {
                    using var deadline = CancellationTokenSource.CreateLinkedTokenSource(token);
                    deadline.CancelAfter(3200);
                    var lessons = ReplayAppStore.For(folder, Lesson?.IsNavigation == true).Load();
                    if (!permission.Fits(Lesson, Source) || ReadingDocument && !textPlan.ChoiceCurrent(folder) ||
                        !permission.Current(lessons)) return null;
                    if (alongside != null && (!alongside.Fits(alongside.Lesson, Source) || !alongside.Current(lessons) ||
                        !alongside.Position.SamePair(ReplayAppPosition.Read(Source, KeepClear)))) return null;
                    if (PlacingResult)
                    {
                        var highlighted = ReplayAppSurface.Document.Read(Source, textPlan, deadline.Token, repeat: NextSearch);
                        if (!firstDocument.StillShowing(highlighted)) return null;
                    }
                    else if (ReadingDocument)
                    {
                        var current = ReplayAppSurface.Document.Read(Source, textPlan, deadline.Token, permission.Document, mark,
                            () => Interlocked.Exchange(ref attempted, 1));
                        return current == null ? null : Attempted ? new Reading() : ObserveResult(current);
                    }
                    Interlocked.Exchange(ref attempted, 1);
                    bool ok = Placement ? MovePreview.Position.Move(GoalX, GoalY, mark, deadline.Token, permission.Restore) :
                        observed.Dispatch(Desired, mark, deadline.Token, before, partner,
                            observed == permission.Plan.Start || permission.Plan.FilterPair ? permission : null);
                    return ok ? new Reading() : null;
                }
                if (ReadingDocument)
                {
                    var document = ReplayAppSurface.Document.Read(Source, textPlan, token, repeat: PlacingResult ? NextSearch : repeat,
                        answerExample: answerExample?.Document, correcting: CorrectingMatch);
                    return ObserveResult(document);
                }
                if (Placement) return new Reading { Placement = ReplayAppPosition.Read(Source, KeepClear) };
                var controls = ByTabPosition ? ReplayAppSurface.ReadTabEdges(Source, token) :
                    ReplayAppSurface.Read(Source, token);
                return new Reading { Controls = controls,
                    WrongControl = target != null && !target.ReceivedClick(click, token) };
            }
            finally { Volatile.Write(ref providerBusy, 0); }
        });
        return false;
    }

    string NextInstruction => FirstExample.Action == ReplayAppAction.SettingsTab ?
        "Ready · Step 2. Change a search option inside Settings." :
        "Ready · Step 2. Change a different option, switch tabs or scroll to the top or bottom.";

    // Measure stability between the end of one read and the start of
    // another. A slow provider returning once is still one observation.
    bool ViewStable(ReplayAppSurface[] result, int now, int interval)
    {
        if (pageReading == null || !ReplayAppSurface.SameView(pageReading, result))
        {
            pageReading = result;
            pageSeenAt = now;
        }
        return began - pageSeenAt >= interval;
    }

    // Advance only after repeated fresh reads of the previous result.
    bool AdvanceVerified(ReplayAppSurface current, ReplayAppSurface[] result, int now)
    {
        if (Mode == ReplayAppMode.TeachPair && FirstExample == null)
        {
            FirstExample = new ReplayAppPart { Action = current.Action, State = Desired };
            progressAt = now;
            initialPair = before;
            partner = current;
            before = result;
            observed = null;
            down = null;
            confirmedAt = lastGesture = -1;
            nextRead = now + 800;
            Status = NextInstruction;
            return false;
        }
        var plan = permission?.Plan;
        if (plan != null && observed == plan.First)
        {
            if (plan.Reveal)
            {
                plan = plan.OnPage(result);
                if (plan.Problem != null || plan.NeedFirst)
                {
                    if (now - lastGesture < 4500 && !result.Any(c => c.Action == plan.SecondAction)) return false;
                    PageFailure = "Settings opened. No unique available option on that page. Step 2 was skipped.";
                    return End(PageFailure);
                }
                pageAlreadySet = !plan.NeedSecond;
            }
            if (plan.NeedSecond)
            {
                if (plan.FilterPair && !permission.MatchesView(plan.Second, result))
                    return End("Step 1 held, but the view changed. Step 2 was skipped.");
                before = plan.Second.IsTab ? permission.State : result;
                partner = current;
                settledPage = null; // No resumption once the second command can be queued.
                observed = plan.Second;
                Desired = plan.SecondGoal;
                confirmedAt = -1;
                sent = false;
                Status = "Step 1 verified. Checking step 2…";
                return Start(now, true);
            }
        }
        Learned = Teaching;
        Verified = !Teaching;
        after = result;
        return true;
    }

    bool DragSelection(ReplayStep step, int buttons)
    {
        if (beforeSelection == null) return End("Wait for Ready before selecting text.");
        if (selectionEnd != null || !beforeSelection.Inside(step)) return End("Drag once inside the editor.");
        if (buttons == 1 && down == null)
        {
            down = step;
            return false;
        }
        if (buttons != 2 || down == null || down.Surface != step.Surface || step.Ms - down.Ms > 10000)
            return End("Drag over a single word, then release the left mouse button.");
        selectionEnd = step;
        selectionChange = new ReplayChange();
        progressAt = lastGesture = step.Ms;
        nextRead = step.Ms + 180;
        Status = "Checking the selection and other matches…";
        return false;
    }

    bool CheckDocument(ReplayAppSurface.Document document, ReplayAppPosition pair, int now)
    {
        if (sent && !permission.Document.Same(document) || firstDocument != null &&
            (!firstDocument.Same(document) || !firstDocument.SameSelection(document)))
            return End("The source, document or selection changed. Preview the task again.");
        if (sent && (!document.Selected || !document.Visible))
        {
            firstDocument = null;
            nextRead = now + 200;
            return now - lastGesture > 2600 && End("The expected selection is not visible. No retry.");
        }
        if (selectionChange != null)
        {
            if (!beforeSelection.Same(document)) return End("The editor or text changed. No preference saved.");
            switch (selectionChange.Observe(now, beforeSelection.SameSelection(document)))
            {
                case ReplayChange.Result.Waiting:
                    nextRead = now + selectionChange.Delay;
                    Status = "Waiting for the editor to report the new selection…";
                    return false;
                case ReplayChange.Result.Unchanged:
                case ReplayChange.Result.Conflict:
                    return End("No stable new selection appeared. No preference saved.");
                case ReplayChange.Result.Checking:
                    Status = "Checking the new selection again…";
                    break;
            }
        }
        if (firstDocument == null)
        {
            firstDocument = document;
            firstPair = pair;
            nextRead = now + (sent ? 450 : 180);
            return false;
        }
        if (Teaching)
        {
            if (beforeSelection == null)
            {
                if (answerExample != null && !answerExample.Document.SameSelection(document))
                    return End("The selection changed before teaching. Preview again.");
                beforeSelection = document;
                firstDocument = null;
                progressAt = now;
                Status = answerExample != null ? "Ready · Drag over the answer beside the first or last copy of the key." :
                    repeat?.SizeCanvas != null ? (textPlan.Choice?.CodeLast is bool last ?
                        $"Ready · Drag over the full size beside the {(last ? "first" : "last")} exact code to change the order." :
                        "Ready · Drag over the full size next to the first or last exact code.") :
                    CorrectingMatch ? document.CorrectionHint :
                    textPlan.Request.TeachLink ? "Ready · Drag over the reference code on the matching line." :
                    textPlan.TeachingField ? "Ready · Drag over the code after ID, Order, Batch, Build, Invoice or Ticket." :
                    "Ready · Drag over the first or last copy of a word or standalone number.";
                return false;
            }
            if (textPlan.TeachingField && (document.Field == ReplayField.None || document.Field != firstDocument.Field))
                return End("Select one complete labelled reference, like the digits in Batch 123. No field saved.");
            if (answerExample != null && (document.Answer == ReplayAnswer.None || document.Answer != firstDocument.Answer))
                return End("Select the entire value next to the key. Use two cells separated by |, a tab or a semicolon.");
            if (!textPlan.TeachingField && answerExample == null && (document.Direction == null ||
                firstDocument.Direction != document.Direction || firstDocument.TeachingCode != document.TeachingCode))
            {
                if (CorrectingMatch) NextSearch = repeat;
                if (repeat?.SizeCanvas != null)
                    return End(textPlan.Choice?.CodeLast != null ?
                        "Select the full size on the other matching row. Order unchanged." :
                        "Select a complete pixel size beside the first or last exact code. No preference saved.");
                return End(CorrectingMatch ? "Choose a different first or last match. Exact codes need two complete copies. Nothing learned." :
                    "Choose the first or last copy of a repeated word or standalone number.");
            }
            if (!firstDocument.Demonstrated(down, selectionEnd) || !document.Demonstrated(down, selectionEnd))
                return End("The drag did not line up with the selection. Try a slower drag on a single line.");
            if (textPlan.Request.TeachLink)
            {
                if (firstDocument.Rules != document.Rules) return End("The possible matches changed. Try again.");
                if (textPlan.Conflict(document.Field, document.Rules) is string issue) return End(issue);
                TaughtRules = document.Rules;
            }
            TaughtField = document.Field;
            TaughtAnswer = document.Answer;
            Desired = document.Direction == true;
            Learned = true;
            return true;
        }
        if (sent || !document.CanShow && !document.NeedsOrder) NextSearch = document.Repeat();
        if (sent)
        {
            if (alongside != null)
            {
                PlacingResult = true;
                sent = false;
                Status = "Selection verified. Checking both windows before moving…";
                return Start(now, true);
            }
            Verified = true;
            return End("Verified · " + (textPlan.Request.Trace || textPlan.History != null ? document.Route + " → " : "") +
                $"{document.Summary}. Selection visible. Text unchanged." +
                (textPlan.Request.Source == null ? "" : " Source rechecked."));
        }
        if (document.CanShow || document.CanTeachAnswer || document.NeedsOrder && document.Correctable != null)
            Preview = new ReplayAppPreview(Source, document, firstPair?.SamePair(pair) == true ?
                new ReplayAppPreview(positionLesson, Source, pair) : null);
        return End((Mode == ReplayAppMode.Apply ? "Value changed. No selection sent. " : "") + document.PreviewText +
            (Preview?.Alongside == null ? "" : " " + Preview.PlacementHint));
    }

    bool CheckNumbers(NumberPair pair, int now)
    {
        if (firstNumbers == null) { firstNumbers = pair; nextRead = now + 200; return false; }
        if (!firstNumbers.Same(pair)) return End("The input or answer changed. Read the pair again.");
        if (previousExample == null)
        {
            if (pair.Options == 0) return End("Show different positive integers. Use +, −, × or ÷ by 1–999, or a whole percentage from 10% to 800%.");
            Preview = new ReplayAppPreview(Source, pair);
            return End("First pair checked. Change both numbers in the same windows, then choose Read next pair.");
        }
        var first = previousExample.Example;
        if (first.Repeated(pair)) return End("Same input. Show a different input and its answer.");
        var rule = first.Learn(pair);
        if (rule == null) return End("No single operation fits both pairs. Check the second example or cancel.");
        Preview = new ReplayAppPreview(Source, rule, pair.Sites);
        return End($"Both examples fit {rule.Label}. Review before saving. Neither pair will be saved.");
    }

    // Tick never waits for a provider. Each approved step runs at most once.
    internal bool Step(int now)
    {
        bool teaching = Teaching;
        if (previousExample != null)
        {
            // A correction must not grant another minute or replace the first pair.
            if (!previousExample.Fits(null, Source))
            { Preview = null; return End("Example expired. Choose both windows again."); }
            Preview = previousExample;
        }
        if (answerExample != null && !answerExample.Fits(null, Source)) return End("Result preview expired. Nothing saved.");
        if (CorrectingMatch && !repeat.Fits(Source)) return End("Search expired. No correction saved.");
        if (teaching && TeachingExpired(now, progressAt)) return End("Lesson timed out. Nothing saved.");
        if (!teaching && now > WindowLimit(Mode, scaleReadyAt, readback: true))
            return End(Mode == ReplayAppMode.ReadScale ? PaintExpired : "Window check timed out. No retry.");
        if (started && mark != ControlWindow.InputMark())
            return End("Input changed. Result unknown. No retry.");
        if (teaching && (down != null || beforeSelection != null) && lastGesture < 0) return false;
        if (Mode == ReplayAppMode.Apply && !started)
        {
            if (permission?.Fits(Lesson, Source) != true) return End("Preview this window again.");
            started = true;
            before = permission.State;
            if (!Placement && !ReadingDocument && !Resizing)
            {
                var plan = permission.Plan;
                observed = plan.Start;
                partner = plan.NeedFirst ? plan.Second : plan.First;
                Desired = plan.StartGoal;
            }
            mark = ControlWindow.InputMark();
            return Start(now, true);
        }
        if (work == null) return now >= nextRead && Start(now, false);
        if (!work.IsCompleted && now - began <= 3500) return false;
        if (now - began > 3500 || work.Status != TaskStatus.RanToCompletion)
        {
            var failure = work.Exception?.GetBaseException();
            if ((ReadingDocument || Mode is ReplayAppMode.ReadCalculation or ReplayAppMode.ReadNumbers || Resizing) &&
                failure is ReplayAppSurface.Document.Problem problem)
            {
                if (problem.CanCorrectInput && !Attempted && now - began <= 3500)
                {
                    if (Mode == ReplayAppMode.PreviewScale)
                        RetrySize = paint.Request;
                    else if (Mode == ReplayAppMode.Preview || CorrectingMatch)
                        NextSearch = repeat == null ? problem.Retry : repeat.CorrectInput(Source, problem.InputSite);
                    else if (Mode == ReplayAppMode.Apply && ReadingDocument && !PlacingResult)
                        NextSearch = permission.RetryInput(problem.InputSite);
                }
                return End(problem.Message + (NextSearch == null ? "" : " Then use Check again."));
            }
            if (Placement && !Attempted && failure is ReplayAppPosition.Problem issue) return End(issue.Message);
            if (Attempted)
                return End(now - began > 3500 ? "The app timed out." :
                    sent ? "Windows could not read the controls." : "Windows did not confirm the command.");
            return End(KeepClear != null ? "Restore both windows inside the same monitor’s work area." : Placement ?
                "Choose a restored window fully inside one desktop work area." : ByTabPosition ?
                ReplayAppSurface.TabHint(failure) : "Could not read the selected controls.");
        }
        var reading = work.Result;
        work = null;
        if (paint != null)
        {
            sent = paint.Applying;
            Status = paint.Status;
            nextRead = now + paint.ReadDelay;
            if (paint.Watching && !reading.PaintDone)
            {
                if (scaleReadyAt < 0) scaleReadyAt = now;
                if (!paint.ReadingResult)
                {
                    int deadline = WindowLimit(Mode, scaleReadyAt, readback: false);
                    if (now >= deadline) return End(PaintExpired);
                    int left = (deadline - now + 999) / 1000;
                    Status = $"{paint.Status} {left}s left.";
                    nextRead = Math.Min(deadline, now + (left > 10 ? 700 : 250));
                }
            }
            if (!reading.PaintDone) return false;
            NextSearch = paint.PendingOrder;
            Verified = paint.Verified;
            if (paint.Preview != null) Preview = paint.Watching || paint.Verified ?
                new ReplayAppPreview(Source, paint.Preview.Rule) : new ReplayAppPreview(Source, paint.Preview);
            return true;
        }
        if (reading?.Numbers != null) return CheckNumbers(reading.Numbers, now);
        if (reading?.Calculation != null)
        {
            if (firstCalculation == null)
            {
                firstCalculation = reading.Calculation;
                nextRead = now + 200;
                return false;
            }
            if (!firstCalculation.Same(reading.Calculation)) return End("The calculation changed. Read it again.");
            Preview = new ReplayAppPreview(Source, firstCalculation.Rule);
            return End($"Result checked. Save {Preview.Calculation.Label} to reuse it on another number. The example stays out of memory.");
        }
        if (reading?.Document != null)
        {
            if (PlacingResult)
            {
                if (!firstDocument.StillShowing(reading.Document, alongside.Position.ShiftTo(reading.Placement)))
                    return End("The selection or a document changed during the move.");
                return ReadPosition(reading.Placement, now);
            }
            if (Mode == ReplayAppMode.Apply && !sent)
                Status = "Value changed. Rechecking before a new preview…";
            return CheckDocument(reading.Document, reading.Placement, now);
        }
        if (Mode == ReplayAppMode.Apply && !sent)
        {
            if (reading == null)
            {
                if (!PlacingResult && (permission.Plan?.TwoSteps != true || !permission.Plan.NeedFirst || observed == permission.Plan.First))
                    Volatile.Write(ref attempted, 0);
                return End(KeepClear != null ? "A window or the input changed. Preview both windows again." :
                    "The target or input changed. Preview again.");
            }
            sent = true;
            Status = PlacingResult ? "Checking the selection and both window positions…" :
                ReadingDocument ? "Checking the highlighted text…" :
                PairStarted ? (observed == permission.Plan.First ? "Checking step 1…" : "Checking step 2…") :
                "Sent once. Keep the pointer still for about 3 seconds…";
            lastGesture = now;
            nextRead = now + 150;
            return false;
        }
        if (Placement) return ReadPosition(reading.Placement, now);
        var result = reading.Controls;
        if (settledPage != null && !ReplayAppSurface.SameView(pageReading, result)) settledPage = null;
        // A missing results list can reverse a preference. Reobserve only
        // before ranking, or when the initial provider tree was empty.
        // Never resubmit input or restart a demonstration after Ready.
        if (before == null && (Teaching || Passive) && !ByTabPosition &&
            (Mode == ReplayAppMode.Suggest || recheck != null || result.Length == 0 || initialReads != 0))
        {
            const int interval = 180;
            bool stable = ViewStable(result, now, interval);
            if (!stable || result.Length == 0)
            {
                if (++initialReads >= 5)
                    return End(result.Length == 0 ? "No supported controls appeared. Check the selected window." :
                        "Controls kept changing. Try again when the window is ready.");
                nextRead = now + interval;
                Status = "Waiting for controls to settle…";
                return false;
            }
            pageReading = null;
        }
        if (Passive) return Offer(result);
        if (teaching && before == null)
        {
            if (Mode == ReplayAppMode.Extend)
            {
                // The offer was accepted on time. Teaching now has its own idle deadline.
                if (prior?.Matches(Lesson, Source) != true || !CanContinue(Lesson.Action, prior.Before, result) ||
                    !ReplayAppSurface.SameView(prior.After, result) || !prior.Changed.StillPresent(result))
                    return End("Step 1 changed. Show both steps to teach a new pair.");
                initialPair = prior.Before;
                partner = prior.Changed;
                FirstExample = new ReplayAppPart { Action = Lesson.Action, State = Lesson.State };
            }
            if (result.Length == 0) return End("No supported option, tab or vertical scroll area is visible here.");
            if (Mode == ReplayAppMode.TeachPair && !result.Any(c => c.Enabled && (ReplayAppLesson.Search(c.Action) ||
                c.Action == ReplayAppAction.SettingsTab && !c.Checked)))
                return End("Show a search option or the Settings tab first.");
            before = result;
            progressAt = now;
            nextRead = now + 800;
            Status = Mode == ReplayAppMode.Extend ? NextInstruction :
                Mode == ReplayAppMode.TeachPair ? "Ready · Step 1. Change one search option or open Settings." :
                ByTabPosition ? "Ready · Click the leftmost or rightmost tab. Choose a different tab from the current one." :
                "Ready · Click a search option, switch tabs or scroll to the top or bottom.";
            return false;
        }
        // Do not attribute an unrelated UI change during Ready to a later
        // demonstration. A read overlapping an actual gesture is stale.
        if (teaching && lastGesture < 0)
        {
            if (!ReplayAppSurface.SameView(before, result))
                return End("Controls changed while waiting. Show the action again.");
            nextRead = now + 800;
            return false;
        }
        if (teaching && began <= lastGesture) return false;
        if (reading.WrongControl) return End("The click did not match the visible control. Nothing learned.");
        var action = Action;
        var matches = result.Where(s => s.Action == action).ToArray();
        if (matches.Length != 1)
            return End(sent ? "The control changed. Result unknown. No retry." :
                matches.Length == 0 ? "This window does not expose that action." : "More than one control matches. Nothing changed.");
        var current = matches[0];
        if (!observed.Same(current))
            return End(sent ? "Control replaced. Result unknown. No retry." : "Control replaced. Nothing learned.");
        if (!observed.ExpectedSelection(current, confirmedAt >= 0))
            return End("Another tab was selected. No single change confirmed.");
        // A tab can hide the first option. Its change was verified before
        // selecting that tab. A still-visible option must remain unchanged.
        if (partner?.StillPresent(result, current.IsTab && current.Checked) == false ||
            (partner?.IsTab == true && !partner.OtherOptionsStable(before, result)) ||
            !observed.OtherOptionsStable(before, result))
            return End("Another option changed. No single action confirmed.");
        if (teaching && action == ReplayAppAction.Scroll &&
            (Desired ? current.Percent > bestScroll : current.Percent < bestScroll))
        {
            bestScroll = current.Percent;
            progressAt = now;
        }
        nextRead = now + 180;
        if (current.AtGoal(Desired))
        {
            if (action == ReplayAppAction.SettingsTab &&
                (Mode == ReplayAppMode.TeachPair && FirstExample == null || permission?.Plan?.Reveal == true))
            {
                bool ready = ViewStable(result, now, 400);
                if (!ready || Teaching && !CanContinue(action, before, result))
                {
                    Status = "Settings opened. Checking the available search options…";
                    return now - lastGesture > 5000 && End("No stable search option appeared in Settings.");
                }
                if (!teaching && confirmedAt < 0)
                    settledPage = ReplayAppPlan.ResultCheck.OnSettledPage(permission, pageReading);
            }
            // A delayed UI tick is not an additional observation. Require a
            // fresh read that began near the end of the observation window.
            if (confirmedAt < 0) { confirmedAt = now; return false; }
            if (began - confirmedAt < 300 || began - lastGesture < (sent ? 2600 : 1000)) return false;
            return AdvanceVerified(current, result, now);
        }
        confirmedAt = -1;
        if (teaching && action == ReplayAppAction.Scroll)
        {
            if (now - lastGesture >= 1500)
            {
                nextRead = now + 650;
                Status = $"List at {current.Percent:0}% · Keep scrolling to the {(Desired ? "bottom" : "top")}.";
            }
            return false;
        }
        return now - lastGesture > 2600 && End(sent ? "Result did not hold. No retry." : "The change did not hold. Nothing learned.");
    }

    // A long list can take more than 30 seconds. Only an observed advance
    // or a verified step can extend the idle allowance, never pointer noise.
    internal static bool TeachingExpired(int now, int progress) => now > 120000 || now - progress > 30000;

    // Extend only passive observation of a recognized Paint dialog. Repeated
    // identical samples must not restart the clock or extend an approval.
    internal static int WindowLimit(ReplayAppMode mode, int readyAt, bool readback) =>
        mode == ReplayAppMode.ReadScale && readyAt >= 0 ? readyAt + (readback ? 95000 : 90000) : 30000;

    public void Dispose()
    {
        cancel.Cancel();
        if (work?.IsCompleted == false)
            _ = work.ContinueWith(t => { _ = t.Exception; cancel.Dispose(); }, TaskScheduler.Default);
        else { _ = work?.Exception; cancel.Dispose(); }
    }
}
