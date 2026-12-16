using ReflexCore.Vision;
using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.IO;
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
        readonly Canvas boxes = new() { ClipToBounds = true };
        readonly Viewbox overlay = new() { IsHitTestVisible = false, Stretch = Stretch.Uniform };
        readonly TextBlock labels = Detail("", 12);
        readonly TextBlock textStatus = Detail("", 12);
        readonly TextBlock forecast = Detail("", 13);
        readonly CheckBox compare = new() { Content = "Compare routes", Visibility = Visibility.Collapsed };
        readonly CheckBox read = new() { Content = "Read text" };
        readonly CheckBox light = new() { Content = "Light on dark", Visibility = Visibility.Collapsed };
        readonly CheckBox counters = new() { Content = "Small counters", Visibility = Visibility.Collapsed };
        WindowTextReader reader;
        bool readerFailed;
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
            overlay.Child = boxes;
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
            studio.oracleHost.SizeChanged += (_, _) => FitForecast();
            frame.ToolTipOpening += (_, _) =>
                frame.ToolTip = $"{geometry.Text}\n{resources.Text}\n{timeline.Text}";
        }

        void FitForecast()
        {
            // In a short window give the projection the three diagnostic
            // lines. The current frame still exposes them on hover.
            bool compact = compare.IsChecked == true && studio.oracleHost.ActualHeight < 680;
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
            forecast.ToolTip = null;
            forecast.Text = "";
            forecast.Visibility = Visibility.Collapsed;
        }

        void ShowForecast(VisionFrameInfo frame, WindowTextReader.Field field)
        {
            if (field == null || !frame.IsFresh(500)) { ClearForecast(); return; }
            var p = field.estimates;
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
                string split = string.Join(" / ", shares.Take(3).Where(n => n > 0).Select(n => $"{n}%"));
                string limit = p.limited ? " · Partial search" : "";
                string pick = revised ? "Revised plan" : p.retained ? "Kept after recheck" : "Proposed split";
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
                forecast.ToolTip = detail + "\nVisual features only. No damage prediction or game input.";
                forecast.Text = $"{pick}  {split}   ·   Reserve {reserve}   ·   {p.reviewed} plans{limit}\n" +
                    $"Estimated work vs one group · Typical {CompareTo(p.single[0], work[0])} · Delayed {CompareTo(p.single[1], work[1])}\n" +
                    summary;
            }
            else forecast.Text = field.state switch
            {
                "size" => "Routes need a 16:9 view at least 480 pixels wide.",
                "late" => "Waiting for a fresh field.",
                "no_boundary" => "No clear field edge in this view.",
                "changed" => "Field changed. Checking the new view.",
                "partial" => "Waiting for a clear edge, visible controls and stable features.",
                "budget" => "Comparison incomplete. Waiting for the next view.",
                _ => "Checking the field across three frames…"
            };
            forecast.Visibility = Visibility.Visible;
        }

        void StopReading(bool reset)
        {
            reader?.Dispose();
            reader = null;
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
            if (displayed != null && reader?.HasCompletion == true &&
                session.IsCurrentFrame(displayed, FreshMs))
            {
                if (reader.CompletedPixels(displayed) is byte[] copy)
                    ReadText(displayed, copy);
                else
                    // Capture advanced during recognition. Check the original
                    // regions against the actual frame now on display.
                    session.WithLatest(displayed.Sequence - 1, (current, pixels) =>
                    {
                        if (current == displayed && session.IsCurrentFrame(current, FreshMs))
                            ReadText(current, pixels);
                    });
            }
            if (drawn == null) return;
            if (!drawn.IsFresh(500)) ClearForecast();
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

        void ReadText(VisionFrameInfo data, byte[] buffer)
        {
            if (read.IsChecked != true || readerFailed) return;
            try
            {
                bool small = counters.IsChecked == true;
                reader ??= new WindowTextReader(studio.projectRoot, id, light.IsChecked == true, small, compare.IsChecked == true)
                {
                    ReadingReady = delivery.Schedule
                };
                bool confirming = reviewed != null && (reviewed.Submitted == 0 || pendingModel != null || choice >= 0);
                reader.Update(data, buffer, confirming);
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
                if (drawn == support && matching.SequenceEqual(shown))
                {
                    if (!support.IsFresh(500)) ClearForecast();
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
                ShowForecast(support, reader.Result.field);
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
