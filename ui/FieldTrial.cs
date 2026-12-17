using ReflexCore.Vision;
using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.IO;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using Comparison = ReflexCore.Studio.WindowTextReader.Comparison;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    // Compare proposals carried INTO a later view. The proposal just chosen
    // on that view cannot get credit for predicting it.
    static string LaterWork(Comparison p)
    {
        if (p?.frozen == null) return "No earlier pair to score";
        if (p.frozen.work[0] == 0 || p.recheck[0] == 0)
            return "An earlier entry was unavailable. No comparison.";
        if (p.frozen.anchor == p.frozen.previous)
            return "Same initial plan on both sides. Excluded from totals.";
        return $"Delayed work on arrival   ·   Adaptive {p.recheck[1]}   ·   Fixed {p.frozen.work[1]}";
    }

    // Call only in a completed review. Later evidence never enters the
    // planner on the frame where a new proposal was chosen.
    static string CheckChange(Comparison[] views, int index)
    {
        if (index + 1 >= views.Length) return "Last view · No later observation";
        var next = views[index + 1];
        return next?.frozen?.hold == null ? "Next view · No comparison available" : next.HoldComparison;
    }

    static string LaterSummary(IEnumerable<Comparison> frames)
    {
        int lower = 0, same = 0, higher = 0, missing = 0;
        foreach (var p in frames)
        {
            if (p?.frozen == null || p.frozen.anchor == p.frozen.previous) continue;
            if (p.frozen.work[0] == 0 || p.recheck[0] == 0) missing++;
            else if (p.recheck[1] < p.frozen.work[1]) lower++;
            else if (p.recheck[1] == p.frozen.work[1]) same++;
            else higher++;
        }
        return $"Next views vs fixed   ·   {lower} lower   ·   {same} tied   ·   {higher} higher   ·   {missing} unavailable";
    }

    sealed partial class OracleView
    {
        const int TrialLength = 6;
        readonly Button trialButton;
        readonly ScrollViewer trialReview = new()
        {
            Visibility = Visibility.Collapsed, VerticalScrollBarVisibility = ScrollBarVisibility.Auto,
            HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled
        };

        // One explicit test, one observer. Keep the reduced projections only.
        // A new camera or a missed decision cannot silently extend the series.
        sealed class Trial
        {
            internal readonly List<FieldStudy.Sample> Views = new(TrialLength);
            internal string Hint = "Open a field with the edge and bottom bar visible.";
            long last, anchor, stamp;
            long generation;
            object capture;

            internal void Reset()
            {
                Views.Clear();
                last = anchor = stamp = 0;
                capture = null;
            }

            internal void Observe(VisionFrameInfo frame, WindowTextReader.Reading reading)
            {
                if (frame.Sequence == last && generation == frame.Generation && capture == frame.Capture) return;
                var field = reading.field;
                var p = field.estimates;
                if (p?.diagram == null || p.limited || !p.BoundTo(frame.Sequence))
                {
                    Reset();
                    Hint = field.context?.phase switch
                    {
                        "prompt" => "Close the prompt and reopen the field.",
                        "army" or "searching" => "Open the field first.",
                        "replay" or "result" or "battle" or "closed" => "Use a fresh field before play begins.",
                        _ when p?.limited == true => "The full comparison did not finish in time.",
                        _ => "Keep the edge and bottom bar visible without moving the camera."
                    };
                    return;
                }
                long first = p.frozen?.anchor ?? frame.Sequence;
                if (Views.Count != 0 && (generation != frame.Generation || capture != frame.Capture || first != anchor ||
                    p.frozen?.previous != last || frame.Sequence <= last ||
                    frame.Captured100ns - stamp is <= 0 or > 18000000)) Reset();
                anchor = first;
                last = frame.Sequence;
                stamp = frame.Captured100ns;
                generation = frame.Generation;
                capture = frame.Capture;
                Views.Add(new FieldStudy.Sample(frame.Sequence, stamp, reading));
                Hint = "Keep the same field in view until the comparison finishes.";
            }
        }

        Trial trial;
        CancellationTokenSource trialJob;

        void CloseTrialReview()
        {
            trialJob?.Cancel();
            trialJob = null;
            if (trialReview.Content == null) return;
            trialReview.Content = null;
            trialReview.Visibility = Visibility.Collapsed;
            prompt.Text = Select;
            prompt.Visibility = Visibility.Visible;
        }

        void StartTrial()
        {
            if (session != null || studio.active != OraclePage ||
                studio.WindowState == WindowState.Minimized || windows.SelectedItem is not VisionWindowSource) return;
            EnableRouteReading();
            Start();
            if (session == null) return;
            trial = new Trial();
            read.IsEnabled = inspect.IsEnabled = compare.IsEnabled = light.IsEnabled = false;
            state.Text = "Field test · Waiting for a field";
        }

        void TrialFrame()
        {
            var reading = reader?.Result;
            var field = reading?.field;
            if (field != null && drawn != null && drawn == reader.Evidence &&
                drawn.IsFresh(500) && forecast.Visibility == Visibility.Visible &&
                session.IsCurrentFrame(displayed, FreshMs) && field.context?.Visible(reading.labels, shown) == true)
                trial.Observe(drawn, reading);
            state.Text = $"Field test   ·   {trial.Views.Count}/{TrialLength}   ·   {Math.Max(0, 20 - clock.ElapsedMilliseconds / 1000)}s left";
            if (trial.Views.Count < TrialLength) return;
            if (GlobalStop(started))
            {
                Finish("Test cancelled by global stop.", OperationalEvent.VisionGlobalStop);
                return;
            }
            var views = trial.Views.ToArray();
            Finish("Field test complete.", OperationalEvent.VisionStopped);
            ShowTrial(views);
        }

        void ShowTrial(FieldStudy.Sample[] frames)
        {
            state.Text = "Field test complete · Capture off";
            prompt.Visibility = Visibility.Collapsed;
            var live = frames.Select(f => f.View).ToArray();
            var counts = FieldStudy.Repeated(frames);
            var choices = new List<string> { "As observed", "Replan now", "Wait one view" };
            choices.AddRange(counts.Select(c => $"Only x{c.Count}"));
            var cache = new Dictionary<int, Comparison[]> { [0] = live };
            var body = new StackPanel { Margin = new Thickness(14) };
            var bar = new WrapPanel();
            var choose = new ComboBox
            {
                MinWidth = 144, Margin = new Thickness(0, 0, 8, 4),
                ItemsSource = frames.Select((_, i) => $"View {i + 1} of {frames.Length}").ToArray()
            };
            var mode = new ComboBox
            {
                MinWidth = 158, Margin = new Thickness(0, 0, 8, 4), ItemsSource = choices, SelectedIndex = 0
            };
            AutomationProperties.SetName(choose, "Test view");
            AutomationProperties.SetName(mode, "Opening scenario");
            bar.Children.Add(choose);
            bar.Children.Add(mode);
            bool adjusting = false;
            int Scenario() => mode.SelectedIndex >= 3 && adjusting
                ? mode.SelectedIndex + counts.Length : mode.SelectedIndex;
            body.Children.Add(bar);
            var totals = Detail("", 14);
            totals.SetResourceReference(TextBlock.ForegroundProperty, "Accent2");
            AutomationProperties.SetAutomationId(totals, "Next view comparison");
            Space(body, totals, 8);
            var map = new PracticeMap { Width = 330, Height = 176 };
            var canvas = new Viewbox { Child = map, Height = 176, HorizontalAlignment = HorizontalAlignment.Left };
            Space(body, canvas, 9);
            var split = Heading("", 17);
            split.TextWrapping = TextWrapping.Wrap;
            Space(body, split, 8);
            var info = Detail("");
            AutomationProperties.SetAutomationId(info, "Opening evidence");
            Space(body, info, 4);
            var help = Detail("", 12);
            Space(body, help, 10);
            Button adapt = null;
            adapt = studio.LivingButton("Auto-adjust", ToggleAdjustment, true);
            AutomationProperties.SetName(adapt, "Auto-adjust");
            adapt.IsEnabled = counts.Length != 0;
            adapt.ToolTip = adapt.IsEnabled
                ? "Check the selected count on each later view. Defaults to the largest repeated count. Click again to turn off."
                : "Keep the same count of two or more visible in all six views.";
            adapt.Margin = new Thickness(0, 0, 8, 4);
            bar.Children.Add(adapt);
            bar.Children.Add(studio.LivingButton("Dismiss", CloseTrialReview));

            void ToggleAdjustment()
            {
                if (counts.Length == 0) return;
                adjusting = !adjusting;
                if (mode.SelectedIndex < 3)
                    mode.SelectedIndex = 3 + Array.FindIndex(counts, c => c.Count == counts.Max(v => v.Count));
                else SelectScenario();
            }

            void Show()
            {
                int i = choose.SelectedIndex, option = Scenario();
                if (i < 0 || !cache.TryGetValue(option, out var views)) return;
                var p = views[i];
                if (p.adjustment is { } a)
                {
                    map.ShowPlan(a);
                    split.Text = a.Split;
                    totals.Text = $"x{a.count} · {views.Count(v => v.adjustment.Changed)} adjustments\n" + FieldStudy.Summary(views);
                    info.Text = $"{a.Decision}\n{a.Estimate}\n{FieldStudy.NextCheck(views, i)}";
                    help.Text = "Numbers mark the proposed groups. Each later view checks the previous formation before changing it. " +
                        "Lower work is better. One observed count, no units used or damage predicted.";
                    return;
                }
                if (option >= 3)
                {
                    var q = p.capacity;
                    map.Show(q.Map);
                    split.Text = string.Join("   /   ", q.groups.TakeWhile(n => n > 0)
                        .Select((n, k) => $"{Bearings[q.bearings[k]]} {n}")) + $"   ·   Reserve {q.held}";
                    int changed = views.Count(v => v.capacity.original != null &&
                        v.capacity.selected[1] < v.capacity.original[1]);
                    int infeasible = views.Count(v => v.capacity.original == null);
                    totals.Text = infeasible == views.Length ? $"x{q.count} only   ·   Rounding cannot fill all groups on any view" :
                        $"x{q.count} only   ·   Lower delayed work than rounding on {changed}/{views.Length - infeasible} comparable views" +
                        $"   ·   Rounding infeasible on {infeasible}";
                    info.Text = $"{q.compared} feasible plan{(q.compared == 1 ? "" : "s")}   ·   Delayed work {q.selected[1]} vs {q.single[1]} alone\n" +
                        (q.original == null ? "Rounding cannot fill all groups." :
                         $"Rounded percentage plan · {q.original[1]} delayed work");
                    help.Text = "The same counter showed this quantity across all six views. Unit roles are unknown. " +
                        "No stacks combined, no units used.";
                    return;
                }
                var shares = p.recovery?.shares ?? p.shares;
                map.Show(p.diagram);
                split.Text = string.Join("   /   ", shares.Take(3).TakeWhile(n => n > 0)
                    .Select((n, k) => $"{Bearings[p.bearings[k]]} {n}%")) + $"   ·   Reserve {shares[3]}%";
                totals.Text = option == 0 ? LaterSummary(views.Skip(1)) : FieldStudy.Compare(cache[1], cache[2]);
                info.Text = $"{p.RevisionLabel}   ·   {p.reviewed} routes   ·   Delayed work {(p.recovery?.work ?? p.selected)[1]} vs {p.single[1]} alone\n" +
                    (i == 0 ? "First view in this sample" : LaterWork(p)) +
                    (p.Waited ? "\n" + p.CoverTrade : "") +
                    (p.Revised || p.Waited ? "\n" + CheckChange(views, i) : "");
                help.Text = (option == 0 ? "Lower work is better. Choose a scenario to replan these six views. " :
                    "Replanned from reduced geometry. Waiting requires repeated evidence for a costlier reserve. ") +
                    (counts.Length == 0 ? "No repeated stack of two or more." :
                    "Try a visible count to see whole groups.") + " No input or score prediction.";
            }

            async void SelectScenario()
            {
                if (mode.SelectedIndex < 3) adjusting = false;
                adapt.Content = adjusting ? "Auto-adjust ✓" : "Auto-adjust";
                int option = Scenario();
                trialJob?.Cancel();
                trialJob = null;
                if (option < 0) return;
                if (cache.ContainsKey(option)) { Show(); return; }
                map.Show(null);
                totals.Text = "Comparing these six views…";
                split.Text = info.Text = help.Text = "";
                string root = studio.projectRoot;
                var at = DateTime.UtcNow;
                using var owner = new CancellationTokenSource();
                trialJob = owner;
                try
                {
                    var result = await Task.Run(() =>
                    {
                        var token = owner.Token;
                        var stock = option < 3 ? null : counts[(option - 3) % counts.Length];
                        var first = FieldStudy.Rehearse(root, frames, false, stock, token, option >= choices.Count);
                        var second = stock == null ? FieldStudy.Rehearse(root, frames, true, null, token) : null;
                        return (first, second);
                    }, owner.Token);
                    if (trialJob != owner || trialReview.Content != body || Scenario() != option) return;
                    if (GlobalStop(at)) { CloseTrialReview(); return; }
                    if (option < 3) { cache[1] = result.first; cache[2] = result.second; }
                    else cache[option] = result.first;
                    if (option >= choices.Count)
                    {
                        int changed = Array.FindIndex(result.first, v => v.adjustment.Changed);
                        if (changed >= 0) choose.SelectedIndex = changed;
                    }
                    Show();
                    studio.logs.Record(OperationalEvent.GameXStudied);
                }
                catch (Exception ex) when (ex is IOException or InvalidOperationException or ArgumentException or
                    UnauthorizedAccessException or InvalidDataException or Win32Exception or OperationCanceledException)
                {
                    if (trialJob != owner) return;
                    studio.logs.Record(OperationalEvent.GameXStudyUnavailable);
                    mode.SelectedIndex = 0;
                    help.Text = "The scenario did not finish on all six views. Showing the original estimates.";
                }
                finally
                {
                    if (trialJob == owner) trialJob = null;
                }
            }

            choose.SelectionChanged += (_, _) => Show();
            mode.SelectionChanged += (_, _) => SelectScenario();
            choose.SelectedIndex = frames.Length - 1;
            trialReview.Content = body;
            trialReview.Visibility = Visibility.Visible;
            trialReview.ScrollToTop();
        }
    }
}
