using System;
using System.Globalization;
using System.Linq;
using ReflexCore.Vision;

namespace ReflexCore.Studio;

// A quoted, literal search is a one-off request. Neither it nor the document
// belongs in the lesson store. Only filters and match direction transfer.
internal sealed class ReplayTextRequest
{
    internal enum Target { Count, First, Last, Preferred, Teach, TeachField, Trace, TeachLink, Status, ExplainStatus }
    internal enum Input { Literal, Calculator, Selection, ExplorerNumber, ExplorerCode }
    internal readonly Target Destination;
    internal readonly Input From;
    internal readonly VisionWindowSource Source, Through;
    internal readonly string Term;
    internal readonly ReplayCalculation Calculation;
    // Only the window picker needs these. A completed request uses the
    // same text plan and history binding as following the steps by hand.
    internal readonly ReplayMatchChoice GuideLesson;
    internal readonly VisionWindowSource GuideHistory;

    ReplayTextRequest(Target destination, string term, Input from = Input.Literal, VisionWindowSource source = null,
        VisionWindowSource through = null, ReplayCalculation calculation = null,
        ReplayMatchChoice guideLesson = null, VisionWindowSource guideHistory = null)
    {
        Destination = destination; Term = term; From = from; Source = source; Through = through;
        Calculation = calculation; GuideLesson = guideLesson; GuideHistory = guideHistory;
    }

    internal static ReplayTextRequest FileRecord(VisionWindowSource source) =>
        new(Target.Status, null, Input.ExplorerCode, source);

    internal static ReplayTextRequest Calculate(Input from, ReplayCalculation rule) =>
        from is Input.Selection or Input.ExplorerNumber or Input.Calculator && rule?.Saved == true && rule.Valid ?
            new(Target.Preferred, null, from, calculation: rule) : throw new ArgumentException("Expected a learned operation.");
    internal bool Trace => Destination == Target.Trace;
    internal bool Status => Destination is Target.Status or Target.ExplainStatus;
    internal bool Explain => Destination == Target.ExplainStatus;
    internal bool FileCode => From == Input.ExplorerCode;
    internal bool ExplorerItem => From == Input.ExplorerNumber || FileCode;
    internal bool TeachLink => Destination == Target.TeachLink;
    internal bool NeedsSource => From != Input.Literal && Source == null;
    internal bool NeedsIndex => Trace && Through == null;
    internal bool NeedsWindow => NeedsSource || NeedsIndex || (GuideLesson != null || Explain) && GuideHistory == null;
    internal string WindowHint => Explain ?
        NeedsSource ? $"1/3 · {SourceName}" : GuideHistory == null ? "2/3 · Status log" : "3/3 · Guide" :
        GuideLesson == null ? "Select an app window…" :
        NeedsSource ? $"1/4 · {SourceName}" : NeedsIndex ? $"2/4 · Journal with {GuideLesson.Field} keys" :
        GuideHistory == null ? "3/4 · History with answers" : "4/4 · Guide with explanations";
    internal string SourceName => From switch
    {
        Input.Calculator => "Calculator", Input.Selection => "Selection", Input.ExplorerNumber => "Explorer",
        Input.ExplorerCode => "Explorer code", _ => "Query"
    };
    internal ReplayTextRequest ToGuide(ReplayMatchChoice lesson) =>
        NeedsSource && (Trace || Calculation != null) && lesson?.CanGuide == true ?
            new(Target.Trace, null, From, calculation: Calculation, guideLesson: lesson) : null;

    internal ReplayTextRequest Bind(VisionWindowSource picked)
    {
        if (!NeedsWindow || picked == null || picked.SameWindow(Source) || picked.SameWindow(Through))
            throw new InvalidOperationException("Choose a separate window for each step.");
        if (NeedsSource) return new(Destination, Term, From, picked, calculation: Calculation, guideLesson: GuideLesson);
        if (NeedsIndex) return new(Destination, Term, From, Source, picked, Calculation, GuideLesson);
        return new(Destination, Term, From, Source, Through, Calculation, GuideLesson, picked);
    }

    // Both routes end with the same two editor roles. Only offer this
    // shortcut at the history picker, after choosing all upstream windows.
    internal ReplayTextRequest BindPair(VisionWindowSource log, VisionWindowSource guide)
    {
        if (NeedsSource || NeedsIndex || !NeedsWindow || Source == null || log == null || guide == null ||
            log.SameWindow(guide) || log.SameWindow(Source) || guide.SameWindow(Source) ||
            log.SameWindow(Through) || guide.SameWindow(Through)) return null;
        return Bind(log);
    }

