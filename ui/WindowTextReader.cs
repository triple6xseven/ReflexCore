using ReflexCore.Vision;
using System;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Security.Cryptography;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using System.Web.Script.Serialization;

namespace ReflexCore.Studio;

// Submit only while a fresh authorized frame is on loan. One private copy
// belongs to this reader until its result is retired. No queue of old frames.
internal sealed class WindowTextReader : IDisposable
{
    const int MaxReply = 32768;
    internal sealed class Word
    {
        public int left { get; set; }
        public int top { get; set; }
        public int right { get; set; }
        public int bottom { get; set; }
        public string text { get; set; }
    }

    internal sealed class Anchor
    {
        public long first { get; set; }
        public int ordinal { get; set; }
        public long seen { get; set; }
        public int cell { get; set; }
        public bool number_like { get; set; }
        public int? right_of { get; set; }
    }

    internal sealed class FieldGroup
    {
        public int[] words { get; set; }
        public int value { get; set; }
        public string unit { get; set; }
    }

    internal sealed class RowMotion
    {
        public int dy { get; set; }
        public int upper { get; set; }
        public int lower { get; set; }
    }

    internal sealed class Layout
    {
        public long? previous { get; set; }
        public string boundary { get; set; }
        public string cue { get; set; }
        public int? cue_word { get; set; }
        public int? changed_tiles { get; set; }
        public RowMotion row_motion { get; set; }
        public int? unmatched { get; set; }
        public Anchor[] anchors { get; set; }
        public FieldGroup[] fields { get; set; }
    }

    internal sealed class Comparison
    {
        public int reviewed { get; set; }
        public bool limited { get; set; }
        public bool retained { get; set; }
        public int[] recheck { get; set; }
        public Frozen frozen { get; set; }
        public Confirmation confirmation { get; set; }

        internal sealed class Confirmation
        {
            public bool? confirmed { get; set; }
            public int[] shares { get; set; }
            public int[] work { get; set; }
            public int covered { get; set; }

            internal bool ValidFor(Comparison p)
            {
                var r = p.recovery;
                if (!confirmed.HasValue || p.limited || !p.retained || !Pair(p.recheck) ||
                    r == null || r.compared < 2 || !Split(shares) || !Pair(work) ||
                    work[1] <= p.selected[1] || !Affordable(work, p) ||
                    covered <= r.initial || covered > r.features) return false;
                return confirmed.Value
                    ? covered == r.covered && shares.SequenceEqual(r.shares) && work.SequenceEqual(r.work) &&
                        (p.frozen?.deferred == null || work.SequenceEqual(p.frozen.deferred))
                    : p.Kept;
            }
        }

        internal sealed class Frozen
        {
            public long anchor { get; set; }
            public long previous { get; set; }
            public int[] work { get; set; }
            public int[] hold { get; set; }
            public int[] deferred { get; set; }
            public int? prior_coverage { get; set; }
        }

        // A tied first check is a useful identity control. Both estimates
        // must refer to the same split when only one earlier view exists.
        internal bool BoundTo(long sequence) => frozen == null || !limited && recheck != null &&
            frozen.anchor > 0 && frozen.anchor <= frozen.previous && frozen.previous < sequence &&
            (Pair(frozen.work) || frozen.work?.Length == 2 && frozen.work[0] == 0 && frozen.work[1] == 0) &&
            (frozen.hold == null || frozen.deferred == null) &&
            ((frozen.hold ?? frozen.deferred) is not int[] alternative || frozen.anchor < frozen.previous &&
                (Pair(alternative) || alternative.Length == 2 && alternative[0] == 0 && alternative[1] == 0)) &&
            (frozen.anchor != frozen.previous || frozen.work.SequenceEqual(recheck));
        internal bool Follows(bool revised, Confirmation prior) =>
            (frozen?.hold == null || revised) &&
            (frozen?.deferred == null || prior?.confirmed == false) &&
            (confirmation?.confirmed != true || prior?.confirmed == false && prior.shares.SequenceEqual(confirmation.shares));
        internal bool TrialData => confirmation != null || frozen?.deferred != null;
        internal bool Revised => !limited && recheck != null && recheck[0] > 0 && !Kept;
        internal bool Waited => confirmation?.confirmed == false;
        internal string HoldComparison => (frozen?.hold ?? frozen?.deferred) is not int[] other ? "" :
            other[0] == 0 || recheck[0] == 0 ? "Next view · A route became unavailable" :
            frozen.hold != null ? $"Next view · Switched {recheck[1]} vs kept {other[1]}" :
            $"Next view · Kept {recheck[1]} vs alternative {other[1]}";
        // ROW2 retained applies before a reserve revision. The visible plan
        // changes if a later comparison improves the weakest coverage.
        internal bool Kept => retained && (recovery == null || recovery.initial == recovery.covered);
        internal string RevisionLabel => Waited ? "Kept · Waiting for a second view" :
            confirmation != null ? "Changed · Confirmed on two views" : recheck == null ? "New estimate" :
            recheck[0] == 0 ? "Previous route unavailable" : Kept ? "Kept after recheck" : "Changed after recheck";
        internal string CoverTrade => confirmation == null ? "" :
            $"If a group stalls · {recovery.initial} → {confirmation.covered} patches for +{confirmation.work[1] - selected[1]} delayed work";
        internal string DelayComparison => recheck == null || recheck[0] == 0 ? "" :
            $"Delayed work on this frame · Previous {recheck[1]} · Selected {(recovery?.work ?? selected)[1]}";
        public int[] shares { get; set; }
        public int[] single { get; set; }
        public int[] beam { get; set; }
        public int[] selected { get; set; }
        public Recovery recovery { get; set; }
        public int[][] diagram { get; set; }
        public int[] bearings { get; set; }
        public int[] midpoint { get; set; }

        public Stock capacity { get; set; }
        public FieldStudy.Adjustment adjustment { get; set; }
        // A hypothetical split for just one measured stack. The percentage
        // comparison above is kept intact for readers without this extension.
        internal sealed class Stock
        {
            public int label { get; set; }
            public int count { get; set; }
            public int held { get; set; }
            public int[] groups { get; set; }
            public int[] bearings { get; set; }
            public int[] sites { get; set; }
            public int compared { get; set; }
            public int[] single { get; set; }
            public int[] selected { get; set; }
            public int[] original { get; set; }
            internal int[][] Map { get; private set; }

            internal bool ValidFor(Reading r)
            {
                var ctx = r.field.context;
                var basis = r.field.estimates;
                if (ctx?.phase != "preparation" || !(ctx.planning_ms > 0)) return false;
                int largest = 0, at = 0;
                foreach (int i in ctx.quantities)
                {
                    if (!int.TryParse(r.labels[i-1].text.Substring(1), out var value)) return false;
                    if (value > largest) { at = i; largest = value; }
                }
                return ValidAgainst(basis, largest, at);
            }

            // The live path still requires a corroborated, timed preparation.
            // A stopped review binds the chosen quantity to each sample instead.
            internal bool ValidAgainst(Comparison basis, int amount, int expectedLabel)
            {
                if (basis.diagram == null || amount is < 2 or > 999 || expectedLabel is < 1 or > 48 ||
                    groups?.Length != 3 || bearings?.Length != 3 || sites?.Length != 16 ||
                    compared is < 1 or > 12 || !Pair(single) || !Pair(selected) ||
                    original != null && !Pair(original)) return false;
                var split = basis.recovery?.shares ?? basis.shares;
                if (amount != count || expectedLabel != label || held != (count * split[3] + 99) / 100 ||
                    groups.Any(n => n < 0 || n >= count) || groups.Sum() != count - held ||
                    groups[0] == 0 || groups[1] == 0 && groups[2] > 0 ||
                    original != null && split.Take(3).Count(x => x > 0) > count - held) return false;
                bool NoWorse(int[] baseline) => selected[1] < baseline[1] ||
                    selected[1] == baseline[1] && selected[0] <= baseline[0];
                if (!NoWorse(single) || original != null && !NoWorse(original) ||
                    compared == 1 && (!selected.SequenceEqual(single) || groups[1] != 0)) return false;
                int sectors = 0, dots = 0;
                for (int i = 0; i < 3; i++)
                {
                    if (bearings[i] is < 0 or > 8 || (groups[i] == 0) != (bearings[i] == 0)) return false;
                    if (groups[i] == 0) continue;
                    if ((sectors & (1 << bearings[i])) != 0) return false;
                    sectors |= 1 << bearings[i];
                }
                for (int i = 0; i < 16; i++)
                {
                    if ((sites[i] & ~basis.diagram[i][3]) != 0) return false;
                    for (int v = sites[i]; v != 0; v &= v - 1) dots++;
                }
                if (dots < 1 || dots > groups.Count(n => n > 0)) return false;
                Map = basis.diagram.Select((row, i) => new[] { i, row[1], row[2], row[3], sites[i] }).ToArray();
                return true;
            }
        }

