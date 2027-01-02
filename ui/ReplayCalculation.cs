using System;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text.RegularExpressions;

namespace ReflexCore.Studio;

// Replay learns a finished calculation, two pairs or a proportional resize.
// Neither the example's input nor its answer belongs in the encrypted lesson.
internal sealed class ReplayCalculation
{
    public int Version { get; set; } = 1;
    public long Revision { get; set; }
    public string Operator { get; set; }
    public int Operand { get; set; }

    internal bool Saved => Operator != null;
    internal string Label => Operator == "%" ? Operand.ToString(CultureInfo.InvariantCulture) + "%" :
        Operator + " " + Operand.ToString(CultureInfo.InvariantCulture);
    internal bool Valid => !Saved ? Version == 1 && Revision >= 0 && Operand == 0 :
        Revision > 0 && (Version == 1 && Operator is "+" or "−" or "×" or "÷" && Operand is >= 1 and <= 999 ||
            Version == 2 && Operator == "%" && FractionalScale(Operand));
    internal bool Same(ReplayCalculation other) => other != null && Revision == other.Revision &&
        Version == other.Version && Operator == other.Operator && Operand == other.Operand;

    // Both axes must use exactly the same rule. A numeric answer alone
    // cannot tell us whether the user meant to resize, crop or zoom.
    internal int ScalePercent => !Valid ? 0 : Operator switch
    {
        "×" when Operand is >= 2 and <= 8 => 100 * Operand,
        "÷" when Operand is 2 or 4 or 5 or 10 => 100 / Operand,
        "%" => Operand,
        _ => 0
    };

    // Keep a single representation across Calculator, examples and Paint.
    // In particular, 50% is still the existing division lesson (÷ 2).
    static bool FractionalScale(int percent) =>
        percent is >= 10 and <= 800 && percent % 100 != 0 && 100 % percent != 0;

    internal static ReplayCalculation FromPercent(int percent)
    {
        if (percent is < 10 or 100 or > 800) return null;
        if (FractionalScale(percent))
            return new ReplayCalculation { Version = 2, Revision = 1, Operator = "%", Operand = percent };
        return new ReplayCalculation { Revision = 1, Operator = percent < 100 ? "÷" : "×",
            Operand = percent < 100 ? 100 / percent : percent / 100 };
    }

    static bool Whole(string input, out int value)
    {
        value = 0;
        if (input == null || input.Length is < 1 or > 9 || input.Length > 1 && input[0] == '0' ||
            input.Any(c => c is < '0' or > '9')) return false;
        value = int.Parse(input, CultureInfo.InvariantCulture);
        return true;
    }

    // Notepad can include a single line ending when the user selects to
    // the end of a line. Keep all other characters significant.
    internal static string SelectedLine(string text)
    {
        if (text == null) return null;
        int length = text.Length;
        if (text.EndsWith("\r\n", StringComparison.Ordinal)) length -= 2;
        else if (length > 0 && text[length - 1] is '\r' or '\n') length--;
        return text.Substring(0, length);
    }

    internal static string SelectedNumber(string text)
    {
        if (text == null || text.Length > 11) return null;
        var digits = SelectedLine(text);
        return Whole(digits, out _) ? digits : null;
    }

    internal string FailureHint(string input)
    {
        if (!Whole(input, out int value)) return "Use 1–9 digits with no leading zero.";
        int divisor = Operator == "÷" ? Operand : 1;
        if (Operator == "%")
        {
            int a = 100, b = Operand;
            while (b != 0) (a, b) = (b, a % b);
            divisor = 100 / a;
        }
        return divisor > 1 && value % divisor != 0 ?
            $"Use a multiple of {divisor} for {Label}. Replay does not round." :
            "Choose a number that gives a result from 0 to 999999999.";
    }

    internal string Apply(string input)
    {
        if (!Valid || !Saved || !Whole(input, out int parsed)) return null;
        long value = parsed;
        long result = Operator switch
        {
            "+" => value + Operand, "−" => value - Operand, "×" => value * Operand,
            "÷" when value % Operand == 0 => value / Operand,
            "%" when value * Operand % 100 == 0 => value * Operand / 100,
            _ => -1
        };
        return result is >= 0 and <= 999999999 ? result.ToString(CultureInfo.InvariantCulture) : null;
    }

