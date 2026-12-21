using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Linq;
using System.Text.RegularExpressions;
using System.Threading.Tasks;
using System.Web.Script.Serialization;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using ReflexCore.Studio;
using Drawing = System.Drawing;

// Explicitly requested live-model sample. Exercise real controls in the hosted
// assembly. The only possible source is the process-owned blank test surface.
static partial class OracleObservationFixture
{
    static bool ModelTrial => Environment.GetEnvironmentVariable("RC_ORACLE_FIXTURE_MODEL") == "1";
    static bool FieldTrial => ModelTrial || Environment.GetEnvironmentVariable("RC_ORACLE_FIXTURE_HOLD") == "1";

    static void PaintFields(Drawing.Graphics g, int stage)
    {
        string[] lines = stage switch {
            7 => new[] { "Coins 520", "Complete 64%", "Countdown 19" },
            8 => new[] { "Countdown 19", "Coins 520", "Complete 64%" },
            _ => new[] { "Distance 62", "Speed 18", "Rank 4" }
        };
        g.FillRectangle(Drawing.Brushes.MidnightBlue, 31, 0, 305, 240);
        using var font = new Drawing.Font("Segoe UI", 26, Drawing.FontStyle.Bold, Drawing.GraphicsUnit.Pixel);
        for (int i = 0; i < lines.Length; i++)
        {
            string[] pair = lines[i].Split(' ');
            float width = g.MeasureString(pair[0], font).Width;
            g.DrawString(pair[0], font, Drawing.Brushes.White, 214 - width, 18 + 80 * i);
            g.DrawString(pair[1], font, Drawing.Brushes.White, 226, 18 + 80 * i);
        }
    }

    // Compare the rendered overlay against its unselected state. The target
    // rectangles are fixed by the painter, independent of OCR and the model.
    static byte[] DrawOverlay(Canvas overlay)
    {
        Require(overlay.IsVisible && overlay.ActualWidth == 336 && overlay.ActualHeight == 240,
            "The field display does not match the test surface");
        var bmp = new RenderTargetBitmap(336, 240, 96, 96, PixelFormats.Pbgra32);
        bmp.Render(overlay);
        var bytes = new byte[336 * 240 * 4];
        bmp.CopyPixels(bytes, 336 * 4, 0);
        return bytes;
    }

    static int[] Changes(byte[] before, byte[] after)
    {
        var regions = new int[4];
        for (int i = 0; i < before.Length; i += 4)
        {
            int difference = 0;
            for (int c = i; c < i + 4; c++) difference += Math.Abs(before[c] - after[c]);
            if (difference < 64) continue;
            int x = i / 4 % 336, y = i / 4 / 336;
            regions[x >= 220 && x < 320 && y % 80 >= 12 && y % 80 < 66 ? 1 + y / 80 : 0]++;
        }
        return regions;
    }