        internal sealed class Recovery
        {
            public int features { get; set; }
            public int? held { get; set; }
            public int? initial { get; set; }
            public int? covered { get; set; }
            public int compared { get; set; }
            public int[] fallback { get; set; }
            public int[] shares { get; set; }
            public int[] work { get; set; }

            internal bool ValidFor(Comparison basis)
            {
                if (!Split(shares) || !Pair(work) || features is < 4 or > 80 ||
                    held == null || initial == null || covered == null || held < 0 || initial < 0 ||
                    covered < initial || covered < held || covered > features ||
                    compared is < 1 or > 6 || compared > basis.reviewed || fallback?.Length != 3)
                    return false;
                int groups = shares.Take(3).Count(x => x > 0);
                if (fallback.Any(i => i < 0 || i > groups) || fallback.Skip(groups).Any(i => i != 0) ||
                    covered > held && fallback.All(i => i == 0)) return false;
                if (initial == covered)
                    return work.SequenceEqual(basis.selected) && shares.SequenceEqual(basis.shares);
                return compared > 1 && Affordable(work, basis);
            }
        }

        static bool Affordable(int[] work, Comparison basis) => 100L * work[0] <= 105L * basis.selected[0] &&
            100L * work[1] <= 105L * Math.Min(basis.selected[1], Math.Min(basis.single[1], basis.beam[1]));

        internal bool ValidDiagram()
        {
            // Previous ROW2 readers had no diagram. Do not mix parts of two
            // messages or assign forecast shares to the original shortlist.
            if (diagram == null && bearings == null && midpoint == null) return true;
            if (diagram?.Length != 16 || bearings?.Length != 3) return false;
            var split = recovery?.shares ?? shares;
            if (!Split(split)) return false;
            int groups = 0;
            for (int i = 0; i < 3; i++)
            {
                if (bearings[i] is < 0 or > 8 || (split[i] == 0) != (bearings[i] == 0)) return false;
                if (split[i] > 0) groups++;
            }
            int selectedSites = 0;
            for (int i = 0; i < 16; i++)
            {
                int[] row = diagram[i];
                if (row?.Length != 5 || row[0] != i || row.Any(mask => mask < 0 || mask > 0x3fffffff) ||
                    (row[4] & ~row[3]) != 0) return false;
                for (int v = row[4]; v != 0; v &= v - 1) selectedSites++;
            }
            // Two close approaches can occupy the same coarse display cell.
            if (selectedSites == 0 || selectedSites > groups) return false;
            return midpoint == null || midpoint.Length == 4 && midpoint[0] is >= 4 and <= 80 &&
                midpoint.All(n => n >= 0 && n <= midpoint[0]) && midpoint[3] <= midpoint[2] &&
                (recovery == null || recovery.features == midpoint[0]);
        }

        static bool Pair(int[] costs) => costs?.Length == 2 && costs[0] > 0 &&
            costs[1] >= costs[0] && costs[1] <= 1000000;

        static bool Split(int[] shares) => shares?.Length == 4 && shares.All(n => n is >= 0 and <= 90) &&
            shares.Sum() == 100 && shares[3] is 10 or 20 && shares[0] > 0 && (shares[1] > 0 || shares[2] == 0);

        internal bool Valid => reviewed is >= 1 and <= 128 && Split(shares) &&
            Pair(single) && Pair(beam) && Pair(selected) && BoundTo(long.MaxValue) &&
            (recheck == null || !retained && recheck.Length == 2 && recheck[0] == 0 && recheck[1] == 0 ||
                Pair(recheck) && (!retained || recheck.SequenceEqual(selected))) &&
            (long)selected[1] * (retained ? 95 : 100) <= 100L * Math.Min(single[1], beam[1]) &&
            (recovery == null || recovery.ValidFor(this)) && (confirmation == null || confirmation.ValidFor(this)) &&
            (frozen?.prior_coverage is not int count || recovery != null && Pair(recheck) &&
                count >= 0 && count <= recovery.features && (!retained || count == recovery.initial)) &&
            ValidDiagram();
    }

    // ROW2 can attach ordinals into this reply only. No account data,
    // target coordinates, roster identity or authority to control the game.
    internal sealed class FieldMeter
    {
        public int[] labels { get; set; }
        public Forecast window { get; set; }
        internal int Percent { get; private set; }

        internal class Check
        {
            public int start { get; set; } = -1;
            public int pace { get; set; } = -1;
            public bool? hold { get; set; }
            public int observed { get; set; } = -1;
            public int elapsed_ms { get; set; }
            internal int Pick => hold == true ? start : pace;
        }

        internal sealed class Forecast
        {
            public int start { get; set; } = -1;
            public int @base { get; set; } = -1;
            public int elapsed_ms { get; set; }
            public int ahead_ms { get; set; }
            public int pace { get; set; } = -1;
            public bool? hold { get; set; }
            public Check prior { get; set; }
            internal int Pick => hold == true ? @base : pace;

            internal bool Valid(int current)
            {
                if (start < 0 || start > @base || @base > current || current == 100 ||
                    !hold.HasValue || elapsed_ms is < 5000 or > 5650 || ahead_ms is < 1 or > 5000 ||
                    ahead_ms == 5000 && @base != current ||
                    pace != Math.Min(100, @base + ((@base - start) * 5000 + elapsed_ms / 2) / elapsed_ms)) return false;
                if (prior == null) return hold == false;
                if (!prior.hold.HasValue || prior.start != start || prior.observed != @base ||
                    prior.pace < prior.start || prior.pace > 100 || prior.elapsed_ms != elapsed_ms) return false;
                int steady = @base - start, moving = Math.Abs(@base - prior.pace);
                return hold == (steady < moving || steady == moving && prior.hold == true);
            }
        }

        internal bool Valid(Reading r, int width, int height)
        {
            if (labels?.Length != 3 || labels.Any(i => i < 1 || i > r.labels.Length || r.spatial.anchors[i-1].seen < 2)) return false;
            var a = r.labels[labels[0]-1];
            var b = r.labels[labels[1]-1];
            var v = r.labels[labels[2]-1];
            int bottom = Math.Max(a.bottom, b.bottom);
            if (!a.text.Equals("overall", StringComparison.OrdinalIgnoreCase) ||
                !b.text.Equals("damage", StringComparison.OrdinalIgnoreCase) ||
                r.spatial.anchors[labels[1]-1].right_of != labels[0] ||
                a.left * 3 < 2 * width || a.top * 2 < height || b.bottom * 10 >= 9 * height ||
                v.top < bottom || (v.top - bottom) * 10 > height || v.bottom * 10 > 9 * height ||
                v.left * 3 < 2 * width || v.left + v.right < 2 * a.left || v.left + v.right > 2 * b.right ||
                !IsCounter(v.text) || !v.text.EndsWith("%", StringComparison.Ordinal)) return false;
            Percent = int.Parse(v.text.Substring(0, v.text.Length - 1), System.Globalization.CultureInfo.InvariantCulture);
            return window == null || window.Valid(Percent);
        }
    }

