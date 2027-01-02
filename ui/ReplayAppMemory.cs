using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Web.Script.Serialization;

namespace ReflexCore.Studio;

// v1 stores these values as numbers. Append new actions without renumbering.
internal enum ReplayAppAction
{
    MatchCase, WholeWord, WrapSearch, Regex, Scroll, Position, PreviewTab, SettingsTab, HistoryTab, Pair,
    LeftmostTab, RightmostTab
}

internal sealed class ReplayAppStore : ReplayLocalFile<ReplayAppMemory>
{
    internal ReplayAppStore(string folder) : base(folder, "replay-apps-v1.bin", false) { }
    internal static ReplayLocalFile<ReplayAppMemory> For(string folder, bool navigation) =>
        navigation ? new ReplayNavigationStore(folder) : new ReplayAppStore(folder);

    protected override void Validate(ReplayAppMemory value)
    {
        value.Validate();
        if (value.Entries.Any(e => e.IsNavigation)) throw new InvalidDataException();
    }
}

// Older readers reject the whole v1 file on seeing an unfamiliar action or pair.
// Explicit navigation lessons have independent revisions and never cast votes.
internal sealed class ReplayNavigationStore : ReplayLocalFile<ReplayAppMemory>
{
    internal ReplayNavigationStore(string folder) : base(folder, "replay-navigation-v1.bin", false) { }

    protected override void Validate(ReplayAppMemory value)
    {
        value.Validate();
        if (value.Habits.Length != 0 || value.Entries.Length > ReplayAppMemory.NavigationLimit ||
            value.Entries.Any(e => !e.IsNavigation))
            throw new InvalidDataException();
    }
}

// The pair owns its evidence. Its steps cannot carry other lessons or statistics.
internal sealed class ReplayAppPart
{
    public ReplayAppAction Action { get; set; } = (ReplayAppAction)(-1);
    public bool? State { get; set; }

    internal ReplayAppPart Snapshot() => (ReplayAppPart)MemberwiseClone();
}

// Keep the goal and its evidence. A window, control or recording is never part of a lesson.
internal sealed class ReplayAppLesson
{
    public ReplayAppAction Action { get; set; } = (ReplayAppAction)(-1);
    public bool? State { get; set; }
    // Thousandths of the room left for this window to move along each axis.
    public int? Horizontal { get; set; }
    public int? Vertical { get; set; }
    public ReplayAppPart[] Steps { get; set; }
    public int Demonstrations { get; set; }
    public int Verified { get; set; }
    public int SuggestedVerifications { get; set; }
    internal int ManualVerifications => Verified - SuggestedVerifications;
    public long Revision { get; set; }

    // A missing value must not silently teach "off" or "top".
    internal bool Desired => State.Value;
    internal bool IsTabEdge => Action is ReplayAppAction.LeftmostTab or ReplayAppAction.RightmostTab;
    internal bool OpensSettings => Action == ReplayAppAction.Pair && Steps?.Length == 2 &&
        Steps[0]?.Action == ReplayAppAction.SettingsTab && Steps[0].State == true &&
        Steps[1]?.State != null && Search(Steps[1].Action);
    internal bool IsNavigation => IsTabEdge || OpensSettings;
    // Ordering, opening a page to find a setting, and placement are explicit goals.
    internal bool CanSuggest => !IsNavigation && Action != ReplayAppAction.Position;
    internal static bool Search(ReplayAppAction action) => action is ReplayAppAction.MatchCase or ReplayAppAction.WholeWord
        or ReplayAppAction.WrapSearch or ReplayAppAction.Regex;

    static bool ValidStep(ReplayAppAction action, bool? state) => action switch
    {
        ReplayAppAction.PreviewTab or ReplayAppAction.SettingsTab or ReplayAppAction.HistoryTab => state == true,
        _ => state.HasValue && (Search(action) || action == ReplayAppAction.Scroll)
    };

    internal bool ValidGoal => Action switch
    {
        ReplayAppAction.Position => Steps == null && State == null &&
            Horizontal is >= 0 and <= 1000 && Vertical is >= 0 and <= 1000,
        ReplayAppAction.Pair => State == null && Horizontal == null && Vertical == null &&
            Steps?.Length == 2 && Steps[0] != null && Steps[1] != null && Steps[0].Action != Steps[1].Action &&
            (OpensSettings || Search(Steps[0].Action) && Steps[0].State.HasValue &&
                ValidStep(Steps[1].Action, Steps[1].State)),
        _ => Steps == null && Horizontal == null && Vertical == null && (IsTabEdge ? State == true : ValidStep(Action, State))
    };

    // Reversing the step order makes a different recipe. Changing a value corrects this one.
    internal bool SameIntent(ReplayAppLesson other) => other != null && Action == other.Action &&
        (Action != ReplayAppAction.Pair ? Steps == null && other.Steps == null :
            Steps?.Length == 2 && other.Steps?.Length == 2 && Steps[0] != null && Steps[1] != null &&
            Steps[0].Action == other.Steps[0]?.Action && Steps[1].Action == other.Steps[1]?.Action);

    internal bool SameGoal(ReplayAppLesson other) => SameIntent(other) && State == other.State &&
        Horizontal == other.Horizontal && Vertical == other.Vertical && (Steps == null ||
            Steps[0].State == other.Steps[0].State && Steps[1].State == other.Steps[1].State);