    internal ReplayTextRequest TraceCalculation(VisionWindowSource journal) =>
        Calculation != null && !Trace && Source != null && journal != null && !Source.SameWindow(journal)
            ? new(Target.Trace, null, From, Source, journal, Calculation) : null;
    internal ReplayTextRequest ReplaceSource(Input kind, VisionWindowSource picked)
    {
        if (Source == null || picked == null || Source.SameWindow(picked) || picked.SameWindow(Through)) return null;
        if (Destination == Target.Status && kind is Input.Selection or Input.ExplorerCode)
            return new(Target.Status, null, kind, picked);
        if (Trace ? Through == null : Calculation == null) return null;
        if (kind is not (Input.Selection or Input.ExplorerNumber) &&
            (kind != Input.Calculator || Calculation != null)) return null;
        return new(Destination, null, kind, picked, Through, Calculation);
    }
    internal ReplayTextRequest Follow(VisionWindowSource journal) =>
        TeachLink && Source != null && Term == null && journal != null && !Source.SameWindow(journal)
            ? new(Target.Trace, null, From, Source, journal) : throw new InvalidOperationException();
    internal static ReplayTextRequest Demonstration => new(Target.Teach, null);
    internal static ReplayTextRequest FieldExample => new(Target.TeachField, null);
    internal static ReplayTextRequest LiveLink(Input from, bool teach) =>
        from is Input.ExplorerNumber or Input.Calculator or Input.Selection
            ? new(teach ? Target.TeachLink : Target.Trace, null, from)
            : throw new ArgumentOutOfRangeException(nameof(from));
    internal bool UsesChoice => Status || FileCode || TeachLink || Destination is Target.Teach or Target.Preferred or Target.TeachField or Target.Trace ||
        Destination == Target.Count && From == Input.Selection;

    internal static bool Literal(string term) => term?.Length is >= 1 and <= 96 && term.Trim() == term &&
        !term.Any(c => c is '"' or '«' or '»' or '“' or '”' || char.IsControl(c) || char.IsSurrogate(c) ||
            char.GetUnicodeCategory(c) is UnicodeCategory.Format or UnicodeCategory.LineSeparator or UnicodeCategory.ParagraphSeparator);

    internal static ReplayTextRequest Parse(string text)
    {
        if (text == null || text.Length > 160) return null;
        text = text.Trim();
        var link = text.ToLowerInvariant() switch
        {
            "teach calculator link" or "покажу связь с калькулятором" =>
                LiveLink(Input.Calculator, true),
            "teach selection link" or "покажу связь с выделенным" =>
                LiveLink(Input.Selection, true),
            "teach explorer link" or "покажу связь с проводником" =>
                LiveLink(Input.ExplorerNumber, true),
            "trace explorer number" or "свяжи номер из проводника" =>
                LiveLink(Input.ExplorerNumber, false),
            "find explorer number" or "найди номер из проводника" =>
                new ReplayTextRequest(Target.Preferred, null, Input.ExplorerNumber),
            "count explorer number" or "посчитай совпадения номера из проводника" =>
                new ReplayTextRequest(Target.Count, null, Input.ExplorerNumber),
            "find file code" or "find explorer code" or "найди код из имени файла" or "найди код из проводника" =>
                new ReplayTextRequest(Target.Preferred, null, Input.ExplorerCode),
            "count file code" or "посчитай совпадения кода из проводника" =>
                new ReplayTextRequest(Target.Count, null, Input.ExplorerCode),
            "find file status" or "статус файла" or "найди статус файла" =>
                FileRecord(null),
            "find status for selection" or "найди статус по выделенному коду" =>
                new ReplayTextRequest(Target.Status, null, Input.Selection),
            "explain file status" or "объясни статус файла" =>
                new ReplayTextRequest(Target.ExplainStatus, null, Input.ExplorerCode),
            "explain selected code" or "объясни выделенный код" =>
                new ReplayTextRequest(Target.ExplainStatus, null, Input.Selection),
            "trace calculator result" or "проследи результат калькулятора" or "свяжи результат калькулятора" =>
                LiveLink(Input.Calculator, false),
            "trace selection" or "проследи выделенное" or "свяжи выделенное" =>
                LiveLink(Input.Selection, false),
            "find calculator result" or "find the calculator result" or "найди результат калькулятора" =>
                new ReplayTextRequest(Target.Preferred, null, Input.Calculator),
            "count calculator result" or "посчитай совпадения результата калькулятора" =>
                new ReplayTextRequest(Target.Count, null, Input.Calculator),
            "find selection" or "find selected text" or "найди выделенное" or "найди выделенный текст" =>
                new ReplayTextRequest(Target.Preferred, null, Input.Selection),
            "count selection" or "посчитай выделенное" =>
                new ReplayTextRequest(Target.Count, null, Input.Selection),
            _ => null
        };
        if (link != null) return link;
        int open = text.IndexOfAny(new[] { '"', '«', '“' });
        if (open < 1 || text[open - 1] != ' ' || text.Length - open is < 3 or > 98 ||
            text[text.Length - 1] != (text[open] == '«' ? '»' : text[open] == '“' ? '”' : '"')) return null;
        Target? goal = text.Substring(0, open - 1).ToLowerInvariant() switch
        {
            "count" or "count matches" or "посчитай" or "сколько раз" => Target.Count,
            "trace" or "свяжи" or "проследи" => Target.Trace,
            "teach link" or "покажу связь" => Target.TeachLink,
            "show" or "find" or "покажи" or "найди" => Target.Preferred,
            "show first" or "find first" or "покажи первое" or "найди первое" => Target.First,
            "show last" or "find last" or "покажи последнее" or "найди последнее" => Target.Last,
            _ => null
        };
        if (goal == null) return null;
        var term = text.Substring(open + 1, text.Length - open - 2);
        return Literal(term) ? new ReplayTextRequest(goal.Value, term) : null;
    }

