using System;

namespace ReflexCore.Studio;

// Keep every explanation of a demonstration. Choosing the first fitting
// rule would silently change the record when a later query exposes a tie.
[Flags]
internal enum ReplayLinkRule
{
    None = 0, First = 1, Last = 2, FirstWhole = 4, LastWhole = 8,
    AnyText = First | Last, Whole = FirstWhole | LastWhole, All = AnyText | Whole
}

internal static class ReplayLink
{
    internal static string Describe(ReplayLinkRule rules) => rules switch
    {
        ReplayLinkRule.First => "first text match",
        ReplayLinkRule.Last => "last text match",
        ReplayLinkRule.FirstWhole => "first whole word",
        ReplayLinkRule.LastWhole => "last whole word",
        ReplayLinkRule.None => "conflicting lessons",
        _ => "several rules · require agreement"
    };
}

internal sealed partial class ReplayTextPlan
{
    internal bool LearnedLink => Choice != null && Choice.Rules != ReplayLinkRule.None;
    // Explicit search settings still apply. Keep them out of fitted evidence
    // so forgetting a setting cannot turn it into a permanent link lesson.
    ReplayLinkRule AllowedRules => whole == true ? ReplayLinkRule.Whole :
        whole == false ? ReplayLinkRule.AnyText : ReplayLinkRule.All;
    internal ReplayLinkRule EffectiveRules => Choice.Rules & AllowedRules;

    static readonly ReplayLinkRule[] alternatives = { ReplayLinkRule.First, ReplayLinkRule.Last,
        ReplayLinkRule.FirstWhole, ReplayLinkRule.LastWhole };

    (int Offset, string Key, int Line) Project(string text, string term, ReplayField field, ReplayLinkRule rule)
    {
        var (_, at, line) = Search(text, term, rule is ReplayLinkRule.Last or ReplayLinkRule.LastWhole,
            word: (rule & ReplayLinkRule.Whole) != 0);
        var key = ReplayReference.KeyAt(text, at, term.Length, field);
        return (key.Offset, key.Value, line);
    }

    internal ReplayLinkRule Explain(string text, string term, int start, int length, ReplayField field)
    {
        if (!Request.TeachLink || field == ReplayField.None || !ReplayTextRequest.Literal(term) ||
            ReplayReference.Infer(text, start, length) != field) return ReplayLinkRule.None;
        var rules = ReplayLinkRule.None;
        foreach (var rule in alternatives)
        {
            var result = Project(text, term, field, rule);
            if (result.Key != null && result.Offset == start) rules |= rule;
        }
        return rules;
    }

    internal string Conflict(ReplayField field, ReplayLinkRule rules)
    {
        if (rules == ReplayLinkRule.None)
            return "Choose the reference on a first or last matching line. No link learned.";
        if (Choice.Field != ReplayField.None && Choice.Field != field)
            return "This is a different field. Forget key before replacing it.";
        var remaining = LearnedLink ? Choice.Rules & rules : rules;
        if (remaining == ReplayLinkRule.None)
            return "This contradicts a previous example. Use Forget key to start again.";
        return (remaining & AllowedRules) == 0 ? "This conflicts with your Whole word option. Nothing saved." : null;
    }

    // An ordinary calculation remains usable when this editor isn't a
    // journal. Only offer a link when one learned field span is unambiguous.
    internal int CalculationLinkLine(string text, string term)
    {
        if (Request.Calculation == null || Request.Trace || !LearnedLink || EffectiveRules == ReplayLinkRule.None) return 0;
        var projected = ProjectRecord(text, term);
        return projected.Key == null ? 0 : projected.Line;
    }

    // Identical codes on two different rows are still two different
    // decisions. Keep disagreement distinct from a missing key or no hit.
    (string Key, int Line) ProjectRecord(string text, string term)
    {
        (int Offset, string Key, int Line)? chosen = null;
        foreach (var rule in alternatives)
        {
            if ((EffectiveRules & rule) == 0) continue;
            var record = Project(text, term, Choice.Field, rule);
            if (chosen.HasValue && chosen.Value != record) return (null, -1);
            chosen = record;
        }
        return (chosen.Value.Key, chosen.Value.Line);
    }

    internal (string Key, int Line) LinkedRecord(string text, string term)
    {
        if (!Request.Trace || !LearnedLink || !ReplayTextRequest.Literal(term)) throw new InvalidOperationException();
        if (EffectiveRules == ReplayLinkRule.None)
            throw new ReplayAppSurface.Document.Problem("The link and Whole word lessons disagree. Review your lessons.");
        var hit = ProjectRecord(text, term);
        if (hit.Line < 0)
            throw new ReplayAppSurface.Document.Problem("Examples disagree here. Show another matching line with Teach link.");
        if (hit.Key == null) throw new ReplayAppSurface.Document.Problem(hit.Line == 0 ?
            "No matches in the lookup document." : $"No single usable {Choice.Field} reference on line {hit.Line}.",
            canCorrectInput: hit.Line == 0);
        return (hit.Key, hit.Line);
    }
}
