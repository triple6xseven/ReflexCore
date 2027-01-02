using System;
using System.Drawing;
using System.Globalization;
using System.IO;
using System.Text;
using System.Text.RegularExpressions;
using System.Windows.Forms;

[assembly: System.Runtime.Versioning.TargetFramework(".NETFramework,Version=v4.8")]

internal sealed class FindForms : Form
{
    readonly string path, mode;
    bool Simple { get { return mode == "simple" || mode == "simple-on" || mode == "simple-plus" || mode == "simple-wrap"; } }
    bool SearchPages { get { return mode == "pages" || mode == "pages-on" || mode == "pages-open"; } }
    readonly Label summary = new Label();
    readonly ListBox results = new ListBox();
    readonly CheckBox match, words, wrap;
    CheckBox duplicate;
    readonly Timer poll = new Timer { Interval = 40 };
    readonly Timer revert = new Timer { Interval = 100 };
    int caseChanges, wordsChanges, duplicateChanges, matches, tabCode, tabChanges, deactivations;
    string previous;
    WindowBounds bounds;

    [STAThread]
    static int Main(string[] args)
    {
        if (args.Length < 1 || args.Length > 2 || File.Exists(args[0])) return 2;
        string mode = args.Length == 1 ? "normal" : args[1];
        if (mode == "try-windows" || mode == "native")
        {
            Application.EnableVisualStyles();
            using (var owner = new WindowsFind(Path.GetFullPath(args[0]), mode == "native")) Application.Run(owner);
            return 0;
        }
        bool interactive = mode.StartsWith("try-", StringComparison.Ordinal);
        if (mode == "try-edges") mode = "edges";
        if (mode == "try-pages") mode = "pages";
        if (mode == "try-notes") mode = "showcase";
        switch (mode)
        {
            case "normal": case "retain": case "recall": case "case-on": case "duplicate": case "late-duplicate": case "revert":
            case "list-start": case "list-end":
            case "normal-plus": case "simple-plus": case "normal-wrap": case "simple-wrap": case "edges":
            case "pages": case "pages-on": case "pages-open":
            case "try-choices": case "position": case "tabs": case "showcase": case "pair-on": case "simple": case "simple-on": break;
            case "sibling": if (File.Exists(args[0] + ".sibling")) return 2; break;
            default: return 2;
        }
        Application.EnableVisualStyles();
        var first = new FindForms(Path.GetFullPath(args[0]), mode);
        // Keep both notebooks visible beside Replay on a full-height desktop.
        if (interactive) first.Shown += delegate { new WindowBounds(first.Handle, 0.02, 0.025); };
        if (mode == "sibling")
        {
            using (var second = new FindForms(first.path + ".sibling", mode, true))
            {
                second.FormClosed += delegate { first.Close(); };
                second.Show();
                Application.Run(first);
            }
        }
        else Application.Run(first);
        return 0;
    }

