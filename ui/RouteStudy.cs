using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Threading;
using System.Web.Script.Serialization;

namespace ReflexCore.Studio;

// A replay is a held decision. Never fill gaps in history or turn a proposal
// into an instruction. The executable receives no identifiers or answer key.
internal sealed class RouteStudy
{
    readonly int[] costs;
    readonly int[][] earlier;

    internal RouteStudy(int[] costs, int[][] previous)
    {
        this.costs = (int[])costs.Clone();
        earlier = previous;
    }

    internal string Request() => new JavaScriptSerializer { MaxJsonLength = 1023, RecursionLimit = 5 }
        .Serialize(new { costs, earlier });

    internal int Cases => earlier.Length;
    internal (int Groups, int Median, int Support) Run(string root, CancellationToken token) =>
        Read(NativeRequest.Run(root, NativeRequest.Route.Study, Request(), token, null, out _));

    internal (int Groups, int Median, int Support) Read(string reply)
    {
        var p = reply?.TrimEnd('\r', '\n').Split(' ');
        int Value(int i) => int.TryParse(p[i], NumberStyles.AllowLeadingSign, CultureInfo.InvariantCulture,
            out var v) && v.ToString(CultureInfo.InvariantCulture) == p[i] ? v : throw new InvalidDataException();
        if (p?.Length != 7 || p[0] != "RR1" ||
            Value(1) != costs[0] || Value(2) != costs[1] || Value(3) != costs[2]) throw new InvalidDataException();
        int groups = Value(4), count = Value(5), median = Value(6);
        if (groups is < 1 or > 3) throw new InvalidDataException();
        var chosen = earlier.Where(x => x[0] == groups).Select(x => x[2]).OrderBy(x => x).ToArray();
        int baseline = Array.IndexOf(costs, costs.Min()) + 1;
        if (count != chosen.Length ||
            (groups != baseline && (count < 3 || earlier.Count(x => x[0] == baseline) < 3)) ||
            median != (count < 3 ? -1 : (chosen[(count - 1) / 2] + chosen[count / 2]) / 2))
            throw new InvalidDataException();
        return (groups, median, count);
    }
}
