using System;
using System.IO;
using System.Linq;
using System.Security.Cryptography;
using System.Text;
using System.Threading;
using System.Web.Script.Serialization;
using Comparison = ReflexCore.Studio.WindowTextReader.Comparison;

namespace ReflexCore.Studio;

// FS1 is a read-only display ledger. Recompute from the diagram alone and
// keep all results inside the review window. Never route them to GameXUpdate.
internal static class FieldStudy
{
    internal sealed class Reply
    {
        public string digest { get; set; }
        public WindowTextReader.Comparison[] estimates { get; set; }
    }

    static JavaScriptSerializer Wire() => new() { MaxJsonLength = 512 * 1024, RecursionLimit = 12 };

    internal static string Request(PracticeReview[] clip) => Wire().Serialize(clip.Select(f => new
    {
        ms = f.Time, tracked = f.Values[11], pitch = f.Values[1],
        // Omit row number and every previously selected ring.
        rows = f.Map.Select(row => new[] { row[1], row[2], row[3] }).ToArray()
    }).ToArray());

    static string Payload(PracticeReview[] clip, bool delayed, int? count = null) =>
        count.HasValue ? "{\"hypothetical_count\":" + count.Value + ",\"recording\":" + Request(clip) + "}" :
        delayed ? "{\"two_view_reserve\":" + Request(clip) + "}" : Request(clip);

    internal static Comparison[] Read(PracticeReview[] clip, string reply) => Parse(clip, reply, false);

    static Comparison[] Bound(string body, string reply, int length)
    {
        if (string.IsNullOrEmpty(reply) || reply.Length > 512 * 1024) throw new InvalidDataException();
        using var sha = SHA256.Create();
        string digest = BitConverter.ToString(sha.ComputeHash(Encoding.UTF8.GetBytes(body))).Replace("-", "");
        var r = Wire().Deserialize<Reply>(reply);
        if (r?.digest != digest || r.estimates?.Length != length) throw new InvalidDataException();
        return r.estimates;
    }

    static Comparison[] Parse(PracticeReview[] clip, string reply, bool delayed, int? count = null)
    {
        var estimates = Bound(Payload(clip, delayed, count), reply, clip.Length);
        int first = 0;
        for (int i = 0; i < clip.Length; i++)
        {
            var p = estimates[i];
            if (p == null) { first = 0; continue; }
            if (p.recheck == null) first = i + 1;
            var scan = clip[i];
            var prior = i == 0 ? null : estimates[i - 1];
            if (p.capacity != null || p.diagram == null || !p.Valid || !p.BoundTo(i + 1) ||
                (count.HasValue ? p.adjustment?.ValidFor(p, count.Value, null,
                    p.recheck == null ? null : prior?.adjustment) != true : p.adjustment != null) ||
                !delayed && p.TrialData || !p.Follows(prior?.Revised == true, prior?.confirmation) ||
                p.frozen != null && (p.frozen.previous != i || p.frozen.anchor != first) ||
                scan.Values[11] != 3 || scan.Values[1] == 0 ||
                p.recheck != null && (prior == null || prior.limited ||
                    scan.Time - clip[i - 1].Time > 1800 || Math.Abs(scan.Values[1] - clip[i - 1].Values[1]) > 10) ||
                p.retained && p.recheck == null) throw new InvalidDataException();
            for (int k = 0; k < scan.Map.Length; k++)
                if (!p.diagram[k].Take(4).SequenceEqual(scan.Map[k].Take(4))) throw new InvalidDataException();
        }
        return estimates;
    }

    internal static Comparison[] Run(string root, PracticeReview[] clip, CancellationToken stop) =>
        Evaluate(root, clip, stop, false);

    internal static Comparison[] WaitForCover(string root, PracticeReview[] clip, CancellationToken stop) =>
        Evaluate(root, clip, stop, true);

    internal static Comparison[] Adjust(string root, PracticeReview[] clip, int count, CancellationToken stop) =>
        Evaluate(root, clip, stop, false, count);

    static Comparison[] Evaluate(string root, PracticeReview[] clip, CancellationToken stop, bool delayed, int? count = null)
    {
        stop.ThrowIfCancellationRequested();
        var reply = NativeRequest.Run(root, NativeRequest.Route.Replan, Payload(clip, delayed, count), stop, null, out _);
        stop.ThrowIfCancellationRequested();
        return Parse(clip, reply, delayed, count);
    }

    // Store only projections and repeated numeric anchors. References to a
    // capture, window, text, or pixels must not survive the end of a test.
    internal sealed class Sample
    {
        internal readonly long Sequence, Stamp;
        internal readonly int Pitch;
        internal readonly Comparison View;
        internal readonly (long First, int Ordinal, int Count, int Label)[] Counters;

