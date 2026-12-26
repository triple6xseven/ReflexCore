using ReflexCore.Vision;
using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Media;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    const int OraclePage = 13;
    readonly Grid oracleHost = new() { Visibility = Visibility.Collapsed };
    OracleView oracle;

    void ShowOracle(bool show)
    {
        if (show) oracle ??= new OracleView(this);
        else oracle?.Stop();
        oracleHost.Visibility = show ? Visibility.Visible : Visibility.Collapsed;
    }

    sealed partial class OracleView
    {
        const int Fps = 8, WidthLimit = 960;
        const double FreshMs = 650;
        const string Select = "Choose a visible window, then start observation.";
        readonly StudioWindow studio;
        readonly ComboBox windows = new() { MinWidth = 160, MaxDropDownHeight = 310 };
        readonly Button start, stop, refresh;
        readonly Image picture = new() { Stretch = Stretch.Uniform };
        readonly TextBlock prompt = Detail(Select, 15);
        readonly TextBlock state = Heading("Ready", 15);
        readonly TextBlock frame = Detail("No frame", 12);
        readonly TextBlock geometry = Detail("No source", 12);
        readonly TextBlock resources = Detail("Capture off", 12);
        readonly TextBlock timeline = Detail("", 12);
        readonly Queue<string> events = new();
        readonly Stopwatch clock = new();
        Guid id;
        DateTime started;
        long lastSample;
        double lastCpu;
        VisionPreview preview;
        VisionFrameSession session => preview?.Session;
        VisionFrameInfo displayed => preview?.Frame;
        VisionWindowSource scanSource;

        internal OracleView(StudioWindow studio)
        {
            this.studio = studio;
            var panel = new DockPanel { Margin = new Thickness(14, 8, 14, 14) };
            var header = new StackPanel { Margin = new Thickness(14, 10, 14, 10) };
            var bar = new DockPanel();
            var badge = Label("LOCAL WINDOW", 11, "Accent2");
            DockPanel.SetDock(badge, Dock.Right);
            bar.Children.Add(badge);
            bar.Children.Add(Heading("Observe a window", 17));
            header.Children.Add(bar);
            Space(header, Detail("Observation sends no input. To let Codex press selected buttons, use Share buttons separately.", 12), 4);
            var pick = new DockPanel();
            refresh = studio.LivingButton("Refresh windows", Refresh);
            DockPanel.SetDock(refresh, Dock.Right);
            refresh.Margin = new Thickness(8, 0, 0, 0);
            pick.Children.Add(refresh);
            AutomationProperties.SetName(windows, "Window to observe");
            AutomationProperties.SetAutomationId(frame, "Observation frame");
            AutomationProperties.SetAutomationId(geometry, "Observation geometry");
            AutomationProperties.SetAutomationId(resources, "Observation resources");
            AutomationProperties.SetAutomationId(state, "Observation status");
            windows.ToolTip = "Application, client size, process ID and window handle";
            AutomationProperties.SetAutomationId(timeline, "Observation timeline");
            windows.SelectionChanged += (_, _) =>
            {
                CloseFrameSharing();
                CloseTrialReview();
                events.Clear();
                timeline.Text = "";
                ShowTiming(null);
                UpdateButtons();
            };
            pick.Children.Add(windows);
            Space(header, pick, 9);
            var controls = new WrapPanel();
            start = studio.LivingButton("Start observation", () => Start(manual: true), true);
            stop = studio.LivingButton("Stop observation", Stop);
            stop.Margin = new Thickness(8, 0, 12, 0);
            state.SetResourceReference(TextBlock.ForegroundProperty, "Accent2");
            state.TextWrapping = TextWrapping.Wrap;
            controls.Children.Add(start);
            controls.Children.Add(stop);
            trialButton = studio.LivingButton("Test this field", StartTrial);
            trialButton.ToolTip = "Check six views and stop. Auto-adjust uses one repeated count. What if uses your chosen number. No input or saved recording.";
            trialButton.Margin = new Thickness(0, 0, 10, 0);
            controls.Children.Add(trialButton);
            AddTextControls(controls);
            AddSharedButtons(controls);
            controls.Children.Add(state);
            Space(header, controls, 8);
            var top = studio.LivingCard(header);
            DockPanel.SetDock(top, Dock.Top);
            panel.Children.Add(top);

            var stats = new StackPanel { Margin = new Thickness(14, 8, 14, 10) };
            stats.Children.Add(frame);
            Space(stats, geometry, 3);
            Space(stats, resources, 3);
            AddReading(stats);
            Space(stats, timeline, 6);
            var bottom = studio.LivingCard(stats);
            DockPanel.SetDock(bottom, Dock.Bottom);
            panel.Children.Add(bottom);
            var surface = new Grid { ClipToBounds = true };
            AutomationProperties.SetName(picture, "Selected window preview");
            prompt.Margin = new Thickness(18);
            prompt.HorizontalAlignment = HorizontalAlignment.Center;
            prompt.TextAlignment = TextAlignment.Center;
            surface.Children.Add(picture);
            surface.Children.Add(overlay);
            surface.Children.Add(prompt);
            surface.Children.Add(trialReview);
            AddFrameCard(surface);
            var viewport = studio.LivingCard(WithInspector(surface));
            viewport.Margin = new Thickness(0, 9, 0, 9);
            panel.Children.Add(viewport);
            studio.oracleHost.Children.Add(panel);
            Refresh();
        }

        void Refresh()
        {
            if (session != null) return;
            CloseTrialReview();
            windows.ItemsSource = ObservationWindows.Choices();
            windows.SelectedIndex = -1;
            prompt.Text = windows.Items.Count == 0 ? "Restore a window and choose Refresh windows." : Select;
            state.Text = "Ready";
            UpdateButtons();
        }

        void EnableRouteReading()
        {
            inspect.IsChecked = counters.IsChecked = false;
            // WPF raises Checked synchronously. Until Read text is on,
            // ToggleReading clears Compare routes on every checkbox change.
            read.IsChecked = true;
            light.IsChecked = true;
            compare.IsChecked = true;
        }

        internal void Scout(VisionWindowSource expected, DateTime? singleScan, bool trial = false)
        {
            if (studio.active != OraclePage || session != null || expected == null) return;
            Refresh();
            var matches = windows.Items.OfType<VisionWindowSource>().Where(expected.SameWindow).Take(2).ToArray();
            if (matches.Length != 1 || !ControlWindow.Current(matches[0]))
            {
                prompt.Text = "The selected window changed. Return to Strategy Games and refresh windows.";
                return;
            }
            windows.SelectedItem = matches[0];
            if (trial && !singleScan.HasValue) { StartTrial(); return; }
            EnableRouteReading();
            if (singleScan.HasValue && GlobalStop(singleScan.Value))
            {
                Clear("Scan cancelled by global stop.");
                return;
            }
            Start();
            if (singleScan.HasValue && session != null)
            {
                scanSource = expected;
                started = singleScan.Value;
                read.IsEnabled = inspect.IsEnabled = compare.IsEnabled = light.IsEnabled = false;
                state.Text = "Scout · One reading";
            }
        }

        void UpdateButtons()
        {
            windows.IsEnabled = refresh.IsEnabled = session == null && !sharing && provider == null;
            start.IsEnabled = windows.IsEnabled && windows.SelectedItem is VisionWindowSource;
            share.IsEnabled = sharing || start.IsEnabled || ManualFrame;
            string action = sharing ? "Disconnect Codex" : manualPreview ? "Share frame info…" : "Share buttons…";
            string help = sharing ? "Revoke access to the selected Windows buttons."
                : manualPreview ? "Share only frame size, number and age once with a Codex connection."
                : "Choose individual Windows buttons for one local Codex client. Observation stays separate.";
            share.Content = action;
            share.ToolTip = help;
            AutomationProperties.SetName(share, action);
            AutomationProperties.SetHelpText(share, help);
            stop.IsEnabled = session != null;
            trialButton.IsEnabled = start.IsEnabled;
        }

        void Note(string message)
        {
            if (events.Count == 3) events.Dequeue();
            events.Enqueue($"{DateTime.Now:HH:mm:ss}  {message}");
            timeline.Text = string.Join("    ·    ", events);
        }

        void Start(bool manual = false)
        {
            if (studio.active != OraclePage || sharing || provider != null || session != null || windows.SelectedItem is not VisionWindowSource source) return;
            if (!ObservationWindows.Measure(source.Window, source.Pid, out _))
            {
                Refresh();
                prompt.Text = "Window unavailable. Restore it and select it again.";
                return;
            }
            CloseTrialReview();
            started = DateTime.UtcNow;
            id = Guid.NewGuid();
            lastSample = 0;
            lastCpu = 0;
            clock.Restart();
            events.Clear();
            ShowTiming(null);
            Note("Start requested");
            state.Text = "Starting";
            Clear("Waiting for the first fresh frame.");
            studio.logs.Record(OperationalEvent.VisionStarting, id);
            try
            {
                preview = new VisionPreview(studio.projectRoot, source, Fps, WidthLimit, FreshMs,
                    studio.Dispatcher, Present, ReadText, studio.CaptureLight);
                manualPreview = manual;
                FitForecast();
                UpdateButtons();
            }
            catch (Exception ex) when (ex is IOException || ex is InvalidOperationException ||
                ex is Win32Exception || ex is UnauthorizedAccessException || ex is ArgumentException)
            {
                Finish("Capture unavailable. Check the installed ReflexVision helper and selected window.",
                    OperationalEvent.VisionLaunchFailed);
            }
        }

        internal void Stop()
        {
            CloseFrameSharing();
            if (sharing) studio.EndControl();
            provider?.Cancel();
            if (session != null) Finish("Observation stopped.", OperationalEvent.VisionStopped);
            CloseTrialReview();
        }

        void Finish(string reason, OperationalEvent result)
        {
            CloseFrameSharing();
            manualPreview = false;
            // Stopped already appears in the status. Keep all three readings
            // available for review without holding an image or a live offer.
            bool keepDecisions = result == OperationalEvent.VisionStopped && notedResponse != 0;
            if (scanSource != null || trial != null)
            {
                trial = null;
                scanSource = null;
                read.IsEnabled = inspect.IsEnabled = compare.IsEnabled = light.IsEnabled = true;
            }
            StopReading(true);
            preview?.Dispose();
            preview = null;
            if (result == OperationalEvent.VisionSourceLost) windows.SelectedIndex = -1;
            clock.Stop();
            Clear(reason);
            resources.Text = "Capture off";
            state.Text = result is OperationalEvent.VisionStopped or OperationalEvent.VisionGlobalStop ? "Stopped" : "Unavailable";
            if (!keepDecisions) Note(state.Text);
            FitForecast();
            studio.logs.Record(result, id, clock.ElapsedMilliseconds);
            UpdateButtons();
        }

        void Clear(string message, bool allowIdle = false)
        {
            CloseFrameSharing();
            if (manualPreview) share.IsEnabled = false;
            trial?.Reset();
            StopReading(false);
            picture.Source = null;
            preview?.Clear(allowIdle);
            frame.Text = "No fresh frame";
            geometry.Text = "No current geometry";
            prompt.Text = message;
            prompt.Visibility = Visibility.Visible;
        }

        void Present() => preview?.Refresh(started, UpdateFrame, Finish);

        bool GlobalStop(DateTime since) => VisionPreview.GlobalStop(studio.projectRoot, since);

        // A manual Scan only may fall back to a single observation. No pixels,
        // labels, score, input ticket or plan cross back to Strategy Games.
        void EndScan(string scene, int plans = 0, int quantities = 0)
        {
            var expected = scanSource;
            if (GlobalStop(started))
            {
                Finish("Scan cancelled by global stop.", OperationalEvent.VisionGlobalStop);
                return;
            }
            Finish($"Scout snapshot · {scene} · No input sent.", OperationalEvent.VisionStopped);
            studio.gameX?.ShowScan(expected, scene, plans, quantities);
        }

        void ReadScene()
        {
            if (readerFailed) { EndScan("Text reader unavailable"); return; }
            var reading = reader?.Result;
            var field = reading?.field;
            if (field == null || drawn == null || drawn != reader.Evidence || !drawn.IsFresh(500) ||
                forecast.Visibility != Visibility.Visible || !session.IsCurrentFrame(displayed, FreshMs)) return;
            var scene = field.context?.phase switch
            {
                "army" => "Army screen",
                "searching" => "Looking for a field",
                "battle" => "Battle in progress",
                "preparation" => "Preparation",
                "result" => "Result screen",
                "replay" => "Replay",
                "prompt" => "Prompt visible",
                _ when field.estimates != null => "Field observed",
                _ => null
            };
            if (scene == null || field.context == null || !field.context.Visible(reading.labels, shown)) return;
            if (field.context.phase != "prompt" &&
                field.context.words.Any(i => reading.spatial.anchors[i-1].seen < 2)) return;
            EndScan(scene, field.estimates?.reviewed ?? 0, field.context.quantities.Length);
        }

        void UpdateFrame()
        {
            var now = clock.ElapsedMilliseconds;
            if (trial != null && (now >= 20000 || readerFailed))
            {
                Finish(readerFailed ? "Text reader unavailable. Check the Windows OCR language pack." :
                    $"No continuous field in 20 seconds. {trial.Hint}", OperationalEvent.VisionStopped);
                return;
            }
            if (scanSource != null && now >= 6000) { EndScan("No stable scene in six seconds"); return; }
            if (now - lastSample >= 1000)
            {
                if (session.TryReadUsage(out double cpu, out long bytes))
                {
                    double share = (cpu - lastCpu) * 100 / ((now - lastSample) * Environment.ProcessorCount);
                    resources.Text = $"Capture helper  ·  {share:0.0}% CPU  ·  {bytes / 1048576d:0.0} MiB RAM  ·  {Fps} fps limit  ·  {ModelState}";
                    lastSample = now;
                    lastCpu = cpu;
                }
                else resources.Text = "Capture resources unavailable  ·  " + ModelState;
            }
            if (preview.Sequence == 0 && now > 10000)
            {
                Finish("No fresh frame in 10 seconds. Restore the source window and try again.", OperationalEvent.VisionUnresponsive);
                return;
            }
            var source = (VisionWindowSource)windows.SelectedItem;
            if (!ObservationWindows.Measure(source.Window, source.Pid, out var size))
            {
                Clear("Waiting for the selected window to be visible.");
                state.Text = "Paused";
                return;
            }
            var previous = displayed;
            bool first = preview.Sequence == 0;
            if (!preview.Present(size.Width, size.Height))
            {
                if (previous != null) Note("Frame expired");
                Clear(session.State == VisionCaptureState.Live ? "Waiting for a fresh frame." : session.Status, true);
                state.Text = "Waiting";
                return;
            }
            if (first) studio.logs.Record(OperationalEvent.VisionFirstFrame, id, clock.ElapsedMilliseconds);
            if (previous?.Generation != displayed.Generation)
            {
                CloseFrameSharing();
                picture.Source = preview.Image;
                if (manualPreview) share.IsEnabled = ManualFrame;
                prompt.Visibility = Visibility.Collapsed;
                Note($"Live G{displayed.Generation}");
            }
            ExpireText();
            state.Text = scanSource == null ? "Live" : "Scout · One reading";
            frame.Text = $"Frame {displayed.Sequence}  ·  Generation {displayed.Generation}  ·  Age {displayed.AgeMilliseconds:0} ms";
            geometry.Text = $"Client {size} at {size.Dpi} DPI  →  {displayed.Width} × {displayed.Height} px  ·  {100d * displayed.Width / size.Width:0.#}% scale";
            if (scanSource != null) ReadScene();
            else if (trial != null) TrialFrame();
        }
    }
}
