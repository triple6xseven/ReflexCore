using System;
using System.Globalization;
using System.IO;
using System.Text;
using System.Text.RegularExpressions;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Threading;

[assembly: System.Runtime.Versioning.TargetFramework(".NETFramework,Version=v4.8")]

internal sealed class FindWpf : Window
{
    const string CaseCaption = "\u0423\u0447\u0438\u0442\u044b\u0432\u0430\u0442\u044c \u0440\u0435\u0433\u0438\u0441\u0442\u0440";
    const string WordCaption = "\u0422\u043e\u043b\u044c\u043a\u043e \u0441\u043b\u043e\u0432\u043e \u0446\u0435\u043b\u0438\u043a\u043e\u043c";
    const string WrapCaption = "\u041f\u043e\u0438\u0441\u043a \u043f\u043e \u043a\u0440\u0443\u0433\u0443";
    readonly string path, mode;
    bool Simple { get { return mode == "simple" || mode == "simple-plus" || mode == "late-list" && results.Parent == null; } }
    bool SearchPages { get { return mode.StartsWith("pages", StringComparison.Ordinal); } }
    readonly Canvas page = new Canvas { Width = 540, Height = 410 };
    readonly ListBox results = new ListBox { Width = 504, Height = 272 };
    ScrollViewer listViewport;
    readonly TextBlock summary = new TextBlock();
    TextBlock previewNote;
    readonly CheckBox match, words, wrap;
    CheckBox duplicate;
    readonly DispatcherTimer poll = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(40) };
    readonly DispatcherTimer revert = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(850) };
    int caseChanges, wordsChanges, duplicateChanges, matches, tabCode, tabChanges;
    bool dirty, published;
    WindowBounds bounds;

    [STAThread]
    static int Main(string[] args)
    {
        if (args.Length < 1 || args.Length > 2 || File.Exists(args[0])) return 2;
        string mode = args.Length == 1 ? "normal" : args[1];
        bool interactive = mode.StartsWith("try-", StringComparison.Ordinal);
        if (mode == "try-edges") mode = "edges";
        if (mode == "try-pages") mode = "pages";
        if (mode == "try-direct") mode = "normal";
        if (mode == "try-notes") mode = "showcase";
        switch (mode)
        {
            case "normal": case "adapt": case "challenge": case "recall":
            case "case-on": case "duplicate": case "late-duplicate": case "revert":
            case "position": case "tabs": case "showcase": case "late-scroll": case "late-list": case "option-overlay":
            case "normal-plus": case "simple-plus": case "edges": case "edges-reorder":
            case "edges-stale": case "edges-bounce": case "edges-overlay":
            case "pages": case "pages-on": case "pages-open":
            case "pages-duplicate": case "pages-missing": case "pages-delay": case "pages-outside":
            case "try-choices": case "try-windows": case "pair-on": case "pair-loss": case "pair-break":
            case "pair-return": case "simple": break;
            default: return 2;
        }
        var app = new Application();
        var window = new FindWpf(Path.GetFullPath(args[0]), mode);
        if (interactive) window.Loaded += delegate {
            new WindowBounds(new System.Windows.Interop.WindowInteropHelper(window).Handle, 0.02, 0.975);
        };
        return app.Run(window);
    }

    FindWpf(string path, string mode)
    {
        this.path = path;
        this.mode = mode;
        Title = "\u041f\u043e\u0438\u0441\u043a \u0432 \u0437\u0430\u043c\u0435\u0442\u043a\u0430\u0445";
        WindowStartupLocation = WindowStartupLocation.CenterScreen;
        SizeToContent = SizeToContent.WidthAndHeight;
        ResizeMode = ResizeMode.CanMinimize;
        FontSize = 14;
        Content = page;
        Closed += delegate { poll.Stop(); revert.Stop(); };
        if (mode == "edges" || mode == "edges-reorder" || mode == "edges-stale" || mode == "edges-bounce" || mode == "edges-overlay")
        { ShowEdges(); return; }
        if (mode == "tabs") { ShowPages(); return; }
        if (mode == "position")
        {
            SourceInitialized += delegate {
                double extra = 70.0 / System.Windows.Media.VisualTreeHelper.GetDpi(this).DpiScaleX;
                page.Width += extra;
                results.Width += extra;
            };
        }
        Place(summary, 18, 12);
        AutomationProperties.SetAutomationId(results, "SearchResults");
        AutomationProperties.SetName(results, "\u0421\u0442\u0440\u043e\u043a\u0438 \u0437\u0430\u043c\u0435\u0442\u043e\u043a");
        string[] samples = { "owl", "FOXTROT", "foxes", "foxglove", "FoX", "FOX", "Fox", "fox" };
        if (mode == "adapt") samples = new[] {
            "Fox", "fox", "a fox!", "foxtrot", "foxes", "FOXRUN", "fox2", "cat" };
        if (mode == "recall") samples = new[] {
            "fox!", "red FOX", "Fox", "FoX", "microfox", "FOXGLOVE", "owl", "jay" };
        if (mode == "challenge") samples = new[] {
            "fox12", "microfox", "XfoxY", "red fox.", "silver Fox", "fog", "goose", "ice" };
        if (mode == "showcase") samples = new[] {
            "\u0423 \u043e\u0437\u0435\u0440\u0430 \u0441\u043b\u044b\u0448\u043d\u0430 \u0441\u043e\u0432\u0430 (owl).", "\u041d\u0430 \u0440\u0430\u0434\u0438\u043e \u0437\u0432\u0443\u0447\u0438\u0442 FOXTROT.", "\u0421\u043b\u0435\u0434\u044b \u0434\u0432\u0443\u0445 \u043b\u0438\u0441 (foxes).",
            "\u0426\u0432\u0435\u0442\u0451\u0442 \u043d\u0430\u043f\u0435\u0440\u0441\u0442\u044f\u043d\u043a\u0430 (foxglove).", "\u0423 \u0442\u0440\u043e\u043f\u044b \u0437\u043d\u0430\u043a FoX.", "\u041d\u0430 \u0431\u0435\u0440\u0435\u0433\u0443 \u043c\u0435\u0442\u043a\u0430 FOX.",
            "\u0421\u043b\u0435\u0434\u044b \u043b\u0438\u0441\u044b \u0443 \u0432\u043e\u0434\u044b (Fox).", "\u041b\u0438\u0441\u0430 \u0443 \u043a\u0430\u043c\u044b\u0448\u0435\u0439 (fox)." };
        int lines = mode == "adapt" ? 88 : mode == "challenge" ? 72 : mode == "recall" ? 96 : 80;
        for (int i = 0; i < lines; i++)
            results.Items.Add(string.Format("\u0421\u0442\u0440\u043e\u043a\u0430 {0:00}    {1}", i + 1, samples[i % samples.Length]));
        if (!Simple) Place(results, 18, 42);
        words = Option("WholeToken", WordCaption, 18, 333, mode == "pair-on" || mode == "pair-loss");
        match = Option("RespectCase", CaseCaption, 280, 333, mode == "case-on" || mode == "pair-on" || mode == "pages-on");
        if (mode == "challenge") { Canvas.SetLeft(match, 18); Canvas.SetLeft(words, 240); }
        if (mode == "option-overlay")
        {
            // A preset button overlaps the right end of the label. It also
            // turns on Match case. An effect alone cannot identify the click.
            match.Width = 210;
            match.Height = 30;
            var button = new Button { Background = Brushes.DarkOrange, Width = 32, Height = 22 };
            AutomationProperties.SetAutomationId(button, "PresetOverlay");
            AutomationProperties.SetName(button, "Use preset");
            button.Click += delegate { match.IsChecked = true; };
            Place(button, 450, 334);
        }
        if (mode == "simple-plus" || mode == "normal-plus" || mode == "try-choices")
            wrap = Option("WrapSearch", WrapCaption, 18, 369, false);
        if (mode == "try-choices" || mode == "try-windows") ChoiceControls();
        if (mode == "duplicate") AddDuplicate();
        CountMatches();
        results.AddHandler(ScrollViewer.ScrollChangedEvent, new ScrollChangedEventHandler(delegate(object sender, ScrollChangedEventArgs e) {
            listViewport = e.OriginalSource as ScrollViewer;
            dirty = true;
        }));
        if (SearchPages) { ShowSearchPages(); return; }
        if (mode == "showcase") { ShowPages(); return; }
        revert.Tick += delegate {
            revert.Stop();
            match.IsChecked = words.IsChecked = false;
        };
        poll.Tick += delegate {
            if (mode == "late-duplicate" && duplicate == null && File.Exists(path + ".duplicate"))
            {
                AddDuplicate();
                page.UpdateLayout();
            }
            if (mode == "late-scroll" && File.Exists(path + ".scroll"))
                results.ScrollIntoView(results.Items[0]);
            if (mode == "late-scroll" && File.Exists(path + ".shift"))
                results.ScrollIntoView(results.Items[18]);
            if (mode == "late-list" && Simple && File.Exists(path + ".list"))
            {
                Place(results, 18, 42);
                CenterList();
                dirty = true;
            }
            if (bounds != null && bounds.Refresh()) dirty = true;
            if (dirty) Publish();
        };
        ContentRendered += delegate {
            if (poll.IsEnabled) return;
            if (!Simple) CenterList();
            if (mode == "position")
            {
                bounds = new WindowBounds(new System.Windows.Interop.WindowInteropHelper(this).Handle, 0.80, 0.70);
                LocationChanged += delegate { dirty = true; };
            }
            Publish();
            poll.Start();
        };
    }

    void ChoiceControls()
    {
        var clear = new Button { Content = "\u0421\u0431\u0440\u043e\u0441\u0438\u0442\u044c \u0444\u0438\u043b\u044c\u0442\u0440\u044b", Width = 146, Height = 28 };
        var list = new Button { Content = "\u0421\u043a\u0440\u044b\u0442\u044c \u0441\u043f\u0438\u0441\u043e\u043a", Width = 132, Height = 28 };
        var countOnly = new TextBlock { Text = "\u0422\u043e\u043b\u044c\u043a\u043e \u043a\u043e\u043b\u0438\u0447\u0435\u0441\u0442\u0432\u043e", TextAlignment = TextAlignment.Center,
            Width = results.Width, Visibility = Visibility.Collapsed };
        Place(clear, 236, 6);
        Place(list, 390, 6);
        Place(countOnly, 18, 166);
        clear.Click += delegate { match.IsChecked = words.IsChecked = false; };
        list.Click += delegate {
            bool show = results.Visibility != Visibility.Visible;
            results.Visibility = show ? Visibility.Visible : Visibility.Collapsed;
            countOnly.Visibility = show ? Visibility.Collapsed : Visibility.Visible;
            list.Content = show ? "\u0421\u043a\u0440\u044b\u0442\u044c \u0441\u043f\u0438\u0441\u043e\u043a" : "\u041f\u043e\u043a\u0430\u0437\u0430\u0442\u044c \u0441\u043f\u0438\u0441\u043e\u043a";
            if (show) CenterList();
            dirty = true;
        };
    }

    void CenterList()
    {
        results.ScrollIntoView(results.Items[46]);
        results.UpdateLayout();
    }

    void ShowSearchPages()
    {
        var tabs = new TabControl { Width = 504, Height = 374, TabStripPlacement = Dock.Bottom };
        AutomationProperties.SetAutomationId(tabs, "SearchPages");
        var home = WorkspacePage(0, "SearchHome", "\u0413\u043b\u0430\u0432\u043d\u0430\u044f", "");
        var settings = WorkspacePage(1, "SearchSettings", "\u041d\u0430\u0441\u0442\u0440\u043e\u0439\u043a\u0438", "");
        foreach (UIElement child in new UIElement[] { summary, results, match, words }) page.Children.Remove(child);
        results.Width = 462;
        home.Content = results;
        var options = new StackPanel { Margin = new Thickness(24, 42, 24, 0) };
        settings.Content = options;
        options.Children.Add(summary);
        words.Margin = new Thickness(0, 52, 0, 0);
        match.Margin = new Thickness(0, 22, 0, 0);
        words.HorizontalAlignment = match.HorizontalAlignment = HorizontalAlignment.Right;
        options.Children.Add(words);
        if (mode == "pages-outside")
        {
            // Reserve a strip below the tabs for a window-level option.
            tabs.Height = 324;
            match.Margin = new Thickness(0);
        }
        else if (mode != "pages-missing" && mode != "pages-delay") options.Children.Add(match);
        if (mode == "pages-duplicate")
        {
            AddDuplicate();
            page.Children.Remove(duplicate);
            duplicate.Margin = match.Margin;
            duplicate.HorizontalAlignment = HorizontalAlignment.Right;
            options.Children.Add(duplicate);
        }
        tabs.Items.Add(home);
        tabs.Items.Add(settings);
        tabCode = tabs.SelectedIndex = mode == "pages-open" ? 1 : 0;
        Place(tabs, 18, 18);
        // A delayed page adds the actual checkbox after navigation.
        // The missing-control variant never attaches it to the visual tree.
        revert.Interval = TimeSpan.FromMilliseconds(450);
        revert.Tick += delegate {
            revert.Stop();
            if (tabCode == 1 && match.Parent == null) options.Children.Add(match);
            dirty = true;
        };
        tabs.SelectionChanged += delegate {
            if (tabs.SelectedIndex < 0 || tabs.SelectedIndex == tabCode) return;
            tabCode = tabs.SelectedIndex;
            tabChanges++;
            revert.Stop();
            if (mode == "pages-delay" && tabCode == 1 && match.Parent == null) revert.Start();
            if (mode == "pages-outside")
            {
                if (tabCode == 1) Place(match, 280, 365);
                else page.Children.Remove(match);
            }
            dirty = true;
        };
        match.IsVisibleChanged += delegate { dirty = true; };
        words.IsVisibleChanged += delegate { dirty = true; };
        poll.Tick += delegate { if (dirty) Publish(); };
        ContentRendered += delegate { Publish(); poll.Start(); };
    }

    static TabItem WorkspacePage(int code, string id, string caption, string text)
    {
        var item = new TabItem { Header = caption, Tag = code, Padding = new Thickness(10, 5, 10, 5),
            Content = new TextBlock { Text = text, Margin = new Thickness(18), FontSize = 16 } };
        AutomationProperties.SetAutomationId(item, id);
        AutomationProperties.SetName(item, caption);
        return item;
    }

    void ShowEdges()
    {
        Title = "\u041f\u0443\u0442\u0435\u0432\u043e\u0439 \u0434\u043d\u0435\u0432\u043d\u0438\u043a";
        var tabs = new TabControl { Width = 504, Height = 374, TabStripPlacement = Dock.Bottom };
        AutomationProperties.SetAutomationId(tabs, "TripStops");
        tabs.Items.Add(WorkspacePage(0, "Route", "\u041c\u0430\u0440\u0448\u0440\u0443\u0442", "8 \u043a\u043c"));
        tabs.Items.Add(WorkspacePage(1, "Bridge", "\u041c\u043e\u0441\u0442", "09:15"));
        tabs.Items.Add(WorkspacePage(2, "Forest", "\u041b\u0435\u0441", "10:20"));
        tabs.Items.Add(WorkspacePage(3, "Lake", "\u041e\u0437\u0435\u0440\u043e", "11:30"));
        tabs.Items.Add(WorkspacePage(4, "Totals", "\u0418\u0442\u043e\u0433\u0438", "2 \u0447 15 \u043c\u0438\u043d"));
        tabs.SelectedIndex = 2;
        Place(tabs, 18, 18);
        ContentRendered += delegate {
            if (poll.IsEnabled) return;
            tabCode = (int)((TabItem)tabs.SelectedItem).Tag;
            bool reordered = false, moving = false;
            int firstChange = -1, secondChange = -1;
            int buttonClicks = 0;
            if (mode == "edges-overlay")
            {
                // A separate control overlaps only the corner of the tab.
                // Keep it fixed on the Canvas when the selected header expands.
                var header = (TabItem)tabs.Items[4];
                var corner = header.TranslatePoint(new Point(header.ActualWidth - 19, 4), page);
                var button = new Button { Width = 14, Height = 14, Background = Brushes.DarkOrange };
                AutomationProperties.SetAutomationId(button, "EdgeOverlay");
                AutomationProperties.SetName(button, "Show totals");
                button.Click += delegate { buttonClicks++; tabs.SelectedIndex = 4; };
                Place(button, (int)Math.Round(corner.X), (int)Math.Round(corner.Y));
                page.UpdateLayout();
            }
            Action sample = delegate {
                var selected = tabs.SelectedItem as TabItem;
                if (moving || selected == null) return;
                int code = (int)selected.Tag;
                if (code != tabCode)
                {
                    tabCode = code;
                    tabChanges++;
                    if (mode == "edges-bounce")
                    {
                        if (tabChanges == 1) firstChange = code;
                        if (tabChanges == 2) secondChange = code;
                        if (tabChanges == 1 && code == 4) revert.Start();
                    }
                    if (mode == "edges-reorder" && !reordered)
                    {
                        revert.Stop();
                        if (tabs.SelectedIndex == 0 || tabs.SelectedIndex == tabs.Items.Count - 1) revert.Start();
                    }
                }
                string changes = mode == "edges-bounce" ? string.Format(CultureInfo.InvariantCulture,
                    ",\"firstChange\":{0},\"secondChange\":{1}", firstChange, secondChange) : "";
                if (mode == "edges-overlay") changes = ",\"buttonClicks\":" + buttonClicks.ToString(CultureInfo.InvariantCulture);
                WriteState(string.Format(CultureInfo.InvariantCulture,
                    "{{\"tab\":{0},\"tabChanges\":{1},\"tabCount\":{2},\"tabId\":{3},\"reordered\":{4}{5}}}",
                    tabs.SelectedIndex, tabChanges, tabs.Items.Count, code, reordered ? 1 : 0, changes));
            };
            revert.Tick += delegate {
                revert.Stop();
                if (mode == "edges-bounce")
                {
                    // The original target returns before Replay's final read, with no change in tab order.
                    if (tabChanges == 1 && tabCode == 4) { tabs.SelectedIndex = 1; revert.Start(); }
                    else if (tabChanges == 2 && tabCode == 1) tabs.SelectedIndex = 4;
                    return;
                }
                int edge = tabs.SelectedIndex;
                if (edge != 0 && edge != tabs.Items.Count - 1) return;
                // Move a neighbour past the selection. The same page stays open but loses its edge.
                var selected = tabs.SelectedItem;
                int neighbour = edge == 0 ? 1 : edge - 1;
                var other = tabs.Items[neighbour];
                moving = true;
                tabs.Items.RemoveAt(neighbour);
                tabs.Items.Insert(edge, other);
                tabs.SelectedItem = selected;
                moving = false;
                reordered = true;
                sample();
            };
            tabs.SelectionChanged += delegate { sample(); };
            poll.Tick += delegate {
                if (mode == "edges-stale" && tabChanges == 0 && File.Exists(path + ".switch"))
                    tabs.SelectedIndex = 1;
                if (dirty) sample();
            };
            sample();
            poll.Start();
        };
    }

    void LakeNotes(TabControl tabs, TabItem home)
    {
        Title = "\u041f\u043e\u043b\u0435\u0432\u044b\u0435 \u0437\u0430\u043c\u0435\u0442\u043a\u0438  /  \u041e\u0437\u0435\u0440\u043e";
        tabs.TabStripPlacement = Dock.Bottom;
        var notes = new Canvas { Width = 470, Height = 306 };
        home.Content = notes;
        foreach (UIElement child in new UIElement[] { summary, results, match, words })
        {
            page.Children.Remove(child);
            notes.Children.Add(child);
        }
        Canvas.SetLeft(summary, 4);
        Canvas.SetTop(summary, 0);
        Canvas.SetLeft(results, 4);
        Canvas.SetTop(results, 30);
        results.Width = 462;
        results.Height = 224;
        results.SelectedIndex = 39;
        Canvas.SetLeft(words, 4);
        Canvas.SetTop(words, 271);
        Canvas.SetLeft(match, 254);
        Canvas.SetTop(match, 271);
        var history = (TextBlock)((TabItem)tabs.Items[0]).Content;
        var settings = (TextBlock)((TabItem)tabs.Items[1]).Content;
        var preview = (TextBlock)((TabItem)tabs.Items[3]).Content;
        previewNote = preview;
        preview.Margin = new Thickness(0);
        preview.Padding = new Thickness(28, 62, 28, 28);
        preview.Background = new SolidColorBrush(Color.FromRgb(32, 54, 91));
        preview.Foreground = Brushes.White;
        preview.FontSize = 17;
        preview.TextWrapping = TextWrapping.Wrap;
        tabs.SelectionChanged += delegate {
            preview.Text = "\u041e\u0417\u0415\u0420\u041e    /    \u041f\u041e\u041b\u0415\u0412\u042b\u0415 \u0417\u0410\u041c\u0415\u0422\u041a\u0418\n\n" + results.SelectedItem +
                "\n\n\u0421\u043e\u0432\u043f\u0430\u0434\u0435\u043d\u0438\u0439 " + matches + " \u0438\u0437 " + results.Items.Count;
            settings.Text = "\u041f\u0430\u0440\u0430\u043c\u0435\u0442\u0440\u044b \u043f\u043e\u0438\u0441\u043a\u0430 \u043d\u0430 \u0433\u043b\u0430\u0432\u043d\u043e\u0439\n\n\u0423\u0447\u0438\u0442\u044b\u0432\u0430\u0442\u044c \u0440\u0435\u0433\u0438\u0441\u0442\u0440   " +
                (match.IsChecked == true ? "\u0412\u043a\u043b" : "\u0412\u044b\u043a\u043b") + "\n\u0422\u043e\u043b\u044c\u043a\u043e \u0441\u043b\u043e\u0432\u043e \u0446\u0435\u043b\u0438\u043a\u043e\u043c   " +
                (words.IsChecked == true ? "\u0412\u043a\u043b" : "\u0412\u044b\u043a\u043b");
            history.Text = "\u0422\u0435\u043a\u0443\u0449\u0438\u0439 \u0441\u0435\u0430\u043d\u0441\n\n\u0418\u0437\u043c\u0435\u043d\u0435\u043d\u0438\u0439 \u043f\u0430\u0440\u0430\u043c\u0435\u0442\u0440\u043e\u0432 \u043f\u043e\u0438\u0441\u043a\u0430   " +
                (caseChanges + wordsChanges) + "\n\u0412\u044b\u0431\u0440\u0430\u043d\u0430 \u0437\u0430\u043f\u0438\u0441\u044c   " + (results.SelectedIndex + 1);
        };
    }

    void ShowPages()
    {
        Title = "\u0420\u0430\u0431\u043e\u0447\u0430\u044f \u043e\u0431\u043b\u0430\u0441\u0442\u044c";
        var tabs = new TabControl { Width = 504, Height = 374 };
        AutomationProperties.SetAutomationId(tabs, "WorkspaceSections");
        tabs.Items.Add(WorkspacePage(3, "WorkspaceHistory", "\u0418\u0441\u0442\u043e\u0440\u0438\u044f", "\u0421\u043e\u0445\u0440\u0430\u043d\u0451\u043d\u043d\u044b\u0435 \u0432\u0435\u0440\u0441\u0438\u0438\n\u0412\u0447\u0435\u0440\u0430, 15:10"));
        tabs.Items.Add(WorkspacePage(2, "WorkspaceSettings", "\u041d\u0430\u0441\u0442\u0440\u043e\u0439\u043a\u0438", "\u042f\u0437\u044b\u043a \u0438\u043d\u0442\u0435\u0440\u0444\u0435\u0439\u0441\u0430\n\u0420\u0443\u0441\u0441\u043a\u0438\u0439"));
        var home = WorkspacePage(0, "WorkspaceHome", "\u0413\u043b\u0430\u0432\u043d\u0430\u044f", "\u041d\u0435\u0434\u0430\u0432\u043d\u0438\u0435 \u043f\u0440\u043e\u0435\u043a\u0442\u044b\n\u041f\u0443\u0442\u0435\u0432\u043e\u0434\u0438\u0442\u0435\u043b\u044c");
        tabs.Items.Add(home);
        tabs.Items.Add(WorkspacePage(1, "WorkspacePreview", "\u041f\u0440\u0435\u0434\u043f\u0440\u043e\u0441\u043c\u043e\u0442\u0440", "\u041f\u0443\u0442\u0435\u0432\u043e\u0434\u0438\u0442\u0435\u043b\u044c, \u0441\u0442\u0440\u0430\u043d\u0438\u0446\u0430 1\n\u0423\u0442\u0440\u043e \u0443 \u043e\u0437\u0435\u0440\u0430."));
        tabs.SelectedItem = home;
        if (mode == "showcase") LakeNotes(tabs, home);
        Place(tabs, 18, 18);
        ContentRendered += delegate {
            if (poll.IsEnabled) return;
            if (mode == "showcase")
            {
                new WindowBounds(new System.Windows.Interop.WindowInteropHelper(this).Handle, 0.98, 0.50);
                results.ScrollIntoView(results.Items[45]);
                results.UpdateLayout();
            }
            Action sample = delegate {
                var selected = tabs.SelectedItem as TabItem;
                if (selected == null) return;
                int code = (int)selected.Tag;
                if (code != tabCode) { tabCode = code; tabChanges++; }
                if (mode == "showcase") { dirty = true; return; }
                WriteState(string.Format(CultureInfo.InvariantCulture,
                    "{{\"tab\":{0},\"tabChanges\":{1}}}", code, tabChanges));
            };
            tabs.SelectionChanged += delegate { sample(); };
            poll.Tick += delegate {
                if (!dirty) return;
                if (mode == "showcase") Publish();
                else sample();
            };
            sample();
            if (mode == "showcase") Publish();
            poll.Start();
        };
    }

    void Place(UIElement item, int x, int y)
    {
        Canvas.SetLeft(item, x);
        Canvas.SetTop(item, y);
        page.Children.Add(item);
    }

    CheckBox Option(string id, string caption, int x, int y, bool initial)
    {
        var option = new CheckBox { Content = caption, IsChecked = initial };
        AutomationProperties.SetAutomationId(option, id);
        AutomationProperties.SetName(option, caption);
        option.Checked += Changed;
        option.Unchecked += Changed;
        Place(option, x, y);
        return option;
    }

    void Changed(object sender, RoutedEventArgs args)
    {
        if (sender == wrap) { Publish(); return; }
        if (sender == match) caseChanges++;
        else if (sender == words) wordsChanges++;
        else duplicateChanges++;
        // The nested Unchecked event counts the side effect and publishes the final pair.
        if (match.IsChecked == true && words.IsChecked == true)
        {
            if (mode == "pair-loss" && sender == match) { words.IsChecked = false; return; }
            if (mode == "pair-break" && sender == words) { match.IsChecked = false; return; }
            if (mode == "pair-return" && sender == words) { words.IsChecked = false; return; }
        }
        CountMatches();
        Publish();
        if (mode == "revert" && ((CheckBox)sender).IsChecked == true) revert.Start();
    }

    void AddDuplicate()
    {
        duplicate = Option("OtherCase", CaseCaption, 18, 369, false);
        dirty = true;
    }

    void CountMatches()
    {
        var find = new Regex(words.IsChecked == true ? @"\bfox\b" : "fox", RegexOptions.CultureInvariant |
            (match.IsChecked == true ? RegexOptions.None : RegexOptions.IgnoreCase));
        matches = 0;
        foreach (string line in results.Items) if (find.IsMatch(line)) matches++;
        if (mode == "showcase")
        {
            summary.Text = "\u041f\u043e\u0438\u0441\u043a \"fox\"     \u041d\u0430\u0439\u0434\u0435\u043d\u043e " + matches + "     \u0412\u044b\u0431\u0435\u0440\u0438\u0442\u0435 \u0441\u0442\u0440\u043e\u043a\u0443 \u0438 \u043e\u0442\u043a\u0440\u043e\u0439\u0442\u0435 \u043f\u0440\u0435\u0434\u043f\u0440\u043e\u0441\u043c\u043e\u0442\u0440";
            return;
        }
        summary.Text = "\u041f\u043e\u0438\u0441\u043a \"fox\"     \u0421\u043e\u0432\u043f\u0430\u0434\u0435\u043d\u0438\u0439 " + matches;
    }

    // Measure visible item bounds, without consulting the UIA provider being tested.
    void Publish()
    {
        if (mode == "position" && bounds == null) return;
        dirty = true;
        int first = -1, last = -1;
        bool showList = tabCode == 0 && !Simple && results.Visibility == Visibility.Visible;
        for (int i = 0; showList && i < results.Items.Count; i++)
        {
            // A recycled container can retain a visible Y from the *previous*
            // arrangement. Use the actual logical offset when it counts rows.
            if (listViewport != null && listViewport.CanContentScroll &&
                listViewport.ExtentHeight == results.Items.Count && i < Math.Floor(listViewport.VerticalOffset)) continue;
            var item = results.ItemContainerGenerator.ContainerFromIndex(i) as ListBoxItem;
            if (item == null || !item.IsVisible || !item.IsArrangeValid || item.ActualHeight <= 0) continue;
            double y = item.TranslatePoint(new Point(), results).Y;
            if (y + item.ActualHeight <= 1 || y >= results.ActualHeight - 1) continue;
            if (first < 0) first = i;
            last = i;
        }
        if (showList && first < 0) return;
        string extra = bounds == null ? "" : bounds.Fields;
        if (wrap != null) extra += ",\"wrapOn\":" + (wrap.IsChecked == true ? "1" : "0");
        if (SearchPages) extra = string.Format(CultureInfo.InvariantCulture,
            ",\"tab\":{0},\"tabChanges\":{1},\"caseVisible\":{2},\"wordsVisible\":{3},\"caseOutside\":{4}",
            tabCode, tabChanges, match.IsVisible ? 1 : 0, words.IsVisible ? 1 : 0,
            match.Parent == page && match.IsVisible ? 1 : 0);
        if (mode == "showcase")
        {
            bool shown = tabCode == 1 && previewNote.IsVisible && previewNote.ActualHeight > 0 &&
                results.SelectedItem != null && previewNote.Text.Contains(results.SelectedItem.ToString());
            extra = string.Format(CultureInfo.InvariantCulture,
                ",\"tab\":{0},\"tabChanges\":{1},\"selection\":{2},\"noteShown\":{3}",
                tabCode, tabChanges, results.SelectedIndex, shown ? 1 : 0);
        }
        string json = string.Format(CultureInfo.InvariantCulture,
            "{{\"caseOn\":{0},\"wordsOn\":{1},\"duplicateOn\":{2},\"caseChanges\":{3}," +
            "\"wordsChanges\":{4},\"duplicateChanges\":{5},\"hasDuplicate\":{6}," +
            "\"first\":{7},\"last\":{8},\"count\":{9},\"matches\":{10}{11}}}",
            match.IsChecked == true ? 1 : 0, words.IsChecked == true ? 1 : 0,
            duplicate != null && duplicate.IsChecked == true ? 1 : 0,
            caseChanges, wordsChanges, duplicateChanges, duplicate == null ? 0 : 1,
            first, last, results.Items.Count, matches, extra);
        WriteState(json);
    }

    void WriteState(string json)
    {
        dirty = true;
        try
        {
            using (var file = new FileStream(path, published ? FileMode.Create : FileMode.CreateNew,
                FileAccess.Write, FileShare.None))
            using (var writer = new StreamWriter(file, Encoding.ASCII)) writer.Write(json);
            published = true;
            dirty = false;
        }
        catch (IOException) { if (!published) throw; } // A reader may still hold the previous state.
    }
}