    internal sealed class BarChange
    {
        public int label { get; set; }
        public int anchor { get; set; }
        public int before { get; set; }
        public int span_ms { get; set; }
        public int age_ms { get; set; } = -1;
        public Follow follow { get; set; }
        public Origin opening { get; set; }
        public GainTiming timing { get; set; }

        internal sealed class Origin
        {
            public long frame { get; set; }
            public int held { get; set; } = -1;
            public long? prior { get; set; }
        }

        internal sealed class Follow
        {
            public sealed class LastOffer
            {
                public long frame { get; set; }
                public int limit { get; set; } = -1;
                public int? first_gain_ms { get; set; }
            }

            public LastOffer previous_offer { get; set; }
            public long seen { get; set; }
            public long next { get; set; }
            public int? before { get; set; }
            public int at_change { get; set; } = -1;
            public int after { get; set; } = -1;
            public int elapsed_ms { get; set; }
            public int quiet_ms { get; set; } = -1;
            public string advice { get; set; }
            public int probe { get; set; } = -1;
            public int? goal { get; set; }
            public int? expected { get; set; }
            public int? interim_probe { get; set; }

            internal int PaceLimit(int target, int value, int? cap = null)
            {
                int required = target - at_change;
                return required <= 0 ? -1 : ((cap ?? probe) * Math.Max(0, target - value) + required - 1) / required;
            }

            internal bool ValidFor(FieldMeter meter, BarChange change, int left, int remaining)
            {
                int available = left - (change.opening?.held ?? 0);
                if (change.opening is { prior: null } plan ? before.HasValue || expected.HasValue || seen <= plan.frame :
                    before == null || before is < 0 or >= 100 || before > at_change) return false;
                if (change.opening?.prior is long earlier && seen <= earlier) return false;
                if (meter == null || seen < 1 || next <= seen || elapsed_ms is < 1 or > 1300 ||
                    elapsed_ms > change.age_ms || quiet_ms < 0 || quiet_ms > change.age_ms ||
                    at_change < 0 || at_change > after || after > meter.Percent ||
                    meter.Percent == at_change && quiet_ms != change.age_ms ||
                    meter.Percent > at_change && quiet_ms >= change.age_ms ||
                    probe < 0 || probe > left / 2 || probe > change.before - left) return false;
                if (goal is int needed)
                {
                    int budget = remaining + change.age_ms;
                    if (at_change >= 100 || budget is <= 5650 or > 180000 ||
                        needed != at_change + ((100 - at_change) * 5000 + budget - 1) / budget ||
                        expected is int forecast && (forecast < at_change || forecast > 100)) return false;
                }
                else if (expected.HasValue) return false;
                int? adjusted = goal.HasValue && change.age_ms < 5000 && probe > 0 && meter.Percent > at_change
                    ? PaceLimit(goal.Value, meter.Percent) : null;
                if (previous_offer is { } past)
                {
                    if (before == null || change.age_ms >= 5000 || past.frame <= 0 || past.frame >= seen ||
                        past.limit < 0 || past.limit > change.before / 2 || past.first_gain_ms is <= 0 or >= 10000)
                        return false;
                    int remainingOffer = past.first_gain_ms > change.age_ms ? 0 :
                        Math.Max(0, past.limit - (change.before - left));
                    if (probe > 0) adjusted = Math.Min(remainingOffer, adjusted ?? probe);
                }
                if (adjusted != interim_probe) return false;
                return advice switch
                {
                    "done" => meter.Percent == 100 && probe == 0,
                    "hold" => meter.Percent < 100 && (left < 2 || available <= 0 || meter.Percent > at_change && quiet_ms < 2000) && probe == 0,
                    "wait" => meter.Percent < 100 && left > 1 && available > 0 && meter.Percent == at_change && quiet_ms < 2000 && probe == 0,
                    "review" => meter.Percent < 100 && quiet_ms >= 2000 && probe > 0 && probe == Math.Min(available, Math.Min(left / 2, change.before - left)),
                    _ => false
                };
            }
        }

        internal bool ValidFor(Reading r, int[] quantities, bool later = false) =>
            label != anchor && quantities.Contains(label) && quantities.Contains(anchor) &&
            before is >= 2 and <= 999 && span_ms is >= 1 and <= 1300 && (later ? age_ms is >= 5000 and < 10000 : age_ms is >= 0 and < 5000) &&
            r.spatial.anchors[anchor-1].seen >= 3 &&
            (opening == null || opening.frame > 0 && opening.held is >= 0 and < 999 &&
                (opening.prior is long previous ? previous > opening.frame : opening.held < before) &&
                r.spatial.anchors[anchor-1].seen >= 4 &&
                r.spatial.anchors[anchor-1].first > 0 && r.spatial.anchors[anchor-1].first <= opening.frame &&
                r.spatial.anchors[label-1].first > (opening.prior ?? opening.frame)) &&
            int.TryParse(r.labels[label-1].text.Substring(1), System.Globalization.NumberStyles.None,
                System.Globalization.CultureInfo.InvariantCulture, out int current) && current < before &&
            (follow == null || follow.ValidFor(r.field.context.meter, this, current, r.field.context.battle_ms ?? 0));
    }

    internal sealed class GainTiming
    {
        public long seen { get; set; }
        public long previous { get; set; }
        public int fixed_ms { get; set; }
        public int prior_ms { get; set; }
        public int? observed_ms { get; set; }
        public int? fixed_error_ms { get; set; }
        public int? prior_error_ms { get; set; }
    }

    // A follow-up never counts as another spend. The raw comparison uses
    // the same labels, same moment and same remaining amount as the revision.
    internal sealed class ReserveCheck
    {
        public BarChange change { get; set; }
        public long @checked { get; set; }
        public int elapsed_ms { get; set; }
        public int observed { get; set; } = -1;
        public int probe { get; set; } = -1;
        public Response response { get; set; }

        internal sealed class Point
        {
            public long frame { get; set; }
            public int age_ms { get; set; }
            public int? value { get; set; }
            public int? probe { get; set; }
        }

        internal sealed class Response
        {
            public Point previous { get; set; }
            public int revised { get; set; } = -1;
            public int target { get; set; } = -1;
            public Point first { get; set; }
            public Point later { get; set; }
            public int? active { get; set; }
        }

        internal bool Expired => response is { later: null } && change.age_ms - elapsed_ms > 2650;

        // The legacy limit can rise as soon as the quiet interval elapses.
        // Until the next comparison, allow a smaller offer only.
        internal int CurrentLimit => Expired ? 0 :
            response?.active ?? Math.Min(probe, response?.revised ?? probe);

