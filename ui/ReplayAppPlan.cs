using System.Linq;

namespace ReflexCore.Studio;

// Resolve a recipe against one live observation before offering it. Every
// constituent must be unique, even the ones the user has already satisfied.
internal sealed class ReplayAppPlan
{
    internal readonly ReplayAppLesson Lesson;
    internal readonly ReplayAppSurface First, Second;
    internal readonly bool NeedFirst, NeedSecond;
    internal readonly string Problem;
    internal bool Pending => Problem == null && (NeedFirst || NeedSecond);
    internal ReplayAppSurface Start => NeedFirst ? First : Second;
    internal bool StartGoal => Second == null ? Lesson.Desired : Lesson.Steps[NeedFirst ? 0 : 1].State.Value;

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
        First = Bind(state, steps == null ? lesson.Action : steps[0].Action, out Problem);
        if (Problem != null) return;
        NeedFirst = !First.AtGoal(steps == null ? lesson.Desired : steps[0].State.Value);
        if (steps == null) return;
        Second = Bind(state, steps[1].Action, out Problem);
        NeedSecond = Second != null && !Second.AtGoal(steps[1].State.Value);
    }

    internal string Description
    {
        get
        {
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
