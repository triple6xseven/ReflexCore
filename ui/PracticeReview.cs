using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text;

namespace ReflexCore.Studio;

// FS1 is a display-only excerpt exported from the native observer. It cannot
// represent input, window identity, an exercise ID, a battle timer or a result.
internal sealed class PracticeReview
{
    internal static string Location => Path.Combine(Path.GetDirectoryName(PracticeRecord.Location), "practice-field-review.v1");
    internal readonly int[] Values;
    internal readonly int[][] Map;
    internal int Time => Values[0];
    internal bool Proposed => Values[17] > 0;
    internal int Groups => Values.Skip(6).Take(3).Count(x => x > 0);
    internal string Distribution => string.Join(" / ", Values.Skip(6).Take(3).Where(x => x > 0).Select(x => $"{x}%"));
    internal string Decision => Values[17] switch
    {
        1 => "New proposal from the visible geometry",
        2 => "Kept the lowest-cost proposal",
        3 => "Kept the previous split · small cost change",
        4 => "Changed the proposal after rescoring",
        5 => "Kept a rechecked proposal at the time limit",
        _ when Values[11] < 3 => "Waiting for three stable observations",
        _ when Values[1] == 0 => "Card spacing uncertain",
        _ when Values[4] == 0 => "No stable approach",
        _ => "No proposal for this observation"
    };

    static int Number(string part, int max)
    {
        if (part.Length > 10 || !int.TryParse(part, NumberStyles.None, CultureInfo.InvariantCulture, out var n) ||
            n < 0 || n > max) throw new InvalidDataException();
        return n;
    }

    static readonly int[] Limits = { 220000, 870, 110, 80, 64, 2048, 100, 100, 100, 100, 500000,
        3, 1, 100000, 100000, 100000, 8, 5 };

    PracticeReview(string line)
    {
        if (line.Length > 920) throw new InvalidDataException();
        var parts = line.Split(' ');
        if (parts.Length != Limits.Length + 64) throw new InvalidDataException();
        var v = Values = Limits.Select((max, i) => Number(parts[i], max)).ToArray();
        Map = new int[16][];
        int[] counts = new int[5];
        int offset = Limits.Length;
        for (int i = 0; i < Map.Length; i++)
        {
            var row = Map[i] = new int[5];
            row[0] = i;
            for (int k = 1; k <= 4; k++)
            {
                row[k] = Number(parts[offset++], 0x3fffffff);
                for (int bits = row[k]; bits > 0; bits &= bits - 1) counts[k]++;
            }
            if ((row[4] & ~row[3]) != 0) throw new InvalidDataException();
        }
        // Projection can merge neighboring features. It cannot invent new ones.
        bool Consistent(int dots, int observations) => dots <= observations && (dots == 0) == (observations == 0);
        if (counts[1] == 0 || v[2] < 27 || v[1] is > 0 and < 295 || v[11] == 0 ||
            !Consistent(counts[2], v[3]) || !Consistent(counts[3], v[4]) ||
            counts[4] != Groups || v[16] > v[4] || v[16] < Groups ||
            (!Proposed ? (v[5] | v[6] | v[7] | v[8] | v[9] | v[13] | v[14] | v[15]) != 0 :
                v[11] != 3 || v[1] == 0 || v[3] < 4 || v[4] == 0 || v[6] == 0 || v[7] == 0 && v[8] > 0 ||
                v[6] + v[7] + v[8] + v[9] != 100 || v[9] is not (10 or 20) || v[15] == 0 ||
                (v[17] == 5 ? v[5] != 0 || v[12] != 1 : v[5] == 0 || v[14] == 0 || v[14] > v[13])))
            throw new InvalidDataException();
    }

    internal static PracticeReview[][] Read(string path)
    {
        if ((File.GetAttributes(path) & FileAttributes.ReparsePoint) != 0) throw new InvalidDataException();
        using var stream = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.Read);
        if (stream.Length is < 16 or > 524288) throw new InvalidDataException();
        using var input = new StreamReader(stream, Encoding.ASCII, false);
        var clips = new List<PracticeReview[]>();
        for (string line; (line = input.ReadLine()) != null;)
        {
            if (clips.Count >= 4 || !line.StartsWith("FS1 ", StringComparison.Ordinal)) throw new InvalidDataException();
            int n = Number(line.Substring(4), 256);
            if (n < 3) throw new InvalidDataException();
            var frames = new PracticeReview[n];
            for (int i = 0; i < n; i++)
            {
                var f = frames[i] = new PracticeReview(input.ReadLine() ?? throw new InvalidDataException());
                if (i == 0 ? f.Time != 0 || f.Values[11] != 1 :
                    f.Time <= frames[i - 1].Time || f.Values[11] > frames[i - 1].Values[11] + 1)
                    throw new InvalidDataException();
            }
            clips.Add(frames);
        }
        if (clips.Count == 0) throw new InvalidDataException();
        return clips.ToArray();
    }
}