    FindForms(string path, string mode, bool sibling = false)
    {
        this.path = path;
        this.mode = mode;
        Text = "Find in notes";
        StartPosition = FormStartPosition.CenterScreen;
        FormBorderStyle = FormBorderStyle.FixedSingle;
        MaximizeBox = false;
        ClientSize = new Size(540, 410);
        Font = new Font("Segoe UI", 10);
        FormClosed += delegate { poll.Dispose(); revert.Dispose(); };
        if (mode == "edges") { ShowEdges(); return; }
        if (mode == "tabs") { ShowPages(); return; }
        summary.SetBounds(18, 12, 500, 26);
        Controls.Add(summary);
        match = Option("caseFlag", "Match case", 18, mode == "case-on" || mode == "pair-on" || mode == "simple-on" || mode == "pages-on");
        words = Option("wordFlag", "Whole words only", 170, mode == "pair-on");
        bool wrapping = mode == "simple-wrap" || mode == "normal-wrap";
        if (mode == "simple-plus" || mode == "normal-plus" || wrapping)
            wrap = Option("wrapFlag", "Wrap search", 370, wrapping);
        if (mode == "duplicate") AddDuplicate();
        results.Name = "noteLines";
        Deactivate += delegate { ++deactivations; };
        results.AccessibleName = "Note lines";
        results.IntegralHeight = false;
        results.SetBounds(18, 80, 504, 312);
        string[] samples = { "fox", "Fox", "FOX", "FoX", "foxglove", "foxes", "FOXTROT", "owl" };
        if (mode == "retain")
        {
            // A new document and a new arrangement on return to the source.
            words.Left = 18;
            match.Left = 280;
            samples = new[] { "fox on ice", "FOX!", "foxhill", "foxy", "red Fox", "FOX in snow", "owl", "cat" };
        }
        if (mode == "recall")
        {
            words.Left = 240;
            match.Left = 72;
            samples = new[] { "fox.", "blue FOX", "foxhole", "microfox", "FOXTAIL", "eagle", "rain", "elm" };
        }
        if (mode == "showcase") samples = new[] {
            "A fox crosses the meadow.", "Fox tracks on the bank.", "FOX at the water's edge.",
            "FoX sign by the trail.", "A foxglove in bloom.", "Two foxes share a path.",
            "FOXTROT on the radio.", "An owl calls at dusk." };
        for (int i = 0; i < (mode == "retain" ? 64 : mode == "recall" ? 56 : 80); i++)
            results.Items.Add(string.Format("Note {0:00}    {1}", i + 1, samples[i % samples.Length]));
        if (Simple) FormClosed += delegate { results.Dispose(); };
        else Controls.Add(results);
        if (mode == "try-choices") ChoiceControls();
        CountMatches();
        if (SearchPages) { ShowSearchPages(); return; }
        if (mode == "showcase") { ShowPages(); return; }
        revert.Tick += delegate {
            revert.Stop();
            match.Checked = words.Checked = false;
        };
        poll.Tick += delegate {
            if (mode == "late-duplicate" && duplicate == null && File.Exists(path + ".duplicate"))
                AddDuplicate();
            Publish();
        };
        Shown += delegate {
            if (!Simple) results.TopIndex = mode == "list-start" ? 0 :
                mode == "list-end" ? results.Items.Count - 1 : 32;
            if (mode == "sibling")
            {
                new WindowBounds(Handle, sibling ? 0.98 : 0.02, 0.50);
                if (!sibling) Activate();
            }
            if (mode == "position")
            {
                bounds = new WindowBounds(Handle, 0.10, 0.20);
                LocationChanged += delegate { Publish(); };
            }
            Publish();
            poll.Start();
        };
    }

    // Let the operator choose both the context and the preference. These
    // buttons change only this example. They cannot read or seed Replay.
    void ChoiceControls()
    {
        summary.Width = 256;
        var clear = new Button { Text = "Reset filters", Name = "resetFilters" };
        var list = new Button { Text = "Hide list", Name = "showList" };
        clear.SetBounds(292, 7, 110, 30);
        list.SetBounds(410, 7, 110, 30);
        var countOnly = new Label { Text = "Count only", TextAlign = ContentAlignment.MiddleCenter,
            Bounds = results.Bounds, Visible = false };
        Controls.AddRange(new System.Windows.Forms.Control[] { clear, list, countOnly });
        clear.Click += delegate { match.Checked = words.Checked = false; };
        list.Click += delegate {
            results.Visible = !results.Visible;
            if (results.Visible) results.TopIndex = 32;
            countOnly.Visible = !results.Visible;
            list.Text = results.Visible ? "Hide list" : "Show list";
            Publish();
        };
    }

    void ShowSearchPages()
    {
        Text = "Note search";
        var tabs = new TabControl { Name = "searchPages", AccessibleName = "Note search" };
        tabs.SetBounds(18, 18, 504, 374);
        var home = new TabPage("Home") { Name = "searchHome", UseVisualStyleBackColor = true };
        var settings = new TabPage("Settings") { Name = "searchSettings", UseVisualStyleBackColor = true };
        home.Controls.Add(new Label { Text = "Search for \"fox\" in 80 notes. Change search options in Settings.",
            AutoSize = true, Left = 14, Top = 14 });
        results.SetBounds(14, 48, 466, 278);
        home.Controls.Add(results);
        settings.Controls.AddRange(new Control[] { match, words, summary });
        match.Location = new Point(18, 32);
        words.Location = new Point(184, 32);
        summary.SetBounds(18, 80, 454, 26);
        tabs.TabPages.AddRange(new[] { home, settings });
        Controls.Add(tabs);
        Shown += delegate {
            tabCode = tabs.SelectedIndex = mode == "pages-open" ? 1 : 0;
            tabs.SelectedIndexChanged += delegate {
                if (tabs.SelectedIndex < 0 || tabs.SelectedIndex == tabCode) return;
                tabCode = tabs.SelectedIndex;
                tabChanges++;
                Publish();
            };
            poll.Tick += delegate { Publish(); };
            Publish();
            poll.Start();
        };
    }