        internal bool ValidFor(Reading r, int[] quantities)
        {
            if (change?.follow is not { goal: int target } f || !change.ValidFor(r, quantities, true) ||
                @checked <= f.next || elapsed_ms is < 5000 or > 5650 || elapsed_ms > change.age_ms ||
                observed < f.after || observed > r.field.context.meter.Percent) return false;
            int value = r.field.context.meter.Percent;
            if (value > observed && f.quiet_ms >= change.age_ms - elapsed_ms ||
                value == observed && f.quiet_ms < change.age_ms - elapsed_ms) return false;
            if (probe < 0 || probe != f.PaceLimit(target, value)) return false;
            if (response is not { } s) return true;
            int budget = r.field.context.battle_ms.Value + change.age_ms;
            int left = int.Parse(r.labels[change.label - 1].text.Substring(1), System.Globalization.CultureInfo.InvariantCulture);
            int cap = Math.Max(0, Math.Min(left - (change.opening?.held ?? 0), Math.Min(left / 2, change.before - left)));
            int since = change.age_ms - elapsed_ms;
            if (observed >= 100 || budget <= elapsed_ms + 2650 ||
                s.target != f.at_change + ((100 - f.at_change) * (elapsed_ms + 2000) + budget - 1) / budget ||
                s.previous is not { probe: int prior, value: null } p || prior < 0 || prior > cap ||
                p.frame <= f.next || p.frame >= @checked || p.age_ms >= 5000 || p.age_ms < elapsed_ms - 1300 ||
                s.revised < 0 || s.revised > f.PaceLimit(target, observed, cap) ||
                value == observed && s.revised != f.PaceLimit(target, observed, f.quiet_ms - since >= 2000 ? cap : 0))
                return false;
            if (s.first == null) return since == 0 && s.later == null && s.active == null;
            if (s.first is not { value: int first, probe: null } a || a.frame <= @checked ||
                a.age_ms - elapsed_ms is < 1 or > 1300 || a.age_ms > change.age_ms ||
                first < observed || first > value) return false;
            if (s.later == null) return s.active == null && (since < 2000 || Expired);
            return s.later is { value: int later, probe: int offered } b && b.frame > a.frame &&
                b.age_ms - elapsed_ms is >= 2000 and <= 2650 && b.age_ms <= change.age_ms &&
                later >= first && later <= value &&
                offered == (later > observed ? 0 : f.PaceLimit(s.target, later, cap)) &&
                s.active == (value > later ? 0 : offered);
        }
    }

    internal sealed class FieldContext
    {
        public string phase { get; set; }
        public int[] words { get; set; }
        public int? planning_ms { get; set; }
        public int? battle_ms { get; set; }
        public ReserveCheck reserve { get; set; }
        public BarChange change { get; set; }
        public int pitch_tenths { get; set; }
        public int[] quantities { get; set; }
        public FieldMeter meter { get; set; }

        internal bool ValidFor(Reading r, int width, int height)
        {
            if (words == null || quantities == null || quantities.Length > 32 ||
                pitch_tenths != 0 && pitch_tenths is < 295 or > 870 ||
                quantities.Length != 0 && pitch_tenths == 0 ||
                planning_ms.HasValue && (phase != "preparation" || planning_ms is < 0 or > 28500) ||
                phase is not ("unknown" or "preparation") && r.field.estimates != null)
                return false;
            bool references = phase switch
            {
                "army" => words.Length == 3,
                "searching" or "preparation" or "battle" or "result" => words.Length == 2,
                "replay" or "prompt" => words.Length == 1,
                "closed" => words.Length is 0 or 2,
                "conflict" => words.Length is >= 3 and <= 12,
                "unknown" => words.Length == 0,
                _ => false
            };
            var used = new System.Collections.Generic.HashSet<int>();
            if (!references || words.Concat(quantities).Any(i => i < 1 || i > r.labels.Length || !used.Add(i)) ||
                meter != null && (phase != "battle" || !meter.Valid(r, width, height) ||
                    meter.labels.Any(i => !used.Add(i)) || words.Any(i => r.spatial.anchors[i-1].seen < 2)) ||
                phase == "prompt" && words[0] != r.spatial.cue_word ||
                battle_ms.HasValue && phase != "battle" || change != null && !battle_ms.HasValue ||
                battle_ms is < 1 or > 180000 || (planning_ms.HasValue || battle_ms.HasValue) &&
                    words.Any(i => r.spatial.anchors[i-1].seen < 2)) return false;
            int edge = 0;
            foreach (int i in quantities)
            {
                var w = r.labels[i-1];
                if (r.spatial.anchors[i-1].seen < 2 || w.left < edge ||
                    w.top * 540 < 440 * height || w.bottom * 540 > 529 * height ||
                    !IsCounter(w.text) || w.text.Length > 4 || w.text.EndsWith("%", StringComparison.Ordinal) ||
                    w.text[1] == '0') return false;
                edge = w.right;
            }
            if (reserve != null) return change == null && battle_ms.HasValue && reserve.ValidFor(r, quantities);
            return change == null || change.ValidFor(r, quantities);
        }

        internal bool Visible(Word[] labels, System.Collections.Generic.ICollection<Word> current) =>
            words.All(i => current.Contains(labels[i-1])) && quantities.All(i => current.Contains(labels[i-1])) &&
            (meter == null || meter.labels.All(i => current.Contains(labels[i-1])));
    }

    internal sealed class Field
    {
        public FieldContext context { get; set; }
        public string state { get; set; }
        public Comparison estimates { get; set; }
        public int[] outline { get; set; }

        internal int[][] PartialMap => outline?.Select((v, i) => new[] { i, v, 0, 0, 0 }).ToArray();

        internal bool Valid => state == "compared" ? estimates?.Valid == true && outline == null :
            estimates == null && state is ("size" or "late" or "no_boundary" or "changed" or "observing" or "partial" or "budget") &&
            (outline == null || state is ("changed" or "observing" or "partial" or "budget") &&
                context?.phase is ("unknown" or "preparation") && outline.Length == 16 &&
                outline.Any(v => v != 0) && outline.All(v => v is >= 0 and <= 0x3fffffff));
    }

    internal sealed class Reading
    {
        public Word[] labels { get; set; }
        public string language { get; set; }
        public int scale { get; set; }
        public int rejected { get; set; }
        public long prepare_us { get; set; }
        public long recognize_us { get; set; }
        public Layout spatial { get; set; }
        public Field field { get; set; }
        public long reconcile_us { get; set; }
        public bool clipped { get; set; }
        internal (int pairs, int unavailable, GainTiming pending, GainTiming recent) Timings;
    }

    sealed class Message
    {
        public string schema { get; set; }
        public string source { get; set; }
        public string status { get; set; }
        public bool light { get; set; }
        public int width { get; set; }
        public int height { get; set; }
        public long captured { get; set; }
        public long sequence { get; set; }
        public long generation { get; set; }
        public Reading reading { get; set; }
    }

    readonly VisionWorker worker;
    readonly string source;
    readonly bool light;
    readonly bool countersOnly;
    readonly bool compare;
    readonly Stopwatch clock = Stopwatch.StartNew();
    Task<Message> pending;
    TextReadRequest request;
    VisionFrameInfo submitted;
    // One bounded, private previous-reading witness. No text or pixels are retained here.
    VisionFrameInfo prior;
    bool priorRevised;
    int priorCount;
    LayoutWitness[] priorLayout;
    bool priorInterrupted;
    byte[] layoutKey;
    byte[] pixels, evidencePixels;
    long lastStart;
    volatile bool stopped;
    internal string Status { get; private set; } = "Waiting for a fresh frame";
    internal bool Failed { get; private set; }
    internal VisionFrameInfo Evidence { get; private set; }
    internal Reading Result { get; private set; }
    internal Action ReadingReady { private get; set; }
    internal bool HasTimedOut => !stopped && request?.Expired == true;
    internal bool HasCompletion => !stopped && pending?.IsCompleted == true;

    internal WindowTextReader(string root, Guid session, bool lightText)
        : this(root, session, lightText, false) { }

    internal WindowTextReader(string root, Guid session, bool lightText, bool countersOnly)
        : this(root, session, lightText, countersOnly, false) { }

    internal WindowTextReader(string root, Guid session, bool lightText, bool countersOnly, bool compare)
    {
        if (compare && countersOnly) throw new ArgumentException("Choose one observation mode.");
        this.compare = compare;
        this.countersOnly = countersOnly;
        light = countersOnly || lightText;
        source = session.ToString("N");
        string command = countersOnly ? "world read-counters" : "world read-labels";
        worker = new VisionWorker(new ProcessStartInfo(Path.Combine(root, "target", "release", "reflexcore.exe"), command)
        {
            WorkingDirectory = root, UseShellExecute = false, CreateNoWindow = true,
            RedirectStandardInput = true, RedirectStandardOutput = true, RedirectStandardError = true
        });
    }

