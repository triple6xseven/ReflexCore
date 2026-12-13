using ReflexCore.Vision;
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using Rectangle = System.Windows.Shapes.Rectangle;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Media.Imaging;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    enum DevVisionPresentation { Unavailable, Conflicting, Presented }

    Func<int, long, bool> BuildPlayVision(StackPanel pane, Cs16DevWindowLayout devLayout,
        out Action stopDevVision, out Func<int, long, DevVisionPresentation> readDevVision)
    {
        const string preferences = "studio-cs16-vision.json";
        const int frameLifetimeMilliseconds = 700;
        var saved = WidgetSettings.Read(Path.Combine(WidgetSettings.Folder, preferences));
        var state = Detail("Select a running GoldSrc window to begin a window-only preview.");
        Space(pane, state, 8);
        var source = new ComboBox
        {
            MinHeight = 32, HorizontalAlignment = HorizontalAlignment.Stretch, DisplayMemberPath = "Label"
        };
        AutomationProperties.SetName(source, "ReflexVision source window");
        Space(pane, source, 8);

        var caps = new[] { 5, 15, 30, 60 };
        var cap = Choice(pane, "Preview FPS limit", new[] { "Low · 5 FPS", "Balanced · 15 FPS", "Stream · 30 FPS", "60 FPS ceiling" });
        var requested = (int)WidgetSettings.Number(saved, "preview_fps", 15);
        cap.SelectedIndex = Math.Max(0, Array.IndexOf(caps, requested));
        var widths = new[] { 320, 640 };
        var scale = Choice(pane, "Maximum preview width", new[] { "320 pixels", "640 pixels" });
        scale.SelectedIndex = WidgetSettings.Number(saved, "preview_width", 640) == 320 ? 0 : 1;
        var detectRates = new[] { 0, 1, 5, 10 };
        var detectMode = Choice(pane, "Detection: visual person candidates", new[] { "Off", "Low · up to 1 Hz", "Balanced · up to 5 Hz", "Stream · up to 10 Hz" });
        detectMode.SelectedIndex = Math.Max(0, Array.IndexOf(detectRates, (int)WidgetSettings.Number(saved, "detection_hz", 0)));
        var detection = Detail("Detection Off.");
        Space(pane, detection, 6);

        var row = new WrapPanel();
        Space(pane, row, 8);
        Button Add(string caption, Action handler, bool primary = false)
        {
            var button = LivingButton(caption, handler, primary);
            button.Margin = new Thickness(0, 0, 8, 6);
            row.Children.Add(button);
            return button;
        }

        var viewport = new Border { CornerRadius = new CornerRadius(8), ClipToBounds = true, Height = 136 };
        viewport.SetResourceReference(Border.BackgroundProperty, "SurfaceInset");
        var picture = new Image { Stretch = Stretch.Uniform };
        var prompt = Detail("No source captured.");
        prompt.HorizontalAlignment = HorizontalAlignment.Center;
        prompt.VerticalAlignment = VerticalAlignment.Center;
        var surface = new Grid();
        var boxes = new Canvas { IsHitTestVisible = false, ClipToBounds = true };
        surface.Children.Add(picture);
        surface.Children.Add(boxes);
        surface.Children.Add(prompt);
        viewport.Child = surface;
        Space(pane, viewport, 8);

        VisionFrameSession capture = null;
        VisionPersonDetector detector = null;
        VisionPeopleResult people = null;
        VisionWindowSource captureSource = null;
        Window stream = null;
        bool devStream = false;
        TextBlock streamDetection = null;
        Image streamImage = null;
        Canvas streamBoxes = null;
        WriteableBitmap frame = null;
        VisionFrameInfo presented = null;
        Button start = null;
        Button stopPreview = null;
        Button detach = null;
        long sequence = 0, generation = -1;
        DateTime capturedSince = DateTime.MinValue;
        var time = Stopwatch.StartNew();
        var lastUpdate = 0L;
        var delivered = 0;
        var superseded = 0L;
        var detected = 0;
        var lastDetected = 0L;
        var ages = new List<double>(120);
        VisionFrameDispatch delivery = null;
        var nextStopRead = 0L;
        Guid? logCapture = null;
        long logStartedAt = 0;
        bool loggedFirstFrame = false;

        void RecordCapture(OperationalEvent evt)
        {
            if (logCapture.HasValue)
                logs.Record(evt, logCapture, time.ElapsedMilliseconds - logStartedAt);
        }

        void UpdateButtons()
        {
            start.IsEnabled = source.SelectedItem is VisionWindowSource;
            stopPreview.IsEnabled = capture != null;
            detach.IsEnabled = capture != null && stream == null;
        }
        void ShowDetectionStatus(string message)
        {
            detection.Text = message;
            if (streamDetection != null) streamDetection.Text = message;
        }
        void DrawCandidates(Canvas target)
        {
            if (target == null) return;
            target.Children.Clear();
            if (frame == null || people == null || people.Frame.Generation != generation ||
                people.Frame.Width != frame.PixelWidth || people.Frame.Height != frame.PixelHeight) return;
            var ratio = Math.Min(target.ActualWidth / frame.PixelWidth, target.ActualHeight / frame.PixelHeight);
            if (ratio <= 0) return;
            var left = (target.ActualWidth - frame.PixelWidth * ratio) / 2;
            var top = (target.ActualHeight - frame.PixelHeight * ratio) / 2;
            foreach (var item in people.Boxes)
            {
                var outline = new Rectangle { Width = item.Width * ratio, Height = item.Height * ratio,
                    StrokeThickness = 2, Stroke = Brushes.Plum };
                Canvas.SetLeft(outline, left + item.X * ratio);
                Canvas.SetTop(outline, top + item.Y * ratio);
                target.Children.Add(outline);
                var label = new TextBlock { Text = $"Visual person  {item.Score:P0}", Foreground = Brushes.Plum,
                    Background = Brushes.Black, Padding = new Thickness(3, 0, 3, 0), FontSize = 11 };
                label.Measure(new Size(double.PositiveInfinity, double.PositiveInfinity));
                Canvas.SetLeft(label, Math.Max(left, Math.Min(left + item.X * ratio, target.ActualWidth - left - label.DesiredSize.Width)));
                Canvas.SetTop(label, Math.Max(top, top + item.Y * ratio - label.DesiredSize.Height));
                target.Children.Add(label);
            }
        }
        void ClearCandidates()
        {
            people = null;
            boxes.Children.Clear();
            streamBoxes?.Children.Clear();
        }
        void ResetDetector()
        {
            detector?.Dispose();
            detector = null;
            detected = 0;
            lastDetected = 0;
            ClearCandidates();
            int hz = detectRates[detectMode.SelectedIndex];
            ShowDetectionStatus(hz == 0 ? "Detection off." : "Start a preview to run person detection.");
            if (capture == null || hz == 0) return;
            try
            {
                detector = new VisionPersonDetector(projectRoot, hz);
                ShowDetectionStatus(detector.ResultStatus(null, -1));
            }
            catch (Exception ex) when (ex is IOException || ex is UnauthorizedAccessException ||
                ex is InvalidOperationException || ex is System.ComponentModel.Win32Exception)
            { ShowDetectionStatus("Person detection unavailable. " + ex.Message); }
        }
        void Persist(string key, int value)
        {
            try { WidgetSettings.Save(new Dictionary<string, object> { [key] = value }, new[] { key }, preferences); }
            catch (IOException) { state.Text = "The preview setting could not be saved."; }
            catch (UnauthorizedAccessException) { state.Text = "The preview setting could not be saved."; }
        }
        void ClearFrame(string message)
        {
            frame = null;
            presented = null;
            ClearCandidates();
            picture.Source = null;
            if (streamImage != null) streamImage.Source = null;
            prompt.Text = message;
            prompt.Visibility = Visibility.Visible;
        }
        void StopPreview(string message, OperationalEvent reason = OperationalEvent.VisionStopped)
        {
            RecordCapture(reason);
            logCapture = null;
            delivery?.Dispose();
            delivery = null;
            if (capture != null) { capture.Dispose(); capture = null; }
            ResetDetector();
            captureSource = null;
            sequence = 0;
            generation = -1;
            delivered = 0;
            superseded = 0;
            ages.Clear();
            ClearFrame(message);
            viewport.Height = 136;
            state.Text = message;
            stream?.Close();
            UpdateButtons();
        }
        void StartPreview()
        {
            if (source.SelectedItem is not VisionWindowSource selected) return;
            RecordCapture(OperationalEvent.VisionStopped);
            logCapture = Guid.NewGuid();
            logStartedAt = time.ElapsedMilliseconds;
            loggedFirstFrame = false;
            RecordCapture(OperationalEvent.VisionStarting);
            delivery?.Dispose();
            delivery = null;
            capture?.Dispose();
            capture = null;
            sequence = 0;
            generation = -1;
            delivered = 0;
            superseded = 0;
            ages.Clear();
            lastUpdate = time.ElapsedMilliseconds;
            capturedSince = DateTime.UtcNow;
            ClearFrame("Waiting for the first window frame.");
            viewport.Height = 300;
            try
            {
                var fps = caps[cap.SelectedIndex];
                capture = new VisionFrameSession(projectRoot, selected, fps, widths[scale.SelectedIndex]);
                captureSource = selected;
                ResetDetector();
                delivery = new VisionFrameDispatch(capture, Dispatcher, PresentLatest);
                state.Text = "Starting " + capture.Backend + " for " + selected.Label + ".";
            }
            catch (Exception ex) when (ex is IOException || ex is InvalidOperationException ||
                                       ex is UnauthorizedAccessException || ex is System.ComponentModel.Win32Exception)
            { StopPreview("Capture unavailable: " + ex.Message, OperationalEvent.VisionLaunchFailed); }
            UpdateButtons();
        }
        void RefreshSources()
        {
            try
            {
                var selected = source.SelectedItem as VisionWindowSource;
                var sources = VisionFrameSession.Enumerate();
                int index = selected == null ? -1 : Array.FindIndex(sources, item =>
                    item.Pid == selected.Pid && item.Window == selected.Window && item.CreationFileTime == selected.CreationFileTime);
                if (capture != null && !Array.Exists(sources, item => captureSource != null &&
                    item.Pid == captureSource.Pid && item.Window == captureSource.Window &&
                    item.CreationFileTime == captureSource.CreationFileTime))
                    StopPreview("Capture source closed or changed. Select the current window.", OperationalEvent.VisionSourceLost);
                source.ItemsSource = sources;
                source.SelectedIndex = index >= 0 ? index : (sources.Length == 1 ? 0 : -1);
                if (capture == null && sources.Length == 0) state.Text = "Open CS 1.6 and refresh the source list.";
            }
            catch (InvalidOperationException) { state.Text = "Source enumeration is unavailable."; }
            UpdateButtons();
        }
        void ShowStream()
        {
            if (stream != null || capture == null) return;
            streamImage = new Image { Source = frame, Stretch = Stretch.Uniform };
            streamBoxes = new Canvas { IsHitTestVisible = false, ClipToBounds = true };
            streamBoxes.SizeChanged += (_, _) => DrawCandidates(streamBoxes);
            var contents = new Grid();
            contents.Children.Add(streamImage);
            contents.Children.Add(streamBoxes);
            var layout = new DockPanel();
            var controls = new DockPanel { Background = Brushes.Black };
            DockPanel.SetDock(controls, Dock.Bottom);
            var stop = LivingButton("Stop Capture", () => StopPreview("Preview stopped."));
            DockPanel.SetDock(stop, Dock.Right);
            controls.Children.Add(stop);
            streamDetection = Detail(detection.Text);
            streamDetection.Margin = new Thickness(8, 4, 8, 4);
            controls.Children.Add(streamDetection);
            layout.Children.Add(controls);
            layout.Children.Add(contents);
            stream = new Window
            {
                Title = "ReflexVision Stream", Width = 720, Height = 460,
                MinWidth = 320, MinHeight = 240, Background = Brushes.Black, Content = layout,
                WindowStartupLocation = WindowStartupLocation.CenterScreen, ShowActivated = false
            };
            var menu = new ContextMenu();
            var clean = new MenuItem { Header = "Clean stream view", IsCheckable = true };
            clean.Click += (_, _) => controls.Visibility = clean.IsChecked ? Visibility.Collapsed : Visibility.Visible;
            var topmost = new MenuItem { Header = "Always on Top", IsCheckable = true };
            topmost.Click += (_, _) => stream.Topmost = topmost.IsChecked;
            var toggle = new MenuItem { Header = "Toggle person detection" };
            toggle.Click += (_, _) => detectMode.SelectedIndex = detectMode.SelectedIndex == 0 ? 2 : 0;
            var stopCapture = new MenuItem { Header = "Stop Capture" };
            stopCapture.Click += (_, _) => StopPreview("Preview stopped.");
            menu.Items.Add(clean);
            menu.Items.Add(topmost);
            menu.Items.Add(toggle);
            menu.Items.Add(stopCapture);
            stream.ContextMenu = menu;
            stream.Closed += (_, _) =>
            {
                if (devStream) devLayout.Remember();
                devStream = false;
                stream = null;
                streamImage = null;
                streamBoxes = null;
                streamDetection = null;
                if ((!localPlay.IsVisible || WindowState == WindowState.Minimized) && capture != null) StopPreview("Preview stopped.");
                UpdateButtons();
            };
            stream.Show();
            RecordCapture(OperationalEvent.VisionDetached);
            UpdateButtons();
        }

        boxes.SizeChanged += (_, _) => DrawCandidates(boxes);
        void PresentLatest()
        {
            if (capture == null) return;
            OperationalEvent? failure = capture.State switch
            {
                VisionCaptureState.SourceLost => OperationalEvent.VisionSourceLost,
                VisionCaptureState.ProtocolError => OperationalEvent.VisionProtocolError,
                VisionCaptureState.Unsupported => OperationalEvent.VisionUnsupported,
                VisionCaptureState.AccessDenied => OperationalEvent.VisionAccessDenied,
                VisionCaptureState.Unresponsive => OperationalEvent.VisionUnresponsive,
                _ => null
            };
            if (failure.HasValue)
            {
                StopPreview(capture.Status, failure.Value);
                return;
            }
            var now = time.ElapsedMilliseconds;
            if (now >= nextStopRead)
            {
                nextStopRead = now + 250;
                if (File.GetLastWriteTimeUtc(Path.Combine(projectRoot, "data", "bridge", "global-stop.signal")) >= capturedSince)
                {
                    StopPreview("Preview stopped by global stop.", OperationalEvent.VisionGlobalStop);
                    return;
                }
            }
            if (frame != null && capture.Generation != generation) ClearFrame(capture.Status);
            capture.WithLatest(sequence, (data, pixels) =>
            {
                if (!data.IsFresh(frameLifetimeMilliseconds)) return;
                if (frame == null || generation != data.Generation ||
                    frame.PixelWidth != data.Width || frame.PixelHeight != data.Height)
                {
                    frame = new WriteableBitmap(data.Width, data.Height, 96, 96, PixelFormats.Bgra32, null);
                    picture.Source = frame;
                    if (streamImage != null) streamImage.Source = frame;
                }
                frame.WritePixels(new Int32Rect(0, 0, data.Width, data.Height), pixels, data.Stride, 0);
                if (!capture.CanPresent(data) || !data.IsFresh(frameLifetimeMilliseconds))
                {
                    ClearFrame("Waiting for a fresh frame.");
                    return;
                }
                if (!loggedFirstFrame)
                {
                    loggedFirstFrame = true;
                    RecordCapture(OperationalEvent.VisionFirstFrame);
                }
                presented = data;
                if (generation == data.Generation && sequence > 0) superseded += Math.Max(0, data.Sequence - sequence - 1);
                sequence = data.Sequence;
                generation = data.Generation;
                delivered++;
                if (ages.Count < 120) ages.Add(data.AgeMilliseconds);
                prompt.Visibility = Visibility.Collapsed;
                detector?.Submit(data, pixels);
            });
            // A generation change or loss may have occurred during WritePixels.
            if (frame != null && (!capture.CanPresent(presented) || !presented.IsFresh(frameLifetimeMilliseconds)))
                ClearFrame("Waiting for a fresh frame.");
            var current = frame == null ? null : detector?.Latest(generation);
            if (current != people)
            {
                people = current;
                if (current != null && current.Frame.Sequence != lastDetected)
                {
                    detected++;
                    lastDetected = current.Frame.Sequence;
                }
                DrawCandidates(boxes);
                DrawCandidates(streamBoxes);
            }
            if (now - lastUpdate < 1000) return;
            var actual = delivered * 1000.0 / (now - lastUpdate);
            var ageText = "";
            if (ages.Count != 0)
            {
                ages.Sort();
                var median = ages[(ages.Count - 1) / 2];
                var tail = ages[(int)Math.Ceiling(.95 * ages.Count) - 1];
                ageText = $"  ·  Frame age p50 {median:F0} ms, p95 {tail:F0} ms";
            }
            var dimensions = frame == null ? "" : $"  ·  {frame.PixelWidth}×{frame.PixelHeight}";
            var status = frame == null && capture.State == VisionCaptureState.Live ? "Waiting for a fresh frame" : capture.Status;
            state.Text = $"{status}  ·  {capture.Backend}  ·  {actual:F1}/{capture.RequestedFps} FPS  ·  {superseded} frames superseded" + dimensions + ageText;
            if (detector != null)
            {
                var rate = detected * 1000.0 / (now - lastUpdate);
                var resultAge = current == null ? "" : $"  ·  Result age {current.Frame.AgeMilliseconds:F0} ms";
                ShowDetectionStatus($"{detector.ResultStatus(current, generation)}  ·  {rate:F1}/{detector.RequestedHz} Hz fresh results" + resultAge);
            }
            lastUpdate = now;
            delivered = detected = 0;
            ages.Clear();
        }
        Add("Refresh sources", RefreshSources);
        start = Add("Start preview", StartPreview, true);
        stopPreview = Add("Stop preview", () => StopPreview("Preview stopped."));
        detach = Add("Detach preview", ShowStream);
        var toggleDetection = Add("Enable person detection", () =>
            detectMode.SelectedIndex = detectMode.SelectedIndex == 0 ? 2 : 0);
        void UpdateDetectionButton()
        {
            var label = detectMode.SelectedIndex == 0 ? "Enable person detection" : "Disable person detection";
            toggleDetection.Content = label;
            AutomationProperties.SetName(toggleDetection, label);
        }
        UpdateDetectionButton();
        source.SelectionChanged += (_, _) =>
        {
            if (capture != null && source.SelectedItem is VisionWindowSource selected && captureSource != null &&
                (selected.Pid != captureSource.Pid || selected.Window != captureSource.Window ||
                 selected.CreationFileTime != captureSource.CreationFileTime)) StopPreview("Source changed. Start the new preview.");
            UpdateButtons();
        };
        cap.SelectionChanged += (_, _) =>
        {
            if (cap.SelectedIndex < 0) return;
            Persist("preview_fps", caps[cap.SelectedIndex]);
            if (capture != null) StartPreview();
        };
        scale.SelectionChanged += (_, _) =>
        {
            if (scale.SelectedIndex < 0) return;
            Persist("preview_width", widths[scale.SelectedIndex]);
            if (capture != null) StartPreview();
        };
        detectMode.SelectionChanged += (_, _) =>
        {
            if (detectMode.SelectedIndex < 0) return;
            UpdateDetectionButton();
            Persist("detection_hz", detectRates[detectMode.SelectedIndex]);
            ResetDetector();
        };
        localPlay.IsVisibleChanged += (_, _) =>
        {
            if (localPlay.IsVisible) RefreshSources();
            else if (capture != null && stream == null) StopPreview("Preview stopped.");
        };
        Closed += (_, _) => StopPreview("Preview stopped.");
        StateChanged += (_, _) =>
        {
            if (WindowState == WindowState.Minimized && capture != null && stream == null)
                StopPreview("Preview stopped while Studio was minimized.");
        };
        RefreshSources();
        stopDevVision = () =>
        {
            if (devStream) StopPreview("Dev test capture stopped.");
        };
        readDevVision = (pid, created) =>
        {
            if (!devStream || stream == null || !stream.IsVisible || stream.WindowState == WindowState.Minimized ||
                capture == null || captureSource == null || frame == null || presented == null)
                return DevVisionPresentation.Unavailable;
            if (captureSource.Pid != pid || captureSource.CreationFileTime != created ||
                source.SelectedItem is not VisionWindowSource selected ||
                selected.Pid != pid || selected.CreationFileTime != created || selected.Window != captureSource.Window)
                return DevVisionPresentation.Conflicting;
            if (!capture.IsCurrentFrame(presented, frameLifetimeMilliseconds))
                return DevVisionPresentation.Unavailable;
            return streamImage != null && streamImage.IsVisible && streamImage.ActualWidth > 0 &&
                streamImage.ActualHeight > 0 && ReferenceEquals(streamImage.Source, frame)
                ? DevVisionPresentation.Presented : DevVisionPresentation.Conflicting;
        };
        return (pid, created) =>
        {
            RefreshSources();
            if (source.ItemsSource is not VisionWindowSource[] windows) return false;
            var selected = Array.Find(windows, item => item.Pid == pid && item.CreationFileTime == created);
            if (selected == null) return false;
            if (stream != null && !devStream) stream.Close();
            source.SelectedItem = selected;
            if (capture == null || captureSource == null || captureSource.Pid != selected.Pid ||
                captureSource.Window != selected.Window || captureSource.CreationFileTime != selected.CreationFileTime)
                StartPreview();
            if (capture == null) return false;
            devLayout.Track("sandboxie", selected);
            devStream = true;
            ShowStream();
            if (stream != null)
            {
                using var owner = Process.GetCurrentProcess();
                devLayout.Track("vision", new System.Windows.Interop.WindowInteropHelper(stream).Handle, owner.Id,
                    owner.StartTime.ToUniversalTime().ToFileTimeUtc());
            }
            return stream != null;
        };
    }
}
