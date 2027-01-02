using ReflexCore.Vision;
using System;
using System.Linq;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Threading;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    sealed partial class ReplayDesk
    {
        Window panel, toast;
        TextBlock message, notice, facts, hint, feedback, keyStatus;
        ComboBox slot, windows, speed;
        TextBox name;
        Button record, play, stop, undo, worked, missed, remember, compare, forget, fileCheck;
        System.Threading.CancellationTokenSource sampleJob;
        bool choosingOutput => sampleJob != null || taskPanel?.InPicker == true;
        TextBlock checkHint;
        ReplayTrace trace;
        FrameworkElement setup, keysPanel;
        bool updating;
        readonly DispatcherTimer hide = new() { Interval = TimeSpan.FromSeconds(4) };
        internal bool Active => Busy || DoingTask || ReplayAppRun.DispatchPending;

        void HideNotice()
        {
            hide.Stop();
            toast?.Close();
            toast = null;
        }

        string Binding(int key) => registered[key] ? "Ctrl+Shift+F" + library.Keys[key] : "";
        string Footer => !Busy ? "" : Listening && registered[Record]
            ? "\n" + Binding(Record) + " to save  ·  Esc to discard"
            : Listening ? "\nReturn to Studio to save  ·  Esc to discard" : "\nEsc to stop";

        void Progress(string line, int now)
        {
            lastProgress = now;
            status = line;
            if (message != null) message.Text = line;
            if (Exporting && panel != null) transferState.Text = line;
            if (UsingApp) taskPanel?.ShowAppStatus(line);
            if (toast != null) UpdateNotice(line, UsingApp ? appRun : null);
        }

        void UpdateNotice(string line, ReplayAppRun app)
        {
            notice.Text = $"ReflexReplay  ·  {NoticeTitle}\n{line}{Footer}";
            if (!toast.IsVisible) toast.Show();
            if (app == null || !toast.IsLoaded) return;
            // Transparent notifications can still obscure the very header
            // that the operator needs to see. Compare screen pixels with
            // screen pixels, reserving room for the next wrapped instruction.
            double height = Math.Max(144, toast.ActualHeight);
            var top = toast.PointToScreen(new Point());
            var corner = toast.PointToScreen(new Point(toast.Width, height));
            if (!app.CoversControl(new Rect(top, corner))) return;
            var work = SystemParameters.WorkArea;
            double away = toast.Top < work.Top + work.Height / 2 ?
                Math.Max(work.Top, work.Bottom - height - 24) : work.Top + 24;
            var shift = toast.PointToScreen(new Point(0, away - toast.Top)) - top;
            if (!app.CoversControl(new Rect(top + shift, corner + shift))) toast.Top = away;
        }

        void Say(string line) => ShowNotice(line, UsingApp ? appRun : null);

        void ShowNotice(string line, ReplayAppRun app)
        {
            if (disposed) return;
            status = line;
            if (UsingApp) taskPanel?.ShowAppStatus(line);
            if (Busy && Exporting && panel != null) transferState.Text = line;
            Refresh();
            hide.Stop();
            if (app?.Passive == true && Busy && panel?.IsActive == true) { HideNotice(); return; }
            if (toast == null)
            {
                notice = Detail("", 13);
                toast = studio.CreateNotice(notice);
                toast.Closed += (_, _) => { hide.Stop(); toast = null; };
                hide.Tick -= Timeout;
                hide.Tick += Timeout;
            }
            UpdateNotice(line, app);
            if (!Busy) hide.Start();
        }

        void Timeout(object sender, EventArgs e) => HideNotice();

        static ComboBox Picker(string label, params string[] options)
        {
            var box = new ComboBox { MinHeight = 32, VerticalContentAlignment = VerticalAlignment.Center };
            AutomationProperties.SetName(box, label);
            foreach (var value in options) box.Items.Add(value);
            return box;
        }

        Button Button(string label, Action invoke, bool primary = false)
        {
            var b = studio.LivingButton(label, invoke, primary);
            // The action changes with the caption (Record, Save, Re-record).
            b.SetBinding(AutomationProperties.NameProperty,
                new System.Windows.Data.Binding(nameof(ContentControl.Content)) { Source = b });
            b.Margin = new Thickness(0, 0, 8, 3);
            return b;
        }

        static DockPanel Row(UIElement fill, params UIElement[] end)
        {
            var row = new DockPanel();
            foreach (var item in end.Reverse()) { DockPanel.SetDock(item, Dock.Right); row.Children.Add(item); }
            row.Children.Add(fill);
            return row;
        }

        int RequestedPace(ReplayTake recording) =>
            library.Selected.Speed == 0 ? recording.SuggestedPace() : library.Selected.Speed - 1;

        void SetSpeed()
        {
            if (updating || speed.SelectedIndex < 0 || Busy) return;
            PausePreview();
            var preset = library.Selected;
            int prior = preset.Speed;
            if (speed.SelectedIndex == prior) return;
            if (!Commit(() => preset.Speed = speed.SelectedIndex, () => preset.Speed = prior))
                speed.SelectedIndex = prior;
            Refresh();
        }

        // Rehearsal has no target, Windows input registration or control lease.
        readonly DispatcherTimer preview = new() { Interval = TimeSpan.FromMilliseconds(33) };
        readonly System.Diagnostics.Stopwatch previewTime = new();
        Slider scrub;
        FrameworkElement rehearsal;
        Button previewButton;
        TextBlock position;
        int offset;

        FrameworkElement PreviewControls()
        {
            scrub = new Slider { Minimum = 0, SmallChange = 1, LargeChange = 1, TickFrequency = 1,
                IsSnapToTickEnabled = true, IsMoveToPointEnabled = true, VerticalAlignment = VerticalAlignment.Center };
            AutomationProperties.SetName(scrub, "Preview step without moving the mouse");
            scrub.ValueChanged += (_, _) => RenderStep();
            scrub.PreviewMouseDown += (_, _) => PausePreview();
            scrub.PreviewKeyDown += (_, _) => PausePreview();
            previewButton = Button("Preview", () =>
            {
                if (preview.IsEnabled) { PausePreview(); return; }
                var saved = library.Selected.Take;
                if (saved == null || Busy) return;
                if (scrub.Value >= scrub.Maximum) scrub.Value = 0;
                offset = saved.Steps[(int)scrub.Value].Ms;
                previewButton.Content = "Pause";
                previewTime.Restart();
                preview.Start();
            });
            preview.Tick -= Advance;
            preview.Tick += Advance;
            position = Detail("", 12);
            position.Width = 182;
            position.VerticalAlignment = VerticalAlignment.Center;
            var row = Row(scrub, position);
            DockPanel.SetDock(previewButton, Dock.Left);
            row.Children.Insert(0, previewButton);
            return row;
        }

        void Advance(object sender, EventArgs args)
        {
            var saved = library.Selected.Take;
            if (Busy || saved == null || panel == null) { PausePreview(); return; }
            long ms = offset + previewTime.ElapsedMilliseconds * ReplayTake.Rate(RequestedPace(saved)) / 100;
            int i = (int)scrub.Value;
            while (i + 1 < saved.Steps.Count && saved.Steps[i + 1].Ms <= ms) i++;
            scrub.Value = i;
            if (i == saved.Steps.Count - 1) PausePreview();
        }

        void RenderStep()
        {
            var saved = trace.Take;
            if (saved == null) return;
            int i = Math.Min((int)scrub.Value, saved.Steps.Count - 1);
            var step = saved.Steps[i];
            position.Text = $"  {i + 1}/{saved.Steps.Count}  ·  {step.Ms / 1000.0:0.00}s  ·  {step.Op}";
            trace.Selected = i;
            trace.InvalidateVisual();
        }

        void PausePreview()
        {
            preview.Stop();
            previewTime.Stop();
            if (previewButton != null) previewButton.Content = "Preview";
        }

        // Used by Studio's existing -UiSmoke path. No HWND hooks, settings
        // directory, external windows or input dispatch are needed.
        ReplayDesk(StudioWindow shell)
        {
            studio = shell;
            library = new ReplayLibrary();
            blocked = true;
        }

        internal static void VerifyPanel(StudioWindow shell)
        {
            ReplayAppMemory.SelfTest();
            ReplayAppPosition.SelfTest();
            ReplayAppSurface.CheckTabOrder();
            if (ReplayAppRun.TeachingExpired(39000, 25000) || !ReplayAppRun.TeachingExpired(39000, 8000) ||
                !ReplayAppRun.TeachingExpired(120001, 119000) ||
                ReplayAppRun.WindowLimit(ReplayAppMode.ReadScale, -1, true) != 30000 ||
                ReplayAppRun.WindowLimit(ReplayAppMode.ReadScale, 1100, false) != 91100 ||
                ReplayAppRun.WindowLimit(ReplayAppMode.ReadScale, 1100, true) != 96100 ||
                ReplayAppRun.WindowLimit(ReplayAppMode.Apply, 1100, true) != 30000 ||
                ReplayAppRun.WindowLimit(ReplayAppMode.PreviewScale, 1100, false) != 30000)
                throw new InvalidOperationException("Replay lesson progress limits failed.");
            var desk = new ReplayDesk(shell);
            var sample = desk.library.Selected.Take = new ReplayTake { Width = 960, Height = 540 };
            sample.Steps.Add(new ReplayStep { X = 100, Y = 200, Op = ReplayOp.Press });
            sample.Steps.Add(new ReplayStep { X = 200, Y = 200, Op = ReplayOp.Release, Ms = 100 });
            try
            {
                desk.Show();
                desk.panel.UpdateLayout();
                desk.scrub.Value = 1;
                if (AutomationProperties.GetName(desk.record) != "Re-record" ||
                    desk.trace.Selected != 1 || desk.record.IsEnabled || desk.play.IsEnabled ||
                    desk.slot.Items.Count != ReplayLibrary.Count || desk.windows.Items.Count != 0)
                    throw new InvalidOperationException("Replay preview did not open in isolation.");
            }
            finally { desk.panel?.Close(); }
        }

        void ForgetView()
        {
            expected = null;
            output = null;
            ClearLastPlaybackFile();
        }

        // Both pickers read the same private sample. Stop, a new selection
        // or a closed panel invalidates a late read before it can bind.
        async void ChooseOutput(bool forTransfer)
        {
            if (Busy || disposed || panel == null || choosingOutput || fileJob != null ||
                (forTransfer ? lesson == null : expected == null)) return;
            if (forTransfer)
            {
                ClearTransfer(false);
                HideNotice();
                status = transferState.Text;
            }
            else if (output != null) { output = null; ClearLastPlaybackFile(); Say("File check removed."); return; }

            int epoch = permission;
            var owner = panel;
            var sample = expected;
            using var job = sampleJob = new System.Threading.CancellationTokenSource();
            bool Current() => sampleJob == job && panel == owner && !disposed && !Busy &&
                (forTransfer ? permission == epoch : expected == sample);
            Refresh();
            try
            {
                var dialog = new Microsoft.Win32.OpenFileDialog
                {
                    Title = forTransfer ? "Choose this test window's correct report.txt" :
                        "Choose a correct sample output · Local file up to 4 MiB",
                    CheckFileExists = true, CheckPathExists = true, Multiselect = false,
                    RestoreDirectory = true, DereferenceLinks = false, AddExtension = false
                };
                if (forTransfer) dialog.Filter = "Report (report.txt)|report.txt";
                if (dialog.ShowDialog(owner) != true || !Current()) return;
                string path = dialog.FileName;
                if (forTransfer && System.IO.Path.GetFileName(path) != "report.txt")
                    throw new System.IO.InvalidDataException();
                var token = job.Token;
                var proof = await System.Threading.Tasks.Task.Run(() => ReplayOutput.ReadSample(path, token), token);
                if (!Current()) return;
                if (!forTransfer)
                {
                    output = proof;
                    Say("Sample remembered. Move it aside before Play + check.");
                    return;
                }
                if (!proof.MatchesDigest(ReplayExportBinding.ReportDigest)) throw new System.IO.InvalidDataException();
                pickedResult = proof;
            }
            catch (Exception)
            {
                if (!Current()) return;
                if (forTransfer) status = transferState.Text = "Refused  ·  Choose a local report.txt for report 042 from this fixture.";
                else Say("Choose a nonempty local file up to 4 MiB, without links.");
                return;
            }
            finally
            {
                if (sampleJob == job) { sampleJob = null; Refresh(); }
            }
            StartExport(ExportMode.Result);
        }

        internal void Show()
        {
            if (disposed) return;
            if (panel != null)
            {
                if (panel.WindowState == WindowState.Minimized) panel.WindowState = WindowState.Normal;
                panel.Activate();
                return;
            }
            var shell = new StackPanel { Margin = new Thickness(18, 14, 18, 18) };
            var scroll = new ScrollViewer();
            panel = new Window
            {
                Owner = studio, Title = "ReflexReplay", Icon = studio.Icon,
                WindowStartupLocation = WindowStartupLocation.CenterOwner,
                Width = 654, Height = Math.Min(724, SystemParameters.WorkArea.Height - 24),
                MinWidth = 540, MinHeight = 380, ShowInTaskbar = false,
                Content = scroll
            };
            studio.ConfigureScroll(scroll, shell);
            var owner = panel;
            new WindowWheel(owner, () => studio.smooth && studio.DecorativeMotion && owner.IsActive);
            panel.Resources.MergedDictionaries.Add(studio.Resources);
            panel.SetResourceReference(BackgroundProperty, "LivingPanel");
            panel.Closed += (_, _) => { PausePreview(); panel = null; message = null; Stop(); taskPanel = null; ForgetView(); ClearTransfer(true); ForgetFiles(); };
            panel.PreviewKeyDown += (_, e) => { if (e.Key == System.Windows.Input.Key.Escape) { PausePreview(); Stop(); } };
            var root = new StackPanel();
            taskPanel = new TaskPanel(this, shell, root);
            shell.Children.Add(root);
            Space(root, Detail("Record one window. Replay once. Move the mouse or press Esc to stop playback."), 4);

            var settings = new StackPanel();
            setup = settings;
            slot = Picker("Preset");
            slot.Width = 174;
            slot.Margin = new Thickness(0, 0, 8, 0);
            slot.SelectionChanged += (_, _) => { if (!updating) Select(slot.SelectedIndex); };
            name = new TextBox { MaxLength = 32, MinHeight = 32, Margin = new Thickness(0, 0, 8, 0) };
            name.SetResourceReference(StyleProperty, "LivingInput");
            AutomationProperties.SetName(name, "Preset name");
            var rename = Button("Rename", Rename);
            var firstRow = Row(name, rename);
            DockPanel.SetDock(slot, Dock.Left);
            firstRow.Children.Insert(0, slot);
            settings.Children.Add(firstRow);
            windows = Picker("Target window");
            windows.Margin = new Thickness(0, 0, 8, 0);
            windows.SelectionChanged += (_, _) =>
            {
                if (updating || Busy) return;
                ChangeTarget(windows.SelectedItem as VisionWindowSource);
                Refresh();
            };
            Space(settings, Row(windows, Button("Refresh", RefreshWindows)), 10);
            Space(root, settings, 16);

            var controls = new WrapPanel();
            record = Button("Record", () =>
            {
                if (Listening) SaveRecording();
                else Begin(Record, bindings[library.Active]);
            });
            play = Button("Play once", () => Begin(Play, bindings[library.Active]), true);
            stop = Button("Stop", Stop);
            undo = Button("Undo replace", Undo);
            speed = Picker("Playback speed", "Adaptive", "75%", "100%", "125%");
            speed.SelectedIndex = library.Selected.Speed;
            speed.SelectionChanged += (_, _) => SetSpeed();
            speed.Width = 118;
            foreach (var item in new UIElement[] { record, play, stop, undo, speed }) controls.Children.Add(item);
            Space(root, controls, 12);
            message = Detail("", 13);
            message.SetResourceReference(TextBlock.ForegroundProperty, "Accent2");
            Space(root, message, 8);
            Space(root, Detail("Switch to the target within 10 seconds. Record left clicks, drags and scrolling. Return to Studio to save.", 12), 5);
            var checks = new WrapPanel();
            remember = Button("Remember view", () => Begin(Remember, bindings[library.Active]));
            compare = Button("Play + check", () => Begin(Compare, bindings[library.Active]));
            fileCheck = Button("Check file…", () => ChooseOutput(false));
            forget = Button("Forget view", () => { ForgetView(); Say("Expected view and file check cleared."); });
            remember.ToolTip = "Switch to the selected window showing the result you expect. Keep it still for three readings.";
            compare.ToolTip = "Reset the target first. Play once and compare the selected window with the remembered view.";
            checks.Children.Add(remember);
            checks.Children.Add(compare);
            checks.Children.Add(fileCheck);
            checks.Children.Add(forget);
            Space(root, checks, 12);
            checkHint = Detail("", 12);
            Space(root, checkHint, 3);
            Space(root, FilePanel(), 12);
            Space(root, ExportPanel(), 8);

            var card = new StackPanel { Margin = new Thickness(14) };
            facts = Heading("", 15);
            facts.TextWrapping = TextWrapping.Wrap;
            card.Children.Add(facts);
            trace = new ReplayTrace { Height = 108, IsHitTestVisible = false };
            Space(card, trace, 8);
            rehearsal = PreviewControls();
            Space(card, rehearsal, 6);
            hint = Detail("", 12);
            Space(card, hint, 5);
            feedback = Detail("", 12);
            feedback.VerticalAlignment = VerticalAlignment.Center;
            worked = Button("Worked", () => Rate(true));
            missed = Button("Missed", () => Rate(false));
            Space(card, Row(feedback, worked, missed), 8);
            Space(root, studio.LivingCard(card), 14);
            keysPanel = ShortcutPanel();
            Space(root, keysPanel, 12);
            ShowSlot();
            bool openTasks = !blocked && !Busy && !library.Slots.Any(s => s.Take != null);
            if (!blocked && !openTasks) RefreshWindows();
            panel.Show();
            if (openTasks) taskPanel.Switch(true);
        }

        FrameworkElement ShortcutPanel()
        {
            var content = new StackPanel { Margin = new Thickness(14, 10, 14, 12) };
            var toggle = new Sw(registered.Any(x => x));
            AutomationProperties.SetName(toggle, "Global replay shortcuts");
            keyStatus = Detail("");
            var combos = new ComboBox[registered.Length];
            var names = new[] { "Record / save", "Play / stop", "Next preset", "Select 1", "Select 2", "Select 3", "Select 4", "Select 5" };
            var boxes = new WrapPanel { Margin = new Thickness(0, 8, 0, 0) };
            for (int i = 0; i < combos.Length; i++)
            {
                var cell = new StackPanel { Width = 122, Margin = new Thickness(0, 0, 10, 8) };
                cell.Children.Add(Detail(names[i], 12));
                var box = combos[i] = Picker(names[i]);
                box.Items.Add("Off");
                for (int k = 1; k <= 11; k++) box.Items.Add("F" + k);
                box.SelectedIndex = library.Keys[i];
                Space(cell, box, 4);
                boxes.Children.Add(cell);
            }
            var apply = Button("Apply", () =>
            {
                Configure(toggle.On, combos.Select(c => c.SelectedIndex).ToArray());
                toggle.Put(registered.Any(x => x));
            });
            toggle.VerticalAlignment = VerticalAlignment.Center;
            toggle.Margin = new Thickness(10, 0, 12, 0);
            content.Children.Add(Row(Heading("Global shortcuts", 16), toggle, apply));
            Space(content, keyStatus, 5);
            var expander = new Expander
            {
                Header = "Customize Ctrl + Shift + F key", Content = boxes
            };
            expander.SetResourceReference(ForegroundProperty, "Text");
            Space(content, expander, 6);
            Space(content, Detail("Record starts in the focused app. Play needs the selected window. Shortcuts stay active while Studio runs.", 12), 7);
            return studio.LivingCard(content);
        }

        void ChangeTarget(VisionWindowSource selected)
        {
            // Only the demonstrated action can follow a window switch.
            HideNotice();
            ForgetView();
            ClearTransfer(false);
            pending = null;
            bindings[library.Active] = selected;
            status = selected == null ? "Choose a visible window to continue." :
                lesson != null ? "Window changed. Bind a new result in the selected test app." :
                library.Selected.Take == null ? "Window selected. Record one demonstration." :
                "Window selected. Preview the recording before playback.";
        }

        void RefreshWindows()
        {
            if (Busy || panel == null) return;
            updating = true;
            try
            {
                var current = bindings[library.Active];
                var list = ObservationWindows.Choices();
                var match = list.FirstOrDefault(c => c.SameWindow(current));
                if (current != null && match == null) ChangeTarget(null);
                windows.ItemsSource = list;
                windows.SelectedItem = bindings[library.Active] = match;
                if (list.Count == 0 && !blocked) status = "No visible app windows. Open one and refresh.";
            }
            finally { updating = false; }
            Refresh();
        }

        void ShowSlot()
        {
            if (panel == null) return;
            ClearTransfer(true);
            updating = true;
            try
            {
                slot.ItemsSource = library.Slots.Select((s, i) => $"{i + 1}  ·  {s.Name}").ToArray();
                slot.SelectedIndex = library.Active;
                PausePreview();
                name.Text = library.Selected.Name;
                speed.SelectedIndex = library.Selected.Speed;
                var bound = bindings[library.Active];
                if (bound != null && !windows.Items.Cast<VisionWindowSource>().Any(w => w.SameWindow(bound)))
                    windows.ItemsSource = ObservationWindows.Choices();
                windows.SelectedItem = windows.Items.Cast<VisionWindowSource>().FirstOrDefault(w => w.SameWindow(bound));
                trace.Take = library.Selected.Take;
                scrub.Maximum = (trace.Take?.Steps.Count ?? 1) - 1;
                scrub.Value = 0;
                RenderStep();
            }
            finally { updating = false; }
            Refresh();
        }

        void Refresh()
        {
            if (panel == null) return;
            message.Text = status;
            taskPanel?.RefreshMode();
            bool available = !Busy && !blocked && fileJob == null && !choosingOutput && !DoingTask;
            RefreshFiles();
            RefreshTransfer(available);
            keysPanel.IsEnabled = setup.IsEnabled = speed.IsEnabled = available;
            var saved = library.Selected.Take;
            var selected = bindings[library.Active] != null;
            play.IsEnabled = available && selected && saved != null;
            remember.IsEnabled = play.IsEnabled;
            compare.IsEnabled = play.IsEnabled && expected != null;
            forget.Visibility = expected == null ? Visibility.Collapsed : Visibility.Visible;
            forget.IsEnabled = available;
            fileCheck.Visibility = forget.Visibility;
            fileCheck.IsEnabled = available;
            fileCheck.Content = output == null ? "Check file…" : "Remove file check";
            fileCheck.ToolTip = output == null ? "Choose an example, then move it aside. Replay checks for a new file at that path." :
                "Keep the expected screen and stop checking the file. The file stays on disk.";
            checkHint.Text = expected == null
                ? "Optional visual check. Remember the final view of the selected window. Only tile fingerprints stay in memory while this panel is open."
                : (expected.Button.IsEmpty ? "Full view." : "Excludes the last pushbutton to ignore hover.") +
                  (output == null ? " Reset the window. Play + check watches the result for 5.5 seconds. Add a file check for an export."
                  : " Move the sample aside and reset the window. Replay checks both the screen and the new file for 5.5 seconds.");
            if (lastPlaybackFile != null)
                checkHint.Text = "Compare exports can check this exact file against a rule. Use Stable columns to teach from reviewed CSV or TSV results.";
            record.Content = Listening ? "Save" : saved != null ? "Re-record" : "Record";
            record.IsEnabled = Listening || available && selected;
            stop.IsEnabled = Busy || fileJob != null || choosingOutput;
            undo.IsEnabled = available && library.Selected.Previous != null;
            facts.Text = saved == null ? "No recording yet" :
                $"{saved.GestureText}  ·  {saved.Duration / 1000.0:0.0}s  ·  {saved.Width} × {saved.Height}";
            trace.Visibility = rehearsal.Visibility = saved == null ? Visibility.Collapsed : Visibility.Visible;
            rehearsal.IsEnabled = available;
            hint.Text = saved == null ? "Choose a preset name and a window to get started." :
                "Preview sends no input. Dots show clicks, lines show drags, bars show scrolling.";
            bool ask = available && pending != null && pending == saved;
            worked.Visibility = missed.Visibility = ask ? Visibility.Visible : Visibility.Collapsed;
            feedback.Text = ask ? "How did that run go?" :
                saved == null ? "Saved on this PC for this Windows user." :
                $"{saved.Worked.Sum()} worked  ·  {saved.Missed.Sum()} missed  ·  Adaptive speed {ReplayTake.Rate(saved.SuggestedPace())}%";
            keyStatus.Text = registered.Any(x => x)
                ? string.Join("    ", Enumerable.Range(0, 3).Where(i => registered[i])
                    .Select(i => new[] { "Record ", "Play ", "Next " }[i] + Binding(i)))
                : "Off  ·  Turn on and apply to use shortcuts from another app.";
            if (keyStatus.Text.Length == 0) keyStatus.Text = "Direct preset shortcuts active.";
        }

        void Rename()
        {
            string value = name.Text.Trim();
            var s = library.Selected;
            var old = s.Name;
            if (value.Length == 0 || value.Any(char.IsControl)) { Say("Enter a name of 1–32 characters."); return; }
            if (!Commit(() => s.Name = value, () => s.Name = old)) return;
            ShowSlot();
            Say("Preset renamed.");
        }

        void Undo()
        {
            var s = library.Selected;
            if (Busy || s.Previous == null) return;
            void Swap() => (s.Take, s.Previous) = (s.Previous, s.Take);
            if (!Commit(Swap, Swap)) return;
            ForgetView();
            bindings[library.Active] = null;
            pending = null;
            ShowSlot();
            Say("Previous take restored. Choose its window.");
        }
    }

    // Only the recorded positions are drawn. No background image or app content.
    sealed class ReplayTrace : FrameworkElement
    {
        internal ReplayTake Take;
        internal int Selected;
        protected override void OnRender(DrawingContext dc)
        {
            if (Take == null || ActualHeight < 16 || ActualWidth < 16) return;
            var accent = (Brush)FindResource("Accent2");
            var border = new Pen((Brush)FindResource("LivingLine"), 1);
            var line = new Pen(accent, 1.6);
            double scale = Math.Min((ActualWidth - 10) / Take.Width, (ActualHeight - 10) / Take.Height);
            double width = Take.Width * scale, height = Take.Height * scale;
            double x = (ActualWidth - width) / 2, y = (ActualHeight - height) / 2;
            dc.DrawRoundedRectangle(null, border, new Rect(x, y, width, height), 4, 4);
            var last = new Point();
            foreach (var s in Take.Steps)
            {
                var p = new Point(x + s.X * scale, y + s.Y * scale);
                if (s.Op == ReplayOp.Press) dc.DrawEllipse(accent, null, p, 3, 3);
                else if (s.Op == ReplayOp.Wheel) dc.DrawLine(line, p, new Point(p.X, p.Y - 5 * Math.Sign(s.Wheel)));
                else dc.DrawLine(line, last, p);
                last = p;
            }
            var step = Take.Steps[Selected];
            var focus = new Point(x + step.X * scale, y + step.Y * scale);
            dc.DrawEllipse(null, new Pen((Brush)FindResource("Text"), 2), focus, 5, 5);
        }
    }
}
