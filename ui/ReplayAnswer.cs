using System;

namespace ReflexCore.Studio;

// An answer is the other cell in a two-cell record. The key can move from
// left to right. Neither the old row number nor the answer is a lesson.
internal enum ReplayAnswer { None, Only, First, Last }

internal sealed partial class ReplayTextPlan
{
    static readonly char[] separators = { '|', '\t', ';' };
    internal ReplayAnswer Answer => Request.Status ?
        Choice?.CodeLast switch { true => ReplayAnswer.Last, false => ReplayAnswer.First, null => ReplayAnswer.Only } :
        Request.Trace ? Choice?.Answer ?? ReplayAnswer.None : ReplayAnswer.None;
    internal bool DestinationLast => Answer == ReplayAnswer.None ? Last : Answer == ReplayAnswer.Last;
    internal bool NeedsOrder(int count) => Answer == ReplayAnswer.Only && count > 1;

    static (int Start, int Length) OtherCell(string text, int at, string key)
    {
        var (row, left) = ReplayReference.Row(text, at);
        if (row == null) return default;
        int split = row.IndexOfAny(separators);
        if (split < 1 || row.IndexOfAny(separators, split + 1) >= 0) return default;
        var a = row.Substring(0, split).Trim(' ');
        var b = row.Substring(split + 1).Trim(' ');
        if ((a == key) == (b == key)) return default;
        int keyAt = row.IndexOf(key, a == key ? 0 : split + 1, StringComparison.Ordinal);
        if (at != left + keyAt) return default;
        string value = a == key ? b : a;
        if (!ReplayTextRequest.Literal(value) || string.Equals(value, key, StringComparison.OrdinalIgnoreCase)) return default;
        int start = row.IndexOf(value, a == key ? split + 1 : 0, StringComparison.Ordinal);
        return (left + start, value.Length);
    }

    internal bool? SizeCorrection(string text, string key, int start, int length) =>
        Request.Status && CanCorrectCode(key) && length is > 0 and <= 32 && start >= 0 && start <= text.Length - length &&
        !ReplayAppSurface.PaintScale.Requested(text.Substring(start, length)).IsEmpty
            ? StatusCorrection(text, key, start, length, valueOnly: true) : null;

    // A status correction can point to the key or its value. For Paint the
    // selected text must be the value even if the key looks like a size.
    bool? StatusCorrection(string text, string key, int start, int length, bool valueOnly = false)
    {
        bool Chosen(bool last)
        {
            if (Choice?.CodeLast == last) return false;
            var hit = Search(text, key, last, reference: true);
            if (hit.Count < 2) return false;
            var cell = OtherCell(text, hit.Offset, key);
            return cell.Length > 0 && ((start, length) == cell ||
                !valueOnly && (start, length) == (hit.Offset, key.Length));
        }
        if (Chosen(false)) return false;
        return Chosen(true) ? true : null;
    }

    internal bool OffersAnswer(string text, string key, int count, int offset)
    {
        if (History != null || !Request.Trace || count == 0 || Answer != ReplayAnswer.None && !NeedsOrder(count)) return false;
        if (OtherCell(text, offset, key).Length != 0) return true;
        // The user can teach either end, even if the preferred hit is just a code.
        return count > 1 && OtherCell(text, Search(text, key, !DestinationLast, true).Offset, key).Length != 0;
    }

    internal ReplayAnswer AnswerOf(string text, string key, int start, int length)
    {
        if (History != null || !Request.Trace || length is < 1 or > 96) return ReplayAnswer.None;
        var first = Search(text, key, false, true);
        if (first.Count == 0 || Answer != ReplayAnswer.None && !NeedsOrder(first.Count)) return ReplayAnswer.None;
        if (OtherCell(text, first.Offset, key) == (start, length))
            return first.Count == 1 ? ReplayAnswer.Only : ReplayAnswer.First;
        if (first.Count > 1 && OtherCell(text, Search(text, key, true, true).Offset, key) == (start, length))
            return ReplayAnswer.Last;
        return ReplayAnswer.None;
    }

    internal (int Start, int Length) ResultRange(string text, string key, int count, int offset)
    {
        if (Answer == ReplayAnswer.None) return (offset, key.Length);
        if (Answer == ReplayAnswer.Only && count != 1)
            throw new ReplayAppSurface.Document.Problem("Multiple records. Show one complete answer beside the first or last key.");
        var answer = OtherCell(text, offset, key);
        if (answer.Length == 0)
            throw new ReplayAppSurface.Document.Problem("Expected a key and one answer on the same line. Nothing selected.");
        return answer;
    }

    // The ordering lesson belongs to the history. Applying it again to a
    // dictionary could silently choose between two conflicting definitions.
    // A bad row is a stable, non-selectable lookup result. Keep the route
    // available for another input without manufacturing a fallback range.
    internal (int Start, int Length, int Line, string Issue) Definition(string text, string answer)
    {
        if (History == null || !ReplayTextRequest.Literal(answer)) throw new InvalidOperationException();
        (int Start, int Length, int Line, string Issue) result = default;
        bool Edge(char c) => c is '\r' or '\n' || Array.IndexOf(separators, c) >= 0;
        for (int i = 0; i <= text.Length - answer.Length;)
        {
            int at = text.IndexOf(answer, i, StringComparison.Ordinal);
            if (at < 0) break;
            i = at + 1;
            int left = at, right = at + answer.Length;
            while (left > 0 && text[left - 1] == ' ') left--;
            while (right < text.Length && text[right] == ' ') right++;
            if (left > 0 && !Edge(text[left - 1]) || right < text.Length && !Edge(text[right])) continue;
            var other = OtherCell(text, at, answer);
            if (other.Length == 0) return (0, 0, 0, "The guide needs one answer and one explanation per row.");
            if (result.Length != 0) return (0, 0, 0, "This answer has multiple guide entries.");
            result = (other.Start, other.Length, LineAt(text, at), null);
        }
        return result;
    }
}
