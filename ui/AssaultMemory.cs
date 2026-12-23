using System;
using System.Collections.Generic;
using System.Linq;

namespace ReflexCore.Studio;

// A session belongs to one signed profile and route. An attempt with a
// dispatch can count toward comparison coverage without earning a reward.
internal sealed class AssaultMemory
{
    readonly Queue<(int Plan, int? Score)> recent = new();
    internal string Profile { get; }
    internal AssaultMemory(string profile) => Profile = profile;

    internal void Record(int plan, int? stars, int? damage)
    {
        if (plan is < 1 or > 2 || stars.HasValue != damage.HasValue)
            throw new ArgumentOutOfRangeException();
        int? score = null;
        if (stars is int s && damage is int d)
        {
            if (s is < 0 or > 3 || d is < 0 or > 100 || (s == 3) != (d == 100) ||
                (s == 0 && d >= 50) || (s > 0 && d == 0) || (s > 1 && d < 50))
                throw new ArgumentOutOfRangeException();
            score = d + s * 25;
        }
        if (recent.Count == 16) recent.Dequeue();
        recent.Enqueue((plan, score));
    }

    internal int Next
    {
        get
        {
            int a = recent.Count(r => r.Plan == 1), b = recent.Count - a;
            // Explore by attempts that sent orders, not readable scores.
            // Compare performance only once both plans have two verified finals.
            int explore = a <= b ? 1 : 2;
            if (recent.Count >= 5)
            {
                int last = recent.Last().Plan;
                if (recent.Skip(recent.Count - 5).All(r => r.Plan == last)) return 3 - last;
            }
            int[] Scores(int plan) => recent.Where(r => r.Plan == plan && r.Score.HasValue)
                .Select(r => r.Score.Value).ToArray();
            int[] left = Scores(1), right = Scores(2);
            if (left.Length < 2 || right.Length < 2) return explore;
            double diff = left.Average() - right.Average();
            return Math.Abs(diff) < 6 ? explore : diff > 0 ? 1 : 2;
        }
    }

    internal string Stats => $"Recent this session · {recent.Count} attempts with orders · {recent.Count(r => r.Score.HasValue)} verified scores";
    internal string Summary => $"{Stats} · Next {(Next == 1 ? "wide line" : "focused push")}";
}
