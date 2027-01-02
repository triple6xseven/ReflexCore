// Visible, opt-in acceptance. Drives the real Apps panel on owned windows only.
// The demonstration uses UIA on a fixture plus a synthetic client-relative
// sample at that control. This does not qualify the physical mouse hook.
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Threading;
using System.Threading.Tasks;
using System.Web.Script.Serialization;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;

internal static class AppChecks
{
    [STAThread]
    static int Main(string[] args) => ReplayLab.CheckApps(args);
}

internal sealed partial class ReplayLab
{
    internal static int CheckApps(string[] args)
    {
        if (args.Length != 3 || args[0] is not ("--allow-owned-apps" or "--decision" or "--recall-case" or "--recall-word" or
                "--recall-case-windows" or "--recall-word-windows" or "--manual" or "--manual-edges" or "--manual-pages" or "--manual-direct" or
                "--position" or "--tabs" or "--edges" or "--pairs" or "--correction" or "--extend" or
                "--choices" or "--manual-choices" or "--manual-windows" or "--windows-find" or "--scroll" or "--pages") || !File.Exists(args[1]) ||
            !Directory.Exists(args[2])) return 2;
        string run = Path.GetFullPath(args[2]);
        int recall = args[0] switch { "--recall-case" or "--recall-case-windows" => 1,
            "--recall-word" or "--recall-word-windows" => 2, _ => 0 };
        bool windowsFind = args[0] is "--recall-case-windows" or "--recall-word-windows";
        if (recall == 0 ? Directory.EnumerateFileSystemEntries(run).Any() : !RecallFolder(run)) return 2;
        var app = new Application { ShutdownMode = ShutdownMode.OnExplicitShutdown };
        int exit = 1;
        app.Dispatcher.BeginInvoke(new Action(async () =>
        {
            ReplayLab host = null;
            try
            {
                host = new ReplayLab(Path.GetFullPath(args[1]), run, run, false, false);
                host.Open();
                if (args[0] == "--manual") await host.LearnByHand("try-notes");
                else if (args[0] == "--manual-edges") await host.LearnByHand("try-edges");
                else if (args[0] == "--manual-pages") await host.LearnByHand("try-pages");
                else if (args[0] == "--manual-direct") await host.LearnByHand("try-pages", "try-direct");
                else if (args[0] == "--manual-choices") await host.LearnByHand("try-choices");
                else if (args[0] == "--manual-windows") await host.LearnByHand("try-windows");
                else
                {
                    await host.Consent(recall, windowsFind);
                    if (args[0] == "--decision" || recall != 0) { host.PressApp("apps"); await host.Decisions(recall, windowsFind); }
                    else if (args[0] == "--position") { host.PressApp("apps"); await host.PositionCases(); }
                    else if (args[0] == "--tabs") await host.TabCases();
                    else if (args[0] == "--edges") { host.PressApp("apps"); await host.TabEdgeCases(); }
                    else if (args[0] == "--pairs") { host.PressApp("apps"); await host.PairCases(); }
                    else if (args[0] == "--correction") { host.PressApp("apps"); await host.CorrectionCases(); }
                    else if (args[0] == "--extend") { host.PressApp("apps"); await host.ExtendCases(); }
                    else if (args[0] == "--pages") { host.PressApp("apps"); await host.PageCases(); }
                    else if (args[0] == "--choices")
                    {
                        host.PressApp("apps");
                        await host.FollowUpCases();
                        await host.ProfileCases(true);
                        await host.ProfileCases();
                    }
                    else if (args[0] == "--scroll") { host.PressApp("apps"); await host.ScrollCases(); }
                    else if (args[0] == "--windows-find") { host.PressApp("apps"); await host.WindowsFindCase(); }
                    else await host.AppCases();
                }
                exit = 0;
            }
            catch (Exception ex)
            {
                var cause = ex.GetBaseException();
                string kind = cause is InvalidDataException ? cause.Message : cause.GetType().Name;
                File.AppendAllText(Path.Combine(run, "checks.log"), "FAIL " + kind + Environment.NewLine);
            }
            finally
            {
                if (host != null)
                {
                    Call(host.desk, "Stop");
                    host.CloseAppFixture();
                    ((Window)Get(host.desk, "panel"))?.Close();
                    ((IDisposable)host.desk).Dispose();
                }
                app.Shutdown();
            }
        }));
        app.Run();
        return exit;
    }

    object Apps => Get(desk, "taskPanel");
    // Let an operator demonstrate real clicks and scrolling using the same
    // two example apps. This path supplies no gesture samples or commands.
    async Task LearnByHand(string mode, string destination = null)
    {
        var panel = (Window)Get(desk, "panel");
        var examples = new List<Process>();
        try
        {
            foreach (string name in new[] { "FindForms", "FindWpf" })
            {
                string path = Path.Combine(scratch, name + ".json");
                string exampleMode = name == "FindWpf" ? destination ?? mode : mode;
                examples.Add(Process.Start(new ProcessStartInfo(Bin(name), "\"" + path + "\" " + exampleMode)
                    { UseShellExecute = false, WorkingDirectory = scratch }));
                await WaitFor(() => File.Exists(path), "example_timeout");
            }
            if (!panel.IsVisible) return;
            PressApp("apps");
            // Both teaching windows are on the left. Keep their options visible.
            if (mode is "try-choices" or "try-windows")
                new WindowBounds(new System.Windows.Interop.WindowInteropHelper(panel).Handle, 0.97, 0.50);
            panel.Activate();
            var closed = new TaskCompletionSource<bool>();
            panel.Closed += (_, _) => closed.TrySetResult(true);
            await closed.Task;
        }
        finally
        {
            foreach (var example in examples) { fixture = example; CloseAppFixture(); }
        }
    }

    // Let Windows grant focus to the test host through a real button.
    // Background launches must not try to force an unrelated app aside.
    async Task Consent(int recall, bool windowsFind)
    {
        var panel = (Window)Get(desk, "panel");
        var page = (StackPanel)((ScrollViewer)panel.Content).Content;
        var start = new Button { Content = recall switch {
            1 => "Use saved Match case", 2 => "Use saved Whole words only", _ => "Run app checks"
        }, MinHeight = 38 };
        var box = new StackPanel { Margin = new Thickness(0, 0, 0, 12) };
        box.Children.Add(new TextBlock {
            Text = recall == 0 ? "Windows test · Two temporary search windows will take focus. Use Esc to stop." :
                windowsFind ? "Apply the saved filter to four samples, including Windows Find. Two searches compare results before and after. No training. Esc stops." :
                "Apply this saved filter to three generated documents in two test apps. No new demonstration or training. Esc stops.",
            Foreground = System.Windows.Media.Brushes.White, TextWrapping = TextWrapping.Wrap
        });
        box.Children.Add(start);
        page.Children.Insert(0, box);
        bool ready = false;
        start.Click += (_, _) => ready = true;
        await WaitFor(() => ready || !panel.IsVisible, "operator_timeout", 100000);
        Require(ready && panel.IsActive, "panel_inactive");
        page.Children.Remove(box);
        await Task.Delay(350);
    }

    ComboBox AppWindows => (ComboBox)Get(Apps, "appWindow");
    string Caption => ((TextBlock)Get(Apps, "appStatus")).Text;
    string Evidence;
    int appId;
    void Note(string code) => File.AppendAllText(Path.Combine(scratch, "checks.log"), code + Environment.NewLine);
    static void Require(bool ok, string id) { if (!ok) throw new InvalidDataException(id); }
    static async Task WaitFor(Func<bool> ready, string id, int timeout = 10000)
    {
        var clock = Stopwatch.StartNew();
        while (!ready())
        {
            if (clock.ElapsedMilliseconds > timeout) throw new InvalidDataException(id);
            await Task.Delay(35);
        }
    }

    void PressApp(string field)
    {
        var b = (Button)Get(Apps, field);
        Require(b.IsVisible && b.IsEnabled, "disabled_" + field);
        b.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
    }

    void CloseAppFixture()
    {
        if (fixture == null) return;
        try
        {
            if (!fixture.HasExited)
            {
                fixture.CloseMainWindow();
                if (!fixture.WaitForExit(2200)) { fixture.Kill(); fixture.WaitForExit(2000); }
            }
        }
        finally { fixture.Dispose(); fixture = null; }
    }

    async Task OpenAppFixture(string name, string mode)
    {
        CloseAppFixture();
        nativeDialog = mode == "native";
        Evidence = Path.Combine(scratch, (decisionScope ?? (++appId).ToString()) + ".json");
        fixture = Process.Start(new ProcessStartInfo(Bin(name), "\"" + Evidence + "\" " + mode)
            { UseShellExecute = false, WorkingDirectory = scratch });
        await WaitFor(() =>
        {
            fixture.Refresh();
            Require(!fixture.HasExited, "child_exit_" + name);
            return File.Exists(Evidence) && fixture.MainWindowHandle != IntPtr.Zero;
        }, "not_ready_" + name);
        await Task.Delay(220);
    }

    bool nativeDialog;
    object AppWindowFor(Process child) => AppWindows.Items.Cast<object>().SingleOrDefault(w =>
        (int)Property(w, "Pid") == child.Id && (nativeDialog ?
            (string)Method("ReplayTarget", "ClassName", Property(w, "Window")) == "#32770" &&
            GetWindow((IntPtr)Property(w, "Window"), 4) == child.MainWindowHandle : // GW_OWNER
            (IntPtr)Property(w, "Window") == child.MainWindowHandle));

    async Task Choose(bool forms, string mode = "normal")
    {
        var name = forms ? "FindForms" : "FindWpf";
        await OpenAppFixture(name, mode);
        PressApp("refreshApp");
        var target = AppWindowFor(fixture);
        Require(target != null, "window_missing_" + name);
        AppWindows.SelectedItem = target;
        Note("window_" + name + "_" + mode + "_front_" + Method("ControlWindow", "Foreground", target) +
            "_current_" + (nativeDialog ? Method("ReplayTarget", "RefreshChoice", target) != null :
                (bool)Method("ControlWindow", "Current", target)));
        Require(Caption.Contains("window") || Caption.Contains("action"), "selection");
        var controls = await Task.Run(() => (Array)Method("ReplayAppSurface", "Read", target, CancellationToken.None));
        Note("controls_" + string.Join("_", controls.Cast<object>().Select(c => Get(c, "Action").ToString())));
    }

    Dictionary<string, int> State(string suffix = "") => ReadAppState(Evidence + suffix);

    static Dictionary<string, int> ReadAppState(string path)
    {
        for (int i = 0; ; ++i)
        {
            try { return Json.Deserialize<Dictionary<string, int>>(File.ReadAllText(path)); }
            catch (IOException) when (i < 5) { Thread.Sleep(20); }
        }
    }

    [DllImport("user32.dll")] static extern bool ScreenToClient(IntPtr w, ref System.Drawing.Point p);
    [DllImport("user32.dll")] static extern bool IsChild(IntPtr parent, IntPtr child);
    [DllImport("user32.dll")] static extern IntPtr GetWindow(IntPtr parent, uint command);

    // On interruption classify only the owned windows. Keep other apps private.
    string ActiveSurface()
    {
        var front = (IntPtr)StudioType("ReplayTarget").GetProperty("Front", Static).GetValue(null);
        bool Is(Window w) => w != null && new System.Windows.Interop.WindowInteropHelper(w).Handle == front;
        if (front == IntPtr.Zero) return "none";
        if (Is((Window)Get(desk, "panel"))) return "panel";
        if (Is((Window)Get(desk, "toast"))) return "notice";
        if (Is(shell)) return "studio";
        if (fixture == null || fixture.HasExited) return "closed";
        if (fixture.MainWindowHandle == front) return "example";
        return IsChild(fixture.MainWindowHandle, front) ? "content" : "other";
    }

