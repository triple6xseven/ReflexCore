using System;
using System.IO;
using System.Linq;
using System.Security.Cryptography;
using System.Text;
using System.Threading;
using System.Web.Script.Serialization;
using Comparison = ReflexCore.Studio.WindowTextReader.Comparison;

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

    static string Payload(PracticeReview[] clip, bool delayed) =>
        delayed ? "{\"two_view_reserve\":" + Request(clip) + "}" : Request(clip);

    internal static Comparison[] Read(PracticeReview[] clip, string reply) => Parse(clip, reply, false);

    static Comparison[] Parse(PracticeReview[] clip, string reply, bool delayed)
    {
        if (string.IsNullOrEmpty(reply) || reply.Length > 512 * 1024) throw new InvalidDataException();
        using var sha = SHA256.Create();
        string digest = BitConverter.ToString(sha.ComputeHash(Encoding.UTF8.GetBytes(Payload(clip, delayed)))).Replace("-", "");
        var r = Wire().Deserialize<Reply>(reply);
        if (r?.digest != digest || r.estimates?.Length != clip.Length) throw new InvalidDataException();
        int first = 0;
        for (int i = 0; i < clip.Length; i++)
        {
            var p = r.estimates[i];
            if (p == null) { first = 0; continue; }
            if (p.recheck == null) first = i + 1;
            var scan = clip[i];
            var prior = i == 0 ? null : r.estimates[i - 1];
            if (p.capacity != null || p.diagram == null || !p.Valid || !p.BoundTo(i + 1) ||
                !delayed && p.TrialData || !p.Follows(prior?.Revised == true, prior?.confirmation) ||
                p.frozen != null && (p.frozen.previous != i || p.frozen.anchor != first) ||
                scan.Values[11] != 3 || scan.Values[1] == 0 ||
                p.recheck != null && (prior == null || prior.limited ||
                    scan.Time - clip[i - 1].Time > 1800 || Math.Abs(scan.Values[1] - clip[i - 1].Values[1]) > 10) ||
                p.retained && p.recheck == null) throw new InvalidDataException();
            for (int k = 0; k < scan.Map.Length; k++)
                if (!p.diagram[k].Take(4).SequenceEqual(scan.Map[k].Take(4))) throw new InvalidDataException();
        }
        return r.estimates;
    }

    internal static Comparison[] Run(string root, PracticeReview[] clip, CancellationToken stop) =>
        Evaluate(root, clip, stop, false);

    internal static Comparison[] WaitForCover(string root, PracticeReview[] clip, CancellationToken stop) =>
        Evaluate(root, clip, stop, true);

    static Comparison[] Evaluate(string root, PracticeReview[] clip, CancellationToken stop, bool delayed)
    {
        stop.ThrowIfCancellationRequested();
        var reply = NativeRequest.Run(root, NativeRequest.Route.Replan, Payload(clip, delayed), stop, null, out _);
        stop.ThrowIfCancellationRequested();
        return Parse(clip, reply, delayed);
    }

    // Both runs use the same clip. Score incoming routes against the new
    // view, before the next choice. Exclude the common opener and unbound pairs.
    internal static string Compare(Comparison[] first, Comparison[] wait)
    {
        int lower = 0, same = 0, higher = 0, lost = 0, now = 0, later = 0, total = 0;
        for (int i = 1; i < first.Length; i++)
        {
            if (first[i - 1] == null && wait[i - 1] == null) continue;
            var a = first[i];
            var b = wait[i];
            if (a?.frozen?.prior_coverage == null || b?.frozen?.prior_coverage == null ||
                a.frozen.anchor != b.frozen.anchor || a.recovery.features != b.recovery.features)
            {
                lost++;
                continue;
            }
            if (a.frozen.anchor == i) continue;
            if (b.recheck[1] < a.recheck[1]) lower++;
            else if (b.recheck[1] == a.recheck[1]) same++;
            else higher++;
            now += a.frozen.prior_coverage.Value;
            later += b.frozen.prior_coverage.Value;
            total += a.recovery.features;
        }
        return total == 0 ? "No later views could be compared." :
            $"Next work if waiting · {lower} lower · {same} tied · {higher} higher · {lost} unavailable\n" +
            $"If stalled · Wait {later} vs immediate {now} of {total} patches";
    }
}