    static async Task CheckFields(StudioWindow window, Process child, CheckBox read, Action<string> click, long firstMs)
    {
        T Find<T>(string name) where T : UIElement => Tree(window).OfType<T>().Single(x =>
            AutomationProperties.GetName(x) == name || AutomationProperties.GetAutomationId(x) == name);
        child.StandardInput.WriteLine("fields");
        read.IsChecked = true;
        Find<CheckBox>("Light on dark").IsChecked = true;
        Find<CheckBox>("World State").IsChecked = true;
        window.UpdateLayout();
        var overlay = Find<Canvas>("OCR boxes");
        var status = Find<TextBlock>("Layout status");
        var words = Find<TextBlock>("OCR text");
        var focus = Find<Expander>("Find a field");
        focus.IsExpanded = true;
        window.UpdateLayout();
        var offer = Find<TextBlock>("Reviewed fields");
        var decision = Find<TextBlock>("Local field proposal");
        var goal = Find<ComboBox>("Field goal");
        var frames = Find<TextBlock>("Observation frame");
        var reader = Find<TextBlock>("OCR status");
        var rows = new List<object>();
        using var host = Process.GetCurrentProcess();

        async Task<bool> Trial(string key, int question, string[] labels, int expected)
        {
            goal.SelectedIndex = question;
            window.UpdateLayout();
            Require(offer.Text == "" && !decision.Text.Contains(" chose ") &&
                !overlay.Children.Cast<UIElement>().Any(b => AutomationProperties.GetAutomationId(b) == "Proposed field"),
                "The next question retained a prior proposal");
            await Until(() => status.Text.StartsWith("6 repeated") && overlay.Children.Count == 6 &&
                labels.All(t => words.Text.Contains(t)), "No complete repeated reading");
            click("Review fields");
            var list = offer.Text.Split('\n');
            Require(list.Length == 4 && list[0].StartsWith("Focused · Ollama · ") &&
                list.Skip(1).SequenceEqual(labels.Select((s, i) => (i + 1) + ". " + s +
                    (s == "Complete" ? " · percent" : " · number"))), "Review was missing or included different fields");
            string model = list[0].Substring("Focused · Ollama · ".Length);
            Require(!child.HasExited && overlay.IsVisible, "Missing test surface");
            var baseline = DrawOverlay(overlay);
            await Task.Delay(60);
            Require(Changes(baseline, DrawOverlay(overlay)).Sum() == 0, "Unstable control image");
            host.Refresh();
            var startCpu = host.TotalProcessorTime;
            var watch = Stopwatch.StartNew();
            var samples = new List<object>();
            string last = null;
            if (ModelTrial) click("Ask local model");
            while (ModelTrial ? !goal.IsEnabled || decision.Text.StartsWith("Waiting for a newer") :
                watch.ElapsedMilliseconds < 12000)
            {
                if (watch.ElapsedMilliseconds > 63000) throw new TimeoutException("Provider did not retire");
                if (status.Text != last && samples.Count < 80)
                {
                    last = status.Text;
                    samples.Add(new {
                        ms = watch.ElapsedMilliseconds, frame = frames.Text, layout = last,
                        ocr = reader.Text, offered = offer.Text.Length > 0, boxes = overlay.Children.Count
                    });
                }
                await Task.Delay(25);
            }
            host.Refresh();
            var uiCost = new {
                elapsedMs = watch.ElapsedMilliseconds,
                cpuMs = (host.TotalProcessorTime - startCpu).TotalMilliseconds,
                workingSet = host.WorkingSet64, peakSinceStart = host.PeakWorkingSet64
            };
            if (!ModelTrial)
            {
                rows.Add(new { key, held = offer.Text.Length > 0, uiCost, samples });
                return false;
            }
            long panelMs = watch.ElapsedMilliseconds;
            var match = Regex.Match(decision.Text, @"^" + Regex.Escape(model) +
                @" chose ([A-Za-z ]+) · (\d+[.,]\d+) s\n(\d+) in · (\d+) out · suggestion only$");
            int choice = match.Success ? Array.IndexOf(labels, match.Groups[1].Value) + 1 :
                decision.Text == "The model found no clear match." ? 0 : -1;
            if (match.Success && choice == 0) choice = -1;
            window.UpdateLayout();
            int[] delta = overlay.Children.Count == 6 ? Changes(baseline, DrawOverlay(overlay)) : null;
            bool display = delta != null && (choice == 0 ? delta.Sum() == 0 :
                choice > 0 && delta[choice] >= 30 && delta.Sum() == delta[choice]);
            string outcome = choice > 0 ? "suggested" : choice == 0 ? "abstained" :
                decision.Text.Contains("memory") ? "admission" :
                decision.Text.Contains("changed") ? "changed" :
                decision.Text.Contains("expired") ? "expired" :
                decision.Text.Contains("unknown") ? "unknown" : "withheld";
            rows.Add(new { key, choice, expected, outcome, panelMs, display, delta, uiCost, samples,
                modelSeconds = match.Groups[2].Value, input = match.Groups[3].Value, output = match.Groups[4].Value });
            return choice >= 0;
        }

        async Task Clear()
        {
            child.StandardInput.WriteLine("blank");
            await Until(() => overlay.Children.Count == 0 && offer.Text == "" &&
                !decision.Text.Contains(" chose "), "Proposal survived the source");
        }

        var original = new[] { "Coins", "Complete", "Countdown" };
        if (await Trial("A", 0, original, 3) && await Trial("B", 1, original, 2))
        {
            await Clear();
            child.StandardInput.WriteLine("permuted");
            if (await Trial("C", 0, new[] { "Countdown", "Coins", "Complete" }, 1))
            {
                await Clear();
                child.StandardInput.WriteLine("absent");
                await Trial("F", 0, new[] { "Distance", "Speed", "Rank" }, 0);
            }
        }
        await Clear();
        click("Stop observation");
        Require(offer.Text == "" && overlay.Children.Count == 0, "Stop retained a suggestion");
        Console.WriteLine(new JavaScriptSerializer().Serialize(new { modelTrial = ModelTrial, firstMs, rows, stopped = true }));
    }
}