    async Task Teach(string kind, bool desired, string goal, string next = null, bool edge = false,
        bool nextDesired = true, Action beforeSecond = null)
    {
        Note("teach_" + kind + "_" + desired);
        PressApp(edge ? "teachTabEdge" : next == null ? "teachApp" : "teachPair");
        await Task.Delay(420);
        Note("focus_" + Method("ControlWindow", "Foreground", AppWindows.SelectedItem));
        await WaitFor(() => !Busy || Caption.StartsWith("Ready ·"), "wait_ready", 14000);
        if (!Busy || !Caption.StartsWith("Ready ·")) throw new InvalidDataException("not_armed_" + Phase() + "_" + ActiveSurface());
        await Gesture(kind, desired);
        if (next != null)
        {
            await WaitFor(() => !Busy || Caption.StartsWith("Ready · Step 2"), "first_timeout");
            Require(Busy, "first_failed_" + Phase());
            beforeSecond?.Invoke();
            await Gesture(next, nextDesired);
        }
        await WaitFor(() => !Busy, "lesson_timeout", 7000);
        if (!Caption.StartsWith("Learned · " + goal))
            throw new InvalidDataException("lesson_" + kind + "_" + Phase() + "_" + ActiveSurface());
    }

    async Task Gesture(string kind, bool desired)
    {
        bool scroll = kind is "noteLines" or "SearchResults";
        IntPtr hwnd = fixture.MainWindowHandle;
        int pid = fixture.Id;
        var item = AppWindows.SelectedItem;
        uint input = InputMark();
        var point = await Task.Run(() =>
        {
            var a = TeachingControl(hwnd, pid, kind);
            var box = a.Current.BoundingRectangle;
            var center = new System.Drawing.Point((int)(box.X + box.Width / 2), (int)(box.Y + box.Height / 2));
            Require(ScreenToClient(hwnd, ref center), "client");
            return center;
        });
        var run = Get(desk, "appRun");
        void Sample(int state)
        {
            var step = Activator.CreateInstance(StudioType("ReplayStep"));
            void Set(string key, int value) => step.GetType().GetProperty(key).SetValue(step, value);
            Set("X", point.X); Set("Y", point.Y); Set("Surface", 1);
            Set("Ms", (int)((Stopwatch)Get(desk, "clock")).ElapsedMilliseconds);
            Set("Wheel", scroll ? (desired ? -2250 : 120) : 0);
            Require(!(bool)Call(run, "Demonstrate", step, state), "sample_" + kind);
        }
        Require(Busy && (bool)Method("ControlWindow", "Foreground", item), "wrong_source");
        // A wheel gesture arrives before its effect, like button-down.
        Sample(scroll ? 0x400 : 1);
        await Task.Run(() =>
        {
            var a = TeachingControl(hwnd, pid, kind);
            Require(!fixture.HasExited, "source_closed");
            Require((bool)Method("ControlWindow", "Foreground", item), "source_focus_changed");
            Require(InputMark() == input, "source_new_input");
            Require(!(bool)StudioType("ControlWindow").GetProperty("Escape", Static).GetValue(null), "source_stopped");
            if (kind == "noteLines")
            {
                var walker = new TreeWalker(new PropertyCondition(AutomationElement.ControlTypeProperty, ControlType.ListItem));
                var last = walker.GetLastChild(a);
                Require(desired && last.Current.ProcessId == pid && InputMark() == input &&
                    (bool)Method("ControlWindow", "Foreground", item), "wrong_list");
                ((ScrollItemPattern)last.GetCurrentPattern(ScrollItemPattern.Pattern)).ScrollIntoView();
            }
            else if (scroll) ((ScrollPattern)a.GetCurrentPattern(ScrollPattern.Pattern))
                .SetScrollPercent(ScrollPattern.NoScroll, desired ? 100 : 0);
            else if (kind is "EdgeOverlay" or "PresetOverlay")
            {
                Require(a.Current.ControlType == ControlType.Button, "overlay_not_button");
                ((InvokePattern)a.GetCurrentPattern(InvokePattern.Pattern)).Invoke();
            }
            else if (a.Current.ControlType == ControlType.TabItem) ((SelectionItemPattern)a.GetCurrentPattern(SelectionItemPattern.Pattern)).Select();
            else
            {
                var toggle = (TogglePattern)a.GetCurrentPattern(TogglePattern.Pattern);
                Require(toggle.Current.ToggleState == (desired ? ToggleState.Off : ToggleState.On), "source_toggle_state");
                toggle.Toggle();
            }
        });
        if (!Busy || Get(desk, "appRun") != run)
            throw new InvalidDataException("lesson_interrupted_" + Phase() + "_" + ActiveSurface() + "_quiet_" + (InputMark() == input));
        if (!scroll) Sample(2);
    }

    static AutomationElement TeachingControl(IntPtr hwnd, int pid, string kind)
    {
        var root = AutomationElement.FromHandle(hwnd);
        Require(root.Current.ProcessId == pid, "wrong_fixture");
        if (kind is "Preview" or "Предпросмотр" or "Done" or "Маршрут" or "Settings" or "Настройки")
        {
            var items = root.FindAll(TreeScope.Descendants, new AndCondition(
                new PropertyCondition(AutomationElement.ControlTypeProperty, ControlType.TabItem),
                new PropertyCondition(AutomationElement.NameProperty, kind)));
            Require(items.Count == 1 && items[0].Current.ProcessId == pid, "source_tab_" + items.Count);
            return items[0];
        }
        var control = root.FindFirst(TreeScope.Descendants, new PropertyCondition(
            AutomationElement.AutomationIdProperty, kind));
        Require(control != null && control.Current.ProcessId == pid, "source_control_" + kind);
        return control;
    }

    // Only structural outcomes appear in logs. No titles, captions or pixels.
    string Phase()
    {
        string[] labels = { "Could not read", "Could not verify", "No supported", "This window", "Choose",
            "The target", "Timed out", "Lesson timed", "Window", "The window", "Control replaced",
            "More than", "Another option", "Stopped", "Could not load", "Result", "Left", "Observed",
            "Verified", "Already set", "Learned", "The change", "Preview expired", "Input changed",
            "Use one", "User input", "Wait for", "Switch", "Only", "Ready", "Start away", "Sent once",
            "Controls changed", "The pointer", "Show one", "Scroll in", "List at" };
        if (Caption.StartsWith("Windows reported no active window")) return "no_foreground";
        return Array.FindIndex(labels, x => Caption.StartsWith(x, StringComparison.Ordinal)).ToString();
    }

    async Task Preview(bool enabled = true)
    {
        PressApp("previewApp");
        await WaitFor(() => !Busy, "preview_timeout");
        Require(((Button)Get(Apps, "applyApp")).IsEnabled == enabled, "preview_" + Phase());
    }

    async Task Apply(bool success)
    {
        PressApp("applyApp");
        await WaitFor(() => !Busy, "apply_timeout", 16000);
        if (Caption.StartsWith("Verified ·") != success)
            throw new InvalidDataException("apply_" + Phase() + "_" + ActiveSurface());
        Require(!((Button)Get(Apps, "applyApp")).IsEnabled, "repeated_approval");
        await Task.Delay(200);
    }

    async Task PositionCases()
    {
        await Choose(true, "position");
        var sourceState = State();
        PressApp("rememberPosition");
        await WaitFor(() => !Busy, "position_learning");
        Require(Caption.StartsWith("Learned"), "position_not_learned_" + Phase());
        await Choose(false, "position");
        var initial = State();
        Require(initial["w"] > sourceState["w"], "two_different_sizes");
        await Preview();
        Require(State()["x"] == initial["x"] && State()["y"] == initial["y"], "moved_in_preview");
        PressApp("applyApp");
        await WaitFor(() => !Busy, "move_timeout", 15000);
        var arrived = State();
        Require(Caption.StartsWith("Position verified") && arrived["w"] == initial["w"] &&
            arrived["h"] == initial["h"], "position_verification_" + Phase());
        double Expected(string x, string w, string start, string area) =>
            initial[start] + (sourceState[x] - sourceState[start]) * (double)(initial[area] - initial[w]) /
                (sourceState[area] - sourceState[w]);
        Require(Math.Abs(arrived["x"] - Expected("x", "w", "workX", "workW")) <= 2 &&
            Math.Abs(arrived["y"] - Expected("y", "h", "workY", "workH")) <= 2, "relative_position");
        Note("PASS position_with_different_size");
        Require((string)((Button)Get(Apps, "applyApp")).Content == "Undo move", "undo_caption");
        PressApp("applyApp");
        await WaitFor(() => !Busy, "undo_timeout", 15000);
        var restored = State();
        Require(Caption.StartsWith("Restored") && restored["w"] == initial["w"] && restored["h"] == initial["h"] &&
            restored["x"] == initial["x"] && restored["y"] == initial["y"] &&
            !((Button)Get(Apps, "applyApp")).IsEnabled, "position_undo_" + Phase());
        Note("PASS undo_position");
        await ComparingWindows(initial, arrived);

        // The restored window is eligible for a fresh preview. Close it
        // without applying again or explicitly refreshing the window list.
        await Preview();
        var picker = (ComboBox)Get(Apps, "appSkills");
        var lesson = picker.SelectedItem;
        CloseAppFixture();
        await WaitFor(() => AppWindows.SelectedItem == null, "closed_window_selected", 3000);
        Require(!Busy && lesson != null && picker.SelectedItem == lesson && Get(Apps, "appPreview") == null &&
            !((Button)Get(Apps, "applyApp")).IsEnabled && !((Button)Get(Apps, "teachApp")).IsEnabled &&
            !((Button)Get(Apps, "previewApp")).IsEnabled, "closed_window_approval");
        Note("PASS closed_window_clears_preview");
    }

    async Task ComparingWindows(Dictionary<string, int> original, Dictionary<string, int> unconstrained)
    {
        var target = fixture;
        var path = Evidence;
        fixture = null;
        try
        {
            await OpenAppFixture("FindForms", "position");
            PressApp("refreshApp");
            var other = AppWindowFor(fixture);
            AppWindows.SelectedItem = AppWindowFor(target);
            Require(other != null && AppWindows.SelectedItem != null, "comparison_pair");
            var fixedWindow = State();
            var approval = (Button)Get(Apps, "applyApp");
            bool SameBox(Dictionary<string, int> a, Dictionary<string, int> b) =>
                new[] { "x", "y", "w", "h" }.All(k => a[k] == b[k]);
            bool Overlaps(Dictionary<string, int> a) =>
                a["x"] < fixedWindow["x"] + fixedWindow["w"] && fixedWindow["x"] < a["x"] + a["w"] &&
                a["y"] < fixedWindow["y"] + fixedWindow["h"] && fixedWindow["y"] < a["y"] + a["h"];
            Require(Overlaps(unconstrained), "unconstrained_window_did_not_overlap");
            async Task Compare()
            {
                PressApp("keepClear");
                var menu = (ContextMenu)Get(Apps, "inputMenu");
                var item = menu.Items.Cast<MenuItem>().Single(i => ((string)i.Header).EndsWith((string)Property(other, "Label")));
                menu.IsOpen = false;
                item.RaiseEvent(new RoutedEventArgs(MenuItem.ClickEvent));
                await WaitFor(() => !Busy, "comparison_preview");
                Require(SameBox(original, ReadAppState(path)) && SameBox(fixedWindow, State()), "comparison_preview_moved");
            }
            await Compare();
            bool Fits(string x, string w, string start, string area)
            {
                int near = fixedWindow[x] - fixedWindow[start];
                return Math.Max(near, fixedWindow[area] - fixedWindow[w] - near) >= original[w];
            }
            if (!Fits("x", "w", "workX", "workW") && !Fits("y", "h", "workY", "workH"))
            {
                Require(!approval.IsEnabled && Caption.StartsWith("No room"), "comparison_overflow");
                Note("PASS no_room_for_both");
                return;
            }
            Require(approval.IsEnabled && (string)approval.Content == "Move once", "comparison_approval");
            var lesson = ((ComboBox)Get(Apps, "appSkills")).SelectedItem;
            int count = (int)Property(lesson, "Verified");
            PressApp("applyApp");
            await WaitFor(() => !Busy, "comparison_move", 15000);
            var fit = ReadAppState(path);
            Require(Caption.StartsWith("Position verified") && !Overlaps(fit) && SameBox(fixedWindow, State()) &&
                fit["w"] == original["w"] && fit["h"] == original["h"] && (string)approval.Content == "Undo move" &&
                (int)Property(((ComboBox)Get(Apps, "appSkills")).SelectedItem, "Verified") == count, "comparison_result_" + Phase());
            Note("PASS fit_around_other_window");
            PressApp("applyApp");
            await WaitFor(() => !Busy, "comparison_restore", 15000);
            Require(Caption.StartsWith("Restored") && SameBox(original, ReadAppState(path)) &&
                SameBox(fixedWindow, State()) && !approval.IsEnabled, "comparison_restore_result");
            Note("PASS fit_exact_undo");
            await Compare();
            CloseAppFixture();
            PressApp("applyApp");
            await WaitFor(() => !Busy, "comparison_closed", 15000);
            Require(!approval.IsEnabled && SameBox(original, ReadAppState(path)) &&
                !Caption.StartsWith("Position verified"), "comparison_closed_other_window");
            Note("PASS closed_neighbor_no_move");
        }
        finally
        {
            try { CloseAppFixture(); }
            finally { fixture = target; Evidence = path; }
        }
    }

