using System;
using System.Collections.Generic;
using System.Linq;
using System.Runtime.InteropServices;
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Automation.Peers;
using System.Windows.Controls;
using System.Windows.Data;
using System.Windows.Input;
using System.Windows.Interop;
using System.Windows.Media;
using System.Windows.Threading;
using Screen = System.Windows.Forms.Screen;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    ShelfWidget shelfWidget;

    public void ShowShelfWidget()
    {
        if (WindowState == WindowState.Minimized) SystemCommands.RestoreWindow(this);
        if (shelfWidget == null)
        {
            shelfWidget = new ShelfWidget(this);
            shelfWidget.Closed += (_, _) => shelfWidget = null;
        }
        if (!shelfWidget.IsVisible) shelfWidget.Show();
        if (shelfWidget.WindowState == WindowState.Minimized) shelfWidget.WindowState = WindowState.Normal;
        shelfWidget.FitScreen();
        if (!shelfWidget.IsActive) shelfWidget.Activate();
    }

    sealed class ShelfWidget : Window
    {
        readonly string root;
        readonly ComboBox collections = new();
        readonly TextBox name = Input("Collection name", 48), filter = Input("Filter files", 128);
        readonly DockPanel browse = new(), create = new(), confirm = new(), tools = new();
        readonly TextBlock prompt = Label("", 13), selectedPath = Label("", 12, "Sub");
        readonly TextBlock status = Detail("", 12), empty = Detail("");
        readonly DockPanel incoming = new() { Visibility = Visibility.Collapsed, Margin = new Thickness(0, 7, 0, 0) };
        readonly TextBlock download = Label("", 13);
        readonly Button accept;
        MediaQueueJob pending;
        IndexedOffer indexed;
        bool Offering => pending != null || indexed != null;
        readonly ListBox files = new();
        readonly DropArea drop = new();
        readonly Button mode, refresh, start, save, cancel, delete, import, check, copy, remove, batch, preview;
        readonly Image picture = new() { Visibility = Visibility.Collapsed, Stretch = Stretch.Uniform };
        readonly ColumnDefinition imageColumn = new() { Width = new GridLength(0) };
        bool previewing;
        readonly WrapPanel actions = new();
        readonly Dictionary<string, string> lastCheck = new();
        readonly DispatcherTimer expiry = new() { Interval = TimeSpan.FromSeconds(10) };
        ShelfInventory snapshot;
        ShelfCollection collection;
        ShelfItem Selected => (files.SelectedItem as ListBoxItem)?.Tag as ShelfItem;
        CancellationTokenSource active;
        bool closed, updating, compact, dragging;
        double expandedWidth = 454, expandedHeight = 460;
        ListBoxItem pressed;
        Point origin;

        // A plain Border has no automation peer. Give the drop target its own
        // identity while keeping each file reachable through the list peer.
        sealed class DropArea : Border
        {
            protected override AutomationPeer OnCreateAutomationPeer() => new FrameworkElementAutomationPeer(this);
        }

        static TextBox Input(string title, int limit)
        {
            var field = new TextBox { MaxLength = limit, Padding = new Thickness(9, 6, 9, 6), MinHeight = 32 };
            field.SetResourceReference(StyleProperty, "LivingInput");
            AutomationProperties.SetName(field, title);
            return field;
        }

        static Button ActionButton(string caption, Action handler, string accessible = null, bool primary = false)
        {
            var button = Command(caption, handler);
            button.Padding = new Thickness(10, 5, 10, 5);
            button.MinHeight = 31;
            button.Margin = new Thickness(5, 0, 0, 0);
            button.SetResourceReference(StyleProperty, primary ? "LivingPrimary" : "LivingButton");
            if (accessible != null) AutomationProperties.SetName(button, accessible);
            return button;
        }

        static void Place(DockPanel parent, UIElement child, Dock side)
        {
            DockPanel.SetDock(child, side);
            parent.Children.Add(child);
        }

        public ShelfWidget(StudioWindow studio)
        {
            root = studio.projectRoot;
            Owner = studio;
            Title = "Reflex Shelf";
            WindowStartupLocation = WindowStartupLocation.CenterOwner;
            WindowStyle = WindowStyle.None;
            ShowInTaskbar = ShowActivated = false;
            UseLayoutRounding = true;
            FontFamily = studio.FontFamily;
            Resources.MergedDictionaries.Add(studio.Resources);
            SetBinding(BackgroundProperty, new Binding(nameof(Background)) { Source = studio });
            SetResourceReference(ForegroundProperty, "Text");
            if (SystemParameters.HighContrast)
            {
                Background = SystemColors.WindowBrush;
                foreach (string key in new[] { "Text", "Sub", "Accent", "Accent2", "LivingLine", "OnAccent" })
                    Resources[key] = SystemColors.WindowTextBrush;
                foreach (string key in new[] { "HeaderSurface", "LivingWell", "LivingControl", "Track",
                    "SurfaceFill", "PopupSurface", "LivingAction" }) Resources[key] = Background;
            }

            var frame = new DockPanel();
            var caption = new DockPanel { Height = 43 };
            caption.SetResourceReference(Panel.BackgroundProperty, "HeaderSurface");
            var options = new StackPanel { Orientation = Orientation.Horizontal, Margin = new Thickness(0, 0, 7, 0),
                VerticalAlignment = VerticalAlignment.Center };
            var pin = new Sw(false) { Content = "On top", Padding = new Thickness(4) };
            AutomationProperties.SetName(pin, "Always on top");
            pin.Changed += value => Topmost = value;
            mode = ActionButton("Compact", ToggleSize);
            refresh = CaptionButton("Refresh Shelf", "M11,4 A5,5 0 1 0 11,8 M8,4 H11 V1", () => _ = Run("list"));
            refresh.ToolTip = "Refresh Shelf (F5)";
            var close = CaptionButton("Close Shelf", "M2,1 L12,11 M12,1 L2,11", Close);
            refresh.Width = close.Width = 32;
            refresh.Height = close.Height = 30;
            options.Children.Add(pin);
            options.Children.Add(mode);
            options.Children.Add(refresh);
            options.Children.Add(close);
            System.Windows.Shell.WindowChrome.SetIsHitTestVisibleInChrome(options, true);
            Place(caption, options, Dock.Right);
            var title = Heading(Title, 15);
            title.Margin = new Thickness(14, 0, 0, 0);
            title.TextTrimming = TextTrimming.CharacterEllipsis;
            caption.Children.Add(title);
            Place(frame, caption, Dock.Top);

            var body = new DockPanel { Margin = new Thickness(12, 10, 12, 10) };
            var toolbar = new StackPanel();
            Place(body, toolbar, Dock.Top);
            AutomationProperties.SetName(collections, "Collection");
            start = ActionButton("New", () => Edit(create), "New collection");
            delete = ActionButton("Delete…", () => Edit(confirm), "Delete collection");
            delete.ToolTip = "Delete this collection and its references. Files stay in place.";
            Place(browse, delete, Dock.Right);
            Place(browse, start, Dock.Right);
            browse.Children.Add(collections);
            toolbar.Children.Add(browse);

            save = ActionButton("Create", () => _ = Run("create"), "Create collection", true);
            cancel = ActionButton("Cancel", () => Edit(browse));
            Place(create, cancel, Dock.Right);
            Place(create, save, Dock.Right);
            var label = Label("Name", 13);
            label.Margin = new Thickness(0, 0, 7, 0);
            Place(create, label, Dock.Left);
            create.Children.Add(name);
            toolbar.Children.Add(create);
            var keep = ActionButton("Cancel", () => Edit(browse));
            var erase = ActionButton("Delete", () => _ = Run("drop"), "Confirm delete collection");
            Place(confirm, keep, Dock.Right);
            Place(confirm, erase, Dock.Right);
            prompt.TextTrimming = TextTrimming.CharacterEllipsis;
            confirm.Children.Add(prompt);
            toolbar.Children.Add(confirm);

            tools.Margin = new Thickness(0, 7, 0, 0);
            import = ActionButton("Import last Batch", () => _ = Run("import"));
            import.ToolTip = "Recheck the last saved Batch PNGs and add their references.";
            Place(tools, import, Dock.Right);
            var find = Label("Filter", 13, "Sub");
            find.Margin = new Thickness(0, 0, 7, 0);
            Place(tools, find, Dock.Left);
            tools.Children.Add(filter);
            toolbar.Children.Add(tools);

            var dismiss = ActionButton("Dismiss", DismissDownload, "Dismiss download");
            accept = ActionButton("Add here", () => _ = Run(indexed == null ? "media" : "indexed"), "Add download to collection", true);
            Place(incoming, dismiss, Dock.Right);
            Place(incoming, accept, Dock.Right);
            download.TextTrimming = TextTrimming.CharacterEllipsis;
            download.TextWrapping = TextWrapping.NoWrap;
            AutomationProperties.SetName(download, "Pending download");
            incoming.Children.Add(download);
            toolbar.Children.Add(incoming);

            AutomationProperties.SetName(status, "Shelf widget status");
            AutomationProperties.SetLiveSetting(status, AutomationLiveSetting.Polite);
            status.SetBinding(AutomationProperties.HelpTextProperty, new Binding(nameof(TextBlock.Text)) { Source = status });
            status.Margin = new Thickness(1, 7, 1, 0);
            Place(body, status, Dock.Bottom);
            check = ActionButton("Check file", () => _ = Run("check"));
            copy = ActionButton("Copy path", () => _ = Run("check", output: "copy"), primary: true);
            copy.ToolTip = "Check again and copy the path (Ctrl+C in the file list)";
            remove = ActionButton("Remove", () => _ = Run("remove"), "Remove reference");
            remove.ToolTip = "Remove this reference. The file stays in place.";
            batch = ActionButton("Add to Batch", () => _ = Run("check", output: "batch"));
            batch.ToolTip = "Check this WebP and add it to the conversion list in Agent. Review before publishing.";
            foreach (var button in new[] { copy, batch, check, remove })
            {
                button.Margin = new Thickness(0, 6, 6, 0);
                actions.Children.Add(button);
            }
            Place(body, actions, Dock.Bottom);
            selectedPath.TextTrimming = TextTrimming.CharacterEllipsis;
            selectedPath.Margin = new Thickness(1, 5, 1, 0);
            var selection = new DockPanel();
            preview = ActionButton("Preview", TogglePreview, "Preview image");
            preview.ToolTip = "Check and preview this image (Space in the file list)";
            Place(selection, preview, Dock.Right);
            selection.Children.Add(selectedPath);
            Place(body, selection, Dock.Bottom);

            files.SetResourceReference(StyleProperty, "LivingQueueList");
            AutomationProperties.SetName(files, "Shelf files");
            empty.TextAlignment = TextAlignment.Center;
            empty.Margin = new Thickness(12);
            var well = new Grid();
            well.ColumnDefinitions.Add(new ColumnDefinition());
            well.ColumnDefinitions.Add(imageColumn);
            well.Children.Add(files);
            well.Children.Add(empty);
            AutomationProperties.SetName(picture, "Selected image preview");
            picture.Margin = new Thickness(6, 4, 4, 4);
            RenderOptions.SetBitmapScalingMode(picture, BitmapScalingMode.HighQuality);
            Grid.SetColumn(picture, 1);
            well.Children.Add(picture);
            drop.Child = well;
            drop.Padding = new Thickness(4);
            drop.Margin = new Thickness(0, 8, 0, 0);
            drop.CornerRadius = new CornerRadius(10);
            drop.BorderThickness = new Thickness(1);
            drop.SetResourceReference(Border.BackgroundProperty, "LivingWell");
            drop.SetResourceReference(Border.BorderBrushProperty, "LivingLine");
            AutomationProperties.SetName(drop, "Drop local files");
            AutomationProperties.SetHelpText(drop, "Drop up to 16 local files into the selected collection.");
            body.Children.Add(drop);
            frame.Children.Add(body);
            var outline = new Border { Child = frame, BorderThickness = new Thickness(1) };
            outline.SetResourceReference(Border.BorderBrushProperty, "CaptionOutline");
            Content = outline;
            System.Windows.Shell.WindowChrome.SetWindowChrome(this, CreateCaptionChrome(43));
            StateChanged += (_, _) => frame.Margin = CaptionInset(WindowState == WindowState.Maximized);

            // Docking order differs from reading order. Keep the primary file
            // workflow together and reach the caption controls at the end.
            int order = 0;
            foreach (var control in new Control[] { collections, start, delete, name, save, cancel,
                keep, erase, filter, import, files, preview, copy, batch, check, remove,
                pin, mode, refresh, close }) control.TabIndex = order++;

            collections.SelectionChanged += (_, _) =>
            {
                if (!updating && collections.SelectedIndex >= 0)
                    SelectCollection(snapshot.Collections[collections.SelectedIndex]);
            };
            name.TextChanged += (_, _) => EnableActions();
            filter.TextChanged += (_, _) => { if (!updating) ShowFiles(Selected?.Id); };
            files.SelectionChanged += (_, _) =>
            {
                ClearPreview();
                if (previewing) active?.Cancel();
                if (active == null && Selected != null && browse.IsVisible) status.Text = DropHint();
                EnableActions();
            };
            files.PreviewKeyDown += (_, e) =>
            {
                if (Keyboard.Modifiers != ModifierKeys.None || e.IsRepeat || active != null) return;
                if ((e.Key == Key.Space || (e.Key == Key.Escape && picture.Source != null)) &&
                    preview.IsVisible && preview.IsEnabled)
                {
                    e.Handled = true;
                    TogglePreview();
                }
            };
            KeyDown += Shortcuts;
            files.PreviewMouseLeftButtonDown += StartGesture;
            files.PreviewMouseMove += DragFile;
            files.PreviewMouseLeftButtonUp += (_, _) => pressed = null;
            files.QueryContinueDrag += (_, e) =>
            {
                if (closed || Selected == null || Expired(Selected))
                {
                    e.Action = DragAction.Cancel;
                    e.Handled = true;
                }
            };
            Deactivated += (_, _) => pressed = null;
            drop.AllowDrop = AllowDrop = true;
            PreviewDragOver += DragOverShelf;
            PreviewDragLeave += (_, _) => drop.SetResourceReference(Border.BorderBrushProperty, "LivingLine");
            PreviewDrop += AddDrop;
            Drop += AddDrop;
            expiry.Tick += (_, _) => UpdateChecks();
            ContentRendered += (_, _) => FitScreen();
            Loaded += (_, _) => { expiry.Start(); _ = Run("list"); };
            Closed += (_, _) =>
            {
                closed = true;
                ClearPreview();
                expiry.Stop();
                active?.Cancel();
            };
            SizeView();
            Edit(browse);
        }

        public void FitScreen()
        {
            if (closed || !IsVisible || WindowState != WindowState.Normal) return;
            var bounds = Screen.FromHandle(new WindowInteropHelper(this).Handle).WorkingArea;
            var dpi = VisualTreeHelper.GetDpi(this);
            var position = PointToScreen(new Point());
            double w = bounds.Width / dpi.DpiScaleX, h = bounds.Height / dpi.DpiScaleY;
            MinWidth = Math.Min(344, w);
            MinHeight = Math.Min(compact ? 238 : 330, h);
            Width = Math.Min(Width, w);
            Height = Math.Min(Height, h);
            Left += Math.Max(bounds.Left - position.X,
                Math.Min(0, bounds.Right - position.X - Width * dpi.DpiScaleX)) / dpi.DpiScaleX;
            Top += Math.Max(bounds.Top - position.Y,
                Math.Min(0, bounds.Bottom - position.Y - Height * dpi.DpiScaleY)) / dpi.DpiScaleY;
        }

        void SizeView()
        {
            MinWidth = 344;
            MinHeight = compact ? 238 : 330;
            Width = compact ? 360 : expandedWidth;
            Height = compact ? 254 : expandedHeight;
            string label = compact ? "Expand" : "Compact";
            mode.Content = label;
            AutomationProperties.SetName(mode, label);
        }

        void ToggleSize()
        {
            if (WindowState != WindowState.Normal) WindowState = WindowState.Normal;
            if (!compact) { expandedWidth = Width; expandedHeight = Height; }
            compact = !compact;
            SizeView();
            if (browse.IsVisible)
            {
                filter.Clear();
                Edit(browse);
            }
            ShowFiles(Selected?.Id);
            FitScreen();
        }

        public bool OfferDownload(MediaQueueJob job)
        {
            if (closed || indexed != null || job?.Status != "verified" || (pending != null && pending.Id != job.Id)) return false;
            pending = job;
            if (compact) ToggleSize();
            download.Text = job.Name;
            download.ToolTip = $"{job.Name}\n{job.Width} × {job.Height} px · {job.Bytes:N0} bytes\nJob {job.Id}";
            if (active == null && browse.IsVisible) status.Text = DropHint();
            EnableActions();
            return true;
        }

        public bool OfferIndexed(IndexedOffer choice)
        {
            if (closed || choice == null || Offering) return false;
            indexed = choice;
            if (compact) ToggleSize();
            download.Text = System.IO.Path.GetFileName(choice.path);
            download.ToolTip = $"{choice.path}\n{choice.size_bytes:N0} bytes · generation {choice.generation}";
            accept.Content = "Hash and add";
            accept.ToolTip = "Read this local file and save its verified reference for up to 24 hours. The file stays in place.";
            AutomationProperties.SetName(accept, "Hash and add indexed file");
            AutomationProperties.SetName(download, "Pending indexed file");
            if (active == null && browse.IsVisible) status.Text = DropHint();
            EnableActions();
            return true;
        }

        void DismissDownload()
        {
            pending = null;
            indexed = null;
            accept.Content = "Add here";
            accept.ToolTip = null;
            AutomationProperties.SetName(accept, "Add download to collection");
            AutomationProperties.SetName(download, "Pending download");
            download.Text = "";
            download.ToolTip = null;
            if (browse.IsVisible) status.Text = DropHint();
            EnableActions();
        }

        string DropHint() => collection?.Items.Length == 32
            ? "Collection full. Remove a reference to make room."
            : indexed != null ? "Hash and add reads this file locally and keeps a reference for up to 24 hours."
            : pending != null ? "Choose a collection and select Add here to recheck this download."
            : "Drop up to 16 local files · 64 MiB each · 24 h maximum";

        void Edit(DockPanel panel)
        {
            ClearPreview();
            if (collection == null && snapshot != null) panel = create;
            browse.Visibility = panel == browse ? Visibility.Visible : Visibility.Collapsed;
            create.Visibility = panel == create ? Visibility.Visible : Visibility.Collapsed;
            confirm.Visibility = panel == confirm ? Visibility.Visible : Visibility.Collapsed;
            start.Visibility = delete.Visibility = compact ? Visibility.Collapsed : Visibility.Visible;
            actions.Visibility = collection != null && panel == browse ? Visibility.Visible : Visibility.Collapsed;
            cancel.Visibility = collection == null ? Visibility.Collapsed : Visibility.Visible;
            if (panel == create)
            {
                name.Clear();
                if (IsActive) name.Focus();
                status.Text = "Collections and references expire within 24 hours.";
            }
            else if (panel == confirm)
            {
                prompt.Text = $"Delete “{collection.Name}”?";
                prompt.ToolTip = prompt.Text;
                status.Text = "Only this collection and its references will be removed. Files stay in place.";
            }
            else status.Text = DropHint();
            EnableActions();
        }

        void EnableActions()
        {
            bool idle = active == null;
            mode.IsEnabled = idle && !Offering;
            refresh.IsEnabled = idle;
            incoming.Visibility = Offering ? Visibility.Visible : Visibility.Collapsed;
            incoming.IsEnabled = idle;
            tools.Visibility = collection != null && browse.Visibility == Visibility.Visible && !compact && !Offering
                ? Visibility.Visible : Visibility.Collapsed;
            accept.IsEnabled = idle && Offering && browse.Visibility == Visibility.Visible &&
                collection != null && collection.Items.Length < 32;
            browse.IsEnabled = create.IsEnabled = confirm.IsEnabled = tools.IsEnabled = idle && snapshot != null;
            start.IsEnabled = snapshot != null && snapshot.Collections.Length < 16;
            delete.IsEnabled = collection != null;
            save.IsEnabled = !String.IsNullOrWhiteSpace(name.Text);
            import.IsEnabled = collection != null && collection.Items.Length < 32;
            files.IsEnabled = browse.Visibility == Visibility.Visible;
            var item = Selected;
            remove.IsEnabled = idle && item != null;
            check.IsEnabled = copy.IsEnabled = remove.IsEnabled && !Expired(item);
            bool webp = item?.Kind == "file" && item.Path.EndsWith(".webp", StringComparison.OrdinalIgnoreCase);
            bool image = webp || (item != null && (item.Path.EndsWith(".png", StringComparison.OrdinalIgnoreCase) ||
                item.Path.EndsWith(".jpg", StringComparison.OrdinalIgnoreCase) ||
                item.Path.EndsWith(".jpeg", StringComparison.OrdinalIgnoreCase)));
            bool supported = image && item.Bytes is > 0 and <= 8388608;
            if (picture.Source != null && (!supported || Expired(item))) ClearPreview();
            preview.Visibility = image && !compact && browse.Visibility == Visibility.Visible
                ? Visibility.Visible : Visibility.Collapsed;
            preview.IsEnabled = supported && check.IsEnabled;
            preview.ToolTip = supported ? "Check and preview this image (Space in the file list)"
                : "Preview supports images from 1 byte to 8 MiB.";
            ToolTipService.SetShowOnDisabled(preview, true);
            batch.Visibility = webp ? Visibility.Visible : Visibility.Collapsed;
            batch.IsEnabled = webp && check.IsEnabled && item.Bytes is > 0 and <= 8388608;
            batch.Content = compact ? "Batch" : "Add to Batch";
            AutomationProperties.SetName(batch, "Add to Batch");
            selectedPath.Visibility = item == null || compact || browse.Visibility != Visibility.Visible
                ? Visibility.Collapsed : Visibility.Visible;
            selectedPath.Text = item?.Path ?? "";
            selectedPath.ToolTip = item?.Path;
        }

        void SelectCollection(ShelfCollection value, string item = null, bool resetFilter = true)
        {
            collection = value;
            collections.ToolTip = value?.Name;
            if (resetFilter) filter.Clear();
            Edit(browse);
            ShowFiles(item);
        }

        static bool Expired(ShelfItem item) => item.Expires <= BrowserUtcNow().ToUnixTimeMilliseconds();
        static DateTime Local(long milliseconds) => DateTimeOffset.FromUnixTimeMilliseconds(milliseconds).LocalDateTime;
        static string FileName(ShelfItem item) => item.Path.Substring(item.Path.LastIndexOf('\\') + 1);

        void ShowFiles(string selection)
        {
            files.Items.Clear();
            string query = filter.Text.Trim();
            var items = collection?.Items ?? Array.Empty<ShelfItem>();
            foreach (var item in items.Where(i => FileName(i).IndexOf(query, StringComparison.OrdinalIgnoreCase) >= 0)
                .OrderBy(FileName, StringComparer.CurrentCultureIgnoreCase))
            {
                var cell = new DockPanel();
                var result = Label("", 12);
                result.Margin = new Thickness(7, 0, 0, 0);
                Place(cell, result, Dock.Right);
                var title = Heading(FileName(item), 13);
                title.TextTrimming = TextTrimming.CharacterEllipsis;
                var text = new StackPanel();
                text.Children.Add(title);
                string source = item.Kind == "batch_png" ? "Batch PNG" : "Local";
                string detail = $"{source}  ·  {item.Bytes:N0} B  ·  Expires {Local(item.Expires):g}";
                if (!compact)
                {
                    var info = Label(detail, 12, "Sub");
                    info.TextTrimming = TextTrimming.CharacterEllipsis;
                    text.Children.Add(info);
                }
                cell.Children.Add(text);
                var row = new ListBoxItem { Content = cell, Tag = item, Padding = new Thickness(8, 5, 8, 5),
                    ToolTip = $"{item.Path}\n{detail}\nDrag to copy after a fresh check." };
                files.Items.Add(row);
                if (item.Id == selection) files.SelectedItem = row;
            }
            if (files.Items.Count != 0 && Selected == null) files.SelectedIndex = 0;
            if (Selected != null) files.ScrollIntoView(files.SelectedItem);
            empty.Visibility = files.Items.Count != 0 ? Visibility.Collapsed : Visibility.Visible;
            empty.Text = collection == null ? "Create a collection to keep local files together for up to 24 hours."
                : items.Length != 0 ? "No matching files. Clear the filter to see all references."
                : compact ? "Drop local files here" : "Drop local files here or import your last saved Batch.\nShelf keeps references. Files stay in place.";
            UpdateChecks();
        }

        void UpdateChecks()
        {
            foreach (ListBoxItem row in files.Items)
            {
                var item = (ShelfItem)row.Tag;
                var result = (TextBlock)((DockPanel)row.Content).Children[0];
                string state = Expired(item) ? "Expired" : lastCheck.TryGetValue(item.Id, out var value)
                    ? value : $"Saved {Local(item.Observed):t}";
                if (result.Text == state) continue;
                result.Text = state;
                result.SetResourceReference(TextBlock.ForegroundProperty, state == "Expired" || state == "Check failed"
                    ? "Text" : "Accent2");
                AutomationProperties.SetName(row, FileName(item) + " · " + state);
            }
            EnableActions();
        }

        void Shortcuts(object sender, KeyEventArgs e)
        {
            if (e.Key == Key.Escape && dragging) pressed = null;
            if (active != null || e.IsRepeat) return;
            if (e.Key == Key.F5 && Keyboard.Modifiers == ModifierKeys.None)
                _ = Run("list");
            else if (e.Key == Key.Escape && Keyboard.Modifiers == ModifierKeys.None &&
                collection != null && !browse.IsVisible) Edit(browse);
            else if (e.Key == Key.Escape && Keyboard.Modifiers == ModifierKeys.None && Offering) DismissDownload();
            else if (e.Key == Key.Enter && Keyboard.Modifiers == ModifierKeys.None &&
                name.IsKeyboardFocused && save.IsEnabled) _ = Run("create");
            else if (e.Key == Key.C && Keyboard.Modifiers == ModifierKeys.Control &&
                files.IsKeyboardFocusWithin && copy.IsEnabled) _ = Run("check", output: "copy");
            else return;
            e.Handled = true;
        }

        void ClearPreview()
        {
            if (picture.Source == null) return;
            picture.Source = null;
            picture.Visibility = Visibility.Collapsed;
            imageColumn.Width = new GridLength(0);
            preview.Content = "Preview";
            AutomationProperties.SetName(preview, "Preview image");
            status.Text = DropHint();
        }

        void TogglePreview()
        {
            if (picture.Source != null) ClearPreview();
            else if (active == null && preview.IsEnabled && preview.IsVisible) _ = Run("thumbnail");
        }

        async Task Run(string action, string[] paths = null, string output = null)
        {
            if (closed || active != null || (snapshot == null && action != "list")) return;
            var studio = (StudioWindow)Owner;
            ClearPreview();
            bool single = action is "check" or "remove" or "thumbnail";
            var item = single ? Selected : null;
            if (single && item == null) return;
            string id = action is "create" or "list" ? null : collection?.Id;
            string title = action == "create" ? name.Text.Trim() : null;
            long revision = action == "list" ? 0 : snapshot.Revision;
            using var timeout = new CancellationTokenSource(TimeSpan.FromMinutes(1));
            active = timeout;
            previewing = action == "thumbnail";
            EnableActions();
            status.Text = action switch
            {
                "list" => "Reading Shelf…",
                "import" => "Rechecking saved Batch results…",
                "add" => "Checking the dropped files…",
                "indexed" => "Checking the indexed selection and hashing the file…",
                "thumbnail" => "Checking the selected image…",
                "check" => output == "drag" ? "Checking file… Keep holding to drag." : "Checking file…",
                _ => "Updating collection…"
            };
            try
            {
                if (previewing)
                {
                    var result = await ShelfInventory.Preview(root, revision, id, item, timeout.Token);
                    if (closed) return;
                    timeout.Token.ThrowIfCancellationRequested();
                    if (Selected != item || collection?.Id != id || snapshot.Revision != revision || Expired(item))
                        throw new ShelfException("Selection changed. Choose Preview again.");
                    picture.Source = result.Bitmap;
                    picture.Visibility = Visibility.Visible;
                    imageColumn.Width = new GridLength(0.9, GridUnitType.Star);
                    preview.Content = "Hide";
                    AutomationProperties.SetName(preview, "Hide image preview");
                    lastCheck[item.Id] = $"Checked {DateTime.Now:T}";
                    status.Text = $"{result.Width} × {result.Height} px · Preview checked {DateTime.Now:T}";
                    studio.logs.Record(OperationalEvent.ShelfPreviewShown);
                    return;
                }
                var next = await ShelfInventory.Request(root, action, revision, id, item?.Id, title, paths, timeout.Token, pending, indexed);
                if (closed) return;
                timeout.Token.ThrowIfCancellationRequested();
                if (action == "check")
                {
                    var verified = next.Collections.FirstOrDefault(c => c.Id == id)?.Items
                        .FirstOrDefault(i => i.Id == item.Id && i.Path == item.Path);
                    if (verified == null || Expired(verified)) throw new InvalidOperationException();
                    studio.logs.Record(OperationalEvent.ShelfItemVerified);
                    lastCheck[item.Id] = $"Checked {DateTime.Now:T}";
                    status.Text = Selected?.Id == item.Id ? "File verified. Copying or dragging checks it again."
                        : "Previous selection verified. Check the current selection separately.";
                    if (output == "batch")
                    {
                        if (Selected?.Id != item.Id || collection?.Id != id || snapshot.Revision != revision)
                        {
                            status.Text = "Selection changed. Choose the file again.";
                            return;
                        }
                        var problem = studio.OfferShelfFile(verified, id, revision);
                        if (problem == null) Close();
                        else status.Text = problem;
                    }
                    else if (output != null) Transfer(verified, output);
                }
                else
                {
                    if (action is "media" or "indexed")
                    {
                        var updated = next.Collections.FirstOrDefault(c => c.Id == id);
                        var added = updated?.Items.Where(i => !collection.Items.Any(old => old.Id == i.Id)).ToArray();
                        if (added == null || added.Length != 1 || updated.Items.Length != collection.Items.Length + 1 ||
                            added[0].Kind != "file" || (action == "indexed"
                                ? added[0].Path != indexed.path || added[0].Bytes != indexed.size_bytes
                                : FileName(added[0]) != pending.Name || added[0].Bytes != pending.Bytes))
                            throw new ShelfException("Reference unconfirmed. Refresh Shelf before retrying.");
                        DismissDownload();
                        studio.logs.Record(action == "indexed" ? OperationalEvent.ShelfIndexedAdded : OperationalEvent.ShelfDownloadAdded);
                    }
                    else if (action != "list") studio.logs.Record(OperationalEvent.ShelfInventoryChanged);
                    Apply(next, action, title);
                }
            }
            catch (OperationCanceledException) when (previewing && !closed && Selected != item)
            {
                status.Text = DropHint();
            }
            catch (Exception error) when (error is ShelfException || BrowserCheckError(error) ||
                error is ExternalException or OverflowException or FormatException)
            {
                if (closed) return;
                studio.logs.Record(OperationalEvent.ShelfInventoryFailed);
                if (action == "check") lastCheck[item.Id] = "Check failed";
                status.Text = error is ShelfException ? error.Message :
                    "Could not confirm the result. Refresh Shelf and try again.";
            }
            finally
            {
                previewing = false;
                active = null;
                if (!closed) UpdateChecks();
            }
        }

        void Apply(ShelfInventory next, string action, string title)
        {
            string target = collection?.Id;
            string selected = Selected?.Id;
            if (action == "create")
                target = next.Collections.FirstOrDefault(c => c.Name == title)?.Id;
            if (action is "add" or "import" or "media" or "indexed")
                selected = next.Collections.FirstOrDefault(c => c.Id == target)?.Items
                    .FirstOrDefault(i => !collection.Items.Any(old => old.Id == i.Id))?.Id;
            snapshot = next;
            var live = new HashSet<string>(next.Collections.SelectMany(c => c.Items).Select(i => i.Id));
            foreach (string key in lastCheck.Keys.Where(k => !live.Contains(k)).ToArray()) lastCheck.Remove(key);
            updating = true;
            try
            {
                collections.ItemsSource = next.Collections.Select(c => c.Name).ToArray();
                var current = next.Collections.FirstOrDefault(c => c.Id == target) ?? next.Collections.FirstOrDefault();
                collections.SelectedIndex = current == null ? -1 : Array.IndexOf(next.Collections, current);
                SelectCollection(current, selected, current?.Id != collection?.Id || action is "add" or "import" or "media" or "indexed");
            }
            finally { updating = false; }
            status.Text = action switch
            {
                "remove" => "Reference removed. The file stays in place.",
                "drop" => "Collection deleted. Files stay in place.",
                "import" => "Saved Batch imported. Drag a file out to copy it.",
                "media" => "Download verified and added. The original stays in place.",
                "indexed" => "Indexed file checked and added. The original stays in place.",
                "add" => "Files added. Drag a file out to copy it.",
                _ => status.Text
            };
        }

        static bool TransferError(Exception error) => BrowserCheckError(error) || error is ExternalException;
        bool CanDrop(DragEventArgs e) => !closed && active == null && collection != null &&
            browse.IsVisible && (e.AllowedEffects & DragDropEffects.Copy) != 0 &&
            e.Data.GetDataPresent(DataFormats.FileDrop, false);

        void DragOverShelf(object sender, DragEventArgs e)
        {
            e.Handled = true;
            e.Effects = DragDropEffects.None;
            try { if (CanDrop(e)) e.Effects = DragDropEffects.Copy; }
            catch (Exception error) when (TransferError(error)) { status.Text = "Drop ordinary files from a local drive."; }
            drop.SetResourceReference(Border.BorderBrushProperty, e.Effects == DragDropEffects.Copy ? "Accent" : "LivingLine");
        }

        void AddDrop(object sender, DragEventArgs e)
        {
            e.Handled = true;
            e.Effects = DragDropEffects.None;
            drop.SetResourceReference(Border.BorderBrushProperty, "LivingLine");
            try
            {
                if (!CanDrop(e)) return;
                if (e.Data.GetData(DataFormats.FileDrop, false) is not string[] paths ||
                    paths.Length is < 1 or > 16 || paths.Length + collection.Items.Length > 32 ||
                    paths.Any(p => p == null || p.Length is < 4 or > 1024 || p[1] != ':' || p[2] != '\\' ||
                        p.Any(Char.IsControl)) || paths.Distinct(StringComparer.OrdinalIgnoreCase).Count() != paths.Length)
                {
                    status.Text = "Drop up to 16 distinct local files. Each collection holds 32.";
                    return;
                }
                // Acknowledge receipt of the selection only. The worker checks
                // the paths and publishes the new snapshot before we show it.
                e.Effects = DragDropEffects.Copy;
                _ = Run("add", (string[])paths.Clone());
            }
            catch (Exception error) when (TransferError(error)) { status.Text = "Could not read the drop. Try local files."; }
        }

        void StartGesture(object sender, MouseButtonEventArgs e)
        {
            pressed = active == null && e.OriginalSource is DependencyObject child
                ? ItemsControl.ContainerFromElement(files, child) as ListBoxItem : null;
            origin = e.GetPosition(files);
        }

        void DragFile(object sender, MouseEventArgs e)
        {
            if (dragging) { e.Handled = true; return; }
            if (pressed == null || e.LeftButton != MouseButtonState.Pressed ||
                !pressed.IsSelected || active != null || !check.IsEnabled) return;
            var delta = e.GetPosition(files) - origin;
            if (Math.Abs(delta.X) < SystemParameters.MinimumHorizontalDragDistance &&
                Math.Abs(delta.Y) < SystemParameters.MinimumVerticalDragDistance) return;
            e.Handled = true;
            dragging = true;
            _ = CheckDrag();
        }

        async Task CheckDrag()
        {
            try { await Run("check", output: "drag"); }
            finally { dragging = false; pressed = null; }
        }

        void Transfer(ShelfItem item, string output)
        {
            if (Selected?.Id != item.Id || Expired(item))
            {
                status.Text = "Selection changed or expired. Select a file and try again.";
                return;
            }
            try
            {
                if (output == "copy")
                {
                    Clipboard.SetText(item.Path);
                    status.Text = "Verified path copied.";
                    return;
                }
                // A new click after an early release must never start the old drag.
                if (!IsActive || pressed != files.SelectedItem || Mouse.LeftButton != MouseButtonState.Pressed)
                {
                    status.Text = "Drag canceled. Hold the mouse button until the check finishes.";
                    return;
                }
                var data = new DataObject();
                data.SetData(DataFormats.FileDrop, new[] { item.Path }, false);
                status.Text = "Drag to a destination to copy the file.";
                var effect = DragDrop.DoDragDrop(files, data, DragDropEffects.Copy);
                status.Text = effect == DragDropEffects.Copy ? "File handed to the destination." : "Drag canceled.";
            }
            catch (Exception error) when (TransferError(error))
            {
                status.Text = output == "copy" ? "Clipboard unavailable. Try Copy path again." : "Could not drag the file. Try Copy path.";
            }
        }
    }
}
