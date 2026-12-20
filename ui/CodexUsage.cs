using ReflexCore.Vision;
using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.RegularExpressions;
using System.Threading;
using System.Threading.Tasks;
using Word = ReflexCore.Studio.WindowTextReader.Word;

namespace ReflexCore.Studio;

// Only the visible profile footer, usage rows and usage alert enter the OCR tile.
// Coordinates refer to the lower left of the desktop client's content area in DIPs.
internal static class CodexUsage
{
    internal const int Width = 580, Height = 398;
    const int TileWidth = 500, TileHeight = 268;
    static readonly Regex Duration = new(
        @"^resets?\s+in\s+(?:(\d{1,2})\s*d\s*)?(?:(\d{1,3})\s*h\s*)?(?:(\d{1,2})\s*m\s*)?$",
        RegexOptions.IgnoreCase | RegexOptions.CultureInvariant);
    static readonly Regex Until = new(
        @"\busage\s+until\s+([0-9]{1,2}):([0-9]{2})(?:\s*([ap])\.?m\.?)?\b",
        RegexOptions.IgnoreCase | RegexOptions.CultureInvariant);

    internal sealed class Pass
    {
        internal string Profile;
        internal bool? Weekly;
        internal int? Minutes, Percent;
        internal string Alert;
    }

    internal static byte[] Tile(byte[] corner, int filter, bool footerOnly = false)
    {
        if (corner.Length != Width * Height * 4) throw new ArgumentException();
        var tile = new byte[TileWidth * TileHeight * 4];
        bool dark = corner[4 * ((Height - 4) * Width + 35) + 1] < 128;
        void Strip(int left, int bottom, int width, int height, int target)
        {
            for (int j = 0; j < height; j++)
            for (int i = 0; i < width; i++)
            {
                int s = ((Height - bottom + j) * Width + left + i) * 4;
                int t = ((target + j) * TileWidth + 10 + i) * 4;
                int x = (29 * corner[s] + 150 * corner[s + 1] + 77 * corner[s + 2] + 128) >> 8;
                if (!dark) x = 255 - x;
                if (filter is 1 or 2) x = target == 4 ? 0 : Math.Max(0, Math.Min(255, (x - (filter == 1 ? 60 : 64)) * 2));
                else if (filter == 3) x = Math.Min(255, Math.Max(0, (x - 18) * 2));
                tile[t] = tile[t + 1] = tile[t + 2] = (byte)x;
                tile[t + 3] = 255;
            }
        }
        Strip(33, 43, 170, 42, 4);
        if (!footerOnly && filter != 3) Strip(96, 209, 482, 107, 60);
        if (!footerOnly && filter == 0) Strip(96, 390, 265, 80, 182);
        return tile;
    }

    static int Middle(Word w) => (w.top + w.bottom) / 2;
    static string Join(IEnumerable<Word> words) =>
        string.Join(" ", words.OrderBy(w => w.left).Select(w => w.text)).Trim();
    static int Number(Group g) => g.Success ? int.Parse(g.Value, CultureInfo.InvariantCulture) : 0;

    internal static Pass Decode(Word[] words)
    {
        var pass = new Pass();
        var footer = words.Where(w => Middle(w) is >= 12 and <= 36 && w.left < 180).ToArray();
        var name = Join(footer);
        if (footer.Length > 0 && footer.Min(w => w.left) <= 28 && footer.Max(w => w.right) < 178 && CodexLimit.ValidName(name))
            pass.Profile = name;
        var rows = words.Where(w => Middle(w) is >= 65 and <= 162).ToArray();
        var labels = rows.Where(w => w.left <= 40 &&
            (Regex.IsMatch(w.text, @"^5[-‐‑–—−]?hour$", RegexOptions.IgnoreCase | RegexOptions.CultureInvariant) ||
             w.text.Equals("Weekly", StringComparison.OrdinalIgnoreCase))).ToArray();
        if (labels.Length != 2) return pass;
        labels = labels.OrderBy(Middle).ToArray();
        if (!labels[1].text.Equals("Weekly", StringComparison.OrdinalIgnoreCase) ||
            labels[0].text.Equals("Weekly", StringComparison.OrdinalIgnoreCase) ||
            Middle(labels[1]) - Middle(labels[0]) is < 21 or > 45) return pass;
        var tips = rows.Where(w => w.left >= 249 && w.text.StartsWith("Reset", StringComparison.OrdinalIgnoreCase)).ToArray();
        if (tips.Length != 1) return pass;
        int y = Middle(tips[0]);
        int index = Array.FindIndex(labels, w => Math.Abs(Middle(w) - y) <= 10);
        if (index < 0) return pass;
        pass.Weekly = index == 1;
        var row = rows.Where(w => Math.Abs(Middle(w) - y) <= 10).ToArray();
        var amount = Regex.Match(Join(row.Where(w => w.left is >= 130 and < 249)), @"^([0-9]{1,3})\s*%\s*left$",
            RegexOptions.IgnoreCase | RegexOptions.CultureInvariant);
        if (amount.Success && Number(amount.Groups[1]) <= 100) pass.Percent = Number(amount.Groups[1]);
        var tooltip = Join(row.Where(w => w.left >= 249));
        var match = Duration.Match(tooltip);
        if (match.Success)
        {
            int days = Number(match.Groups[1]), hours = Number(match.Groups[2]), mins = Number(match.Groups[3]);
            int total = days * 1440 + hours * 60 + mins;
            if (mins < 60 && (days == 0 || hours < 24) && total > 0 && total <= (pass.Weekly.Value ? 10080 : 300))
                pass.Minutes = total;
        }
        pass.Alert = string.Join(" ", words.Where(w => Middle(w) >= 182).OrderBy(w => Middle(w) / 16).ThenBy(w => w.left).Select(w => w.text));
        return pass;
    }

