using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Security.Cryptography;
using System.Text;
using System.Threading;

namespace ReflexCore.Studio;

// Match decoded names and optionally data across comma and tab exports. Never keep a field,
// display a header value, infer a delimiter or accept a partial final row.
internal sealed class ReplayTableShape
{
    internal const int MaxColumns = 256;
    const int MaxRows = 65536, MaxFieldChars = 65536;
    static readonly UTF8Encoding Utf8 = new(false, true);
    readonly List<byte[]> names = new();
    // At most (65,536 - 1) * 32 bytes per example. This locates a bad
    // record without keeping its fields or reopening the example by path.
    const int DigestBytes = 32;
    byte[] records;
    internal string Error { get; private set; }
    internal ReplayColumnRule.Sample Series { get; private set; }

    internal string Difference(ReplayTableShape other)
    {
        if (other.Error != null) return other.Error;
        if (names.Count != other.names.Count)
            return $"Header has {other.names.Count} columns. Expected {names.Count}.";
        for (int i = 0; i < names.Count; i++)
            if (!names[i].SequenceEqual(other.names[i])) return $"Column {i + 1} has a different name or position.";
        if (records != null)
        {
            if (other.records == null) throw new InvalidOperationException();
            if (records.Length != other.records.Length)
                return $"Data record count changed from {records.Length / DigestBytes} to {other.records.Length / DigestBytes}.";
            for (int i = 0; i < records.Length; i++)
                if (records[i] != other.records[i])
                    return $"Values first differ in record {i / DigestBytes + 2}.";
        }
        return null;
    }

    internal static char Delimiter(string path)
    {
        var ext = Path.GetExtension(path);
        if (string.Equals(ext, ".csv", StringComparison.OrdinalIgnoreCase)) return ',';
        if (string.Equals(ext, ".tsv", StringComparison.OrdinalIgnoreCase)) return '\t';
        return '\0';
    }

    internal static ReplayTableShape Read(byte[] data, char delimiter, ReplayFileLessonMode mode, Stopwatch clock, CancellationToken stop)
    {
        if (delimiter is not (',' or '\t')) throw new InvalidDataException();
        var result = new ReplayTableShape();
        int offset = data.Length >= 3 && data[0] == 0xef && data[1] == 0xbb && data[2] == 0xbf ? 3 : 0;
        try { result.Error = result.Parse(Utf8.GetString(data, offset, data.Length - offset), delimiter, mode, clock, stop); }
        catch (DecoderFallbackException) { result.Error = "Expected UTF-8 text."; }
        return result;
    }

    string Parse(string text, char delimiter, ReplayFileLessonMode mode, Stopwatch clock, CancellationToken stop)
    {
        bool includeData = mode == ReplayFileLessonMode.TableData;
        using var series = mode == ReplayFileLessonMode.StableColumns ? new ReplayColumnRule.Builder() : null;
        var unique = new HashSet<string>(StringComparer.Ordinal);
        using var sha = SHA256.Create();
        using var digests = includeData ? new MemoryStream() : null;
        using var record = includeData ? new MemoryStream() : null;
        using var writer = includeData ? new BinaryWriter(record, Utf8, true) : null;
        int i = 0, row = 0;
        while (i < text.Length)
        {
            if (++row > MaxRows) throw new InvalidDataException();
            int columns = 0;
            bool populated = false;
            while (true)
            {
                ReplayFileLesson.CheckTime(clock, stop);
                if (++columns > MaxColumns) throw new InvalidDataException();
                bool quoted = i < text.Length && text[i] == '"';
                if (quoted) i++;
                int start = i;
                while (i < text.Length)
                {
                    if (i - start > MaxFieldChars) throw new InvalidDataException();
                    char ch = text[i];
                    if (ch == '"')
                    {
                        if (!quoted) return $"Record {row} has an unexpected quote.";
                        if (i + 1 == text.Length || text[i + 1] != '"') break;
                        i += 2;
                    }
                    else if (!quoted && (ch == delimiter || ch == '\r' || ch == '\n')) break;
                    else if (ch == '\r')
                    {
                        if (i + 1 == text.Length || text[i + 1] != '\n')
                            return $"Record {row} has an invalid line break.";
                        i += 2;
                    }
                    else
                    {
                        if (char.IsControl(ch) && ch != '\n' && ch != '\t')
                            return $"Record {row} has a control character.";
                        i++;
                    }
                }
                int length = i - start;
                if (length > MaxFieldChars) throw new InvalidDataException();
                if (length > 0) populated = true;
                if (quoted && (i == text.Length || text[i++] != '"')) return $"Record {row} has an unfinished quote.";
                if (row == 1 || includeData || series != null)
                {
                    string value = text.Substring(start, length);
                    if (quoted) value = value.Replace("\"\"", "\"");
                    if (row == 1)
                    {
                        if (string.IsNullOrWhiteSpace(value)) return $"Header {columns} is blank.";
                        if (!unique.Add(value)) return $"Header {columns} repeats an earlier name.";
                        names.Add(sha.ComputeHash(Utf8.GetBytes(value)));
                    }
                    else if (series != null) series.Write(columns - 1, value, sha);
                    // Fixed column count plus a byte length before each decoded field
                    // keeps ["a","bc"] distinct from ["ab","c"], even across formats.
                    else writer.Write(value);
                }
                if (i == text.Length) break;
                char separator = text[i++];
                if (separator == delimiter) continue;
                if (separator == '\n') break;
                if (separator != '\r' || i == text.Length || text[i++] != '\n')
                    return $"Record {row} has an invalid separator.";
                break;
            }
            if (!populated) return $"Record {row} is empty.";
            if (columns != names.Count)
                return $"Record {row} has {columns} {(columns == 1 ? "field" : "fields")}. Expected {names.Count}.";
            if (includeData && row > 1)
            {
                writer.Flush();
                var digest = sha.ComputeHash(record.GetBuffer(), 0, (int)record.Length);
                digests.Write(digest, 0, digest.Length);
                record.SetLength(0);
            }
        }
        if (row < 2) return "A header and at least one data record are required.";
        records = digests?.ToArray();
        Series = series?.Finish(row - 1, sha);
        return null;
    }

    internal ReplayColumnRule Infer(ReplayTableShape second, ReplayTableShape third)
    {
        string problem = Difference(second) ?? Difference(third);
        if (problem != null) throw new InvalidDataException(problem);
        return Bind(ReplayColumnRule.Learn(Series, second.Series, third.Series));
    }

    internal ReplayColumnRule Bind(string columns)
    {
        var rule = new ReplayColumnRule(Series, columns);
        Series = null;
        return rule;
    }
}