    internal ReplayTextPlan Compose(ReplayAppMemory memory)
    {
        // An explicit code lookup has fixed boundaries and case. A general
        // editor preference cannot relax it or veto it.
        if (Explain && NeedsWindow) return null;
        if (FileCode || Status)
        {
            var status = Explain ? new ReplayTextRequest(Target.Status, null, From, Source) : this;
            return new ReplayTextPlan(status, true, true, Array.Empty<long>(), history: GuideHistory);
        }
        bool Relevant(ReplayAppAction action) => action is ReplayAppAction.MatchCase or ReplayAppAction.WholeWord;
        var input = memory.Entries.Where(e => Relevant(e.Action) ||
            e.Action == ReplayAppAction.Pair && e.Steps.All(s => Relevant(s.Action))).ToArray();
        bool? matchCase = null, whole = null;
        bool Accept(ReplayAppAction action, bool value)
        {
            ref bool? slot = ref (action == ReplayAppAction.MatchCase ? ref matchCase : ref whole);
            if (slot != null && slot != value) return false;
            slot = value;
            return true;
        }
        foreach (var lesson in input)
        {
            if (lesson.Steps == null)
            {
                if (!Accept(lesson.Action, lesson.Desired)) return null;
            }
            else foreach (var step in lesson.Steps)
                if (!Accept(step.Action, step.State.Value)) return null;
        }
        var evidence = input.Select(e => e.Revision).OrderBy(n => n).ToArray();
        if (GuideLesson == null) return new ReplayTextPlan(this, matchCase, whole, evidence);
        if (NeedsWindow) return null;
        var lookup = new ReplayTextRequest(Target.Trace, null, From, Source, Through, Calculation);
        var plan = new ReplayTextPlan(lookup, matchCase, whole, evidence, GuideLesson);
        return plan.EffectiveRules == ReplayLinkRule.None ? null : plan.UseAnswer(GuideHistory);
    }
}

internal sealed partial class ReplayTextPlan
{
    internal readonly ReplayTextRequest Request;
    readonly bool? matchCase, whole;
    readonly long[] evidence;
    internal readonly ReplayMatchChoice Choice;
    // This window belongs to the current request, never to the saved lesson.
    internal readonly VisionWindowSource History;
    internal bool CanUseAnswer => Answer != ReplayAnswer.None && History == null &&
        Request.Source != null && (Request.Through != null || Request.Status);
    internal bool TeachingField => Request.TeachLink || Request.Destination == ReplayTextRequest.Target.TeachField;
    internal bool Teaching => TeachingField || Request.Destination == ReplayTextRequest.Target.Teach;
    internal bool CountOnly => Request.Destination == ReplayTextRequest.Target.Count;
    internal bool Last => Request.Destination == ReplayTextRequest.Target.Last ||
        (Request.Destination == ReplayTextRequest.Target.Preferred || Request.Trace) && Choice?.Last == true;

    internal ReplayTextPlan(ReplayTextRequest request, bool? matchCase, bool? whole, long[] evidence,
        ReplayMatchChoice choice = null, VisionWindowSource history = null)
    { Request = request; this.matchCase = matchCase; this.whole = whole; this.evidence = evidence; Choice = choice; History = history; }