    internal string Description => Action switch
    {
        ReplayAppAction.Position => ReplayAppPosition.Describe(Horizontal.Value, Vertical.Value),
        ReplayAppAction.Pair => string.Join(" → ", Steps.Select(step => Describe(step.Action, step.State.Value))),
        _ => Describe(Action, Desired)
    };

    internal static string Describe(ReplayAppAction action, bool desired)
    {
        string setting = desired ? " · on" : " · off";
        return action switch
        {
            ReplayAppAction.Scroll => desired ? "Scroll to bottom" : "Scroll to top",
            ReplayAppAction.MatchCase => "Match case" + setting,
            ReplayAppAction.WholeWord => "Whole word" + setting,
            ReplayAppAction.WrapSearch => "Wrap search" + setting,
            ReplayAppAction.Regex => "Regular expressions" + setting,
            ReplayAppAction.PreviewTab => "Open Preview",
            ReplayAppAction.SettingsTab => "Open Settings",
            ReplayAppAction.HistoryTab => "Open History",
            ReplayAppAction.LeftmostTab => "Open leftmost tab",
            ReplayAppAction.RightmostTab => "Open rightmost tab",
            _ => throw new InvalidDataException()
        };
    }

    public override string ToString() => Description;
    internal ReplayAppLesson Snapshot()
    {
        var copy = (ReplayAppLesson)MemberwiseClone();
        if (Steps != null) copy.Steps = Steps.Select(step => step.Snapshot()).ToArray();
        return copy;
    }
}

internal sealed class ReplayAppMemory
{
    const int Limit = 1000000;
    const int ProfileLimit = 12, VoteLimit = 3;
    internal const int NavigationLimit = 2 + 4; // Two tab edges and four options on Settings.
    // Nine original single goals and four search options followed by one of seven distinct actions.
    const int IntentLimit = 9 + 4 * 7 + NavigationLimit;

    internal sealed class Habit
    {
        public int Profile { get; set; }
        public long[] Votes { get; set; }
        internal long Majority => Votes.Length > 1 && Votes[0] == Votes[1] ? Votes[0] :
            Votes.Length == 3 && (Votes[2] == Votes[0] || Votes[2] == Votes[1]) ? Votes[2] : 0;
    }

    public int Version { get; set; } = 1;
    public long Sequence { get; set; }
    public ReplayAppLesson[] Entries { get; set; } = Array.Empty<ReplayAppLesson>();
    public Habit[] Habits { get; set; } = Array.Empty<Habit>();
    internal ReplayAppLesson[] Lessons => Entries.Select(e => e.Snapshot()).ToArray();
    ReplayAppLesson Find(ReplayAppLesson lesson) => lesson == null ? null :
        Entries.FirstOrDefault(e => e.Revision == lesson.Revision && e.SameGoal(lesson));
    internal bool Contains(ReplayAppLesson lesson) => Find(lesson) != null;

    // Two bits per visible state. Neither app identity nor window geometry enters a profile.
    // The order is part of the v1 file format.
    static readonly ReplayAppAction[] ProfileFields =
    {
        ReplayAppAction.MatchCase, ReplayAppAction.WholeWord, ReplayAppAction.WrapSearch, ReplayAppAction.Regex,
        ReplayAppAction.Scroll, ReplayAppAction.PreviewTab, ReplayAppAction.SettingsTab, ReplayAppAction.HistoryTab
    };
    internal static int MaskIndex(ReplayAppAction action) => Array.IndexOf(ProfileFields, action);

    static bool ValidProfile(int profile)
    {
        if (profile is < 1 or > ushort.MaxValue) return false;
        for (int i = 0; i < ProfileFields.Length; ++i)
            if (i != MaskIndex(ReplayAppAction.Scroll) && ((profile >> (2 * i)) & 3) == 3) return false;
        return true;
    }

    // Eligibility belongs to this window. A suggestion carries no new evidence.
    internal static ReplayAppLesson Recommend(IEnumerable<ReplayAppLesson> eligible)
    {
        if (eligible == null) return null;
        var top = eligible.Where(e => e != null && e.CanSuggest && e.ValidGoal &&
                e.Demonstrations > 0 && e.SuggestedVerifications >= 0 && e.Verified >= e.SuggestedVerifications)
            .OrderByDescending(e => e.ManualVerifications).ThenByDescending(e => e.Demonstrations).Take(2).ToArray();
        if (top.Length == 0 || top.Length == 2 && top[0].ManualVerifications == top[1].ManualVerifications &&
            top[0].Demonstrations == top[1].Demonstrations) return null;
        return top[0];
    }

    internal bool IsExact(ReplayAppLesson lesson, int profile) =>
        Habits.Any(h => h.Profile == profile && h.Majority == lesson.Revision);