    async Task Suggest(string prefix, bool offer)
    {
        PressApp("suggestApp");
        await WaitFor(() => !Busy, "suggest_timeout");
        Require(Caption.StartsWith(prefix) && ((Button)Get(Apps, "applyApp")).IsEnabled == offer,
            "suggest_" + Phase());
    }

    async Task TabCases()
    {
        Require((bool)Call(desk, "CanPreview", "app skills") && !(bool)Call(desk, "CanPreview", "app skills extra") &&
            (bool)Call(desk, "OpenRequest", "навыки программ"), "composer");
        var picker = (ComboBox)Get(Apps, "appSkills");
        Require(picker.IsVisible && !Busy, "composer_panel");
        Note("PASS app_command");
        await TransferTabBetweenOpenWindows(picker);
        Note("PASS tab_forms_wpf");
        await TabEdgeCases();
    }

    async Task TabEdgeCases()
    {
        await Choose(true, "edges");
        Require(State()["tabCount"] == 3 && State()["tab"] == 1, "edge_source");
        await Teach("Done", true, "Open rightmost tab", edge: true);
        Require(State()["tab"] == 2 && State()["tabChanges"] == 1, "right_source");
        await Choose(false, "edges");
        await Preview();
        Require(Caption.Contains("Tab 3 → 5 of 5") && State()["tab"] == 2 && State()["tabChanges"] == 0, "edge_read_only");
        await RestoreTabTarget();
        await Apply(true);
        Require(State()["tab"] == 4 && State()["tabCount"] == 5 && State()["tabChanges"] == 1, "right_target");
        await Preview(false);
        Require(Caption.StartsWith("Already set") && State()["tabChanges"] == 1, "right_no_repeat");
        Note("PASS right_edge_3_to_5");

        await RejectTabEdge("edges-stale");
        await RejectTabEdge("edges-reorder");
        await RejectTabEdge("edges-bounce");
        await RejectTabOverlay();

        await Choose(false, "edges");
        await Teach("Маршрут", true, "Open leftmost tab", edge: true);
        Require(State()["tab"] == 0 && State()["tabChanges"] == 1, "left_source");
        await Choose(true, "edges");
        await Preview();
        Require(Caption.Contains("Tab 2 → 1 of 3") && State()["tab"] == 1 && State()["tabChanges"] == 0, "left_preview");
        await Apply(true);
        Require(State()["tab"] == 0 && State()["tabChanges"] == 1, "left_target");
        Note("PASS left_edge_5_to_3");
    }

    async Task RestoreTabTarget()
    {
        var target = AppWindows.SelectedItem;
        var handle = fixture.MainWindowHandle;
        var window = AutomationElement.FromHandle(handle);
        Require(window.Current.ProcessId == fixture.Id, "wrong_fixture_window");
        var state = (WindowPattern)window.GetCurrentPattern(WindowPattern.Pattern);
        try
        {
            state.SetWindowVisualState(WindowVisualState.Minimized);
            await WaitFor(() => state.Current.WindowVisualState == WindowVisualState.Minimized, "minimize_sample");
            await Apply(false);
            Require(Caption.StartsWith("Restore the selected window") && AppWindows.SelectedItem == target &&
                State()["tabChanges"] == 0 && Get(Apps, "appPreview") == null, "approval_in_hidden_app");
        }
        finally { state.SetWindowVisualState(WindowVisualState.Normal); }
        await WaitFor(() => state.Current.WindowVisualState == WindowVisualState.Normal && !window.Current.IsOffscreen,
            "restore_sample");
        await Preview();
        Require(AppWindows.SelectedItem == target && State()["tabChanges"] == 0, "restore_without_reselect");
        Note("PASS minimized_window_repreview");
    }

    // The sample lands on a separate button, inside another control's
    // bounds but away from its center. Both belong to the same WPF window.
    static Rect CheckOverlay(IntPtr hwnd, int pid, bool option = false)
    {
        var button = TeachingControl(hwnd, pid, option ? "PresetOverlay" : "EdgeOverlay");
        var control = TeachingControl(hwnd, pid, option ? "RespectCase" : "Totals");
        var box = button.Current.BoundingRectangle;
        var header = control.Current.BoundingRectangle;
        var point = new Point((int)(box.X + box.Width / 2), (int)(box.Y + box.Height / 2));
        Require(button.Current.ControlType == ControlType.Button &&
            control.Current.ControlType == (option ? ControlType.CheckBox : ControlType.TabItem), "overlay_role");
        Require(header.Contains(point) && point.X > header.X + header.Width / 2 && point.Y < header.Y + header.Height / 2 &&
            !box.Contains(new Point(header.X + header.Width / 2, header.Y + header.Height / 2)), "overlay_geometry");
        Require(Automation.Compare(button, AutomationElement.FromPoint(point)), "overlay_hit");
        return box;
    }

    async Task RejectTabOverlay()
    {
        await Choose(false, "edges-overlay");
        var picker = (ComboBox)Get(Apps, "appSkills");
        var lesson = picker.SelectedItem;
        Require(lesson?.ToString() == "Open rightmost tab" && State()["tab"] == 2 &&
            State()["buttonClicks"] == 0, "overlay_setup");
        var target = AppWindows.SelectedItem;
        IntPtr hwnd = fixture.MainWindowHandle;
        int pid = fixture.Id;
        PressApp("teachTabEdge");
        await WaitFor(() => !Busy || Caption.StartsWith("Ready ·"), "overlay_ready", 14000);
        Require(Busy && target == AppWindowFor(fixture) && (bool)Method("ControlWindow", "Foreground", target),
            "overlay_foreground");
        var box = await Task.Run(() => CheckOverlay(hwnd, pid));
        await Gesture("EdgeOverlay", true);
        await WaitFor(() => State()["buttonClicks"] == 1, "overlay_effect");
        var final = State();
        Require(final["tab"] == 4 && final["tabId"] == 4 && final["tabChanges"] == 1 &&
            await Task.Run(() => CheckOverlay(hwnd, pid)) == box, "overlay_moved");
        await WaitFor(() => !Busy, "overlay_timeout");
        Require(Caption.StartsWith("The click"), "overlay_status_" + Phase());
        PressApp("refreshApp");
        var saved = picker.SelectedItem;
        Require(saved != lesson && saved?.ToString() == "Open rightmost tab" &&
            (long)Property(saved, "Revision") == (long)Property(lesson, "Revision") &&
            (int)Property(saved, "Demonstrations") == (int)Property(lesson, "Demonstrations") &&
            (int)Property(saved, "Verified") == (int)Property(lesson, "Verified"), "overlay_credit");
        Note("PASS button_over_tab_no_credit");
    }

    async Task RejectTabEdge(string mode)
    {
        await Choose(false, mode);
        var picker = (ComboBox)Get(Apps, "appSkills");
        var lesson = picker.SelectedItem;
        Require(lesson?.ToString() == "Open rightmost tab" && (int)Property(lesson, "Verified") == 1, mode + "_lesson");
        var revision = (long)Property(lesson, "Revision");
        await Preview();
        var initial = State();
        Require(Caption.Contains("Tab 3 → 5 of 5") && initial["tab"] == 2 && initial["tabChanges"] == 0 &&
            initial["tabCount"] == 5 && initial["reordered"] == 0, mode + "_preview");
        if (mode == "edges-stale")
        {
            // Ask only this fixture to select a different interior page. Both edges stay unselected.
            using (new FileStream(Evidence + ".switch", FileMode.CreateNew, FileAccess.Write)) { }
            await WaitFor(() => State()["tabChanges"] == 1, "stale_selection_timeout");
            Require(State()["tab"] == 1, "stale_selection_setup");
        }
        Require(!fixture.HasExited && AppWindows.SelectedItem != null &&
            AppWindows.SelectedItem == AppWindowFor(fixture), mode + "_owner");
        await Apply(false);
        Require(Caption.StartsWith(mode == "edges-stale" ? "The target" : "Could not verify"), mode + "_status");
        // A correct verifier can stop while the wrong page is still selected.
        if (mode == "edges-bounce") await WaitFor(() => State()["tabChanges"] >= 3, "bounce_return_timeout", 4000);
        PressApp("refreshApp");
        var saved = picker.SelectedItem;
        Require(saved != lesson && saved?.ToString() == "Open rightmost tab" &&
            (long)Property(saved, "Revision") == revision && (int)Property(saved, "Verified") == 1, mode + "_credit");
        var final = State();
        if (mode == "edges-stale")
        {
            Require(final["tab"] == 1 && final["tabId"] == 1 && final["tabChanges"] == 1 &&
                final["reordered"] == 0, "stale_selection_dispatch");
            Note("PASS changed_selection_before_apply_no_credit");
        }
        else if (mode == "edges-reorder")
        {
            Require(final["tabId"] == 4 && final["tab"] == 3 && final["reordered"] == 1 &&
                final["tabChanges"] == 1, "changed_tab_order");
            Note("PASS reorder_after_click_no_credit");
        }
        else
        {
            Require(final["firstChange"] == 4 && final["secondChange"] == 1 && final["tabId"] == 4 &&
                final["tab"] == 4 && final["tabChanges"] == 3 && final["reordered"] == 0, "tab_bounce");
            Note("PASS returned_target_no_credit");
        }
    }