        internal Sample(long sequence, long stamp, WindowTextReader.Reading reading)
        {
            Sequence = sequence;
            Stamp = stamp;
            View = reading.field.estimates;
            var context = reading.field.context;
            Pitch = context.pitch_tenths;
            Counters = context.quantities.Select(i =>
            {
                var a = reading.spatial.anchors[i-1];
                var text = reading.labels[i-1].text;
                int.TryParse(text.Substring(1), System.Globalization.NumberStyles.None,
                    System.Globalization.CultureInfo.InvariantCulture, out int n);
                return (a.first, a.ordinal, n, i);
            }).ToArray();
        }
    }

    internal sealed class Quantity
    {
        internal long First;
        internal int Ordinal, Count;
        internal int[] Labels;
    }

    // Equal amounts yield a single what-if scenario. Never add amounts or
    // join a counter to a different anchor that happens to read the same.
    internal static Quantity[] Repeated(Sample[] frames) =>
        frames[0].Counters.Where(x => x.Count is >= 2 and <= 999 && x.First > 0 && x.First < frames[0].Sequence)
            .Select(x => new Quantity
            {
                First = x.First, Ordinal = x.Ordinal, Count = x.Count,
                Labels = frames.Select(f => f.Counters.FirstOrDefault(c =>
                    c.First == x.First && c.Ordinal == x.Ordinal && c.Count == x.Count).Label).ToArray()
            })
            .Where(s => s.Labels.All(i => i > 0))
            .GroupBy(s => s.Count).Select(g => g.First()).ToArray();

    internal static readonly int[] Simulations = { 2, 12, 27, 60 };

    internal static Comparison[] Rehearse(string root, Sample[] frames, bool wait, Quantity stock,
        CancellationToken stop, bool adjust = false, int? simulated = null)
    {
        if (frames.Length != 6 || wait && (stock != null || adjust) ||
            simulated.HasValue && (!adjust || stock != null || !Simulations.Contains(simulated.Value)) ||
            adjust && stock == null && !simulated.HasValue) throw new InvalidDataException();
        object policy = wait ? "wait" : "immediate";
        if (simulated.HasValue)
            policy = new { what_if = new { count = simulated.Value } };
        else if (stock != null)
        {
            if (!Repeated(frames).Any(q => q.First == stock.First && q.Ordinal == stock.Ordinal &&
                q.Count == stock.Count && q.Labels.SequenceEqual(stock.Labels))) throw new InvalidDataException();
            policy = adjust
                ? new { adjust = new { observed = frames.Select((f, i) => {
                    var q = f.Counters.Single(c => c.Label == stock.Labels[i]);
                    return new { first = q.First, ordinal = q.Ordinal, count = q.Count, label = q.Label };
                }).ToArray() } }
                : new { stack = new { count = stock.Count, labels = stock.Labels } };
        }
        string body = Wire().Serialize(new { field_test = new {
            policy,
            views = frames.Select(f => new {
                seq = f.Sequence, elapsed_100ns = f.Stamp - frames[0].Stamp, pitch = f.Pitch,
                rows = f.View.diagram.Select(row => new[] { row[1], row[2], row[3] }).ToArray()
            }).ToArray()
        } });
        stop.ThrowIfCancellationRequested();
        string reply = NativeRequest.Run(root, NativeRequest.Route.Replan, body, stop, null, out _);
        stop.ThrowIfCancellationRequested();
        var plans = Bound(body, reply, frames.Length);
        long anchor = 0;
        for (int i = 0; i < frames.Length; i++)
        {
            var p = plans[i];
            var prior = i == 0 ? null : plans[i - 1];
            if (p?.diagram == null || !p.Valid || p.limited || !p.BoundTo(frames[i].Sequence) ||
                !wait && p.TrialData || !p.Follows(prior?.Revised == true, prior?.confirmation) ||
                (p.recheck != null || p.frozen != null) &&
                    (prior == null || p.frozen?.previous != frames[i-1].Sequence || p.frozen.anchor != anchor) ||
                (adjust ? p.adjustment?.ValidFor(p, simulated ?? stock.Count, stock?.Labels[i], prior?.adjustment) != true :
                    p.adjustment != null || (stock == null ? p.capacity != null :
                    p.capacity?.ValidAgainst(p, stock.Count, stock.Labels[i]) != true)))
                throw new InvalidDataException();
            if (p.recheck == null) anchor = frames[i].Sequence;
            for (int k = 0; k < 16; k++)
                if (!p.diagram[k].Take(4).SequenceEqual(frames[i].View.diagram[k].Take(4)))
                    throw new InvalidDataException();
        }
        return plans;
    }

