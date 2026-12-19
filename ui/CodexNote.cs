using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.RegularExpressions;
using Microsoft.Win32.SafeHandles;

namespace ReflexCore.Studio;

// A local observation, never an entitlement or a trigger for account actions.
internal sealed class CodexLimit
{
    internal string Profile { get; }
    internal bool Weekly { get; }
    internal int? Percent { get; }
    internal DateTimeOffset Checked { get; }
    internal DateTimeOffset Reset { get; }
    internal string Period => Weekly ? "Weekly" : "5-hour";

    internal static DateTimeOffset Minute(DateTimeOffset t) =>
        new(t.Year, t.Month, t.Day, t.Hour, t.Minute, 0, t.Offset);

    internal static bool ValidName(string name) => name is { Length: >= 1 and <= 60 } &&
        name.Trim() == name && name.Any(char.IsLetterOrDigit) &&
        name.All(c => char.IsLetterOrDigit(c) || c is ' ' or '-' or '.' or '\'' or '_' or '’') &&
        !name.Contains("  ");

    internal CodexLimit(string name, bool weekly, int? percent, DateTimeOffset observed, DateTimeOffset reset)
    {
        Profile = name;
        Weekly = weekly;
        Percent = percent;
        Checked = Minute(observed);
        Reset = Minute(reset);
        if (!ValidName(name) || percent is < 0 or > 100 || Reset <= Checked ||
            (Reset - Checked).TotalMinutes > (weekly ? 10080 : 300)) throw new InvalidDataException();
    }

    internal string Remaining(DateTimeOffset now)
    {
        var minutes = (int)(Reset - Minute(now)).TotalMinutes;
        if (minutes <= 0) return "Reset time passed - check Codex";
        return string.Format(CultureInfo.InvariantCulture, "{0}h {1:00}m remaining", minutes / 60, minutes % 60);
    }

    internal string Summary(DateTimeOffset now) =>
        Period + " limit  ·  " + Remaining(now) + "  ·  " + Reset.ToLocalTime().ToString("ddd HH:mm", CultureInfo.InvariantCulture);
}

// Preserve every byte outside a single, strictly parsed block. The note itself
// is the only persistent copy of account names and reset times held by this skill.
internal static class CodexNote
{
    const string Begin = "[ReflexCore - Codex limits v1]";
    const string End = "[/ReflexCore - Codex limits]";
    const string Stamp = "yyyy-MM-dd HH:mm zzz";
    const int MaxBytes = 65536, MaxRows = 64;
    static readonly UTF8Encoding Utf8 = new(false, true);
    static readonly CultureInfo Inv = CultureInfo.InvariantCulture;
    static readonly Regex Account = new(@"^(.+) \| (Weekly|5-hour) limit$", RegexOptions.CultureInvariant);
    static readonly Regex Checked = new(@"^Checked (.{23})(?: \| ([0-9]{1,3})% left)?$", RegexOptions.CultureInvariant);

    internal static string PathOnDesktop
    {
        get
        {
            string desktop = Environment.GetFolderPath(Environment.SpecialFolder.DesktopDirectory);
            if (string.IsNullOrEmpty(desktop)) throw new DirectoryNotFoundException();
            return Path.Combine(desktop, "ladno.txt");
        }
    }

    static DateTimeOffset Parse(string s)
    {
        if (!DateTimeOffset.TryParseExact(s, Stamp, Inv, DateTimeStyles.None, out var value)) throw new InvalidDataException();
        return value;
    }

    static string Block(IEnumerable<CodexLimit> rows, DateTimeOffset clock, string eol)
    {
        var lines = new List<string> { Begin, "Updated " + clock.ToString(Stamp, Inv) };
        foreach (var row in rows)
        {
            lines.Add("");
            lines.Add(row.Profile + " | " + row.Period + " limit");
            lines.Add("Checked " + row.Checked.ToString(Stamp, Inv) +
                (row.Percent is int percent ? " | " + percent.ToString(Inv) + "% left" : ""));
            lines.Add("Reset   " + row.Reset.ToString(Stamp, Inv) + " | " + row.Remaining(clock));
        }
        lines.Add(End);
        return string.Join(eol, lines);
    }

