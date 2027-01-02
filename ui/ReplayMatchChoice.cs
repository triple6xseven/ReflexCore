using System.IO;

namespace ReflexCore.Studio;

// Document lessons live outside the app-control store. Correcting a field
// keeps the match direction, and vice versa. A new revision expires a plan.
internal sealed class ReplayMatchChoice
{
    public int Version { get; set; }
    public long Revision { get; set; }
    public bool? Last { get; set; }
    public bool? CodeLast { get; set; }
    public int Examples { get; set; }
    public ReplayField Field { get; set; }
    public int FieldExamples { get; set; }
    public ReplayLinkRule Rules { get; set; }
    public ReplayAnswer Answer { get; set; }

    internal int Format => CodeLast.HasValue ? 4 : Answer != ReplayAnswer.None ? 3 : Rules != ReplayLinkRule.None ? 2 : 1;
    internal bool CanGuide => Field != ReplayField.None && Rules != ReplayLinkRule.None && Answer != ReplayAnswer.None;

    internal bool Same(ReplayMatchChoice other) => other != null && Revision == other.Revision &&
        Last == other.Last && CodeLast == other.CodeLast && Examples == other.Examples &&
        Field == other.Field && FieldExamples == other.FieldExamples &&
        Rules == other.Rules && Answer == other.Answer;

    ReplayMatchChoice Next()
    {
        if (Revision == long.MaxValue) throw new InvalidDataException();
        var next = (ReplayMatchChoice)MemberwiseClone();
        next.Revision++;
        return next;
    }

    internal ReplayMatchChoice Update(bool? last)
    {
        var next = Next();
        next.Last = last;
        next.Examples = last == null ? 0 : last == Last ? System.Math.Min(1000000, Examples + 1) : 1;
        next.Version = next.Format;
        return next;
    }

    internal ReplayMatchChoice WithCode(bool? last)
    {
        if (last == CodeLast) throw new InvalidDataException();
        var next = Next();
        next.CodeLast = last;
        next.Version = next.Format;
        return next;
    }

    internal ReplayMatchChoice WithField(ReplayField field)
    {
        var next = Next();
        next.Field = field;
        next.Answer = field == Field ? Answer : ReplayAnswer.None;
        next.Rules = field == Field ? Rules : ReplayLinkRule.None;
        next.FieldExamples = field == ReplayField.None ? 0 : field == Field ? System.Math.Min(1000000, FieldExamples + 1) : 1;
        next.Version = next.Format;
        return next;
    }

    internal ReplayMatchChoice WithAnswer(ReplayAnswer answer)
    {
        // A unique row was compatible with either order. A later demonstration
        // can resolve that tie, but cannot reverse an established preference.
        bool refine = Answer == ReplayAnswer.Only && answer is ReplayAnswer.First or ReplayAnswer.Last;
        if (Field == ReplayField.None || answer == Answer ||
            Answer != ReplayAnswer.None && answer != ReplayAnswer.None && !refine) throw new InvalidDataException();
        var next = Next();
        next.Answer = answer;
        next.Version = next.Format;
        return next;
    }

    internal string Description => Last == null ? "No match preference" : (Last.Value ? "Last" : "First") +
        " match · " + ReplayTake.Count(Examples, "example");
    internal string CodeDescription => CodeLast == null ? "" : (CodeLast.Value ? "Last" : "First") + " exact code";
}

internal sealed class ReplayMatchStore : ReplayLocalFile<ReplayMatchChoice>
{
    internal ReplayMatchStore(string folder) : base(folder, "replay-match-v1.bin", false) { }

    protected override void Validate(ReplayMatchChoice value)
    {
        if (value.Version != value.Format || !System.Enum.IsDefined(typeof(ReplayAnswer), value.Answer) ||
            value.Answer != ReplayAnswer.None && (value.Field == ReplayField.None || value.Revision < 2) ||
            (value.Rules & ~ReplayLinkRule.All) != 0 || value.Rules != ReplayLinkRule.None && value.Field == ReplayField.None ||
            value.Revision < 1 || value.Examples < 0 || value.Examples > 1000000 ||
            !System.Enum.IsDefined(typeof(ReplayField), value.Field) || value.FieldExamples is < 0 or > 1000000 ||
            (value.Field != ReplayField.None) != (value.FieldExamples > 0) ||
            value.Examples + value.FieldExamples + (value.Answer == ReplayAnswer.None ? 0 : 1) +
                (value.CodeLast.HasValue ? 1 : 0) > value.Revision ||
            value.Last.HasValue != (value.Examples > 0))
            throw new InvalidDataException();
    }

    internal ReplayMatchChoice Change(ReplayMatchChoice previous, bool? last) => Commit(previous, previous.Update(last));

    internal ReplayMatchChoice ChangeCode(ReplayMatchChoice previous, bool? last) => Commit(previous, previous.WithCode(last));

    internal ReplayMatchChoice ChangeField(ReplayMatchChoice previous, ReplayField field) =>
        Commit(previous, previous.WithField(field));

    internal ReplayMatchChoice LearnLink(ReplayTextPlan plan, ReplayField field, ReplayLinkRule rules)
    {
        if (!plan.Request.TeachLink || plan.Conflict(field, rules) != null ||
            field == ReplayField.None || (rules & ~ReplayLinkRule.All) != 0) throw new InvalidDataException();
        var previous = plan.Choice;
        var next = previous.WithField(field);
        next.Rules = plan.LearnedLink ? previous.Rules & rules : rules;
        next.Version = next.Format;
        return Commit(previous, next);
    }

    internal ReplayMatchChoice ChangeAnswer(ReplayMatchChoice previous, ReplayAnswer answer) =>
        Commit(previous, previous.WithAnswer(answer));

    ReplayMatchChoice Commit(ReplayMatchChoice previous, ReplayMatchChoice next)
    {
        if (!previous.Same(Load())) throw new IOException("Match preference changed.");
        Save(next);
        return next;
    }
}
