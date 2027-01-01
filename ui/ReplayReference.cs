using System;
using System.Linq;
using System.Text.RegularExpressions;

namespace ReflexCore.Studio;

// A demonstration identifies a field by its meaning. No line, value, label
// text or distance from the left edge survives the lesson.
internal enum ReplayField { None, ID, Order, Ticket, Batch, Invoice, Build }

internal static class ReplayReference
{
    const int MaxLine = 1024;
    static readonly Regex Labels = new(@"(?<![^ \t|;,])(\p{L}{2,10})(?=[ \t:=#№])",
        RegexOptions.CultureInvariant, TimeSpan.FromMilliseconds(100));

    static ReplayField Classify(string name) => name.ToLowerInvariant() switch
    {
        "id" or "ид" or "код" => ReplayField.ID,
        "order" or "заказ" => ReplayField.Order,
        "ticket" or "тикет" or "заявка" => ReplayField.Ticket,
        "batch" or "партия" => ReplayField.Batch,
        "invoice" or "счёт" or "счет" => ReplayField.Invoice,
        "build" or "сборка" => ReplayField.Build,
        _ => ReplayField.None
    };

    static bool Digit(char c) => c is >= '0' and <= '9';
    static bool LetterOrDigit(char c) => Digit(c) || c is >= 'A' and <= 'Z' or >= 'a' and <= 'z';
    static bool Delimiter(char c) => c is ' ' or '\t' or '|' or ';' or '\r' or '\n';
    internal static bool Bounded(string text, int start, int end) =>
        (start == 0 || Delimiter(text[start - 1]) || text[start - 1] is ':' or '=' or '#' or '№') &&
        (end == text.Length || Delimiter(text[end]));

    static bool IsCode(string value) => value?.Length is >= 1 and <= 32 &&
        LetterOrDigit(value[0]) && LetterOrDigit(value[value.Length - 1]) && value.Any(Digit) &&
        value.All(c => LetterOrDigit(c) || c is '-' or '_');

    internal static bool MixedCode(string value) => IsCode(value) && value.Any(c => !Digit(c) && LetterOrDigit(c));

    internal static (string Line, int Start) Row(string text, int at)
    {
        if (at < 0 || at >= text.Length || text[at] is '\r' or '\n') return default;
        int left = at, right = at;
        while (left > 0 && at - left < MaxLine && text[left - 1] is not ('\r' or '\n')) left--;
        while (right < text.Length && right - left <= MaxLine && text[right] is not ('\r' or '\n')) right++;
        return right - left > MaxLine ? default : (text.Substring(left, right - left), left);
    }

    static (int Offset, string Value) Code(string row, Match label)
    {
        int i = label.Index + label.Length;
        void Spaces() { while (i < row.Length && row[i] is ' ' or '\t') i++; }
        Spaces();
        if (i < row.Length && row[i] is ':' or '=') { i++; Spaces(); }
        if (i < row.Length && row[i] is '#' or '№') { i++; Spaces(); }
        int start = i;
        while (i < row.Length && !Delimiter(row[i])) i++;
        if (i - start is < 1 or > 32) return default;
        string value = row.Substring(start, i - start);
        return IsCode(value) ? (start, value) : default;
    }

    internal static ReplayField Infer(string text, int start, int length)
    {
        if (length is < 1 or > 32) return ReplayField.None;
        var (row, left) = Row(text, start);
        if (row == null) return ReplayField.None;
        foreach (Match label in Labels.Matches(row))
        {
            var field = Classify(label.Value);
            if (field == ReplayField.None) continue;
            var (offset, value) = Code(row, label);
            if (offset + left == start && value?.Length == length && Unique(row, field).Value == value)
                return field;
        }
        return ReplayField.None;
    }

    static (int Offset, string Value) Unique(string row, ReplayField field)
    {
        Match found = null;
        foreach (Match label in Labels.Matches(row))
        {
            if (Classify(label.Value) != field) continue;
            if (found != null) return default;
            found = label;
        }
        return found == null ? default : Code(row, found);
    }

    // Only the matched line can supply a key. Never substitute a nearby ID
    // or loop back to the very value used to find the line.
    internal static string Resolve(string text, int at, int length, ReplayField field) =>
        KeyAt(text, at, length, field).Value;

    internal static (int Offset, string Value) KeyAt(string text, int at, int length, ReplayField field)
    {
        var (row, left) = Row(text, at);
        if (row == null || field == ReplayField.None || length < 1 || length > left + row.Length - at) return default;
        var (offset, value) = Unique(row, field);
        if (value == null || (at < left + offset + value.Length && left + offset < at + length) ||
            (length == value.Length && string.Compare(text, at, value, 0, length, StringComparison.OrdinalIgnoreCase) == 0)) return default;
        return (left + offset, value);
    }
}