    // Only the stopped review accepts this extension. All three scores
    // use the current diagram and one cutoff. A null means unscored.
    internal sealed class Adjustment
    {
        public int? label { get; set; }
        public int count { get; set; }
        public int held { get; set; }
        public int[] groups { get; set; }
        public int[] cells { get; set; }
        public int[] bearings { get; set; }
        public int solo { get; set; }
        public int compared { get; set; }
        public int[] chosen { get; set; }
        public int[] incoming { get; set; }
        public int[] single { get; set; }
        public int[] displaced { get; set; }
        internal int[][] Map { get; private set; }
        internal bool Opening { get; private set; }
        internal bool Changed { get; private set; }
        // Only a switch has a displaced alternative. Keep its three original
        // cell references for the following view, without chaining plans.
        int[] keptCells;
        internal bool Lost => !Opening && incoming == null;
        internal int Features { get; private set; }

        internal bool ValidFor(Comparison p, int amount, int? measuredLabel, Adjustment previous)
        {
            if (p.capacity != null || p.limited || p.TrialData || p.diagram == null || p.recovery == null ||
                count != amount || count is < 2 or > 999 || label != measuredLabel || label is < 1 or > 48 ||
                compared is < 1 or > 12 || cells?.Length != 3 || bearings?.Length != 3 ||
                groups?.Length != 3 || groups[0] <= 0 || groups[1] == 0 && groups[2] != 0 ||
                groups.Any(n => n < 0 || n >= count) || groups.Sum() != count - held ||
                held != (previous?.held ?? (count * p.recovery.shares[3] + 99) / 100)) return false;
            bool Present(int cell) => cell is >= 1 and <= 480 &&
                (p.diagram[(cell - 1) / 30][3] & (1 << ((cell - 1) % 30))) != 0;
            if (!Present(solo)) return false;
            Map = p.diagram.Select(row => new[] { row[0], row[1], row[2], row[3], 0 }).ToArray();
            int sectors = 0;
            for (int i = 0; i < 3; i++)
            {
                if (groups[i] == 0)
                {
                    if (cells[i] != 0 || bearings[i] != 0) return false;
                    continue;
                }
                if (!Present(cells[i]) || bearings[i] is < 1 or > 8 || (sectors & 1 << bearings[i]) != 0)
                    return false;
                sectors |= 1 << bearings[i];
                int bit = 1 << ((cells[i] - 1) % 30);
                var row = Map[(cells[i] - 1) / 30];
                if ((row[4] & bit) != 0) return false;
                row[4] |= bit;
            }
            Features = p.recovery.features;
            int patches = 0;
            foreach (var row in Map)
                for (int dots = row[2]; dots != 0; dots &= dots - 1) patches++;
            bool Score(int[] s) => s?.Length == 3 && s[0] > 0 && s[1] >= s[0] && s[1] <= 3000000 &&
                s[2] >= 0 && s[2] <= Features;
            if (Features != patches || !Score(chosen) || incoming != null && !Score(incoming) ||
                single != null && !Score(single) || displaced != null && !Score(displaced)) return false;
            keptCells = null;
            Changed = false;
            Opening = previous == null;
            if (Opening) return p.recheck == null && p.frozen == null &&
                incoming == null && single == null && displaced == null;
            // Even when every cell is still present a multi-entry route may
            // have lost separation or sector diversity. A single site cannot.
            bool Matches(int[] sites, int[] result)
            {
                if (sites == null || sites.Any(k => k != 0 && !Present(k))) return result == null;
                if (sites[1] != 0) return true;
                return result != null && (sites[0] != previous.solo || result.SequenceEqual(single));
            }
            if (p.frozen == null || previous.count != count ||
                Present(previous.solo) != (single != null) ||
                !Matches(previous.cells, incoming) || !Matches(previous.keptCells, displaced)) return false;
            if (incoming == null) return true;
            Changed = !previous.groups.SequenceEqual(groups) || !previous.cells.SequenceEqual(cells);
            if (Changed) keptCells = previous.cells;
            return Changed
                ? chosen[0] * 100L <= incoming[0] * 105L && chosen[1] <= incoming[1] && chosen[2] >= incoming[2] &&
                    (chosen[1] * 100L <= incoming[1] * 95L || chosen[2] > incoming[2])
                : chosen.SequenceEqual(incoming);
        }

        static readonly string[] Names = { "", "E", "SE", "S", "SW", "W", "NW", "N", "NE" };
        internal string Split => string.Join("  /  ", groups.TakeWhile(n => n > 0)
            .Select((n, k) => $"{Names[bearings[k]]} {n}")) + $"  ·  Reserve {held}";
        internal string Decision => Opening ? "Opening plan" : Lost ? "New plan · Previous entry unavailable" :
            Changed ? $"Adjusted · Work {incoming[1]} → {chosen[1]} · Coverage {incoming[2]} → {chosen[2]}" :
            "Kept · No clear gain from switching";
        internal string Estimate => $"Delayed work {chosen[1]}  ·  Early coverage {chosen[2]}/{Features} patches";
    }