    // One observer at a time. Never take action on text from a source window.
    internal void Update(VisionFrameInfo current, byte[] bgra, bool confirming)
    {
        if (stopped) return;
        Finish();
        if (stopped || pending != null ||
            current.Sequence <= (submitted?.Sequence ?? 0) || !current.IsFresh(650)) return;
        // A live review must survive provider startup. Budget from capture,
        // including the wait for the next frame and OCR, not from UI arrival.
        // Keep the normal 2 Hz cap elsewhere and never queue a second read.
        long elapsed = clock.ElapsedMilliseconds - lastStart;
        // Route estimates expire after 500 ms, including OCR. Confirmation
        // may accelerate a read but must never delay an ordinary route refresh.
        if (submitted != null && elapsed < (compare ? 300 : 500) &&
            (!confirming || elapsed < 250 || submitted.AgeMilliseconds < 350)) return;
        int bytes = VisionFrameInfo.PixelBytes(current.Width, current.Height);
        if (bgra == null || bgra.Length < bytes) throw new InvalidDataException();
        if (pixels == null || pixels.Length != bytes) pixels = new byte[bytes];
        Buffer.BlockCopy(bgra, 0, pixels, 0, bytes);
        Submit(current);
    }

    // One prepared private image may transfer ownership to a new reader.
    // Preview frames are borrowed and must still be copied by Update.
    internal async Task ReadOnceAsync(VisionFrameInfo frame, byte[] owned, CancellationToken token)
    {
        token.ThrowIfCancellationRequested();
        if (stopped || submitted != null) throw new InvalidOperationException();
        if (owned?.Length != VisionFrameInfo.PixelBytes(frame.Width, frame.Height))
            throw new InvalidDataException();
        if (!frame.IsFresh(650)) return;
        pixels = owned;
        Submit(frame);
        using var limit = CancellationTokenSource.CreateLinkedTokenSource(token);
        while (!pending.IsCompleted && frame.IsFresh(650))
        {
            int remaining = Math.Max(1, 651 - (int)frame.AgeMilliseconds);
            await Task.WhenAny(pending, Task.Delay(remaining, limit.Token)).ConfigureAwait(false);
            token.ThrowIfCancellationRequested();
        }
        limit.Cancel();
        token.ThrowIfCancellationRequested();
        Finish();
    }

    void Submit(VisionFrameInfo current)
    {
        submitted = current;
        lastStart = clock.ElapsedMilliseconds;
        if (Result == null) Status = "Reading visible text…";
        // An expired request closes only this observer's kill-on-close job.
        var copy = pixels;
        request = new TextReadRequest(4500, () => worker.Stop(true));
        pending = request.Run(() => current.IsFresh(650) ? Read(current, copy) : null, TaskScheduler.Default);
        if (ReadingReady is Action schedule)
            pending.ContinueWith(_ => { if (!stopped) schedule(); }, CancellationToken.None,
                TaskContinuationOptions.ExecuteSynchronously, TaskScheduler.Default);
    }

    Message Read(VisionFrameInfo frame, byte[] copy)
    {
        var input = new BinaryWriter(worker.Child.StandardInput.BaseStream);
        input.Write(Encoding.ASCII.GetBytes((compare ? "ROW2" : "ROW1") + source));
        input.Write(light);
        frame.WriteLive(input, copy);
        input.Flush();
        var reader = new BinaryReader(worker.Child.StandardOutput.BaseStream);
        int length = reader.ReadInt32();
        if (length <= 0 || length > MaxReply) throw new InvalidDataException();
        byte[] data = reader.ReadBytes(length);
        if (data.Length != length) throw new EndOfStreamException();
        var json = new UTF8Encoding(false, true).GetString(data);
        var reply = new JavaScriptSerializer { MaxJsonLength = MaxReply, RecursionLimit = 8 }.Deserialize<Message>(json);
        var schema = compare ? "reflexcore.world.routes.v1" : countersOnly ? "reflexcore.world.counters.v1" : "reflexcore.world.labels.v1";
        if (reply == null || reply.schema != schema || reply.source != source ||
            reply.generation != frame.Generation || reply.sequence != frame.Sequence || reply.light != light ||
            reply.captured != frame.Captured100ns || reply.width != frame.Width || reply.height != frame.Height ||
            reply.status is not ("observed" or "unavailable" or "expired") || reply.reading?.labels == null)
            throw new InvalidDataException();
        var r = reply.reading;
        if ((compare && reply.status == "observed") ? r.field?.Valid != true : r.field != null)
            throw new InvalidDataException();
        if (r.labels.Length > 48 || (reply.status != "observed" && r.labels.Length != 0) ||
            (reply.status == "observed" && (r.scale is not (1 or 2 or 3) || string.IsNullOrEmpty(r.language) ||
            r.language.Length > 32 || r.language.Any(c => !char.IsLetterOrDigit(c) && c != '-'))) ||
            r.prepare_us < 0 || r.recognize_us < 0 || r.rejected is < 0 or > 96 || r.reconcile_us < 0 ||
            r.labels.Any(w => w == null || w.left < 0 || w.top < 0 || w.right <= w.left || w.bottom <= w.top ||
                w.right > frame.Width || w.bottom > frame.Height || string.IsNullOrWhiteSpace(w.text) ||
                Encoding.UTF8.GetByteCount(w.text) > 96 || w.text.Any(c => char.IsControl(c) || c is >= '\u202A' and <= '\u202E' or >= '\u2066' and <= '\u2069'))) throw new InvalidDataException();
        if (countersOnly && (r.labels.Any(w => !IsCounter(w.text)) || r.spatial?.cue != null ||
            (reply.status == "observed" && r.scale != 1))) throw new InvalidDataException();
        LayoutWitness[] layout = null;
        if (reply.status == "observed")
        {
            layout = ValidateLayout(r, frame);
            if (r.field?.context?.ValidFor(r, frame.Width, frame.Height) == false ||
                r.field?.estimates?.BoundTo(frame.Sequence) == false ||
                r.field?.estimates?.TrialData == true || r.field?.estimates?.adjustment != null ||
                r.field?.context?.change?.follow?.next > frame.Sequence ||
                r.field?.context?.reserve?.@checked > frame.Sequence ||
                r.field?.estimates?.frozen is { } pair && (pair.previous != prior?.Sequence ||
                    pair.prior_coverage != null ||
                    pair.hold != null && (!priorRevised || frame.Capture != prior.Capture ||
                        frame.Generation != prior.Generation || frame.Captured100ns <= prior.Captured100ns)) ||
                r.field?.estimates?.capacity?.ValidFor(r) == false) throw new InvalidDataException();
        }
        else if (r.spatial != null) throw new InvalidDataException();
        if (compare)
        {
            CheckOpening(r, frame);
            gains.Observe(r, frame.Sequence, frame.Captured100ns / 10000);
            r.Timings = gains.Summary;
            reserveHistory.Observe(r, frame.Sequence, frame.Captured100ns / 10000);
        }
        RememberLayout(r, frame, layout, r.field?.estimates?.Revised == true);
        return reply;
    }

    // A numeric receipt, scoped to this reader. The opening map and pixels
    // are not retained. The next frame must preserve the companion identity.
    (long frame, long stampMs, int count, int held, int slot, int slots, long first, int ordinal)? opening;
    (long seen, long when, long? prior, int before, int left, int span)? drop;

