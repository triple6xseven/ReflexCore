using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text.RegularExpressions;

namespace ReflexCore.Studio;

// Display-only receipts. Never used by the selector, Bridge or ordinary village history.
internal sealed class AssaultResult
{
    internal const int Limit = 24;
    internal static string Location => Path.Combine(Path.GetDirectoryName(PracticeRecord.Location), "experimental-results.v1");
    readonly Guid id;
    readonly DateTime started;
    readonly string profile, revision;
    readonly GameXAction route;
    readonly int engine, plan;
    int sent, observed, abilities, abilityChanges, issue, method = -1, stars = -1, damage = -1;
    int troopChanges, firstThree, fourth;
    internal AssaultLesson Lesson { get; private set; }
    bool finished;

    internal AssaultResult(Guid id, DateTime utc, string profile, string revision, GameXAction route, int engine, int plan)
    {
        this.id = id;
        started = utc;
        this.profile = profile;
        this.revision = revision;
        this.route = route;
        this.engine = engine;
        this.plan = plan;
    }

    // Only decoded GX1 packets. A live meter, a command or a provisional score cannot settle an attempt.
    internal void Observe(GameXUpdate update)
    {
        if (finished) throw new InvalidDataException();
        var v = update.Numbers;
        if (update.Kind == "sectors")
        {
            method = v[0];
            // An unlabelled row becomes usable only when the controller
            // separately verified the five consecutive actor bars.
            if (v.Length == 4 && v[3] is 3 or 4) troopChanges = firstThree + (v[3] == 4 ? fourth : 0);
        }
        if (update.Kind != "order") return;
        sent += v[1];
        observed += v[2];
        if (v[0] is 1 or 7 or 8 or 9) troopChanges += v[2];
        if (v[0] is 19 or 20 or 21) firstThree += v[2];
        if (v[0] == 22) fourth += v[2];
        if (v[0] == 16) { abilities = v[1]; abilityChanges = v[2]; }
    }

    internal void Finish(int code, int[] final)
    {
        if (finished) throw new InvalidDataException();
        finished = true;
        issue = code;
        if (code == 0 && sent > 0 && final?.Length == 2 && VillageContract.ValidScore(final[0], final[1]))
        {
            (stars, damage) = (final[0], final[1]);
            // Fight here can join after damage has already been dealt. The
            // final score describes the whole battle, not our opening.
            if (route != GameXAction.Here && engine != 1 && troopChanges > 0)
                Lesson = new AssaultLesson(id, profile, route, engine, plan, troopChanges, stars, damage);
        }
    }

    static string Encode(AssaultResult r) => FormattableString.Invariant(
        $"AX1 {r.id:N} {r.started.Ticks} {r.profile} {r.revision} {r.route} {r.engine} {r.plan} {r.method} {r.sent} {r.observed} {r.abilities} {r.abilityChanges} {r.issue} {r.stars} {r.damage}");

    static AssaultResult Decode(string line)
    {
        var p = line.Split(' ');
        int Number(int index, int min, int max)
        {
            if (!int.TryParse(p[index], NumberStyles.AllowLeadingSign, CultureInfo.InvariantCulture, out var n) ||
                n < min || n > max) throw new InvalidDataException();
            return n;
        }
        if (p.Length != 16 || p[0] != "AX1" || !Guid.TryParseExact(p[1], "N", out var id) || id == Guid.Empty ||
            !long.TryParse(p[2], NumberStyles.None, CultureInfo.InvariantCulture, out long ticks) || ticks <= 0 ||
            ticks > DateTime.MaxValue.Ticks || !Regex.IsMatch(p[3], @"\A[A-F0-9]{24}\z") ||
            !Regex.IsMatch(p[4], @"\A(?:[a-f0-9]{7}|local)\z") ||
            p[5] is not ("Here" or "Random" or "Goblins")) throw new InvalidDataException();
        var r = new AssaultResult(id, new DateTime(ticks, DateTimeKind.Utc), p[3], p[4],
            (GameXAction)Enum.Parse(typeof(GameXAction), p[5]), Number(6, 0, 3), Number(7, 1, 2))
        {
            finished = true, method = Number(8, -1, 4), sent = Number(9, 0, 70), observed = Number(10, 0, 70),
            abilities = Number(11, 0, 4), abilityChanges = Number(12, 0, 4), issue = Number(13, 0, 99),
            stars = Number(14, -1, 3), damage = Number(15, -1, 100)
        };
        if (Encode(r) != line || r.observed > r.sent || r.abilityChanges > r.abilities ||
            r.abilityChanges > r.observed || r.abilities - r.abilityChanges > r.sent - r.observed ||
            r.engine == 1 && r.plan != 1 || r.method >= 0 &&
            (r.engine < 2 ? r.method != 0 : r.method != r.engine && r.method is not (1 or 4)) ||
            (r.stars == -1) != (r.damage == -1) || r.stars >= 0 &&
            (r.issue != 0 || r.sent == 0 || !VillageContract.ValidScore(r.stars, r.damage))) throw new InvalidDataException();
        return r;
    }

    internal static List<AssaultResult> Read(string path) => PracticeHistory.Read(path, Limit * 160, Limit, Decode, r => r.id);

    internal void Save(string path)
    {
        if (!finished) throw new InvalidDataException();
        var rows = Read(path);
        if (rows.Any(r => r.id == id)) throw new InvalidDataException();
        rows.Insert(0, this);
        PracticeHistory.Publish(path, rows.Take(Limit).ToList(), Read, Encode);
    }

    string Describe()
    {
        string mode = engine switch { 1 => "Rust only", 2 => "Force AI", 3 => "Rust + AI", _ => "Default" };
        if (method is 1 or 4) mode += method == 4 ? " (Rust after timeout)" : " (Rust fallback)";
        else if (method < 0 && engine >= 2) mode += " (no target reading)";
        string score = stars >= 0 ? $"{damage}% · {stars}/3 stars" : issue > 0 ? $"GX-{issue:00} · No final" : "No final";
        string ability = abilities == 0 ? "" : $" · Abilities {abilities} sent, " +
            (abilityChanges == 0 ? "0 observed" : $"{abilityChanges} dimmed with health visible");
        return $"{started.ToLocalTime():dd MMM HH:mm:ss} · {route} · {score} · {mode} · {(plan == 1 ? "wide" : "focused")} · {revision}\n" +
            $"{sent} sent, {observed} immediate changes{ability}";
    }

    internal static string Summary(IEnumerable<AssaultResult> session, IEnumerable<AssaultResult> saved)
    {
        var recent = session.Concat(saved).GroupBy(x => x.id).Select(g => g.First()).Take(Limit).ToArray();
        if (recent.Length == 0) return "";
        return $"{recent.Count(x => x.stars >= 0)} final screens in {recent.Length} attempts\n" +
            string.Join("\n", recent.Take(5).Select(x => x.Describe()));
    }
}
