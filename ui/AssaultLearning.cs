using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text.RegularExpressions;

namespace ReflexCore.Studio;

// Display history has no separate troop evidence and is never imported.
internal sealed class AssaultLesson
{
    const int Limit = 64;
    internal static string Location => Path.Combine(Path.GetDirectoryName(PracticeRecord.Location), "opening-lessons.v1");
    internal readonly Guid Run;
    internal readonly string Profile;
    internal readonly GameXAction Route;
    internal readonly int Engine, Plan, Troops, Stars, Damage;

    internal AssaultLesson(Guid run, string profile, GameXAction route, int engine, int plan, int troops, int stars, int damage)
    {
        if (run == Guid.Empty || !Regex.IsMatch(profile ?? "", @"\A[A-F0-9]{24}\z") ||
            route is not (GameXAction.Random or GameXAction.Here or GameXAction.Goblins) ||
            engine is not (0 or 2 or 3) || plan is not (1 or 2) || troops is < 1 or > 70 ||
            !VillageContract.ValidScore(stars, damage)) throw new InvalidDataException();
        Run = run;
        Profile = profile;
        Route = route;
        Engine = engine;
        Plan = plan;
        Troops = troops;
        Stars = stars;
        Damage = damage;
    }

    static string Encode(AssaultLesson r) => FormattableString.Invariant(
        $"AL1 {r.Run:N} {r.Profile} {r.Route} {r.Engine} {r.Plan} {r.Troops} {r.Stars} {r.Damage}");

    static AssaultLesson Decode(string row)
    {
        string[] fields = row.Split(' ');
        int Value(int i) => int.TryParse(fields[i], NumberStyles.None, CultureInfo.InvariantCulture, out int value)
            ? value : throw new InvalidDataException();
        if (fields.Length != 9 || fields[0] != "AL1" || !Guid.TryParseExact(fields[1], "N", out var run) ||
            !Enum.TryParse<GameXAction>(fields[3], out var route)) throw new InvalidDataException();
        var result = new AssaultLesson(run, fields[2], route, Value(4), Value(5), Value(6), Value(7), Value(8));
        if (Encode(result) != row) throw new InvalidDataException();
        return result;
    }

    static List<AssaultLesson> Read(string path) => PracticeHistory.Read(path, Limit * 96, Limit, Decode, r => r.Run);

    internal void Save(string path)
    {
        var rows = Read(path);
        if (rows.Any(r => r.Run == Run)) throw new InvalidDataException();
        rows.Insert(0, this);
        PracticeHistory.Publish(path, rows.Take(Limit).ToList(), Read, Encode);
    }

    // Merge newest first, then feed the selector in chronological order.
    // A just-saved lesson also held in memory counts exactly once.
    internal static AssaultMemory Recall(string path, string profile, GameXAction route, int engine,
        IEnumerable<AssaultLesson> live)
    {
        var history = live.Concat(Read(path)).Where(r => r != null && r.Profile == profile &&
            r.Route == route && r.Engine == engine).GroupBy(r => r.Run).Select(g => g.First()).Take(16).Reverse();
        var memory = new AssaultMemory(profile);
        foreach (var r in history) memory.Record(r.Plan, r.Stars, r.Damage);
        return memory;
    }
}

// A series lives only between the operator's click and the last result.
// A saved lesson can change an opening but cannot authorize a search.
internal sealed class AssaultSeries
{
    internal readonly int Limit;
    internal readonly string Profile;
    internal int Completed { get; private set; }
    internal int Previous { get; private set; } = -1;
    internal int Damage { get; private set; }
    internal int Stars { get; private set; }
    internal bool Stopped { get; private set; }
    readonly HashSet<Guid> attempts = new();
    Guid pending;

    internal AssaultSeries(int limit, string profile)
    {
        if (limit is not (3 or 5 or 8) || string.IsNullOrEmpty(profile)) throw new ArgumentException();
        Limit = limit;
        Profile = profile;
    }

    internal bool Ready => !Stopped && pending == Guid.Empty && Completed < Limit;
    internal void Stop() => Stopped = true;

    internal void Begin(Guid id)
    {
        if (!Ready || id == Guid.Empty || !attempts.Add(id)) throw new InvalidOperationException();
        pending = id;
    }

    internal void Complete(AssaultLesson lesson)
    {
        if (Stopped || lesson == null || lesson.Run != pending || lesson.Profile != Profile ||
            lesson.Route != GameXAction.Random || lesson.Engine != 0)
        {
            Stop();
            return;
        }
        Completed++;
        Damage += lesson.Damage;
        Stars += lesson.Stars;
        Previous = 101 * lesson.Stars + lesson.Damage;
        pending = Guid.Empty;
    }

    internal string Summary => $"Training · {Completed}/{Limit} verified" +
        (Completed == 0 ? "" : $" · {Stars} stars · {Damage / Completed}% average damage");
}
