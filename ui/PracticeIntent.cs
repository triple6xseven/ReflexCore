using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Security.Cryptography;
using System.Text;

namespace ReflexCore.Studio;

// GXI1 is the write-ahead intent and join key for GXA1. It never contains a
// second score, a window handle, a screenshot or replayable input.
internal sealed class PracticeIntent
{
    internal Guid Run;
    internal DateTime Utc;
    internal bool Bridge, Native;
    internal int Choice;
    internal string Profile;
    internal string Entry = "-", Recheck = "-";
    internal int FirstMs = -1, FieldMs = -1, PlanMs = -1, DispatchMs = -1, AppliedMs = -1;
    internal int Scrolls, Prior = -1;
    internal string Stop = "none";
    internal string Settlement = "-";
    internal static string Location => Path.Combine(Path.GetDirectoryName(PracticeRecord.Location), "practice-requests.v1");

    static string Hash(string text)
    {
        using var sha = SHA256.Create();
        return BitConverter.ToString(sha.ComputeHash(Encoding.ASCII.GetBytes(text))).Replace("-", "");
    }

    // One attempt. No exercise substitution, deadline override or custom planner from the caller.
    string Identity(int choice) => FormattableString.Invariant(
        $"GXI1 {Run:N} {Utc.Ticks} {(Bridge ? 1 : 0)} {choice} {(Native ? 1 : 0)} {Profile}");
    string Digest(int choice) => Hash(Identity(choice) + " solo_practice 1 420000");
    internal bool Matches(int choice) => Bridge && Digest(Choice) == Digest(choice);

    internal void Observe(GameXUpdate update, int elapsed)
    {
        switch (update.Kind)
        {
            case "village": case "result": case "tabs": case "practice": case "target": case "field":
                if (FirstMs < 0) { Entry = update.Kind; FirstMs = elapsed; }
                if (update.Kind == "field") FieldMs = elapsed;
                break;
            case "scroll": Scrolls++; break;
            case "board":
                if (PlanMs >= 0) Recheck = PracticeAttempt.Fingerprint(update);
                else Prior = update.Numbers[4];
                break;
            case "plan": case "ranked": PlanMs = elapsed; break;
            case "executing": DispatchMs = elapsed; break;
            case "applied": case "ended": if (AppliedMs < 0) AppliedMs = elapsed; break;
        }
    }

    string Stamp => FormattableString.Invariant(
        $"{Entry} {FirstMs} {FieldMs} {PlanMs} {DispatchMs} {AppliedMs} {Scrolls} {Prior} {Recheck} {Stop}");

    string Proof(PracticeAttempt attempt) => Hash(Digest(Choice) + " " + Stamp + " " + attempt.Encode());
    internal bool Bound(PracticeAttempt attempt) => attempt != null && Settlement != "-" &&
        attempt.Run == Run && attempt.Utc == Utc && attempt.NativeOnly == Native &&
        (attempt.Profile == Profile || attempt.Last == "start" && attempt.Profile == "-") &&
        (Choice == 0 || Choice == attempt.Exercise) && Proof(attempt) == Settlement;

    static bool Hex(string value, int length) =>
        value.Length == length && value.All(c => c is >= 'A' and <= 'F' or >= '0' and <= '9');

    string Encode()
    {
        if (Run == Guid.Empty || Utc.Kind != DateTimeKind.Utc || Utc.Ticks == 0 || Choice is < 0 or > 2 ||
            (Bridge && !Native) || !Hex(Profile, 24) || (Settlement != "-" && !Hex(Settlement, 64)) ||
            Entry is not ("-" or "village" or "result" or "tabs" or "practice" or "target" or "field") ||
            Stop is not ("none" or "local" or "bridge" or "deadline" or "input_or_window") ||
            (Recheck != "-" && !Hex(Recheck, 24)) || Prior is < -1 or > 1 || Scrolls is < 0 or > 12 ||
            FirstMs < -1 || FieldMs < -1 || PlanMs < -1 || DispatchMs < -1 || AppliedMs < -1)
            throw new InvalidDataException();
        return Identity(Choice) + " " + Digest(Choice) + " " + Stamp + " " + Settlement;
    }

    static PracticeIntent Decode(string line)
    {
        var p = line.Split(' ');
        int Number(int index) => int.TryParse(p[index], NumberStyles.AllowLeadingSign, CultureInfo.InvariantCulture,
            out var result) ? result : throw new InvalidDataException();
        if (p.Length != 19 || !Guid.TryParseExact(p[1], "N", out var id) ||
            !long.TryParse(p[2], NumberStyles.None, CultureInfo.InvariantCulture, out var ticks) ||
            ticks <= 0 || ticks > DateTime.MaxValue.Ticks) throw new InvalidDataException();
        var intent = new PracticeIntent
        {
            Run = id, Utc = new DateTime(ticks, DateTimeKind.Utc), Bridge = p[3] == "1", Choice = Number(4),
            Native = p[5] == "1", Profile = p[6], Entry = p[8], FirstMs = Number(9), FieldMs = Number(10),
            PlanMs = Number(11), DispatchMs = Number(12), AppliedMs = Number(13), Scrolls = Number(14),
            Prior = Number(15), Recheck = p[16], Stop = p[17], Settlement = p[18]
        };
        if (intent.Encode() != line) throw new InvalidDataException();
        return intent;
    }

    internal static List<PracticeIntent> Load(string path) =>
        PracticeHistory.Read<PracticeIntent>(path, 49152, 96, Decode, r => r.Run);

    internal void Reserve(string path)
    {
        var rows = Load(path);
        if (rows.Any(r => r.Run == Run) || Settlement != "-") throw new InvalidDataException();
        rows.Insert(0, this);
        if (rows.Count > 96) rows.RemoveAt(96);
        PracticeHistory.Publish(path, rows, Load, r => r.Encode());
    }

    internal void Seal(string path, PracticeAttempt attempt)
    {
        var rows = Load(path);
        var previous = rows.FirstOrDefault();
        if (previous == null || previous.Settlement != "-" || previous.Digest(previous.Choice) != Digest(Choice))
            throw new InvalidDataException();
        Settlement = Proof(attempt);
        if (!Bound(attempt)) throw new InvalidDataException();
        rows[0] = this;
        PracticeHistory.Publish(path, rows, Load, r => r.Encode());
    }
}