    // Both choices must repeat with all other controls fixed. An absent
    // control needs two observed states. An unseen interior scroll position
    // needs both ends of the list. Never extrapolate to an unseen end.
    // A single dissenting vote at either step vetoes the projection.
    long ProjectSequence(int before, int after, long first, out ReplayAppAction? omitted)
    {
        omitted = null;
        if (Habits.Length < 4) return 0;
        long second = 0;
        foreach (var action in ProfileFields)
        {
            if (!ReplayAppLesson.Search(action) && action != ReplayAppAction.Scroll) continue;
            int shift = 2 * MaskIndex(action);
            int mask = 3 << shift;
            bool interior = action == ReplayAppAction.Scroll && (before & mask) == mask;
            if ((before & mask) != 0 && !interior) continue;
            int lastState = action == ReplayAppAction.Scroll && !interior ? 3 : 2;
            int supported = 0;
            for (int state = 1; state <= lastState; state++)
            {
                int extra = state << shift;
                var start = Habits.FirstOrDefault(h => h.Profile == ((before & ~mask) | extra));
                var end = Habits.FirstOrDefault(h => h.Profile == ((after & ~mask) | extra));
                if (start != null && start.Votes.Any(v => v != first)) return 0;
                if (end == null) continue;
                if (second == 0) second = end.Votes[0];
                if (end.Votes.Any(v => v != second)) return 0;
                if (start?.Votes.Length >= 2 && end.Votes.Length >= 2) supported++;
            }
            if (supported >= 2) omitted = action;
        }
        return omitted.HasValue ? second : 0;
    }

    internal ReplayAppLesson FollowUp(ReplayAppLesson first, int profile, out int intermediate) =>
        FollowUp(first, profile, out intermediate, out _);

    internal ReplayAppLesson FollowUp(ReplayAppLesson first, int profile, out int intermediate,
        out ReplayAppAction? omitted)
    {
        intermediate = 0;
        omitted = null;
        if (first == null || !ReplayAppLesson.Search(first.Action) ||
            !ValidProfile(profile) || !Contains(first)) return null;

        long Repeated(int view)
        {
            var votes = Habits.FirstOrDefault(h => h.Profile == view)?.Votes;
            return votes is { Length: >= 2 } && votes.All(v => v == votes[0]) ? votes[0] : 0;
        }
        static bool Pending(ReplayAppLesson option, int view) =>
            ((view >> (2 * MaskIndex(option.Action))) & 3) == (option.Desired ? 1 : 2);

        if (!Pending(first, profile)) return null;
        // The two visible states are 01 and 10. Only flip the chosen field.
        int nextView = profile ^ (3 << (2 * MaskIndex(first.Action)));
        long revision;
        if (Habits.Any(h => h.Profile == profile || h.Profile == nextView))
        {
            if (Repeated(profile) != first.Revision) return null;
            revision = Repeated(nextView);
        }
        else revision = ProjectSequence(profile, nextView, first.Revision, out omitted);
        if (revision == 0) return null;
        var next = Entries.FirstOrDefault(e => e.Revision == revision);
        if (next == null || next.Action == first.Action || !ReplayAppLesson.Search(next.Action) ||
            !Pending(next, nextView)) return null;
        // Leave an explicitly taught order (or a correction) in charge.
        if (Entries.Any(e => e.Steps != null && e.Steps.Any(s => s.Action == first.Action) &&
            e.Steps.Any(s => s.Action == next.Action))) return null;
        intermediate = nextView;
        return next.Snapshot();
    }

    // New controls may be present. A changed visible state rules out the
    // comparison. Missing controls need independent evidence instead.
    static int MissingFields(int example, int target, out ReplayAppAction? omitted)
    {
        int count = 0;
        omitted = null;
        for (int i = 0; i < ProfileFields.Length; ++i)
        {
            int field = 3 << (2 * i);
            if ((example & field) == 0 || ((example ^ target) & field) == 0) continue;
            if ((target & field) != 0) return -1;
            omitted = ProfileFields[i];
            count++;
        }
        return count;
    }

    // Both settings must have been available in both views. Other eligible
    // lessons can contradict a preference, even when they are two-step goals.
    bool TryTransfer(ReplayAppLesson[] eligible, int profile, out ReplayAppLesson choice,
        out ReplayAppAction? omitted)
    {
        choice = null;
        omitted = null;
        if (profile == 0 || eligible.Count(o => ReplayAppLesson.Search(o.Action)) < 2) return false;
        // Only a majority can establish a contrast. Until a view has one,
        // its independent votes can still contradict a proposed transfer.
        var known = Habits.SelectMany(h => eligible
            .Where(o => h.Majority == 0 ? h.Votes.Contains(o.Revision) : o.Revision == h.Majority)
            .Select(o => (h.Profile, Lesson: o, Decided: h.Majority != 0))).ToArray();
        var settings = known.Where(h => h.Decided && ReplayAppLesson.Search(h.Lesson.Action) &&
            ((profile >> (MaskIndex(h.Lesson.Action) * 2)) & 3) == (h.Lesson.Desired ? 1 : 2)).ToArray();
        static int Mask(ReplayAppAction action) => 3 << (MaskIndex(action) * 2);
        bool compared = false;
        foreach (var example in settings)
        {
            int count = MissingFields(example.Profile, profile, out var absent);
            if (count < 0) continue;
            int missing = absent.HasValue ? Mask(absent.Value) : 0;
            for (int shift = 0; shift < 16; shift += 2)
            {
                int field = 3 << shift;
                if (((profile ^ example.Profile) & field) != 0) continue;
                foreach (var other in settings)
                {
                    if (other.Lesson == example.Lesson || ((other.Profile ^ example.Profile) & ~field) != 0) continue;
                    int options = Mask(example.Lesson.Action) | Mask(other.Lesson.Action);
                    if ((field & options) != 0 || ((profile ^ example.Profile) & options) != 0) continue;
                    // This view has a meaningful contrast. If too little survives,
                    // abstain instead of letting global popularity break the tie.
                    compared = true;
                    if (count > 1) continue;
                    // Dropping a field takes two independently supported contrasts.
                    // When that field changed state, both choices had to repeat
                    // with every other field held fixed. One coincidence cannot
                    // establish that a search or navigation option was irrelevant.
                    if (missing != 0 && !settings.Any(a =>
                        a.Lesson == example.Lesson && a.Profile != example.Profile && (a.Profile & missing) != 0 &&
                        ((a.Profile ^ example.Profile) & ~missing) == 0 &&
                        settings.Any(b => b.Lesson == other.Lesson &&
                            b.Profile == ((other.Profile & ~missing) | (a.Profile & missing))))) continue;
                    // A conflicting comparison blocks even a popular global default.
                    if (known.Any(h => h.Lesson != example.Lesson && ((h.Profile ^ profile) & (field | options)) == 0) ||
                        choice != null && choice != example.Lesson)
                    { choice = null; omitted = null; return true; }
                    if (choice == null || !absent.HasValue) omitted = absent;
                    choice = example.Lesson;
                }
            }
        }
        return compared;
    }