    internal ReplayTextPlan WithChoice(ReplayMatchChoice choice) => new(Request, matchCase, whole, evidence, choice, History);
    internal ReplayTextPlan Follow(VisionWindowSource journal, ReplayMatchChoice saved) =>
        new(Request.Follow(journal), matchCase, whole, evidence, saved);

    internal ReplayTextPlan UseAnswer(VisionWindowSource history) =>
        CanUseAnswer && history != null && !history.SameWindow(Request.Source) && !history.SameWindow(Request.Through) ?
            new(Request, matchCase, whole, evidence, Choice, history) : null;

    internal ReplayTextPlan ReviewHistory() => History == null ? null : new(Request, matchCase, whole, evidence, Choice);

    internal ReplayTextPlan TraceCalculation(VisionWindowSource journal) =>
        LearnedLink && Request.TraceCalculation(journal) is ReplayTextRequest trace
            ? new(trace, matchCase, whole, evidence, Choice) : null;

    // Keep the calculation or the lookup and its journal. The new input
    // needs a fresh read and a new preview.
    internal ReplayTextPlan ChangeInput(ReplayTextRequest.Input kind, VisionWindowSource picked)
    {
        var request = Request.ReplaceSource(kind, picked);
        if (request == null || picked.SameWindow(History)) return null;
        return new ReplayTextPlan(request, matchCase, whole, evidence, Choice, History);
    }

    internal bool ChoiceCurrent(string folder) =>
        (Request.Calculation == null || Request.Calculation.Same(new ReplayCalculationStore(folder).Load())) &&
        (!Request.UsesChoice || Choice != null && Choice.Same(new ReplayMatchStore(folder).Load()));

    internal bool Current(ReplayAppMemory memory)
    {
        var fresh = Request.Compose(memory);
        return fresh != null && fresh.matchCase == matchCase && fresh.whole == whole && fresh.evidence.SequenceEqual(evidence);
    }

    static bool Word(char c) => char.IsLetterOrDigit(c) || char.IsSurrogate(c) ||
        char.GetUnicodeCategory(c) is UnicodeCategory.NonSpacingMark or UnicodeCategory.SpacingCombiningMark or
            UnicodeCategory.EnclosingMark or UnicodeCategory.ConnectorPunctuation;

    // Count non-overlapping literal matches. A rejected fragment must not
    // consume the start of a later whole word.
    internal (int Count, int Offset, int Line) Locate(string text) => LocateValue(text, Request.Term);

    internal (int Count, int Offset, int Line) LocateValue(string text, string term)
    {
        if (!ReplayTextRequest.Literal(term)) throw new ArgumentException("Expected a literal.");
        return ExactOrder(term) is bool last ? Search(text, term, last, reference: true) : Search(text, term, Last);
    }

    // Code order belongs to live identifiers. It never tightens a free text
    // query, a calculation, a trace or an explicit option to ignore case.
    internal bool CanCorrectCode(string term) => (Request.FileCode || Request.From == ReplayTextRequest.Input.Selection) &&
        Request.Source != null && Request.Calculation == null && matchCase != false && whole != false &&
        Request.Destination is ReplayTextRequest.Target.Preferred or ReplayTextRequest.Target.Count or ReplayTextRequest.Target.Status &&
        ReplayReference.MixedCode(term);

    internal bool? ExactOrder(string term) => Request.FileCode || Request.Status ? Choice?.CodeLast ?? false :
        Choice?.CodeLast != null && CanCorrectCode(term) ? Choice.CodeLast : null;

    internal string DescribeValue(string term)
    {
        if (ExactOrder(term) is not bool last) return Description;
        string order = Choice?.CodeLast != null ? last ? "Learned last" : "Learned first" :
            Request.Status ? "Unique record required" : "First by default";
        return "Exact code · Match case on · Complete field · " + order + (History == null ? "" : " → unique explanation");
    }

    // Infer only an unambiguous edge. The demonstrated word never becomes
    // the next query, and a single occurrence cannot teach a preference.
    internal bool? DirectionOf(string text, int start, int length)
    {
        if (start < 0 || length is < 1 or > 96 || start > text.Length - length) return null;
        var term = text.Substring(start, length);
        if (!ReplayTextRequest.Literal(term)) return null;
        var first = Search(text, term, false);
        if (first.Count < 2) return null;
        if (first.Offset == start) return false;
        return Search(text, term, true).Offset == start ? true : null;
    }

