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

    // The change check and both OCR views must cover the same approved source strips.
    const int Footer = 4, Usage = 60, Alert = 182;
    static readonly (int Left, int Bottom, int Width, int Height, int Target)[] Regions =
    {
        (33, 43, 170, 42, Footer), (96, 209, 482, 107, Usage), (96, 390, 265, 80, Alert)
    };

    static bool Dark(byte[] corner) => corner.Length == Width * Height * 4
        ? corner[4 * ((Height - 4) * Width + 35) + 1] < 128 : throw new ArgumentException();

    static int Gray(byte[] corner, int s, bool dark)
    {
        int x = (29 * corner[s] + 150 * corner[s + 1] + 77 * corner[s + 2] + 128) >> 8;
        return dark ? x : 255 - x;
    }

    internal static bool SameRegions(byte[] first, byte[] last)
    {
        bool a = Dark(first), b = Dark(last);
        foreach (var r in Regions)
        for (int j = 0; j < r.Height; j++)
        {
            int s = ((Height - r.Bottom + j) * Width + r.Left) * 4;
            for (int end = s + r.Width * 4; s < end; s += 4)
                if (Math.Abs(Gray(first, s, a) - Gray(last, s, b)) > 12) return false;
        }
        return true;
    }

    internal static byte[] Pair(byte[] corner, bool highContrast, bool footerOnly)
    {
        // Gray(..., true) is the existing un-inverted luminance.
        // XOR with 255 is exactly the original light-background complement.
        int invert = Dark(corner) ? 0 : 255;
        var pair = new byte[TileWidth * TileHeight * 2 * 4];
        FillPair(corner, pair, invert, highContrast, footerOnly);
        return pair;
    }

    // Only called with the fresh zero-initialized Pair buffer.
    static void FillPair(byte[] corner, byte[] pair, int invert, bool highContrast, bool footerOnly)
    {
        static int Contrast(int x, int floor) => Math.Max(0, Math.Min(255, (x - floor) * 2));
        static void SetGray(byte[] target, int t, int value)
        {
            target[t] = target[t + 1] = target[t + 2] = (byte)value;
            target[t + 3] = 255;
        }

        int half = pair.Length / 2;
        foreach (var r in Regions)
        {
            bool footer = r.Target == Footer;
            if ((footerOnly && !footer) || (highContrast && r.Target == Alert)) continue;
            for (int j = 0; j < r.Height; j++)
            {
                int s = ((Height - r.Bottom + j) * Width + r.Left) * 4;
                int t = ((r.Target + j) * TileWidth + 10) * 4;
                int end = t + r.Width * 4;
                if (highContrast && footer)
                {
                    // The contrast footer is deliberately black in both
                    // views. The zero-initialized buffer needs only alpha.
                    for (; t < end; t += 4)
                        pair[t + 3] = pair[t + half + 3] = 255;
                }
                else if (highContrast)
                {
                    for (; t < end; t += 4, s += 4)
                    {
                        int x = Gray(corner, s, true) ^ invert;
                        SetGray(pair, t, Contrast(x, 60));
                        SetGray(pair, t + half, Contrast(x, 64));
                    }
                }
                else if (footer)
                {
                    for (; t < end; t += 4, s += 4)
                    {
                        int x = Gray(corner, s, true) ^ invert;
                        SetGray(pair, t, x);
                        SetGray(pair, t + half, Contrast(x, 18));
                    }
                }
                else
                {
                    for (; t < end; t += 4, s += 4)
                        SetGray(pair, t, Gray(corner, s, true) ^ invert);
                }
            }
        }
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
        await reader.ReadOnceAsync(frame, Pair(corner, highContrast, footerOnly), token).ConfigureAwait(false);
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
