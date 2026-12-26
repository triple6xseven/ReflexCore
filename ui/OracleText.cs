using ReflexCore.Vision;
using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.IO;
using System.Globalization;
using System.Linq;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Media;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    sealed partial class OracleView
    {
        // Read-only, 30 x 16 evidence in a normalized 960 x 540 plane.
        // Keep OCR boxes separate so reviewed labels retain their indices.
        sealed class FieldLayer : FrameworkElement
        {
            int[][] rows;

            internal void Show(int[][] value)
            {
                if (ReferenceEquals(rows, value)) return;
                rows = value;
                Visibility = value == null ? Visibility.Collapsed : Visibility.Visible;
                InvalidateVisual();
            }

            protected override void OnRender(DrawingContext dc)
            {
                if (rows == null || ActualWidth < 1 || ActualHeight < 1) return;
                double sx = ActualWidth / 960, sy = ActualHeight / 540;
                var entry = new Pen((Brush)FindResource("Accent2"), 3.5);
                var edge = new Pen(Brushes.OrangeRed, 2.5);
                var shadow = new Pen(Brushes.Black, 5);
                var patch = new Pen(Brushes.White, 2);
                for (int i = 0; i < rows.Length; i++)
                {
                    var r = rows[i];
                    for (int j = 0; j < 30; j++)
                    {
                        int bit = 1 << j;
                        if (((r[1] | r[2] | r[4]) & bit) == 0) continue;
                        double x = (112.5 + j * 25) * sx, y = (52.5 + i * 25) * sy;
                        var center = new Point(x, y);
                        if ((r[1] & bit) != 0)
                        {
                            dc.DrawLine(shadow, new Point(x - 5, y), new Point(x + 5, y));
                            dc.DrawLine(edge, new Point(x - 5, y), new Point(x + 5, y));
                        }
                        if ((r[2] & bit) != 0)
                        {
                            dc.DrawEllipse(null, shadow, center, 3.2, 3.2);
                            dc.DrawEllipse(null, patch, center, 3.2, 3.2);
                        }
                        if ((r[4] & bit) != 0)
                        {
                            dc.DrawEllipse(null, shadow, center, 11, 11);
                            dc.DrawEllipse(null, entry, center, 11, 11);
                        }
                    }
                }
            }
        }

        readonly FieldLayer routeMap = new() { Visibility = Visibility.Collapsed, IsHitTestVisible = false };
        static readonly string[] Bearings = { "", "E", "SE", "S", "SW", "W", "NW", "N", "NE" };

        bool ArmyVisible()
        {
            bool Word(string text) => shown.Any(w => w.top * 5 < drawn.Height * 2 &&
                string.Equals(w.text, text, StringComparison.OrdinalIgnoreCase));
            return Word("My") && Word("Army") && (Word("Saved") || Word("Recipes"));
        }

        readonly Canvas boxes = new() { ClipToBounds = true };
        readonly Viewbox overlay = new() { IsHitTestVisible = false, Stretch = Stretch.Uniform };
        readonly TextBlock labels = Detail("", 12);
        readonly TextBlock textStatus = Detail("", 12);
        readonly TextBlock forecast = Detail("", 13);
        readonly TextBlock timing = Detail("", 12);
        long notedTiming;
        readonly CheckBox compare = new() { Content = "Compare routes", Visibility = Visibility.Collapsed };
        readonly CheckBox read = new() { Content = "Read text" };
        readonly CheckBox light = new() { Content = "Light on dark", Visibility = Visibility.Collapsed };
        readonly CheckBox counters = new() { Content = "Small counters", Visibility = Visibility.Collapsed };
        WindowTextReader reader;
        bool readerFailed;
        long notedFollow, notedReserve, notedResponse, notedWithdrawal;
        VisionFrameInfo drawn;
        readonly List<WindowTextReader.Word> shown = new();

        void AddTextControls(Panel parent)
        {
            foreach (var toggle in new[] { read, light, counters, compare, inspect })
            {
                toggle.Margin = new Thickness(0, 0, 12, 0);
                toggle.VerticalAlignment = VerticalAlignment.Center;
                toggle.SetResourceReference(Control.ForegroundProperty, "Text");
                AutomationProperties.SetName(toggle, (string)toggle.Content);
                if (toggle != inspect)
                {
                    toggle.Checked += ToggleReading;
                    toggle.Unchecked += ToggleReading;
                }
                parent.Children.Add(toggle);
            }
            void ToggleReading(object sender, RoutedEventArgs e)
            {
                StopReading(false);
                readerFailed = false;
                if (read.IsChecked != true) inspect.IsChecked = counters.IsChecked = compare.IsChecked = false;
                compare.IsEnabled = counters.IsChecked != true;
                counters.IsEnabled = compare.IsChecked != true;
                FitForecast();
                compare.Visibility = inspect.Visibility = counters.Visibility = light.Visibility =
                    read.IsChecked == true ? Visibility.Visible : Visibility.Collapsed;
                light.IsEnabled = counters.IsChecked != true;
                if (read.IsChecked == true)
                    textStatus.Text = session == null ? "Start observation to read labels." : "Waiting for a fresh frame.";
                textStatus.Visibility = light.Visibility;
            }
            read.ToolTip = "Read possible words locally. Find a field can send reviewed labels to the local model on request.";
            compare.ToolTip = "Compare group splits on the visible field under normal and slow movement. Local estimates only. No game input.";
            light.ToolTip = "Isolate bright text on a dark or textured background.";
            counters.ToolTip = "Experimental. Small bright quantities and percentages may be missed or misread. Turn this off to read words and prompts.";
        }

        void AddReading(StackPanel stats)
        {
            var layers = new Grid();
            layers.Children.Add(routeMap);
            layers.Children.Add(boxes);
            overlay.Child = layers;
            AutomationProperties.SetAutomationId(routeMap, "Route map");
            AutomationProperties.SetAutomationId(textStatus, "OCR status");
            AutomationProperties.SetAutomationId(labels, "OCR text");
            AutomationProperties.SetAutomationId(boxes, "OCR boxes");
            labels.TextWrapping = TextWrapping.NoWrap;
            labels.TextTrimming = TextTrimming.CharacterEllipsis;
            textStatus.Visibility = labels.Visibility = Visibility.Collapsed;
            Space(stats, textStatus, 3);
            Space(stats, labels, 3);
            AutomationProperties.SetAutomationId(forecast, "Field outlook");
            ToolTipService.SetInitialShowDelay(forecast, 180);
            forecast.Visibility = Visibility.Collapsed;
            Space(stats, forecast, 3);
            AutomationProperties.SetAutomationId(timing, "Meter timing");
            timing.SetResourceReference(TextBlock.ForegroundProperty, "Accent2");
            timing.Visibility = Visibility.Collapsed;
            Space(stats, timing, 3);
            studio.oracleHost.SizeChanged += (_, _) => FitForecast();
            frame.ToolTipOpening += (_, _) =>
                frame.ToolTip = $"{geometry.Text}\n{resources.Text}\n{timeline.Text}";
        }

        void FitForecast()
        {
            // In a short window give the projection the three diagnostic
            // lines. The current frame still exposes them on hover.
            bool compact = session != null && compare.IsChecked == true && studio.oracleHost.ActualHeight < 680;
            geometry.Visibility = resources.Visibility = timeline.Visibility =
                compact ? Visibility.Collapsed : Visibility.Visible;
            frame.ToolTip = compact ? "Frame details" : null;
        }

        void ClearBoxes(bool replacing = false)
        {
            ClearLayout(replacing);
            ClearForecast();
            drawn = null;
            shown.Clear();
            boxes.Children.Clear();
            labels.Text = "";
            labels.Visibility = Visibility.Collapsed;
        }

        void ClearForecast()
        {
            routeMap.Show(null);
            if (reader != null)
                timing.Visibility = Visibility.Collapsed;
            forecast.ToolTip = null;
            forecast.Text = "";
            forecast.Visibility = Visibility.Collapsed;
        }

        static string SceneLabel(WindowTextReader.FieldContext context, VisionFrameInfo frame) => context?.phase switch
        {
            "army" => "Army screen · Waiting for a field. Scout watches the next opening without pressing Attack.",
            "searching" => "Looking for a field · No plan yet.",
            "replay" => "Replay visible · Opening plan hidden.",
            "result" => "Result screen · Scout does not record scores.",
            "conflict" => "Conflicting screen cues · Waiting for a clear view.",
            "prompt" => "Prompt visible · Opening plan cleared.",
            "closed" => "Opening closed · Start a new observation for the next field.",
            "battle" => "Battle in progress · Opening plan retired.",
            "preparation" when context.planning_ms is int ms =>
                $"Preparing · {Math.Max(0, Math.Floor((ms - frame.AgeMilliseconds) / 1000))}s planning estimate",
            "preparation" => "Preparing · Start time unknown",
            _ => ""
        };

        void ShowMeter(WindowTextReader.FieldMeter meter, VisionFrameInfo frame)
        {
            forecast.Text = $"Battle in progress · Overall Damage {meter.Percent}% · On screen only";
            forecast.ToolTip = "Repeated label and percentage on the same display. This is not a recorded result.";
            if (meter.window is not { } w || w.ahead_ms <= frame.AgeMilliseconds) return;
            int gain = w.@base - w.start;
            double left = (w.ahead_ms - frame.AgeMilliseconds) / 1000.0;
            string method = w.hold == true ? "No change" : "Recent pace";
            forecast.Text += $"\n{method} · {w.Pick}% at the next check in {left:0.0}s · Last interval +{gain} pts";
            if (meter.Percent > w.Pick) forecast.Text += " · Already exceeded";
            forecast.ToolTip += $"\nAt {w.@base}%, Rust saved two 5s forecasts. No change {w.@base}%, recent pace {w.pace}%." +
                "\nThe closer forecast guides the next choice. Ties keep the previous method. A gap clears both.";
            if (w.prior is { } p)
            {
                forecast.Text += $"\nLast check · Expected {p.Pick}% · Read {p.observed}%" +
                    (p.hold != w.hold ? " · Switched method" : " · Kept method");
                forecast.ToolTip += $"\nChecked after {p.elapsed_ms/1000.0:0.0}s. No change {p.start}%, recent pace {p.pace}%, observed {p.observed}%." +
                    (p.hold != w.hold ? " Method changed." : " Method retained.");
            }
        }

        // Keep the 5s decision and its first independent observation fixed
        // even when a newer reading changes what is safe to propose now.
        string CheckReserve(WindowTextReader.ReserveCheck review, ref string action)
        {
            var f = review.change.follow;
            var response = review.response;
            string headline = $"5s goal {f.goal}% · Read {review.observed}%";
            if (review.@checked != notedReserve)
            {
                notedReserve = review.@checked;
                string limits = response == null ? "" : $" · Limit {response.previous.probe} → {response.revised}";
                Note($"5s check · Goal {f.goal}% · Read {review.observed}%{limits}");
            }
            if (review.Expired)
            {
                if (f.advice != "done") action = "No fresh estimate";
                return "Reserve check expired";
            }
            if (response?.later is not { } later)
            {
                if (review.CurrentLimit != f.probe) action += $" · Flat limit {f.probe}";
                return headline;
            }
            string trend = later.value == review.observed ? "Flat" : "Rising";
            if (notedResponse != later.frame)
            {
                notedResponse = later.frame;
                Note($"2s recheck · {review.observed}% → {later.value}% · Limit {response.revised} → {later.probe}");
            }
            if (response.active != later.probe)
            {
                if (notedWithdrawal != later.frame)
                {
                    notedWithdrawal = later.frame;
                    Note($"Progress resumed · Limit {later.probe} → 0");
                }
                return "Progress resumed · Limit withdrawn";
            }
            return $"2s recheck · {trend} {review.observed}% → {later.value}% · Goal {response.target}%";
        }

        static string ReserveDetail(WindowTextReader.ReserveCheck review)
        {
            if (review.response is not { } s) return "";
            string detail = $"\nLimit before the check {s.previous.probe}, at the check {s.revised}. " +
                $"After another 2s, compare with {s.target}% on the original clock.";
            if (s.first is { } first)
                detail += $"\nNext confirmed HUD {first.value}% after {first.age_ms - review.elapsed_ms} ms.";
            if (review.Expired) return detail + " The later reading missed its window.";
            if (s.later is { } later)
                detail += $"\nAfter {later.age_ms - review.elapsed_ms} ms the HUD read {later.value}%. " +
                    $"Limit {s.revised} → {later.probe}. " +
                    (s.active != later.probe ? "A newer gain cancelled that suggestion." :
                        later.value > review.observed ? "Progress continued. Keep the reserve." :
                        "A flat reading uses the share still needed and protects any opening reserve.");
            return detail;
        }

        // Separate timing evidence from the reserve advice. A timeout or Stop
        // cannot turn a still-flat meter into an observed wait.
        void ShowTiming(WindowTextReader.Reading reading, bool stopped = false)
        {
            var (pairs, unavailable, pending, last) = reading?.Timings ?? default;
            if (stopped && pending != null) { pending = null; unavailable++; }
            if (pending == null && last == null && unavailable == 0)
            {
                timing.Visibility = Visibility.Collapsed;
                timing.Text = "";
                timing.ToolTip = null;
                return;
            }
            string status = $"{pairs} compared · {unavailable} unavailable";
            string detail = "Both waits start at the confirmed count drop. Only the first repeated increase counts. " +
                "Interrupted comparisons are excluded. This does not identify a cause or change the reserve.";
            if (last != null)
            {
                string pick = last.fixed_error_ms == last.prior_error_ms ? "Tie" :
                    last.fixed_error_ms < last.prior_error_ms ? "2s closer" : "Prior closer";
                if (!stopped && notedTiming != last.seen)
                {
                    notedTiming = last.seen;
                    Note($"Rise after {last.observed_ms} ms · {pick}");
                }
                status = $"Last rise {last.observed_ms} ms · 2s error {last.fixed_error_ms} ms · Prior error {last.prior_error_ms} ms · {pick} · {status}";
                detail += $"\nFixed wait {last.fixed_ms} ms. Previous wait {last.prior_ms} ms. Observed {last.observed_ms} ms.";
            }
            if (pending != null)
            {
                if (last != null) detail += "\n" + status;
                status = $"Next meter rise · Fixed {pending.fixed_ms} ms / prior {pending.prior_ms} ms · {pairs} compared · {unavailable} unavailable";
            }
            timing.Text = status;
            timing.ToolTip = detail;
            timing.Visibility = Visibility.Visible;
        }

        void ShowForecast(VisionFrameInfo frame, WindowTextReader.Field field)
        {
            if (field == null || !frame.IsFresh(500)) { ClearForecast(); return; }
            var context = field.context;
            if (context?.Visible(reader.Result.labels, shown) == false ||
                context?.planning_ms is int cutoff && frame.AgeMilliseconds >= cutoff)
            {
                ClearForecast();
                return;
            }
            var p = field.estimates;
            if (reader.Result.Timings.pending == null || (context?.change ?? context?.reserve?.change)?.timing != null)
                ShowTiming(reader.Result);
            string phase = SceneLabel(context, frame);
            string counts = "";
            if (context?.quantities.Length > 0)
            {
                counts = "Repeated counts " + string.Join("  ", context.quantities.Take(6)
                    .Select(n => reader.Result.labels[n-1].text));
                if (context.quantities.Length > 6) counts += " …";
                counts += " · Partial";
            }
            else if (context?.pitch_tenths > 0) counts = "Bar visible · Counts uncertain";
            var review = context?.reserve;
            var recent = context?.change ?? review?.change;
            if (recent is { } drop && drop.age_ms + frame.AgeMilliseconds < (review == null ? 5000 : 10000))
                counts = $"Bar change  x{drop.before} → {reader.Result.labels[drop.label-1].text}   ·   {counts}";
            if (context?.battle_ms is int ms && ms > frame.AgeMilliseconds)
                counts = $"{Math.Floor((ms - frame.AgeMilliseconds) / 1000.0):0}s local budget" +
                    (counts.Length == 0 ? "" : "   ·   " + counts);
            routeMap.Show(p?.capacity?.Map ?? p?.diagram ?? field.PartialMap);
            if (p == null) forecast.ToolTip = null;
            string CompareTo(int baseline, int estimate)
            {
                double percent = Math.Round(100.0 * (estimate - baseline) / baseline);
                return percent == 0 ? "similar" : $"{Math.Abs(percent):0}% {(percent < 0 ? "less" : "more")}";
            }
            if (p != null)
            {
                var recovery = p.recovery;
                var shares = recovery?.shares ?? p.shares;
                var work = recovery?.work ?? p.selected;
                bool revised = recovery != null && recovery.covered > recovery.initial;
                string split = string.Join(" / ", shares.Take(3).Where(n => n > 0).Select((n, i) =>
                    p.bearings == null ? $"{n}%" : $"{Bearings[p.bearings[i]]} {n}%"));
                string limit = p.limited ? " · Partial search" : "";
                string pick = p.recheck != null ? p.RevisionLabel :
                    revised ? "Revised plan" : p.retained ? "Kept after recheck" : "Proposed split";
                string reserve = revised && p.shares[3] != shares[3] ? $"{p.shares[3]}% → {shares[3]}%" : $"{shares[3]}%";
                string detail = $"Delayed vs beam search · {CompareTo(p.beam[1], work[1])} · Frame {frame.Sequence}";
                string summary = detail + " · No score prediction";
                if (recovery != null)
                {
                    string coverage = revised ? $"{recovery.initial} → {recovery.covered}" : $"{recovery.covered}";
                    summary = $"One group stalled · {coverage} of {recovery.features} patches · {recovery.held} if held back";
                    string[] options = recovery.fallback.Take(shares.Take(3).Count(x => x > 0))
                        .Select((target, i) => $"If group {i + 1} stalls, " +
                            (target == 0 ? "hold the reserve." : $"send the reserve via group {target}'s entry.")).ToArray();
                    detail += $"\n{recovery.compared} plans under the same time limit. Worst estimated coverage.\n" +
                        string.Join("\n", options);
                }
                if (p.midpoint is int[] mid)
                    detail += $"\nHalfway through the one-group work budget · {mid[2]}/{mid[0]} patches vs {mid[1]}/{mid[0]} alone, {mid[3]} in the slowest case.";
                if (p.recheck != null)
                {
                    detail += $"\nPercentage plan · {p.RevisionLabel}";
                    if (p.DelayComparison.Length != 0) detail += "\n" + p.DelayComparison;
                }
                if (p.frozen != null) detail += "\n" + LaterWork(p);
                if (p.capacity is { } stock)
                {
                    string groups = string.Join(" / ", stock.groups.TakeWhile(x => x > 0)
                        .Select((n, i) => $"{Bearings[stock.bearings[i]]} {n}"));
                    detail += $"\nPercentage plan: {split} · Reserve {reserve}.\n" +
                        $"One stack, same reserve in {stock.compared} feasible alternatives. " +
                        (stock.original == null ? "The percentage split cannot fill each group." :
                            $"Delayed work vs rounded split: {CompareTo(stock.original[1], stock.selected[1])}.") +
                        "\nOther counters are excluded. Unit roles are unknown.";
                    split = groups;
                    reserve = stock.held.ToString();
                    pick = $"If x{stock.count} alone";
                    work = stock.selected;
                    summary = $"{stock.compared} whole-count plan{(stock.compared == 1 ? "" : "s")} · Other stacks excluded";
                }
                var alone = p.capacity?.single ?? p.single;
                forecast.ToolTip = detail + "\nOuter dashes · edge     Small circles · patches     Large rings · proposed sectors" +
                    "\nEstimates only. No damage prediction or game input.";
                forecast.Text = $"{pick}  {split}   ·   Reserve {reserve}   ·   {p.reviewed} routes{limit}\n" +
                    $"Estimated work vs one group · Typical {CompareTo(alone[0], work[0])} · Delayed {CompareTo(alone[1], work[1])}\n" +
                    summary;
            }
            else if (context?.meter != null)
            {
                ShowMeter(context.meter, frame);
                if (recent is { follow: { } check } note &&
                    note.age_ms + frame.AgeMilliseconds < (review == null ? 5000 : 10000) &&
                    context.battle_ms > frame.AgeMilliseconds)
                {
                    int left = int.Parse(reader.Result.labels[note.label-1].text.Substring(1), CultureInfo.InvariantCulture);
                    // A revised plan must not erase the first independent read.
                    // Keep the numeric observation only in this window's timeline.
                    if (notedFollow != check.next)
                    {
                        notedFollow = check.next;
                        string source = note.opening == null ? "Count" : note.opening.prior.HasValue ? "Same counter" : "Opening";
                        string budget = check.previous_offer is { } priorOffer ? $" · Prior limit {priorOffer.limit}" : "";
                        Note($"{source} {note.before} → {left} · Next {check.at_change}% → {check.after}%{budget}");
                    }
                    int probe = review?.CurrentLimit ?? check.interim_probe ?? check.probe;
                    int spent = note.before - left;
                    string action = check.advice switch
                    {
                        "done" => "Stop planning · HUD at 100%",
                        "review" when probe > 0 => $"Test up to {probe} · Keep {left - probe}",
                        "review" when check.previous_offer is { } past && spent >= past.limit =>
                            $"Keep {left} · No allowance left",
                        "review" when check.previous_offer?.first_gain_ms > note.age_ms =>
                            $"Wait · Prior gain at {check.previous_offer.first_gain_ms / 1000.0:0.0}s",
                        "wait" when review == null => $"Wait · Keep {left} available",
                        _ => $"Keep {left} in reserve"
                    };
                    string headline = $"Next view {check.at_change}% → {check.after}%";
                    if (review != null)
                        headline = CheckReserve(review, ref action);
                    else if (check.goal.HasValue)
                    {
                        if (check.interim_probe.HasValue && check.previous_offer == null)
                            headline += $" · Now {context.meter.Percent}%";
                        headline += $" · 5s goal {check.goal}%";
                    }
                    if (note.opening != null)
                        headline = (note.opening.prior.HasValue ? "Same counter · " : "Opening · ") + headline;
                    forecast.Text = $"{headline}   ·   {action} (estimate)\n" + forecast.Text;
                    string basis = note.opening is { prior: null } start
                        ? $"Opening read · No earlier HUD value. Keep up to {start.held} from the preview reserve. First battle reading {check.at_change}%"
                        : $"HUD before change {check.before}%, at change {check.at_change}%";
                    if (note.opening is { prior: not null } origin)
                        basis = $"Same counter · Keep {Math.Min(left, origin.held)} from the opening reserve. " + basis;
                    forecast.ToolTip += $"\n{basis}, next confirmed view {check.after}% after {check.elapsed_ms} ms." +
                        "\nAfter two flat seconds, consider at most half the balance, capped at the last drop. A new gain keeps the reserve. No input sent.";
                    if (check.goal.HasValue)
                        forecast.ToolTip += $"\nPace needed for 100% in the local budget gives a five-second goal of {check.goal}%." +
                            (check.expected is int expected ? $" The prior trend projected {expected}%." : " No completed prior trend.");
                    if (check.previous_offer is { } offer)
                    {
                        forecast.ToolTip += $"\nLast limit {offer.limit} · Count down {spent} · At most {Math.Max(0, offer.limit - spent)} left from that proposal.";
                        if (offer.first_gain_ms is int delay)
                            forecast.ToolTip += $" The last meter rose after {delay} ms.";
                        forecast.ToolTip += "\nWait for the later of two seconds or that first rise time, up to the new five-second check. The count alone does not confirm an action.";
                    }
                    else if (check.interim_probe.HasValue)
                        forecast.ToolTip += $"\nEarly limit {probe} of {check.probe} after progress. Waiting for the five-second reading.";
                    if (review != null)
                        forecast.ToolTip += $"\nChecked at {review.elapsed_ms} ms. Only a shortfall can justify another proposal." + ReserveDetail(review) +
                            "\nA change in the reading does not identify which group caused it.";
                }
                if (context.battle_ms is int remaining && context.meter.window is { } next &&
                    next.ahead_ms > frame.AgeMilliseconds && next.ahead_ms <= remaining)
                {
                    int now = context.meter.Percent;
                    int target = now + (int)Math.Ceiling((100 - now) * (next.ahead_ms / (double)remaining));
                    forecast.Text += $" · Even pace {target}%";
                    forecast.ToolTip += "\nEven pace is the reading needed at the next check to reach 100% at a steady rate before the local budget ends.";
                }
                phase = "";
            }
            else if (phase.Length != 0 && context.phase != "preparation")
            {
                forecast.Text = phase;
                phase = "";
            }
            else forecast.Text = field.state switch
            {
                "size" => "Routes need a 16:9 view at least 480 pixels wide.",
                "late" => "Waiting for a fresh field.",
                "no_boundary" when context == null && ArmyVisible() => "Army screen · Waiting for a field. Scouting does not press Attack.",
                "no_boundary" => "No clear field edge in this view.",
                "changed" => "Field changed. Checking the new view.",
                "partial" => "Waiting for a clear edge, visible controls and stable features.",
                "budget" => "Comparison incomplete. Waiting for the next view.",
                _ => "Checking the field across three frames…"
            };
            if (field.outline != null) forecast.Text = "Edge only   ·   " + forecast.Text;
            string status = string.Join("   ·   ", new[] { phase, counts }.Where(s => s.Length > 0));
            if (status.Length > 0)
            {
                forecast.Text = status + "\n" + forecast.Text;
                forecast.ToolTip = $"{forecast.ToolTip}\nRepeated counts are visible xN labels in measured slots. " +
                    "They do not identify troop types or the full roster. Time is a local estimate. " +
                    "A bar change needs another stable counter. It does not prove a deployment or explain damage.";
            }
            if (p != null)
                forecast.ToolTip += "\nDecision source · Local Rust search. No prior result or learned policy applied.";
            forecast.Visibility = Visibility.Visible;
        }

        void StopReading(bool reset)
        {
            if (reader != null) ShowTiming(reset ? reader.Result : null, stopped: true);
            notedTiming = 0;
            reader?.Dispose();
            reader = null;
            notedFollow = notedReserve = notedResponse = notedWithdrawal = 0;
            ClearBoxes();
            if (reset)
            {
                readerFailed = false;
                read.IsChecked = light.IsChecked = false;
                light.Visibility = Visibility.Collapsed;
            }
            textStatus.Visibility = read.IsChecked == true ? Visibility.Visible : Visibility.Collapsed;
            textStatus.Text = readerFailed ? "Turn Read text off and on to retry." : "Waiting for a fresh frame.";
        }

        void ExpireText()
        {
            if (reader?.HasTimedOut == true)
            {
                ReadingUnavailable("Text recognition timed out.");
                return;
            }
            if (displayed != null && reader?.HasCompletion == true &&
                session.IsCurrentFrame(displayed, FreshMs))
            {
                if (reader.CompletedPixels(displayed) is byte[] copy)
                    ReadText(displayed, copy);
                else if (!session.WithLatest(displayed.Sequence - 1, (current, pixels) =>
                    {
                        // Recognition finished after another frame was shown.
                        if (current == displayed && session.IsCurrentFrame(current, FreshMs))
                            ReadText(current, pixels);
                    }))
                    session.WithIdlePresentedFrame(displayed, FreshMs,
                        (current, pixels) => ReadText(current, pixels, completionOnly: true));
            }
            if (drawn == null) return;
            var context = reader?.Result?.field?.context;
            double age = drawn.AgeMilliseconds;
            if (!drawn.IsFresh(500) || context?.planning_ms is int cutoff && age >= cutoff ||
                context?.battle_ms is int remaining && age >= remaining ||
                context?.change is { } drop && age + drop.age_ms >= 5000 ||
                context?.reserve is { } check && age + check.change.age_ms >= 10000) ClearForecast();
            if (reader == null || displayed == null || !drawn.IsFresh(FreshMs) || !session.CanPresent(drawn) || displayed.Generation != drawn.Generation)
            {
                ClearBoxes();
                textStatus.Text = "Reading expired. Waiting for fresh text.";
            }
        }

        void ReadingUnavailable(string message)
        {
            StopReading(false);
            readerFailed = true;
            textStatus.Text = message;
        }

        void ReadText(VisionFrameInfo data, byte[] buffer) => ReadText(data, buffer, completionOnly: false);

        void ReadText(VisionFrameInfo data, byte[] buffer, bool completionOnly)
        {
            if (read.IsChecked != true || readerFailed) return;
            try
            {
                bool small = counters.IsChecked == true;
                if (completionOnly)
                {
                    if (reader?.CompleteOnIdleFrame(data) != true) return;
                }
                else
                {
                    reader ??= new WindowTextReader(studio.projectRoot, id, light.IsChecked == true, small, compare.IsChecked == true)
                    {
                        ReadingReady = preview.Schedule
                    };
                    bool confirming = reviewed != null && (reviewed.Submitted == 0 || pendingModel != null || choice >= 0);
                    reader.Update(data, buffer, confirming);
                }
                if (reader.Failed) { ReadingUnavailable(reader.Status); return; }
                var support = reader.Evidence;
                if (support == null || !support.IsFresh(FreshMs) || !session.CanPresent(support))
                {
                    ClearBoxes();
                    textStatus.Text = support == null ? reader.Status : "Waiting for fresh text.";
                    return;
                }
                var words = reader.Result.labels;
                var matching = words.Where(w => reader.Unchanged(w, data, buffer)).ToList();
                if (!support.IsFresh(FreshMs) || !session.CanPresent(support)) { ClearBoxes(); return; }
                var field = reader.Result.field;
                bool freshField = (field?.estimates == null && field?.outline == null && field?.context?.pitch_tenths is null or 0 ||
                    reader.SameField(data, buffer)) && field?.context?.Visible(words, matching) != false;
                ObserveFieldPresentation(support, data, buffer);
                if (drawn == support && matching.SequenceEqual(shown))
                {
                    // A change elsewhere in the frame can invalidate the
                    // semantic highlight without changing any old OCR box.
                    if (reviewed != null) ShowFocus();
                    if (!freshField || !support.IsFresh(500)) ClearForecast();
                    return;
                }
                ClearBoxes(replacing: true);
                drawn = support;
                shown.AddRange(matching);
                boxes.Width = data.Width;
                boxes.Height = data.Height;
                foreach (var w in shown)
                {
                    var outline = new Border
                    {
                        Width = w.right - w.left, Height = w.bottom - w.top,
                        BorderThickness = new Thickness(2), CornerRadius = new CornerRadius(2)
                    };
                    outline.SetResourceReference(Border.BorderBrushProperty, "Accent2");
                    Canvas.SetLeft(outline, w.left);
                    Canvas.SetTop(outline, w.top);
                    boxes.Children.Add(outline);
                }
                string kind = small
                    ? $"Experimental · {shown.Count} possible counters · Prompts off"
                    : words.Length == 0 ? "No words detected" :
                        shown.Count == 0 ? "Region changed" : $"{shown.Count} possible words";
                string clipped = reader.Result.clipped || reader.Result.rejected > 0 ? " · Partial" : "";
                textStatus.Text = $"{reader.Status} · Frame {support.Sequence} · {kind}{clipped}";
                ShowLayout();
                if (freshField) ShowForecast(support, reader.Result.field);
                labels.Text = string.Join("   ", shown.Select(w => w.text));
                labels.Visibility = shown.Count == 0 ? Visibility.Collapsed : Visibility.Visible;
            }
            catch (Exception ex) when (ex is Win32Exception || ex is IOException ||
                ex is InvalidOperationException || ex is UnauthorizedAccessException || ex is ArgumentException)
            {
                ReadingUnavailable("Text recognition unavailable. Check the installed runtime.");
            }
        }
    }
}