    // A correction must point at the other end of this exact search. A
    // different repeated word on the same line cannot teach a preference.
    internal bool? CorrectionOf(string text, string term, int start, int length)
    {
        if (Request.Destination != ReplayTextRequest.Target.Preferred || Request.Source == null ||
            length != term.Length || start < 0 || start > text.Length - length || ExactOrder(term).HasValue) return null;
        var other = Search(text, term, !Last);
        return other.Count > 1 && other.Offset == start ? !Last : null;
    }

    // A middle literal can still be the first or last complete identifier.
    // Require two distinct exact hits. An ordinary endpoint alone supplies
    // no evidence for switching from text to codes.
    internal bool? CodeCorrection(string text, string term, int start, int length)
    {
        if (!CanCorrectCode(term) || length < 1 || start < 0 || start > text.Length - length) return null;
        if (Request.Status) return StatusCorrection(text, term, start, length);
        if (Request.Destination != ReplayTextRequest.Target.Preferred || length != term.Length ||
            !ReplayReference.Bounded(text, start, start + length) ||
            string.CompareOrdinal(text, start, term, 0, length) != 0) return null;
        if (ExactOrder(term) is bool last)
        {
            var other = Search(text, term, !last, reference: true);
            return other.Count > 1 && other.Offset == start ? !last : null;
        }
        if (Search(text, term, false).Offset == start || Search(text, term, true).Offset == start) return null;
        var first = Search(text, term, false, reference: true);
        if (first.Count < 2) return null;
        if (first.Offset == start) return false;
        return Search(text, term, true, reference: true).Offset == start ? true : null;
    }

    internal (int Count, int Offset, int Line) LocateReference(string text, string key) =>
        Search(text, key, DestinationLast, true);

    (int Count, int Offset, int Line) Search(string text, string term, bool last, bool reference = false, bool? word = null)
    {
        int count = 0, offset = -1;
        var comparison = reference || matchCase == true ? StringComparison.Ordinal : StringComparison.OrdinalIgnoreCase;
        // A whole numeric journal field uses column boundaries. A decimal
        // point or hyphen ends a word but can continue an amount or a code.
        // A drag over the last 36 must teach the same edge a calculation
        // would find, even if a later row contains 360 or 36.5.
        bool digits = term.All(c => c is >= '0' and <= '9');
        bool standalone = Request.Calculation != null || Request.Destination == ReplayTextRequest.Target.Teach && digits;
        bool numericField = !standalone && (Request.Trace || Request.TeachLink) && (word ?? whole) == true && digits;
        for (int i = 0; i <= text.Length - term.Length;)
        {
            int at = text.IndexOf(term, i, comparison);
            if (at < 0) break;
            int end = at + term.Length;
            if (reference || numericField ? !ReplayReference.Bounded(text, at, end) :
                standalone ? !ReplayCalculation.Standalone(text, at, end) :
                (word ?? whole) == true && (at > 0 && Word(text[at - 1]) || end < text.Length && Word(text[end])))
            { i = at + 1; continue; }
            if (count++ == 0 || last) offset = at;
            i = end;
        }
        return (count, offset, LineAt(text, offset));
    }

    static int LineAt(string text, int offset)
    {
        int line = offset < 0 ? 0 : 1;
        for (int i = 0; i < offset; i++)
            if (text[i] == '\r' || text[i] == '\n' && (i == 0 || text[i - 1] != '\r')) line++;
        return line;
    }

    internal string Description
    {
        get
        {
            string flag(bool? value) => value == null ? "off (default)" : value.Value ? "on" : "off";
            string source = evidence.Length == 0 ? "Literal search" : "From your lessons";
            string direction = Request.Destination != ReplayTextRequest.Target.Preferred && !Request.Trace ? "" :
                Choice?.Last == null ? " · First by default" : Last ? " · Learned last" : " · Learned first";
            if (Request.Calculation != null && !Request.Trace) return $"Learned {Request.Calculation.Label} · Standalone number{direction}";
            if (Request.Trace)
            {
                string rule = LearnedLink ? ReplayLink.Describe(EffectiveRules) :
                    $"{(Last ? "Last" : "First")} · Whole word {flag(whole)}";
                string record = Answer == ReplayAnswer.None ? direction : $" · {Answer} record → answer";
                return $"Lookup · {rule} · Case {flag(matchCase)}   →   Exact key{record}" +
                    (History == null ? "" : " → unique guide entry");
            }
            return $"{source} · Match case {flag(matchCase)} · Whole word {flag(whole)}{direction}";
        }
    }
}