    async Task TransferTabBetweenOpenWindows(ComboBox picker)
    {
        // One list contains both windows before teaching. Keep the source
        // alive through application and check each app's own change count.
        await OpenAppFixture("FindWpf", "tabs");
        var destination = fixture;
        string destinationPath = Evidence;
        fixture = null;
        try
        {
            await Choose(true, "tabs");
            var source = AppWindows.SelectedItem;
            var target = AppWindowFor(destination);
            Require(target != null && source != null && target != source, "tab_windows");
            await Teach("Preview", true, "Open Preview");
            Require(State()["tab"] == 1 && State()["tabChanges"] == 1, "tab_source");
            AppWindows.SelectedItem = target;
            if (picker.Items.Count > 1) picker.SelectedIndex = 1;
            await Suggest("Suggested", true);
            var lesson = picker.SelectedItem;
            int suggested = (int)Property(lesson, "SuggestedVerifications");
            var apply = (Button)Get(Apps, "applyApp");
            string label = (string)Property(target, "Label");
            Require(lesson.ToString() == "Open Preview" && Caption.Contains(label), "tab_suggestion");
            AppWindows.SelectedItem = source;
            Require(!apply.IsEnabled && Get(Apps, "appPreview") == null, "tab_stale_approval");
            Require(Get(desk, "toast") == null && !((string)Get(desk, "status")).Contains(label) &&
                !((TextBlock)Get(desk, "message")).Text.Contains(label), "tab_stale_offer");
            AppWindows.SelectedItem = target;
            Require(!apply.IsEnabled && picker.SelectedItem == lesson, "tab_reused_approval");
            await Preview();
            var before = ReadAppState(destinationPath);
            Require(Caption.StartsWith("Suggested") && Caption.Contains(label) &&
                before["tab"] == 0 && before["tabChanges"] == 0, "tab_recheck");
            await Apply(true);
            var after = ReadAppState(destinationPath);
            Require(after["tab"] == 1 && after["tabChanges"] == 1 && !fixture.HasExited &&
                State()["tab"] == 1 && State()["tabChanges"] == 1, "tab_transfer");
            Require((int)Property(picker.SelectedItem, "SuggestedVerifications") == suggested + 1,
                "tab_suggestion_credit");
            Note("PASS retarget_keeps_suggestion");
            await Suggest("No pending", false);
            Require(ReadAppState(destinationPath)["tabChanges"] == 1, "tab_repeat");
        }
        finally
        {
            try { CloseAppFixture(); }
            finally { fixture = destination; Evidence = destinationPath; }
        }
    }

    async Task RankCases()
    {
        await Choose(true, "simple-on");
        await Suggest("No clear preference", false);
        Require(State()["caseChanges"] == 0 && State()["wordsChanges"] == 0, "tie_effect");
        Note("PASS uncertain_suggestion");
        var picker = (ComboBox)Get(Apps, "appSkills");
        picker.SelectedItem = picker.Items.Cast<object>().Single(o => o.ToString().StartsWith("Whole word"));
        await Preview();
        await Apply(true);
        await Choose(true, "simple-on");
        picker.SelectedItem = picker.Items.Cast<object>().Single(o => o.ToString().StartsWith("Match case"));
        await Suggest("Suggested", true);
        Require(picker.SelectedItem.ToString().StartsWith("Whole word") && State()["wordsChanges"] == 0,
            "rank_after_confirmation");
        int suggested = (int)Property(picker.SelectedItem, "SuggestedVerifications");
        PressApp("refreshApp");
        await Preview();
        Require(Caption.StartsWith("Suggested"), "lost_suggestion");
        await Apply(true);
        Require((int)Property(picker.SelectedItem, "SuggestedVerifications") == suggested + 1, "wrong_credit");
        Note("PASS preview_keeps_suggestion");
        Require(State()["wordsChanges"] == 1 && State()["caseChanges"] == 0, "rank_effect");
        Note("PASS learned_preference");
    }

    async Task AskForSkill(string expected)
    {
        var apply = (Button)Get(Apps, "applyApp");
        Require((bool)Call(desk, "CanPreview", "  Do what I showed you  ") &&
            (bool)Call(desk, "CanPreview", "Подбери навык") &&
            !(bool)Call(desk, "CanPreview", "suggest an app skill and apply"), "app_prompt_phrases");
        PressApp("files");
        ((TextBox)Get(Apps, "ask")).Text = "Сделай как я показывал";
        PressApp("preview");
        await WaitFor(() => AppWindows.IsDropDownOpen, "prompt_picker");
        Require(!Busy && AppWindows.SelectedItem == null && !apply.IsEnabled, "prompt_reused_target");
        Call(desk, "Stop");
        await WaitFor(() => !AppWindows.IsDropDownOpen, "prompt_cancel_timeout");
        AppWindows.SelectedItem = AppWindowFor(fixture);
        Require(AppWindows.SelectedItem != null && !Busy && !apply.IsEnabled, "prompt_lingering");
        Note("PASS prompt_cancel_no_later_read");
        Require((bool)Call(desk, "OpenRequest", "suggest an app skill"), "prompt_request");
        await WaitFor(() => AppWindows.IsDropDownOpen, "prompt_again");
        Require(AppWindows.SelectedItem == null && !apply.IsEnabled, "prompt_current_window");
        AppWindows.SelectedItem = AppWindowFor(fixture);
        Require(AppWindows.SelectedItem != null && !Busy, "prompt_before_close");
        AppWindows.IsDropDownOpen = false;
        await WaitFor(() => !Busy && Caption.StartsWith(expected), "prompt_suggestion");
        Require(apply.IsEnabled && State()["caseChanges"] == 0 && State()["wordsChanges"] == 0, "prompt_changed");
        Note("PASS prompt_one_window_read_only");
    }

    // Both positions look like "middle" to the stored preference.
    async Task ShiftWithinList()
    {
        int row = State()["first"];
        File.WriteAllText(Evidence + ".shift", "1");
        await WaitFor(() => State()["first"] != row, "list_shift_timeout");
        var at = State();
        Require(at["first"] > 0 && at["last"] < at["count"] - 1, "list_shift_hit_edge");
    }

    async Task ShiftAfterFirst()
    {
        PressApp("applyApp");
        await WaitFor(() => !Busy || State()["caseChanges"] == 1, "before_shift");
        Require(Busy && State()["wordsChanges"] == 0, "late_shift");
        await ShiftWithinList();
        await WaitFor(() => !Busy, "shifted_sequence");
        Require(State()["caseChanges"] == 1 && State()["wordsChanges"] == 0 &&
            State()["matches"] == 30, "changed_middle_sent_second");
    }

    async Task FollowUpCases()
    {
        var picker = (ComboBox)Get(Apps, "appSkills");
        var apply = (Button)Get(Apps, "applyApp");
        const string prefix = "Suggested from your recent choices", sequence = "Match case · on → Whole word · on";
        // The middle of a list was never demonstrated. Repeat both choices
        // at both ends in WinForms before asking the Russian WPF notebook.
        foreach (var edge in new[] { "list-start", "list-end" })
        {
            for (int i = 0; i < 2; ++i)
            {
                await Choose(true, edge);
                var location = State();
                Require(edge == "list-start" ? location["first"] == 0 : location["last"] == location["count"] - 1,
                    "list_position_" + edge);
                await Teach("caseFlag", true, "Match case");
                await Teach("wordFlag", true, "Whole word");
                Require(State()["matches"] == 10 && State()["first"] == location["first"], "source_list_moved");
            }
            await Choose(false);
            if (edge == "list-start")
            {
                await Suggest("No clear preference", false);
                Note("PASS one_list_edge_insufficient");
            }
        }
        var middle = State();
        Require(middle["first"] > 0 && middle["last"] < middle["count"] - 1, "list_not_between_edges");
        await Suggest("Suggested from similar windows", true);
        Require(Caption.Contains(sequence) && Caption.Contains("different scroll positions") &&
            (string)apply.Content == "Apply both" && State()["matches"] == 70, "middle_preview");
        await Apply(true);
        var applied = State();
        Require(applied["matches"] == 10 && applied["first"] == middle["first"] &&
            applied["caseChanges"] == 1 && applied["wordsChanges"] == 1, "middle_effect");
        PressApp("refreshApp");
        Require(picker.Items.Count == 2 && picker.Items.Cast<object>().All(item =>
            (int)Property(item, "Demonstrations") == 4 && (int)Property(item, "Verified") == 1 &&
            (int)Property(item, "SuggestedVerifications") == 1), "middle_credit");
        Note("PASS sequence_at_unseen_scroll_position");
        PressApp("forgetApp");
        PressApp("forgetApp");

        void Counts(int value)
        {
            Require(picker.Items.Count == 2 && picker.Items.Cast<object>().All(item =>
                (int)Property(item, "Verified") == value && (int)Property(item, "SuggestedVerifications") == value &&
                (int)Property(item, "Demonstrations") == 2), "follow_up_history");
        }
        async Task Inspect(string expected, int wordChanges)
        {
            var preview = (Button)Get(Apps, "previewApp");
            Require(!Busy && (string)preview.Content == "Check result" && !apply.IsEnabled, "pair_check_offer");
            await Preview(false);
            var current = State();
            Require(Caption.StartsWith(expected) && (string)preview.Content == "Preview in app" &&
                current["caseChanges"] == 1 && current["wordsChanges"] == wordChanges &&
                current["matches"] == (wordChanges == 1 ? 10 : 30), "pair_check_result_" + Phase());
            PressApp("refreshApp");
            Counts(0);
        }
        for (int i = 0; i < 2; ++i)
        {
            await Choose(true);
            await Teach("caseFlag", true, "Match case");
            await Choose(true, "case-on");
            await Teach("wordFlag", true, "Whole word");
        }
        await Choose(false, "late-scroll");
        await Suggest(prefix, true);
        Require((string)apply.Content == "Apply both", "missing_sequence");
        await ShiftAfterFirst();
        await Inspect("1 of 2 match. Match case · on. Whole word · off.", 0);
        Require(!apply.IsEnabled, "shifted_sequence_offered_resume");
        Note("PASS changed_middle_no_second_or_resume");

        await Choose(false, "late-scroll");
        await Suggest(prefix, true);
        await ShiftWithinList();
        await Apply(false);
        Require(State()["caseChanges"] == 0 && State()["wordsChanges"] == 0 &&
            State()["matches"] == 70, "changed_middle_sent_first");
        Counts(0);
        Note("PASS changed_middle_no_first_step");

        await Choose(false, "late-scroll");
        await AskForSkill(prefix);
        Require(Caption.Contains(sequence) && (string)apply.Content == "Apply both" &&
            State()["matches"] == 70 && State()["first"] > 0, "follow_up_preview");
        await Preview();
        Require(!Caption.Contains(sequence) && (string)apply.Content == "Apply once", "explicit_single");
        await Suggest(prefix, true);
        PressApp("applyApp");
        await WaitFor(() => !Busy || State()["caseChanges"] == 1, "follow_up_first");
        Require(Busy, "follow_up_first_failed");
        File.WriteAllText(Evidence + ".scroll", "1");
        await WaitFor(() => !Busy, "follow_up_stop");
        Require(Caption.Contains("Step 2 was skipped") && State()["first"] == 0 &&
            State()["matches"] == 30 && State()["wordsChanges"] == 0, "follow_up_stale_" + Phase());
        Counts(0);
        Note("PASS changed_view_no_follow_up");
        await Inspect("1 of 2 match. Match case · on. Whole word · off.", 0);
        Note("PASS partial_pair_read_only");
        await Choose(false, "late-duplicate");
        await Suggest(prefix, true);
        PressApp("applyApp");
        await WaitFor(() => !Busy || State()["caseChanges"] == 1, "pair_check_first");
        PressApp("stopApp");
        File.WriteAllText(Evidence + ".duplicate", "1");
        await WaitFor(() => State()["hasDuplicate"] == 1, "pair_check_duplicate");
        await Inspect("An original option is no longer identifiable.", 0);
        Require(State()["duplicateChanges"] == 0, "pair_duplicate_effect");
        Note("PASS ambiguous_pair_no_readback");
        await Choose(false);
        await Suggest(prefix, true);
        PressApp("applyApp");
        await WaitFor(() => !Busy || State()["wordsChanges"] == 1, "pair_check_second");
        PressApp("stopApp");
        await Inspect("2 of 2 match. Match case · on. Whole word · on.", 1);
        Note("PASS completed_pair_read_only_no_credit");
        await Choose(false);
        await Suggest(prefix, true);
        Require(Caption.Contains(sequence) && (string)apply.Content == "Apply both", "follow_up_offer");
        await Apply(true);
        var state = State();
        Require(state["matches"] == 10 && state["caseChanges"] == 1 && state["wordsChanges"] == 1 &&
            Caption.Contains(sequence) && !apply.IsEnabled, "follow_up_result");
        PressApp("refreshApp");
        Counts(1);
        Note("PASS two_separate_habits_one_approval");

        async Task OfferRemaining(string layout)
        {
            await Choose(false, layout);
            await Suggest(prefix, true);
            PressApp("applyApp");
            await WaitFor(() => !Busy || State()["caseChanges"] == 1, "stop_after_step_one");
            Require(Busy && State()["wordsChanges"] == 0, "missed_first_step");
            PressApp("stopApp");
            Require(!Busy && !apply.IsEnabled, "automatic_resume");
            await Preview();
            Require(Caption.StartsWith("1 of 2 match.") && (string)apply.Content == "Apply step 2" &&
                State()["caseChanges"] == 1 && State()["wordsChanges"] == 0 &&
                State()["matches"] == 30, "remaining_preview_" + Phase());
            Counts(1);
        }
        await OfferRemaining("late-duplicate");
        File.WriteAllText(Evidence + ".duplicate", "1");
        await WaitFor(() => State()["hasDuplicate"] == 1, "duplicate_after_resume_preview");
        await Apply(false);
        Require(State()["caseChanges"] == 1 && State()["wordsChanges"] == 0 &&
            State()["duplicateChanges"] == 0, "stale_resume_changed_window");
        Counts(1);
        Note("PASS replacement_after_remaining_preview_no_input");

        await OfferRemaining("late-scroll");
        await ShiftWithinList();
        await Apply(false);
        Require(State()["caseChanges"] == 1 && State()["wordsChanges"] == 0 &&
            State()["matches"] == 30, "changed_middle_resumed_second");
        Counts(1);
        Note("PASS changed_middle_after_resume_preview");

        await OfferRemaining("normal");
        await Apply(true);
        Require(State()["caseChanges"] == 1 && State()["wordsChanges"] == 1 &&
            State()["matches"] == 10 && Caption.Contains("Step 2 verified"), "remaining_result");
        PressApp("refreshApp");
        foreach (var item in picker.Items.Cast<object>())
        {
            int expected = Property(item, "Action").ToString() == "WholeWord" ? 2 : 1;
            Require((int)Property(item, "Verified") == expected &&
                (int)Property(item, "SuggestedVerifications") == expected &&
                (int)Property(item, "Demonstrations") == 2, "resume_history");
        }
        Note("PASS resume_only_unsent_step_no_revote");
        PressApp("forgetApp");
        PressApp("forgetApp");

        // Vary Wrap search, leave both visible options and list state
        // unchanged. There is no demonstration in the smaller destination.
        foreach (var mode in new[] { "normal-plus", "normal-wrap" })
        {
            for (int i = 0; i < 2; i++)
            {
                await Choose(true, mode);
                await Teach("caseFlag", true, "Match case");
                await Teach("wordFlag", true, "Whole word");
                Require(State()["wrapOn"] == (mode == "normal-wrap" ? 1 : 0) &&
                    State()["matches"] == 10, "source_sequence_state");
            }
            await Choose(false);
            if (mode == "normal-plus")
            {
                await Suggest("No clear preference", false);
                Require(State()["matches"] == 70, "projection_too_early");
                Note("PASS sequence_one_context_no_transfer");
            }
        }
        await Suggest("Suggested from similar windows", true);
        Require(Caption.Contains(sequence) && Caption.Contains("with Wrap search on and off") &&
            (string)apply.Content == "Apply both" && State()["matches"] == 70, "projection_offer");
        await Apply(true);
        state = State();
        Require(state["matches"] == 10 && state["caseChanges"] == 1 && state["wordsChanges"] == 1,
            "projection_target");
        PressApp("refreshApp");
        Require(picker.Items.Count == 2 && picker.Items.Cast<object>().All(item =>
            (int)Property(item, "Demonstrations") == 4 && (int)Property(item, "Verified") == 1 &&
            (int)Property(item, "SuggestedVerifications") == 1), "projection_credit");
        Note("PASS sequence_without_wrap");
        await Choose(true, "normal-wrap");
        await Teach("wordFlag", true, "Whole word");
        await Choose(false);
        await Suggest("Suggested", true);
        Require((string)apply.Content == "Apply once" && !Caption.Contains(sequence) &&
            State()["matches"] == 70, "projection_dissent");
        Note("PASS sequence_dissent_no_pair");
        PressApp("forgetApp");
        PressApp("forgetApp");
    }