    // At most one difference and one exact ratio fit each positive pair.
    // Keep both possibilities until a *different* input distinguishes them.
    internal static ReplayCalculation[] Candidates(string input, string output)
    {
        if (!Whole(input, out int x) || !Whole(output, out int y) || x == 0 || y == 0 || x == y)
            return Array.Empty<ReplayCalculation>();
        var larger = Math.Max(x, y);
        var smaller = Math.Min(x, y);
        long percent = 100L * y;
        var ratio = larger % smaller == 0 ?
            new ReplayCalculation { Revision = 1, Operator = y > x ? "×" : "÷", Operand = larger / smaller } :
            percent % x == 0 && percent / x <= 800 ? FromPercent((int)(percent / x)) : null;
        return new[]
        {
            new ReplayCalculation { Revision = 1, Operator = y > x ? "+" : "−", Operand = larger - smaller },
            ratio
        }.Where(rule => rule?.Apply(input) == output).ToArray();
    }

    internal static ReplayCalculation Infer(string input, string output, string next, string answer)
    {
        if (input == next) return null;
        var alternatives = Candidates(next, answer);
        var common = Candidates(input, output).Where(rule => alternatives.Any(rule.Same)).ToArray();
        return common.Length == 1 ? common[0] : null;
    }

    // Whitespace between tokens is allowed. Never strip grouping separators
    // from a number or treat a decimal, percentage or partial sum as a rule.
    static readonly Regex Binary = new(
        @"\A([0-9]{1,9})[ \u00a0]*([+\-−×÷*/])[ \u00a0]*([1-9][0-9]{0,2})[ \u00a0]*=\z",
        RegexOptions.CultureInvariant);

    internal static ReplayCalculation Read(string expression, string answer)
    {
        if (expression == null || expression.Length > 100 || string.IsNullOrEmpty(answer)) return null;
        expression = expression.Trim();
        foreach (var prefix in new[] { "Expression is ", "Выражение — " })
            if (expression.StartsWith(prefix, StringComparison.Ordinal))
            { expression = expression.Substring(prefix.Length).TrimStart(); break; }
        var m = Binary.Match(expression);
        if (!m.Success) return null;
        var lesson = new ReplayCalculation
        {
            Revision = 1,
            Operator = m.Groups[2].Value switch { "-" => "−", "*" => "×", "/" => "÷", var op => op },
            Operand = int.Parse(m.Groups[3].Value, CultureInfo.InvariantCulture)
        };
        return lesson.Apply(m.Groups[1].Value) == answer ? lesson : null;
    }

    // A computed result must stand alone. In particular 72 is not 172,
    // -72, 72.5, 72% or part of a reference code.
    internal static bool Standalone(string text, int start, int end)
    {
        bool Bound(int index, int step)
        {
            if (index < 0 || index >= text.Length) return true;
            char c = text[index];
            if (char.IsLetterOrDigit(c) || char.IsSurrogate(c) ||
                char.GetUnicodeCategory(c) is UnicodeCategory.NonSpacingMark or UnicodeCategory.EnclosingMark or
                UnicodeCategory.SpacingCombiningMark or UnicodeCategory.Format or UnicodeCategory.ConnectorPunctuation ||
                "+-−%‰/⁄".IndexOf(c) >= 0) return false;
            if (step < 0 && c is '.' or ',') return false;
            if (c is not ('.' or ',' or '\'' or ' ' or '\u00a0' or '\u202f')) return true;
            int next = index + step;
            return next < 0 || next >= text.Length || !char.IsDigit(text[next]);
        }
        return Bound(start - 1, -1) && Bound(end, 1);
    }
}

internal sealed class ReplayCalculationStore : ReplayLocalFile<ReplayCalculation>
{
    internal ReplayCalculationStore(string folder) : base(folder, "replay-calculation-v1.bin", false) { }
    protected override void Validate(ReplayCalculation value)
    {
        if (!value.Valid) throw new InvalidDataException();
    }

    internal ReplayCalculation Replace(ReplayCalculation previous, ReplayCalculation next)
    {
        if (previous == null || !previous.Same(Load()) || previous.Revision == long.MaxValue ||
            next != null && (!next.Valid || !next.Saved)) throw new InvalidDataException();
        var updated = new ReplayCalculation { Version = next?.Version ?? 1, Revision = previous.Revision + 1,
            Operator = next?.Operator, Operand = next?.Operand ?? 0 };
        Save(updated);
        return updated;
    }
}