    internal ReplayAppLesson Choose(IEnumerable<ReplayAppLesson> eligible, int profile, out bool familiar) =>
        ChooseForPreview(eligible, profile, out familiar, out _);

    internal ReplayAppLesson ChooseForPreview(IEnumerable<ReplayAppLesson> eligible, int profile,
        out bool familiar, out ReplayAppAction? omitted)
    {
        familiar = false;
        omitted = null;
        if (eligible == null || profile != 0 && !ValidProfile(profile)) return null;
        // The panel retains its objects while the store can gain newer counts.
        var choices = eligible.Select(item => (Item: item, Current: Find(item)))
            .Where(c => c.Current != null && c.Current.CanSuggest).ToArray();
        var exact = Habits.FirstOrDefault(h => h.Profile == profile);
        if (exact != null)
        {
            var winner = choices.FirstOrDefault(c => c.Current.Revision == exact.Majority).Item;
            if (winner != null) { familiar = true; return winner; }
            if (choices.Count(c => exact.Votes.Contains(c.Current.Revision)) > 1) return null;
        }
        // A first local vote can agree with a transfer or block it.
        if (TryTransfer(choices.Select(c => c.Item).ToArray(), profile, out var transfer, out omitted))
        {
            familiar = transfer != null;
            return transfer;
        }
        if (exact == null && choices.Length > 1)
            foreach (var (item, _) in choices)
            {
                var next = FollowUp(item, profile, out _, out var missing);
                if (next == null || !missing.HasValue || !choices.Any(c => c.Current.Revision == next.Revision)) continue;
                omitted = missing;
                familiar = true;
                return item;
            }
        var best = Recommend(choices.Select(c => c.Current));
        return choices.FirstOrDefault(c => c.Current == best).Item;
    }

    internal void Validate()
    {
        if (Version != 1 || Sequence < 0 || Entries == null || Entries.Length > IntentLimit ||
            Habits == null || Habits.Length > ProfileLimit)
            throw new InvalidDataException();
        long previous = Sequence;
        for (int i = 0; i < Entries.Length; ++i)
        {
            var e = Entries[i];
            if (e == null || !e.ValidGoal ||
                e.Demonstrations is < 1 or > Limit || e.Verified is < 0 or > Limit ||
                e.SuggestedVerifications < 0 || e.SuggestedVerifications > e.Verified ||
                !e.CanSuggest && e.SuggestedVerifications > 0 ||
                e.Revision < e.Demonstrations || e.Revision > previous)
                throw new InvalidDataException();
            for (int j = 0; j < i; ++j)
                if (e.SameIntent(Entries[j])) throw new InvalidDataException();
            previous = e.Revision - 1;
        }
        var seen = new HashSet<int>();
        foreach (var habit in Habits)
            if (habit == null || !ValidProfile(habit.Profile) || !seen.Add(habit.Profile) ||
                habit.Votes == null || habit.Votes.Length is < 1 or > VoteLimit)
                throw new InvalidDataException();
        foreach (var votes in Habits.SelectMany(h => h.Votes).GroupBy(v => v))
        {
            var lesson = Entries.FirstOrDefault(e => e.Revision == votes.Key);
            if (lesson == null || !lesson.CanSuggest ||
                votes.Count() > lesson.ManualVerifications + lesson.Demonstrations)
                throw new InvalidDataException();
        }
    }

    internal ReplayAppLesson Teach(ReplayAppAction action, bool desired, int profile = 0) =>
        Remember(new ReplayAppLesson { Action = action, State = desired }, profile);

    internal ReplayAppLesson TeachPosition(int horizontal, int vertical) =>
        Remember(new ReplayAppLesson { Action = ReplayAppAction.Position, Horizontal = horizontal, Vertical = vertical });

    internal ReplayAppLesson TeachPair(ReplayAppAction first, bool initial, ReplayAppAction second, bool final, int profile = 0) =>
        Remember(new ReplayAppLesson
        {
            Action = ReplayAppAction.Pair,
            Steps = new[]
            {
                new ReplayAppPart { Action = first, State = initial },
                new ReplayAppPart { Action = second, State = final }
            }
        }, profile);

