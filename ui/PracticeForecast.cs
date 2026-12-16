using System;
using System.Collections.Generic;
using System.Linq;

namespace ReflexCore.Studio;

// Consume the same bounded, validated ledgers as the history view. No new
// recording, model request, game timer assumption or input authority.
internal sealed class PracticeForecast
{
    readonly PracticeAttempt[] recent;
    readonly Dictionary<Guid, PracticeRecord> scores;
    readonly IReadOnlyDictionary<Guid, PracticeIntent> requests;
    readonly List<(long Time, int Damage)> samples = new();
    readonly PracticeAttempt preview;
    readonly PracticeAttempt current;
    string basis = "", pace = "";
    int? estimate;
    int observed;
    long last = -1;
    // Freeze the first mid-battle estimate after deployment. Do not select
    // whichever of many later projections best matches the final screen.
    (int Damage, long At, string Range)? checkpoint;
    int? firstFullSeconds;
    internal string Text => basis + (pace.Length > 0 ? "\n" + pace : "");

    internal PracticeForecast(PracticeAttempt attempt, bool native, IEnumerable<PracticeAttempt> attempts,
        IEnumerable<PracticeRecord> results, IReadOnlyDictionary<Guid, PracticeIntent> intents)
    {
        if (attempt == null) preview = new PracticeAttempt { NativeOnly = native, Utc = DateTime.UtcNow };
        current = attempt ?? preview;
        recent = attempts.ToArray();
        // SG1 keeps one additional personal best. Including it after older
        // defeats expire would bias the sample. Trim before filtering finals.
        scores = results.GroupBy(r => r.Exercise)
            .SelectMany(g => g.OrderByDescending(r => r.Utc).Take(16)).ToDictionary(r => r.Run);
        requests = intents;
    }

    bool SameView(PracticeAttempt row) =>
        row.Run != current.Run && row.Exercise == current.Exercise &&
        row.Profile == current.Profile && row.Layout == current.Layout &&
        row.Layout != "-" && row.Profile != "-" &&
        row.Candidates == current.Candidates && row.Costs.SequenceEqual(current.Costs);

    bool MatchedScore(PracticeAttempt row) =>
        row.Final && row.Failure == 0 && row.Confirmed > 0 &&
        scores.TryGetValue(row.Run, out var score) &&
        score.Kind == PracticeRecord.Evidence.Final && score.Exercise == row.Exercise &&
        score.Stars == row.Stars && score.Damage == row.Damage &&
        score.Utc >= row.Utc && score.Utc <= current.Utc && (score.Utc - row.Utc).TotalMilliseconds <= row.ElapsedMs + 1000;

    static bool Complete(PracticeIntent intent, PracticeAttempt row) =>
        intent.Bound(row) && intent.Stop == "none" && intent.Recheck != "-" &&
        intent.PlanMs >= 0 && intent.DispatchMs >= intent.PlanMs &&
        intent.AppliedMs >= intent.DispatchMs && intent.AppliedMs <= row.ElapsedMs;

    void Compare(string recheck)
    {
        estimate = null;
        int legacy = 0, missing = 0;
        var comparable = new List<int>();
        foreach (var row in recent.Where(SameView))
        {
            // The final plan element is inference time, not an action.
            if (row.Source != current.Source || row.NativeOnly != current.NativeOnly ||
                !row.Plan.Take(6).SequenceEqual(current.Plan.Take(6))) continue;
            if (!requests.TryGetValue(row.Run, out var receipt))
            {
                if (MatchedScore(row)) legacy++;
                continue;
            }
            if (!Complete(receipt, row) || !MatchedScore(row)) { missing++; continue; }
            if (recheck != null && receipt.Recheck != recheck) continue;
            comparable.Add(row.Damage);
        }
        comparable.Sort();
        int n = comparable.Count;
        if (n < 3)
        {
            basis = n == 0 ? "No comparable finals for this plan." :
                $"Same plan · {n} final(s), {string.Join(" / ", comparable)}% damage · Too few to predict.";
            if (legacy > 0) basis += $" {legacy} older result(s) lack a bound request.";
        }
        else
        {
            estimate = (comparable[(n-1)/2] + comparable[n/2]) / 2;
            basis = $"Same view and plan · Median {estimate}% damage · {comparable.Count(d => d == 100)}/{n} full clears";
        }
        if (missing > 0) basis += $" {missing} incomplete or unmatched.";
        if (recheck == null && n > 0) basis += " Initial view only.";
    }

