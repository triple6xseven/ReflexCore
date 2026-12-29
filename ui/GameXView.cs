using ReflexCore.Vision;
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Media;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    const int GameXPage = 14;
    const string StrategyGamesTitle = "Strategy Games";
    readonly bool gameXInstalled = GameXProfile.Present;
    GameXView gameX;

    static bool IsStrategyGamesRequest(string text) =>
        string.Equals(text?.Trim(), StrategyGamesTitle, StringComparison.OrdinalIgnoreCase) ||
        string.Equals(text?.Trim(), "game x", StringComparison.OrdinalIgnoreCase);

    void ShowGameX(bool show)
    {
        if (!gameXInstalled)
        {
            ShowFieldLab(show);
            return;
        }
        if (show) gameX ??= new GameXView(this);
        if (gameX == null) return;
        if (!show) gameX.Leave();
        gameX.Panel.Visibility = show ? Visibility.Visible : Visibility.Collapsed;
        if (show) UpdateBackgroundChoices();
        gameX.UpdateBridge();
    }

    sealed partial class GameXView
    {
        internal readonly DockPanel Panel = new() { Margin = new Thickness(14, 8, 14, 14) };
        readonly StudioWindow studio;
        IDisposable glow;
        readonly ComboBox windows = new() { MinWidth = 128, VerticalAlignment = VerticalAlignment.Center };
        readonly ComboBox exercise = new() { MinWidth = 152, VerticalAlignment = VerticalAlignment.Center };
        readonly Button refresh, stop, scout, testVillage, tryAdjustment, random, here, goblins, reload;
        readonly Sw experimental = new(false)
        {
            Content = "Experimental", Margin = new Thickness(3, 0, 0, 5), Padding = new Thickness(4),
            Visibility = Visibility.Collapsed,
            ToolTip = "Use live cards for all village battles and choose the engine. Uncertain orders may miss. Fight here never teaches an opening from someone else's damage. Esc stops control."
        };
        readonly ComboBox engine = new()
        {
            ItemsSource = new[] { "Default", "Rust only", "Force AI model", "Rust + forced AI" },
            SelectedIndex = 0, MinWidth = 154, VerticalAlignment = VerticalAlignment.Center,
            Margin = new Thickness(10, 0, 0, 5), Visibility = Visibility.Collapsed,
            ToolTip = "Default compares openings. Rust only fixes a wide opening. AI modes use local CLIP to place spells. Rust takes over if CLIP is unavailable."
        };
        readonly Dictionary<(GameXAction Action, int Engine), AssaultMemory> assaults = new();
        readonly Expander training = new() { Header = "Practice" };
        readonly Expander lab = new() { Header = "Field lab · Watch a window or try a sample" };
        readonly Expander analysis = new() { Header = "Watch & review" };
        readonly List<Button> actions = new();
        readonly TextBlock target = Heading("Looking for the practice window…", 19);
        readonly TextBlock inputHint = Detail("", 12);
        readonly TextBlock state = Detail("", 14);
        readonly TextBlock screen = Heading("No reading", 17);
        readonly TextBlock steps = Detail("");
        readonly TextBlock plan = Detail("", 14);
        readonly TextBlock outcome = Heading("No score yet", 18);
        readonly TextBlock timing = Detail("");
        readonly TextBlock effects = Detail("");
        readonly List<VillageContract.Area> casts = new(2);

        void RefreshZones(bool clear = false)
        {
            if (casts.Count == 0) return;
            long now = Stopwatch.GetTimestamp();
            if (clear) casts.Clear();
            else casts.RemoveAll(z => z.Seconds(now) == 0);
            effects.Visibility = casts.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
            effects.Text = casts.Count == 0 ? "" : "Estimated · 5 tiles · " +
                string.Join(" · ", casts.Select(z => z.Label(now)));
            map.Zones = casts;
            map.InvalidateVisual();
            if (display?.Reviewing == false)
            {
                display.Map.Zones = casts;
                display.Map.InvalidateVisual();
            }
        }
        readonly TextBlock history = Detail("");
        readonly TextBlock summary = Detail("");
        readonly TextBlock signal = Detail("", 12);
        readonly TextBlock earlier = Detail("", 12);
        readonly TextBlock saved = Detail("");
        readonly TextBlock villageLog = Detail("");
        readonly TextBlock attempts = Detail("");
        readonly TextBlock receipt = Detail("", 12);
        PracticeAttempt[] recent = Array.Empty<PracticeAttempt>();
        PracticeRecord[] readings = Array.Empty<PracticeRecord>();
        Dictionary<Guid, PracticeIntent> requests = new();
        readonly TextBlock legend = Detail("", 12);
        readonly Viewbox diagram;
        readonly PracticeMap map = new() { Width = 330, Height = 176 };
        readonly Queue<string> messages = new();
        readonly PracticeOwner owner = new(Path.GetDirectoryName(PracticeRecord.Location));
        CancellationTokenSource activeRun => owner.Active?.Stop;
        internal bool HasControl => activeRun != null || owner.Armed || series != null;
        string profile;
        bool scanning;
        bool pendingObservation;
        string lastScreen;
        string[] names = Array.Empty<string>();

        internal GameXView(StudioWindow studio)
        {
            this.studio = studio;
            var top = new StackPanel { Margin = new Thickness(16, 12, 16, 12) };
            var title = new DockPanel();
            var badge = Label("PRIVATE SIMULATION", 11, "Accent2");
            DockPanel.SetDock(badge, Dock.Right);
            title.Children.Add(badge);
            title.Children.Add(target);
            top.Children.Add(title);
            var row = new DockPanel { Margin = new Thickness(0, 9, 0, 8) };
            refresh = studio.LivingButton("Refresh windows", Refresh);
            refresh.Margin = new Thickness(8, 0, 0, 0);
            DockPanel.SetDock(refresh, Dock.Right);
            row.Children.Add(refresh);
            AutomationProperties.SetName(windows, "Game window");
            AutomationProperties.SetName(exercise, "Exercise");
            exercise.Margin = new Thickness(0, 0, 8, 0);
            exercise.ToolTip = "Auto uses the current supported field or the first matching practice row.";
            row.Children.Add(windows);
            top.Children.Add(row);

            var startBar = new WrapPanel();
            var practice = new WrapPanel();
            var tools = new WrapPanel();
            exercise.Margin = new Thickness(0, 0, 8, 5);
            practice.Children.Add(exercise);
            random = studio.LivingButton("Random village", () => Start(GameXAction.Random), true);
            random.Margin = new Thickness(0, 0, 8, 5);
            random.Visibility = Visibility.Collapsed;
            random.ToolTip = "Start one private match from home, Battle or My Army. Uses the current army and displayed in-game gold. Older controllers read the cards on the field. Orders may miss.";
            AutomationProperties.SetAutomationId(random, "Random village");
            AutomationProperties.SetHelpText(random, (string)random.ToolTip);
            startBar.Children.Add(random);
            here = studio.LivingButton("Fight here", () => Start(GameXAction.Here));
            here.Margin = random.Margin;
            here.Visibility = Visibility.Collapsed;
            here.ToolTip = "Use the remaining cards on this field, including during battle. No new search. The card reader can miss orders.";
            AutomationProperties.SetAutomationId(here, "Fight here");
            AutomationProperties.SetHelpText(here, (string)here.ToolTip);
            startBar.Children.Add(here);
            goblins = studio.LivingButton("Random goblins", () => Start(GameXAction.Goblins));
            goblins.Margin = random.Margin;
            goblins.Visibility = Visibility.Collapsed;
            goblins.ToolTip = "Pick one visible orange marker in Single Player and fight there. Start at home or on the map. No matchmaking.";
            AutomationProperties.SetAutomationId(goblins, "Random goblins");
            AutomationProperties.SetHelpText(goblins, (string)goblins.ToolTip);
            startBar.Children.Add(goblins);
            Add(practice, "Scan & Battle", GameXAction.Play, "Discover the window, resume an idle session if needed, scan and play one practice.", true);
            stop = studio.LivingButton("Stop", Stop);
            stop.Margin = new Thickness(0, 0, 14, 5);
            stop.ToolTip = "Release control. The game stays open.";
            startBar.Children.Add(stop);
            scout = studio.LivingButton("Watch in Oracle", () => ObserveVillage(false));
            scout.Margin = new Thickness(0, 0, 8, 5);
            scout.ToolTip = "Start on the army screen. After a count drops, Scout checks the reserve at 5s and adjusts it 2s later if needed. No game input.";
            AutomationProperties.SetAutomationId(scout, "Scout new village");
            tools.Children.Add(scout);
            testVillage = studio.LivingButton("Check six frames", () => ObserveVillage(true));
            testVillage.Margin = scout.Margin;
            testVillage.ToolTip = "Test six views. Automatically adjust the largest stable count and check it on the next view. No game input.";
            tools.Children.Add(testVillage);
            Add(practice, "Find practice", GameXAction.Find, "Find the exercise and stop at its entry. An open field is left alone.");
            Add(practice, "Scan only", GameXAction.Check, "Read this window once. If the private reader cannot start after session verification, Scout checks the same window for up to six seconds. No game input or model.");
            Add(practice, "Plan only", GameXAction.Plan, "Compare routes and preview the local decision without sending input. Zoom out first if needed.");
            live = studio.LivingButton("Live view", ShowLive);
            live.Margin = new Thickness(0, 0, 8, 5);
            live.ToolTip = "Show the field, route scores and live actions in a separate window.";
            startBar.Children.Add(live);
            reload = studio.LivingButton("Reload game", () => Start(GameXAction.Reload));
            reload.Margin = live.Margin;
            reload.Visibility = Visibility.Collapsed;
            reload.ToolTip = "Resume an idle private game once. Check Home without opening a battle.";
            AutomationProperties.SetHelpText(reload, (string)reload.ToolTip);
            startBar.Children.Add(reload);
            AutomationProperties.SetAutomationId(experimental, "Experimental attack");
            AutomationProperties.SetHelpText(experimental, (string)experimental.ToolTip);
            AutomationProperties.SetAutomationId(engine, "Experimental engine");
            AutomationProperties.SetName(engine, "Experimental engine");
            ToolTipService.SetShowOnDisabled(engine, true);
            void ShowEngine()
            {
                if (activeRun != null || !experimental.On) return;
                state.Text = engine.SelectedIndex switch
                {
                    1 => "Rust only · Wide opening and live movement. No AI model.",
                    2 => "Force AI model · Local CLIP ranks spell targets. Rust handles movement and takes over on timeout.",
                    3 => "Rust + forced AI · Combine movement and local CLIP scores for spells. Rust takes over on timeout.",
                    _ => "Experimental · Adaptive opening and live targeting. Review results in Watch & review."
                };
            }
            engine.SelectionChanged += (_, _) => { ShowEngine(); RefreshTraining(); };
            experimental.Changed += on => {
                engine.IsEnabled = on && experimental.IsEnabled;
                RefreshInputChoices();
                RefreshTraining();
                if (on) ShowEngine();
                else if (activeRun == null) state.Text = "Default · Fight here uses the current field.";
            };
            startBar.Children.Add(experimental);
            startBar.Children.Add(engine);
            background = studio.BackgroundChoice();
            AddInputChoices(startBar);
            review = studio.LivingButton("Review scans", () => OpenReview(false));
            review.Margin = live.Margin;
            review.ToolTip = "Try Auto-adjust on a saved field. Rust checks each split on the next view without game input.";
            review.Visibility = File.Exists(PracticeReview.Location) ? Visibility.Visible : Visibility.Collapsed;
            tools.Children.Add(review);
            study = studio.LivingButton("Study attacks", ToggleStudy);
            study.Margin = live.Margin;
            study.ToolTip = "Let Rust choose from an earlier scan, then reveal the recorded outcome. No game window needed.";
            tools.Children.Add(study);
            Add(practice, "Open practice", GameXAction.Open, "Open the exercise and fit the camera without deploying.");
            Add(practice, "Play again", GameXAction.Again, "Return from this result and fit the camera without deploying.");
            var settings = new WrapPanel();
            settings.Children.Add(fast);
            AddBridge(settings);
            var practicePanel = new StackPanel();
            practicePanel.Children.Add(practice);
            practicePanel.Children.Add(settings);
            practicePanel.Children.Add(Detail("These settings apply to practice. For private fields, choose an engine beside Experimental.", 12));
            training.Content = practicePanel;
            content.Children.Add(training);
            var reviewPanel = new StackPanel();
            reviewPanel.Children.Add(Detail("Watch in Oracle follows your play. Check six frames takes a short sample. Both are read-only.", 12));
            Space(reviewPanel, tools, 6);
            analysis.Content = reviewPanel;
            Space(content, analysis, 5);
            training.Expanded += (_, _) => analysis.IsExpanded = false;
            analysis.Expanded += (_, _) => training.IsExpanded = false;
            top.Children.Add(startBar);
            AddTraining(top, reviewPanel);
            AddCodexControl(top);
            top.Children.Add(permission);
            AutomationProperties.SetName(state, "Practice status");
            AutomationProperties.SetLiveSetting(state, AutomationLiveSetting.Polite);
            state.SetResourceReference(TextBlock.ForegroundProperty, "Accent2");
            top.Children.Add(state);
            top.Children.Add(inputHint);
            var header = studio.LivingCard(top);
            DockPanel.SetDock(header, Dock.Top);
            Panel.Children.Add(header);

            var cards = new Grid();
            cards.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1.05, GridUnitType.Star) });
            cards.ColumnDefinitions.Add(new ColumnDefinition());
            var observed = Block("Field scan");
            observed.Children.Add(screen);
            diagram = new Viewbox { Child = map, MaxHeight = 176, Stretch = Stretch.Uniform,
                Margin = new Thickness(0, 6, 0, 3) };
            AutomationProperties.SetName(diagram, "Approximate field outline and entry points");
            observed.Children.Add(diagram);
            legend.Visibility = Visibility.Collapsed;
            observed.Children.Add(legend);
            effects.Visibility = Visibility.Collapsed;
            effects.ToolTip = "Estimated from confirmed inventory use and reference durations. A dashed ring requires a stable map scale.";
            Space(observed, effects, 3);
            Space(observed, steps, 5);
            Space(observed, earlier, 3);
            tryAdjustment = studio.LivingButton("Try Auto-adjust", () => OpenReview(true));
            tryAdjustment.Visibility = review.Visibility;
            tryAdjustment.HorizontalAlignment = HorizontalAlignment.Left;
            tryAdjustment.ToolTip = "Open a saved field with 27 hypothetical units. No game window needed.";
            tryAdjustment.Margin = live.Margin;
            tools.Children.Add(tryAdjustment);
            reviewPanel.Children.Add(Detail("Review scans and Try Auto-adjust use saved fields. Study attacks compares past practice decisions with their results.", 12));
            AddExperimentalHistory(reviewPanel);
            var left = studio.LivingCard(observed);
            left.Margin = new Thickness(0, 0, 5, 0);
            cards.Children.Add(left);
            var result = Block("Current attempt");
            result.Children.Add(outcome);
            Space(result, timing, 4);
            Space(result, signal, 3);
            Space(result, Label("Strategy", 13, "Accent2"), 14);
            Space(result, plan, 4);
            Space(result, summary, 5);
            var right = studio.LivingCard(result);
            right.Margin = new Thickness(5, 0, 0, 0);
            Grid.SetColumn(right, 1);
            cards.Children.Add(right);
            lab.Content = studio.FieldLabCard(Buttons);
            Space(content, lab, 10);
            Space(content, cards, 10);

            villageLog.Margin = new Thickness(12, 9, 12, 0);
            villageLog.Visibility = Visibility.Collapsed;
            content.Children.Add(villageLog);
            var records = Block("Practice history on this PC");
            AutomationProperties.SetName(attempts, "Local solo attempt statistics");
            attempts.SetBinding(AutomationProperties.HelpTextProperty, new System.Windows.Data.Binding("Text") { Source = attempts });
            records.Children.Add(attempts);
            Space(records, receipt, 5);
            saved.Margin = new Thickness(0, 9, 0, 0);
            records.Children.Add(saved);
            Space(records, Detail("These readings stay in Studio. In-battle readings are separate from final scores and game progress.", 12), 5);
            Space(content, new Expander { Header = "Practice history", Content = studio.LivingCard(records) }, 10);

            var events = Block("This session");
            events.Children.Add(history);
            Space(content, studio.LivingCard(events), 10);
            scroll.Content = content;
            scroll.VerticalScrollBarVisibility = ScrollBarVisibility.Auto;
            scroll.HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled;
            scroll.Margin = new Thickness(0, 10, 0, 0);
            scroll.Resources[typeof(System.Windows.Controls.Primitives.ScrollBar)] = studio.Resources["LivingScroll"];
            Panel.Children.Add(scroll);
            studio.body.Children.Add(Panel);
            foreach (var label in new[] { screen, target, outcome }) label.TextWrapping = TextWrapping.Wrap;
            AutomationProperties.SetName(screen, "Current practice screen");
            AutomationProperties.SetName(outcome, "Observed practice result");
            AutomationProperties.SetName(saved, "Local practice results");
            AutomationProperties.SetName(plan, "Local practice strategy");
            AutomationProperties.SetName(earlier, "Outcome estimate");
            foreach (var label in new[] { state, screen, outcome, saved, plan })
                label.SetBinding(AutomationProperties.HelpTextProperty, new System.Windows.Data.Binding("Text") { Source = label });
            windows.SelectionChanged += (_, _) => { if (!scanning) ResetWindow(); Buttons(); };
            exercise.SelectionChanged += (_, _) => { if (!scanning) ResetWindow(); Buttons(); };
            Refresh();
        }

        static StackPanel Block(string name)
        {
            var block = new StackPanel { Margin = new Thickness(16, 11, 16, 13) };
            var heading = Label(name, 13, "Accent2");
            heading.Margin = new Thickness(0, 0, 0, 7);
            block.Children.Add(heading);
            return block;
        }

        void Add(System.Windows.Controls.Panel bar, string name, GameXAction action, string help, bool primary = false)
        {
            var button = studio.LivingButton(name, () => Start(action), primary);
            button.ToolTip = help;
            button.Margin = new Thickness(0, 0, 8, 5);
            AutomationProperties.SetHelpText(button, help);
            bar.Children.Add(button);
            actions.Add(button);
        }

        void Buttons()
        {
            bool free = !scanning && !HasControl && studio.control == null;
            if (!free && !ReferenceEquals(scroll.Content, content)) CloseStudy(false);
            lab.IsEnabled = free;
            free &= studio.fieldWatch == null;
            study.IsEnabled = free;
            free &= ReferenceEquals(scroll.Content, content);
            UpdateGrant(free);
            tryAdjustment.IsEnabled = review.IsEnabled = live.IsEnabled = fast.IsEnabled = free;
            scout.IsEnabled = testVillage.IsEnabled = free && profile != null &&
                (windows.SelectedItem is VisionWindowSource || windows.Items.Count == 0);
            random.IsEnabled = scout.IsEnabled && random.Visibility == Visibility.Visible;
            experimental.IsEnabled = random.IsEnabled;
            saveResults.IsEnabled = free && experimental.Visibility == Visibility.Visible;
            engine.IsEnabled = experimental.IsEnabled && experimental.On;
            if (random.Visibility != Visibility.Visible) engine.Visibility = Visibility.Collapsed;
            if (random.Visibility != Visibility.Visible) experimental.Visibility = Visibility.Collapsed;
            here.IsEnabled = scout.IsEnabled && here.Visibility == Visibility.Visible;
            goblins.IsEnabled = scout.IsEnabled && goblins.Visibility == Visibility.Visible;
            RefreshInputChoices();
            RefreshTraining();
            reload.IsEnabled = scout.IsEnabled && reload.Visibility == Visibility.Visible;
            exercise.IsEnabled = windows.IsEnabled = refresh.IsEnabled = free;
            stop.IsEnabled = studio.fieldWatch != null || studio.control != null || pendingObservation || owner.Armed || activeRun != null && !activeRun.IsCancellationRequested;
            SetControlButtons(free);
            foreach (var button in actions) button.IsEnabled = free && exercise.SelectedIndex >= 0 &&
                (windows.SelectedItem != null || windows.Items.Count == 0);
        }

        // The simulator may have opened after the page. Only discover a
        // missing source on demand. Never substitute for a stale selection.
        async void ObserveVillage(bool trial)
        {
            if (studio.active != GameXPage || activeRun != null || owner.Armed || scanning || profile == null) return;
            if (windows.Items.Count == 0)
            {
                var since = DateTime.UtcNow;
                pendingObservation = true;
                await RefreshProfile();
                if (!pendingObservation) return;
                pendingObservation = false;
                Buttons();
                if (studio.active != GameXPage || studio.WindowState == WindowState.Minimized ||
                    !studio.IsVisible || profile == null) return;
                if (File.GetLastWriteTimeUtc(Path.Combine(studio.projectRoot, "data", "bridge", "global-stop.signal")) >= since)
                {
                    state.Text = "Observation cancelled by global stop.";
                    return;
                }
                if (windows.SelectedItem == null)
                {
                    string action = trial ? "Check six frames" : "Watch in Oracle";
                    state.Text = windows.Items.Count == 0 ? $"Open or restore the practice window, then choose {action}." :
                        "Select one practice window to observe.";
                    return;
                }
            }
            Scout(null, trial);
        }

        void Scout(DateTime? singleScan, bool trial = false)
        {
            if (studio.active != GameXPage || activeRun != null || owner.Armed || scanning ||
                windows.SelectedItem is not VisionWindowSource source) return;
            if (!ControlWindow.Current(source))
            {
                state.Text = "The selected window changed. Refresh windows and select it again.";
                return;
            }
            // Never translate this navigation into a practice grant. Project
            // Oracle owns the existing read-only session, including Stop.
            studio.SelectPage(OraclePage);
            studio.oracle?.Scout(source, singleScan, trial);
        }

        internal void ShowScan(VisionWindowSource expected, string scene, int plans, int quantities)
        {
            if (studio.active != OraclePage || studio.WindowState == WindowState.Minimized ||
                activeRun != null || owner.Armed || scanning || !ReferenceEquals(windows.SelectedItem, expected) ||
                !ControlWindow.Current(expected)) return;
            studio.SelectPage(GameXPage);
            if (studio.active != GameXPage) return;
            state.Text = $"Scout snapshot · {scene} · Capture off";
            screen.Text = scene;
            steps.Text = $"Read at {DateTime.Now:HH:mm:ss} · The private reader did not start (GX-94).";
            if (quantities > 0) steps.Text += $" Repeated counts in {quantities} slots. Partial inventory.";
            outcome.Text = "Read only";
            signal.Text = "No game input or score saved.";
            plan.Text = plans > 0 ? $"Rust compared {plans} plans. Use Watch in Oracle for a live comparison." :
                "Choose Watch in Oracle to follow the next field.";
            summary.Text = "This snapshot does not authorize an attack.";
            Note(state.Text);
        }

        int[] lastMetrics;
        bool measuredOpening, showFieldNotes;

        void DrawField(int[][] rows = null, bool partial = false, int[] metrics = null, bool opening = false, bool notes = false)
        {
            map.Show(rows);
            lastMetrics = metrics;
            measuredOpening = opening;
            showFieldNotes = notes;
            if (display?.Reviewing == false) display.ShowField(rows, metrics, opening, notes);
            diagram.Visibility = legend.Visibility = rows == null ? Visibility.Collapsed : Visibility.Visible;
            legend.Text = partial ? "Partial view · Visible red boundary only" :
                "Red · boundary     ◇ target     • entry     ◉ selected";
        }

        void ResetWindow()
        {
            CloseStudy();
            presentation = new PracticePresentation();
            display?.Present(presentation);
            messages.Clear();
            signal.Text = earlier.Text = "";
            history.Text = "No actions yet.";
            screen.Text = "No reading";
            outcome.Text = "No score yet";
            timing.Text = "Final scores come from the result screen.";
            plan.Text = "Use Plan only to preview a strategy. Battle always scans the current field.";
            steps.Text = "Scan only shows the current screen without taking control.";
            summary.Text = "";
            DrawField();
            ResetChoices();
            bool privateMode = random.Visibility == Visibility.Visible;
            if (privateMode)
            {
                screen.Text = "Waiting for a field";
                steps.Text = "The map shows the red boundary, targets and selected entries once a plan is ready.";
                plan.Text = experimental.Visibility == Visibility.Visible
                    ? "Fight here reads the remaining cards. Random village starts a new match."
                    : "Rust checks the leading stack. A matched air army can add balloons, archers and spells.";
            }
            state.Text = windows.SelectedItem == null ? "Choose a game window." :
                goblins.Visibility == Visibility.Visible ?
                    "Random goblins picks one visible Single Player target. Fight here uses the open field. Random village costs in-game gold." :
                privateMode && here.Visibility == Visibility.Visible ?
                    "Random village uses in-game gold. Fight here also works on a fresh single-player map." :
                privateMode ? "Random village starts one match from home or My Army using in-game gold." :
                exercise.SelectedIndex > 0 ? $"Selected {NameOf(exercise.SelectedIndex)}. Choose Scan & Battle." :
                "Auto-detect uses the open training field or finds a supported practice.";
            Results();
            ShowAttempts();
        }

        string NameOf(int id) => id >= 1 && id <= names.Length ? names[id - 1] : "Practice";

        void Results()
        {
            RefreshVillageLog();
            try
            {
                string path = PracticeRecord.Location;
                var records = PracticeRecord.Load(path);
                readings = records.ToArray();
                var lines = new List<string>();
                for (int p = 1; p <= names.Length; p++)
                {
                    if (exercise.SelectedIndex > 0 && exercise.SelectedIndex != p) continue;
                    var attempts = records.Where(r => r.Exercise == p).ToList();
                    var best = PracticeRecord.Best(attempts);
                    if (best != null) lines.Add($"{NameOf(p)}   ·   Best {best.Stars}/3 stars · {best.Damage}%");
                    else lines.Add($"{NameOf(p)}   ·   No final screen recorded");
                    foreach (var r in attempts.Take(exercise.SelectedIndex > 0 ? 5 : 1))
                        lines.Add($"    {r.Utc.ToLocalTime():dd MMM, HH:mm}    {r.Describe()}");
                }
                saved.Text = string.Join(Environment.NewLine, lines);
            }
            catch (Exception ex) when (ex is IOException or InvalidDataException or UnauthorizedAccessException or
                                       ArgumentException or System.Security.SecurityException)
            {
                readings = Array.Empty<PracticeRecord>();
                saved.Text = "Local history unavailable. Check the existing results file before saving more readings.";
            }
        }

        void RefreshVillageLog()
        {
            try
            {
                string recentVillages = VillageRecord.Summary(VillageRecord.Location);
                villageLog.Text = "Recent private villages on this PC\n" + recentVillages;
                villageLog.Visibility = recentVillages.Length == 0 ? Visibility.Collapsed : Visibility.Visible;
            }
            catch (Exception ex) when (BrowserCheckError(ex))
            {
                villageLog.Text = "Private village history is unavailable. Existing records were kept.";
                villageLog.Visibility = Visibility.Visible;
            }
        }

        void ShowAttempts()
        {
            try
            {
                string path = PracticeAttempt.Location;
                var rows = PracticeAttempt.Load(path);
                var intents = PracticeIntent.Load(PracticeIntent.Location);
                var index = intents.ToDictionary(r => r.Run);
                requests = index;
                recent = rows.Where(r => !index.TryGetValue(r.Run, out var intent) || intent.Bound(r)).ToArray();
                var unresolved = intents.Count(i => (exercise.SelectedIndex <= 0 || i.Choice == 0 || i.Choice == exercise.SelectedIndex)
                    && !recent.Any(r => i.Run == r.Run));
                string caution = unresolved == 0 ? "" : $"{unresolved} unresolved request(s). No automatic replay.\n";
                var group = recent.Where(r => exercise.SelectedIndex <= 0 || r.Exercise == exercise.SelectedIndex).ToArray();
                if (group.Length == 0)
                {
                    attempts.Text = caution + "Scan & Battle saves up to 96 attempts. Manual scans are excluded.";
                    receipt.Text = "";
                    return;
                }
                var finals = group.Where(r => r.Final).ToArray();
                int lost = finals.Count(r => r.Stars == 0);
                string typical = finals.Length == 0 ? "No confirmed results" :
                    $"Final averages   {finals.Average(r => r.Stars):0.0} stars   ·   {finals.Average(r => r.Damage):0.0}%";
                attempts.Text = caution + $"Attempts {group.Length}   ·   Wins {finals.Length - lost}   ·   Losses {lost}   ·   " +
                    $"No final {group.Length - finals.Length}\n{typical}";
                var evidence = new PracticeForecast(null, false, recent, readings, requests)
                    .Experience(profile, exercise.SelectedIndex);
                attempts.Text += $"\nThis profile · {evidence.Linked} plans linked to execution and final score" +
                    (evidence.Legacy > 0 ? $" · {evidence.Legacy} older results without a request record" : "") +
                    " · No weight updates";
                var last = group[0];
                string origin = last.Source == "model" ? $"Local model {last.Plan[6] / 1000.0:0.0}s" : last.Source == "native" ? (last.NativeOnly ? "Rust only" : "Rust fallback") : "No strategy";
                string plan = last.Plan[0] == 0 ? "" : $"   ·   {last.Plan[0]} {(last.Plan[0] == 1 ? "group" : "groups")}   ·   {last.Confirmed} changes seen";
                string reason = last.Final ? $"   ·   {last.Stars}/3 stars · {last.Damage}%" :
                    $"   ·   Last step {last.Last}   ·   " +
                    (last.Failure == 0 ? "No error code supplied" : $"GX-{last.Failure:00}");
                receipt.Text = $"Latest   {last.Result}   ·   {last.ElapsedMs / 1000.0:0.0}s   ·   {origin}{plan}{reason}";
                if (index.TryGetValue(last.Run, out var provenance))
                {
                    receipt.Text += $"\nStarted in {(provenance.Bridge ? "Bridge" : "Studio")}   ·   " +
                        (last.NativeOnly ? "Rust only" : last.Source == "model" ? "Local model" : "Model use unconfirmed");
                    if (provenance.Stop != "none") receipt.Text += "   ·   Stopped (" + provenance.Stop.Replace('_', ' ') + ")";
                    if (provenance.FirstMs >= 0) receipt.Text += $"   ·   First screen {provenance.FirstMs / 1000.0:0.0}s";
                    if (provenance.AppliedMs >= 0) receipt.Text += $"   ·   First change {provenance.AppliedMs / 1000.0:0.0}s";
                }
                if (last.Candidates > 0)
                    receipt.Text += $"\n{last.Candidates:N0} combinations   ·   {last.RankingUs / 1000.0:0.0} ms in Rust";
                foreach (var by in group.Where(r => r.Source != "none").GroupBy(r => r.Source))
                {
                    var verified = by.Where(r => r.Final).ToArray();
                    string average = verified.Length == 0 ? "" : $"   ·   {verified.Average(r => r.Damage):0.0}% average damage";
                    receipt.Text += $"\n{(by.Key == "model" ? "Local model" : "Rust")}   {verified.Length}/{by.Count()} final screens{average}";
                }
            }
            catch (Exception ex) when (ex is IOException or InvalidDataException or UnauthorizedAccessException or
                                       ArgumentException or System.Security.SecurityException)
            {
                recent = Array.Empty<PracticeAttempt>();
                requests = new();
                attempts.Text = "Attempt history unavailable. Score history remains separate.";
                receipt.Text = "";
            }
        }

        void ControllerDisplay(bool available)
        {
            refresh.Content = available ? "Refresh windows" : "Recheck controller";
            refresh.ToolTip = available ? "List compatible game windows." : "Check the installed signed profile again on this PC.";
            windows.Visibility = training.Visibility = available ? Visibility.Visible : Visibility.Collapsed;
            if (available) return;
            guestCapable = false;
            trainingCapable = false;
            inputHint.Text = "Field lab is available below. Choose Watch window to test recognition without game input.";
            analysis.IsExpanded = false;
            lab.IsExpanded = true;
            scroll.ScrollToTop();
        }

        async void Refresh() => await RefreshProfile();

        async Task RefreshProfile()
        {
            if (scanning || activeRun != null || owner.Armed) return;
            profile = null;
            reload.Visibility = random.Visibility = here.Visibility = goblins.Visibility = Visibility.Collapsed;
            scanning = true;
            int choice = exercise.SelectedIndex;
            windows.ItemsSource = exercise.ItemsSource = null;
            names = Array.Empty<string>();
            ResetWindow();
            state.Text = "Checking the private profile…";
            Buttons();
            try
            {
                var found = await Task.Run(() => GameXProfile.Scan(studio.projectRoot));
                guestCapable = found.GuestTouch;
                trainingCapable = found.Training;
                ControllerDisplay(true);
                target.Text = found.Villages ? "Village battle" : "Solo training";
                here.Visibility = found.OpenField ? Visibility.Visible : Visibility.Collapsed;
                goblins.Visibility = found.Campaign ? Visibility.Visible : Visibility.Collapsed;
                reload.Visibility = found.Reload ? Visibility.Visible : Visibility.Collapsed;
                if (!found.Villages) training.IsExpanded = true;
                random.Visibility = found.Villages ? Visibility.Visible : Visibility.Collapsed;
                experimental.Visibility = found.AssaultMode ? Visibility.Visible : Visibility.Collapsed;
                if (!found.AssaultMode) experimental.Put(false);
                engine.Visibility = found.Sectors ? Visibility.Visible : Visibility.Collapsed;
                if (!found.Sectors) engine.SelectedIndex = 0;
                names = found.Exercises;
                profile = found.Profile;
                exercise.ItemsSource = new[] { "Auto-detect" }.Concat(names).ToArray();
                exercise.SelectedIndex = choice > 0 && choice <= names.Length ? choice : 0;
                windows.ItemsSource = found.Windows;
                windows.SelectedIndex = found.Windows.Count == 1 ? 0 : -1;
                ResetWindow();
                if (found.Windows.Count == 0) state.Text = "Open the simulator window, then refresh or start a request.";
            }
            catch (Exception ex) when (ex is IOException or InvalidDataException or InvalidOperationException or UnauthorizedAccessException or
                                       System.ComponentModel.Win32Exception or ArgumentException or System.Security.SecurityException)
            {
                var mismatch = ex as GameXProfile.RuntimeMismatch;
                target.Text = mismatch?.Title ?? "Private practice unavailable";
                state.Text = mismatch?.Message ?? "The installed controller could not be verified.";
                ControllerDisplay(false);
            }
            finally { scanning = false; Buttons(); }
        }

        void Note(string line)
        {
            if (messages.Count == 5) messages.Dequeue();
            messages.Enqueue($"{DateTime.Now:HH:mm:ss}   {line}");
            history.Text = string.Join(Environment.NewLine, messages);
        }

        void ClearGlow()
        {
            glow?.Dispose();
            glow = null;
        }

        internal void Stop()
        {
            series?.Stop();
            studio.stopFieldWatch?.Invoke();
            if (studio.control?.Game == true) studio.EndControl();
            ClearGlow();
            pendingObservation = false;
            if (!owner.Armed && (activeRun == null || activeRun.IsCancellationRequested)) return;
            owner.Cancel();
            state.Text = activeRun != null ? "Releasing control…" : "Bridge permission cancelled. No attempt started.";
            Buttons();
        }

        void ShowProgress(GameXUpdate update, Guid id, bool input)
        {
            presentation.Observe(update);
            display?.Present(presentation);
            int[] v = update.Numbers;
            if (update.Kind is not ("applied" or "progress" or "routes")) state.Text = update.Text;
            if (update.Kind is "phase" or "reconnect" or "resumed" or "scroll")
            {
                steps.Text = update.Text;
                if (update.Kind is not ("phase" or "scroll")) Note(update.Text);
                return;
            }
            if (update.Kind == "routes")
            {
                costs = v;
                display?.ShowCosts(costs, selected);
                return;
            }
            if (update.Kind == "wave")
            {
                timing.Text = update.Text;
                Note(update.Text);
                return;
            }
            if (update.Kind is "thinking" or "executing" or "watching" or "widen" or "ended")
                timing.Text = update.Text;
            if (update.Kind is "field" or "village" or "result" or "target" or "practice" or "tabs" or "armyReady")
            {
                lastScreen = update.Kind;
                screen.Text = update.Exercise == 0 ? update.Text : $"{NameOf(update.Exercise)} · {update.Text}";
                steps.Text = update.Kind == "field" ? "Reading the lineup, targets and deployment edge…" :
                    input ? "Checking visible controls." : "Read only";
                if (input) timing.Text = update.Text;
            }
            if (update.Kind == "outline")
            {
                DrawField(update.Map, true);
                steps.Text = "Checking the lineup and entry points…";
            }
            if (update.Kind == "widen")
            {
                // A wheel gesture can change the camera. Never leave the old
                // outline on the operator's panel while waiting for a rescan.
                DrawField();
                steps.Text = update.Text;
            }
            if (update.Kind == "board")
            {
                DrawField(update.Map, metrics: v, notes: true);
                steps.Text = $"{v[1]} entry points  ·  {v[2]:N0} combinations  ·  {v[3] / 1000.0:0.0} ms in Rust\n" +
                    (!update.Map.Any(row => row[4] != 0) ? "3 route options, one per group count." : "Selected entries are circled.");
                if (v[4] == 1) steps.Text += " Matched the earlier practice notes.";
            }
            if (update.Kind == "thinking") plan.Text = "Choosing between one, two or three groups…";
            if (update.Kind is "plan" or "ranked")
            {
                selected = v[0];
                display?.ShowCosts(costs, selected);
                studio.logs.Record(update.Kind == "plan" ? OperationalEvent.GameXPlanned : OperationalEvent.GameXRanked, id);
                string flank = new[] { "left flank", "right flank", "rear" }[v[3]];
                string finish = new[] { "spread out", "escort", "support the flank" }[v[4]];
                string tactic = update.Exercise == 1 ?
                    $"Boost {(v[2] == 0 || v[0] == 1 ? "after each wave" : "after all waves")}. Reserve on the {flank}." :
                    $"Send {v[3] + 2} first. Breach {(v[2] == 0 || v[0] == 1 ? "together" : "on two fronts")}.";
                plan.Text = (update.Kind == "plan" ? $"Qwen3-VL 2B   ·   Local   ·   {v[6] / 1000.0:0.0} s\n" :
                    "Rust route ranking   ·   Native choice\n") +
                    $"{v[0]} {(v[0] == 1 ? "group" : "groups")}" +
                    (v[0] > 1 ? $", {(v[1] == 0 ? "left" : "right")} first. " : ". ") +
                    $"{tactic} Cleanup units {finish} {(v[5] == 0 ? "early" : "after a short wait for damage")}.";
            }
            if (update.Kind is "applied" or "ended")
            {
                int total = update.Exercise == 1 ? 59 : 26;
                summary.Text = $"{v[0]} / {total} deployment changes observed" +
                    (total > v[0] ? $"   ·   {total - v[0]} unconfirmed" : "");
                return;
            }
            if (update.Kind == "progress")
            {
                outcome.Text = $"{v[1]}%   ·   {v[0]} / 3 stars";
                timing.Text = "In battle · Waiting for a final screen.";
                return;
            }
            Note(update.Text);
        }

        void Start(GameXAction action)
        {
            bool village = action is GameXAction.Random or GameXAction.Here or GameXAction.Goblins;
            if (village && !(action == GameXAction.Here ? here : action == GameXAction.Goblins ? goblins : random).IsEnabled) return;
            if (action == GameXAction.Reload && !reload.IsEnabled) return;
            int choice = village || action == GameXAction.Reload ? 0 : exercise.SelectedIndex;
            if (activeRun != null || scanning || owner.Armed || studio.active != GameXPage || choice < 0) return;
            if (windows.SelectedItem == null && windows.Items.Count > 0) return;
            try
            {
                var mark = action is GameXAction.Check or GameXAction.Plan ? 0 : ControlWindow.InputMark();
                bool adapt = !fast.On && action is (GameXAction.Plan or GameXAction.Play) &&
                    new PracticeForecast(null, false, recent, readings, requests).PreferRust(profile, choice);
                Execute(owner.Begin(action, choice, village || action == GameXAction.Reload || fast.On || adapt, profile, mark));
            }
            catch (Exception ex) when (BrowserCheckError(ex))
            {
                state.Text = "Cannot reserve this attempt. Check local history and the private profile. No input sent.";
                Buttons();
            }
        }

        async void Execute(PracticeRun operation) => await RunAttempt(operation, null);

        async Task RunAttempt(PracticeRun operation, AssaultSeries course)
        {
            if (display?.Reviewing == true) display.Close();
            var run = operation.Stop;
            var id = operation.Id;
            var bridge = studio.control?.Owns(id) == true ? studio.control : null;
            var action = operation.Action;
            bool village = action is GameXAction.Random or GameXAction.Here or GameXAction.Goblins;
            bool remote = bridge != null || operation.Bridge;
            var (touch, focus) = BattleInput(action, remote, background.On, keepPlaying.On, guestCapable);
            bool current = action == GameXAction.Here;
            if (village) { training.IsExpanded = analysis.IsExpanded = false; scroll.ScrollToTop(); }
            int cardEngine = BattleEngine(action, !remote && course == null,
                experimental.Visibility == Visibility.Visible, guestCapable, trainingCapable, experimental.On,
                engine.Visibility == Visibility.Visible ? engine.SelectedIndex : 0);
            bool rapid = cardEngine >= 0;
            int mode = rapid ? cardEngine : 0;
            var key = (action, mode);
            if (rapid && (!assaults.TryGetValue(key, out var cached) || cached.Profile != operation.Profile))
                assaults[key] = new AssaultMemory(operation.Profile);
            var sessionMemory = rapid ? assaults[key] : null;
            var memory = CompareOpenings(sessionMemory, action, mode);
            int assault = mode == 1 ? 1 : memory?.Next ?? 0;
            string Summary() => mode == 1 ? "Rust only · Fixed wide line · No neural model" :
                (course == null ? "" : course.Summary + "\n") + memory.Summary;
            string openingSummary = rapid ? Summary() : "";
            int[] scored = null;
            string orders = "";
            string villageScore = null;
            string panelScore = null;
            bool settledScore = false;
            var source = windows.SelectedItem as VisionWindowSource;
            bool input = action is not (GameXAction.Check or GameXAction.Plan);
            var attempt = operation.Attempt;
            bool adapted = operation.Native && !remote && !fast.On &&
                action is (GameXAction.Plan or GameXAction.Play);
            var forecast = action is GameXAction.Plan or GameXAction.Play ?
                new PracticeForecast(attempt, operation.Native, recent, readings, requests) : null;
            int issue = 90;
            bool recoverScan = false;
            var requested = DateTime.UtcNow;
            var experiment = rapid ? new AssaultResult(id, requested, operation.Profile, ReadStudioRevision() ?? "local", action, mode, assault) : null;
            var record = village ? new VillageRecord(id, requested, operation.Profile) : null;
            var transfer = GameXTransferCapture.TryBegin(action);
            bool transferBlocked = false;
            var clock = operation.Clock;
            Buttons();
            long lastEvent = -1, lastScan = -1, searchStarted = -1;
            bool watchingVillage = false;
            earlier.Text = "";
            signal.Text = "Waiting for a session update";
            ObservationWindows.Size liveSize = default;
            void CheckLivePosition()
            {
                if (display?.Reviewing != false || source == null ||
                    !ObservationWindows.Measure(source.Window, source.Pid, out var size) ||
                    size.Width == liveSize.Width && size.Height == liveSize.Height && size.Dpi == liveSize.Dpi) return;
                liveSize = size;
                display.CheckPosition(source.Window);
            }

            var elapsed = new System.Windows.Threading.DispatcherTimer { Interval = TimeSpan.FromSeconds(1) };
            elapsed.Tick += (_, _) =>
            {
                if (!run.IsCancellationRequested)
                {
                    if (forecast != null)
                    {
                        forecast.Expire(clock.ElapsedMilliseconds);
                        earlier.Text = forecast.Text;
                    }
                    RefreshZones();
                    stop.Content = $"Stop  {clock.Elapsed.Minutes}:{clock.Elapsed.Seconds:00}";
                    if (searchStarted >= 0)
                    {
                        long seconds = (clock.ElapsedMilliseconds - searchStarted) / 1000;
                        signal.Text = $"Waiting for the field  ·  {seconds}s";
                        timing.Text = $"Search  ·  {seconds}s  ·  No orders sent to the field";
                    }
                    else if (watchingVillage && lastEvent >= 0)
                        signal.Text = $"No more orders  ·  Last update {(clock.ElapsedMilliseconds - lastEvent) / 1000}s ago";
                    else if (lastEvent >= 0)
                        signal.Text = $"Last event   {(clock.ElapsedMilliseconds - lastEvent) / 1000}s ago" +
                            (lastScan < 0 ? "" : $"   ·   Field scan {(clock.ElapsedMilliseconds - lastScan) / 1000}s ago");
                }
            };
            AutomationProperties.SetName(stop, "Stop");
            elapsed.Start();
            string final = null;
            if (input) inputHint.Text = course == null ? InputHelp(touch, focus) :
                $"Training {course.Completed + 1}/{course.Limit} · Mouse and keyboard stay free · Ctrl+F10 stops the series";
            state.Text = !input ? "Reading the selected window…" : touch == 2 ? "Checking the simulator. Your mouse is free." : "Checking the window. Release the controls.";
            screen.Text = "Checking…";
            outcome.Text = village ? "Reading the field" : "No new result";
            timing.Text = action == GameXAction.Play ? "Waiting for a reading." : "Local history is shown below.";
            steps.Text = village ? "Checking the private simulator and army." : "Checking the practice session.";
            summary.Text = "";
            DrawField();
            ResetChoices();
            presentation.Begin(remote, !input);
            display?.Present(presentation);
            bool hasPlan = false, fullMap = false;
            lastScreen = null;
            plan.Text = action is GameXAction.Plan or GameXAction.Play ? "Waiting for a fresh field." : "This request uses no model.";
            if (village) plan.Text = action == GameXAction.Goblins ? "Rust  ·  Looking for single-player targets" : current ? "Rust  ·  Checking the open battlefield" : "Rust  ·  Waiting for a new field";
            studio.logs.Record(OperationalEvent.GameXRequested, id);
            var terminal = OperationalEvent.GameXWithheld;

            void Observe(GameXUpdate update)
            {
                if (activeRun != run || run.IsCancellationRequested) return;
                operation.Observe(update);
                if (bridge != null) ReportControlStep(bridge, id, update);
                if (input && (update.Kind == "resumed" || update.Kind == "phase" && update.Numbers[0] == 3))
                    CheckLivePosition();
                // Sun follows a confirmed capture regardless of input mode.
                // Foreground guest taps use focus, never the Windows pointer.
                if (update.Kind == "phase" && update.Numbers[0] == 4)
                    glow ??= studio.CaptureLight(source);
                lastEvent = clock.ElapsedMilliseconds;
                transfer?.Observe(update, lastEvent);
                if (village && update.Kind == "search") searchStarted = lastEvent;
                if (searchStarted >= 0 && update.Kind is "survey" or "scanInfo" or "framing" or "approach" or "blocked" or "done")
                {
                    timing.Text = $"Search  ·  {(lastEvent - searchStarted) / 1000.0:0.0}s";
                    searchStarted = -1;
                }
                if (rapid) experiment.Observe(update);
                else record?.Observe(update, lastEvent);
                if (update.Kind is "board" or "outline" or "approach") lastScan = lastEvent;
                if (update.Kind == "widen") lastScan = -1;
                signal.Text = "Just updated";
                hasPlan |= update.Kind is "plan" or "ranked" or "approach";
                fullMap |= update.Kind is "board" or "approach";
                forecast?.Observe(update, lastEvent);
                if (forecast != null) earlier.Text = forecast.Text;
                if (village && update.Kind != "phase")
                {
                    if (update.Kind == "villageScore") { villageScore = update.Text; scored = update.Numbers; return; }
                    if (update.Kind == "panelScore") { panelScore = update.Text; return; }
                    var v = update.Numbers;
                    presentation.Observe(update);
                    display?.Present(presentation);
                    state.Text = update.Text;
                    lastScreen = "private";
                    screen.Text = (rapid ? experimental.On ? "Experimental · " : "Live cards · " : "") +
                        (action == GameXAction.Goblins ? "Random goblins" : current ? "Current battlefield" : "Random village");
                    switch (update.Kind)
                    {
                        case "campaign": case "navigation": case "army": case "onField": case "search": case "survey": case "framing": case "reconnect": case "resumed":
                            steps.Text = update.Text;
                            break;
                        case "scanInfo":
                            timing.Text = update.Text;
                            break;
                        case "approach":
                            DrawField(update.Map, metrics: v, opening: rapid);
                            outcome.Text = "Plan ready";
                            string ranked = v[2] == 0 ? "" : $"{v[2]:N0} {(rapid ? "openings" : "candidates")} · ";
                            steps.Text = $"{v[1]} entries · {ranked}{v[3] / 1000.0:0.00} ms in Rust";
                            plan.Text = update.Text;
                            studio.logs.Record(OperationalEvent.GameXRanked, id);
                            break;
                        case "estimate": case "sectors": case "recovery": case "pocket": case "ground":
                            plan.Text += "\n" + update.Text;
                            break;
                        case "hand":
                            summary.Text = update.Text;
                            break;
                        case "order":
                            if (v[0] == 18)
                                plan.Text += v[2] > 0 ? "\nWing spell · Charge used" : "\nWing spell · Cast sent";
                            orders = update.Text;
                            summary.Text = orders;
                            if (!outcome.Text.Contains("%")) outcome.Text = "Sending orders";
                            break;
                        case "siege": case "flight": plan.Text += "\n" + update.Text; break;
                        case "push": case "reframe": plan.Text += "\n" + update.Text; break;
                        case "escort": case "shortcut": case "tracking": timing.Text = update.Text; break;
                        case "vanguard": case "follow": case "guard":
                        case "hero": timing.Text = record.SupportStatus; break;
                        case "aid": case "relief":
                            timing.Text = record.SupportStatus;
                            if (update.Zone != null)
                            {
                                casts.Add(update.Zone);
                                RefreshZones();
                            }
                            break;
                        case "label": summary.Text = update.Text; break;
                        case "deployed":
                            summary.Text = update.Text;
                            if (!outcome.Text.Contains("%")) outcome.Text = v[1] == 0 ? "First stack deployed" : "Deploying";
                            break;
                        case "monitor":
                            watchingVillage = true;
                            if (v.Length != 0) summary.Text = update.Text;
                            timing.Text = record.SupportStatus.Length == 0 ? update.Text : record.SupportStatus;
                            break;
                        case "reinforced":
                            timing.Text = update.Text;
                            break;
                        case "meter": outcome.Text = update.Text; break;
                    }
                    if (rapid) earlier.Text = openingSummary;
                    else if (update.Kind is "response" or "deployed" or "meter")
                        earlier.Text = record.ReserveStatus;
                    if (update.Kind is not ("meter" or "pulse" or "survey" or "scanInfo")) Note(update.Text);
                    return;
                }
                ShowProgress(update, id, input);
                if (adapted && update.Kind == "ranked")
                    plan.Text += "\nRust selected from history · Better results in three matched pairs for this exercise.";
            }
            try
            {
                uint mark = operation.InputMark;
                run.Token.ThrowIfCancellationRequested();
                if (course != null && (course != series || course.Stopped || action != GameXAction.Random ||
                    !trainingCapable || !guestCapable || !rapid || mode != 0 || !operation.Native || touch != 2 ||
                    activeTouch != 2 || stopSource == null || stopSource.IsDisposed || operation.Profile != course.Profile))
                    throw new InvalidOperationException();
                if (course == null && touch != 0 && (!guestCapable || !ArmBackgroundStop(touch)))
                {
                    issue = 5;
                    final = guestCapable
                        ? "Ctrl+F10 is in use. Free the stop shortcut before starting a battle."
                        : "This controller needs an update for background battles. No input sent.";
                    return;
                }
                // A window can close and reopen while the page is already
                // visible. Rebind only an unambiguous automatic selection.
                if (!ControlWindow.Current(source))
                {
                    if (course != null || remote)
                    {
                        issue = 1;
                        final = "Authorized window changed. Refresh windows and allow a new request.";
                        return;
                    }
                    var found = await Task.Run(() => GameXProfile.Scan(studio.projectRoot), run.Token);
                    run.Token.ThrowIfCancellationRequested();
                    bool choose = windows.Items.Count <= 1 && found.Windows.Count == 1;
                    scanning = true;
                    try
                    {
                        windows.ItemsSource = found.Windows;
                        windows.SelectedIndex = choose ? 0 : -1;
                    }
                    finally { scanning = false; }
                    if (!choose)
                    {
                        issue = 1;
                        final = found.Windows.Count == 0 ? "Open or restore the game window, then retry." :
                            "Select the intended game window before continuing.";
                        return;
                    }
                    source = found.Windows[0];
                }
                if (input && focus)
                {
                    CheckLivePosition();
                    if ((bridge != null && (!bridge.Executing(id) || !studio.ControlAvailable() ||
                        !studio.IsActive && display?.IsActive != true && !ControlWindow.Foreground(source))) ||
                        !await ControlWindow.Focus(source, mark, run.Token))
                    {
                        issue = 5;
                        final = "Could not take control. Leave the window visible and release the mouse after pressing the button.";
                        return;
                    }
                }
                var result = await Task.Run(() => GameXProfile.Run(studio.projectRoot, source, action, operation.Choice,
                    operation.Native && mode < 2, mark, id, operation.Profile, run.Token, update => studio.Dispatcher.Invoke(() => Observe(update)),
                    assault, mode, touch, course?.Previous ?? -1));
                run.Token.ThrowIfCancellationRequested();
                if (result.Kind == "blocked")
                {
                    issue = result.Numbers[0];
                    transferBlocked = true;
                    final = action == GameXAction.Check || village ? $"GX-{issue:00} · {result.Text}" : result.Text;
                    recoverScan = !remote && result.ReaderUnavailable;
                    if (village && issue == 39) terminal = OperationalEvent.GameXObservationInterrupted;
                }
                else
                {
                    issue = 0;
                    if (result.VillageResult == VillageOutcome.FinalConfirmed && villageScore != null)
                    {
                        outcome.Text = villageScore;
                        settledScore = true;
                    }
                    else if (result.VillageResult == VillageOutcome.FinalUnavailable && panelScore != null)
                        outcome.Text = panelScore;
                    if (result.Numbers.Length > 0)
                    {
                        operation.FinishReading(result);
                        var reading = operation.Reading;
                        outcome.Text = $"{reading.Damage}%   ·   {reading.Stars} / 3 stars";
                        timing.Text = reading.Stars == 0 ? "Defeat confirmed on the final screen." : "Confirmed on the final screen.";
                    }
                    terminal = result.VillageResult == VillageOutcome.FinalUnavailable ?
                        OperationalEvent.GameXFinalUnavailable : OperationalEvent.GameXFinished;
                    final = action switch
                    {
                        GameXAction.Find => lastScreen == "target" ? "Practice found. Choose Scan & Battle to open it and play." : "Practice is already open. Choose Scan & Battle.",
                        GameXAction.Open or GameXAction.Again => "Field ready. Choose Plan only or Scan & Battle.",
                        GameXAction.Check => "Screen checked. No input sent.",
                        GameXAction.Plan => "Plan ready. Nothing deployed.",
                        GameXAction.Random or GameXAction.Here or GameXAction.Goblins or GameXAction.Reload => result.Text,
                        _ => "Attempt complete. Control released."
                    };
                    if (action == GameXAction.Reload) outcome.Text = final;
                }
            }
            catch (Exception ex) when (ex is OperationCanceledException or IOException or InvalidDataException or InvalidOperationException or
                                        TimeoutException or System.ComponentModel.Win32Exception or ArgumentException or
                                        UnauthorizedAccessException or System.Security.SecurityException)
            {
                issue = ex switch
                {
                    TimeoutException => 91, InvalidDataException => 92,
                    IOException or UnauthorizedAccessException => 93, _ => 90
                };
                final = ex switch
                {
                    TimeoutException => "Timed out. Check the visible result before retrying.",
                    InvalidDataException => "The profile or its responses no longer match Studio. Check the installed version.",
                    IOException or UnauthorizedAccessException => "Cannot read the profile or its worker output. Check access to the private installation.",
                    _ => "Could not start or keep control of this window. Check for another active attempt."
                };
            }
            finally
            {
                if (course == null) ReleaseBackgroundStop();
                ClearGlow();
                elapsed.Stop();
                RefreshZones(true);
                var reading = operation.Reading;
                signal.Text = $"Session ended   ·   {clock.Elapsed.TotalSeconds:0.0}s";
                stop.Content = "Stop";
                if (run.IsCancellationRequested)
                {
                    terminal = OperationalEvent.GameXStopped;
                    final = "Stopped. Check the game before starting another attempt.";
                }
                if (reading?.Kind == PracticeRecord.Evidence.Reading) timing.Text = "Last seen during battle · No final score.";
                else if (reading == null && action == GameXAction.Play) timing.Text = "No score confirmed.";
                else if (reading == null) timing.Text = $"{clock.Elapsed.TotalSeconds:0.0} s elapsed · " +
                    (input ? "Control released." : "No input sent.");
                if (village && record.SupportStatus.Length > 0) timing.Text += "\n" + record.SupportStatus;
                bool completed = terminal is OperationalEvent.GameXFinished or OperationalEvent.GameXFinalUnavailable;
                if (!completed)
                {
                    if (lastScreen == null) screen.Text = "Check stopped";
                    if (lastScreen == "field" && !fullMap) steps.Text = final;
                    else if (lastScreen == null) steps.Text = "No field reading.";
                    if (!hasPlan && action is (GameXAction.Plan or GameXAction.Play)) plan.Text = "No strategy selected.";
                    if (reading == null && (!village || !outcome.Text.Contains("%")))
                        outcome.Text = run.IsCancellationRequested ? "Stopped" : village ? "Control released" : "Could not continue";
                    if (fullMap || lastScreen != "field") summary.Text = string.IsNullOrEmpty(summary.Text) ? final :
                        summary.Text + Environment.NewLine + final;
                }
                var transferTerminal = run.IsCancellationRequested ? GameXTransferCapture.Terminal.Cancelled :
                    transferBlocked ? GameXTransferCapture.Terminal.Blocked :
                    settledScore && issue == 0 && terminal == OperationalEvent.GameXFinished
                        ? GameXTransferCapture.Terminal.ReportedFinal : GameXTransferCapture.Terminal.Unknown;
                long transferReceivedMs = clock.ElapsedMilliseconds;
                bool ownerSettled = false;
                try
                {
                    owner.Settle(operation, issue);
                    ownerSettled = true;
                    if (rapid)
                    {
                        bool confirmed = terminal == OperationalEvent.GameXFinished && settledScore &&
                            issue == 0 && !run.IsCancellationRequested && orders.Length != 0;
                        RememberExperimental(experiment, run.IsCancellationRequested ? 5 : issue, confirmed ? scored : null);
                        if (experiment.Lesson != null) Learn(experiment.Lesson, sessionMemory, memory);
                        else if (confirmed && current) final += " Joined field. Score excluded from opening lessons.";
                        else if (confirmed && mode != 1) final += " No verified troop change. Opening excluded from learning.";
                        course?.Complete(experiment.Lesson);
                        earlier.Text = Summary();
                    }
                    else if (record != null)
                    {
                        record.Save(VillageRecord.Location, run.IsCancellationRequested ? 5 : issue);
                        RefreshVillageLog();
                    }
                    if (reading != null) Results();
                    if (attempt != null)
                    {
                        ShowAttempts();
                        if (!attempt.Final) final += $"  ·  GX-{attempt.Failure:00}  ·  {attempt.Last}";
                    }
                }
                catch (Exception ex) when (BrowserCheckError(ex))
                {
                    recoverScan = false;
                    if (bridge != null) issue = 93;
                    final += " Could not verify the local receipt. Do not retry until you check the result.";
                    ShowAttempts();
                }
                if (forecast != null)
                {
                    forecast.Finish(reading, run.IsCancellationRequested || issue != 0);
                    earlier.Text = forecast.Text;
                }
                presentation.End(run.IsCancellationRequested, settledScore || reading?.Kind == PracticeRecord.Evidence.Final,
                    completed);
                display?.Present(presentation);
                state.Text = final;
                Note(final);
                studio.logs.Record(terminal, id, clock.ElapsedMilliseconds);
                if (bridge != null)
                    CompleteControl(bridge, id, action, run.IsCancellationRequested, issue, settledScore ? scored : null, reading);
                Buttons();
                // A passive optional report cannot grant authority or change
                // the settled result. The private controller and owner are gone.
                if (ownerSettled && transfer != null)
                {
                    bool stopped = run.IsCancellationRequested;
                    transfer.TryPublish(stopped ? GameXTransferCapture.Terminal.Cancelled : transferTerminal,
                        stopped ? clock.ElapsedMilliseconds : transferReceivedMs);
                }
            }
            // Settle and release the private reader first. Never carry input
            // authority, a Bridge request or a result into the read-only scan.
            if (recoverScan && action == GameXAction.Check && !run.IsCancellationRequested &&
                studio.WindowState != WindowState.Minimized && operation.Profile == profile &&
                ReferenceEquals(windows.SelectedItem, source)) Scout(requested);
        }
    }

    // A non-interactive sketch. Display cells are deliberately much coarser
    // than capture pixels. Only the private controller can select actual sites.
    sealed class PracticeMap : FrameworkElement
    {
        int[][] rows;
        FieldStudy.Adjustment split;
        internal int[][] Rows => rows;
        internal bool Edge = true, Targets = true, Entries = true;
        internal int[][] Shortlist, Approaches;
        internal int Span;
        internal IReadOnlyList<VillageContract.Area> Zones = Array.Empty<VillageContract.Area>();
        internal void ShowPlan(FieldStudy.Adjustment value)
        {
            Show(value.Map);
            split = value;
        }

        internal void Show(int[][] value)
        {
            split = null;
            rows = value;
            Visibility = rows == null ? Visibility.Collapsed : Visibility.Visible;
            InvalidateVisual();
        }
        protected override void OnRender(DrawingContext dc)
        {
            base.OnRender(dc);
            Brush Get(string key) => (Brush)FindResource(key);
            dc.DrawRoundedRectangle(Get("SurfaceInset"), null, new Rect(0, 0, Width, Height), 10, 10);
            var active = Get("Accent2");
            var point = Get("Text");
            var mark = new Pen(point, 1.4);
            var target = new Pen(new SolidColorBrush(Color.FromRgb(247, 185, 87)), 1.45);
            var halo = new SolidColorBrush(Color.FromArgb(45, 93, 227, 232));
            var inset = Get("SurfaceInset");
            var choices = new List<Point>();
            var faint = Get("Sub");
            var edge = new SolidColorBrush(Color.FromRgb(237, 86, 87));
            for (int y = 0; y < 16; y++)
            for (int x = 0; x < 30; x++)
            {
                double a = 5.5 + 11 * x, b = 5.5 + 11 * y;
                var center = new Point(a, b);
                bool Has(int k) => rows != null && (rows[y][k] & 1 << x) != 0;
                if (Edge && Has(1)) dc.DrawRoundedRectangle(edge, null, new Rect(a - 4.5, b - 2, 9, 4), 2, 2);
                if (Targets && Has(2))
                {
                    var north = new Point(a, b - 3.6);
                    var south = new Point(a, b + 3.6);
                    var west = new Point(a - 3.6, b);
                    var east = new Point(a + 3.6, b);
                    dc.DrawLine(target, north, west);
                    dc.DrawLine(target, west, south);
                    dc.DrawLine(target, south, east);
                    dc.DrawLine(target, east, north);
                }
                if (Entries && Has(3))
                {
                    if (Has(4)) choices.Add(center);
                    else dc.DrawEllipse(active, null, center, 2.4, 2.4);
                }
                else if ((!Edge || !Has(1)) && (!Targets || !Has(2))) dc.DrawEllipse(faint, null, center, .45, .45);
            }
            Point Position(int[] p) => new((p[0] - 100) * .44, (p[1] - 40) * .44);
            // Show only the coarse, observed hypotheses from the reader.
            // Switching off either layer also hides the connecting hints.
            if (Entries && Targets && Approaches?.Length > 0)
            {
                var path = new Pen(target.Brush, 1.15) { DashStyle = DashStyles.Dot };
                foreach (var link in Approaches)
                {
                    var end = new Point(5.5 + 11 * link[1], 5.5 + 11 * link[2]);
                    dc.DrawLine(path, Position(Shortlist[link[0]]), end);
                    dc.DrawEllipse(target.Brush, null, end, 1.55, 1.55);
                }
            }
            // The ring marks the proposed start. Distinguish the rest of the
            // measured shortlist from the full set of possible cells. Links
            // outside the opening ellipse are recovery options, not a lane.
            if (Entries && Shortlist?.Length > 1)
            {
                var outline = new Pen(active, 1.4);
                var leader = new Pen(active, 1.1) { DashStyle = DashStyles.Dash };
                var origin = Shortlist[0];
                var previous = Position(origin);
                for (int i = 1; i < Shortlist.Length; i++)
                {
                    int[] p = Shortlist[i];
                    int dx = p[0] - origin[0], dy = p[1] - origin[1];
                    Point next = Position(p);
                    bool nearby = dx * dx + 2 * dy * dy <= Span * Span;
                    if (nearby)
                    {
                        dc.DrawLine(leader, previous, next);
                        previous = next;
                    }
                    dc.DrawRoundedRectangle(inset, nearby ? outline : leader,
                        new Rect(next.X - 3.2, next.Y - 3.2, 6.4, 6.4), 1.3, 1.3);
                }
            }
            // Draw the selected entry last so a dense edge cannot cover it.
            foreach (var center in choices)
            {
                dc.DrawEllipse(halo, null, center, 9, 9);
                dc.DrawEllipse(inset, mark, center, 5, 5);
                dc.DrawEllipse(active, null, center, 3.1, 3.1);
            }
            // Use the same normalized origin and scale as the map bins.
            // At unknown zoom leave the ring off and keep the timer visible.
            if (rows != null && Zones.Count != 0 && split == null)
            {
                dc.PushClip(new RectangleGeometry(new Rect(0, 0, Width, Height)));
                foreach (var zone in Zones)
                {
                    if (zone.Radius == 0 || zone.Seconds(Stopwatch.GetTimestamp()) <= 0) continue;
                    const double scale = 11.0 / 25;
                    double radius = scale * zone.Radius;
                    var center = new Point((zone.X - 100) * scale, (zone.Y - 40) * scale);
                    var color = zone.Role == 3 ? Color.FromRgb(215, 128, 255) : Color.FromRgb(255, 202, 71);
                    var ring = new SolidColorBrush(color);
                    var line = new Pen(ring, 1.8) { DashStyle = DashStyles.Dash };
                    dc.DrawEllipse(new SolidColorBrush(color) { Opacity = 0.18 }, line, center, radius, 0.75 * radius);
                    dc.DrawEllipse(ring, null, center, 2.4, 2.4);
                }
                dc.Pop();
            }
            if (!Entries || split == null) return;
            var font = new Typeface(new FontFamily("Segoe UI"), FontStyles.Normal, FontWeights.Bold, FontStretches.Normal);
            var border = new Pen(active, 1);
            double dpi = VisualTreeHelper.GetDpi(this).PixelsPerDip;
            for (int i = 0; i < split.cells.Length && split.cells[i] != 0; i++)
            {
                int cell = split.cells[i] - 1;
                double x = 5.5 + 11 * (cell % 30), y = 5.5 + 11 * (cell / 30);
                var number = new FormattedText(split.groups[i].ToString(CultureInfo.InvariantCulture),
                    CultureInfo.InvariantCulture, FlowDirection.LeftToRight, font, 11, point, dpi);
                double w = Math.Max(18, number.Width + 8);
                double left = Math.Max(1, Math.Min(Width - w - 1, x - w / 2));
                double top = y > 25 ? y - 24 : y + 7;
                dc.DrawRoundedRectangle(Get("SurfaceInset"), border, new Rect(left, top, w, 17), 5, 5);
                dc.DrawText(number, new Point(left + (w - number.Width) / 2, top + (17 - number.Height) / 2));
            }
        }
    }
}
