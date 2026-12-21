using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text;

namespace ReflexCore.Studio;

// A local observation is not a claim about a server-side unlock. Keep the
// strongest final and the latest 16 observations for each exercise.
internal sealed class PracticeRecord
{
    internal enum Evidence { Final, Reading, Reported }
    internal Guid Run;
    internal DateTime Utc;
    internal int Exercise, Stars, Damage;
    internal Evidence Kind;

    internal static string Location => Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
        "ReflexCore", "practice-results.v1");

    bool Valid => Run != Guid.Empty && Utc.Kind == DateTimeKind.Utc && Exercise is 1 or 2 &&
        Stars is >= 0 and <= 3 && Damage is >= 0 and <= 100 && (Stars < 3 || Damage == 100) &&
        (Stars < 2 || Damage >= 50) && (Stars == 0 || Damage > 0) &&
        (Kind is Evidence.Reading or Evidence.Reported || Kind == Evidence.Final && (Stars == 3) == (Damage == 100) &&
            (Stars > 0 || Damage < 50));

    internal string Describe() => Kind switch
    {
        Evidence.Final when Stars == 0 => $"Defeat · 0/3 stars · {Damage}% · Final screen",
        Evidence.Final => $"{Stars}/3 stars · {Damage}% · Final screen",
        Evidence.Reported => $"Win reported · Last seen {Stars}/3 stars · {Damage}%",
        _ => $"{Stars}/3 stars · {Damage}% · In battle only"
    };

    static string Encode(PracticeRecord r) => FormattableString.Invariant(
        $"SG1 {r.Run:N} {r.Utc.Ticks} {r.Exercise} {(int)r.Kind} {r.Stars} {r.Damage}");

    internal static List<PracticeRecord> Load(string path) =>
        PracticeHistory.Read<PracticeRecord>(path, 4096, 34, Decode, r => r.Run);

    static PracticeRecord Decode(string line)
    {
        var p = line.Split(' ');
        if (p.Length != 7 || p[0] != "SG1" || !Guid.TryParseExact(p[1], "N", out var id) ||
            !long.TryParse(p[2], NumberStyles.None, CultureInfo.InvariantCulture, out var ticks) ||
            ticks <= 0 || ticks > DateTime.MaxValue.Ticks || !int.TryParse(p[3], out int exercise) ||
            !int.TryParse(p[4], out int kind) || !int.TryParse(p[5], out int stars) || !int.TryParse(p[6], out int damage))
            throw new InvalidDataException();
        var value = new PracticeRecord { Run = id, Utc = new DateTime(ticks, DateTimeKind.Utc),
            Exercise = exercise, Kind = (Evidence)kind, Stars = stars, Damage = damage };
        if (!value.Valid || Encode(value) != line) throw new InvalidDataException();
        return value;
    }

    internal static PracticeRecord Best(IEnumerable<PracticeRecord> set) =>
        set.Where(r => r.Kind == Evidence.Final).OrderByDescending(r => r.Stars).ThenByDescending(r => r.Damage).FirstOrDefault();

    internal void Save(string path)
    {
        if (!Valid) throw new InvalidDataException();
        var rows = Load(path);
        var previous = rows.FirstOrDefault(r => r.Run == Run);
        if (previous != null)
        {
            if (Encode(previous) != Encode(this)) throw new InvalidDataException();
            return;
        }
        rows.Insert(0, this);
        var retained = rows.GroupBy(r => r.Exercise).SelectMany(g => g.Take(16).Concat(new[] { Best(g) }))
            .Where(r => r != null).Distinct().OrderByDescending(r => r.Utc).ToList();
        PracticeHistory.Publish(path, retained, Load, Encode);
    }
}

// Shared bounded, round-tripped publication. A damaged history is never reset implicitly.
internal static class PracticeHistory
{
    internal static List<T> Read<T>(string path, int bytes, int limit, Func<string, T> decode, Func<T, Guid> key)
    {
        var items = new List<T>();
        var info = new FileInfo(path);
        if (!info.Exists) return items;
        if (info.Length == 0 || info.Length > bytes || (info.Attributes & FileAttributes.ReparsePoint) != 0)
            throw new InvalidDataException();
        using var stream = File.Open(path, FileMode.Open, FileAccess.Read, FileShare.Read);
        if (stream.Length != info.Length) throw new InvalidDataException();
        using var reader = new StreamReader(stream, Encoding.ASCII, false);
        for (string line; (line = reader.ReadLine()) != null;)
        {
            if (items.Count >= limit) throw new InvalidDataException();
            var value = decode(line);
            if (items.Any(r => key(r) == key(value))) throw new InvalidDataException();
            items.Add(value);
        }
        return items;
    }

    internal static void Publish<T>(string path, List<T> retained, Func<string, List<T>> load, Func<T, string> encode)
    {
        string tmp = path + "." + Guid.NewGuid().ToString("N") + ".tmp";
        bool owned = false;
        try
        {
            using (var stream = File.Open(tmp, FileMode.CreateNew, FileAccess.Write, FileShare.None))
            {
                owned = true;
                using var writer = new StreamWriter(stream, Encoding.ASCII);
                foreach (var row in retained) writer.WriteLine(encode(row));
                writer.Flush();
                stream.Flush(true);
            }
            if (!load(tmp).Select(encode).SequenceEqual(retained.Select(encode))) throw new InvalidDataException();
            if (File.Exists(path))
            {
                if ((File.GetAttributes(path) & FileAttributes.ReparsePoint) != 0) throw new InvalidDataException();
                File.Replace(tmp, path, null);
            }
            else File.Move(tmp, path);
            owned = false;
        }
        finally { if (owned) File.Delete(tmp); }
    }
}
