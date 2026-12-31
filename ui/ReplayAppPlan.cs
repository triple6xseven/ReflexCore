using System.Linq;

namespace ReflexCore.Studio;

// Only an explicitly taught Settings transition may defer binding the
// second control. Its goal is always visible in the approved preview.
internal sealed class ReplayAppPlan
{
    internal readonly ReplayAppLesson Lesson;
    internal readonly ReplayAppSurface First, Second;
    internal readonly bool NeedFirst, NeedSecond;
    internal readonly string Problem;
    internal bool Pending => Problem == null && (NeedFirst || NeedSecond);
    internal ReplayAppSurface Start => NeedFirst ? First : Second;
    internal bool StartGoal => Lesson.Steps == null ? Lesson.Desired : Lesson.Steps[NeedFirst ? 0 : 1].State.Value;
    internal bool Reveal => Lesson.OpensSettings && NeedFirst;
    internal bool DirectOption => Lesson.OpensSettings && First == null && Second != null;
    internal string Goal => DirectOption ? ReplayAppLesson.Describe(Second.Action, StartGoal) : Lesson.Description;

    static ReplayAppSurface Bind(ReplayAppSurface[] state, ReplayAppAction action, out string problem)
    {
        var matches = state.Where(s => s.Action == action).Take(2).ToArray();
        problem = matches.Length == 0 ? "This window does not expose that action." :
            matches.Length > 1 ? "More than one control matches. Nothing changed." :
            !matches[0].Enabled ? "This option is disabled in this window." : null;
        return problem == null ? matches[0] : null;
    }

    internal ReplayAppPlan(ReplayAppLesson lesson, ReplayAppSurface[] state)
    {
        Lesson = lesson;
        var steps = lesson.Steps;
        // A flat search panel may expose the goal without a Settings tab.
        // Never reinterpret a missing, disabled or duplicate *option*, or
        // bypass a tab the destination actually exposes.
        if (!lesson.OpensSettings || state.Any(c => c.Action == ReplayAppAction.SettingsTab))
        {
            First = Bind(state, steps == null ? lesson.Action : steps[0].Action, out Problem);
            if (Problem != null) return;
            NeedFirst = !First.AtGoal(steps == null ? lesson.Desired : steps[0].State.Value);
            if (steps == null) return;
            if (Reveal)
            {
                if (state.Any(c => c.Action == steps[1].Action))
                    Problem = "The option is already visible outside Settings. Nothing changed.";
                return;
            }
        }
        Second = Bind(state, steps[1].Action, out Problem);
        if (lesson.OpensSettings && First != null && Second != null && !Second.OnSettingsPage)
            Problem = "The option is outside the selected Settings page.";
        NeedSecond = Second != null && !Second.AtGoal(steps[1].State.Value);
    }

    internal string Description
    {
        get
        {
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