    static int? ClockMinutes(string alert, DateTimeOffset seen, int relative)
    {
        var m = Until.Match(alert ?? "");
        if (!m.Success) return null;
        int h = Number(m.Groups[1]), min = Number(m.Groups[2]);
        if (min > 59 || h > 23) return -1;
        bool meridiem = m.Groups[3].Success;
        if (meridiem)
        {
            if (h < 1 || h > 12) return -1;
            h = h % 12 + (m.Groups[3].Value.ToUpperInvariant() == "P" ? 12 : 0);
        }
        // A missing wrapped AM/PM marker may confirm a short relative timer.
        // It can never create a deadline by itself.
        for (int delta = -1; delta <= 1; delta++)
        {
            int minutes = relative + delta;
            var at = seen.AddMinutes(minutes).ToLocalTime();
            if (minutes > 0 && at.Minute == min && (at.Hour == h ||
                (!meridiem && h is >= 1 and <= 12 && at.Hour % 12 == h % 12))) return minutes;
        }
        return -1;
    }

    internal static CodexLimit Agree(Pass[] passes, DateTimeOffset seen)
    {
        var bound = passes.Where(p => p.Weekly.HasValue).ToArray();
        string[] names = passes.Select(p => p.Profile).Where(p => p != null).Distinct(StringComparer.OrdinalIgnoreCase).ToArray();
        if (names.Length != 1 || passes.Count(p => p.Profile != null) < 2 || bound.Length < 2 || bound.Any(p => p.Weekly != bound[0].Weekly)) return null;
        bool weekly = bound[0].Weekly.Value;
        int[] readings = bound.Where(p => p.Minutes.HasValue).Select(p => p.Minutes.Value).ToArray();
        var percent = bound.Where(p => p.Percent.HasValue).Select(p => p.Percent).Distinct().ToArray();
        if (readings.Length == 0 || percent.Length > 1) return null;
        int? left = percent.Length == 1 ? percent[0] : null;
        var agreed = readings.GroupBy(n => n).Where(g => g.Count() >= 2).Select(g => g.Key).ToList();
        if (!weekly && left is null or 0)
        {
            var clocks = (from p in bound from n in readings select ClockMinutes(p.Alert, seen, n))
                .Where(x => x.HasValue).Select(x => x.Value).ToArray();
            if (clocks.Length != 0) agreed = clocks.Where(n => n > 0 && n <= 300).Distinct().ToList();
        }
        if (agreed.Count != 1) return null;
        return new CodexLimit(names[0], weekly, left, seen, seen.AddMinutes(agreed[0]).ToLocalTime());
    }

    internal sealed class ExpiredFrameException : TimeoutException { }

    // Pair two views in each request. Preserve the native 650 ms deadline
    // of the original pixels even if the second OCR pass has to wait.
    internal static async Task<Pass[]> RecognizeAsync(string root, byte[] corner, long timestamp, bool highContrast, CancellationToken token, bool footerOnly = false)
    {
        token.ThrowIfCancellationRequested();
        var frame = new VisionFrameInfo(TileWidth, TileHeight * 2, 1, 1, timestamp);
        if (!frame.IsFresh(650)) throw new ExpiredFrameException();
        using var reader = new WindowTextReader(root, Guid.NewGuid(), highContrast);
        var pair = new byte[frame.Stride * frame.Height];
        Tile(corner, highContrast ? 1 : 0, footerOnly).CopyTo(pair, 0);
        Tile(corner, highContrast ? 2 : 3, footerOnly).CopyTo(pair, pair.Length / 2);
        reader.Update(frame, pair, false);
        while (!reader.HasCompletion && !reader.Failed && frame.IsFresh(650))
            await Task.Delay(12, token).ConfigureAwait(false);
        token.ThrowIfCancellationRequested();
        reader.Update(frame, Array.Empty<byte>(), false);
        if (reader.Failed) return Array.Empty<Pass>();
        if (!frame.IsFresh(650)) throw new ExpiredFrameException();
        if (reader.Result is not { clipped: false } r) return Array.Empty<Pass>();
        var upper = r.labels.Where(w => w.bottom <= TileHeight).ToArray();
        var lower = r.labels.Where(w => w.top >= TileHeight).Select(w => new Word
        {
            text = w.text, left = w.left, right = w.right,
            top = w.top - TileHeight, bottom = w.bottom - TileHeight
        }).ToArray();
        return new[] { Decode(upper), Decode(lower) };
    }
}
