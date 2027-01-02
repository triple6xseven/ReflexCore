using System.Diagnostics;
using System.Linq;

namespace ReflexCore.Studio;

// Only a learned Settings transition may defer binding a search option.
// An explicit preview can combine two independent lessons for this run.
internal sealed class ReplayAppPlan
{
    internal readonly ReplayAppLesson Lesson, Route, FollowUp;
    internal readonly int IntermediateProfile;
    internal readonly ReplayAppSurface First, Second;
    internal readonly bool NeedFirst, NeedSecond;
    internal readonly string Problem;
    internal bool Pending => Problem == null && (NeedFirst || NeedSecond);
    internal ReplayAppSurface Start => NeedFirst ? First : Second;
    internal bool TwoSteps => Lesson.Steps != null || Route != null || FollowUp != null;
    internal bool ResumedPair { get; private set; }
    internal bool RemainingOnly => ResumedPair || FollowUp != null && !NeedFirst;
    internal ReplayAppAction SecondAction => FollowUp?.Action ?? (Route != null ? Lesson.Action : Lesson.Steps[1].Action);
    internal bool SecondGoal => FollowUp?.Desired ?? (Route != null ? Lesson.Desired : Lesson.Steps[1].State.Value);
    bool FirstGoal => Route?.State ?? Lesson.Steps?[0].State ?? Lesson.Desired;
    internal bool StartGoal => NeedFirst || !TwoSteps ? FirstGoal : SecondGoal;
    bool UsesSettings => Lesson.OpensSettings || Route != null;
    internal bool Reveal => UsesSettings && NeedFirst;
    internal bool DirectOption => Lesson.OpensSettings && First == null && Second != null;
    internal string Goal => ResumedPair ? ReplayAppLesson.Describe(Second.Action, SecondGoal) :
        RemainingOnly ? FollowUp.Description :
        FollowUp != null ? $"{Lesson.Description} → {FollowUp.Description}" :
        DirectOption ? ReplayAppLesson.Describe(Second.Action, StartGoal) : Lesson.Description;

    // Keep the original visible options and goals, never dispatch permission.
    // A stopped suggestion may identify one step that was never attempted.
    internal sealed class ResultCheck
    {
        readonly (ReplayAppSurface Option, bool Goal)[] targets;
        internal Stopwatch Age { get; private set; } = Stopwatch.StartNew();
        internal bool Current => Age.ElapsedMilliseconds < 60000;
        internal int InitialProfile { get; private set; }
        long firstRevision, nextRevision;
        ReplayAppSurface[] pairStart;
        ReplayAppPlan openPage;
        ReplayAppSurface[] pageView;

        ResultCheck(params (ReplayAppSurface, bool)[] targets) => this.targets = targets;

        // Called only while step 1 is still running. A later result check
        // must never discover a new target or inherit the initial approval.
        internal static ResultCheck OnSettledPage(ReplayAppPreview preview, ReplayAppSurface[] controls)
        {
            var page = preview.Plan.OnPage(controls);
            if (!page.Pending || page.NeedFirst || !page.NeedSecond ||
                !preview.Plan.First.Same(page.First) || !page.Second.OnSettingsPage) return null;
            return new ResultCheck((page.First, true)) { Age = preview.Age, openPage = page, pageView = controls };
        }

        internal static ResultCheck For(ReplayAppPreview preview, ReplayAppSurface last)
        {
            var plan = preview?.Plan;
            if (plan?.DirectOption == true) return new((plan.Second, plan.SecondGoal));
            if (plan?.UsesSettings == true)
            {
                // A stop while the tab opens must not bind a new option after
                // the fact. Once bound, Same also checks the selected tab.
                var option = plan.Reveal ? last : plan.Second;
                return option?.OnSettingsPage == true && option.Action == plan.SecondAction ?
                    new((option, plan.SecondGoal)) : new((plan.First, plan.FirstGoal));
            }
            if (plan?.First == null || !ReplayAppLesson.Search(plan.First.Action)) return null;
            if (!plan.TwoSteps) return new((plan.First, plan.FirstGoal));
            if (plan.Second == null || !ReplayAppLesson.Search(plan.Second.Action)) return null;
            var check = new ResultCheck((plan.First, plan.FirstGoal), (plan.Second, plan.SecondGoal));
            // AdvanceVerified switches last to Second before queuing any work
            // for it. Even an uncertain second dispatch rules out resumption.
            if (plan.NeedFirst && plan.NeedSecond && last == plan.First)
            {
                check.Age = preview.Age;
                check.InitialProfile = preview.Profile;
                check.firstRevision = plan.Lesson.Revision;
                if (plan.FollowUp != null) check.nextRevision = plan.FollowUp.Revision;
                else if (plan.Lesson.Steps != null) check.pairStart = preview.State;
            }
            return check;
        }

