using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Security.Cryptography;
using System.Text;

namespace ReflexCore.Studio;

// One row per operator-requested attempt. No window identity, labels,
// frame data or replay coordinates. SG1 remains readable on rollback.
internal sealed class PracticeAttempt
{
    internal enum Finish { Withheld, Interrupted, InBattle, Victory, Defeat }
    internal Guid Run;
    internal DateTime Utc;
    internal int Exercise;
    internal Finish Result;
    internal int Stars = -1, Damage = -1;
    internal int ElapsedMs, Confirmed, Reloads, Zoom, Candidates, RankingUs;
    internal string Layout = "-", Profile = "-";
    internal bool NativeOnly;
    internal string Source = "none";
    internal int[] Costs = new int[3], Plan = new int[7];
    internal int Failure;
    internal string Last = "start";
    internal static string Location => Path.Combine(Path.GetDirectoryName(PracticeRecord.Location), "practice-attempts.v1");

    static readonly string[] Stages = { "start", "phase", "reconnect", "resumed", "village", "tabs", "practice",
        "target", "field", "result", "outline", "widen", "board", "routes", "thinking", "plan", "ranked", "executing",
        "wave", "applied", "progress", "watching", "ended", "scroll" };

    internal static string Fingerprint(GameXUpdate update)
    {
        // The target and boundary masks are normalized to the same grid.
        // Match only the exact initial view, never assume equal boards.
        using var buffer = new MemoryStream();
        using var writer = new BinaryWriter(buffer, Encoding.ASCII, true);
        writer.Write(update.Exercise);
        foreach (var row in update.Map) { writer.Write(row[1]); writer.Write(row[2]); }
        writer.Flush();
        using var hash = SHA256.Create();
        return BitConverter.ToString(hash.ComputeHash(buffer.ToArray()), 0, 12).Replace("-", "");
    }

    internal void Observe(GameXUpdate update)
    {
        if (update.Kind != "progress") Last = update.Kind;
        Profile = update.Profile ?? "-";
        // A previous result can be from a different exercise.
        if (update.Exercise != 0 && update.Kind != "result") Exercise = update.Exercise;
        var v = update.Numbers;
        switch (update.Kind)
        {
            case "reconnect": Reloads++; break;
            case "widen": Zoom = v[0]; break;
            case "board" when Layout == "-":
                Layout = Fingerprint(update);
                Candidates = v[2];
                RankingUs = v[3];
                break;
            case "routes": Costs = (int[])v.Clone(); break;
            case "plan": case "ranked":
                Source = update.Kind == "plan" ? "model" : "native";
                Plan = (int[])v.Clone();
                break;
            case "applied": case "ended": Confirmed = v[0]; break;
        }
    }

    internal void End(PracticeRecord outcome, bool stopped, int code, long elapsed)
    {
        if (outcome != null && (outcome.Run != Run || outcome.Exercise != Exercise ||
            outcome.Kind == PracticeRecord.Evidence.Reported)) throw new InvalidDataException();
        Stars = outcome?.Stars ?? -1;
        Damage = outcome?.Damage ?? -1;
        ElapsedMs = (int)Math.Min(int.MaxValue, elapsed);
        Failure = code;
        Result = stopped ? Finish.Interrupted : outcome?.Kind switch
        {
            PracticeRecord.Evidence.Final => Stars == 0 ? Finish.Defeat : Finish.Victory,
            PracticeRecord.Evidence.Reading => Finish.InBattle,
            _ => Finish.Withheld
        };
    }

    internal bool Final => Result is Finish.Victory or Finish.Defeat;

    static bool Digest(string s) => s.Length == 24 && s.All(c => c is >= 'A' and <= 'F' or >= '0' and <= '9');

