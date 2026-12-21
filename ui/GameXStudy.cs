using System;
using System.ComponentModel;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    sealed partial class GameXView
    {
        readonly ScrollViewer scroll = new();
        readonly StackPanel content = new();
        readonly Button study;
        CancellationTokenSource lesson;

        void CloseStudy(bool update = true)
        {
            lesson?.Cancel();
            lesson = null;
            if (ReferenceEquals(scroll.Content, content)) return;
            scroll.Content = content;
            study.Content = "Study attacks";
            state.Visibility = Visibility.Visible;
            scroll.ScrollToTop();
            if (update) Buttons();
        }

        void ToggleStudy()
        {
            if (studio.active != GameXPage || activeRun != null || owner.Armed || scanning) return;
            if (!ReferenceEquals(scroll.Content, content)) { CloseStudy(); return; }

            var forecast = new PracticeForecast(null, false, recent, readings, requests);
            var held = forecast.StudyCases(Math.Max(0, exercise.SelectedIndex));
            display?.Close();
            var card = Block("Offline study   /   No game input");
            var back = studio.LivingButton("Close study", () => CloseStudy());
            back.HorizontalAlignment = HorizontalAlignment.Left;
            back.Margin = new Thickness(0, 0, 0, 8);
            card.Children.Add(back);
            var container = studio.LivingCard(card);
            scroll.Content = container;
            scroll.ScrollToTop();
            study.Content = "Close study";
            state.Visibility = Visibility.Collapsed;
            Buttons();
            if (held.Length == 0)
            {
                card.Children.Add(Detail("No completed attack with matching route costs and a final screen. " +
                    "Close the study and choose Auto-detect to include both exercises, or finish a practice with Scan & Battle."));
                return;
            }
            var bar = new WrapPanel();
            var picker = new ComboBox
            {
                MinWidth = 175, Margin = new Thickness(0, 0, 10, 4),
                ItemsSource = held.Select((r, i) => $"{i + 1}   ·   {(r.Profile == profile ? NameOf(r.Exercise) : $"Exercise {r.Exercise}")}   ·   {r.Utc.ToLocalTime():dd MMM, HH:mm}").ToArray()
            };
            AutomationProperties.SetName(picker, "Saved attack");
            bar.Children.Add(picker);
            var prediction = Heading("", 18);
            prediction.TextWrapping = TextWrapping.Wrap;
            var evidence = Detail("");
            var actual = Detail("", 14);
            actual.SetResourceReference(TextBlock.ForegroundProperty, "Accent2");
            AutomationProperties.SetLiveSetting(prediction, AutomationLiveSetting.Polite);
            AutomationProperties.SetLiveSetting(actual, AutomationLiveSetting.Polite);
            int chosen = 0;
            void Reveal()
            {
                if (chosen == 0 || picker.SelectedIndex < 0 || !ReferenceEquals(scroll.Content, container)) return;
                var r = held[picker.SelectedIndex];
                string origin = r.Source == "model" ? "Local model" : "Rust";
                string verdict = chosen == r.Plan[0] ? "Same group count." : "Different split. Its outcome is unknown.";
                string binding = requests.ContainsKey(r.Run) ? "Linked request, actions and final." :
                    "Older record without a linked request. Excluded from experience.";
                actual.Text = $"Recorded attack   ·   {origin}   ·   {Groups(r.Plan[0])}   ·   {r.Confirmed} changes seen\n" +
                    $"{r.Stars}/3 stars   ·   {r.Damage}% damage   ·   {verdict}\n{binding}";
            }
            var show = studio.LivingButton("Show outcome", Reveal, true);
            show.IsEnabled = false;
            bar.Children.Add(show);
            card.Children.Add(bar);
            Space(card, prediction, 10);
            var costs = new UniformGrid { Columns = 3 };
            var tiles = Enumerable.Range(1, 3).Select(i =>
            {
                var cell = Detail("", 14);
                cell.ToolTip = "The original distance, spacing and coverage score. Lower is better. It is not a win probability.";
                cell.Margin = new Thickness(0, 1, 6, 1);
                costs.Children.Add(cell);
                return cell;
            }).ToArray();
            Space(card, costs, 10);
            Space(card, evidence, 12);
            Space(card, actual, 14);
            Space(card, Detail("Rust compares the three saved costs before seeing the recorded choice or score. " +
                "Lower costs rank first unless earlier comparisons favor another split. No weights or scores are changed.", 12), 10);

            async void Choose()
            {
                lesson?.Cancel();
                chosen = 0;
                show.IsEnabled = false;
                actual.Text = evidence.Text = "";
                if (picker.SelectedIndex < 0) return;
                using var pending = new CancellationTokenSource();
                lesson = pending;
                var r = held[picker.SelectedIndex];
                var elapsed = Stopwatch.StartNew();
                prediction.Text = "Comparing routes…";
                for (int i = 0; i < tiles.Length; i++)
                {
                    tiles[i].Text = $"{Groups(i + 1)}\nCost {r.Costs[i]}";
                    tiles[i].SetResourceReference(TextBlock.ForegroundProperty, "Sub");
                }
                try
                {
                    var input = forecast.Study(r);
                    var root = studio.projectRoot;
                    var pick = await Task.Run(() => input.Run(root, pending.Token), pending.Token);
                    if (lesson != pending || pending.IsCancellationRequested || studio.active != GameXPage) return;
                    chosen = pick.Groups;
                    tiles[chosen - 1].SetResourceReference(TextBlock.ForegroundProperty, "Accent2");
                    int best = Array.IndexOf(r.Costs, r.Costs.Min()) + 1;
                    int margin = r.Costs.Where((_, i) => i != chosen - 1).Min() - r.Costs[chosen - 1];
                    string reason = chosen != best ? "Won three earlier comparisons" :
                        margin == 0 ? "Tied for lowest cost" : $"{margin} below the next route";
                    prediction.Text = $"Rust chose {Groups(chosen)}   ·   {reason}";
                    evidence.Text = $"{r.Candidates:N0} original combinations   ·   {input.Cases} comparable earlier results   ·   Local review {elapsed.ElapsedMilliseconds} ms\n" +
                        (pick.Median < 0 ? "Too few linked results to estimate damage." :
                        $"Same split   ·   Median {pick.Median}% damage across {pick.Support} earlier finals.");
                    studio.logs.Record(OperationalEvent.GameXStudied, durationMs: elapsed.ElapsedMilliseconds);
                    show.IsEnabled = true;
                }
                catch (Exception ex) when (ex is IOException or InvalidOperationException or ArgumentException or
                    UnauthorizedAccessException or InvalidDataException or Win32Exception or OperationCanceledException)
                {
                    if (lesson == pending)
                    {
                        studio.logs.Record(OperationalEvent.GameXStudyUnavailable, durationMs: elapsed.ElapsedMilliseconds);
                        prediction.Text = "No decision returned. Check the installed runtime and try again.";
                    }
                }
                finally { if (lesson == pending) lesson = null; }
            }
            picker.SelectionChanged += (_, _) => Choose();
            picker.SelectedIndex = 0;
        }

        static string Groups(int n) => n == 1 ? "1 group" : $"{n} groups";
    }
}