    async Task ProfileCases(bool fewerControls = false)
    {
        var picker = (ComboBox)Get(Apps, "appSkills");
        const string words = "Whole word · on", match = "Match case · on";
        // Reverse the user's preference in the held-out smaller windows.
        // The extra Wrap control must vary without changing that preference.
        if (fewerControls)
        {
            Require(picker.Items.Count == 0, "preference_dirty_history");
            await Choose(false, "option-overlay");
            IntPtr hwnd = fixture.MainWindowHandle;
            int pid = fixture.Id;
            PressApp("teachApp");
            await WaitFor(() => !Busy || Caption.StartsWith("Ready ·"), "preset_ready", 14000);
            Require(Busy, "preset_not_ready");
            var box = await Task.Run(() => CheckOverlay(hwnd, pid, true));
            await Gesture("PresetOverlay", true);
            await WaitFor(() => !Busy, "preset_timeout");
            Require(State()["caseChanges"] == 1 && State()["matches"] == 30 &&
                await Task.Run(() => CheckOverlay(hwnd, pid, true)) == box, "preset_effect");
            bool rejected = Caption.StartsWith("The click");
            PressApp("refreshApp");
            Require(rejected && picker.Items.Count == 0, "preset_learned_" + picker.Items.Count);
            Note("PASS button_over_option_no_credit");
        }
        var training = fewerControls ? new[] { "normal-plus", "simple-plus", "normal-wrap", "simple-wrap" } :
            new[] { "normal", "simple" };
        foreach (var mode in training)
        {
            for (int i = 0; i < 2; i++)
            {
                await Choose(true, mode);
                bool chooseCase = mode.StartsWith("simple") != fewerControls;
                await Teach(chooseCase ? "caseFlag" : "wordFlag", true, chooseCase ? match : words);
                if (fewerControls) Require(State()["wrapOn"] == (mode.EndsWith("-wrap") ? 1 : 0), "wrap_context");
            }
            if (mode != "simple-plus") continue;
            await Choose(false, "normal");
            await Suggest("No clear preference", false);
            Require(State()["matches"] == 70, "preference_before_variation");
            Note("PASS missing_control_insufficient_examples");
        }
        var destinations = fewerControls ? new[] { "normal", "simple" } :
            new[] { "simple-plus", "normal-plus", "simple", "normal" };
        foreach (var mode in destinations)
        {
            await Choose(false, mode);
            bool chooseCase = mode.StartsWith("simple") != fewerControls, extended = mode.EndsWith("-plus");
            await Suggest(extended || fewerControls ? "Suggested from similar windows" : "Suggested from your recent choices", true);
            Require(Caption.Contains("with Wrap search on and off") == fewerControls, "preference_reason_" + mode);
            Require(picker.SelectedItem.ToString() == (chooseCase ? match : words) &&
                State()["matches"] == 70, "preference_" + mode);
            await Apply(true);
            if (extended) Require(State()["wrapOn"] == 0, "new_control_effect");
            Require(State()["matches"] == (chooseCase ? 30 : 40) &&
                (int)Property(picker.SelectedItem, "SuggestedVerifications") >= 1, "profile_effect_" + mode);
            Note("PASS " + (fewerControls ? "missing_choice_" : "portable_choice_") + mode);
        }
        if (fewerControls)
        {
            // The same two toggles are visible before the results arrive.
            // The first observation would pick Whole word, the final one Match case.
            await Choose(false, "late-list");
            Require(State()["first"] == -1, "list_visible_early");
            PressApp("suggestApp");
            await WaitFor(() => !Busy || Caption.StartsWith("Waiting for controls"), "no_initial_observation");
            bool early = !Busy;
            File.WriteAllText(Evidence + ".list", "1");
            await WaitFor(() => State()["first"] > 0 && !Busy, "list_never_loaded");
            if (early) Note(picker.SelectedItem.ToString() == words ? "early_word" : "early_other");
            Require(!early && picker.SelectedItem.ToString() == match && Caption.Contains("with Wrap search on and off") &&
                State()["matches"] == 70, "stale_list_choice");
            await Apply(true);
            Require(State()["matches"] == 30 && State()["caseChanges"] == 1 && State()["wordsChanges"] == 0,
                "late_list_effect");
            Note("PASS late_list_preference");
            Require(picker.Items.Count == 2, "unexpected_test_lessons");
            PressApp("forgetApp");
            PressApp("forgetApp");
            Require(picker.Items.Count == 0, "preference_clear");
        }
    }