    bool Valid()
    {
        bool planned = Source is "model" or "native";
        bool known = Digest(Layout);
        if ((!Digest(Profile) && (Profile != "-" || Last != "start" || known)) || (NativeOnly && Source == "model"))
            return false;
        if (Run == Guid.Empty || Utc.Kind != DateTimeKind.Utc || Utc.Ticks == 0 || Exercise is < 0 or > 2 ||
            !Stages.Contains(Last) || ElapsedMs < 0 || !Enum.IsDefined(typeof(Finish), Result) ||
            Reloads is < 0 or > 1 || Zoom is < 0 or > 4 || Failure is < 0 or > 99 ||
            Confirmed < 0 || Confirmed > (Exercise == 1 ? 59 : 26) || (Confirmed > 0 && !planned) ||
            (known ? Exercise == 0 || Candidates is < 3 or > 43744 || RankingUs is < 1 or > 3600000 :
                Layout != "-" || Candidates != 0 || RankingUs != 0) ||
            Costs.Length != 3 || (!Costs.All(c => c == 0) && (!known || !Costs.All(c => c is >= 1 and <= 100000))) ||
            Plan.Length != 7) return false;
        if (planned)
        {
            if (!known || Costs[0] == 0 || Plan[0] is < 1 or > 3 || Plan[1] is < 0 or > 1 ||
                Plan[2] is < 0 or > 1 || Plan[3] is < 0 or > 2 || Plan[4] is < 0 or > 2 ||
                Plan[5] is < 0 or > 1 || Plan[6] is < 0 or > 60000 || (Plan[6] > 0) != (Source == "model")) return false;
        }
        else if (Source != "none" || Plan.Any(x => x != 0)) return false;
        if (Stars == -1 && Damage == -1) return Result is Finish.Interrupted or Finish.Withheld;
        if (!planned || Result == Finish.Withheld || Stars is < 0 or > 3 || Damage is < 0 or > 100 ||
            (Stars > 0 && Damage == 0) || (Stars > 1 && Damage < 50) || (Stars == 3 && Damage != 100)) return false;
        return !Final || Failure == 0 && Last is ("watching" or "ended") && Confirmed > 0 && (Stars == 3) == (Damage == 100) &&
            (Result == Finish.Defeat ? Stars == 0 && Damage < 50 : Stars > 0);
    }

    internal string Encode()
    {
        if (!Valid()) throw new InvalidDataException();
        var values = new[] { Exercise, (int)Result, Stars, Damage, ElapsedMs, Confirmed, Reloads, Zoom, Candidates, Failure, RankingUs }
            .Concat(Costs).Concat(Plan).Select(x => x.ToString(CultureInfo.InvariantCulture));
        return FormattableString.Invariant($"GXA1 {Run:N} {Utc.Ticks} {Layout} {Source} {Last} {Profile} {(NativeOnly ? 1 : 0)} ") + string.Join(" ", values);
    }

    static PracticeAttempt Decode(string line)
    {
        string[] p = line.Split(' ');
        if (p.Length != 29 || p[0] != "GXA1" || !Guid.TryParseExact(p[1], "N", out var run) ||
            !long.TryParse(p[2], NumberStyles.None, CultureInfo.InvariantCulture, out long ticks) ||
            ticks <= 0 || ticks > DateTime.MaxValue.Ticks) throw new InvalidDataException();
        int[] values = new int[21];
        for (int i = 0; i < values.Length; i++)
            if (!int.TryParse(p[i + 8], NumberStyles.AllowLeadingSign, CultureInfo.InvariantCulture, out values[i]))
                throw new InvalidDataException();
        var row = new PracticeAttempt
        {
            Run = run, Utc = new DateTime(ticks, DateTimeKind.Utc), Layout = p[3], Source = p[4], Last = p[5],
            Profile = p[6], NativeOnly = p[7] == "1",
            Exercise = values[0], Result = (Finish)values[1], Stars = values[2], Damage = values[3],
            ElapsedMs = values[4], Confirmed = values[5], Reloads = values[6], Zoom = values[7],
            Candidates = values[8], Failure = values[9], RankingUs = values[10],
            Costs = values.Skip(11).Take(3).ToArray(), Plan = values.Skip(14).ToArray()
        };
        if (row.Encode() != line) throw new InvalidDataException();
        return row;
    }

    internal static List<PracticeAttempt> Load(string path) =>
        PracticeHistory.Read<PracticeAttempt>(path, 32768, 96, Decode, r => r.Run);

    internal List<PracticeAttempt> Save(string path)
    {
        var rows = Load(path);
        var previous = rows.FirstOrDefault(r => r.Run == Run);
        if (previous != null)
        {
            if (previous.Encode() != Encode()) throw new InvalidDataException();
            return rows;
        }
        rows.Insert(0, this);
        if (rows.Count > 96) rows.RemoveAt(rows.Count - 1);
        PracticeHistory.Publish(path, rows, Load, r => r.Encode());
        return rows;
    }
}
