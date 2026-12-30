using System;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.RegularExpressions;
using static ReflexCore.Studio.OrdinaryFile;

namespace ReflexCore.Studio;

// Portable, intentionally narrower than the task composer. Files describe a
// new preview, never a click sequence, absolute location or prior approval.
internal static class ReplayTaskFile
{
    const string Heading = "ReflexReplay 1";
    const string CheckedHeading = "ReflexReplay 2";
    const string Role = "(Desktop|Downloads|Documents|Pictures|Choose)";
    const string Order = @"(?:(?<order>newest|largest) (?:(?<count>" + ReplaySelection.Quantity + @")|(?<each>per folder)) )?";
    static readonly Regex Format = new(@"\A" + Heading + @"\r?\n(?:Find " + Order + @"(\.[a-z0-9]{1,12}) in " +
        Role + @"|Copy " + Order + @"(\.[a-z0-9]{1,12}) from " + Role + " to " + Role + @")(\r?\n)?\z",
        RegexOptions.CultureInvariant, TimeSpan.FromMilliseconds(100));
    static readonly UTF8Encoding Utf8 = new(false, true);
    static readonly Regex Checked = new(@"\A" + CheckedHeading + @"\r?\nCopy " + Order + @"(\.csv|\.tsv) from " + Role +
        " to " + Role + @"\r?\nCheck columns ([a-z -]+)(?:\r?\n)?\z", RegexOptions.CultureInvariant, TimeSpan.FromMilliseconds(100));

    static string Name(string path)
    {
        if (string.IsNullOrEmpty(path)) return "Choose";
        foreach (var role in new[] { "Desktop", "Downloads", "Documents", "Pictures" })
            if (string.Equals(path.TrimEnd('\\'), ReplayRequest.Resolve(role).TrimEnd('\\'),
                StringComparison.OrdinalIgnoreCase)) return role;
        return "Choose";
    }

    static string Local(string role) => role == "Choose" ? "" : ReplayRequest.Resolve(role);

    internal static string Describe(ReplayRequest request)
    {
        string order = request.Selection == null ? "" : request.Selection.Code + " ";
        string command = request.Intent switch
        {
            ReplayIntent.Find => $"Find {order}{request.Extension} in {Name(request.Source)}",
            ReplayIntent.Copy => $"Copy {order}{request.Extension} from {Name(request.Source)} to {Name(request.Destination)}",
            _ => throw new InvalidDataException()
        };
        if (!Format.IsMatch(Heading + "\n" + command)) throw new InvalidDataException();
        if (request.RequiredColumns != null)
        {
            command += "\r\nCheck columns " + request.RequiredColumns;
            if (!Checked.IsMatch(CheckedHeading + "\n" + command)) throw new InvalidDataException();
        }
        return command;
    }

    static T InFolder<T>(string file, Func<string, T> action) where T : class
    {
        var path = ReplayFilePlan.Folder(file);
        if (ReplayFileLesson.DeviceName(Path.GetFileName(path)) ||
            !string.Equals(Path.GetExtension(path), ".txt", StringComparison.OrdinalIgnoreCase))
            throw new InvalidDataException();
        return WithFolder(Path.GetDirectoryName(path), false, _ => action(path)) ?? throw new DirectoryNotFoundException();
    }

    // A file can offer a local working folder. The text format never supplies
    // paths. Probe only these exact names and do not read any report here.
    internal sealed class Nearby
    {
        internal string TaskPath, Source, Destination, Reference;
    }