    internal static string Revise(string text, CodexLimit incoming, DateTimeOffset clock, out CodexLimit next)
    {
        clock = CodexLimit.Minute(clock);
        next = null;
        if (text.IndexOf('\0') >= 0 || text.Length > MaxBytes) throw new InvalidDataException();
        string nl = text.Contains("\r\n") || !text.Contains("\n") ? "\r\n" : "\n";
        string prefix = text, suffix = "";
        var rows = new List<CodexLimit>();
        int start = text.IndexOf(Begin, StringComparison.Ordinal), end = text.IndexOf(End, StringComparison.Ordinal);
        if (start < 0 && end < 0)
        {
            if (text.Contains("ReflexCore - Codex limits")) throw new InvalidDataException();
            if (incoming == null) return text;
            if (text.TrimStart('\uFEFF').Length != 0 && !text.EndsWith("\n", StringComparison.Ordinal)) prefix += nl;
            suffix = nl;
        }
        else
        {
            if (start < 0 || end <= start ||
                (start > 0 && text[start - 1] != '\n' && !(start == 1 && text[0] == '\uFEFF')) ||
                text.LastIndexOf(Begin, StringComparison.Ordinal) != start || text.LastIndexOf(End, StringComparison.Ordinal) != end)
                throw new InvalidDataException();
            prefix = text.Substring(0, start);
            suffix = text.Substring(end + End.Length);
            if (suffix.Length != 0 && suffix[0] != '\n' && !suffix.StartsWith("\r\n", StringComparison.Ordinal))
                throw new InvalidDataException();
            var body = text.Substring(start, end - start + End.Length);
            nl = body.Contains("\r\n") ? "\r\n" : "\n";
            var lines = body.Split(new[] { nl }, StringSplitOptions.None);
            if (lines.Length < 7 || (lines.Length - 3) % 4 != 0 || !lines[1].StartsWith("Updated ", StringComparison.Ordinal))
                throw new InvalidDataException();
            DateTimeOffset previous = Parse(lines[1].Substring(8));
            for (int i = 3; i < lines.Length - 1; i += 4)
            {
                var account = Account.Match(lines[i]);
                var seen = Checked.Match(lines[i + 1]);
                if (!account.Success || !seen.Success || lines[i + 2].Length < 31) throw new InvalidDataException();
                var row = new CodexLimit(account.Groups[1].Value, account.Groups[2].Value == "Weekly",
                    seen.Groups[2].Success ? int.Parse(seen.Groups[2].Value, Inv) : null,
                    Parse(seen.Groups[1].Value), Parse(lines[i + 2].Substring(8, 23)));
                if (rows.Count >= MaxRows || rows.Any(r => Same(r, row))) throw new InvalidDataException();
                rows.Add(row);
            }
            // Never silently discard edits inside the reserved section.
            if (Block(rows, previous, nl) != body) throw new InvalidDataException();
            if (incoming == null && rows.All(r => r.Reset <= previous && r.Reset <= clock)) return text;
        }
        if (incoming != null)
        {
            if (incoming.Checked > clock || rows.Any(r => Same(r, incoming) && r.Checked > incoming.Checked))
                throw new InvalidDataException();
            rows.RemoveAll(r => Same(r, incoming));
            if (rows.Count >= MaxRows) throw new InvalidDataException();
            rows.Insert(0, incoming);
        }
        next = rows.Where(r => r.Reset > clock).OrderBy(r => r.Reset).FirstOrDefault();
        return prefix + Block(rows, clock, nl) + suffix;
    }

    static bool Same(CodexLimit a, CodexLimit b) =>
        a.Weekly == b.Weekly && string.Equals(a.Profile, b.Profile, StringComparison.OrdinalIgnoreCase);

    [StructLayout(LayoutKind.Sequential)]
    struct Identity
    {
        public uint Flags, C1, C2, A1, A2, W1, W2, Volume, High, Low, Links, IndexHigh, IndexLow;
    }

    [DllImport("kernel32.dll", SetLastError = true)]
    static extern bool GetFileInformationByHandle(SafeFileHandle h, out Identity info);

    // Reparse points, cloud recall flags, offline placeholders and hard-linked
    // documents are outside this binding. No target creation on missing paths.
    static FileStream Open(string path, out Identity id)
    {
        const uint excluded = 0x10 | 0x400 | 0x1000 | 0x40000 | 0x400000;
        if (((uint)File.GetAttributes(path) & excluded) != 0) throw new InvalidDataException();
        var file = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.Read | FileShare.Delete);
        try
        {
            if (!GetFileInformationByHandle(file.SafeFileHandle, out id) || id.Links != 1 ||
                (id.Flags & excluded) != 0 || file.Length > MaxBytes) throw new InvalidDataException();
            return file;
        }
        catch { file.Dispose(); throw; }
    }

    static byte[] Read(FileStream stream)
    {
        using var reader = new BinaryReader(stream, Utf8, true);
        byte[] bytes = reader.ReadBytes(MaxBytes + 1);
        if (bytes.Length > MaxBytes || bytes.Length != stream.Length) throw new InvalidDataException();
        return bytes;
    }

    internal static CodexLimit Update(string path, CodexLimit incoming, DateTimeOffset now, Func<bool> current)
    {
        using var source = Open(path, out var id);
        var original = Read(source);
        var revised = Revise(Utf8.GetString(original), incoming, now, out var next);
        byte[] bytes = Utf8.GetBytes(revised);
        if (bytes.Length > MaxBytes) throw new InvalidDataException();
        if (original.SequenceEqual(bytes)) return next;
        string temp = Path.Combine(Path.GetDirectoryName(path), ".reflex-limit-" + Guid.NewGuid().ToString("N") + ".tmp");
        bool owned = false;
        try
        {
            using (var output = new FileStream(temp, FileMode.CreateNew, FileAccess.Write, FileShare.None))
            {
                owned = true;
                output.Write(bytes, 0, bytes.Length);
                output.Flush(true);
            }
            using var check = Open(path, out var last);
            if (id.Volume != last.Volume || id.IndexHigh != last.IndexHigh || id.IndexLow != last.IndexLow ||
                !Read(check).SequenceEqual(original) || !current()) throw new IOException("Note changed before publication.");
            File.Replace(temp, path, null);
            owned = false;
            using var verify = Open(path, out _);
            if (!Read(verify).SequenceEqual(bytes)) throw new IOException();
            return next;
        }
        finally { if (owned) File.Delete(temp); }
    }
}
