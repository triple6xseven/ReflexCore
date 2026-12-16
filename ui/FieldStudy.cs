using System;
using System.IO;
using System.Linq;
using System.Security.Cryptography;
using System.Text;
using System.Threading;
using System.Web.Script.Serialization;

namespace ReflexCore.Studio;

// FS1 is a read-only display ledger. Recompute from the diagram alone and
// keep all results inside the review window. Never route them to GameXUpdate.
internal static class FieldStudy
{
    internal sealed class Reply
    {
        public string digest { get; set; }
        public WindowTextReader.Comparison[] estimates { get; set; }
    }

    static JavaScriptSerializer Wire() => new() { MaxJsonLength = 512 * 1024, RecursionLimit = 12 };

    internal static string Request(PracticeReview[] clip) => Wire().Serialize(clip.Select(f => new
    {
        ms = f.Time, tracked = f.Values[11], pitch = f.Values[1],
        // Omit row number and every previously selected ring.
        rows = f.Map.Select(row => new[] { row[1], row[2], row[3] }).ToArray()
    }).ToArray());

    internal static WindowTextReader.Comparison[] Read(PracticeReview[] clip, string reply)
    {
        if (string.IsNullOrEmpty(reply) || reply.Length > 512 * 1024) throw new InvalidDataException();
        using var sha = SHA256.Create();
        string digest = BitConverter.ToString(sha.ComputeHash(Encoding.UTF8.GetBytes(Request(clip)))).Replace("-", "");
        var r = Wire().Deserialize<Reply>(reply);
        if (r?.digest != digest || r.estimates?.Length != clip.Length) throw new InvalidDataException();
        int first = 0;
        for (int i = 0; i < clip.Length; i++)
        {
            var p = r.estimates[i];
            if (p == null) { first = 0; continue; }
            if (p.recheck == null) first = i + 1;
            var scan = clip[i];
            if (p.capacity != null || p.diagram == null || !p.Valid || !p.BoundTo(i + 1) ||
                p.frozen != null && (p.frozen.previous != i || p.frozen.anchor != first ||
                    p.frozen.hold != null && (i == 0 || r.estimates[i - 1]?.Revised != true)) ||
                scan.Values[11] != 3 || scan.Values[1] == 0 ||
                p.recheck != null && (i == 0 || r.estimates[i - 1] == null || r.estimates[i - 1].limited ||
                    scan.Time - clip[i - 1].Time > 1800 || Math.Abs(scan.Values[1] - clip[i - 1].Values[1]) > 10) ||
                p.retained && p.recheck == null) throw new InvalidDataException();
            for (int k = 0; k < scan.Map.Length; k++)
                if (!p.diagram[k].Take(4).SequenceEqual(scan.Map[k].Take(4))) throw new InvalidDataException();
        }
        return r.estimates;
    }

    internal static WindowTextReader.Comparison[] Run(string root, PracticeReview[] clip, CancellationToken stop)
    {
        var reply = NativeRequest.Run(root, NativeRequest.Route.Replan, Request(clip), stop, null, out _);
        stop.ThrowIfCancellationRequested();
        return Read(clip, reply);
    }
}
