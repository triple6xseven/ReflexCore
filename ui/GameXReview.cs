using ReflexCore.Vision;
using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Diagnostics;
using System.Threading;
using System.Threading.Tasks;
using System.IO;
using System.Linq;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Threading;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    sealed partial class GameXView
    {
        readonly Sw saveResults = new(false)
        {
            Content = "Save new Experimental results on this PC",
            HorizontalAlignment = HorizontalAlignment.Left,
            ToolTip = "Off at startup. Up to 24 local attempts. Turning this off keeps previously saved results."
        };
        readonly TextBlock experimentalHistory = Detail("", 12);
        readonly List<AssaultResult> recentResults = new();
        string saveWarning = "";

        void AddExperimentalHistory(StackPanel panel)
        {
            AutomationProperties.SetAutomationId(saveResults, "Save Experimental results");
            AutomationProperties.SetName(experimentalHistory, "Recent Experimental results");
            saveResults.Changed += _ => RefreshExperimentalHistory();
            analysis.Expanded += (_, _) => RefreshExperimentalHistory();
            Space(panel, saveResults, 10);
            Space(panel, experimentalHistory, 6);
        }

        void RefreshExperimentalHistory()
        {
            string text;
            try { text = AssaultResult.Summary(recentResults, AssaultResult.Read(AssaultResult.Location)); }
            catch (Exception ex) when (BrowserCheckError(ex))
            {
                text = "Saved history unavailable. Existing records were kept.\n" +
                    AssaultResult.Summary(recentResults, Array.Empty<AssaultResult>());
            }
            experimentalHistory.Text = saveWarning + (saveResults.On ?
                "Saving up to 24 attempts locally. This display log is separate from opening lessons." :
                "Saving is off. This session and previously saved results are shown.") +
                (text.Length == 0 ? "" : "\n" + text);
        }

        void RememberExperimental(AssaultResult result, int issue, int[] score)
        {
            result.Finish(issue, score);
            recentResults.Insert(0, result);
            if (recentResults.Count > AssaultResult.Limit) recentResults.RemoveAt(AssaultResult.Limit);
            saveWarning = "";
            if (saveResults.On)
            {
                try { result.Save(AssaultResult.Location); }
                catch (Exception ex) when (BrowserCheckError(ex))
                {
                    saveWarning = "Latest result kept in memory only. Existing records were kept.\n";
                    saveResults.Put(false);
                    Note("Could not save this Experimental result. Saving turned off.");
                }
            }
            if (analysis.IsExpanded) RefreshExperimentalHistory();
        }

        void OpenReview(bool adjust)
        {
            if (owner.Armed || activeRun != null || scanning || studio.active != GameXPage) return;
            try
            {
                var clips = PracticeReview.Read(PracticeReview.Location);
                display?.Close();
                var recorded = new LiveWindow(this, clips, adjust);
                display = recorded;
                recorded.Closed += (_, _) => { if (display == recorded) display = null; };
                recorded.Show();
                if (windows.SelectedItem is VisionWindowSource source) recorded.CheckPosition(source.Window);
            }
            catch (Exception ex) when (ex is IOException or InvalidDataException or UnauthorizedAccessException or System.Security.SecurityException)
            {
                state.Text = "Could not read the recorded scans. Practice and live viewing are still available.";
            }
        }

        sealed partial class LiveWindow
        {
            // Playback has its own clock and drawing. It never dispatches a
            // GameXUpdate or writes to the live owner, practice ledger or queue.
            void ShowClips(GameXView view, PracticeReview[][] clips, StackPanel body, bool adjust)
            {
                var mode = Label("RECORDING    /    STORED PLAN", 12, "Accent2");
                var policy = new WrapPanel();
                mode.VerticalAlignment = VerticalAlignment.Center;
                Space(body, policy, 0);
                Space(body, mode, 0);
                var sources = new WrapPanel();
                AutomationProperties.SetName(sources, "Recorded scans");
                Space(body, sources, 2);
                var choices = new Button[clips.Length];
                var bar = new WrapPanel();
                var rates = new[] { 0.5, 1, 2, 4 };
                var speed = new ComboBox { Width = 78, Margin = new Thickness(0, 0, 8, 4),
                    ItemsSource = new[] { "0.5×", "1×", "2×", "4×" }, SelectedIndex = 1 };
                AutomationProperties.SetName(speed, "Playback speed");
                var clock = new Stopwatch();
                var timer = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(50) };
                int index = 0, previous = -1;
                double position = 0, rate = 1;
                var clip = clips[0];
                Space(body, bar, 1);
                var progress = Label("", 12, "Sub");
                Space(body, progress, 3);
                var track = new Slider
                {
                    Minimum = 1, Maximum = clip.Length, Value = 1,
                    IsMoveToPointEnabled = true, IsSnapToTickEnabled = true,
                    TickFrequency = 1, SmallChange = 1, LargeChange = 5,
                    ToolTip = "Pick a frame to pause. Use the arrow keys to step through the plan."
                };
                AutomationProperties.SetName(track, "Recorded frame");
                Space(body, track, 2);

                var headline = Heading("", 19);
                headline.TextWrapping = TextWrapping.Wrap;
                AutomationProperties.SetAutomationId(headline, "Recorded proposal");
                Space(body, headline, 6);
                var drawing = new Viewbox { Child = Map, MaxHeight = 180, Stretch = Stretch.Uniform };
                SizeChanged += (_, e) =>
                {
                    if (e.HeightChanged) drawing.MaxHeight = Math.Max(135, Math.Min(228, e.NewSize.Height - 503));
                };
                Space(body, drawing, 4);
                var controls = new WrapPanel();
                controls.Children.Add(Switch("Edge", true, on => { Map.Edge = on; Map.InvalidateVisual(); }));
                controls.Children.Add(Switch("Features", true, on => { Map.Targets = on; Map.InvalidateVisual(); }));
                controls.Children.Add(Switch("Approaches", true, on => { Map.Entries = on; Map.InvalidateVisual(); }));
                Space(body, controls, 4);
                var detail = Detail("", 13);
                var decision = Label("", 14, "Accent2");
                decision.TextWrapping = TextWrapping.Wrap;
                var alternatives = Detail("", 13);
                Space(body, detail, 7);
                Space(body, decision, 6);
                Space(body, alternatives, 4);
                var caption = Detail("Recorded geometry only. Circles mark proposals. No game input, verified lineup or battle result.", 12);
                Space(body, caption, 6);

                WindowTextReader.Comparison[] fresh = null, immediate = null, waiting = null, adjusted = null;
                bool Adapting() => adjusted != null && fresh == adjusted;
                string comparison = "";
                long elapsed = 0;
                CancellationTokenSource job = null;
                Button play = null, replan = null, step = null, timing = null, adapt = null;
                int quantity = 27;
                int onlyChange = -1;
                var sizes = new StackPanel { Orientation = Orientation.Horizontal };
                AutomationProperties.SetName(sizes, "Hypothetical group size");
                play = view.studio.LivingButton("Pause", Toggle);
                play.MinWidth = 78;
                play.Margin = new Thickness(0, 0, 6, 4);
                bar.Children.Add(play);
                var restart = view.studio.LivingButton("Restart", Start);
                restart.Margin = new Thickness(0, 0, 0, 4);
                bar.Children.Add(restart);
                timing = view.studio.LivingButton("Compare timing", CompareTiming);
                // The three labels must keep the same hit target while switching.
                timing.MinWidth = 128;
                timing.Margin = new Thickness(0, 0, 8, 2);
                foreach (int count in FieldStudy.Simulations)
                {
                    var option = view.studio.LivingButton($"x{count}", () =>
                    {
                        if (job != null || Adapting() && quantity == count) return;
                        quantity = count;
                        Adjust();
                    });
                    option.Width = 38;
                    option.MinWidth = 0;
                    option.Tag = count;
                    option.Padding = new Thickness(1, 0, 1, 0);
                    option.Margin = new Thickness(0, 0, 4, 2);
                    option.ToolTip = $"Simulate {count} units on this scan. Saved fields contain no troop counts.";
                    AutomationProperties.SetName(option, $"Try x{count}");
                    sizes.Children.Add(option);
                }
                void ShowQuantity()
                {
                    foreach (Button item in sizes.Children)
                    {
                        bool selected = Adapting() && (int)item.Tag == quantity;
                        item.SetResourceReference(StyleProperty, selected ? "LivingPrimary" : "LivingButton");
                    }
                }
                adapt = view.studio.LivingButton("Auto-adjust", Adjust, true);
                adapt.Margin = new Thickness(0, 0, 8, 2);
                adapt.ToolTip = "Check each plan on the next recorded view. Changes are proposals only.";
                policy.Children.Add(adapt);
                policy.Children.Add(sizes);
                policy.Children.Add(timing);
                timing.ToolTip = "Check whether waiting one view before switching to a slower plan helps when a group stalls.";
                replan = view.studio.LivingButton("Replan", Replan);
                replan.Margin = new Thickness(6, 0, 0, 4);
                SetAction("Replan");
                bar.Children.Add(replan);
                step = view.studio.LivingButton("Next change", NextDecision);
                step.Margin = new Thickness(6, 0, 0, 4);
                step.ToolTip = "Pause when Rust switches routes or waits for another view. Wrap to the first decision.";
                step.Visibility = Visibility.Collapsed;
                bar.Children.Add(step);

                void SetAction(string text)
                {
                    replan.Content = text;
                    AutomationProperties.SetName(replan, text);
                    replan.ToolTip = text switch
                    {
                        "Cancel" => "Stop the pending calculation and return to the recorded plan.",
                        "Stored plan" => "Show the proposals saved with this recording.",
                        _ => "Run Rust on this recording without giving it any saved choices."
                    };
                }

                void Reset()
                {
                    job?.Cancel();
                    job = null;
                    fresh = immediate = waiting = adjusted = null;
                    track.IsEnabled = adapt.IsEnabled = sizes.IsEnabled = true;
                    ShowQuantity();
                    comparison = "";
                    timing.IsEnabled = true;
                    timing.Content = "Compare timing";
                    AutomationProperties.SetName(timing, "Compare timing");
                    SetAction("Replan");
                    step.Visibility = Visibility.Collapsed;
                    mode.Text = "RECORDING    /    STORED PLAN";
                    caption.Text = "Recorded geometry only. Circles mark proposals. No game input, verified lineup or battle result.";
                    play.IsEnabled = restart.IsEnabled = speed.IsEnabled = true;
                }

                void Replan()
                {
                    if (job != null || fresh != null) { Reset(); Start(); return; }
                    Calculate(false);
                }

                void CompareTiming()
                {
                    if (job != null) return;
                    if (waiting == null || Adapting()) { Calculate(true); return; }
                    ShowPolicy(fresh != waiting);
                    StopAt(index);
                }

                void ShowPolicy(bool delayed)
                {
                    fresh = delayed ? waiting : immediate;
                    ShowQuantity();
                    mode.Text = delayed ? "RECORDING    /    WAIT ONE VIEW" : "RECORDING    /    IMMEDIATE";
                    SetAction("Stored plan");
                    string label = delayed ? "Show immediate" : waiting == null ? "Compare timing" : "Show wait";
                    timing.Content = label;
                    AutomationProperties.SetName(timing, label);
                    timing.ToolTip = delayed ? "Show the immediate plan at this frame." :
                        "Compare a slower alternative only after it improves coverage on two views.";
                    int revised = fresh.Count(p => p?.Revised == true);
                    int held = fresh.Count(p => p?.Waited == true);
                    int missed = fresh.Count(p => p?.recheck != null && p.recheck[0] == 0);
                    string advance = held > 0 ? "Next decision" : "Next change";
                    step.Content = advance;
                    AutomationProperties.SetName(step, advance);
                    step.Visibility = revised + held > 0 ? Visibility.Visible : Visibility.Collapsed;
                    caption.Text = $"{fresh.Count(p => p != null)}/{fresh.Length} planned · {revised} revised · {held} deferred · {missed} unbound · {elapsed} ms\n" +
                        (waiting == null ? LaterSummary(fresh) : comparison) +
                        "\nLower work is better. No game input or outcome.";
                }

                void Adjust()
                {
                    if (job == null) Calculate(false, quantity);
                }

                void ShowAdjustment(WindowTextReader.Comparison[] plans, int count)
                {
                    bool sameView = Adapting();
                    fresh = adjusted = plans;
                    ShowQuantity();
                    SetAction("Stored plan");
                    int changes = plans.Count(p => p?.adjustment?.Changed == true);
                    string label = changes == 1 ? "1 adjustment" : $"{changes} adjustments";
                    mode.Text = $"WHAT IF  /  x{count}   ·   {label}   ·   {elapsed} ms";
                    timing.Content = "Compare timing";
                    AutomationProperties.SetName(timing, "Compare timing");
                    timing.ToolTip = "Return to percentage plans and compare when to switch.";
                    step.Content = "Next change";
                    AutomationProperties.SetName(step, "Next change");
                    int first = Array.FindIndex(plans, p => p?.adjustment?.Changed == true);
                    onlyChange = changes == 1 ? first : -1;
                    step.Visibility = first >= 0 ? Visibility.Visible : Visibility.Collapsed;
                    caption.Text = FieldStudy.Summary(plans) +
                        "\nLower work is better. Simulated quantity, estimated coverage. No input or score.";
                    if (sameView) { StopAt(index); return; }
                    StopAt(FieldStudy.FirstDecision(plans));
                }

                async void Calculate(bool compare, int? count = null)
                {
                    var selected = clip;
                    var root = view.studio.projectRoot;
                    var baseline = immediate;
                    timer.Stop();
                    clock.Reset();
                    play.IsEnabled = restart.IsEnabled = speed.IsEnabled = timing.IsEnabled = false;
                    track.IsEnabled = adapt.IsEnabled = sizes.IsEnabled = false;
                    step.Visibility = Visibility.Collapsed;
                    SetAction("Cancel");
                    mode.Text = "RECORDING    /    COMPARING";
                    headline.Text = "Calculating new routes…";
                    caption.Text = "";
                    detail.Text = decision.Text = alternatives.Text = "";
                    Map.Show(null);
                    using var pending = new CancellationTokenSource();
                    job = pending;
                    var duration = Stopwatch.StartNew();
                    try
                    {
                        var rows = await Task.Run(() =>
                        {
                            var regular = count.HasValue ? FieldStudy.Adjust(root, selected, count.Value, pending.Token)
                                : baseline ?? FieldStudy.Run(root, selected, pending.Token);
                            var trial = compare ? FieldStudy.WaitForCover(root, selected, pending.Token) : null;
                            return (regular, trial);
                        }, pending.Token);
                        if (job != pending || pending.IsCancellationRequested || !IsVisible || clip != selected) return;
                        elapsed = duration.ElapsedMilliseconds;
                        if (count.HasValue)
                        {
                            if (!rows.regular.Any(p => p?.adjustment != null)) throw new InvalidDataException();
                            ShowAdjustment(rows.regular, count.Value);
                            view.studio.logs.Record(OperationalEvent.GameXStudied, durationMs: elapsed);
                            return;
                        }
                        immediate = rows.regular;
                        waiting = rows.trial;
                        if (compare) comparison = FieldStudy.Compare(immediate, waiting);
                        ShowPolicy(compare);
                        view.studio.logs.Record(OperationalEvent.GameXStudied, durationMs: elapsed);
                        int firstWait = compare ? Array.FindIndex(waiting, p => p?.Waited == true) : -1;
                        if (firstWait >= 0) StopAt(firstWait);
                        else Start();
                    }
                    catch (Exception ex) when (ex is IOException or InvalidOperationException or ArgumentException or
                        UnauthorizedAccessException or InvalidDataException or Win32Exception or OperationCanceledException)
                    {
                        if (job != pending) return;
                        view.studio.logs.Record(OperationalEvent.GameXStudyUnavailable, durationMs: duration.ElapsedMilliseconds);
                        if (baseline != null)
                        {
                            ShowPolicy(false);
                            StopAt(index);
                            caption.Text = "Comparison unavailable. Showing the immediate plan.\n" + caption.Text;
                            return;
                        }
                        Reset();
                        Start();
                        caption.Text = "Only the stored scan is visible. Rust could not replan this scan. Check the installed runtime.";
                    }
                    finally
                    {
                        if (job == pending)
                        {
                            job = null;
                            play.IsEnabled = restart.IsEnabled = speed.IsEnabled = timing.IsEnabled = true;
                            track.IsEnabled = sizes.IsEnabled = true;
                            adapt.IsEnabled = !Adapting();
                        }
                    }
                }

                void Render()
                {
                    if (index == previous) return;
                    previous = index;
                    step.IsEnabled = !Adapting() || index != onlyChange;
                    var f = clip[index];
                    var v = f.Values;
                    if (fresh != null)
                    {
                        var p = fresh[index];
                        if (p?.adjustment is { } a)
                        {
                            Map.ShowPlan(a);
                            headline.Text = a.Split;
                            detail.Text = a.Estimate;
                            decision.Text = a.Decision;
                            alternatives.Text = FieldStudy.NextCheck(fresh, index);
                            return;
                        }
                        Map.Show(p?.diagram ?? f.Map.Select(row => new[] { row[0], row[1], row[2], row[3], 0 }).ToArray());
                        headline.Text = "Waiting for a stable view";
                        detail.Text = "Saved decisions withheld";
                        decision.Text = v[11] < 3 ? "Waiting for three observations" : v[1] == 0 ?
                            "Card spacing uncertain" : "Too little geometry or no estimate in time";
                        alternatives.Text = "";
                        if (p == null) return;
                        var split = p.recovery?.shares ?? p.shares;
                        headline.Text = string.Join(" / ", split.TakeWhile((s, k) => k < 3 && s > 0).Select(s => $"{s}%")) +
                            $"  ·  {split[3]}% reserve";
                        int delayed = (p.recovery?.work ?? p.selected)[1];
                        detail.Text = $"{p.reviewed} routes{(p.limited ? " · Partial search" : "")}   ·   Delayed work {delayed} vs {p.single[1]} with one group";
                        decision.Text = p.RevisionLabel;
                        alternatives.Text = p.DelayComparison;
                        if (p.Waited)
                        {
                            var feedback = index + 1 < fresh.Length ? fresh[index + 1]?.HoldComparison : null;
                            alternatives.Text = p.CoverTrade + "\n" +
                                (string.IsNullOrEmpty(feedback) ? "Next view · No comparison available" : feedback);
                        }
                        else if (p.Revised)
                            alternatives.Text += "\n" + CheckChange(fresh, index);
                        else if (p.frozen != null) alternatives.Text += "\n" + LaterWork(p);
                        if (p.confirmation?.confirmed == true)
                            alternatives.Text += "\n" + p.CoverTrade;
                        else if (p.recovery is { } support && support.covered > support.initial)
                            alternatives.Text += $"\nIf a group stalls · {support.initial} → {support.covered} patches in the weakest case";
                        return;
                    }
                    Map.Show(f.Map);
                    headline.Text = f.Proposed ? $"{f.Distribution}  ·  {v[9]}% reserve" : "Reading the field";
                    string pitch = v[1] > 0 ? $"Card spacing ≈ {v[1] / 10.0:0.#} px at 960 px" : "Card spacing uncertain";
                    detail.Text = $"{v[2]} edge samples   ·   {v[3]} features   ·   {v[4]} approaches\n{pitch}";
                    decision.Text = f.Decision;
                    string costs = f.Proposed ? $"\nCost   ·   Single {v[13]}   ·   Best {v[14]}   ·   Chosen {v[15]}" : "";
                    alternatives.Text = $"{v[5]:N0} options{(v[12] == 1 ? " (limit reached)" : "")}   ·   {v[16]} sectors   ·   {v[10] / 1000.0:0.00} ms in Rust{costs}";
                }

                void Update()
                {
                    position = Math.Min(clip.Last().Time, position + rate * clock.Elapsed.TotalMilliseconds);
                    if (clock.IsRunning) clock.Restart();
                    while (index < clip.Length - 1 && clip[index + 1].Time <= position) index++;
                    Render();
                    track.Value = index + 1;
                    progress.Text = $"Frame {index + 1} / {clip.Length}     ·     {position / 1000:0.0} / {clip.Last().Time / 1000.0:0.0} s";
                    if (index == clip.Length - 1)
                    {
                        timer.Stop();
                        clock.Reset();
                        SetPlayback("Replay");
                    }
                }

                void Start()
                {
                    position = index = 0;
                    previous = -1;
                    SetPlayback("Pause");
                    clock.Restart();
                    Update();
                    timer.Start();
                }

                void SetPlayback(string label)
                {
                    if (Equals(play.Content, label)) return;
                    play.Content = label;
                    AutomationProperties.SetName(play, label);
                }

                void Toggle()
                {
                    if (index == clip.Length - 1) { Start(); return; }
                    if (clock.IsRunning)
                    {
                        Update();
                        clock.Reset();
                        timer.Stop();
                        if (index < clip.Length - 1) SetPlayback("Resume");
                    }
                    else { clock.Restart(); timer.Start(); SetPlayback("Pause"); }
                }

                void StopAt(int target)
                {
                    timer.Stop();
                    clock.Reset();
                    position = clip[target].Time;
                    index = target;
                    previous = -1;
                    SetPlayback("Resume");
                    Update();
                }

                void NextDecision()
                {
                    if (job != null || fresh == null) return;
                    for (int offset = 1; offset <= fresh.Length; offset++)
                    {
                        int target = (index + offset) % fresh.Length;
                        if (Adapting() ? fresh[target]?.adjustment?.Changed != true :
                            fresh[target]?.Revised != true && fresh[target]?.Waited != true) continue;
                        StopAt(target);
                        return;
                    }
                }

                track.ValueChanged += (_, e) =>
                {
                    int selected = (int)Math.Round(e.NewValue) - 1;
                    if (job == null && selected != index && selected >= 0 && selected < clip.Length)
                        StopAt(selected);
                };
                for (int i = 0; i < clips.Length; i++)
                {
                    int slot = i;
                    var button = view.studio.LivingButton($"Scan {i + 1}  ·  {clips[i].Length} frames", () =>
                    {
                        if (clip == clips[slot]) return;
                        bool useQuantity = Adapting();
                        Reset();
                        clip = clips[slot];
                        index = 0;
                        previous = -1;
                        track.Value = 1;
                        track.Maximum = clip.Length;
                        for (int j = 0; j < choices.Length; j++) choices[j].IsEnabled = j != slot;
                        if (useQuantity) Adjust();
                        else Start();
                    });
                    choices[i] = button;
                    button.IsEnabled = i != 0;
                    button.Margin = new Thickness(0, 0, 6, 4);
                    sources.Children.Add(button);
                }
                sources.Children.Add(speed);
                speed.SelectionChanged += (_, _) => { if (speed.SelectedIndex >= 0) { Update(); rate = rates[speed.SelectedIndex]; } };
                timer.Tick += (_, _) => Update();
                Closed += (_, _) => { job?.Cancel(); job = null; timer.Stop(); clock.Reset(); };
                Loaded += (_, _) =>
                {
                    if (adjust) Adjust();
                    else Start();
                };
            }
        }
    }
}
