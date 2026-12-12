using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Threading;
using System.Threading.Tasks;
using System.Web.Script.Serialization;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Data;
using System.Windows.Interop;
using System.Windows.Media;
using System.Windows.Threading;
using Screen = System.Windows.Forms.Screen;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    partial void ShowMediaWidget()
    {
        try
        {
            string host = Path.Combine(Path.GetDirectoryName(typeof(StudioWindow).Assembly.Location), "ReflexCore.StudioHost.exe");
            using var child = Process.Start(new ProcessStartInfo(host, "\"" + Path.GetFullPath(projectRoot).TrimEnd('\\') + "\" MediaWidget")
            {
                UseShellExecute = false, CreateNoWindow = true, WorkingDirectory = projectRoot
            });
        }
        catch (Exception error) when (BrowserCheckError(error))
        {
            MessageBox.Show(this, "Could not open the widget. Check the installed Studio host and try again.", "Media Hunter");
        }
    }

    public static void RunMediaWidget(string root, string theme)
    {
        // Scope the wake signal to this Windows session and local profile.
        // Opening it again only reveals the window, never starts a download.
        string home = Path.Combine(Environment.GetEnvironmentVariable("LOCALAPPDATA") ??
            Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "ReflexCore");
        using var sha = System.Security.Cryptography.SHA256.Create();
        string key = HexBytes(sha.ComputeHash(System.Text.Encoding.UTF8.GetBytes(home.ToUpperInvariant())));
        using var signal = new EventWaitHandle(false, EventResetMode.AutoReset, @"Local\ReflexCore.MediaWidget." + key, out bool first);
        if (!first) { signal.Set(); return; }
        var app = new Application { ShutdownMode = ShutdownMode.OnMainWindowClose };
        var widget = new MediaWidget(root, home, Theme.All.FirstOrDefault(t => t.Name == theme) ?? Theme.All[0]);
        var listener = ThreadPool.RegisterWaitForSingleObject(signal, (_, _) =>
            widget.Dispatcher.BeginInvoke(new Action(widget.Reveal)), null, Timeout.Infinite, false);
        try { app.Run(widget); }
        finally { listener.Unregister(null); }
    }

    sealed class MediaWidget : Window
    {
        sealed class Row
        {
            public string Status { get; }
            public string Name { get; }
            public int? Bytes { get; }
            public string Pixels { get; }
            public string Detail { get; }

            public Row(MediaQueueJob job)
            {
                Status = job.Status;
                Name = job.Name;
                Bytes = job.Bytes > 0 ? (int?)job.Bytes : null;
                Pixels = $"{job.Width} × {job.Height}";
                Detail = $"{job.Name}\n{job.Reason}";
            }
        }

        readonly string root, queueFolder, preferences;
        readonly ObservableCollection<Row> rows = new();
        readonly TextBlock status = new() { Text = "Checking queue…", FontWeight = FontWeights.SemiBold,
            VerticalAlignment = VerticalAlignment.Center, TextTrimming = TextTrimming.CharacterEllipsis };
        readonly TextBlock latest = new() { TextTrimming = TextTrimming.CharacterEllipsis, Margin = new Thickness(0, 5, 0, 0) };
        readonly DataGrid table = new() { IsReadOnly = true, AutoGenerateColumns = false, CanUserAddRows = false,
            HeadersVisibility = DataGridHeadersVisibility.Column, EnableRowVirtualization = true, GridLinesVisibility = DataGridGridLinesVisibility.None,
            BorderThickness = new Thickness(0), Margin = new Thickness(0, 8, 0, 0) };
        readonly WrapPanel controls = new() { Margin = new Thickness(0, 6, 0, 0) };
        readonly Button toggle, stopQueue, view;
        readonly DispatcherTimer refresh = new() { Interval = TimeSpan.FromMilliseconds(500) };
        readonly DispatcherTimer fullscreen = new() { Interval = TimeSpan.FromSeconds(1) };
        FileSystemWatcher watcher;
        bool closed, offerResume, updating, dirty, suppressed;
        int mode, sequence;
        double expandedHeight;
        IntPtr handle;

        [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
        [DllImport("user32.dll")] static extern IntPtr GetShellWindow();
        [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr window, out RectPixels rect);
        [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr window, IntPtr after, int x, int y, int width, int height, uint flags);
        [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr window, int attr, out RectPixels rect, int size);
        [StructLayout(LayoutKind.Sequential)] struct RectPixels { public int Left, Top, Right, Bottom; }

        internal MediaWidget(string root, string home, Theme theme)
        {
            this.root = root;
            queueFolder = Path.Combine(home, "MediaHunter");
            preferences = Path.Combine(home, "media-widget.json");
            var saved = WidgetSettings.Read(preferences);
            Title = "Media Hunter";
            WindowStyle = WindowStyle.ToolWindow;
            ShowInTaskbar = ShowActivated = false;
            UseLayoutRounding = true;
            MinWidth = 340;
            Width = Math.Max(MinWidth, Math.Min(1400, WidgetSettings.Number(saved, "width", 438)));
            expandedHeight = Math.Max(188, Math.Min(1200, WidgetSettings.Number(saved, "height", 265)));
            Topmost = WidgetSettings.Bool(saved, "top");
            Opacity = WidgetSettings.Bool(saved, "dim") ? 0.8 : 1;
            FontSize = WidgetSettings.Bool(saved, "large") ? 14 : 12;
            Background = Brush(theme.Bg);
            Foreground = Brush(theme.Text);
            FontFamily = new FontFamily(theme.Font);
            status.Foreground = Brush(theme.Accent);
            latest.Foreground = Brush(theme.Sub);
            table.Background = table.RowBackground = Brush(theme.Card);
            table.AlternatingRowBackground = Brush(theme.Bg);
            table.Foreground = Brush(theme.Text);
            table.ColumnHeaderStyle = new Style(typeof(DataGridColumnHeader))
            {
                Setters = { new Setter(ForegroundProperty, Brush(theme.Text)),
                    new Setter(BackgroundProperty, Brush(theme.Track)), new Setter(PaddingProperty, new Thickness(5, 3, 5, 3)) }
            };
            table.RowStyle = new Style(typeof(DataGridRow))
            {
                Setters = { new Setter(ToolTipProperty, new Binding(nameof(Row.Detail))) }
            };
            table.ItemsSource = rows;
            AutomationProperties.SetName(table, "Recent media jobs");
            AutomationProperties.SetLiveSetting(status, AutomationLiveSetting.Polite);
            foreach (var (label, property, width) in new[] {
                ("Status", "Status", 98), ("File", "Name", 0), ("Bytes", "Bytes", 80), ("Pixels", "Pixels", 94) })
            {
                var column = new DataGridTextColumn
                {
                    Header = label, Binding = new Binding(property) { StringFormat = property == "Bytes" ? "{0:N0}" : null, TargetNullValue = "—" },
                    MinWidth = 65, CanUserSort = property != "Pixels",
                    Width = width == 0 ? new DataGridLength(1, DataGridLengthUnitType.Star) : new DataGridLength(width)
                };
                if (label != "Status" && !WidgetSettings.Bool(saved, label, true)) column.Visibility = Visibility.Collapsed;
                table.Columns.Add(column);
            }

            var layout = new DockPanel { Margin = new Thickness(11, 8, 11, 8) };
            var heading = new DockPanel();
            view = Command("View", ViewOptions);
            view.Padding = new Thickness(8, 3, 8, 3);
            DockPanel.SetDock(view, Dock.Right);
            heading.Children.Add(view);
            heading.Children.Add(status);
            DockPanel.SetDock(heading, Dock.Top);
            layout.Children.Add(heading);
            toggle = Command("Pause", () => _ = Update(offerResume ? "resume-media" : "pause-media"));
            stopQueue = Command("Stop", () => _ = Update("stop-media"));
            toggle.IsEnabled = stopQueue.IsEnabled = false;
            stopQueue.ToolTip = "Cancel the Media Hunter queue";
            var hide = Command("Hide", Close);
            hide.ToolTip = "Close only the widget. Downloads continue.";
            foreach (var button in new[] { toggle, stopQueue, Command("Refresh", () => Schedule()), hide })
            {
                button.Padding = new Thickness(8, 4, 8, 4);
                button.Margin = new Thickness(0, 2, 6, 2);
                controls.Children.Add(button);
            }
            DockPanel.SetDock(controls, Dock.Bottom);
            layout.Children.Add(controls);
            DockPanel.SetDock(latest, Dock.Top);
            layout.Children.Add(latest);
            layout.Children.Add(table);
            Content = layout;
            ChangeMode((int)WidgetSettings.Number(saved, "mode", 0));
            refresh.Tick += (_, _) => { refresh.Stop(); _ = Update("media-status"); };
            fullscreen.Tick += (_, _) => CheckFullscreen();
            SourceInitialized += (_, _) => handle = new WindowInteropHelper(this).Handle;
            Loaded += (_, _) =>
            {
                if (fullscreen.IsEnabled) return;
                Place(saved);
                CheckFullscreen();
                fullscreen.Start();
                _ = Update("media-status");
            };
            Closing += (_, _) => Remember();
            Closed += (_, _) => { closed = true; refresh.Stop(); fullscreen.Stop(); watcher?.Dispose(); };
        }

        void ChangeMode(int value)
        {
            if (IsLoaded && mode == 0 && WindowState == WindowState.Normal) expandedHeight = ActualHeight;
            mode = value is 1 or 2 ? value : 0;
            controls.Visibility = mode == 2 ? Visibility.Collapsed : Visibility.Visible;
            latest.Visibility = mode == 1 ? Visibility.Visible : Visibility.Collapsed;
            table.Visibility = mode == 0 ? Visibility.Visible : Visibility.Collapsed;
            MinHeight = mode == 0 ? 188 : 0;
            SizeToContent = mode == 0 ? SizeToContent.Manual : SizeToContent.Height;
            ResizeMode = mode == 0 ? ResizeMode.CanResizeWithGrip : ResizeMode.NoResize;
            if (mode == 0) Height = expandedHeight;
            if (IsLoaded) Dispatcher.BeginInvoke(DispatcherPriority.Loaded, new Action(() => Place(null)));
        }

        void ViewOptions()
        {
            var menu = new ContextMenu { PlacementTarget = view };
            void Option(string title, bool selected, Action action)
            {
                var item = new MenuItem { Header = title, IsChecked = selected };
                item.Click += (_, _) => action();
                menu.Items.Add(item);
            }
            Option("Expanded", mode == 0, () => ChangeMode(0));
            Option("Compact", mode == 1, () => ChangeMode(1));
            Option("Indicator", mode == 2, () => ChangeMode(2));
            menu.Items.Add(new Separator());
            Option("Always on top", Topmost, () => Topmost = !Topmost);
            Option("Dim to 80%", Opacity < 1, () => Opacity = Opacity < 1 ? 1 : 0.8);
            Option("Larger text", FontSize > 12, () => FontSize = FontSize > 12 ? 12 : 14);
            if (mode == 0)
            {
                menu.Items.Add(new Separator());
                foreach (var column in table.Columns.Skip(1))
                {
                    bool visible = column.Visibility == Visibility.Visible;
                    Option("Show " + column.Header, visible, () => column.Visibility = visible ? Visibility.Collapsed : Visibility.Visible);
                }
            }
            menu.IsOpen = true;
        }

        void Place(Dictionary<string, object> saved)
        {
            if (closed || !GetWindowRect(handle, out var rect)) return;
            int width = rect.Right - rect.Left, height = rect.Bottom - rect.Top;
            int x = rect.Left, y = rect.Top;
            if (saved != null)
            {
                var primary = Screen.PrimaryScreen.WorkingArea;
                x = (int)WidgetSettings.Number(saved, "x", primary.Right - width - 18);
                y = (int)WidgetSettings.Number(saved, "y", primary.Bottom - height - 18);
            }
            var area = Screen.FromPoint(new System.Drawing.Point(x, y)).WorkingArea;
            const uint noActivationOrZOrder = 0x0010 | 0x0004;
            SetWindowPos(handle, IntPtr.Zero, Math.Max(area.Left, Math.Min(x, area.Right - width)),
                Math.Max(area.Top, Math.Min(y, area.Bottom - height)), Math.Min(width, area.Width),
                Math.Min(height, area.Height), noActivationOrZOrder);
        }

        void Remember()
        {
            if (WindowState != WindowState.Normal || !GetWindowRect(handle, out var rect)) return;
            var saved = new Dictionary<string, object> {
                ["x"] = rect.Left, ["y"] = rect.Top, ["width"] = ActualWidth,
                ["height"] = mode == 0 ? ActualHeight : expandedHeight, ["mode"] = mode,
                ["large"] = FontSize > 12, ["top"] = Topmost, ["dim"] = Opacity < 1
            };
            foreach (var column in table.Columns) saved[(string)column.Header] = column.Visibility == Visibility.Visible;
            try
            {
                if ((File.GetAttributes(Path.GetDirectoryName(preferences)) & FileAttributes.ReparsePoint) == 0)
                    WidgetSettings.Write(preferences, new JavaScriptSerializer().Serialize(saved));
            }
            catch (Exception error) when (BrowserCheckError(error)) { Trace.TraceWarning("Widget layout was not saved."); }
        }

        void CheckFullscreen()
        {
            var window = GetForegroundWindow();
            bool hide = false;
            if (window != IntPtr.Zero && window != handle && window != GetShellWindow() &&
                DwmGetWindowAttribute(window, 9, out var frame, 16) == 0)
            {
                var bounds = Screen.FromHandle(handle).Bounds;
                hide = frame.Left <= bounds.Left && frame.Top <= bounds.Top &&
                    frame.Right >= bounds.Right && frame.Bottom >= bounds.Bottom;
            }
            if (hide == suppressed) return;
            suppressed = hide;
            if (hide) Hide(); else Show();
        }

        internal void Reveal()
        {
            if (closed || suppressed) return;
            if (WindowState == WindowState.Minimized) WindowState = WindowState.Normal;
            Place(null);
            const uint noActivationOrLayout = 0x0010 | 0x0001 | 0x0002;
            SetWindowPos(handle, IntPtr.Zero, 0, 0, 0, 0, noActivationOrLayout);
            Schedule();
        }

        // The journal is atomically replaced. Notifications only invalidate
        // this view; all fields come from a fresh native status response.
        void Watch()
        {
            if (watcher != null) return;
            try
            {
                watcher = new FileSystemWatcher(queueFolder, "queue.bin");
                watcher.Created += InvalidateQueue;
                watcher.Renamed += InvalidateQueue;
                watcher.Changed += InvalidateQueue;
                watcher.Deleted += InvalidateQueue;
                watcher.Error += (sender, _) => Dispatcher.BeginInvoke(new Action(() =>
                {
                    if (closed || watcher != sender) return;
                    watcher.Dispose();
                    watcher = null;
                    Describe("Updates stopped. Refresh to reconnect.");
                }));
                watcher.EnableRaisingEvents = true;
                Schedule(); // Cover changes between the initial read and subscription.
            }
            catch (Exception error) when (BrowserCheckError(error))
            {
                watcher?.Dispose();
                watcher = null;
                Describe("Live updates unavailable. Use Refresh.");
            }
        }

        void InvalidateQueue(object sender, FileSystemEventArgs args) =>
            Dispatcher.BeginInvoke(new Action(() => Schedule()));

        void Schedule(int milliseconds = 500)
        {
            if (closed) return;
            if (updating) { dirty = true; return; }
            if (refresh.IsEnabled && refresh.Interval.TotalMilliseconds <= milliseconds) return;
            refresh.Interval = TimeSpan.FromMilliseconds(milliseconds);
            refresh.Start();
        }

        void Describe(string message)
        {
            status.Text = message;
            status.ToolTip = message;
        }

        async Task Update(string operation)
        {
            if (closed) return;
            if (updating && operation == "media-status") { dirty = true; return; }
            int request = ++sequence;
            updating = true;
            bool action = operation != "media-status";
            if (action) toggle.IsEnabled = stopQueue.IsEnabled = false;
            bool follow = false;
            try
            {
                var report = await MediaCommand(root, operation);
                if (closed || request != sequence) return;
                var jobs = report.Jobs;
                int queued = jobs.Count(item => item.Status == "queued");
                offerResume = report.Paused || (!report.Active && queued > 0);
                string label = offerResume ? "Resume" : "Pause";
                toggle.Content = label;
                AutomationProperties.SetName(toggle, label);
                toggle.ToolTip = offerResume ? "Continue approved jobs" : "Pause after this download";
                toggle.IsEnabled = stopQueue.IsEnabled = true;
                string state = report.Paused ? (report.Active ? "Pausing" : "Paused") : report.Active ? "Running" : "Idle";
                Describe($"{state}  ·  {queued} queued  ·  {jobs.Count(item => item.Status == "verified")} verified");
                var current = jobs.FirstOrDefault(item => item.Status is "downloading" or "verifying") ?? jobs.FirstOrDefault();
                latest.Text = current == null ? "No recent jobs" : $"{current.Status}  ·  {current.Name}";
                latest.ToolTip = current?.Reason;
                rows.Clear();
                foreach (var job in jobs) rows.Add(new Row(job));
                follow = report.Active || action;
                Watch();
            }
            catch (Exception error) when (BrowserCheckError(error))
            {
                if (closed || request != sequence) return;
                rows.Clear();
                latest.Text = "";
                toggle.IsEnabled = false;
                stopQueue.IsEnabled = true;
                Describe(error is MediaCommandException ? error.Message : "Status unavailable. Refresh to retry.");
            }
            finally
            {
                if (!closed && request == sequence)
                {
                    updating = false;
                    if (dirty || follow) Schedule(dirty || action ? 500 : 4000);
                    dirty = false;
                }
            }
        }
    }
}
