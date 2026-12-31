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
        if (args.Length != 3 || args[0] is not ("--allow-owned-apps" or "--manual" or "--position" or "--tabs" or "--pairs" or "--choices" or "--scroll") || !File.Exists(args[1]) ||
            !Directory.Exists(args[2]) || Directory.EnumerateFileSystemEntries(args[2]).Any()) return 2;
        string run = Path.GetFullPath(args[2]);
        var app = new Application { ShutdownMode = ShutdownMode.OnExplicitShutdown };
        int exit = 1;
        app.Dispatcher.BeginInvoke(new Action(async () =>
        {
            ReplayLab host = null;
            try
            {
                host = new ReplayLab(Path.GetFullPath(args[1]), run, run, false, false);
                host.Open();
                if (args[0] == "--manual") await host.LearnByHand();
                else
                {
                    await host.Consent();
                    if (args[0] == "--position") { host.PressApp("apps"); await host.PositionCases(); }
                    else if (args[0] == "--tabs") await host.TabCases();
                    else if (args[0] == "--pairs") { host.PressApp("apps"); await host.PairCases(); }
                    else if (args[0] == "--choices") { host.PressApp("apps"); await host.ProfileCases(); }
                    else if (args[0] == "--scroll") { host.PressApp("apps"); await host.ScrollCases(); }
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
    async Task LearnByHand()
    {
        var panel = (Window)Get(desk, "panel");
        var examples = new List<Process>();
        try
        {
            foreach (string name in new[] { "FindForms", "FindWpf" })
            {
                string path = Path.Combine(scratch, name + ".json");
                examples.Add(Process.Start(new ProcessStartInfo(Bin(name), "\"" + path + "\" showcase")
                    { UseShellExecute = false, WorkingDirectory = scratch }));
                await WaitFor(() => File.Exists(path), "example_timeout");
            }
            if (!panel.IsVisible) return;
            PressApp("apps");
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
    async Task Consent()
    {
        var panel = (Window)Get(desk, "panel");
        var page = (StackPanel)((ScrollViewer)panel.Content).Content;
        var start = new Button { Content = "Run app checks", MinHeight = 38 };
        var box = new StackPanel { Margin = new Thickness(0, 0, 0, 12) };
        box.Children.Add(new TextBlock {
            Text = "Windows test · Two temporary search windows will take focus. Use Esc to stop.",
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

    async Task Choose(bool forms, string mode = "normal")
    {
        CloseAppFixture();
        Evidence = Path.Combine(scratch, (++appId).ToString() + ".json");
        var name = forms ? "FindForms" : "FindWpf";
        fixture = Process.Start(new ProcessStartInfo(Bin(name), "\"" + Evidence + "\" " + mode)
            { UseShellExecute = false, WorkingDirectory = scratch });
        await WaitFor(() =>
        {
            fixture.Refresh();
            Require(!fixture.HasExited, "child_exit_" + name);
            return File.Exists(Evidence) && fixture.MainWindowHandle != IntPtr.Zero;
        }, "not_ready_" + name);
        await Task.Delay(220);
        PressApp("refreshApp");
        var target = AppWindows.Items.Cast<object>().SingleOrDefault(w =>
            (int)Property(w, "Pid") == fixture.Id && (IntPtr)Property(w, "Window") == fixture.MainWindowHandle);
        Require(target != null, "window_missing_" + name);
        AppWindows.SelectedItem = target;
        Note("window_" + name + "_" + mode + "_front_" + Method("ControlWindow", "Foreground", target) +
            "_current_" + Method("ControlWindow", "Current", target));
        Require(Caption.Contains("window") || Caption.Contains("action"), "selection");
        var controls = await Task.Run(() => (Array)Method("ReplayAppSurface", "Read", target, CancellationToken.None));
        Note("controls_" + string.Join("_", controls.Cast<object>().Select(c => Get(c, "Action").ToString())));
    }

    Dictionary<string, int> State(string suffix = "")
    {
        for (int i = 0; ; ++i)
        {
            try { return Json.Deserialize<Dictionary<string, int>>(File.ReadAllText(Evidence + suffix)); }
            catch (IOException) when (i < 5) { Thread.Sleep(20); }
        }
    }

    [DllImport("user32.dll")] static extern bool ScreenToClient(IntPtr w, ref System.Drawing.Point p);

    async Task Teach(string kind, bool desired, string goal, string next = null)
    {
        Note("teach_" + kind + "_" + desired);
        PressApp(next == null ? "teachApp" : "teachPair");
        await Task.Delay(420);
        Note("focus_" + Method("ControlWindow", "Foreground", AppWindows.SelectedItem));
        await WaitFor(() => !Busy || Caption.StartsWith("Ready ·"), "wait_ready", 14000);
        Require(Busy && Caption.StartsWith("Ready ·"), "not_armed_" + Phase());
        await Gesture(kind, desired);
        if (next != null)
        {
            await WaitFor(() => !Busy || Caption.StartsWith("Ready · Step 2"), "first_timeout");
            Require(Busy, "first_failed_" + Phase());
            await Gesture(next, true);
        }
        await WaitFor(() => !Busy, "lesson_timeout", 7000);
        Require(Caption.StartsWith("Learned · " + goal), "lesson_" + kind + "_" + Phase());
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
            Require(!fixture.HasExited && (bool)Method("ControlWindow", "Foreground", item) &&
                InputMark() == input && !(bool)StudioType("ControlWindow").GetProperty("Escape", Static).GetValue(null),
                "source_interrupted");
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
            else if (kind == "Preview") ((SelectionItemPattern)a.GetCurrentPattern(SelectionItemPattern.Pattern)).Select();
            else ((TogglePattern)a.GetCurrentPattern(TogglePattern.Pattern)).Toggle();
        });
        Require(Busy && Get(desk, "appRun") == run, "lesson_interrupted_" + Phase() +
            "_front_" + Method("ControlWindow", "Foreground", item) + "_quiet_" + (InputMark() == input));
        if (!scroll) Sample(2);
    }

    static AutomationElement TeachingControl(IntPtr hwnd, int pid, string kind)
    {
        var root = AutomationElement.FromHandle(hwnd);
        Require(root.Current.ProcessId == pid, "wrong_fixture");
        if (kind == "Preview")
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
        Require(Caption.StartsWith("Verified ·") == success, "apply_" + Phase());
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
        await Choose(true, "tabs");
        await Teach("Preview", true, "Open Preview");
        Require(State()["tab"] == 1 && State()["tabChanges"] == 1, "tab_source");
        await Choose(false, "tabs");
        if (picker.Items.Count > 1) picker.SelectedIndex = 1;
        await Suggest("Suggested", true);
        Require(picker.SelectedItem.ToString() == "Open Preview" && State()["tab"] == 0 &&
            State()["tabChanges"] == 0, "tab_suggestion");
        await Apply(true);
        Require(State()["tab"] == 1 && State()["tabChanges"] == 1, "tab_transfer");
        await Suggest("No pending", false);
        Require(State()["tabChanges"] == 1, "tab_repeat");
        Note("PASS tab_forms_wpf");
    }

    async Task RankCases()
    {
        await Choose(true, "simple-on");
        await Suggest("Equally supported", false);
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

    async Task ProfileCases()
    {
        var picker = (ComboBox)Get(Apps, "appSkills");
        const string words = "Whole word · on", match = "Match case · on";
        // This time use demonstrations alone. Neither Russian window is
        // shown until both sets of English examples have been saved.
        foreach (var mode in new[] { "normal", "simple" })
        {
            for (int i = 0; i < 2; i++)
            {
                await Choose(true, mode);
                bool simple = mode == "simple";
                await Teach(simple ? "caseFlag" : "wordFlag", true, simple ? match : words);
            }
        }
        foreach (var mode in new[] { "simple-plus", "normal-plus", "simple", "normal" })
        {
            await Choose(false, mode);
            bool simple = mode.StartsWith("simple"), extended = mode.EndsWith("-plus");
            await Suggest(extended ? "Suggested from similar windows" : "Suggested from your recent choices", true);
            Require(picker.SelectedItem.ToString() == (simple ? match : words) &&
                State()["matches"] == 70, "preference_" + mode);
            await Apply(true);
            if (extended) Require(State()["wrapOn"] == 0, "new_control_effect");
            Require(State()["matches"] == (simple ? 30 : 40) &&
                (int)Property(picker.SelectedItem, "SuggestedVerifications") >= 1, "profile_effect_" + mode);
            Note("PASS portable_choice_" + mode);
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
            Note("PASS " + mode);
        }
        await Choose(true, "sibling");
        await WaitFor(() => File.Exists(Evidence + ".sibling"), "sibling_timeout");
        int first = State()["hwnd"], second = State(".sibling")["hwnd"];
        int other = fixture.MainWindowHandle.ToInt32() == first ? second : first;
        var target = AppWindows.Items.Cast<object>().Single(w => (int)Property(w, "Pid") == fixture.Id &&
            (IntPtr)Property(w, "Window") == new IntPtr(other));
        AppWindows.SelectedItem = target;
        Require(!(bool)Method("ControlWindow", "Current", target), "expected_secondary");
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
