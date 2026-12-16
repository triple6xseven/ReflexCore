using ReflexCore.Vision;
using System;
using System.Collections.Generic;
using System.Linq;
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
            internal readonly List<Comparison> Views = new(TrialLength);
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

            internal void Observe(VisionFrameInfo frame, WindowTextReader.Field field)
            {
                if (frame.Sequence == last && generation == frame.Generation && capture == frame.Capture) return;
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
                Views.Add(p);
                Hint = "Keep the same field in view until the comparison finishes.";
            }
        }

        Trial trial;

        void CloseTrialReview()
        {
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
            inspect.IsChecked = counters.IsChecked = false;
            read.IsChecked = light.IsChecked = compare.IsChecked = true;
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
                trial.Observe(drawn, field);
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

        void ShowTrial(Comparison[] views)
        {
            state.Text = "Field test complete · Capture off";
            prompt.Visibility = Visibility.Collapsed;
            var body = new StackPanel { Margin = new Thickness(14) };
            var bar = new WrapPanel();
            var choose = new ComboBox
            {
                MinWidth = 156, Margin = new Thickness(0, 0, 8, 4),
                ItemsSource = views.Select((_, i) => $"View {i + 1} of {views.Length}").ToArray()
            };
            AutomationProperties.SetName(choose, "Test view");
            bar.Children.Add(choose);
            bar.Children.Add(studio.LivingButton("Dismiss", CloseTrialReview));
            body.Children.Add(bar);
            var totals = Detail(LaterSummary(views.Skip(1)), 14);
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
            Space(body, info, 4);
            Space(body, Detail("Rust compares the previous proposal with the first one on a later view. Lower estimated work is better. " +
                "This checks geometry only. No game input, damage prediction or training. Closing clears the views.", 12), 10);
            choose.SelectionChanged += (_, _) =>
            {
                int i = choose.SelectedIndex;
                if (i < 0) return;
                var p = views[i];
                var shares = p.recovery?.shares ?? p.shares;
                map.Show(p.diagram);
                split.Text = string.Join("   /   ", shares.Take(3).TakeWhile(n => n > 0)
                    .Select((n, k) => $"{Bearings[p.bearings[k]]} {n}%")) + $"   ·   Reserve {shares[3]}%";
                info.Text = $"{p.RevisionLabel}   ·   {p.reviewed} routes   ·   Delayed work {(p.recovery?.work ?? p.selected)[1]} vs {p.single[1]} alone\n" +
                    (i == 0 ? "First view in this sample" : LaterWork(p)) +
                    (p.Revised ? "\n" + CheckChange(views, i) : "");
            };
            choose.SelectedIndex = views.Length - 1;
            trialReview.Content = body;
            trialReview.Visibility = Visibility.Visible;
            trialReview.ScrollToTop();
        }
    }
}