    async Task PairCases()
    {
        await Choose(true);
        await Teach("caseFlag", true, "Match case · on → Whole word · on", "wordFlag");
        Require(State()["matches"] == 10, "pair_example");
        await Choose(false);
        await Preview();
        Require(Caption.Contains("Both steps") && State()["matches"] == 70, "pair_preview");
        await Apply(true);
        Require(State()["caseChanges"] == 1 && State()["wordsChanges"] == 1 && State()["matches"] == 10, "pair_result");
        Note("PASS compound_setting");
        var picker = (ComboBox)Get(Apps, "appSkills");
        var apply = (Button)Get(Apps, "applyApp");
        int Credit() => (int)Property(picker.SelectedItem, "Verified");
        await Choose(false, "late-scroll");
        await Preview();
        await ShiftAfterFirst();
        await Preview(false);
        Require(Caption.StartsWith("1 of 2 match.") && !apply.IsEnabled && Credit() == 1,
            "changed_middle_pair_resume");
        Note("PASS changed_middle_taught_pair");

        async Task StopAfterFirst(bool forms, string layout)
        {
            await Choose(forms, layout);
            await Preview();
            PressApp("applyApp");
            await WaitFor(() => !Busy || State()["caseChanges"] == 1, "pair_first_timeout");
            Require(Busy && State()["wordsChanges"] == 0, "missed_pair_stop");
            PressApp("stopApp");
            Require(!Busy && !apply.IsEnabled && Credit() == 1, "pair_auto_resume");
            await Preview();
            Require(Caption.StartsWith("1 of 2 match.") && (string)apply.Content == "Apply step 2" &&
                State()["caseChanges"] == 1 && State()["wordsChanges"] == 0 && Credit() == 1,
                "pair_no_resume_preview");
        }
        await StopAfterFirst(false, "late-duplicate");
        File.WriteAllText(Evidence + ".duplicate", "1");
        await WaitFor(() => State()["hasDuplicate"] == 1, "pair_duplicate_timeout");
        await Apply(false);
        Require(State()["caseChanges"] == 1 && State()["wordsChanges"] == 0 &&
            State()["duplicateChanges"] == 0 && Credit() == 1, "pair_changed_on_stale_resume");
        Note("PASS stopped_pair_stale_step_two");
        foreach (bool forms in new[] { true, false })
        {
            await StopAfterFirst(forms, "normal");
            await Apply(true);
            Require(Caption.Contains("Step 2 verified") && State()["caseChanges"] == 1 &&
                State()["wordsChanges"] == 1 && State()["matches"] == 10 && Credit() == 1,
                "pair_resume_repeat_or_credit");
            Note(forms ? "PASS stopped_pair_forms" : "PASS stopped_pair_wpf");
        }
        await Choose(true);
        await Preview();
        PressApp("applyApp");
        await WaitFor(() => !Busy || State()["wordsChanges"] == 1, "pair_second_timeout");
        Require(Busy, "missed_second_stop");
        PressApp("stopApp");
        await Preview(false);
        Require(Caption.StartsWith("2 of 2 match.") && Credit() == 1 &&
            State()["caseChanges"] == 1 && State()["wordsChanges"] == 1, "second_reissued");
        Note("PASS stopped_after_both_no_reissue");
        await Choose(false, "case-on");
        await Preview();
        Require(Caption.Contains("Only step 2"), "pair_initial_state");
        await Apply(true);
        Require(Caption.Contains("Step 1 already set") && State()["caseChanges"] == 0 &&
            State()["wordsChanges"] == 1 && State()["matches"] == 10, "pair_skip");
        Note("PASS skip_completed_step");
        await Choose(true, "pair-on");
        await Preview(false);
        Require(Caption.StartsWith("Already set") && State()["caseChanges"] == 0 && State()["wordsChanges"] == 0, "pair_done");
        Note("PASS no_repeat_pair");
        await Choose(false, "duplicate");
        await Preview(false);
        Require(Caption.StartsWith("More than") && State()["wordsChanges"] == 0, "pair_preflight");
        Note("PASS ambiguous_pair");
        foreach (var mode in new[] { "pair-loss", "pair-break" })
        {
            await Choose(false, mode);
            await Preview();
            await Apply(false);
            bool lost = mode == "pair-loss";
            Require(Caption.StartsWith("Could not verify both") && State()["caseChanges"] == (lost ? 1 : 2) &&
                State()["wordsChanges"] == 1 && State()["matches"] == (lost ? 30 : 40), mode);
            Require((int)Property(((ComboBox)Get(Apps, "appSkills")).SelectedItem, "Verified") == 2, "wrong_pair_credit");
            if (lost)
            {
                await Preview(false);
                Require(Caption.StartsWith("1 of 2 match.") && Credit() == 2 &&
                    State()["caseChanges"] == 1 && State()["wordsChanges"] == 1, "uncertain_second_reissued");
                Note("PASS changed_partner_read_only");
            }
            Note("PASS " + mode);
        }
        // Same visible end state as a clean stop after step 1. In this case
        // the application actually accepted step 2 and undid it immediately.
        await Choose(false, "pair-return");
        await Preview();
        await Apply(false);
        await Preview(false);
        Require(Caption.StartsWith("1 of 2 match.") && Credit() == 2 &&
            State()["caseChanges"] == 1 && State()["wordsChanges"] == 2 && State()["matches"] == 30,
            "reversed_second_reissued");
        Note("PASS attempted_second_read_only");
        await Choose(true, "sibling");
        await WaitFor(() => File.Exists(Evidence + ".sibling"), "sibling_timeout");
        int first = State()["hwnd"], second = State(".sibling")["hwnd"];
        int other = fixture.MainWindowHandle.ToInt32() == first ? second : first;
        var target = AppWindows.Items.Cast<object>().Single(w => (int)Property(w, "Pid") == fixture.Id &&
            (IntPtr)Property(w, "Window") == new IntPtr(other));
        AppWindows.SelectedItem = target;
        Require(!(bool)Method("ControlWindow", "Current", target), "expected_secondary");
        var owned = new IntPtr(other);
        var child = GetWindow(owned, 5); // GW_CHILD
        var siblingChild = GetWindow(fixture.MainWindowHandle, 5);
        bool InSelectedRoot(IntPtr active) => (bool)Method("ReplayTarget", "AppFocus", target, active);
        Require(child != IntPtr.Zero && siblingChild != IntPtr.Zero && InSelectedRoot(owned) && InSelectedRoot(child) &&
            !InSelectedRoot(IntPtr.Zero) && !InSelectedRoot(fixture.MainWindowHandle) && !InSelectedRoot(siblingChild),
            "focus_wrong_root");
        await Preview();
        await Apply(true);
        Require(State(other == first ? "" : ".sibling")["matches"] == 10 &&
            State(other == first ? ".sibling" : "")["matches"] == 70, "wrong_sibling");
        Note("PASS selected_secondary");
        await Choose(true, "showcase");
        await Teach("caseFlag", true, "Match case · on → Open Preview", "Preview");
        Require(State()["caseChanges"] == 1 && State()["tabChanges"] == 1 && State()["tab"] == 1, "combo_source");
        await Choose(false, "showcase");
        var initial = State();
        Require(initial["selection"] == 39 && initial["tab"] == 0 && initial["matches"] == 70, "combo_initial");
        await Preview();
        await Apply(true);
        var result = State();
        Require(result["caseChanges"] == 1 && result["tabChanges"] == 1 && result["tab"] == 1 &&
            result["caseOn"] == 1 && result["wordsOn"] == 0 && result["noteShown"] == 1 &&
            result["selection"] == initial["selection"] && result["matches"] == 30, "combo_target");
        Note("PASS search_then_preview");
    }

    // The target of step two can be inspected only after the requested page is open.
    // Compare every persisted value in a fixed order. The framework JSON
    // serializer does not promise a stable property order after a reload.
    string LessonState(object lesson) => Json.Serialize(new object[] {
        Property(lesson, "Revision"), Property(lesson, "Action"), Property(lesson, "State"),
        Property(lesson, "Horizontal"), Property(lesson, "Vertical"),
        (Property(lesson, "Steps") as Array)?.Cast<object>()
            .Select(step => new[] { Property(step, "Action"), Property(step, "State") }).ToArray(),
        Property(lesson, "Demonstrations"), Property(lesson, "Verified"), Property(lesson, "SuggestedVerifications")
    });