    ReplayAppLesson Remember(ReplayAppLesson lesson, int profile = 0)
    {
        if (!lesson.ValidGoal || Sequence == long.MaxValue || profile != 0 && !ValidProfile(profile))
            throw new InvalidDataException();
        var previous = Entries.FirstOrDefault(lesson.SameIntent);
        var old = lesson.SameGoal(previous) ? previous : null;
        lesson.Revision = ++Sequence;
        lesson.Demonstrations = Math.Min(Limit, (old?.Demonstrations ?? 0) + 1);
        lesson.Verified = old?.Verified ?? 0;
        lesson.SuggestedVerifications = old?.SuggestedVerifications ?? 0;
        if (previous != null) UpdateVotes(previous.Revision, old == null ? 0 : lesson.Revision);
        Entries = new[] { lesson }.Concat(Entries.Where(e => e != previous)).ToArray();
        Vote(lesson, profile);
        return lesson.Snapshot();
    }

    void UpdateVotes(long previous, long replacement)
    {
        foreach (var habit in Habits)
            habit.Votes = habit.Votes.Select(v => v == previous ? replacement : v).Where(v => v != 0).ToArray();
        Habits = Habits.Where(h => h.Votes.Length != 0).ToArray();
    }

    // The UI can reload between review and completion. Even an off/on reversal
    // or a forgotten and retaught goal must not inherit an older approval.
    ReplayAppLesson Current(ReplayAppLesson lesson) => Find(lesson) ??
        throw new InvalidDataException("This lesson changed. Select it again.");

    internal void Confirm(ReplayAppLesson lesson, int profile = 0, bool suggested = false)
    {
        var entry = Current(lesson);
        if (suggested && !entry.CanSuggest || profile != 0 && !ValidProfile(profile))
            throw new InvalidDataException();
        if (entry.Verified == Limit) return;
        entry.Verified++;
        if (suggested) { entry.SuggestedVerifications++; return; }
        Vote(entry, profile);
    }

    // Both observed demonstrations and deliberate manual choices count.
    // An accepted suggestion, a partial change or a preview never votes.
    void Vote(ReplayAppLesson entry, int profile)
    {
        if (profile == 0 || !entry.CanSuggest) return;
        var votes = Habits.FirstOrDefault(h => h.Profile == profile)?.Votes ?? Array.Empty<long>();
        var latest = new Habit
        {
            Profile = profile, Votes = new[] { entry.Revision }.Concat(votes).Take(VoteLimit).ToArray()
        };
        Habits = new[] { latest }.Concat(Habits.Where(h => h.Profile != profile)).Take(ProfileLimit).ToArray();
    }

    internal void Forget(ReplayAppLesson lesson)
    {
        var entry = Current(lesson);
        UpdateVotes(entry.Revision, 0);
        Entries = Entries.Where(e => e != entry).ToArray();
    }