    void CheckOpening(Reading reading, VisionFrameInfo frame)
    {
        var ctx = reading.field?.context;
        if (ctx?.phase != "battle" || reading.spatial.boundary != "compared")
        {
            opening = null;
            drop = null;
        }
        if (ctx?.phase == "preparation" && reading.field.estimates is { limited: false, capacity: { } stock } &&
            ctx.quantities.Length >= 2)
        {
            int at = Array.IndexOf(ctx.quantities, stock.label);
            var fixedSlot = reading.spatial.anchors[ctx.quantities[at == 0 ? 1 : 0] - 1];
            opening = (frame.Sequence, frame.Captured100ns / 10000, stock.count, stock.held, at,
                ctx.quantities.Length, fixedSlot.first, fixedSlot.ordinal);
            return;
        }

        var change = ctx?.change ?? ctx?.reserve?.change;
        if (change?.opening == null) return;
        var witness = reading.spatial.anchors[change.anchor - 1];
        long now = frame.Captured100ns / 10000;
        int left = int.Parse(reading.labels[change.label - 1].text.Substring(1), System.Globalization.CultureInfo.InvariantCulture);
        if (opening is not { } last || change.opening.frame != last.frame ||
            change.opening.held != last.held || ctx.quantities.Length != last.slots ||
            Array.IndexOf(ctx.quantities, change.label) != last.slot ||
            witness.first != last.first || witness.ordinal != last.ordinal)
            throw new InvalidDataException();

        // Only a new observation can advance the chain. Retain the numeric
        // witness after the earlier suggestion leaves the screen.
        if (change.age_ms == 0)
        {
            if (change.opening.prior is long prior)
            {
                if (drop is not { } old || prior != old.seen || change.before != old.left ||
                    now - change.span_ms < old.when || frame.Sequence <= old.seen) throw new InvalidDataException();
            }
            else if (drop.HasValue || change.before != last.count || now - last.stampMs != change.span_ms)
                throw new InvalidDataException();
            drop = (frame.Sequence, now, change.opening.prior, change.before, left, change.span_ms);
        }
        if (drop is not { } current || current.prior != change.opening.prior || current.left != left ||
            current.before != change.before || current.span != change.span_ms || now - current.when != change.age_ms ||
            change.follow is { } follow && follow.seen != current.seen) throw new InvalidDataException();
    }

    // Check both forecasts against the actual drop and first confirmed rise,
    // including samples with no reserve offer. Only numeric receipts survive.
    readonly GainHistory gains = new();
    internal sealed class GainHistory
    {
        long start, seen, last, lastFrame;
        int left, baseline, value, pairs, unavailable;
        int? first;
        ((long, int) anchor, (long, int) a, (long, int) b, int slot, int slots) strip;
        (long, int) counter;
        GainTiming frozen, recent;
        internal (int, int, GainTiming, GainTiming) Summary =>
            (pairs, unavailable, first.HasValue ? null : frozen, recent);

        void End()
        {
            if (frozen != null && !first.HasValue) unavailable++;
            frozen = null;
            seen = 0;
        }

        internal void Observe(Reading r, long seq, long now)
        {
            var ctx = r.field?.context;
            var change = ctx?.change ?? ctx?.reserve?.change;
            var t = change?.timing;
            if (seen != 0 && (seq <= lastFrame || now <= last || now - last > 1300 || now - start >= 10000))
                End();
            if (ctx?.phase != "battle" || r.spatial.boundary != "compared" || ctx.battle_ms == null ||
                ctx.reserve is { } review && (review.Expired || review.response == null))
            {
                End();
                if (t != null) throw new InvalidDataException();
                return;
            }
            // A new digit takes two frames to confirm. Never time the first one.
            if (ctx.meter == null || change == null || change.age_ms != 0 && change.follow == null)
            {
                if (t != null) throw new InvalidDataException();
                return;
            }
            (long, int) Key(int word)
            {
                var a = r.spatial.anchors[word - 1];
                return (a.first, a.ordinal);
            }
            var ids = (Key(change.anchor), Key(ctx.meter.labels[0]), Key(ctx.meter.labels[1]),
                Array.IndexOf(ctx.quantities, change.label), ctx.quantities.Length);
            int amount = int.Parse(r.labels[change.label - 1].text.Substring(1), System.Globalization.CultureInfo.InvariantCulture);
            int current = ctx.meter.Percent;
            if (change.age_ms == 0)
            {
                if (t != null && (seen == 0 || t.previous != seen || t.seen != seq || t.fixed_ms != 2000 ||
                    t.prior_ms != first || t.prior_ms is <= 0 or >= 10000 || change.follow != null ||
                    last != now - change.span_ms || strip != ids || counter == Key(change.label) ||
                    left != change.before || current < value || current == 100))
                    throw new InvalidDataException();
                End();
                frozen = t;
                first = null;
                start = now;
                seen = seq;
                strip = ids;
                counter = Key(change.label);
                left = amount;
                baseline = current;
            }
            else if (seen == 0 || change.follow.seen != seen || change.follow.at_change != baseline ||
                now - start != change.age_ms || strip != ids || counter != Key(change.label) ||
                amount != left || current < value)
            {
                End();
                if (t != null) throw new InvalidDataException();
                return;
            }
            last = now;
            lastFrame = seq;
            value = current;
            if (current > baseline) first ??= change.age_ms;
            if (t?.seen != frozen?.seen || t != null && (t.previous != frozen.previous ||
                t.prior_ms != frozen.prior_ms || t.fixed_ms != frozen.fixed_ms || t.observed_ms != first ||
                (first is int ms ? t.fixed_error_ms != Math.Abs(ms - t.fixed_ms) ||
                    t.prior_error_ms != Math.Abs(ms - t.prior_ms) :
                    t.fixed_error_ms.HasValue || t.prior_error_ms.HasValue)))
                throw new InvalidDataException();
            if (t?.observed_ms != null && t.seen != recent?.seen)
            {
                pairs++;
                recent = t;
            }
        }
    }

    // Validate the actual frames on the reader thread, including replies
    // superseded before presentation. Keep only the four numeric witnesses.
    readonly ReserveHistory reserveHistory = new();

    internal sealed class ReserveHistory
    {
        long start, seen;
        (int left, int held, int before, long opening, int slot, int slots) row;
        ((long, int) count, (long, int) anchor, (long, int) a, (long, int) b) tracks;
        (long seq, int age, int amount) offer;
        (long seq, int age, int value, int quiet) last;
        (long seq, int age, int value, int revised, int target)? decision;
        (long seq, int age, int value)? first;
        (long seq, int age, int value, int limit)? later;
        (long frame, int limit, int? delay)? carried;
        int? firstGain, liveLimit;
        int validThrough;

