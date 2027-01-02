// Independent process. Studio and the observer never open truth.tsv.
// A matched digest alone carries no information about the producer.
using System;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Text;
using System.Web.Script.Serialization;

internal static class ReplayAssessment
{
    static readonly byte[] Expected = Encoding.ASCII.GetBytes("Report 042\r\n");

    static void WriteNew(string path, byte[] bytes)
    {
        using var output = new FileStream(path, FileMode.CreateNew, FileAccess.Write, FileShare.None);
        output.Write(bytes, 0, bytes.Length);
        output.Flush(true);
    }

    static string Bytes(string path)
    {
        try
        {
            if ((File.GetAttributes(path) & FileAttributes.ReparsePoint) != 0) throw new InvalidDataException();
            using var f = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.Read);
            if (f.Length > 4096) throw new InvalidDataException();
            var b = new byte[f.Length];
            if (f.Read(b, 0, b.Length) != b.Length) return "unknown";
            return b.SequenceEqual(Expected) ? "match" : "different";
        }
        catch (FileNotFoundException) { return "absent"; }
        catch (IOException) { return "unknown"; }
    }

    static int Main(string[] args)
    {
        if (args.Length != 7 || !int.TryParse(args[2], out var pid) ||
            !int.TryParse(args[3], out int trial) || trial < 1 ||
            !Guid.TryParseExact(args[4], "N", out var attempt) ||
            !long.TryParse(args[6], out var began)) return 2;
        try
        {
            string root = Path.GetFullPath(args[1]);
            if (root.StartsWith(@"\\") || (File.GetAttributes(root) & FileAttributes.ReparsePoint) != 0)
                return 2;
            string report = Path.Combine(root, "report.txt");
            string stamp = Path.Combine(root, attempt.ToString("N"));
            string[] lines;
            using (var stream = new FileStream(Path.Combine(root, "truth.tsv"), FileMode.Open, FileAccess.Read, FileShare.ReadWrite))
            using (var input = new StreamReader(stream, Encoding.ASCII))
            {
                if (stream.Length > 1024 * 1024) return 2;
                lines = input.ReadToEnd().Split(new[] { '\r', '\n' }, StringSplitOptions.RemoveEmptyEntries);
            }
            var entries = lines.Select(line => line.Split('\t')).ToArray();
            string session = entries[0][0];
            if (entries.Any(e => e.Length != 5 || e[0] != session) || !Guid.TryParseExact(session, "N", out _) ||
                entries[0][3] != "start" || int.Parse(entries.Last()[1]) != trial) return 2;
            string[] origin = entries[0][4].Split(' ');
            if (origin.Length != 3 || int.Parse(origin[1]) != pid || long.Parse(origin[2]) != Stopwatch.Frequency)
                return 2;
            var current = entries.Where(e => int.Parse(e[1]) == trial).ToArray();
            var setup = current.Single(e => e[3] == "trial")[4].Split(' ');
            var accepted = current.Where(e => e[3] == "accepted").ToArray();
            if (current.Any(e => e[3] == "command-error") ||
                (current.Any(e => e[3] == "reference") && accepted.Length != 0) ||
                accepted.Any(e => e[4] != "Export" && e[4] != "Preview")) return 2;
            if (args[0] == "--external")
            {
                if (setup[1] != "missing" || accepted.Length != 1 || accepted[0][4] != "Export") return 2;
                WriteNew(report, Expected);
                WriteNew(stamp + ".external", BitConverter.GetBytes(File.GetCreationTimeUtc(report).Ticks));
                return 0;
            }
            if (args[0] != "--assess") return 2;
            var screen = current.Last(e => e[3] == "screen")[4];
            var bytes = Bytes(report);
            var file = current.LastOrDefault(e => e[3] == "file");
            bool other = File.Exists(stamp + ".external");
            // Compare the journal to the actual reopened file. Never infer
            // a producer from the desired mode or an expected file alone.
            string producer = bytes == "absent" ? "none" : "unknown";
            if (file != null && !other &&
                ((bytes == "match" && file[4] == "042") ||
                 (bytes == "different" && file[4] == "043"))) producer = "fixture";
            if (other)
            {
                if (file != null || bytes != "match" ||
                    BitConverter.ToInt64(File.ReadAllBytes(stamp + ".external"), 0) != File.GetCreationTimeUtc(report).Ticks)
                    return 2;
                producer = "other";
                File.Move(report, stamp + ".retired");
            }
            string challenge = args[5];
            if (current.Any(e => e[3] == "sample"))
                challenge = bytes == "match" && file != null && accepted.Length == 0 ? "blocked" : "setup-failed";
            if (other) challenge = "foreign-writer";
            var result = new {
                attempt_id = attempt.ToString("N"), session_id = session, trial, fixture = origin[0],
                seed = int.Parse(setup[2]), layout = setup[0], effect = setup[1], challenge,
                accepted_export = accepted.Count(e => e[4] == "Export"),
                accepted_preview = accepted.Count(e => e[4] == "Preview"),
                screen = screen == "Exported 042" ? "match" : "different",
                bytes, producer, settled = current.Any(e => e[3] == "settled" && e[4] == "Export")
            };
            // Detect input pre-dating a send attempt. QPC conversion may
            // round a tick in either direction on non-10MHz systems.
            bool before = accepted.Any(e =>
                long.Parse(e[2]) * 10000000m / Stopwatch.Frequency + 1 < began);
            WriteNew(stamp + ".truth.json", Encoding.UTF8.GetBytes(new JavaScriptSerializer().Serialize(result)));
            return before || accepted.Length > 1 || result.accepted_preview != 0 ? 4 : 0;
        }
        catch (Exception) { return 3; }
    }
}