    internal static void SelfTest()
    {
        static void Check(bool ok)
        {
            if (!ok) throw new InvalidOperationException("Replay app memory check failed.");
        }
        static void Reject(Action change)
        {
            try { change(); }
            catch (InvalidDataException) { return; }
            throw new InvalidOperationException("Invalid Replay lesson accepted.");
        }
        var memory = new ReplayAppMemory();
        var first = memory.Teach(ReplayAppAction.MatchCase, true);
        Check(first.ToString() == "Match case · on");
        var scroll = memory.Teach(ReplayAppAction.Scroll, false);
        var json = new JavaScriptSerializer();
        string saved = json.Serialize(memory);
        Check(!saved.Contains("Description") && !saved.Contains("Desired"));
        memory = json.Deserialize<ReplayAppMemory>(saved);
        memory.Validate();
        memory.Confirm(first);
        var repeated = memory.Teach(first.Action, true);
        Check(memory.Lessons.Length == 2 && memory.Lessons[0].Action == first.Action &&
            repeated.Demonstrations == 2 && repeated.Verified == 1 && memory.Lessons[1].Description == "Scroll to top");
        var changed = memory.Teach(first.Action, false);
        Check(!changed.Desired && changed.Demonstrations == 1 && changed.Verified == 0);
        Reject(() => memory.Confirm(repeated));
        memory.Forget(scroll);
        memory.Teach(scroll.Action, false);
        Reject(() => memory.Forget(scroll));
        memory.Validate();
        memory.Entries[1].Action = scroll.Action;
        Reject(memory.Validate);
        memory.Entries[1].Action = first.Action;
        memory.Entries[1].State = null;
        Reject(memory.Validate);

        // A v1 scroll lesson written before positions existed has neither axis.
        memory = json.Deserialize<ReplayAppMemory>(
            @"{""Version"":1,""Sequence"":1,""Entries"":[{""Action"":4,""State"":false,""Revision"":1,""Demonstrations"":1}]}");
        memory.Validate();
        Check(memory.Lessons.Single().Description == "Scroll to top" && memory.Lessons[0].Steps == null);
        Reject(() => memory.Teach(ReplayAppAction.Position, true));
        Reject(() => memory.TeachPosition(-1, 0));
        Reject(() => memory.TeachPosition(0, 1001));
        var position = memory.TeachPosition(0, 1000);
        memory = json.Deserialize<ReplayAppMemory>(json.Serialize(memory));
        memory.Validate();
        Check(memory.Contains(position) && memory.Lessons[0].State == null &&
            memory.Lessons[0].ToString() == ReplayAppPosition.Describe(0, 1000));
        memory.Confirm(position);
        var same = memory.TeachPosition(0, 1000);
        Check(same.Demonstrations == 2 && same.Verified == 1 && !memory.Contains(position));
        var moved = memory.TeachPosition(600, 1000);
        Check(moved.Demonstrations == 1 && moved.Verified == 0 && memory.Lessons.Length == 2);
        moved.Vertical = 900;
        Check(!memory.Contains(moved));
        Reject(() => memory.Confirm(moved));
        memory.Entries[0].State = true;
        Reject(memory.Validate);
        memory.Entries[0].State = null;
        memory.Entries[1].Horizontal = 0;
        Reject(memory.Validate);

        memory = new ReplayAppMemory();
        foreach (ReplayAppAction kind in Enum.GetValues(typeof(ReplayAppAction)))
        {
            ReplayAppLesson Show() => kind switch
            {
                ReplayAppAction.Position => memory.TeachPosition(500, 500),
                ReplayAppAction.Pair => memory.TeachPair(ReplayAppAction.MatchCase, true, ReplayAppAction.WholeWord, true),
                _ => memory.Teach(kind, true)
            };
            var stale = Show();
            memory.Forget(stale);
            var fresh = Show();
            Check(!memory.Contains(stale) && memory.Contains(fresh));
            Reject(() => memory.Confirm(stale));
            Reject(() => memory.Forget(stale));
        }
        memory.Validate();

        // Hold the candidate set fixed. Only demonstrations and verified changes can move the lead.
        foreach (var tab in new[] { ReplayAppAction.PreviewTab, ReplayAppAction.SettingsTab, ReplayAppAction.HistoryTab })
            Reject(() => memory.Teach(tab, false));
        Check(Recommend(Array.Empty<ReplayAppLesson>()) == null);
        memory.Confirm(memory.Lessons.Single(e => e.Action == ReplayAppAction.Position));
        foreach (var edge in memory.Lessons.Where(e => e.IsTabEdge))
        {
            Reject(() => memory.Teach(edge.Action, false));
            Reject(() => memory.TeachPair(ReplayAppAction.MatchCase, true, edge.Action, true));
            memory.Confirm(edge, 5);
            Check(Recommend(new[] { edge }) == null && memory.Habits.Length == 0);
        }
        foreach (var manual in memory.Entries.Where(e => !e.CanSuggest))
        {
            Reject(() => memory.Confirm(manual, 5, suggested: true));
            Check(manual.Verified == 1 && manual.SuggestedVerifications == 0);
            manual.SuggestedVerifications = 1;
            Reject(memory.Validate);
            manual.SuggestedVerifications = 0;
        }
        Check(Recommend(memory.Lessons) == null);
        memory.Teach(ReplayAppAction.PreviewTab, true);
        var candidates = memory.Lessons;
        var preview = candidates.Single(e => e.Action == ReplayAppAction.PreviewTab);
        Check(Recommend(candidates) == preview && Recommend(candidates.Reverse()) == preview);
        var option = candidates.Single(e => e.Action == ReplayAppAction.MatchCase);
        memory.Confirm(option);
        string learned = json.Serialize(memory);
        memory = json.Deserialize<ReplayAppMemory>(learned);
        memory.Validate();
        Check(Recommend(memory.Lessons)?.Action == option.Action && Recommend(memory.Lessons)?.Verified == 1);
        Check(json.Serialize(memory) == learned);
        memory.Teach(option.Action, false);
        Check(Recommend(memory.Lessons)?.Description == "Open Preview");

        // A pair survives a v1 round trip and a correction of an independent single step.
        var pair = memory.Lessons.Single(e => e.Action == ReplayAppAction.Pair);
        Check(pair.Description == "Match case · on → Whole word · on" && pair.State == null &&
            pair.Horizontal == null && pair.Vertical == null);
        memory.Confirm(pair);
        var twice = memory.TeachPair(ReplayAppAction.MatchCase, true, ReplayAppAction.WholeWord, true);
        Check(twice.Demonstrations == 2 && twice.Verified == 1 && !memory.Contains(pair));
        twice.Steps[1].State = false;
        Check(!memory.Contains(twice) && memory.Lessons[0].Steps[1].State == true);
        Reject(() => memory.Confirm(twice));
        var reverse = memory.TeachPair(ReplayAppAction.WholeWord, true, ReplayAppAction.MatchCase, true);
        Check(reverse.Demonstrations == 1 && reverse.Verified == 0 && !reverse.SameIntent(twice) &&
            memory.Lessons.Count(e => e.Action == ReplayAppAction.Pair) == 2);
        var correction = memory.TeachPair(ReplayAppAction.MatchCase, false, ReplayAppAction.WholeWord, true);
        Check(correction.SameIntent(pair) && !correction.SameGoal(pair) && correction.Verified == 0 &&
            correction.Demonstrations == 1 && memory.Contains(reverse) &&
            memory.Lessons.Count(e => e.Action == ReplayAppAction.Pair) == 2);
        var single = memory.Lessons.Single(e => e.Action == ReplayAppAction.MatchCase);
        Check(!single.Desired && single.Steps == null && single.Verified == 0 && single.Demonstrations == 1);
        Check(memory.TeachPair(single.Action, false, ReplayAppAction.Scroll, false).Description ==
            "Match case · off → Scroll to top");
        var tabPair = memory.TeachPair(ReplayAppAction.Regex, true, ReplayAppAction.HistoryTab, true);
        Check(tabPair.Description == "Regular expressions · on → Open History");
        Reject(() => memory.Teach(ReplayAppAction.Pair, true));
        Reject(() => memory.TeachPair(single.Action, false, single.Action, true));
        Reject(() => memory.TeachPair(ReplayAppAction.Scroll, true, single.Action, false));
        Reject(() => memory.TeachPair(single.Action, true, ReplayAppAction.SettingsTab, false));
        Reject(() => memory.TeachPair(single.Action, true, ReplayAppAction.Position, true));
        Reject(() => memory.TeachPair(single.Action, true, ReplayAppAction.Pair, true));
        memory.Validate();
        Check(memory.Contains(tabPair));
        var broken = memory.Entries[0];
        broken.State = false;
        Reject(memory.Validate);
        broken.State = null;
        broken.Steps[0].State = null;
        Reject(memory.Validate);
        broken.Steps = new[] { tabPair.Steps[0] };
        Reject(memory.Validate);
        memory.Entries[0] = tabPair;
        var other = memory.Entries[1];
        var originalSteps = other.Steps;
        other.Steps = tabPair.Snapshot().Steps;
        other.Steps[0].State = false;
        Reject(memory.Validate);
        other.Steps = originalSteps;
        var storedSingle = memory.Entries.Single(e => e.Action == single.Action);
        storedSingle.Steps = tabPair.Steps;
        Reject(memory.Validate);
        storedSingle.Steps = null;

        var kinds = Enum.GetValues(typeof(ReplayAppAction)).Cast<ReplayAppAction>().ToArray();
        const ReplayAppAction settings = ReplayAppAction.SettingsTab;
        Reject(() => memory.TeachPair(settings, false, single.Action, true));
        foreach (var otherAction in kinds.Where(a => !ReplayAppLesson.Search(a)))
        {
            Reject(() => memory.TeachPair(settings, true, otherAction, true));
            if (otherAction != settings) Reject(() => memory.TeachPair(otherAction, true, single.Action, true));
        }
        foreach (var a in kinds.Where(ReplayAppLesson.Search))
        {
            foreach (var b in kinds.Where(b => b != a && MaskIndex(b) >= 0))
                memory.TeachPair(a, true, b, true);
            var opened = memory.TeachPair(settings, true, a, false, 5);
            Check(opened.OpensSettings && opened.IsNavigation && !opened.IsTabEdge && !opened.CanSuggest &&
                Recommend(new[] { opened }) == null && memory.Choose(new[] { opened }, 5, out _) == null);
        }
        memory.Validate();
        var full = json.Deserialize<ReplayAppMemory>(json.Serialize(memory));
        full.Validate();
        Check(full.Version == 1 && full.Entries.Length == IntentLimit && memory.Lessons.All(full.Contains));
        Check(full.Entries.Count(e => e.IsNavigation) == NavigationLimit);
        var navigation = full.Entries[0];
        navigation.Steps[1].State = null;
        Reject(full.Validate);
        navigation.Steps[1].State = false;
        full.Forget(full.Entries[0]);
        Check(full.Entries.Length == IntentLimit - 1 && full.Entries.All(memory.Contains));
        CheckHabits(Check, Reject);
        CheckFollowUp(Check);
    }

