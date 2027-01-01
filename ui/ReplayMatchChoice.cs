using System.IO;

namespace ReflexCore.Studio;

// Match direction is independent of tabs, scroll and search filters.
// An older app-lesson reader must never see a direction in its v1 file.
internal sealed class ReplayMatchChoice
{
    public int Version { get; set; }
    public long Revision { get; set; }
    public bool? Last { get; set; }
    public int Examples { get; set; }

    internal bool Same(ReplayMatchChoice other) => other != null && Revision == other.Revision &&
        Last == other.Last && Examples == other.Examples;

    internal ReplayMatchChoice Update(bool? last)
    {
        if (Revision == long.MaxValue) throw new InvalidDataException();
        return new ReplayMatchChoice
        {
            Version = 1, Revision = Revision + 1, Last = last,
            Examples = last == null ? 0 : last == Last ? System.Math.Min(1000000, Examples + 1) : 1
        };
    }

    internal string Description => Last == null ? "No match preference" : (Last.Value ? "Last" : "First") +
        " match · " + ReplayTake.Count(Examples, "example");
}

internal sealed class ReplayMatchStore : ReplayLocalFile<ReplayMatchChoice>
{
    internal ReplayMatchStore(string folder) : base(folder, "replay-match-v1.bin", false) { }

    protected override void Validate(ReplayMatchChoice value)
    {
        if (value.Version != 1 || value.Revision < 1 || value.Examples < 0 || value.Examples > 1000000 ||
            value.Examples > value.Revision || value.Last.HasValue != (value.Examples > 0))
            throw new InvalidDataException();
    }

    internal ReplayMatchChoice Change(ReplayMatchChoice previous, bool? last)
    {
        if (!previous.Same(Load())) throw new IOException("Match preference changed.");
        var next = previous.Update(last);
        Save(next);
        return next;
    }
}