        internal void Observe(Reading r, long seq, long now)
        {
            var ctx = r.field?.context;
            if (ctx?.phase != "battle" || r.spatial.boundary != "compared") { seen = 0; return; }
            var check = ctx.reserve;
            var change = ctx.change ?? check?.change;
            if (change?.follow is not { } f) return; // A changing digit can need a second reading.
            if (check != null && check.response == null) return; // Existing five-second reader.
            (long, int) Key(int word)
            {
                var a = r.spatial.anchors[word - 1];
                return (a.first, a.ordinal);
            }
            int left = int.Parse(r.labels[change.label - 1].text.Substring(1), System.Globalization.CultureInfo.InvariantCulture);
            var ids = (Key(change.label), Key(change.anchor), Key(ctx.meter.labels[0]), Key(ctx.meter.labels[1]));
            var counts = (left, change.opening?.held ?? 0, change.before, change.opening?.frame ?? 0,
                Array.IndexOf(ctx.quantities, change.label), ctx.quantities.Length);
            int age = change.age_ms, value = ctx.meter.Percent;
            if (check == null)
            {
                var previous = f.previous_offer;
                if (seen != f.seen)
                {
                    carried = null;
                    if (previous != null)
                    {
                        long dropAt = now - age;
                        if (seen == 0 || last.seq != previous.frame || liveLimit != previous.limit ||
                            previous.first_gain_ms != firstGain || row.left != change.before ||
                            row.held != counts.Item2 || row.opening != counts.Item4 ||
                            row.slot != counts.Item5 || row.slots != counts.Item6 ||
                            tracks.anchor != ids.Item2 || tracks.a != ids.Item3 || tracks.b != ids.Item4 ||
                            last.value != f.before || dropAt - change.span_ms != start + last.age ||
                            dropAt - start > validThrough)
                            throw new InvalidDataException();
                        carried = (previous.frame, previous.limit, previous.first_gain_ms);
                    }
                    firstGain = null;
                    liveLimit = null;
                }
                if (carried.HasValue != (previous != null) || previous != null &&
                    carried.Value != (previous.frame, previous.limit, previous.first_gain_ms))
                    throw new InvalidDataException();
                if (value > f.at_change) firstGain ??= age - f.quiet_ms;
                liveLimit = f.probe > 0 || previous != null || liveLimit.HasValue
                    ? f.interim_probe ?? f.probe : null;
                validThrough = 4999;
                start = now - age;
                seen = f.seen;
                tracks = ids;
                row = counts;
                offer = (seq, age, f.interim_probe ?? f.probe);
                last = (seq, age, value, f.quiet_ms);
                decision = null;
                first = null;
                later = null;
                return;
            }
            var s = check.response;
            if (seen != f.seen || tracks != ids || row != counts || now - start != age ||
                seq <= last.seq || age - last.age is < 1 or > 1300 || value < last.value ||
                f.quiet_ms != (value == last.value ? last.quiet + age - last.age : 0) ||
                offer != (s.previous.frame, s.previous.age_ms, s.previous.probe.Value))
                throw new InvalidDataException();
            decision ??= (seq, age, value, check.probe, s.target);
            if (decision.Value != (check.@checked, check.elapsed_ms, check.observed, s.revised, s.target))
                throw new InvalidDataException();
            if (seq > check.@checked) first ??= (seq, age, value);
            if (first.HasValue != (s.first != null) ||
                s.first != null && first.Value != (s.first.frame, s.first.age_ms, s.first.value.Value))
                throw new InvalidDataException();
            if (age - check.elapsed_ms is >= 2000 and <= 2650)
                later ??= (seq, age, value, s.active.Value);
            if (later.HasValue != (s.later != null) ||
                s.later != null && later.Value != (s.later.frame, s.later.age_ms, s.later.value.Value, s.later.probe.Value))
                throw new InvalidDataException();
            if (value > f.at_change) firstGain ??= age - f.quiet_ms;
            liveLimit = check.Expired ? null : check.CurrentLimit;
            validThrough = s.later == null ? check.elapsed_ms + 2650 : 9999;
            last = (seq, age, value, f.quiet_ms);
        }
    }

    static bool IsCounter(string text)
    {
        if (text.Length is < 2 or > 6) return false;
        bool percent = text.EndsWith("%", StringComparison.Ordinal);
        if (!percent && text[0] is not ('x' or 'X' or '×')) return false;
        string digits = percent ? text.Substring(0, text.Length - 1) : text.Substring(1);
        return (digits.Length == 1 || digits[0] != '0') && digits.All(c => c is >= '0' and <= '9') &&
            (!percent || digits.Length < 3 || digits == "100");
    }

    // Match exact text without retaining the OCR string in the validation witness.
    // The reader-specific key and tags never leave this reader and are not logged.
    sealed class LayoutWitness
    {
        internal readonly int Left, Top, Right, Bottom, Ordinal;
        internal readonly long First, Seen;
        internal readonly int? RightOf;
        internal readonly byte[] Tag;

        internal LayoutWitness(Word word, Anchor anchor, byte[] tag)
        {
            Left = word.left; Top = word.top; Right = word.right; Bottom = word.bottom;
            First = anchor.first; Ordinal = anchor.ordinal; Seen = anchor.seen; RightOf = anchor.right_of;
            Tag = tag;
        }
    }

    LayoutWitness[] SnapshotLayout(Reading reading)
    {
        if (reading.labels.Length == 0) return Array.Empty<LayoutWitness>();
        if (layoutKey == null)
        {
            layoutKey = new byte[32];
            using (var random = RandomNumberGenerator.Create()) random.GetBytes(layoutKey);
        }
        var result = new LayoutWitness[reading.labels.Length];
        var encoding = new UTF8Encoding(false, true);
        using (var hash = new HMACSHA256(layoutKey))
        {
            for (int i = 0; i < result.Length; i++)
            {
                var bytes = encoding.GetBytes(reading.labels[i].text);
                try { result[i] = new LayoutWitness(reading.labels[i], reading.spatial.anchors[i], hash.ComputeHash(bytes)); }
                finally { Array.Clear(bytes, 0, bytes.Length); }
            }
        }
        return result;
    }

    static bool Corresponds(LayoutWitness a, LayoutWitness b)
    {
        long overlap = (long)Math.Max(0, Math.Min(a.Right, b.Right) - Math.Max(a.Left, b.Left)) *
            Math.Max(0, Math.Min(a.Bottom, b.Bottom) - Math.Max(a.Top, b.Top));
        long union = (long)(a.Right - a.Left) * (a.Bottom - a.Top) +
            (long)(b.Right - b.Left) * (b.Bottom - b.Top) - overlap;
        return 4 * overlap >= 3 * union && a.Tag.SequenceEqual(b.Tag);
    }

    static int UniqueMatch(LayoutWitness[] candidates, LayoutWitness target)
    {
        int match = -1;
        for (int i = 0; i < candidates.Length; i++)
        {
            if (!Corresponds(candidates[i], target)) continue;
            if (match >= 0) return -1;
            match = i;
        }
        return match;
    }

    void RememberLayout(Reading reading, VisionFrameInfo frame, LayoutWitness[] layout, bool revised)
    {
        prior = layout != null ? frame : null;
        priorRevised = revised;
        priorCount = reading.labels.Length;
        ForgetLayout();
        priorLayout = layout;
        // Keep the input's interruption, not the boundary inherited from an older frame.
        priorInterrupted = layout != null && (reading.clipped || reading.rejected != 0 || reading.spatial.cue != null);
    }

    void ForgetLayout()
    {
        if (priorLayout != null)
            foreach (var witness in priorLayout) Array.Clear(witness.Tag, 0, witness.Tag.Length);
        priorLayout = null;
    }

    void ReleaseLayoutWitness()
    {
        ForgetLayout();
        if (layoutKey != null) Array.Clear(layoutKey, 0, layoutKey.Length);
        layoutKey = null;
    }