        internal string Read(ReplayAppSurface[] controls, ReplayAppLesson lesson,
            ReplayAppMemory memory, out ReplayAppPlan remaining)
        {
            remaining = null;
            if (!Current) return "Result check expired. Preview again. Nothing sent.";
            int matched = 0;
            var states = new string[targets.Length];
            for (int i = 0; i < targets.Length; i++)
            {
                var (option, goal) = targets[i];
                var found = controls.Where(c => c.Action == option.Action).Take(2).ToArray();
                if (found.Length != 1 || !option.Same(found[0]))
                    return "An original option is no longer identifiable. Nothing sent.";
                if (option.Action == ReplayAppAction.SettingsTab)
                {
                    if (openPage != null && found[0].Checked && lesson == openPage.Lesson &&
                        memory?.Contains(lesson) == true && (openPage.Route == null || memory.Contains(openPage.Route)) &&
                        ReplayAppSurface.SameView(pageView, controls) && Current)
                    {
                        remaining = openPage;
                        remaining.ResumedPair = true;
                        return $"Settings is open. No input sent. Review step 2 only · {remaining.Goal}.";
                    }
                    return (found[0].Checked ? "Settings is open." : "Settings is not open.") +
                        " Preview again. Read only. History unchanged.";
                }
                if (found[0].AtGoal(goal)) matched++;
                states[i] = ReplayAppLesson.Describe(option.Action, targets.Length == 1 ? goal : found[0].Checked);
            }
            string result = targets.Length == 1 ?
                (matched == 1 ? "Already set" : "Not set") + " · " + states[0] :
                $"{matched} of 2 match. {states[0]}. {states[1]}";
            // A taught pair has one revision and no independent second vote.
            // Rebind both original controls. Only an unattempted suffix may
            // be offered, with a new approval and the original deadline.
            if (pairStart != null && matched == 1 && InitialProfile != 0 &&
                lesson?.Revision == firstRevision && memory?.Contains(lesson) == true &&
                pairStart.Length == controls.Length &&
                pairStart.All(old => old == targets[0].Option || old.StillPresent(controls)))
            {
                var pair = new ReplayAppPlan(lesson, controls);
                if (pair.Pending && !pair.NeedFirst && pair.NeedSecond && Current)
                {
                    remaining = pair;
                    pair.ResumedPair = true;
                    return $"{result}. No input sent. Review step 2 only · {pair.Goal}.";
                }
            }
            else if (nextRevision != 0 && matched == 1 && InitialProfile != 0 && lesson?.Revision == firstRevision &&
                memory?.FollowUp(lesson, InitialProfile, out int intermediate) is { } next &&
                next.Revision == nextRevision && ReplayAppSurface.Profile(controls) == intermediate)
            {
                var first = new ReplayAppPlan(lesson, controls);
                var second = new ReplayAppPlan(next, controls);
                if (first.Problem == null && !first.Pending && second.Pending && Current)
                {
                    remaining = new ReplayAppPlan(first, second, intermediate);
                    return $"{result}. No input sent. Review step 2 only · {next.Description}.";
                }
            }
            return targets.All(t => ReplayAppLesson.Search(t.Option.Action)) ?
                result + ". Settings only. Search results unchecked. History unchanged." :
                result + ". Read only. History unchanged.";
        }
    }

    // This plan lasts for one preview. Keep the two original lessons intact.
    internal static ReplayAppPlan Suggest(ReplayAppLesson lesson, ReplayAppSurface[] state, ReplayAppMemory memory, int profile)
    {
        var first = new ReplayAppPlan(lesson, state);
        var next = memory.FollowUp(lesson, profile, out int intermediate);
        if (next == null || !first.Pending) return first;
        var second = new ReplayAppPlan(next, state);
        return second.Pending ? new ReplayAppPlan(first, second, intermediate) : first;
    }