    static TabPage NotePage(int code, string id, string caption, string text)
    {
        var page = new TabPage(caption) { Name = id, Tag = code, UseVisualStyleBackColor = true };
        page.Controls.Add(new Label { Text = text, Dock = DockStyle.Fill, TextAlign = ContentAlignment.MiddleCenter });
        return page;
    }

    void ShowEdges()
    {
        Text = "Task board";
        var tabs = new TabControl { Name = "boardPages", AccessibleName = "Tasks" };
        tabs.SetBounds(18, 18, 504, 374);
        tabs.TabPages.Add(NotePage(0, "boardInbox", "Inbox", "Plan the walking route"));
        tabs.TabPages.Add(NotePage(1, "boardToday", "Today", "Check the trail map"));
        tabs.TabPages.Add(NotePage(2, "boardDone", "Done", "Pack the compass"));
        Controls.Add(tabs);
        tabs.SelectedIndex = 1;
        Shown += delegate {
            tabCode = tabs.SelectedIndex;
            Action sample = delegate {
                if (tabs.SelectedIndex < 0) return;
                if (tabs.SelectedIndex != tabCode) { tabCode = tabs.SelectedIndex; tabChanges++; }
                WriteState(string.Format(CultureInfo.InvariantCulture,
                    "{{\"tab\":{0},\"tabChanges\":{1},\"tabCount\":{2}}}", tabCode, tabChanges, tabs.TabCount));
            };
            tabs.SelectedIndexChanged += delegate { sample(); };
            poll.Tick += delegate { sample(); };
            sample();
            poll.Start();
        };
    }

    void FieldNotes(TabControl tabs)
    {
        Text = "Field notes  /  Meadow";
        var home = tabs.TabPages[0];
        home.Controls[0].Dispose();
        home.Controls.AddRange(new Control[] { summary, match, words, results });
        summary.SetBounds(14, 12, 466, 26);
        match.Location = new Point(14, 44);
        words.Location = new Point(166, 44);
        results.SetBounds(14, 78, 466, 252);
        results.SelectedIndex = 40;
        var preview = (Label)tabs.TabPages[1].Controls[0];
        preview.Font = new Font("Segoe UI", 13);
        preview.TextAlign = ContentAlignment.MiddleLeft;
        preview.Padding = new Padding(30);
        preview.BackColor = Color.FromArgb(22, 65, 60);
        preview.ForeColor = Color.White;
        tabs.SelectedIndexChanged += delegate {
            preview.Text = "MEADOW    /    FIELD NOTES\r\n\r\n" + results.SelectedItem +
                "\r\n\r\n" + matches + " matches in " + results.Items.Count + " notes";
            tabs.TabPages[2].Controls[0].Text = "Search options on Home\r\n\r\nMatch case   " +
                (match.Checked ? "On" : "Off") + "\r\nWhole words only   " + (words.Checked ? "On" : "Off");
            tabs.TabPages[3].Controls[0].Text = "This session\r\n\r\nSearch option changes   " +
                (caseChanges + wordsChanges) + "\r\nSelected note   " + (results.SelectedIndex + 1);
        };
    }

    void ShowPages()
    {
        Text = "Note workspace";
        var tabs = new TabControl { Name = "notePages", AccessibleName = "Note pages" };
        tabs.SetBounds(18, 18, 504, 374);
        tabs.TabPages.Add(NotePage(0, "noteHome", "Home", "Recent notes\r\nField guide draft"));
        tabs.TabPages.Add(NotePage(1, "notePreview", "Preview", "Field guide, page 1\r\nA fox crosses the meadow."));
        tabs.TabPages.Add(NotePage(2, "noteSettings", "Settings", "Print layout\r\nA4, portrait"));
        tabs.TabPages.Add(NotePage(3, "noteHistory", "History", "Previous revisions\r\nDraft saved at 09:30"));
        Controls.Add(tabs);
        tabs.SelectedIndex = 0;
        if (mode == "showcase") FieldNotes(tabs);
        Shown += delegate {
            if (mode == "showcase")
            {
                new WindowBounds(Handle, 0.02, 0.50);
                results.TopIndex = 34;
            }
            Action sample = delegate {
                if (tabs.SelectedTab == null) return;
                int code = (int)tabs.SelectedTab.Tag;
                if (code != tabCode) { tabCode = code; tabChanges++; }
                if (mode == "showcase") { Publish(); return; }
                WriteState(string.Format(CultureInfo.InvariantCulture,
                    "{{\"tab\":{0},\"tabChanges\":{1}}}", code, tabChanges));
            };
            tabs.SelectedIndexChanged += delegate { sample(); };
            poll.Tick += delegate { sample(); };
            sample();
            poll.Start();
        };
    }