    async Task PageCases()
    {
        const string enable = "Open Settings → Match case · on", disable = "Open Settings → Match case · off";
        var picker = (ComboBox)Get(Apps, "appSkills");
        Require(picker.Items.Count == 0, "pages_dirty_store");
        void Check(string id, int tab, int switches, int enabled, int changes,
            bool missing = false, bool duplicate = false, int words = 0)
        {
            Require(!fixture.HasExited && AppWindows.SelectedItem != null &&
                AppWindows.SelectedItem == AppWindowFor(fixture), id + "_owner");
            var state = State();
            Require(state["tab"] == tab && state["tabChanges"] == switches && state["wordsVisible"] == tab &&
                state["caseVisible"] == (missing ? 0 : tab) && state["caseOn"] == enabled &&
                state["caseChanges"] == changes && state["matches"] == (words == 1 ? 40 : enabled == 1 ? 30 : 70) &&
                state["wordsOn"] == words && state["wordsChanges"] == words && state["duplicateOn"] == 0 &&
                state["duplicateChanges"] == 0 && (tab == 0 || state["hasDuplicate"] == (duplicate ? 1 : 0)), id);
        }
        long Reload(string label, int verified)
        {
            var old = picker.SelectedItem;
            PressApp("refreshApp");
            var saved = picker.SelectedItem;
            Require(picker.Items.Count == 1 && saved != old && saved?.ToString() == label &&
                (int)Property(saved, "Verified") == verified && (int)Property(saved, "Demonstrations") == 1 &&
                (int)Property(saved, "SuggestedVerifications") == 0, "pages_credit_" + verified);
            return (long)Property(saved, "Revision");
        }
        async Task Transfer(string mode, bool reverse = false)
        {
            bool open = mode == "pages-open", missing = mode == "pages-missing", duplicate = mode == "pages-duplicate";
            bool success = !missing && !duplicate && mode != "pages-outside";
            int start = mode == "pages-on" ? 1 : 0, end = success && !reverse ? 1 : 0;
            await Choose(reverse, mode);
            int priorCredit = (int)Property(picker.SelectedItem, "Verified");
            long priorRevision = (long)Property(picker.SelectedItem, "Revision");
            Check(mode + "_start", open ? 1 : 0, 0, start, 0);
            await Preview();
            Require(Caption.Contains(reverse ? disable : enable) &&
                Caption.Contains(open ? "Only step 2" : "After opening Settings"), mode + "_description");
            Check(mode + "_preview", open ? 1 : 0, 0, start, 0);
            if (mode == "pages-outside") Require(State()["caseOutside"] == 0, "outside_visible_in_preview");
            var applying = Apply(success);
            // Sample the fixture's own record while the single approved run is still checking step one.
            bool sawFirst = false;
            while (!applying.IsCompleted && !open && start != end && !sawFirst)
            {
                var middle = State();
                sawFirst = middle["tab"] == 1 && middle["tabChanges"] == 1 &&
                    middle["caseOn"] == start && middle["caseChanges"] == 0;
                if (!sawFirst) await Task.WhenAny(applying, Task.Delay(50));
            }
            await applying;
            Require(open || start == end || sawFirst, mode + "_missing_first_step");
            Check(mode + "_result", 1, open ? 0 : 1, end, start == end ? 0 : 1, missing, duplicate);
            if (mode == "pages-outside") Require(State()["caseOutside"] == 1, "outside_not_exposed");
            if (open || mode == "pages-on")
            {
                await Preview(false);
                Require(Caption.StartsWith("Already set"), mode + "_repeat");
            }
            Require(Reload(reverse ? disable : enable, priorCredit + (success ? 1 : 0)) == priorRevision,
                mode + "_revision");
            Check(mode + "_reloaded", 1, open ? 0 : 1, end, start == end ? 0 : 1, missing, duplicate);
        }

        async Task Direct(bool reverse)
        {
            await Choose(reverse, reverse ? "case-on" : "normal");
            string goal = "Match case · " + (reverse ? "off" : "on");
            int prior = (int)Property(picker.SelectedItem, "Verified");
            long rev = (long)Property(picker.SelectedItem, "Revision");
            await Preview();
            Require(Caption.Contains(goal) && Caption.Contains("skip opening Settings") &&
                State()["caseChanges"] == 0, "direct_preview");
            await Apply(true);
            var changed = State();
            Require(Caption.Contains(goal) && !Caption.Contains("Open Settings") && Caption.Contains("No tab change") &&
                changed["caseChanges"] == 1 && changed["matches"] == (reverse ? 70 : 30) &&
                changed["wordsChanges"] == 0 && changed["wordsOn"] == 0, "direct_effect");
            await Preview(false);
            Require(Caption.StartsWith("Already set · " + goal) && State()["caseChanges"] == 1 &&
                Reload(reverse ? disable : enable, prior + 1) == rev, "direct_no_repeat");
            Note("PASS direct_setting_" + (reverse ? "off" : "on"));
        }

        async Task Interrupted(string mode, bool beforeOption = false)
        {
            bool duplicate = mode == "late-duplicate";
            int prior = (int)Property(picker.SelectedItem, "Verified");
            long rev = (long)Property(picker.SelectedItem, "Revision");
            await Choose(false, mode);
            await Preview();
            PressApp("applyApp");
            await WaitFor(() => !Busy || State()[beforeOption ? "tabChanges" : "caseChanges"] == 1, "page_dispatch");
            Require(Busy, "page_stop_too_late_" + Phase());
            PressApp("stopApp");
            var preview = (Button)Get(Apps, "previewApp");
            Require(!Busy && (string)preview.Content == "Check result" && !((Button)Get(Apps, "applyApp")).IsEnabled,
                "page_check_offer_" + mode);
            if (duplicate)
            {
                File.WriteAllText(Evidence + ".duplicate", "1");
                await WaitFor(() => State()["hasDuplicate"] == 1, "page_duplicate_timeout");
            }
            await Preview(false);
            string expected = duplicate ? "An original option is no longer identifiable." :
                beforeOption ? "Settings is open." : "Already set · Match case · on";
            var state = State();
            Require(Caption.StartsWith(expected) && (string)preview.Content == "Preview in app" &&
                (!mode.StartsWith("pages") || state["tabChanges"] == (mode == "pages" ? 1 : 0)) &&
                state["wordsChanges"] == 0 &&
                state["duplicateChanges"] == 0 && state["caseChanges"] == (beforeOption ? 0 : 1) &&
                state["matches"] == (beforeOption ? 70 : 30) && Reload(enable, prior) == rev,
                "page_readback_" + mode + "_" + Phase());
            Note("PASS interrupted_" + mode + (beforeOption ? "_tab_only" : "_option") + "_no_credit");
        }

        const string single = "Open Settings", match = "Match case · on";
        object Lesson(string label) => picker.Items.Cast<object>().Single(l => l.ToString() == label);

        // Stop after the Settings controls have settled but before Replay
        // is allowed to queue the second action. The app owns the counters.
        async Task StopOnPage(string mode, string label, bool resume)
        {
            await Choose(false, mode);
            picker.SelectedItem = Lesson(label);
            string prior = LessonState(picker.SelectedItem);
            await Preview();
            var originalClock = Property(Get(Apps, "appPreview"), "Age");
            PressApp("applyApp");
            await WaitFor(() => !Busy || (int)Get(Get(desk, "appRun"), "confirmedAt") >= 0, "page_settle");
            Require(Busy && State()["tabChanges"] == 1 && State()["caseChanges"] == 0, "page_stop_gap");
            PressApp("stopApp");
            Require(!Busy && (string)((Button)Get(Apps, "previewApp")).Content == "Check result", "page_check");
            await Preview(resume);
            Check("page_review", 1, 1, mode == "pages-on" ? 1 : 0, 0,
                missing: mode == "pages-missing", duplicate: mode == "pages-duplicate");
            if (resume)
            {
                Require(Caption.Contains("Review step 2 only") && Caption.Contains(match) &&
                    (string)((Button)Get(Apps, "applyApp")).Content == "Apply step 2" &&
                    ReferenceEquals(originalClock, Property(Get(Apps, "appPreview"), "Age")), "page_suffix");
                await Apply(true);
                Check("page_resume", 1, 1, 1, 1);
                Require(Caption.Contains("History unchanged"), "page_resume_status");
            }
            PressApp("refreshApp");
            Require(LessonState(Lesson(label)) == prior, "page_resume_credit");
            Note("PASS stopped_after_settings_" + mode + (resume ? "_resume_once" : "_read_only"));
        }

        // Two independent examples. Neither one demonstrates a pair.
        await Choose(true);
        await Teach("caseFlag", true, match);
        await Choose(false, "pages");
        await Preview(false);
        Require(Caption.Contains("Teach one action"), "compose_help");
        Check("compose_no_route", 0, 0, 0, 0);
        Note("PASS compose_needs_lesson");
        await Teach("Настройки", true, single);
        Check("compose_route_example", 1, 1, 0, 0);
        string route = LessonState(Lesson(single));
        var store = Get(Apps, "appStore");
        string Votes() => Json.Serialize(((Array)Property(Call(store, "Load"), "Habits")).Cast<object>()
            .Select(h => new[] { Property(h, "Profile"), Property(h, "Votes") }).ToArray());
        var initialVotes = Votes();
        await StopOnPage("pages", match, true);
        Require(LessonState(Lesson(single)) == route && Votes() == initialVotes, "page_resume_route_credit");
        foreach (var mode in new[] { "pages", "pages-on", "pages-duplicate", "pages-outside" })
        {
            await Choose(false, mode);
            picker.SelectedItem = Lesson(match);
            await Preview();
            Require(Caption.StartsWith("Two learned actions") && Caption.Contains(enable), "compose_preview");
            int on = mode == "pages-on" ? 1 : 0;
            Check("compose_before", 0, 0, on, 0);
            bool changes = mode == "pages";
            await Apply(changes);
            Check("compose_after", 1, 1, changes ? 1 : on, changes ? 1 : 0, duplicate: mode == "pages-duplicate");
            if (on == 1) Require(Caption.StartsWith("Already set"), "compose_already_set");
            PressApp("refreshApp");
            Require(picker.Items.Count == 2 && LessonState(Lesson(single)) == route && Votes() == initialVotes &&
                (int)Property(Lesson(match), "Verified") == 1 && (int)Property(Lesson(match), "Demonstrations") == 1,
                "compose_credit_" + mode);
            Note("PASS compose_" + mode);
        }
        await Choose(false, "pages");
        await Suggest("Suggested", true);
        Require(picker.SelectedItem == Lesson(single) && !Caption.Contains(match), "compose_no_auto_pair");
        picker.SelectedItem = Lesson(match);
        await Preview();
        var changedMemory = Call(store, "Load");
        Call(changedMemory, "Forget", Lesson(single));
        Call(store, "Save", changedMemory);
        await Apply(false);
        Require(Caption.StartsWith("Preview expired"), "compose_route_removed");
        Check("compose_stale", 0, 0, 0, 0);
        PressApp("refreshApp");
        PressApp("forgetApp");
        Require(picker.Items.Count == 0, "compose_cleanup");
        Note("PASS compose_forget_invalidates_approval");

        await Choose(true, "pages");
        Check("pages_hidden", 0, 0, 0, 0);
        await Teach("Settings", true, enable, "caseFlag", beforeSecond: () => Check("pages_ready", 1, 1, 0, 0));
        Check("pages_demonstration", 1, 1, 1, 1);
        var revision = Reload(enable, 0);
        await Transfer("pages");
        Require((int)Property(picker.SelectedItem, "Verified") == 1, "pages_first_credit");
        Note("PASS pages_settings_then_case");
        await Interrupted("pages", beforeOption: true);
        await StopOnPage("pages", enable, true);
        foreach (var mode in new[] { "pages-on", "pages-duplicate", "pages-missing", "pages-outside" })
            await StopOnPage(mode, enable, false);
        foreach (var mode in new[] { "pages", "pages-open", "normal", "late-duplicate" })
            await Interrupted(mode);
        foreach (var mode in new[] { "pages-duplicate", "pages-missing", "pages-outside" })
        {
            await Transfer(mode);
            Note("PASS " + mode + "_no_credit");
        }
        foreach (var mode in new[] { "pages-open", "pages-on", "pages-delay" })
        {
            await Transfer(mode);
            Note("PASS " + mode);
        }

        await Direct(false);
        int credit = (int)Property(picker.SelectedItem, "Verified");
        foreach (var mode in new[] { "duplicate", "late-duplicate", "showcase" })
        {
            await Choose(false, mode);
            bool late = mode == "late-duplicate";
            await Preview(late);
            if (late)
            {
                File.WriteAllText(Evidence + ".duplicate", "1");
                await WaitFor(() => State()["hasDuplicate"] == 1, "direct_duplicate_timeout");
                await Apply(false);
            }
            else Require(Caption.StartsWith(mode == "showcase" ? "The option is already visible" : "More than"),
                "direct_conflict_" + mode);
            var state = State();
            Require(state["caseChanges"] == 0 && state["wordsChanges"] == 0 &&
                state["duplicateChanges"] == 0 && Reload(enable, credit) == revision, "direct_conflict_effect");
            Note("PASS direct_refuse_" + mode);
        }
        await Choose(false, "pages-on");
        Check("pages_reverse_hidden", 0, 0, 1, 0);
        await Teach("Настройки", true, disable, "RespectCase", nextDesired: false,
            beforeSecond: () => Check("pages_reverse_ready", 1, 1, 1, 0));
        Check("pages_reverse_example", 1, 1, 0, 1);
        var corrected = Reload(disable, 0);
        Require(corrected > revision, "pages_reverse_revision");
        await Transfer("pages-on", reverse: true);
        Note("PASS pages_settings_then_case_off");
        await Direct(true);

        const string extended = "Open Settings → Whole word · on";
        string previous = LessonState(Lesson(disable));
        await Choose(true, "pages");
        await Teach("Settings", true, single);
        Check("pages_single", 1, 1, 0, 0);
        string example = LessonState(Lesson(single));
        await BeginSecond();
        Check("pages_extend_ready", 1, 1, 0, 0);
        await Gesture("wordFlag", true);
        await WaitFor(() => !Busy, "pages_extend_timeout", 7000);
        Require(Caption.StartsWith("Learned · " + extended), "pages_extend_" + Phase());
        Check("pages_extend_example", 1, 1, 0, 0, words: 1);
        void CheckExtension(int verified)
        {
            PressApp("refreshApp");
            Require(picker.Items.Count == 3 && picker.SelectedItem == Lesson(extended) &&
                (int)Property(Lesson(extended), "Demonstrations") == 1 &&
                (int)Property(Lesson(extended), "Verified") == verified &&
                LessonState(Lesson(single)) == example && LessonState(Lesson(disable)) == previous,
                "pages_independent_lessons_" + verified);
        }
        CheckExtension(0);
        await Choose(false, "pages");
        await Preview();
        Require(Caption.Contains(extended) && Caption.Contains("After opening Settings"), "pages_extend_preview");
        Check("pages_extend_start", 0, 0, 0, 0);
        await Apply(true);
        Check("pages_extend_transfer", 1, 1, 0, 0, words: 1);
        CheckExtension(1);
        Note("PASS pages_extend_settings_then_word");
    }

    async Task BeginSecond()
    {
        Require(!fixture.HasExited && AppWindows.SelectedItem != null &&
            AppWindows.SelectedItem == AppWindowFor(fixture), "extend_owner");
        PressApp("extendApp");
        await WaitFor(() => !Busy || Caption.StartsWith("Ready · Step 2"), "extend_ready_timeout", 14000);
        Require(Busy && (bool)Method("ControlWindow", "Foreground", AppWindows.SelectedItem),
            "extend_not_ready_" + Phase());
    }

    // Isolated store: an accepted suggestion must not become the first step of a new example.
    async Task ExtendCases()
    {
        const string single = "Match case · on", pair = "Match case · on → Open Preview";
        var picker = (ComboBox)Get(Apps, "appSkills");
        var extend = (Button)Get(Apps, "extendApp");
        bool NoExtension() => !extend.IsVisible && Get(Apps, "appStart") == null;
        object Lesson(string label) => picker.Items.Cast<object>().Single(l => l.ToString() == label);
        void CheckNote(string id, int selection, int match, int tab)
        {
            var state = State();
            Require(state["selection"] == selection && state["caseOn"] == match && state["caseChanges"] == match &&
                state["wordsOn"] == 0 && state["wordsChanges"] == 0 && state["matches"] == (match == 1 ? 30 : 70) &&
                state["tab"] == tab && state["tabChanges"] == tab, id);
        }

        Require(picker.Items.Count == 0 && NoExtension(), "extend_dirty_store");
        await Choose(true);
        await Teach("caseFlag", true, single);
        string example = LessonState(Lesson(single));
        object offer = Get(Apps, "appStart");
        await Preview(false);
        Require(offer != null && ReferenceEquals(Get(Apps, "appStart"), offer) && extend.IsEnabled,
            "preview_lost_or_renewed_extension");
        await BeginSecond();
        PressApp("stopApp");
        await WaitFor(() => !Busy, "extend_stop_timeout");
        Require(NoExtension() && State()["caseChanges"] == 1 && State()["wordsChanges"] == 0, "extend_stop");
        await Choose(false, "showcase");
        Require(NoExtension() && picker.Items.Count == 1 && LessonState(Lesson(single)) == example,
            "extend_cancelled_inherited");
        Note("PASS extend_stop_after_demo");

        await Preview();
        CheckNote("extend_first_preview", 39, 0, 0);
        await Apply(true);
        CheckNote("extend_first_result", 39, 1, 0);
        var applied = Lesson(single);
        Require((int)Property(applied, "Verified") == 1 && (int)Property(applied, "SuggestedVerifications") == 0,
            "extend_first_credit");
        string before = LessonState(applied);
        await BeginSecond();
        CheckNote("extend_no_repeat", 39, 1, 0);
        await Gesture("Предпросмотр", true);
        await WaitFor(() => !Busy, "extend_lesson_timeout", 7000);
        Require(Caption.StartsWith("Learned · " + pair) && NoExtension(), "extend_lesson_" + Phase());
        CheckNote("extend_second_result", 39, 1, 1);
        Require(State()["noteShown"] == 1, "extend_note_hidden");
        PressApp("refreshApp");
        var learned = Lesson(pair);
        Require(picker.Items.Count == 2 && picker.SelectedItem == learned && LessonState(Lesson(single)) == before &&
            (int)Property(learned, "Demonstrations") == 1 && (int)Property(learned, "Verified") == 0,
            "extend_separate_lessons");
        Note("PASS extend_verified_search_with_preview");

        await Choose(true, "showcase");
        await Preview();
        Require(Caption.Contains("Both steps"), "extend_pair_preview");
        CheckNote("extend_pair_start", 40, 0, 0);
        await Apply(true);
        CheckNote("extend_pair_result", 40, 1, 1);
        Require(NoExtension(), "extend_third_step");
        PressApp("refreshApp");
        Require(LessonState(Lesson(single)) == before && (int)Property(Lesson(pair), "Verified") == 1,
            "extend_pair_credit");
        Note("PASS extend_return_transfer");

        // This window has no Preview tab. Only the original search lesson fits.
        await Choose(false, "simple");
        await Suggest("Suggested", true);
        Require(picker.SelectedItem == Lesson(single) && State()["caseChanges"] == 0, "extend_suggestion");
        await Apply(true);
        Require(NoExtension() && State()["caseChanges"] == 1 && State()["matches"] == 30, "extend_from_suggestion");
        PressApp("refreshApp");
        Require(picker.Items.Count == 2 && (int)Property(Lesson(single), "Verified") == 2 &&
            (int)Property(Lesson(single), "SuggestedVerifications") == 1 &&
            (int)Property(Lesson(pair), "Verified") == 1, "extend_suggestion_credit");
        Note("PASS extend_suggestion_excluded");
    }