    static void CheckFollowUp(Action<bool> check)
    {
        const int initial = 5, afterCase = 6; // Both off, then only Match case on.
        var m = new ReplayAppMemory();
        var a = m.Teach(ReplayAppAction.MatchCase, true, initial);
        var b = m.Teach(ReplayAppAction.WholeWord, true, afterCase);
        m.Confirm(a, initial, suggested: true);
        m.Confirm(b, afterCase, suggested: true);
        check(m.FollowUp(a, initial, out _) == null);
        m.Confirm(a, initial);
        check(m.FollowUp(a, initial, out _) == null);
        m.Confirm(b, afterCase);
        check(m.FollowUp(a, initial, out var view)?.Revision == b.Revision && view == afterCase);
        check(m.FollowUp(a, initial | 16, out _) == null && m.FollowUp(a, 0, out _) == null);
        var pair = m.TeachPair(b.Action, true, a.Action, false);
        check(m.FollowUp(a, initial, out _) == null);
        m.Forget(pair);
        var correction = m.Teach(b.Action, true, initial);
        check(m.IsExact(a, initial) && m.FollowUp(a, initial, out _) == null);
        m.Forget(correction);
        check(m.FollowUp(a, initial, out _) == null);
        m.Validate();

        foreach (var (field, other, target) in new[]
        {
            (ReplayAppAction.WrapSearch, 2, 0), (ReplayAppAction.Scroll, 3, 0),
            (ReplayAppAction.Scroll, 2, 3)
        })
        {
            int shift = 2 * MaskIndex(field);
            int low = 1 << shift, high = other << shift;
            int before = initial | (target << shift), after = afterCase | (target << shift);
            var user = new ReplayAppMemory();
            a = user.Teach(ReplayAppAction.MatchCase, true, initial | low);
            b = user.Teach(ReplayAppAction.WholeWord, true, afterCase | low);
            user.Confirm(a, initial | low);
            user.Confirm(b, afterCase | low);
            check(user.Choose(user.Lessons, before, out _) == null);
            user.Confirm(a, initial | high);
            user.Confirm(a, initial | high);
            user.Confirm(b, afterCase | high);
            user.Confirm(b, afterCase | high, suggested: true);
            check(user.FollowUp(a, before, out _) == null);
            user.Confirm(b, afterCase | high);
            check(user.ChooseForPreview(user.Lessons, before, out bool known, out var omitted)?.Revision == a.Revision &&
                known && omitted == field && user.FollowUp(a, before, out view)?.Revision == b.Revision && view == after);
            check(user.FollowUp(a, before | 64, out _) == null);
            if (other == 3) check(user.FollowUp(a, initial | (2 << shift), out _) == null);
            user.Confirm(b, target == 3 ? before : initial | low);
            check(user.FollowUp(a, before, out _) == null);
            user.Validate();
        }
    }