    // Pick a useful point in a finished study. Prefer the first change with
    // both alternatives still visible, irrespective of which one did better.
    internal static int FirstDecision(Comparison[] plans)
    {
        int paired = Array.FindIndex(plans, p => p?.adjustment is { incoming: not null, displaced: not null });
        if (paired > 0) return paired - 1;
        int first = Array.FindIndex(plans, p => p?.adjustment?.Changed == true);
        if (first < 0) first = Array.FindIndex(plans, p => p?.adjustment?.Lost == true);
        if (first >= 0) return first;
        // On a steady field, include a real before and after the chosen view.
        for (int i = plans.Length - 2; i > 0; i--)
            if (plans[i]?.adjustment?.incoming != null && plans[i + 1]?.adjustment?.incoming != null) return i;
        return Math.Max(0, Array.FindIndex(plans, p => p?.adjustment != null));
    }

    internal static string NextCheck(Comparison[] plans, int index)
    {
        if (index + 1 == plans.Length) return "Last view · No later observation";
        var a = plans[index + 1]?.adjustment;
        if (a == null) return "Next view · No usable observation";
        if (a.Opening) return "Next view · New sequence, no comparison";
        bool switched = plans[index].adjustment.Changed;
        var control = switched ? a.displaced : a.single;
        string basis = switched ? "Kept" : "Single";
        // Only the two frozen routes are eligible, never the new proposal.
        if (a.incoming == null && control == null) return "Next view · Both routes unavailable";
        if (a.incoming == null || control == null)
        {
            string pick = switched ? "Adjusted" : "Selected";
            var score = a.incoming ?? control;
            string missing = a.incoming == null ? pick : basis;
            string available = a.incoming == null ? basis : pick;
            return $"Next view · {missing} route unavailable\n{available} · Work {score[1]} · Early coverage {score[2]}/{a.Features} patches";
        }
        return $"Next view · Work {a.incoming[1]} vs {control[1]} ({basis.ToLowerInvariant()})\nEarly coverage {a.incoming[2]} vs {control[2]} of {a.Features} patches";
    }

    internal static string Summary(Comparison[] plans)
    {
        // Only a switch has a "keep" alternative. Include the last switch
        // in that denominator even when no later view exists.
        string Compared(bool switches)
        {
            int lower = 0, same = 0, higher = 0, lost = 0;
            for (int i = 0; i < plans.Length; i++)
            {
                var current = plans[i]?.adjustment;
                bool last = i + 1 == plans.Length;
                if (current == null || (switches ? !current.Changed : last)) continue;
                var next = last ? null : plans[i + 1]?.adjustment;
                var control = switches ? next?.displaced : next?.single;
                if (next?.incoming == null || control == null) lost++;
                else if (next.incoming[1] < control[1]) lower++;
                else if (next.incoming[1] == control[1]) same++;
                else higher++;
            }
            if (switches && lower + same + higher + lost == 0) return "";
            string work = $"{lower} lower · {same} tied · {higher} higher";
            return switches ? $"\nSwitch vs keep · {work} · {lost} unrated"
                : $"Next work vs single · {work} · {lost} unavailable";
        }
        return Compared(false) + Compared(true);
    }

    // Both runs use the same clip. Score incoming routes against the new
    // view, before the next choice. Exclude the common opener and unbound pairs.
    internal static string Compare(Comparison[] first, Comparison[] wait)
    {
        int lower = 0, same = 0, higher = 0, lost = 0, now = 0, later = 0, total = 0;
        for (int i = 1; i < first.Length; i++)
        {
            if (first[i - 1] == null && wait[i - 1] == null) continue;
            var a = first[i];
            var b = wait[i];
            if (a?.frozen?.prior_coverage == null || b?.frozen?.prior_coverage == null ||
                a.frozen.anchor != b.frozen.anchor || a.recovery.features != b.recovery.features)
            {
                lost++;
                continue;
            }
            if (a.frozen.anchor == a.frozen.previous) continue;
            if (b.recheck[1] < a.recheck[1]) lower++;
            else if (b.recheck[1] == a.recheck[1]) same++;
            else higher++;
            now += a.frozen.prior_coverage.Value;
            later += b.frozen.prior_coverage.Value;
            total += a.recovery.features;
        }
        return total == 0 ? "No later views could be compared." :
            $"Next work if waiting · {lower} lower · {same} tied · {higher} higher · {lost} unavailable\n" +
            $"If stalled · Wait {later} vs immediate {now} of {total} patches";
    }
}
