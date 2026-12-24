using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.ComponentModel;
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
    static void StartStudioPage(string root, bool widget)
    {
        string host = System.IO.Path.Combine(System.IO.Path.GetDirectoryName(typeof(StudioWindow).Assembly.Location), "ReflexCore.StudioHost.exe");
        string page = widget ? "MediaWidget" : "Agent";
        using var child = Process.Start(new ProcessStartInfo(host, "\"" + System.IO.Path.GetFullPath(root).TrimEnd('\\') + "\" " + page)
        {
            UseShellExecute = false, CreateNoWindow = true, WorkingDirectory = root
        });
    }

    partial void ShowMediaWidget()
    {
        try { StartStudioPage(projectRoot, true); }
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

    sealed partial class MediaWidget : Window
    {
        sealed partial class Row
        {
            readonly MediaWidget owner;
            readonly MediaQueueJob job;
            public string Status => job.Status;
            public object StatusCell => job.Position > 0 || (job.Status == "downloading" && job.Channel != "Manual")
                ? (object)JobButton(owner, job, true, value => _ = owner.Update("media-priority", job, value),
                    () => _ = owner.Update("cancel-media", job))
                : Status;
            public string Name { get; }
            public int? Bytes { get; }
            public string Progress => job.Percent.HasValue ? $"{job.Percent}%" : job.Transfer;
            public int? Percent => job.Percent;
            public string Format => job.Format;
            public string Channel => job.Channel;
            public int Recent => job.Recent;
            public int Area => job.Width * job.Height;
            public double Proportion => (double)job.Width / job.Height;
            public string Ratio { get; }
            public string Pixels { get; }
            public string Detail { get; }

            public Row(MediaWidget owner, MediaQueueJob job)
            {
                this.owner = owner;
                this.job = job;
                Name = job.Name;
                Bytes = job.Bytes > 0 ? (int?)job.Bytes : null;
                Pixels = $"{job.Width} × {job.Height}";
                int a = job.Width, b = job.Height;
                while (b != 0) (a, b) = (b, a % b);
                Ratio = $"{job.Width / a}:{job.Height / a}";
                Detail = $"{job.Name}\n{job.Channel} · {job.Format} · {Pixels} · {Ratio}\n{job.Transfer ?? job.Reason}".TrimEnd();
            }
        }

        readonly string root, queueFolder, preferences;
        readonly ObservableCollection<Row> rows = new();
        MediaQueueJob[] renderedJobs;
        readonly TextBlock status = new() { Text = "Checking queue…", FontWeight = FontWeights.SemiBold,
            VerticalAlignment = VerticalAlignment.Center, TextTrimming = TextTrimming.CharacterEllipsis };
        readonly TextBlock empty = new() { TextWrapping = TextWrapping.Wrap, TextAlignment = TextAlignment.Center,
            VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(12, 4, 12, 4), Visibility = Visibility.Collapsed };
        readonly TextBlock latest = new() { TextTrimming = TextTrimming.CharacterEllipsis, Margin = new Thickness(0, 5, 0, 0) };
        readonly DataGrid table = new() { IsReadOnly = true, AutoGenerateColumns = false, CanUserAddRows = false,
            HeadersVisibility = DataGridHeadersVisibility.Column, EnableRowVirtualization = true, GridLinesVisibility = DataGridGridLinesVisibility.None,
            BorderThickness = new Thickness(0), Margin = new Thickness(0, 8, 0, 0) };
        readonly WrapPanel controls = new() { Margin = new Thickness(0, 6, 0, 0) };
        readonly Button toggle, stopQueue, view, find;
        readonly QueueFilter filter;
        string noJobs = "";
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

        void UseStudioPalette(Theme theme)
        {
            Resources.MergedDictionaries.Add(new ResourceDictionary {
                Source = new Uri("/ReflexCore.Studio;component/LivingDesign.xaml", UriKind.Relative)
            });
            bool contrast = SystemParameters.HighContrast;
            Background = contrast ? SystemColors.WindowBrush : Brush(theme.Bg);
            Foreground = contrast ? SystemColors.WindowTextBrush : Brush(theme.Text);
            Resources["Text"] = Foreground;
            Resources["Sub"] = contrast ? Foreground : Brush(theme.Sub);
            Resources["Accent"] = contrast ? Foreground : Brush(theme.Accent);
            Resources["Accent2"] = contrast ? Foreground : Brush(theme.Accent2);
            Resources["Track"] = contrast ? Foreground : Brush(theme.Track);
            Resources["Card"] = contrast ? Background : Brush(theme.Card);
            if (contrast)
            {
                Resources["LivingLine"] = Resources["GlassRim"] = Resources["CaptionOutline"] = Foreground;
                Resources["HeaderSurface"] = Resources["LivingControl"] = Resources["LivingWell"] =
                    Resources["LivingNavActive"] = Resources["CaptionGlass"] = Background;
            }
            else
                SetControlSurfaces(Resources, theme, Col(theme.Bg), Col(theme.Card), Col(theme.Accent), Col(theme.Accent2));
            Resources["ActiveButtonFace"] = Resources["NeonButtonFace"];
            Resources[typeof(ScrollBar)] = Resources["LivingScroll"];
            Resources[typeof(Button)] = Resources["LivingButton"];
            FontFamily = new FontFamily(theme.Font);
            status.Foreground = Foreground;
            latest.Foreground = (Brush)Resources["Sub"];
            table.Background = table.RowBackground = (Brush)Resources["LivingWell"];
            table.AlternatingRowBackground = (Brush)Resources["Card"];
            table.Foreground = Foreground;
            table.Resources[SystemColors.HighlightBrushKey] = contrast ? SystemColors.HighlightBrush : (Brush)Resources["LivingNavActive"];
            table.Resources[SystemColors.HighlightTextBrushKey] = contrast ? SystemColors.HighlightTextBrush : Foreground;
            table.Resources[SystemColors.InactiveSelectionHighlightBrushKey] = table.Resources[SystemColors.HighlightBrushKey];
            table.Resources[SystemColors.InactiveSelectionHighlightTextBrushKey] = table.Resources[SystemColors.HighlightTextBrushKey];
            table.ColumnHeaderStyle = new Style(typeof(DataGridColumnHeader))
            {
                Setters = { new Setter(ForegroundProperty, Foreground),
                    new Setter(BackgroundProperty, Resources["LivingControl"]), new Setter(BorderBrushProperty, Resources["LivingLine"]),
                    new Setter(BorderThicknessProperty, new Thickness(0,0,0,1)), new Setter(PaddingProperty, new Thickness(7, 5, 5, 5)) }
            };
            table.CellStyle = new Style(typeof(DataGridCell)) {
                Setters = { new Setter(BorderThicknessProperty, new Thickness(0)), new Setter(FrameworkElement.MarginProperty, new Thickness(5, 4, 2, 4)) }
            };
        }

        UIElement Caption()
        {
            var bar = new DockPanel { Height = 40, Background = (Brush)Resources["HeaderSurface"] };
            var close = CaptionButton("Hide", "M2,1 L12,11 M12,1 L2,11", Close);
            close.ToolTip = "Hide widget. Downloads continue.";
            close.Width = 32;
            close.Height = 28;
            close.Foreground = Foreground;
            var actions = new StackPanel { Orientation = Orientation.Horizontal };
            actions.Children.Add(view);
            actions.Children.Add(close);
            var capsule = new Border {
                Child = actions, Background = (Brush)Resources["CaptionGlass"], CornerRadius = new CornerRadius(15),
                BorderBrush = (Brush)Resources["CaptionOutline"], BorderThickness = new Thickness(1),
                Margin = new Thickness(4, 5, 9, 5)
            };
            System.Windows.Shell.WindowChrome.SetIsHitTestVisibleInChrome(capsule, true);
            DockPanel.SetDock(capsule, Dock.Right);
            bar.Children.Add(capsule);
            var mark = new System.Windows.Shapes.Path {
                Data = CaptionGeometry("M9,1 V12 M4,7 L9,12 L14,7 M1,12 V16 H17 V12"),
                Stroke = (Brush)Resources["Accent"], StrokeThickness = 1.8, StrokeLineJoin = PenLineJoin.Round,
                StrokeStartLineCap = PenLineCap.Round, StrokeEndLineCap = PenLineCap.Round,
                VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(13,0,9,0)
            };
            DockPanel.SetDock(mark, Dock.Left);
            bar.Children.Add(mark);
            bar.Children.Add(new TextBlock { Text = Title, VerticalAlignment = VerticalAlignment.Center,
                FontWeight = FontWeights.SemiBold, FontSize = 14, TextTrimming = TextTrimming.CharacterEllipsis });
            return bar;
        }

        void OpenAgent()
        {
            try { StartStudioPage(root, false); }
            catch (Exception error) when (BrowserCheckError(error))
            {
                Describe("Open Studio from your shortcut and choose Agent.");
            }
        }

        internal MediaWidget(string root, string home, Theme theme)
        {
            this.root = root;
            queueFolder = Path.Combine(home, "MediaHunter");
            preferences = Path.Combine(home, "media-widget.json");
            var saved = WidgetSettings.Read(preferences);
            Title = "Media Hunter";
            WindowStyle = WindowStyle.None;
            ShowInTaskbar = ShowActivated = false;
            UseLayoutRounding = true;
            MinWidth = 340;
            Width = Math.Max(MinWidth, Math.Min(1400, WidgetSettings.Number(saved, "width", 438)));
            expandedHeight = Math.Max(188, Math.Min(1200, WidgetSettings.Number(saved, "height", 265)));
            Topmost = WidgetSettings.Bool(saved, "top");
            Opacity = WidgetSettings.Bool(saved, "dim") ? 0.8 : 1;
            FontSize = WidgetSettings.Bool(saved, "large") ? 14 : 12;
            UseStudioPalette(theme);
            table.RowStyle = new Style(typeof(DataGridRow))
            {
                Setters = { new Setter(ToolTipProperty, new Binding(nameof(Row.Detail))) }
            };
            table.ItemsSource = rows;
            AutomationProperties.SetName(table, "Recent media jobs");
            AutomationProperties.SetLiveSetting(status, AutomationLiveSetting.Polite);
            // Reuse the status cell for pending actions without widening the widget.
            // Sorting changes only this view. The badge shows the actual download order.
            var statusCell = new FrameworkElementFactory(typeof(ContentControl));
            statusCell.SetValue(FocusableProperty, false);
            statusCell.SetBinding(ContentControl.ContentProperty, new Binding(nameof(Row.StatusCell)));
            table.Columns.Add(new DataGridTemplateColumn {
                Header = "Status", SortMemberPath = nameof(Row.Status), MinWidth = 52,
                CellTemplate = new DataTemplate { VisualTree = statusCell }
            });
            foreach (var (label, property) in new[] {
                ("File", "Name"), ("Bytes", "Bytes"), ("Pixels", "Pixels"),
                ("Ratio", "Ratio"), ("Format", "Format"), ("Added by", "Channel"), ("Progress", "Progress") })
            {
                var column = new DataGridTextColumn
                {
                    Header = label, Binding = new Binding(property) { StringFormat = property == "Bytes" ? "{0:N0}" : null, TargetNullValue = "—" },
                    // The star column yields to pixel dimensions and the
                    // vertical scrollbar at the minimum window width.
                    MinWidth = property switch { "Name" => 72, "Pixels" => 66, _ => 52 },
                    SortMemberPath = property == "Pixels" ? nameof(Row.Area)
                        : property == "Progress" ? nameof(Row.Percent)
                        : property == "Ratio" ? nameof(Row.Proportion) : property,
                    Width = property == "Name" ? new DataGridLength(1, DataGridLengthUnitType.Star) : DataGridLength.Auto
                };
                // Leave room for the original format at narrow widths. The row
                // tooltip retains the full name for exceptionally long paths.
                if (property == "Name")
                    column.ElementStyle = new Style(typeof(TextBlock), DataGridTextColumn.DefaultElementStyle)
                    {
                        Setters = { new Setter(TextBlock.TextWrappingProperty, TextWrapping.Wrap),
                            new Setter(TextBlock.TextTrimmingProperty, TextTrimming.CharacterEllipsis),
                            new Setter(MaxHeightProperty, 40.0) }
                    };
                if (!WidgetSettings.Bool(saved, label, property is "Name" or "Bytes" or "Pixels"))
                    column.Visibility = Visibility.Collapsed;
                table.Columns.Add(column);
            }
            InstallThumbnailColumn(saved);
            RestoreColumns(saved);
            filter = new QueueFilter(ApplyFilter) { Visibility = Visibility.Collapsed };
            table.Items.Filter = item => item is Row row && filter.Accept(row.Name, row.Status);

            var layout = new DockPanel { Margin = new Thickness(10, 7, 10, 9) };
            view = Command("View", ViewOptions);
            view.Style = (Style)Resources["LivingCaptionButton"];
            view.Width = 65;
            view.Content = "View  ▾";
            view.ToolTip = "Widget layout, columns and appearance";
            var stateLine = new DockPanel { Margin = new Thickness(2, 0, 0, 2) };
            find = Command("Filter", () => ShowFilter(filter.Visibility != Visibility.Visible));
            find.Style = (Style)Resources["LivingCaptionButton"];
            find.Width = 58;
            find.ToolTip = "Filter the displayed list by filename or status. Download order stays the same.";
            AutomationProperties.SetName(find, "Toggle media filters");
            DockPanel.SetDock(find, Dock.Right);
            stateLine.Children.Add(find);
            stateLine.Children.Add(new System.Windows.Shapes.Ellipse {
                Width = 7, Height = 7, Fill = (Brush)Resources["Accent"],
                Margin = new Thickness(2, 0, 8, 0), VerticalAlignment = VerticalAlignment.Center
            });
            stateLine.Children.Add(status);
            DockPanel.SetDock(stateLine, Dock.Top);
            layout.Children.Add(stateLine);
            DockPanel.SetDock(filter, Dock.Top);
            layout.Children.Add(filter);
            toggle = Command("Pause", () => _ = Update(offerResume ? "resume-media" : "pause-media"));
            stopQueue = Command("Stop", () => _ = Update("stop-media"));
            toggle.IsEnabled = stopQueue.IsEnabled = false;
            stopQueue.ToolTip = "Stop all background downloads and disable automatic collection.";
            var reload = Command("Refresh", () => { ClearThumbnails(); Schedule(); });
            reload.ToolTip = "Read the queue and recheck visible previews without downloading.";
            var open = Command("Open Agent", OpenAgent);
            open.ToolTip = "Open Studio Agent to add an image or check interrupted saves.";
            foreach (var button in new[] { toggle, reload, open, stopQueue })
            {
                button.Padding = new Thickness(7, 3, 7, 3);
                button.MinHeight = 29;
                button.SetBinding(FontSizeProperty, new Binding(nameof(FontSize)) { Source = this });
                button.Margin = new Thickness(0, 4, 5, 0);
                controls.Children.Add(button);
            }
            toggle.BorderBrush = (Brush)Resources["GlassRim"];
            controls.Margin = new Thickness(0, 4, 0, 0);
            DockPanel.SetDock(controls, Dock.Bottom);
            layout.Children.Add(controls);
            DockPanel.SetDock(latest, Dock.Top);
            layout.Children.Add(latest);
            var results = new Grid { Margin = new Thickness(0, 6, 0, 0) };
            table.Margin = new Thickness(0);
            results.Children.Add(table);
            results.Children.Add(empty);
            layout.Children.Add(new Border { Background = (Brush)Resources["LivingWell"], Child = results });
            var frame = new DockPanel();
            var bar = Caption();
            DockPanel.SetDock(bar, Dock.Top);
            frame.Children.Add(bar);
            frame.Children.Add(layout);
            Content = new Border { Child = frame, BorderThickness = new Thickness(1),
                BorderBrush = (Brush)Resources["CaptionOutline"], Background = Background };
            System.Windows.Shell.WindowChrome.SetWindowChrome(this, CreateCaptionChrome(40));
            StateChanged += (_, _) => frame.Margin = CaptionInset(WindowState == WindowState.Maximized);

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
            // Windows can still apply its cascade position after Loaded,
            // including on the resizable table. Reapply the saved pixel bounds
            // once after the initial render, never on later queue updates.
            ContentRendered += RestoreInitialPosition;
            void RestoreInitialPosition(object sender, EventArgs args)
            {
                ContentRendered -= RestoreInitialPosition;
                if (!closed && WindowState == WindowState.Normal) Place(saved);
            }
            Closing += (_, _) => Remember();
            Closed += (_, _) => { closed = true; ClearThumbnails(); refresh.Stop(); fullscreen.Stop(); watcher?.Dispose(); };
        }

        void ShowFilter(bool open)
        {
            filter.Visibility = open ? Visibility.Visible : Visibility.Collapsed;
            find.Content = open ? "Close" : "Filter";
            if (!open) filter.Reset();
            MinHeight = mode != 0 ? 0 : (open ? 240 : 202);
            if (open) filter.FocusEditor();
        }

        void ApplyFilter()
        {
            // The predicate captures filter state. Refresh the bound view
            // itself so WPF evaluates it again even with unchanged rows.
            CollectionViewSource.GetDefaultView(rows).Refresh();
            int count = table.Items.Count;
            filter.CountRows(count, rows.Count);
            empty.Text = rows.Count == 0 ? noJobs : "No matches. Clear filters to see all downloads.";
            empty.Visibility = mode == 0 && count == 0 ? Visibility.Visible : Visibility.Collapsed;
            table.Visibility = mode == 0 && count > 0 ? Visibility.Visible : Visibility.Collapsed;
        }

        void ChangeMode(int value)
        {
            if (IsLoaded && mode == 0 && WindowState == WindowState.Normal) expandedHeight = ActualHeight;
            mode = value is 1 or 2 ? value : 0;
            controls.Visibility = mode == 2 ? Visibility.Collapsed : Visibility.Visible;
            latest.Visibility = mode == 1 ? Visibility.Visible : Visibility.Collapsed;
            find.Visibility = mode == 0 ? Visibility.Visible : Visibility.Collapsed;
            ShowFilter(false);
            SizeToContent = mode == 0 ? SizeToContent.Manual : SizeToContent.Height;
            ResizeMode = mode == 0 ? ResizeMode.CanResize : ResizeMode.NoResize;
            if (mode == 0) Height = expandedHeight;
            if (IsLoaded) Dispatcher.BeginInvoke(DispatcherPriority.Loaded, new Action(() => Place(null)));
        }

        void ViewOptions()
        {
            var menu = new ContextMenu { PlacementTarget = view, Placement = PlacementMode.Bottom,
                Style = (Style)Resources["HistoryMenu"], FontFamily = FontFamily, FontSize = FontSize };
            menu.Resources.MergedDictionaries.Add(Resources);
            void Option(string title, bool selected, Action action)
            {
                var header = new DockPanel();
                header.Children.Add(new TextBlock { Text = selected ? "✓" : "", Width = 22,
                    FontFamily = new FontFamily("Segoe UI Symbol"), Foreground = (Brush)Resources["Accent"] });
                header.Children.Add(new TextBlock { Text = title });
                var item = new MenuItem { Header = header, IsChecked = selected, Style = (Style)Resources["HistoryItem"] };
                AutomationProperties.SetName(item, title);
                item.Click += (_, _) => action();
                menu.Items.Add(item);
            }
            void Divider() => menu.Items.Add(new Separator { Background = (Brush)Resources["LivingLine"],
                Height = 1, Margin = new Thickness(9, 3, 9, 3), IsHitTestVisible = false });

            Option("Expanded", mode == 0, () => ChangeMode(0));
            Option("Compact", mode == 1, () => ChangeMode(1));
            Option("Indicator", mode == 2, () => ChangeMode(2));
            Divider();
            Option("Always on top", Topmost, () => Topmost = !Topmost);
            Option("Dim to 80%", Opacity < 1, () => Opacity = Opacity < 1 ? 1 : 0.8);
            Option("Larger text", FontSize > 12, () => FontSize = FontSize > 12 ? 12 : 14);
            if (mode == 0)
            {
                Divider();
                var order = table.Items.SortDescriptions;
                bool ByAdded(ListSortDirection direction) => order.Count == 1 &&
                    order[0].PropertyName == nameof(Row.Recent) && order[0].Direction == direction;
                Option("Download order", order.Count == 0, () => SortBy(null));
                Option("Newest added first", ByAdded(ListSortDirection.Ascending), () => SortBy(nameof(Row.Recent)));
                Option("Oldest added first", ByAdded(ListSortDirection.Descending),
                    () => SortBy(nameof(Row.Recent), ListSortDirection.Descending));
                Divider();
                foreach (var column in table.Columns.Skip(1))
                {
                    bool visible = column.Visibility == Visibility.Visible;
                    Option("Show " + column.Header, visible, () =>
                    {
                        column.Visibility = visible ? Visibility.Collapsed : Visibility.Visible;
                        if (column == thumbnails)
                        {
                            if (visible) ClearThumbnails();
                            else ScheduleThumbnails();
                        }
                        if (visible && order.Any(key => key.PropertyName == column.SortMemberPath)) SortBy(null);
                    });
                }
            }
            view.ContextMenu = menu;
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

        void SortBy(string key, ListSortDirection direction = ListSortDirection.Ascending)
        {
            var order = table.Items.SortDescriptions;
            order.Clear();
            foreach (var column in table.Columns)
                column.SortDirection = column.SortMemberPath == key ? direction : null;
            if (key != null) order.Add(new SortDescription(key, direction));
        }

        void RestoreColumns(Dictionary<string, object> saved)
        {
            var columns = table.Columns;
            var order = columns.OrderBy(column => WidgetSettings.Number(saved, "order." + column.Header, column.DisplayIndex)).ToArray();
            for (int i = 0; i < order.Length; ++i)
            {
                var column = order[i];
                column.DisplayIndex = i;
                double width = WidgetSettings.Number(saved, "width." + column.Header, 0);
                if (width >= column.MinWidth && width <= 1400) column.Width = new DataGridLength(width);
            }
            if (saved.TryGetValue("sort", out var item) && item is string key &&
                (key == nameof(Row.Recent) || columns.Any(c => c.Visibility == Visibility.Visible && c.SortMemberPath == key)))
                SortBy(key, WidgetSettings.Bool(saved, "descending") ? ListSortDirection.Descending : ListSortDirection.Ascending);
        }

        void Remember()
        {
            if (WindowState != WindowState.Normal || !GetWindowRect(handle, out var rect)) return;
            var saved = new Dictionary<string, object> {
                ["x"] = rect.Left, ["y"] = rect.Top, ["width"] = ActualWidth,
                ["height"] = mode == 0 ? ActualHeight : expandedHeight, ["mode"] = mode,
                ["large"] = FontSize > 12, ["top"] = Topmost, ["dim"] = Opacity < 1
            };
            foreach (var column in table.Columns)
            {
                saved[(string)column.Header] = column.Visibility == Visibility.Visible;
                saved["order." + column.Header] = column.DisplayIndex;
                if (column.Width.IsAbsolute) saved["width." + column.Header] = column.Width.Value;
            }
            // Only keep the primary sort. Never persist search strings, names or row IDs.
            if (table.Items.SortDescriptions.Count > 0)
            {
                var sort = table.Items.SortDescriptions[0];
                if (sort.PropertyName == nameof(Row.Recent) || table.Columns.Any(c => c.SortMemberPath == sort.PropertyName))
                {
                    saved["sort"] = sort.PropertyName;
                    saved["descending"] = sort.Direction == ListSortDirection.Descending;
                }
            }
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

        async Task Update(string operation, MediaQueueJob job = null, string priority = null)
        {
            if (closed) return;
            if (updating && operation == "media-status") { dirty = true; return; }
            int request = ++sequence;
            updating = true;
            bool action = operation != "media-status";
            if (action) toggle.IsEnabled = stopQueue.IsEnabled = table.IsEnabled = false;
            bool follow = false;
            try
            {
                var report = job == null ? await MediaCommand(root, operation)
                    : await EditMediaJob(root, operation, job, priority);
                if (closed || request != sequence) return;
                var jobs = report.Jobs;
                int queued = jobs.Count(item => item.Status == "queued");
                offerResume = report.Paused || (!report.Active && queued > 0);
                string label = offerResume ? "Resume" : "Pause";
                toggle.Content = label;
                AutomationProperties.SetName(toggle, label);
                toggle.ToolTip = offerResume ? "Continue approved jobs" : "Pause after this download";
                toggle.IsEnabled = stopQueue.IsEnabled = true;
                var byDownload = report.ByDownload.ToArray();
                var current = byDownload.FirstOrDefault(item => item.Received.HasValue) ?? byDownload.FirstOrDefault();
                string state = current?.Channel == "Manual" && current.Status is ("downloading" or "verifying")
                    ? "Manual save" : report.Paused ? (report.Active ? "Pausing" : "Paused") : report.Active ? "Running" : "Idle";
                Describe(report.Warning ?? (current?.Transfer != null ? $"{state} · {current.Transfer}" :
                    $"{state}  ·  {queued} queued  ·  {jobs.Count(item => item.Status == "verified")} verified"));
                latest.Text = current == null ? "Add an image from Agent → Chrome window summary." : $"{current.Status}  ·  {current.Name}";
                latest.ToolTip = current == null ? null : $"{current.Name}\n{current.Transfer ?? current.Reason}";
                noJobs = report.Automatic == "Off" ? "No downloads yet. Open Agent and choose Chrome window summary to review an image." : report.Automatic;
                TrimThumbnails(jobs);
                bool reuse = MediaQueueSnapshot.CanReuse(operation, renderedJobs, byDownload);
                if (!reuse)
                {
                    renderedJobs = null;
                    rows.Clear();
                    foreach (var item in byDownload) rows.Add(new Row(this, item));
                    renderedJobs = byDownload;
                }
                ApplyFilter();
                // Explicit Refresh may have cleared thumbnails before this read.
                // Retained rows need a preview pass even without LoadingRow.
                if (reuse) ScheduleThumbnails();
                follow = report.Active || (action && report.Warning == null);
                Watch();
            }
            catch (Exception error) when (BrowserCheckError(error))
            {
                if (closed || request != sequence) return;
                renderedJobs = null;
                ClearThumbnails();
                rows.Clear();
                latest.Text = "";
                latest.ToolTip = null;
                noJobs = "";
                ApplyFilter();
                toggle.IsEnabled = false;
                stopQueue.IsEnabled = true;
                Describe(error is MediaCommandException ? error.Message : "Status unavailable. Refresh to retry.");
            }
            finally
            {
                if (!closed && request == sequence)
                {
                    updating = false;
                    table.IsEnabled = true;
                    if (dirty || follow) Schedule(dirty || action ? 500 : 4000);
                    dirty = false;
                }
            }
        }
    }
}