    static void CheckHabits(Action<bool> check, Action<Action> reject)
    {
        var taught = new ReplayAppMemory();
        taught.Teach(ReplayAppAction.MatchCase, true, 5);
        taught.Teach(ReplayAppAction.WholeWord, true, 261);
        taught.Teach(ReplayAppAction.MatchCase, true, 5);
        taught.Teach(ReplayAppAction.WholeWord, true, 261);
        var json = new JavaScriptSerializer { RecursionLimit = 12 };
        taught = json.Deserialize<ReplayAppMemory>(json.Serialize(taught));
        taught.Validate();
        check(taught.Choose(taught.Lessons, 5, out var compact)?.Action == ReplayAppAction.MatchCase && compact);
        check(taught.Choose(taught.Lessons, 261, out var list)?.Action == ReplayAppAction.WholeWord && list);
        check(taught.Choose(taught.Lessons, 517, out _) == null && taught.Lessons.All(e => e.Verified == 0));
        // The extra setting wins globally, but its examples offered neither original choice.
        var wrap = taught.Teach(ReplayAppAction.WrapSearch, true, 16);
        taught.Confirm(wrap, 16);
        check(taught.Choose(taught.Lessons, 21, out compact)?.Action == ReplayAppAction.MatchCase && compact);
        check(taught.Choose(taught.Lessons, 277, out list)?.Action == ReplayAppAction.WholeWord && list);
        var both = taught.TeachPair(ReplayAppAction.MatchCase, true, ReplayAppAction.WholeWord, true, 21);
        taught.Confirm(both, 21);
        check(taught.Choose(taught.Lessons, 21, out compact)?.Action == ReplayAppAction.Pair && compact);
        check(taught.Choose(taught.Lessons, 1045, out compact) == null && !compact);
        taught.Validate();

        var memory = new ReplayAppMemory();
        var a = memory.Teach(ReplayAppAction.MatchCase, true);
        var b = memory.Teach(ReplayAppAction.WholeWord, true);
        var candidates = new[] { a, b };
        const int profile = 5, other = 5 | (3 << 8); // Same search options, scroll position differs.
        ReplayAppLesson Pick(int key, bool expected)
        {
            var lesson = memory.Choose(candidates, key, out bool familiar);
            check(familiar == expected);
            return lesson;
        }

        memory.Confirm(memory.TeachPosition(300, 700), profile);
        memory.Confirm(a);
        memory.Confirm(a);
        memory.Confirm(a);
        check(memory.Habits.Length == 0 && Pick(profile, false) == a);
        memory.Confirm(b, profile);
        check(Pick(profile, false) == a);
        memory.Confirm(b, profile);
        check(Pick(profile, true) == b && Pick(other, false) == a);
        check(memory.Choose(new[] { a }, profile, out var limited) == a && !limited);
        memory.Confirm(b, profile, suggested: true);
        memory.Confirm(b, profile, suggested: true);
        memory = json.Deserialize<ReplayAppMemory>(json.Serialize(memory));
        memory.Validate();
        check(memory.Current(b).Verified == 4 && memory.Current(b).ManualVerifications == 2 &&
            memory.Habits.Single().Votes.Length == 2 && Pick(profile, true) == b && Pick(0, false) == a);
        candidates[1] = memory.Teach(b.Action, true);
        check(Pick(profile, true) == candidates[1] && Pick(other, false) == a);
        memory.Confirm(a, profile);
        check(Pick(profile, true) == candidates[1]);
        memory.Confirm(a, profile);
        check(Pick(profile, true) == a && memory.Habits.Single().Votes.Length == 3);
        candidates[0] = memory.Teach(a.Action, false);
        check(Pick(profile, false) == candidates[1] && memory.Habits.Single().Votes.Length == 1);
        memory.Forget(candidates[1]);
        check(memory.Habits.Length == 0 && Pick(profile, false) == candidates[0]);

        var pair = memory.TeachPair(ReplayAppAction.MatchCase, true, ReplayAppAction.Scroll, true);
        for (int i = 0; i <= ProfileLimit; ++i)
            memory.Confirm(pair, 1 | (i % 3 << 2) | (i / 3 % 3 << 4) | (i / 9 << 6) | (1 << 8));
        memory.Validate();
        check(memory.Habits.Length == ProfileLimit && memory.Habits.All(h => h.Profile != 257));
        reject(() => memory.Confirm(pair, 3));
        var habit = memory.Habits[0];
        int saved = habit.Profile;
        foreach (int bad in new[] { 0, 65536, 3 << 14, memory.Habits[1].Profile })
        {
            habit.Profile = bad;
            reject(memory.Validate);
        }
        habit.Profile = saved;
        habit.Votes = new[] { pair.Revision + 1 };
        reject(memory.Validate);
        habit.Votes = new[] { pair.Revision, pair.Revision, pair.Revision, pair.Revision };
        reject(memory.Validate);
    }
}