    internal static Nearby Suggest(string path, ReplayRequest task)
    {
        if (path == null || task.Intent != ReplayIntent.Copy || task.Source != "" || task.Destination != "") return null;
        try
        {
            return InFolder<Nearby>(path, file =>
            {
                string root = Path.GetDirectoryName(file);
                var set = new Nearby { TaskPath = file, Source = Path.Combine(root, "In"), Destination = Path.Combine(root, "Out") };
                if (WithFolder(set.Source, false, _ => set) == null ||
                    WithFolder(set.Destination, false, _ => set) == null) return null;
                if (task.RequiredColumns == null) return set;
                foreach (string name in new[] { "Reference.csv", "Reference.tsv" })
                {
                    string candidate = Path.Combine(root, name);
                    using var handle = CreateFile(candidate, 0x80, 7, IntPtr.Zero, 3, OpenLink | BackupSemantics, IntPtr.Zero);
                    if (handle.IsInvalid && Marshal.GetLastWin32Error() == 2) continue;
                    var info = Validate(handle, false);
                    if (set.Reference != null || info.SizeHigh != 0 || info.SizeLow == 0) return null;
                    set.Reference = candidate;
                }
                return set.Reference == null ? null : set;
            });
        }
        catch (Exception e) when (e is IOException or InvalidDataException or UnauthorizedAccessException or
            ArgumentException or NotSupportedException or System.Security.SecurityException) { return null; }
    }

    internal static ReplayRequest Read(string path) => InFolder(path, file =>
    {
        using var handle = CreateFile(file, 0x80000000u, 1, IntPtr.Zero, 3, OpenLink, IntPtr.Zero);
        Validate(handle, false);
        using var stream = new FileStream(handle, FileAccess.Read);
        if (stream.Length is < 1 or > 4096) throw new InvalidDataException();
        using var reader = new BinaryReader(stream, Utf8, true);
        var bytes = reader.ReadBytes((int)stream.Length);
        if (bytes.LongLength != stream.Length) throw new IOException();
        return Decode(Utf8.GetString(bytes));
    });

    internal static bool HasHeading(string text) => text != null &&
        (text.StartsWith("ReflexReplay ", StringComparison.Ordinal) || text.StartsWith("\ufeffReflexReplay ", StringComparison.Ordinal));

    internal static ReplayRequest Decode(string text)
    {
        static ReplayRequest Bind(GroupCollection parts, int offset, ReplayIntent intent)
        {
            var task = new ReplayRequest(intent, parts[offset].Value, Local(parts[offset+1].Value),
                intent == ReplayIntent.Find ? "" : Local(parts[offset+2].Value));
            if (!parts["order"].Success) return task;
            bool each = parts["each"].Success;
            int count = each ? 1 : int.Parse(parts["count"].Value, System.Globalization.CultureInfo.InvariantCulture);
            return task.Select(new ReplaySelection(parts["order"].Value, count, each));
        }
        if (!HasHeading(text) || text.Length > 4096) throw new InvalidDataException();
        if (text.Length > 0 && text[0] == '\ufeff') text = text.Substring(1);
        var report = Checked.Match(text);
        if (report.Success)
        {
            var r = report.Groups;
            return Bind(r, 1, ReplayIntent.Copy).RequireColumns(r[4].Value);
        }
        var match = Format.Match(text);
        if (!match.Success) throw new InvalidDataException();
        var g = match.Groups;
        return g[1].Success ? Bind(g, 1, ReplayIntent.Find) : Bind(g, 3, ReplayIntent.Copy);
    }

    internal static void Save(string path, ReplayRequest request) => InFolder(path, file =>
    {
        string version = request.RequiredColumns == null ? Heading : CheckedHeading;
        byte[] bytes = Utf8.GetBytes(version + "\r\n" + Describe(request) + "\r\n");
        using var handle = CreateFile(file, 0xc0010000u, 0, IntPtr.Zero, 1, OpenLink, IntPtr.Zero);
        Validate(handle, false);
        using var stream = new FileStream(handle, FileAccess.ReadWrite);
        try
        {
            stream.Write(bytes, 0, bytes.Length);
            stream.Flush(true);
            stream.Position = 0;
            using var reader = new BinaryReader(stream, Utf8, true);
            if (stream.Length != bytes.Length || !reader.ReadBytes(bytes.Length).SequenceEqual(bytes))
                throw new IOException();
        }
        catch { FilePublication.Remove(handle); throw; }
        return file;
    });
}