    CheckBox Option(string id, string caption, int x, bool initial)
    {
        var option = new CheckBox { Name = id, Text = caption, AccessibleName = caption,
            AutoSize = true, Left = x, Top = 44, Checked = initial };
        option.CheckedChanged += delegate {
            if (option == wrap) { Publish(); return; }
            if (option == match) caseChanges++;
            else if (option == words) wordsChanges++;
            else duplicateChanges++;
            CountMatches();
            Publish();
            if (mode == "revert" && option.Checked) revert.Start();
        };
        Controls.Add(option);
        return option;
    }

    void AddDuplicate() { duplicate = Option("secondCaseFlag", match.Text, 384, false); }

    void CountMatches()
    {
        var find = new Regex(words.Checked ? @"\bfox\b" : "fox", RegexOptions.CultureInvariant |
            (match.Checked ? RegexOptions.None : RegexOptions.IgnoreCase));
        matches = 0;
        foreach (string line in results.Items) if (find.IsMatch(line)) matches++;
        summary.Text = "Find \"fox\"     " + matches + " matching lines";
        if (mode == "showcase") summary.Text += "      Select a note and open Preview";
    }

    // Measure the list itself, independent of UI Automation and the requested gesture.
    void Publish()
    {
        if (mode == "position" && bounds == null) return;
        if (bounds != null) bounds.Refresh();
        int first = Simple || (SearchPages && tabCode != 0) || (mode == "try-choices" && !results.Visible) ? -1 : results.TopIndex;
        int last = first < 0 ? -1 : Math.Min(results.Items.Count - 1,
            first + (results.ClientSize.Height - 1) / results.ItemHeight);
        string extra = bounds == null ? ",\"deactivations\":" + deactivations.ToString(CultureInfo.InvariantCulture) : bounds.Fields;
        if (wrap != null) extra += ",\"wrapOn\":" + (wrap.Checked ? "1" : "0");
        if (mode == "sibling") extra = ",\"hwnd\":" + Handle.ToInt32().ToString(CultureInfo.InvariantCulture);
        if (SearchPages) extra = string.Format(CultureInfo.InvariantCulture,
            ",\"tab\":{0},\"tabChanges\":{1},\"caseVisible\":{2},\"wordsVisible\":{3}",
            tabCode, tabChanges, match.Visible ? 1 : 0, words.Visible ? 1 : 0);
        if (mode == "showcase")
        {
            if (tabCode != 0) first = last = -1;
            extra = string.Format(CultureInfo.InvariantCulture,
                ",\"tab\":{0},\"tabChanges\":{1},\"selection\":{2}", tabCode, tabChanges, results.SelectedIndex);
        }
        string json = string.Format(CultureInfo.InvariantCulture,
            "{{\"caseOn\":{0},\"wordsOn\":{1},\"duplicateOn\":{2},\"caseChanges\":{3}," +
            "\"wordsChanges\":{4},\"duplicateChanges\":{5},\"hasDuplicate\":{6}," +
            "\"first\":{7},\"last\":{8},\"count\":{9},\"matches\":{10}{11}}}",
            match.Checked ? 1 : 0, words.Checked ? 1 : 0, duplicate != null && duplicate.Checked ? 1 : 0,
            caseChanges, wordsChanges, duplicateChanges, duplicate == null ? 0 : 1,
            first, last, results.Items.Count, matches, extra);
        WriteState(json);
    }

    void WriteState(string json)
    {
        if (json == previous) return;
        try
        {
            using (var file = new FileStream(path, previous == null ? FileMode.CreateNew : FileMode.Create,
                FileAccess.Write, FileShare.None))
            using (var writer = new StreamWriter(file, Encoding.ASCII)) writer.Write(json);
            previous = json;
        }
        catch (IOException) { if (previous == null) throw; } // Reader may hold the old state until the next tick.
    }
}