    LayoutWitness[] ValidateLayout(Reading r, VisionFrameInfo frame)
    {
        var s = r.spatial;
        if (s?.anchors == null || s.anchors.Length != r.labels.Length ||
            s.boundary is not ("first" or "geometry" or "gap" or "changed" or "prompt" or "partial" or "compared") ||
            (s.cue != null) != s.cue_word.HasValue || s.cue_word is int index && (index < 1 || index > r.labels.Length) ||
            s.cue is not (null or "reconnect" or "inactivity" or "retry" or "connection")) throw new InvalidDataException();
        bool linked = s.boundary == "compared";
        bool measured = linked || s.boundary == "changed";
        if (s.previous.HasValue != linked || s.unmatched.HasValue != linked || measured != s.changed_tiles.HasValue ||
            (linked && s.changed_tiles is < 0 or >= 48) || (!linked && s.changed_tiles is < 48 or > 192) ||
            measured && (s.cue != null || r.clipped || r.rejected != 0 || prior == null ||
                priorLayout == null || priorInterrupted ||
                frame.Generation != prior.Generation || frame.Capture != prior.Capture ||
                frame.Width != prior.Width || frame.Height != prior.Height ||
                frame.Captured100ns - prior.Captured100ns is <= 0 or > 6500000) ||
            linked && (s.previous != prior.Sequence || prior.Sequence >= frame.Sequence))
            throw new InvalidDataException();
        if (s.row_motion is RowMotion m &&
            (!linked || countersOnly || m.upper < 1 || m.lower < 1 || m.upper > r.labels.Length || m.lower > r.labels.Length ||
             m.dy is > -5 and < 5 || Math.Abs((long)m.dy) > frame.Height / 2 ||
             r.labels[m.upper - 1].bottom + 4 > r.labels[m.lower - 1].top))
            throw new InvalidDataException();
        int linkedCount = 0;
        var ids = new System.Collections.Generic.HashSet<(long, int)>();
        for (int i = 0; i < s.anchors.Length; i++)
        {
            var a = s.anchors[i];
            var w = r.labels[i];
            int cell = (w.left + w.right) * 3 / (2 * frame.Width) + 3 * ((w.top + w.bottom) * 3 / (2 * frame.Height));
            if (a == null || a.cell != cell || a.first <= 0 || a.ordinal is < 1 or > 48 || !ids.Add((a.first, a.ordinal)) ||
                a.seen is < 1 or > uint.MaxValue ||
                (a.seen == 1 ? a.first != frame.Sequence || a.ordinal != i + 1 :
                    !linked || a.first > prior.Sequence || a.seen - 1 > frame.Sequence - a.first) ||
                a.right_of is int position && (position < 1 || position > r.labels.Length ||
                    r.labels[position - 1].right > w.left)) throw new InvalidDataException();
            if (a.seen > 1) linkedCount++;
        }
        if (linked && (linkedCount > priorCount || s.unmatched != priorCount - linkedCount)) throw new InvalidDataException();
        var witnesses = SnapshotLayout(r);
        var matched = new int[witnesses.Length];
        for (int i = 0; i < witnesses.Length; i++)
        {
            matched[i] = -1;
            var witness = witnesses[i];
            if (witness.Seen == 1) continue;
            // An ID is not a correspondence unless the exact immediate prior frame witnesses it.
            int previous = UniqueMatch(priorLayout, witness);
            if (previous < 0 || UniqueMatch(witnesses, priorLayout[previous]) != i) throw new InvalidDataException();
            var old = priorLayout[previous];
            if (witness.First != old.First || witness.Ordinal != old.Ordinal ||
                witness.Seen != Math.Min((long)uint.MaxValue, old.Seen + 1)) throw new InvalidDataException();
            matched[i] = previous;
        }
        if (s.fields == null || s.fields.Length == 0) return witnesses;

        bool RepeatedEdge(int index)
        {
            if (matched[index] < 0) return false;
            var left = witnesses[index].RightOf;
            var before = priorLayout[matched[index]].RightOf;
            if (!left.HasValue || !before.HasValue) return left == before;
            var now = witnesses[left.Value - 1];
            var old = priorLayout[before.Value - 1];
            return now.First == old.First && now.Ordinal == old.Ordinal;
        }
        if (!linked || countersOnly || s.fields.Length > 6) throw new InvalidDataException();
        var claimed = new System.Collections.Generic.HashSet<int>();
        foreach (var group in s.fields)
        {
            if (group?.words == null || group.words.Length is < 1 or > 3 ||
                group.unit is not ("number" or "quantity" or "percent")) throw new InvalidDataException();
            int current = group.value;
            if (current < 1 || current > s.anchors.Length || !s.anchors[current - 1].number_like ||
                s.anchors[current - 1].seen < 2 || !RepeatedEdge(current - 1) || !claimed.Add(current))
                throw new InvalidDataException();
            for (int k = group.words.Length - 1; k >= 0; --k)
            {
                int n = group.words[k];
                if (n < 1 || n > s.anchors.Length || s.anchors[current - 1].right_of != n ||
                    s.anchors[n - 1].number_like || s.anchors[n - 1].seen < 2 ||
                    !RepeatedEdge(n - 1) || !claimed.Add(n))
                    throw new InvalidDataException();
                current = n;
            }
        }
        return witnesses;
    }

    // A window can stop repainting before OCR finishes. Only expose the
    // submitted copy while that exact frame is still on the display.
    internal byte[] CompletedPixels(VisionFrameInfo current) =>
        HasCompletion && submitted == current ? pixels : null;

    // An idle repaint may only verify a result we already received. Do not
    // submit another read or allow an idle heartbeat to renew either deadline.
    internal bool CompleteOnIdleFrame(VisionFrameInfo current)
    {
        if (!HasCompletion || !submitted.CanVerifyOnNewer(current, 650)) return false;
        Finish();
        return true;
    }

    void Finish()
    {
        if (pending == null || stopped) return;
        // The owner can retire and report a timeout even when no ThreadPool
        // callback (worker or timer) has been delivered.
        if (HasTimedOut) { Fail("Text recognition timed out."); return; }
        if (!pending.IsCompleted) return;
        var done = pending;
        pending = null;
        request?.Dispose();
        request = null;
        if (done.IsFaulted || done.IsCanceled || worker.TimedOut)
        {
            _ = done.Exception;
            Fail(worker.TimedOut ? "Text recognition timed out." : "Text reader unavailable. Check the installed runtime.");
            return;
        }
        var reply = done.Result;
        if (reply?.status == "unavailable")
        {
            Fail("Windows text recognition unavailable. Check the OCR language pack.");
            return;
        }
        Result = null;
        Evidence = null;
        if (reply == null || reply.status == "expired" || !submitted.IsFresh(650))
        {
            evidencePixels = null;
            pixels = null;
            Status = "Reading expired. Waiting for fresh text.";
            return;
        }
        Result = reply.reading;
        Evidence = submitted;
        (evidencePixels, pixels) = (pixels, evidencePixels);
        Status = $"Windows OCR · {Result.language} · Prep {Result.prepare_us / 1000d:0.#} ms · OCR {Result.recognize_us / 1000d:0.#} ms";
    }

    // A scene change can leave text and window geometry unchanged. Compare
    // distributed patches on the actual presented frame, without retaining it.
    internal bool SameField(VisionFrameInfo live, byte[] bgra)
    {
        if (Result?.field == null || Evidence == null || Evidence.Capture != live.Capture ||
            Evidence.Generation != live.Generation || Evidence.Sequence > live.Sequence ||
            !Evidence.IsFresh(500) || !live.IsFresh(500) || Evidence.Width != live.Width ||
            Evidence.Height != live.Height || Evidence.Stride != live.Stride) return false;
        if (Evidence.Sequence == live.Sequence) return true;
        int changed = 0;
        for (int y = 0; y < 16; y++)
        for (int x = 0; x < 30; x++)
        {
            int p = (52 + 25 * y) * live.Height / 540 * live.Stride + (112 + 25 * x) * live.Width / 960 * 4;
            if (Math.Abs(bgra[p] - evidencePixels[p]) + Math.Abs(bgra[p+1] - evidencePixels[p+1]) +
                Math.Abs(bgra[p+2] - evidencePixels[p+2]) > 75 && ++changed > 24) return false;
        }
        return true;
    }

    // Never carry a box over changed pixels. A newer matching frame
    // corroborates the same region without extending the OCR deadline.
    internal bool Unchanged(Word w, VisionFrameInfo live, byte[] bgra)
    {
        if (Evidence == null || Evidence.Capture != live.Capture || Evidence.Generation != live.Generation ||
            Evidence.Width != live.Width || Evidence.Height != live.Height || Evidence.Sequence > live.Sequence ||
            !Evidence.IsFresh(650) || !live.IsFresh(650)) return false;
        int left = w.left * 4, right = w.right * 4;
        for (int line = w.top * live.Stride; line < w.bottom * live.Stride; line += live.Stride)
            for (int offset = line + left; offset < line + right; offset++)
                if (evidencePixels[offset] != bgra[offset]) return false;
        return true;
    }

    void Fail(string reason)
    {
        Failed = true;
        Status = reason;
        Dispose();
    }

    public void Dispose()
    {
        if (stopped) return;
        stopped = true;
        ReadingReady = null;
        Result = null;
        Evidence = null;
        evidencePixels = null;
        pixels = null;
        request?.Dispose();
        request = null;
        worker.Stop(false);
        var task = pending;
        pending = null;
        if (task == null)
        {
            ReleaseLayoutWitness();
            worker.Child.Dispose();
        }
        else task.ContinueWith(t =>
        {
            _ = t.Exception;
            ReleaseLayoutWitness();
            worker.Child.Dispose();
        }, TaskScheduler.Default);
    }
}
