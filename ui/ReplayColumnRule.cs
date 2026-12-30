using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Security.Cryptography;
using System.Text;

namespace ReflexCore.Studio;

// Compare the ordered, decoded values of each column independently. Only
// fingerprints of fixed columns survive approval. Header checks still belong
// to ReplayTableShape, including order, arity and CSV / TSV decoding.
internal sealed class ReplayColumnRule
{
    [Flags]
    internal enum Format : byte { Integer = 0, Dot = 1, Comma = 2, Text = 4, Blank = 8 }

    internal sealed class Sample
    {
        internal int Rows;
        internal byte[][] Values;
        internal Format[] Formats;
        internal (byte[] Digest, Format Kind)[] Cells;
    }

    internal sealed class Builder : IDisposable
    {
        readonly List<BinaryWriter> columns = new();
        readonly List<Format> formats = new();
        // A bounded diagnostic index, never a substitute for checking the
        // complete columns. Up to 128 KiB of SHA-256 payload per table.
        const int LocationBudget = 4096;
        readonly List<(byte[] Digest, Format Kind)> cells = new();

        // Inspect syntax only. Never convert, round or compare numeric values.
        // A decimal separator needs a digit on either side.
        static Format Classify(string value)
        {
            if (string.IsNullOrWhiteSpace(value)) return Format.Blank;
            int start = value[0] == '-' ? 1 : 0;
            if (start == value.Length) return Format.Text;
            var kind = Format.Integer;
            for (int i = start; i < value.Length; ++i)
            {
                char ch = value[i];
                if (ch >= '0' && ch <= '9') continue;
                if (i == start || i == value.Length - 1 || kind != Format.Integer) return Format.Text;
                if (ch == '.') kind = Format.Dot;
                else if (ch == ',') kind = Format.Comma;
                else return Format.Text;
            }
            return kind;
        }

        internal void Write(int index, string value, SHA256 sha)
        {
            if (index == columns.Count)
            {
                columns.Add(new BinaryWriter(new MemoryStream(), Encoding.UTF8));
                formats.Add(Format.Integer);
            }
            // Write includes a byte length. Moving a character between two
            // rows must not preserve the column fingerprint.
            var kind = Classify(value);
            formats[index] |= kind;
            var column = columns[index];
            if (cells.Count >= LocationBudget)
            {
                column.Write(value);
                return;
            }
            var data = (MemoryStream)column.BaseStream;
            int start = (int)data.Length;
            column.Write(value);
            cells.Add((sha.ComputeHash(data.GetBuffer(), start, (int)data.Length - start), kind));
        }

        internal Sample Finish(int rows, SHA256 sha)
        {
            var digests = new byte[columns.Count][];
            for (int i = 0; i < columns.Count; i++)
            {
                var data = (MemoryStream)columns[i].BaseStream;
                digests[i] = sha.ComputeHash(data.GetBuffer(), 0, (int)data.Length);
            }
            return new Sample { Rows = rows, Values = digests, Formats = formats.ToArray(), Cells = cells.ToArray() };
        }

        public void Dispose()
        {
            foreach (var column in columns) column.Dispose();
        }
    }

    readonly byte[][] fixedValues;
    readonly byte[][] fixedCells;
    readonly Format[] variable;
    readonly int rows;
    internal string Description { get; }

    internal ReplayColumnRule(Sample a, Sample b, Sample c)
    {
        rows = a.Rows;
        if (b.Rows != rows || c.Rows != rows)
            throw new InvalidDataException("Choose three reports with the same number of data rows.");
        fixedValues = new byte[a.Values.Length][];
        variable = new Format[fixedValues.Length];
        var required = new List<int>();
        var changing = new List<int>();
        var dot = new List<int>();
        var comma = new List<int>();
        bool anchor = false;
        for (int i = 0; i < fixedValues.Length; i++)
        {
            bool ab = a.Values[i].SequenceEqual(b.Values[i]), ac = a.Values[i].SequenceEqual(c.Values[i]);
            if (ab && ac)
            {
                fixedValues[i] = a.Values[i];
                required.Add(i + 1);
                anchor |= (a.Formats[i] & Format.Blank) == 0;
                continue;
            }
            if (ab || ac || b.Values[i].SequenceEqual(c.Values[i]))
                throw new InvalidDataException($"Column {i + 1} differs in only one example. Check for an error or choose three distinct versions.");
            var observed = a.Formats[i] | b.Formats[i] | c.Formats[i];
            if ((observed & Format.Blank) != 0)
                throw new InvalidDataException($"Column {i + 1} changes and has a blank cell. Choose complete reports.");
            if ((observed & Format.Text) != 0)
            {
                if ((a.Formats[i] & b.Formats[i] & c.Formats[i] & Format.Text) == 0)
                    throw new InvalidDataException($"Column {i + 1} switches between numbers and text. Check the examples.");
                changing.Add(i + 1);
                variable[i] = Format.Text;
            }
            else
            {
                if (observed == (Format.Dot | Format.Comma))
                    throw new InvalidDataException($"Column {i + 1} mixes decimal separators. Use one format.");
                (observed == Format.Comma ? comma : dot).Add(i + 1);
                variable[i] = observed == Format.Comma ? Format.Comma : Format.Dot;
            }
        }
        if (required.Count == fixedValues.Length) throw new InvalidDataException("All values match. Use CSV / TSV data for an exact table check.");
        if (!anchor) throw new InvalidDataException("Keep at least one unchanged column with a value in every row.");
        fixedCells = a.Cells.Select((cell, index) =>
            fixedValues[index % fixedValues.Length] == null ? null : cell.Digest).ToArray();
        static string Describe(List<int> ids, string rule) => ids.Count == 0 ? "" :
            (ids.Count == 1 ? "Column " : "Columns ") + string.Join(", ", ids) + "  ·  " + rule + "\n";
        Description = Describe(required, "Same values in order") +
            Describe(dot, "Numbers can change (12 or 12.5)") +
            Describe(comma, "Numbers can change (12 or 12,5)") +
            Describe(changing, "Any nonblank values") +
            (rows == 1 ? "Keep one data row." : $"Keep all {rows} data rows.");
    }

    string Problem(int column, byte[] expected, byte[] actual, Format kind)
    {
        if (expected != null)
            return expected.SequenceEqual(actual) ? null : $"Fixed column {column + 1} changed.";
        if ((kind & Format.Blank) != 0) return $"Column {column + 1} has a blank value.";
        var format = variable[column];
        if (format != Format.Text && kind != Format.Integer && kind != format)
            return $"Column {column + 1} needs numbers such as 12 or {(format == Format.Comma ? "12,5" : "12.5")}.";
        return null;
    }

    internal string Difference(Sample candidate)
    {
        if (candidate.Rows != rows) return $"Data record count changed from {rows} to {candidate.Rows}.";
        for (int i = 0; i < fixedValues.Length; i++)
        {
            string problem = Problem(i, fixedValues[i], candidate.Values[i], candidate.Formats[i]);
            if (problem == null) continue;
            // Locate the earliest bad cell in record order, even when an
            // earlier column also has an error later in the file.
            for (int k = 0; k < fixedCells.Length; k++)
            {
                var cell = candidate.Cells[k];
                string detail = Problem(k % fixedValues.Length, fixedCells[k], cell.Digest, cell.Kind);
                if (detail != null) return $"Record {k / fixedValues.Length + 2}. {detail}";
            }
            return problem;
        }
        return null;
    }
}