    internal void Observe(GameXUpdate update, long ms)
    {
        preview?.Observe(update);
        switch (update.Kind)
        {
            case "plan": case "ranked":
                Compare(null);
                break;
            case "board" when current.Source != "none":
                Compare(PracticeAttempt.Fingerprint(update));
                break;
            case "wave": case "applied": case "ended":
                // A fresh deployment changes the process being extrapolated.
                ClearPace();
                observed = update.Kind == "applied" ? update.Numbers[0] : 0;
                checkpoint = null;
                firstFullSeconds = null;
                break;
            case "progress" when observed > 0:
                ObserveDamage(ms, update.Numbers[1]);
                break;
        }
    }

    void ClearPace()
    {
        samples.Clear();
        pace = "";
        last = -1;
    }

    internal void Expire(long ms)
    {
        if (last >= 0 && (ms < last || ms-last > 12000)) ClearPace();
    }

    void ObserveDamage(long ms, int damage)
    {
        Expire(ms);
        if (damage >= 100)
        {
            if (checkpoint is { } mark && ms >= mark.At)
                firstFullSeconds ??= (int)Math.Ceiling((ms - mark.At) / 1000.0);
            ClearPace();
            return;
        }
        if (samples.Count > 0)
        {
            var prior = samples[samples.Count - 1];
            if (damage == prior.Damage) return; // A star alone is not a new damage reading.
            if (ms <= prior.Time || damage < prior.Damage) ClearPace();
        }
        last = ms;
        samples.Add((ms, damage));
        samples.RemoveAll(s => ms - s.Time > 24000);
        if (samples.Count > 9) samples.RemoveAt(0);
        pace = "";
        if (samples.Count < 4 || ms - samples[0].Time < 3000) return;

        // Pairwise slopes reduce the impact of a single late frame. This
        // is an observed pace range, not a confidence interval or a deadline.
        var times = new List<int>();
        for (int i = 0; i < samples.Count; i++)
            for (int j = i + 1; j < samples.Count; j++)
            {
                var a = samples[i];
                var b = samples[j];
                if (b.Time - a.Time < 1000) continue;
                times.Add((int)Math.Ceiling((100 - damage) * (b.Time - a.Time) / (1000.0 * (b.Damage - a.Damage))));
            }
        if (times.Count < 3) return;
        times.Sort();
        int trim = times.Count / 5;
        int fast = times[trim], slow = times[times.Count - 1 - trim];
        string range = fast == slow ? $"~{fast}s" : $"{fast}–{slow}s";
        pace = $"At {damage}% · {range} to full clear if this pace holds";
        if (observed == (current.Exercise == 1 ? 59 : 26) && damage is >= 20 and <= 80)
            checkpoint ??= (damage, ms, range);
    }

    internal void Finish(PracticeRecord result, bool interrupted)
    {
        ClearPace();
        if (interrupted) { basis = ""; return; }
        if (result?.Kind != PracticeRecord.Evidence.Final ||
            result.Run != current.Run || result.Exercise != current.Exercise) return;
        if (estimate.HasValue)
            basis = $"Past median {estimate}% · Final {result.Damage}% · Difference {Math.Abs(result.Damage-estimate.Value)} pts";
        if (checkpoint is { } mark)
        {
            string seen = result.Damage < 100 ? $"Final {result.Damage}%" :
                firstFullSeconds.HasValue ? $"100% observed after {firstFullSeconds}s" : "Full clear · Time unknown";
            pace = $"At {mark.Damage}% · Pace estimate {mark.Range} more · {seen}";
        }
    }
}