    async Task CorrectionCases()
    {
        const string single = "Match case · on";
        const string original = "Whole word · on → Match case · on";
        const string corrected = "Whole word · on → Match case · off";
        var picker = (ComboBox)Get(Apps, "appSkills");
        void Check(string id, int match, int word, int caseChanges, int wordChanges, int matches)
        {
            Require(!fixture.HasExited && AppWindows.SelectedItem != null &&
                AppWindows.SelectedItem == AppWindowFor(fixture), id + "_owner");
            var state = State();
            Require(state["caseOn"] == match && state["wordsOn"] == word && state["matches"] == matches &&
                state["caseChanges"] == caseChanges && state["wordsChanges"] == wordChanges, id);
        }
        // Check every saved field in order, independently of the order in
        // which reflection enumerates the serializer's object properties.
        object[] Unrelated() => picker.Items.Cast<object>().Where(l =>
            l.ToString() != original && l.ToString() != corrected).ToArray();
        string[] OtherLessons() => Unrelated().Select(LessonState).ToArray();
        long ReloadPair(string label, int verified)
        {
            var prior = picker.SelectedItem;
            PressApp("refreshApp");
            var saved = picker.SelectedItem;
            Require(saved != prior && saved?.ToString() == label && (int)Property(saved, "Demonstrations") == 1 &&
                (int)Property(saved, "Verified") == verified && (int)Property(saved, "SuggestedVerifications") == 0,
                "pair_reload_" + verified);
            return (long)Property(saved, "Revision");
        }

        await Choose(true);
        await Teach("caseFlag", true, single);
        Check("correction_single", 1, 0, 1, 0, 30);
        var singleRevision = (long)Property(picker.SelectedItem, "Revision");
        var singleVerified = (int)Property(picker.SelectedItem, "Verified");
        int count = picker.Items.Count;
        // The full suite already has the reverse pair. It must survive this correction too.
        var unchanged = OtherLessons();
        string serialized = Json.Serialize(Unrelated());
        void CheckOthers(string point)
        {
            var actual = OtherLessons();
            Require(actual.Length == unchanged.Length, point + "_count_" + actual.Length + "_" + unchanged.Length);
            for (int i = 0; i < actual.Length; i++)
                Require(actual[i] == unchanged[i], point + "_changed_" + i);
            if (Json.Serialize(Unrelated()) != serialized)
                Note("same_fields_different_json_" + point);
        }
        await Choose(true);
        await Teach("wordFlag", true, original, "caseFlag");
        Check("original_example", 1, 1, 1, 1, 10);
        var oldRevision = ReloadPair(original, 0);
        CheckOthers("first_added");
        await Choose(false);
        await Preview();
        Check("original_preview", 0, 0, 0, 0, 70);
        await Apply(true);
        Check("original_transfer", 1, 1, 1, 1, 10);
        Require(ReloadPair(original, 1) == oldRevision, "original_credit");
        CheckOthers("first_used");
        Note("PASS original_pair_transfer");

        await Choose(false, "case-on");
        Check("correction_start", 1, 0, 0, 0, 30);
        await Teach("WholeToken", true, corrected, "RespectCase", nextDesired: false);
        Require(Caption.StartsWith($"Learned · {corrected}. Replaced {original}."), "correction_notice");
        Check("correction_example", 0, 1, 1, 1, 40);
        var revision = ReloadPair(corrected, 0);
        Require(revision > oldRevision, "correction_revision");
        Require(picker.Items.Count == count + 1, "correction_total_" + picker.Items.Count + "_" + count);
        Require(!picker.Items.Cast<object>().Any(l => l.ToString() == original), "correction_kept_original");
        CheckOthers("corrected");
        Note("PASS correction_new_revision_no_credit");

        await Choose(true, "pair-on");
        await Preview();
        Require(Caption.Contains("Only step 2"), "correction_skip_preview");
        Check("correction_skip_start", 1, 1, 0, 0, 10);
        await Apply(true);
        Check("correction_skip_result", 0, 1, 1, 0, 40);
        Require(ReloadPair(corrected, 1) == revision, "correction_skip_credit");
        Note("PASS correction_only_second_step");

        await Choose(true, "case-on");
        await Preview();
        Require(Caption.Contains("Both steps"), "correction_both_preview");
        Check("correction_both_start", 1, 0, 0, 0, 30);
        await Apply(true);
        Check("correction_both_result", 0, 1, 1, 1, 40);
        Require(ReloadPair(corrected, 2) == revision, "correction_both_credit");
        CheckOthers("corrected_used");
        Note("PASS correction_return_transfer");

        await Choose(false);
        picker.SelectedItem = picker.Items.Cast<object>().Single(l => l.ToString() == single);
        await Preview();
        Check("original_single_preview", 0, 0, 0, 0, 70);
        await Apply(true);
        Check("original_single_result", 1, 0, 1, 0, 30);
        PressApp("refreshApp");
        var pair = picker.Items.Cast<object>().Single(l => l.ToString() == corrected);
        Require((long)Property(picker.SelectedItem, "Revision") == singleRevision &&
            (int)Property(picker.SelectedItem, "Verified") == singleVerified + 1 &&
            (long)Property(pair, "Revision") == revision && (int)Property(pair, "Verified") == 2,
            "correction_independent_credit");
        Note("PASS correction_preserves_single");
    }

    async Task AppCases()
    {
        PressApp("apps");
        Require(((ComboBox)Get(Apps, "appSkills")).Items.Count == 0, "dirty_store");
        var accepted = (bool)Call(Apps, "PickDialog", new Func<bool>(() => { Call(desk, "Stop"); return true; }));
        Require(!accepted && !Busy, "cancelled_picker");
        Note("PASS stop_picker");
        await Choose(true);
        await Teach("caseFlag", true, "Match case");
        Require(State()["matches"] == 30, "case_example");
        await Choose(false);
        await Preview();
        Require(State()["caseChanges"] == 0, "preview_effect");
        await Apply(true);
        var state = State();
        Require(state["caseChanges"] == 1 && state["wordsChanges"] == 0 && state["matches"] == 30, "case_effect");
        Note("PASS case_forms_wpf");
        await Preview(false);
        Require(Caption.StartsWith("Already set") && State()["caseChanges"] == 1, "already");
        Note("PASS no_repeat");
        var picker = (ComboBox)Get(Apps, "appSkills");
        var preview = (Button)Get(Apps, "previewApp");
        int verified = (int)Property(picker.SelectedItem, "Verified");
        await Choose(false);
        await Preview();
        PressApp("applyApp");
        await WaitFor(() => !Busy || Caption.StartsWith("Sent once.") && State()["caseChanges"] == 1, "wait_after_dispatch");
        Require(Busy, "interrupted_too_late");
        PressApp("stopApp");
        Require(!Busy && Caption.StartsWith("Could not verify") && Caption.Contains("Stopped") &&
            (string)preview.Content == "Check result" && !((Button)Get(Apps, "applyApp")).IsEnabled, "offer_check");
        await Preview(false);
        Require(Caption.StartsWith("Already set") && Caption.Contains("History unchanged") &&
            State()["matches"] == 30 && State()["caseChanges"] == 1 && (string)preview.Content == "Preview in app" &&
            (int)Property(picker.SelectedItem, "Verified") == verified, "interrupted_readback");
        Note("PASS interrupted_one_change_no_credit");
        await Choose(false, "duplicate");
        await Preview(false);
        Require(Caption.StartsWith("More than") && State()["caseChanges"] == 0, "ambiguous");
        Note("PASS duplicate");
        await Choose(false, "late-duplicate");
        await Preview();
        File.WriteAllText(Evidence + ".duplicate", "1");
        await WaitFor(() => State()["hasDuplicate"] == 1, "duplicate_timeout");
        await Apply(false);
        Require(State()["caseChanges"] == 0 && State()["duplicateChanges"] == 0, "duplicate_effect");
        Note("PASS changed_after_preview");
        await Choose(false, "late-scroll");
        await Preview();
        Require(State()["first"] > 0, "list_not_in_middle");
        File.WriteAllText(Evidence + ".scroll", "1");
        await WaitFor(() => State()["first"] == 0, "scroll_timeout");
        await Apply(false);
        Require(State()["caseChanges"] == 0 && Caption.StartsWith("The target"), "stale_profile");
        Note("PASS context_changed_after_preview");
        await Choose(false, "revert");
        await Preview();
        await Apply(false);
        Require(State()["caseChanges"] == 2 && State()["matches"] == 70, "revert_effect");
        Require((string)preview.Content == "Check result", "revert_offer");
        await Preview(false);
        Require(Caption.StartsWith("Not set") && State()["caseChanges"] == 2 &&
            (int)Property(picker.SelectedItem, "Verified") == verified, "revert_readback");
        await Preview();
        Require(State()["caseChanges"] == 2, "revert_fresh_preview");
        Note("PASS revert");
        await Choose(false, "case-on");
        await Teach("RespectCase", false, "Match case");
        await Choose(true, "case-on");
        await Preview();
        await Apply(true);
        Require(State()["caseChanges"] == 1 && State()["matches"] == 70, "reverse_effect");
        Note("PASS reverse_and_relearn");
        await Choose(false);
        await Teach("WholeToken", true, "Whole word");
        await Choose(true);
        await Preview();
        await Apply(true);
        Require(State()["wordsChanges"] == 1 && State()["caseChanges"] == 0 && State()["matches"] == 40, "word_effect");
        Note("PASS other_control");
        await ScrollCases();
        await RankCases();
        await ProfileCases();
        await TabCases();
        await PositionCases();
        await PairCases();
        await CorrectionCases();
    }

    async Task ScrollCases()
    {
        int previous = ((ComboBox)Get(Apps, "appSkills")).Items.Count;
        await Choose(true);
        await Teach("noteLines", true, "Scroll to bottom");
        Require(State()["last"] == 79 && State()["first"] > 0, "bottom_example");
        await Choose(false);
        await Preview();
        await Apply(true);
        Require(State()["last"] == 79 && State()["first"] > 0, "bottom_effect");
        Note("PASS bottom");
        await Choose(false);
        await Teach("SearchResults", false, "Scroll to top");
        await Choose(true);
        int deactivations = State()["deactivations"];
        await Preview();
        await Apply(true);
        Require(State()["first"] == 0, "top_effect");
        Require(State()["deactivations"] == deactivations, "list_lost_focus");
        Note("PASS top");
        await Choose(false);
        await Preview();
        PressApp("applyApp");
        PressApp("stopApp");
        Require(!Busy && State()["first"] > 0 && !((Button)Get(Apps, "applyApp")).IsEnabled, "stop");
        Note("PASS stop_before_action");
        PressApp("forgetApp");
        PressApp("refreshApp");
        Require(((ComboBox)Get(Apps, "appSkills")).Items.Count == previous, "wrong_count");
        Note("PASS forget_one");
    }
}
