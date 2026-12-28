using System;
using System.Collections.Generic;
using System.Linq;

namespace ReflexCore.Studio;

// A comparison belongs to one signed profile, route and engine. A dispatch count, an
// intermediate meter, a disconnect or a stopped request never earns a reward.
internal sealed class AssaultMemory
{
    readonly Queue<(int Plan, int Score)> recent = new();
    internal string Profile { get; }
    internal AssaultMemory(string profile) => Profile = profile;

    internal void Record(int plan, int stars, int damage)
    {
        if (plan is < 1 or > 2 || stars is < 0 or > 3 || damage is < 0 or > 100 ||
            (stars == 3) != (damage == 100) || (stars == 0 && damage >= 50) ||
            (stars > 0 && damage == 0) || (stars > 1 && damage < 50))
            throw new ArgumentOutOfRangeException();
        if (recent.Count == 16) recent.Dequeue();
        recent.Enqueue((plan, damage + stars * 25));
    }

    internal int Next
    {
        get
        {
            int a = recent.Count(r => r.Plan == 1), b = recent.Count - a;
            // Each opening gets two finals. Revisit the other style when
            // it disappears from the most recent five completed attempts.
            int explore = a <= b ? 1 : 2;
            if (Math.Min(a, b) < 2) return explore;
            int last = recent.Last().Plan;
            if (recent.Count >= 5 && recent.Skip(recent.Count - 5).All(r => r.Plan == last)) return 3 - last;
            // Compare the rational means exactly: rounding each mean can
            // turn an exact six-point gap into a value just below six.
            int Sum(int plan) => recent.Where(r => r.Plan == plan).Sum(r => r.Score);
            int diff = Sum(1) * b - Sum(2) * a;
            return Math.Abs(diff) < 6 * a * b ? explore : diff > 0 ? 1 : 2;
        }
    }

    internal string Summary
    {
        get
        {
            string Show(int plan)
            {
                var uses = recent.Where(r => r.Plan == plan).ToArray();
                return uses.Length == 0 ? "—" : $"{uses.Average(r => r.Score):0.#} pts ({uses.Length})";
            }
            return $"{recent.Count} final scores · Wide {Show(1)} · Focused {Show(2)} · Next {(Next == 1 ? "wide line" : "focused push")}";
        }
    }
}