    ReplayAppPlan(ReplayAppPlan first, ReplayAppPlan second, int intermediate)
    {
        Lesson = first.Lesson;
        FollowUp = second.Lesson;
        IntermediateProfile = intermediate;
        First = first.First;
        Second = second.Start;
        NeedFirst = first.NeedFirst;
        NeedSecond = true;
    }

    static ReplayAppSurface Bind(ReplayAppSurface[] state, ReplayAppAction action, out string problem)
    {
        var matches = state.Where(s => s.Action == action).Take(2).ToArray();
        problem = matches.Length == 0 ? "This window does not expose that action." :
            matches.Length > 1 ? "More than one control matches. Nothing changed." :
            !matches[0].Enabled ? "This option is disabled in this window." : null;
        return problem == null ? matches[0] : null;
    }

    // Rebind after the page opens using the reviewed route, never a new choice.
    internal ReplayAppPlan OnPage(ReplayAppSurface[] state) => new(Lesson, state, null, Route);

    internal ReplayAppPlan(ReplayAppLesson lesson, ReplayAppSurface[] state, ReplayAppMemory memory = null)
        : this(lesson, state, memory, null) { }

    ReplayAppPlan(ReplayAppLesson lesson, ReplayAppSurface[] state, ReplayAppMemory memory, ReplayAppLesson route)
    {
        Lesson = lesson;
        Route = route;
        // Only explicit previews supply memory. A visible, disabled or
        // ambiguous option cannot be reinterpreted as a hidden one.
        if (memory != null && ReplayAppLesson.Search(lesson.Action) && !state.Any(c => c.Action == lesson.Action))
        {
            var tab = Bind(state, ReplayAppAction.SettingsTab, out _);
            if (tab != null && !tab.Checked)
            {
                Route = memory.Entries.SingleOrDefault(e => e.Action == ReplayAppAction.SettingsTab);
                if (Route == null)
                {
                    Problem = "Option not visible. Use Teach one action to show how to open Settings.";
                    return;
                }
            }
        }
        var steps = lesson.Steps;
        // A flat search panel may expose the goal without a Settings tab.
        // Never reinterpret a missing, disabled or duplicate *option*, or
        // bypass a tab the destination actually exposes.
        if (!lesson.OpensSettings || state.Any(c => c.Action == ReplayAppAction.SettingsTab))
        {
            First = Bind(state, Route?.Action ?? steps?[0].Action ?? lesson.Action, out Problem);
            if (Problem != null) return;
            NeedFirst = !First.AtGoal(FirstGoal);
            if (!TwoSteps) return;
            if (Reveal)
            {
                if (state.Any(c => c.Action == SecondAction))
                    Problem = "The option is already visible outside Settings. Nothing changed.";
                return;
            }
        }
        Second = Bind(state, SecondAction, out Problem);
        if (UsesSettings && First != null && Second != null && !Second.OnSettingsPage)
            Problem = "The option is outside the selected Settings page.";
        NeedSecond = Second != null && !Second.AtGoal(SecondGoal);
    }

    internal string Description
    {
        get
        {
            if (FollowUp != null) return $"{Goal}. Preview in app for just the first change.";
            if (Route != null)
                return $"Two learned actions · {Route.Description} → {Lesson.Description}. If unavailable, Settings will stay open.";
            if (Reveal)
                return $"{Lesson.Description}. After opening Settings, Replay will check for one matching option before changing it.";
            if (DirectOption)
                return $"{Goal}. The option is visible here. Replay will skip opening Settings.";
            if (Second != null)
            {
                string change = NeedFirst && NeedSecond ? "Both steps" : NeedFirst ? "Only step 1" : "Only step 2";
                return $"{Lesson.Description}. {change} will run.";
            }
            string start = First.Action == ReplayAppAction.Scroll ? $"{First.Percent:0}% down → " :
                First.IsTab ? First.TabMove : First.Checked ? "on → " : "off → ";
            return start + Lesson.Description + ".";
        }
    }
}
