using ReflexCore.Vision;
using System;
using System.Linq;
using System.Threading;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Threading;
using GuidePair = ReflexCore.Studio.ReplayAppSurface.RepeatSearch.GuidePair;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    sealed partial class ReplayDesk
    {
        const int AppTransfer = 9;
        const string AppWindowGone = "The selected window closed or changed. Choose another window or refresh.";
        ReplayAppRun appRun;
        CancellationTokenSource handoff;
        bool UsingApp => role == AppTransfer && appRun != null;
        string NoticeTitle => UsingApp || taskPanel?.InApps == true ? "Apps" : Name;

        void StartAppWindow()
        {
            if (appRun.Passive) { Say(appRun.Status); return; }
            // One foreground request following the explicit Teach/Apply click.
            // If Windows refuses it, the regular manual handoff still works.
            handoff = new CancellationTokenSource();
            _ = FocusApp(target.Source, ControlWindow.InputMark(), handoff.Token);
            Say($"Switch to {target.Source.Label} within 10 seconds. Wait for the next notice.");
        }

        static async System.Threading.Tasks.Task FocusApp(VisionWindowSource selected, uint mark, CancellationToken token)
        {
            try { await ControlWindow.FocusSelected(selected, mark, token); }
            catch (Exception) { /* The foreground gate in Tick is authoritative. */ }
        }

        void AdvanceApp(int now)
        {
            if (appRun.Step(now)) Finish(taskPanel.CompleteApp(appRun));
            else if (status != appRun.Status) Progress(appRun.Status, now);
        }

        void ReleaseApp()
        {
            handoff?.Cancel();
            handoff?.Dispose();
            handoff = null;
            appRun?.Dispose();
            appRun = null;
        }

        sealed partial class TaskPanel
        {
            readonly Button apps;
            readonly StackPanel appPane = new() { Visibility = Visibility.Collapsed };
            readonly ComboBox appWindow = Picker("App window"), appSkills = Picker("Learned action");
            readonly TextBlock appStatus = Detail("", 13), appCounts = Detail("", 12);
            readonly TextBlock cardTitle = Heading("Learned actions", 15), actionHint = Detail("Review before applying.");
            DockPanel lessonPicker;
            readonly TextBlock routeDetail = Detail("", 13);
            readonly TextBlock windowHint = Detail("Select an app window…", 13);
            Button teachApp, teachPair, teachTabEdge, rememberPosition, previewApp, suggestApp, applyApp, forgetApp, refreshApp, stopApp;
            Button extendApp, cancelDocument, repeatSearch, teachMatch, forgetMatch, teachField, forgetField;
            Button teachAnswer, forgetAnswer, changeInput, lookUpAnswer, keepClear;
            ContextMenu inputMenu;
            DockPanel matchRow;
            readonly TextBlock matchDetail = Detail("", 12);
            ReplayMatchChoice matchChoice;
            ReplayMatchStore matchStore;
            ReplayAppStart appStart;
            ReplayLocalFile<ReplayAppMemory> appStore, navigationStore;
            ReplayAppPreview appPreview;
            ReplayAppSurface.RepeatSearch recentLookup, linkOnPick;
            ReplayAppPlan.ResultCheck resultCheck;
            ReplayAppSurface.PaintScale.ResultCheck canvasCheck;
            long suggestedRevision;
            readonly DispatcherTimer appExpiry = new() { Interval = TimeSpan.FromSeconds(1) };
            bool appReady, changingApp, suggestOnPick;
            ReplayTextRequest textOnPick;
            VisionWindowSource[] editorChoices;
            const string MoreEditors = "Other apps…";
            internal bool InApps => appPane.Visibility == Visibility.Visible;
            VisionWindowSource SelectedApp => appWindow.SelectedItem as VisionWindowSource;
            ReplayAppLesson SelectedSkill => appSkills.SelectedItem as ReplayAppLesson;

            FrameworkElement AppPane()
            {
                appPane.Children.Add(Heading("Use a skill in another app", 18));
                Space(appPane, Detail("Choose a window to teach a skill or use one you’ve already shown."), 4);
                desk.panel.Activated += (_, _) => { if (InApps && desk.CanSwitch) DropClosedApp(); };
                appExpiry.Tick += (_, _) =>
                {
                    if (appPreview?.Position != null && recentLookup != null && !recentLookup.Fits(SelectedApp))
                    {
                        recentLookup = null;
                        RefreshApps();
                    }
                    if (DropClosedApp(quick: true) || appPreview?.Fits(SelectedSkill, SelectedApp) == true ||
                        canvasCheck?.Fits(SelectedApp) == true || resultCheck?.Current == true ||
                        recentLookup?.Fits(SelectedApp) == true ||
                        appStart?.Fits(SelectedSkill, SelectedApp) == true) return;
                    bool extending = appStart != null;
                    bool repeating = recentLookup != null || canvasCheck != null || resultCheck != null;
                    ClearAppPreview();
                    appStatus.Text = repeating ? "The one-minute window for checking again ended. Start a new request." :
                        extending ? "Step 1 is saved. To add a step later, use the action again." :
                        "Preview expired. Check the window again.";
                    RefreshApps();
                };
                appWindow.Margin = appSkills.Margin = new Thickness(0, 0, 8, 0);
                appWindow.SelectionChanged += (_, _) => NewAppSelection(false);
                appWindow.DropDownClosed += (_, _) =>
                {
                    if (!suggestOnPick) return;
                    var layout = appWindow.SelectedItem as GuidePick;
                    var pair = appWindow.SelectedItem as GuidePair;
                    if (RestoreEditorChoices())
                    {
                        ReopenPicker(textOnPick);
                        return;
                    }
                    suggestOnPick = false;
                    windowHint.Text = "Select an app window…";
                    var text = textOnPick;
                    textOnPick = null;
                    var link = linkOnPick;
                    linkOnPick = null;
                    var picked = SelectedApp;
                    if (appWindow.Items.Filter != null) appWindow.Items.Filter = null;
                    if (!InApps || desk.panel?.IsActive != true || !desk.CanSwitch) return;
                    if (pair != null) PreviewPair(text, pair);
                    else if (layout != null) PreviewLayout(text, layout);
                    else if (picked == null) appStatus.Text = "No window chosen. Request cancelled.";
                    else if (text?.NeedsWindow == true)
                    {
                        if (picked.SameWindow(text.Source) || picked.SameWindow(text.Through))
                        { appStatus.Text = "Choose separate windows for the input, journal and history."; return; }
                        var bound = text.Bind(picked);
                        textOnPick = bound;
                        suggestOnPick = true;
                        changingApp = true;
                        try
                        {
                            ExcludeSource(bound);
                        }
                        finally { changingApp = false; }
                        PreferEditors(bound);
                        ReopenPicker(bound);
                    }
                    else if (text != null) RunApp(text.TeachLink ? ReplayAppMode.Teach : ReplayAppMode.Preview, text, link);
                    else RunApp(ReplayAppMode.Suggest);
                };
                appSkills.SelectionChanged += (_, _) => NewAppSelection(true);
                refreshApp = desk.Button("Refresh", OpenApps);
                var target = new Grid();
                target.Children.Add(appWindow);
                windowHint.VerticalAlignment = VerticalAlignment.Center;
                windowHint.Margin = new Thickness(12, 0, 40, 0);
                windowHint.IsHitTestVisible = false;
                target.Children.Add(windowHint);
                Space(appPane, Row(target, refreshApp), 12);
                teachApp = desk.Button("Teach one action", () => RunApp(ReplayAppMode.Teach));
                teachPair = desk.Button("Teach two steps", () => RunApp(ReplayAppMode.TeachPair));
                teachPair.ToolTip = "Open Settings and show a search option, or start with a visible search option. Wait for step 2.";
                stopApp = desk.Button("Stop", desk.Stop);
                teachNumbers = desk.Button("Teach from pairs…", PickNumberInput);
                teachNumbers.ToolTip = "Show the answer here. Pick a separate input window. Two examples such as 12 → 9 and 24 → 18 teach 75%.";
                sizeFromText = desk.Button("Size from text…", PickSizeSource);
                sizeFromText.ToolTip = "Select dimensions such as 320 × 180 px in Notepad. Preview a proportional resize before changing Paint.";
                Space(appPane, Row(Heading("Show Replay", 15), teachApp, teachPair, teachNumbers, sizeFromText, stopApp), 14);
                Space(appPane, teachHint, 6);
                rememberPosition = desk.Button("Remember position", () => RunApp(ReplayAppMode.Position));
                rememberPosition.ToolTip = "Arrange this window first. Other windows keep their own size and monitor.";
                teachTabEdge = desk.Button("Teach tab position", () => RunApp(ReplayAppMode.TeachTabEdge));
                teachTabEdge.ToolTip = "Click the leftmost or rightmost tab. The other app can use different names and have more tabs.";
                teachMatch = desk.Button("Teach match", () =>
                {
                    var previous = appPreview?.Correction() ?? recentLookup;
                    if (previous?.Correctable != null) RunApp(ReplayAppMode.Teach, previous.Plan.Request, previous);
                    else RunApp(ReplayAppMode.Teach, ReplayTextRequest.Demonstration);
                });
                teachField = desk.Button("Teach key", () => RunApp(ReplayAppMode.Teach, ReplayTextRequest.FieldExample));
                teachField.ToolTip = "Highlight a code after ID, Order, Batch, Ticket, Invoice or Build. Replay remembers only the field type.";
                readCalculation = desk.Button("Read calculation", () => RunApp(ReplayAppMode.ReadCalculation));
                readCalculation.ToolTip = "Finish a calculation such as 7 × 4 = 28. Preview just the operation before saving.";
                readScale = desk.Button("Read scale", () => RunApp(ReplayAppMode.ReadScale));
                readScale.ToolTip = "In Paint, enter a percentage such as 200% in Resize and skew. Leave it open, click Read scale, then wait for Ready.";
                previewScale = desk.Button("Preview scale", () => RunApp(ReplayAppMode.PreviewScale));
                previewScale.ToolTip = "Calculate both dimensions from the current canvas. Resize once changes Paint without saving.";
                Space(appPane, Row(Detail("Teach"), teachMatch, teachField, readCalculation, readScale, previewScale, teachTabEdge, rememberPosition), 8);
                forgetMatch = desk.Button("Forget match", ForgetOrder);
                forgetField = desk.Button("Forget key", () => ForgetMatch(Part.Key));
                forgetAnswer = desk.Button("Forget answer", () => ForgetMatch(Part.Answer));
                Space(appPane, matchRow = Row(matchDetail, forgetMatch, forgetField, forgetAnswer), 4);

                var card = new StackPanel { Margin = new Thickness(14) };
                card.Children.Add(cardTitle);
                forgetApp = desk.Button("Forget action", ForgetApp);
                var review = new Grid();
                review.Children.Add(lessonPicker = Row(appSkills, forgetApp));
                routeDetail.VerticalAlignment = VerticalAlignment.Center;
                review.Children.Add(routeDetail);
                Space(card, review, 8);
                extendApp = desk.Button("Add a step", () => RunApp(ReplayAppMode.Extend));
                extendApp.ToolTip = "Keep this change and show what comes next in the same window. Available for one minute.";
                extendApp.Visibility = Visibility.Collapsed;
                lookUpAnswer = desk.Button("Look up answer…", () =>
                {
                    if (!desk.CanSwitch || !InApps) return;
                    var next = appPreview?.NextDocument(SelectedApp) ?? recentLookup?.NextDocument(SelectedApp);
                    if (next?.PickingDestination == true) OpenAppList(true, next.Plan.Request, next);
                    else if (next != null) PreviewBoundDocument(next);
                });
                Space(card, Row(appCounts, extendApp, lookUpAnswer), 5);
                previewApp = desk.Button("Preview in app", () => RunApp(ReplayAppMode.Preview));
                suggestApp = desk.Button("Suggest", () => RunApp(ReplayAppMode.Suggest));
                suggestApp.ToolTip = "Preview a learned action without applying it. From Overview or Tasks, try “Suggest an app skill”.";
                applyApp = desk.Button("Apply once", () =>
                {
                    if (appPreview?.Example != null) RunApp(ReplayAppMode.ReadNumbers);
                    else if (appPreview?.Calculation != null) SaveCalculation();
                    else RunApp(ReplayAppMode.Apply);
                }, true);
                repeatSearch = desk.Button("Check again", () =>
                {
                    var recent = recentLookup;
                    if (appPreview?.Paint?.Correction is { } correction)
                    {
                        if (!desk.CanSwitch || !InApps || !appReady || !appPreview.Fits(null, SelectedApp) ||
                            !correction.Fits(correction.Destination.Window)) return;
                        // Teaching is a new task. Drop the pending resize
                        // before binding the editor, even if teaching fails.
                        ClearAppPreview();
                        SelectBoundWindow(correction.Destination.Window);
                        recent = correction;
                    }
                    if (recent == null || !recent.Fits(SelectedApp)) return;
                    if (recent.SizeCanvas != null)
                    {
                        if (recent.Correctable != null) RunApp(ReplayAppMode.Teach, recent.Plan.Request, recent);
                        else PreviewTaughtSize(recent);
                    }
                    else if (recent.OrderPending) PreviewBoundDocument(recent.ReviewHistory(SelectedApp));
                    else if (recent.PickingDestination) OpenAppList(true, recent.Plan.Request, recent);
                    else RunApp(ReplayAppMode.Preview, recent.Plan.Request, recent);
                }, true);
                changeInput = desk.Button("New source…", ChooseLookupInput);
                changeInput.ToolTip = "Keep the destination and preview a fresh result from another window.";
                keepClear = desk.Button("Keep clear of…", CompareWindows);
                cancelDocument = desk.Button("Cancel", () => { ClearAppPreview(); RefreshApps(); });
                teachAnswer = desk.Button("Teach answer", () => RunApp(ReplayAppMode.TeachAnswer));
                teachAnswer.ToolTip = "After Ready, select the value beside the key in a two-column row. Only the choice of record is saved.";
                Space(card, Row(actionHint, suggestApp, previewApp, keepClear, teachAnswer, repeatSearch, changeInput, cancelDocument, applyApp), 10);
                Space(appPane, desk.studio.LivingCard(card), 14);
                AutomationProperties.SetLiveSetting(appStatus, AutomationLiveSetting.Polite);
                appStatus.MinHeight = 38;
                continueSize = desk.Button("Preview next size", () =>
                {
                    if (!InApps || !continueSize.IsVisible) return;
                    if (canvasCheck != null) RunApp(ReplayAppMode.CheckScale);
                    else if (sizePaint?.SameWindow(SelectedApp) == true) OpenSizeRequest(true);
                });
                continueSize.Visibility = Visibility.Collapsed;
                Space(appPane, Row(appStatus, continueSize), 12);
                Space(appPane, Detail("Esc stops the run. Moving the mouse stops Apply. Supported English and Russian controls include Preview, Settings, History, Match case, Whole word, Wrap search and Regex.", 12), 6);
                Space(appPane, Detail("Show the same setting again to correct it. Replay encrypts lessons and recent choices for this Windows user. It saves no search terms or window names. Forget action clears its history.", 12), 6);
                return appPane;
            }

            internal void ShowAppStatus(string text) => appStatus.Text = text;
            internal bool OfferResultCheck(ReplayAppRun run)
            {
                if (!InApps || !run.Source.SameWindow(SelectedApp)) return false;
                if (run.UnconfirmedCanvas is { } canvas)
                {
                    ClearAppPreview();
                    canvasCheck = canvas;
                    continueSize.Content = "Check size";
                    continueSize.ToolTip = "Read the original Paint canvas twice. No resize or lesson will be applied.";
                    continueSize.Visibility = Visibility.Visible;
                    appExpiry.Start();
                    return true;
                }
                if (!ReferenceEquals(SelectedSkill, run.Lesson)) return false;
                resultCheck = run.UnconfirmedOptions;
                if (resultCheck != null) appExpiry.Start();
                return resultCheck != null;
            }
            void ClearAppPreview()
            {
                continueSize.Visibility = Visibility.Collapsed;
                if (inputMenu != null) inputMenu.IsOpen = false;
                resultCheck = null;
                canvasCheck = null;
                appExpiry.Stop();
                if (appPreview == null && appStart == null && recentLookup == null) return;
                recentLookup = null;
                appStart = null;
                extendApp.Visibility = Visibility.Collapsed;
                appPreview = null;
                applyApp.IsEnabled = false;
                // Say also shows the offer in the recorder and the floating
                // notice. A later Replay action may already own those surfaces.
                string offer = appStatus.Text;
                appStatus.Text = "";
                if (desk.message != null && desk.message.Text == offer) desk.message.Text = "";
                if (desk.status != offer) return;
                desk.status = "";
                desk.HideNotice();
                desk.notice = null;
            }

            void OfferAppPreview(ReplayAppPreview preview, ReplayAppStart start = null)
            {
                ClearAppPreview();
                appPreview = preview;
                appStart = start;
                if (preview != null || start != null) appExpiry.Start();
            }

            // Revalidate the exact selection without enumerating other windows
            // or substituting another window of the same process.
            internal bool DropClosedApp(bool quick = false)
            {
                var selected = SelectedApp;
                if (selected == null) return false;
                try
                {
                    if (ReplayTarget.WindowPresent(selected) && (quick || selected.SameWindow(
                        VisionFrameSession.Bind(selected.Pid, selected.Window, selected.Label)))) return false;
                }
                catch (Exception ex) when (ex is ArgumentException or InvalidOperationException or
                                           System.ComponentModel.Win32Exception) { }
                ClearAppPreview();
                appWindow.SelectedItem = null;
                appStatus.Text = AppWindowGone;
                return true;
            }

            void NewAppSelection(bool skillChanged)
            {
                if (changingApp || desk.Busy) return;
                ClearAppPreview();
                // Changing the destination is not a new choice of lesson.
                if (skillChanged) suggestedRevision = 0;
                else if (DropClosedApp()) return;
                appStatus.Text = SelectedApp == null ? "Choose an app window." : SelectedSkill == null ?
                    "Ready to teach an action." : $"Use {SelectedSkill.Description} in this window. Choose Preview in app, then Apply once.";
                RefreshApps();
            }

            void OpenApps() => OpenAppList(false);

            void LoadMatch()
            {
                matchStore = new ReplayMatchStore(desk.choiceFolder);
                try { matchChoice = matchStore.Load(); }
                catch (Exception) { matchChoice = null; }
            }

            enum Part { Match, Code, Key, Answer }

            void ForgetOrder()
            {
                if (matchChoice?.CodeLast == null) { ForgetMatch(Part.Match); return; }
                if (matchChoice.Last == null) { ForgetMatch(Part.Code); return; }
                var menu = ChoiceMenu(forgetMatch);
                menu.Items.Add(WindowItem("Forget exact code order", () => ForgetMatch(Part.Code)));
                menu.Items.Add(WindowItem("Forget general match order", () => ForgetMatch(Part.Match)));
                ShowChoices(menu);
            }

            void ForgetMatch(Part part)
            {
                if (!desk.CanSwitch || !appReady || matchChoice == null) return;
                ClearAppPreview();
                try
                {
                    matchChoice = part switch
                    {
                        Part.Answer => matchStore.ChangeAnswer(matchChoice, ReplayAnswer.None),
                        Part.Key => matchStore.ChangeField(matchChoice, ReplayField.None),
                        Part.Code => matchStore.ChangeCode(matchChoice, null),
                        _ => matchStore.Change(matchChoice, null)
                    };
                    layoutLesson = null;
                    lastPair = null;
                    guideRoles = null;
                    guideWindows = null;
                    appStatus.Text = part switch
                    {
                        Part.Answer => "Forgot the answer. The lookup is unchanged.",
                        Part.Key => "Forgot the key and its answer. Other search lessons are unchanged.",
                        Part.Code => "Forgot exact code order. Other searches are unchanged.",
                        _ => "Forgot the general match preference. Search options are unchanged."
                    };
                }
                catch (Exception) { LoadMatch(); appStatus.Text = "Preference changed or unavailable. Refresh and try again."; }
                RefreshApps();
            }

            void CancelAppRequest()
            {
                if (!suggestOnPick) return;
                suggestOnPick = false;
                windowHint.Text = "Select an app window…";
                textOnPick = null;
                linkOnPick = null;
                appWindow.IsDropDownOpen = false;
                RestoreEditorChoices();
                if (appWindow.Items.Filter != null) appWindow.Items.Filter = null;
                appStatus.Text = "Request cancelled. Nothing changed.";
            }

            sealed class SearchLabels : System.Windows.Data.IValueConverter
            {
                readonly System.Collections.Generic.Dictionary<VisionWindowSource, string> hints = new();
                internal SearchLabels(VisionWindowSource[] windows)
                {
                    // Keep the original ranking when a previous choice is
                    // removed from the next picker in the same request.
                    foreach (var group in windows.GroupBy(w => w.Pid))
                    {
                        var items = group.ToArray();
                        var positions = ReplayTarget.WindowHints(items) ?? ReplayTarget.EditorStack(items);
                        if (positions == null) continue;
                        for (int i = 0; i < items.Length; i++) hints.Add(items[i], positions[i]);
                    }
                }
                public object Convert(object value, Type type, object parameter, System.Globalization.CultureInfo culture) =>
                    value is VisionWindowSource item ? Describe(item) :
                    value is GuidePick or GuidePair ? value.ToString() : value as string ?? "";

                internal string Describe(VisionWindowSource item) =>
                    hints.TryGetValue(item, out var hint) ? $"{hint} · {item.Label}" : item.Label;
                public object ConvertBack(object value, Type type, object parameter, System.Globalization.CultureInfo culture) =>
                    System.Windows.Data.Binding.DoNothing;

                internal static DataTemplate Template(VisionWindowSource[] windows)
                {
                    var row = new FrameworkElementFactory(typeof(TextBlock));
                    row.SetBinding(TextBlock.TextProperty, new System.Windows.Data.Binding { Converter = new SearchLabels(windows) });
                    return new DataTemplate { VisualTree = row };
                }
            }

            // Return to a window already chosen for this request. A fresh
            // passive preview verifies the control and tab before any lesson.
            void PreviewBoundDocument(ReplayAppSurface.RepeatSearch next)
            {
                var target = next?.Destination?.Window;
                if (!desk.CanSwitch || !InApps || target == null || !next.CanRead(target)) return;
                SelectBoundWindow(target);
                RunApp(ReplayAppMode.Preview, next.Plan.Request, next);
            }

            void SelectBoundWindow(VisionWindowSource target)
            {
                changingApp = true;
                try
                {
                    appWindow.ItemsSource = new[] { target };
                    appWindow.SelectedItem = target;
                }
                finally { changingApp = false; }
            }

            // Only list other windows. Don't read any values while the menu
            // is open. The regular reader checks the actual app and control.
            void ChooseLookupInput()
            {
                var previous = recentLookup;
                if (!desk.CanSwitch || !InApps || previous?.CanChangeInput != true || !previous.Fits(SelectedApp)) return;
                bool computing = previous.Plan.Request.Calculation != null;
                bool status = previous.Plan.Request.Status;
                var choices = ObservationWindows.Choices().Select(ReplayTarget.AppChoice).ToArray();
                WindowMenu(changeInput, choices, computing || status ? "Open another File Explorer or Notepad window, then choose New source." :
                    "Open another Calculator, File Explorer or Notepad window, then choose New source.",
                    (window, name) =>
                {
                    // Rank before excluding windows so Left / Middle / Right
                    // stay relative to the desktop, even in a shorter menu.
                    if (previous.Source.In(window) || previous.Index?.In(window) == true ||
                        previous.Destination.In(window) || previous.History?.In(window) == true ||
                        previous.SavedGuide?.In(window) == true) return null;
                    ReplayTextRequest.Input kind;
                    if (ReplayTarget.ExplorerCandidate(window))
                        kind = status ? ReplayTextRequest.Input.ExplorerCode : ReplayTextRequest.Input.ExplorerNumber;
                    else if (!computing && !status && window.Label.StartsWith("CalculatorApp ", StringComparison.OrdinalIgnoreCase))
                        kind = ReplayTextRequest.Input.Calculator;
                    else if (window.Label.StartsWith("Notepad ", StringComparison.OrdinalIgnoreCase))
                        kind = ReplayTextRequest.Input.Selection;
                    else return null;
                    return WindowItem((kind == ReplayTextRequest.Input.Selection ? "Selected text · " : "") + name, () =>
                    {
                        if (previous != recentLookup) return;
                        var next = previous.ChangeInput(kind, window, SelectedApp);
                        if (next != null) RunApp(ReplayAppMode.Preview, next.Plan.Request, next);
                    });
                });
            }

            ReplayAppLesson PositionLesson => appSkills.Items.Cast<ReplayAppLesson>()
                .FirstOrDefault(e => e.Action == ReplayAppAction.Position);

            void UsePosition(ReplayAppLesson lesson)
            {
                changingApp = true;
                try { appSkills.SelectedItem = lesson; }
                finally { changingApp = false; }
            }

            void CompareWindows()
            {
                var target = SelectedApp;
                var lesson = PositionLesson;
                if (!desk.CanSwitch || !InApps || target == null || lesson == null) return;
                if (appPreview?.Alongside != null)
                {
                    RunApp(ReplayAppMode.Apply, showBeside: true);
                    return;
                }
                if (recentLookup != null)
                {
                    if (!recentLookup.CanCompare || !recentLookup.Fits(target)) return;
                    UsePosition(lesson);
                    RunApp(ReplayAppMode.Preview, avoid: recentLookup.Source.Window);
                    return;
                }
                if (SelectedSkill != lesson) return;
                var windows = ObservationWindows.Choices().Select(ReplayTarget.AppChoice)
                    .Where(w => !w.Label.StartsWith("(dialog) ", StringComparison.Ordinal)).ToArray();
                WindowMenu(keepClear, windows, "Open another window on the same monitor.", (window, name) =>
                    target.SameWindow(window) ? null : WindowItem(name, () =>
                    {
                        if (SelectedSkill == lesson && target.SameWindow(SelectedApp) && recentLookup == null)
                            RunApp(ReplayAppMode.Preview, avoid: window);
                    }));
            }

            MenuItem WindowItem(string label, Action choose)
            {
                var item = new MenuItem { Header = label };
                item.SetResourceReference(StyleProperty, "HistoryItem");
                AutomationProperties.SetName(item, label);
                item.Click += (_, _) => { if (desk.CanSwitch && InApps) choose(); };
                return item;
            }

            ContextMenu ChoiceMenu(FrameworkElement button)
            {
                var menu = new ContextMenu { PlacementTarget = button,
                    Placement = System.Windows.Controls.Primitives.PlacementMode.Bottom };
                menu.Resources.MergedDictionaries.Add(desk.studio.Resources);
                menu.SetResourceReference(StyleProperty, "HistoryMenu");
                return menu;
            }

            void WindowMenu(FrameworkElement button, VisionWindowSource[] windows, string empty,
                Func<VisionWindowSource, string, MenuItem> create)
            {
                var menu = ChoiceMenu(button);
                var labels = new SearchLabels(windows);
                foreach (var window in windows)
                    if (create(window, labels.Describe(window)) is MenuItem item) menu.Items.Add(item);
                if (menu.Items.Count == 0) { appStatus.Text = empty; return; }
                ShowChoices(menu);
            }

            void ShowChoices(ContextMenu menu)
            {
                inputMenu = menu;
                menu.Closed += (_, _) => { if (inputMenu == menu) inputMenu = null; };
                menu.IsOpen = true;
            }

            // These identities belong to this panel only. Even for a repeat,
            // repopulate the picker and build a new preview from live windows.
            VisionWindowSource[] guideWindows;
            string[] guideRoles;
            ReplayMatchChoice layoutLesson;
            GuidePair lastPair;

            void PreviewPair(ReplayTextRequest text, GuidePair pair)
            {
                // This was an explicit picker choice. Reuse only the two
                // editors. The normal preview rechecks both controls and tabs.
                var open = ObservationWindows.Choices().Select(ReplayTarget.AppChoice).ToArray();
                var bound = pair == lastPair ? pair.Bind(text, open) : null;
                if (bound == null) { appStatus.Text = "The editor pair changed. Choose the windows again."; return; }
                ReplayTextPlan plan;
                try { plan = bound.Compose(appStore.Load()); }
                catch (Exception) { appStatus.Text = "Could not read the search lessons. Refresh and try again."; return; }
                var next = pair.Preview(plan?.WithChoice(matchChoice));
                if (next == null) { appStatus.Text = "Review the lookup rules and preview again."; return; }
                PreviewBoundDocument(next);
            }

            sealed class GuidePick
            {
                internal readonly VisionWindowSource Journal, History, Guide;
                readonly string[] roles;
                readonly bool same;

                internal GuidePick(VisionWindowSource[] editors, string[] positions, string[] roles, bool same)
                {
                    Journal = editors[Array.IndexOf(positions, roles[0])];
                    History = editors[Array.IndexOf(positions, roles[1])];
                    Guide = editors[Array.IndexOf(positions, roles[2])];
                    this.roles = roles;
                    this.same = same;
                }

                internal bool Matches(GuidePick fresh) => fresh != null && same == fresh.same &&
                    roles.SequenceEqual(fresh.roles) && Journal.SameWindow(fresh.Journal) &&
                    History.SameWindow(fresh.History) && Guide.SameWindow(fresh.Guide);

                public override string ToString() => (same ? "Same windows" : "Use layout") +
                    $" · Journal {roles[0]} · History {roles[1]} · Guide {roles[2]}";
            }

            GuidePick LayoutFor(ReplayTextRequest text, VisionWindowSource[] editors)
            {
                if (text?.Source == null || !text.NeedsIndex ||
                    text.GuideLesson?.Same(layoutLesson) != true || ReplayTarget.IsEditor(text.Source)) return null;
                var previous = ReplayTarget.PreviousRoles(guideWindows, editors);
                if (previous == null) return null;
                bool same = previous.Length == 3;
                var positions = ReplayTarget.GuideRoles(editors, same);
                if (positions == null) return null;
                var roles = same ? previous.Select(i => positions[i]).ToArray() : guideRoles;
                return roles != null && roles.All(role => positions.Contains(role))
                    ? new GuidePick(editors, positions, roles, same) : null;
            }

            void PreviewLayout(ReplayTextRequest text, GuidePick pick)
            {
                var fresh = LayoutFor(text, ObservationWindows.Choices().Select(ReplayTarget.AppChoice)
                    .Where(ReplayTarget.IsEditor).ToArray());
                if (!pick.Matches(fresh))
                { appStatus.Text = "Layout changed. Choose the windows again."; return; }
                changingApp = true;
                try { appWindow.SelectedItem = pick.Guide; }
                finally { changingApp = false; }
                if (pick.Guide.SameWindow(SelectedApp))
                    RunApp(ReplayAppMode.Preview, text.Bind(pick.Journal).Bind(pick.History));
            }

            // Prioritize known editors without inspecting any document or
            // excluding other apps with an accessible text surface.
            void PreferEditors(ReplayTextRequest text)
            {
                var all = appWindow.Items.Cast<VisionWindowSource>().ToArray();
                var editors = all.Where(ReplayTarget.IsEditor).ToArray();
                var layout = LayoutFor(text, editors);
                bool pair = lastPair?.Bind(text, all) != null;
                if (!pair && (editors.Length == 0 || editors.Length == all.Length && layout == null)) return;
                editorChoices = all;
                var choices = editors.Cast<object>().ToList();
                if (pair) choices.Insert(0, lastPair);
                if (layout != null) choices.Add(layout);
                if (editors.Length != all.Length) choices.Add(MoreEditors);
                appWindow.ItemsSource = choices;
            }

            bool RestoreEditorChoices()
            {
                if (editorChoices == null) return false;
                var selected = SelectedApp;
                bool expand = appWindow.SelectedItem as string == MoreEditors;
                changingApp = true;
                try
                {
                    appWindow.ItemsSource = editorChoices;
                    editorChoices = null;
                    appWindow.SelectedItem = selected;
                }
                finally { changingApp = false; }
                return expand;
            }

            // Let the old popup close first. Cancel before reading a source
            // if the user leaves this request between the two choices.
            void ReopenPicker(ReplayTextRequest request)
            {
                appWindow.Dispatcher.BeginInvoke(DispatcherPriority.Input, new Action(() =>
                {
                    if (!suggestOnPick || !ReferenceEquals(textOnPick, request)) return;
                    if (!InApps || desk.panel?.IsActive != true || !desk.CanSwitch) { CancelAppRequest(); return; }
                    if (!HasDestination()) return;
                    windowHint.Text = request?.WindowHint ?? "Select an app window…";
                    appStatus.Text = PickHint(request);
                    appWindow.Focus();
                    appWindow.IsDropDownOpen = true;
                }));
            }

            void ExcludeSource(ReplayTextRequest text, VisionWindowSource history = null)
            {
                history ??= text.GuideHistory;
                appWindow.ItemsSource = appWindow.Items.Cast<VisionWindowSource>()
                    .Where(w => !w.SameWindow(text.Source) && !w.SameWindow(text.Through) && !w.SameWindow(history)).ToList();
                appWindow.SelectedItem = null;
                windowHint.Visibility = Visibility.Visible;
            }

            bool HasDestination()
            {
                if (appWindow.Items.Count > 0) return true;
                CancelAppRequest();
                appStatus.Text = "Open a different editor to search, then try again.";
                return false;
            }

            string PickHint(ReplayTextRequest text)
            {
                if (text == null) return "Choose one window for a suggestion. Nothing will run until you approve.";
                if (text.Status && text.NeedsSource && !text.FileCode)
                    return "Choose the editor with one complete code selected, such as B-43.";
                if (lastPair != null && appWindow.Items.Contains(lastPair))
                    return "Use the same log and guide for a fresh preview, or choose another log below.";
                if (text.Explain && text.GuideHistory != null)
                    return "Choose a separate editor with one explanation for each status. Only the explanation will be offered.";
                if (text.GuideLesson != null && !text.NeedsSource)
                    return text.WindowHint + ". Choose a different window. Only the final result will be offered for selection.";
                if (text.Calculation != null && text.Trace && !text.NeedsSource)
                    return $"Choose a history to follow the {matchChoice.Field} key after applying {text.Calculation.Label}.";
                if (text.Calculation != null && !text.NeedsSource)
                    return $"Choose a different editor to find the result of {text.Calculation.Label}. No input sent.";
                if (text.Calculation != null && text.From == ReplayTextRequest.Input.Selection)
                    return $"Choose the editor with one whole number selected. Replay will apply {text.Calculation.Label}.";
                if (text.NeedsSource) return text.From switch
                {
                    ReplayTextRequest.Input.Calculator => "Choose Windows Calculator first.",
                    ReplayTextRequest.Input.ExplorerCode => "Choose File Explorer with one item selected, such as Batch B-43.txt. Only its name is used.",
                    ReplayTextRequest.Input.ExplorerNumber => "Choose File Explorer with one item selected. Only its displayed name is used.",
                    _ => "Choose the editor with the selection first."
                };
                if (text.TeachLink) return "Choose the journal to teach. After Ready, drag over a code on the matching line.";
                if (text.NeedsIndex) return $"Choose the lookup document with a {matchChoice.Field} number on the matching line.";
                if (text.Trace) return $"Choose another editor to find that {matchChoice.Field} number. Nothing has been read yet.";
                if (text.Status) return "Choose a status log with two columns, such as B-43 | shipped. Exact code only.";
                if (text.From == ReplayTextRequest.Input.Selection) return "Now choose a different editor to search. Nothing has been read yet.";
                if (text.FileCode) return "Choose an editor to find the complete code from the selected name. No file will open.";
                if (text.From == ReplayTextRequest.Input.ExplorerNumber)
                    return "Choose an editor to search for the number in the selected name. No file will open.";
                if (text.From == ReplayTextRequest.Input.Calculator)
                    return "Choose an editor to search for the integer on the Windows Calculator display. No clipboard access.";
                return "Choose one editor to search its document locally. Text stays in memory. Selecting a match requires approval.";
            }

            internal void OpenAppList(bool suggest, ReplayTextRequest text = null, ReplayAppSurface.RepeatSearch link = null)
            {
                if (!desk.CanSwitch) return;
                CancelAppRequest();
                desk.PausePreview();
                ShowMode(false, true);
                ((ScrollViewer)desk.panel.Content).ScrollToTop();
                ClearAppPreview();
                appReady = false;
                changingApp = true;
                try
                {
                    if (desk.blocked || desk.choiceFolder == null)
                    { appStatus.Text = "Lessons unavailable in this session."; return; }
                    var previous = SelectedApp;
                    var open = ObservationWindows.Choices().Select(ReplayTarget.AppChoice).ToList();
                    appWindow.ItemTemplate = text == null ? null : SearchLabels.Template(open.ToArray());
                    appWindow.ItemsSource = open;
                    appWindow.SelectedItem = suggest ? null : open.FirstOrDefault(w => w.SameWindow(previous));
                    appStore = ReplayAppStore.For(desk.choiceFolder, false);
                    navigationStore = ReplayAppStore.For(desk.choiceFolder, true);
                    LoadMatch();
                    LoadCalculation();
                    SetSkills(appStore.Load().Lessons.Concat(navigationStore.Load().Lessons).ToArray(), SelectedSkill);
                    appReady = true;
                    appStatus.Text = open.Count == 0 ? "Open an app and refresh the list." :
                        "Choose a window. Only Teach, Apply and Undo switch to it.";
                }
                catch (Exception) { appStatus.Text = "Could not load the app list or local lessons. Nothing changed."; }
                finally { changingApp = false; RefreshMode(); }
                if (!suggest || !appReady || appWindow.Items.Count == 0) return;
                if (text?.GuideLesson != null && !text.GuideLesson.Same(matchChoice))
                { appStatus.Text = "The lookup changed. Choose the task again."; return; }
                if (text?.Trace == true && (matchChoice == null || matchChoice.Field == ReplayField.None))
                {
                    appStatus.Text = "Show how to find the key first. Try Teach calculator link in Tasks or choose a window and use Teach key.";
                    return;
                }
                if (text == null && !CanSuggest)
                {
                    appStatus.Text = "No suggestions yet. Choose a window and teach an action first.";
                    return;
                }
                // A request owns just this picker opening. Never reuse a previous
                // window or inspect intermediate items while the user browses.
                if (!desk.panel.IsActive) { appStatus.Text = "Return to Tasks and preview the request again."; return; }
                if (link != null)
                {
                    if (!link.PickingDestination || link.Plan.Request != text || !link.Plan.Choice.Same(matchChoice))
                    { appStatus.Text = "The lesson changed. Request the task again."; return; }
                    ExcludeSource(text, link.Plan.History);
                    if (!HasDestination()) return;
                }
                else if (text?.NeedsSource == true && text.ExplorerItem)
                {
                    // Even a single open folder requires an explicit choice.
                    appWindow.Items.Filter = item => item is VisionWindowSource window && ReplayTarget.ExplorerCandidate(window);
                    if (appWindow.Items.Count == 0)
                    {
                        appWindow.Items.Filter = null;
                        appStatus.Text = "Open a folder in File Explorer and select one item, then try again.";
                        return;
                    }
                }
                else if (text?.NeedsSource == true && text.From == ReplayTextRequest.Input.Calculator)
                {
                    // Labels only narrow the picker. Verify the actual Windows package
                    // on the UIA worker before reading anything from the display.
                    var calculators = appWindow.Items.Cast<VisionWindowSource>()
                        .Where(w => w.Label.StartsWith("CalculatorApp ", StringComparison.OrdinalIgnoreCase)).Take(2).ToArray();
                    if (calculators.Length == 1)
                    {
                        text = text.Bind(calculators[0]);
                        ExcludeSource(text);
                        if (!HasDestination()) return;
                    }
                    else if (calculators.Length == 0)
                    { appStatus.Text = "Open Windows Calculator, then try again."; return; }
                    else appWindow.Items.Filter = item => item is VisionWindowSource w &&
                        w.Label.StartsWith("CalculatorApp ", StringComparison.OrdinalIgnoreCase);
                }
                if (text != null && (!text.NeedsSource || text.From == ReplayTextRequest.Input.Selection)) PreferEditors(text);
                windowHint.Text = text?.WindowHint ?? "Select an app window…";
                appStatus.Text = link?.Plan.History == null ? PickHint(text) :
                    "Choose a separate editor with a guide, such as a status and its explanation on each line.";
                appWindow.Focus();
                textOnPick = text;
                linkOnPick = link;
                suggestOnPick = true;
                appWindow.IsDropDownOpen = true;
            }

            void SetSkills(ReplayAppLesson[] entries, ReplayAppLesson prefer)
            {
                var selected = entries.FirstOrDefault(e => e.SameIntent(prefer)) ?? entries.FirstOrDefault();
                appSkills.ItemsSource = entries;
                appSkills.SelectedItem = selected;
            }

            void SaveSkills(ReplayAppMemory memory, bool navigation, ReplayAppLesson prefer)
            {
                var other = appSkills.Items.Cast<ReplayAppLesson>().Where(e => e.IsNavigation != navigation);
                var entries = memory.Lessons.Concat(other).ToArray();
                (navigation ? navigationStore : appStore).Save(memory);
                SetSkills(entries, prefer);
            }

            bool CanSuggest => appSkills.Items.Cast<ReplayAppLesson>().Any(e => e.CanSuggest);

            void RefreshApps()
            {
                bool idle = desk.CanSwitch && !desk.blocked;
                bool selected = idle && appReady && SelectedApp != null;
                appWindow.IsEnabled = idle && appReady;
                windowHint.Visibility = SelectedApp == null ? Visibility.Visible : Visibility.Collapsed;
                refreshApp.IsEnabled = idle;
                teachApp.IsEnabled = teachPair.IsEnabled = teachTabEdge.IsEnabled = rememberPosition.IsEnabled = selected;
                teachMatch.IsEnabled = teachField.IsEnabled = selected && matchChoice != null;
                bool calculator = SelectedApp?.Label.StartsWith("CalculatorApp ", StringComparison.OrdinalIgnoreCase) == true;
                readCalculation.Visibility = calculator ? Visibility.Visible : Visibility.Collapsed;
                teachNumbers.Visibility = calculator || SelectedApp != null && ReplayTarget.IsEditor(SelectedApp) ?
                    Visibility.Visible : Visibility.Collapsed;
                teachNumbers.IsEnabled = selected && calculation != null && appPreview?.Example == null;
                readCalculation.IsEnabled = selected && calculation != null;
                ShowScales(selected);
                teachMatch.Visibility = teachField.Visibility = calculator || PaintSelected ? Visibility.Collapsed : Visibility.Visible;
                bool hasCode = matchChoice?.CodeLast != null;
                bool hasMatch = matchChoice?.Last != null || hasCode, hasField = matchChoice != null && matchChoice.Field != ReplayField.None;
                forgetMatch.Content = !hasCode ? "Forget match" : matchChoice.Last == null ? "Forget codes" : "Forget match…";
                bool hasAnswer = hasField && matchChoice.Answer != ReplayAnswer.None;
                forgetAnswer.IsEnabled = idle && appReady && hasAnswer;
                forgetAnswer.Visibility = hasAnswer ? Visibility.Visible : Visibility.Collapsed;
                forgetMatch.IsEnabled = idle && appReady && hasMatch;
                forgetField.IsEnabled = idle && appReady && hasField;
                forgetMatch.Visibility = hasMatch ? Visibility.Visible : Visibility.Collapsed;
                forgetField.Visibility = hasField ? Visibility.Visible : Visibility.Collapsed;
                matchRow.Visibility = hasMatch || hasField ? Visibility.Visible : Visibility.Collapsed;
                matchDetail.Text = (matchChoice?.Last != null ? matchChoice.Description + (hasCode ? "  ·  " : "") : "") +
                    (hasCode ? matchChoice.CodeDescription : "") +
                    (hasField ? (hasMatch ? "  ·  " : "") + $"Key · {matchChoice.Field}" : "") +
                    (hasField && matchChoice.Rules != ReplayLinkRule.None ? $" · {ReplayLink.Describe(matchChoice.Rules)}" : "") +
                    (hasAnswer ? $" · {matchChoice.Answer} record → answer" : "");
                stopApp.IsEnabled = desk.UsingApp;
                var skill = SelectedSkill;
                appSkills.IsEnabled = forgetApp.IsEnabled = idle && appReady && skill != null;
                previewApp.IsEnabled = selected && skill != null;
                previewApp.Content = resultCheck == null ? "Preview in app" : "Check result";
                previewApp.ToolTip = resultCheck == null ?
                    "If a search option is hidden, Replay can use a separate Open Settings lesson. Review both steps here." :
                    "For one minute, check the original tab or options without repeating the action or updating history.";
                suggestApp.IsEnabled = selected && CanSuggest;
                bool canReview = selected && appPreview?.Fits(skill, SelectedApp) == true;
                applyApp.IsEnabled = canReview && appPreview.Document?.CanShow != false;
                extendApp.IsEnabled = selected && appStart?.Fits(skill, SelectedApp) == true;
                extendApp.Visibility = extendApp.IsEnabled ? Visibility.Visible : Visibility.Collapsed;
                extendApp.SetResourceReference(StyleProperty, extendApp.IsEnabled ? "LivingPrimary" : "LivingButton");
                previewApp.SetResourceReference(StyleProperty, previewApp.IsEnabled && !applyApp.IsEnabled && !extendApp.IsEnabled ?
                    "LivingPrimary" : "LivingButton");
                applyApp.SetResourceReference(StyleProperty, applyApp.IsEnabled ? "LivingPrimary" : "LivingButton");
                var document = appPreview?.Document;
                bool correct = document?.Correctable != null || recentLookup?.Correctable != null;
                bool orderCode = document?.NeedsOrder == true && document.Plan.Request.Status;
                teachMatch.Content = orderCode ? "Teach code order" : correct ? "Correct match" : "Teach match";
                teachMatch.ToolTip = orderCode ? "After Ready, drag over the full status beside the first or last exact code." : correct ?
                    "After Ready, drag over the other end of this search. For a selected code, you can show the first or last complete, case-sensitive copy." :
                    "After Ready, drag over the first or last repeated word or standalone number. Only the direction is saved.";
                bool canTeach = document?.CanTeachAnswer == true;
                bool needsOrder = document?.NeedsOrder == true;
                teachAnswer.Content = needsOrder ? "Teach order" : "Teach answer";
                teachAnswer.SetResourceReference(StyleProperty, needsOrder ? "LivingPrimary" : "LivingButton");
                teachAnswer.IsEnabled = canReview && canTeach;
                teachAnswer.Visibility = canTeach ? Visibility.Visible : Visibility.Collapsed;
                bool searching = document != null || recentLookup != null;
                bool arranging = appPreview?.Position != null;
                bool compare = recentLookup?.CanCompare == true && PositionLesson != null;
                bool together = appPreview?.Alongside != null;
                keepClear.Content = together ? "Show + move" : compare ? "Beside source" : "Keep clear of…";
                keepClear.ToolTip = together ? appPreview.PlacementHint + "\nSource · " + appPreview.Alongside.Position.Neighbor.Label : compare ?
                    "Preview your saved position for this result without covering the input window." :
                    "Choose another window to keep uncovered. Replay adjusts the saved position if needed.";
                keepClear.Visibility = together || compare && !arranging || !searching && skill?.Action == ReplayAppAction.Position
                    ? Visibility.Visible : Visibility.Collapsed;
                keepClear.IsEnabled = together ? canReview && appPreview.CanPlace(PositionLesson, SelectedApp) :
                    selected && (!compare || recentLookup.Fits(SelectedApp));
                lessonPicker.Visibility = searching ? Visibility.Hidden : Visibility.Visible;
                routeDetail.Visibility = cancelDocument.Visibility = searching ? Visibility.Visible : Visibility.Collapsed;
                routeDetail.Text = document?.Route ?? recentLookup?.Route ?? "";
                previewApp.Visibility = suggestApp.Visibility = searching ? Visibility.Collapsed : Visibility.Visible;
                cancelDocument.Content = recentLookup == null ? "Cancel" : "Done";
                bool following = recentLookup?.PickingDestination == true;
                bool pending = recentLookup?.OrderPending == true;
                repeatSearch.Content = pending ? recentLookup.Plan.Request.Status ? "Review status" : "Review history" : following ? "Follow link" :
                    recentLookup?.FromExamples == true ? "Check next" : "Check again";
                repeatSearch.ToolTip = pending ? "Teach which record to use without choosing the windows again." :
                    "Read the current value and preview a fresh result. Available for one minute.";
                repeatSearch.Visibility = recentLookup != null ? Visibility.Visible : Visibility.Collapsed;
                repeatSearch.IsEnabled = selected && recentLookup?.Fits(SelectedApp) == true;
                changeInput.Visibility = recentLookup?.CanChangeInput == true ? Visibility.Visible : Visibility.Collapsed;
                changeInput.IsEnabled = repeatSearch.IsEnabled;
                int linkLine = document?.LinkLine ?? recentLookup?.LinkLine ?? 0;
                bool offerNext = linkLine > 0 || document?.Plan.CanUseAnswer == true && document.CanShow ||
                    recentLookup?.CanUseAnswer == true;
                bool returning = recentLookup?.SavedGuide != null;
                lookUpAnswer.Content = linkLine > 0 ? $"Follow {(document?.Plan ?? recentLookup.Plan).Choice.Field} · line {linkLine}…" :
                    returning ? "Continue to guide" : (document?.Plan ?? recentLookup?.Plan)?.Request.Status == true ?
                        "Explain status…" : "Look up answer…";
                lookUpAnswer.ToolTip = linkLine > 0 ? "Your link lesson found a reference beside this amount. Choose a history to follow it without selecting the amount." :
                    returning ? "Check the same guide with the new rule. Review the result before selecting it." :
                    "Pick a guide with one explanation next to each answer. Only the final result will be offered for selection.";
                lookUpAnswer.Visibility = offerNext ? Visibility.Visible : Visibility.Collapsed;
                lookUpAnswer.IsEnabled = offerNext && (canReview || repeatSearch.IsEnabled);
                applyApp.Visibility = arranging || recentLookup == null && !needsOrder ? Visibility.Visible : Visibility.Collapsed;
                cardTitle.Text = document?.Summary ?? recentLookup?.Summary ?? "Learned actions";
                actionHint.Text = together ? "Select only or select and move." :
                    arranging && searching ? "Check again ends this move." :
                    pending ? "Choose which record to use." :
                    orderCode ? "Show the first or last status." : needsOrder ? "Show the first or last answer." :
                    canTeach ? "Show a value beside the key." :
                    following ? "Pick a different editor within 1 min." :
                    correct ? "Wrong copy? Use Correct match." :
                    recentLookup != null ? "New value? Check the same windows for 1 min." :
                    document != null ? "Select and reveal. No edits." : "Review before applying.";
                applyApp.Content = document != null ? document.RevealLabel :
                    appPreview?.Plan?.RemainingOnly == true ? "Apply step 2" :
                    appPreview?.Plan?.FollowUp != null ? "Apply both" :
                    appPreview?.Restore != null ? "Undo move" :
                    appPreview?.Position?.Neighbor != null ? "Move once" : "Apply once";
                appCounts.Text = searching ? document?.SearchDescription ?? recentLookup.SearchDescription ?? recentLookup.Plan.Description :
                    skill == null ? hasField ? "Open Tasks and choose File Explorer, Calculator or Selected text." :
                        calculation?.Saved == true ? $"Saved {calculation.Label}. Open Tasks to apply it to a new input." :
                        hasMatch ? "Add Match case or Whole word with Teach one action." :
                        "No lessons yet. Teach one action to start." :
                    $"{ReplayTake.Count(skill.Demonstrations, "example")}  ·  {ReplayTake.Count(skill.Verified, "verified change")}" +
                    (skill.SuggestedVerifications == 0 ? "" : $"  ·  {skill.SuggestedVerifications} from suggestions");
                if (recentLookup?.SizeCanvas != null)
                {
                    bool choose = recentLookup.Correctable != null;
                    teachMatch.Visibility = Visibility.Collapsed;
                    if (choose) ShowSizeOrder(recentLookup);
                    else
                    {
                        repeatSearch.Content = "Preview size";
                        repeatSearch.ToolTip = "Read the current file, list and Paint canvas again. No resize until you approve.";
                    }
                    routeDetail.Text = "Explorer code → size list → Paint";
                    actionHint.Text = choose ? "Order also applies to File status." : "Check the new size first.";
                }
                else if (appPreview?.Example is { } pair)
                {
                    cardTitle.Text = "Example 1 of 2 · " + ReplayTake.Count(pair.Options, "possible operation");
                    routeDetail.Text = "Input · " + pair.Window.Label;
                    appCounts.Text = "Show a different input and answer in the same windows within one minute.";
                    actionHint.Text = "Neither example is saved.";
                    routeDetail.Visibility = cancelDocument.Visibility = Visibility.Visible;
                    lessonPicker.Visibility = previewApp.Visibility = suggestApp.Visibility = keepClear.Visibility = Visibility.Collapsed;
                    applyApp.Content = "Read next pair";
                }
                else if (appPreview?.Calculation is ReplayCalculation example)
                {
                    cardTitle.Text = (appPreview.NumberWindows != null ? "Two examples · " :
                        PaintSelected ? "Paint · " : "Calculator · ") + example.Label;
                    appCounts.Text = example.ScalePercent > 0 ?
                        $"Use with a selection, a file number or a Paint canvas at {example.ScalePercent}%." :
                        "Reuse the operation with a selected number or a number in a file name.";
                    actionHint.Text = calculation?.Saved == true ? "Replace " + calculation.Label + " with this operation?" : "Save the operation only.";
                    routeDetail.Text = "New number → " + example.Label + " → find the result in another editor";
                    routeDetail.Visibility = cancelDocument.Visibility = Visibility.Visible;
                    lessonPicker.Visibility = previewApp.Visibility = suggestApp.Visibility = keepClear.Visibility = Visibility.Collapsed;
                    applyApp.Content = "Save " + example.Label;
                }
                else if (appPreview?.Paint is { } scale)
                {
                    cardTitle.Text = "Paint · " + scale.Summary;
                    appCounts.Text = "Changes the whole open image in Paint. No file is saved.";
                    actionHint.Text = "Use Undo in Paint to revert.";
                    routeDetail.Text = scale.Steps;
                    routeDetail.Visibility = cancelDocument.Visibility = Visibility.Visible;
                    lessonPicker.Visibility = previewApp.Visibility = suggestApp.Visibility = keepClear.Visibility = Visibility.Collapsed;
                    applyApp.Content = "Resize once";
                    if (scale.Correction is { } order)
                    {
                        ShowSizeOrder(order);
                        repeatSearch.IsEnabled = canReview && order.Fits(order.Destination.Window);
                        repeatSearch.Visibility = Visibility.Visible;
                        actionHint.Text = "Changing the order also updates File status.";
                    }
                }
                else if (PaintSelected && skill == null && !searching && calculation?.ScalePercent > 0)
                {
                    cardTitle.Text = "Saved scale · " + calculation.Label;
                    appCounts.Text = "Close the resize dialog, deselect any region, then preview the whole image.";
                    actionHint.Text = "The image stays unsaved in Paint.";
                    lessonPicker.Visibility = previewApp.Visibility = suggestApp.Visibility = applyApp.Visibility = Visibility.Collapsed;
                }
            }

            void ForgetApp()
            {
                if (!desk.CanSwitch || !appReady || SelectedSkill == null) return;
                ClearAppPreview();
                try
                {
                    bool navigation = SelectedSkill.IsNavigation;
                    var memory = (navigation ? navigationStore : appStore).Load();
                    memory.Forget(SelectedSkill);
                    SaveSkills(memory, navigation, null);
                    appStatus.Text = "Forgot the action on this PC.";
                }
                catch (Exception) { appStatus.Text = "Could not forget the action. Refresh to reload your lessons."; }
                RefreshApps();
            }

            // A minimized or cloaked app can disappear from enumeration for
            // a while. Keep the selection so restoring it needs no new search.
            bool RefreshSelection(ReplayAppMode mode)
            {
                var previous = SelectedApp;
                VisionWindowSource current = null;
                try { current = ReplayTarget.RefreshChoice(previous); }
                catch (Exception ex) when (ex is ArgumentException or InvalidOperationException or
                                           System.ComponentModel.Win32Exception) { }
                if (current == null)
                {
                    if (DropClosedApp()) return false;
                    appStatus.Text = "Restore the selected window on this desktop, then try again.";
                    return false;
                }
                if (current.Label == previous.Label) return true;
                changingApp = true;
                try
                {
                    appWindow.ItemsSource = appWindow.Items.Cast<VisionWindowSource>().Select(w =>
                        w == previous ? current : w).ToList();
                    appWindow.SelectedItem = current;
                }
                finally { changingApp = false; }
                if (mode is not (ReplayAppMode.Apply or ReplayAppMode.Extend or ReplayAppMode.TeachAnswer)) return true;
                appStatus.Text = "The window changed. Preview it again.";
                return false;
            }

            void RunApp(ReplayAppMode mode, ReplayTextRequest text = null, ReplayAppSurface.RepeatSearch repeat = null,
                VisionWindowSource avoid = null, bool showBeside = false, VisionWindowSource inputWindow = null,
                ReplayAppSurface.SizeSource sizeSource = null)
            {
                if (!desk.CanSwitch || !InApps || !appReady || SelectedApp == null) return;
                var skill = SelectedSkill;
                var preview = appPreview;
                if (mode == ReplayAppMode.ReadNumbers && inputWindow == null && preview?.Example == null) return;
                if (showBeside && (mode != ReplayAppMode.Apply || preview?.Alongside == null)) return;
                var start = appStart;
                var recheck = resultCheck;
                var canvas = mode == ReplayAppMode.CheckScale ? canvasCheck : null;
                var lookup = avoid != null || mode == ReplayAppMode.Apply && preview?.Position != null ? recentLookup : null;
                ClearAppPreview();
                if (!RefreshSelection(mode)) { RefreshApps(); return; }
                ReplayAppLesson[] examples = null;
                ReplayAppMemory memory = null;
                ReplayTextPlan textPlan = null;
                if (mode == ReplayAppMode.TeachAnswer && preview?.Document?.CanTeachAnswer != true)
                { appStatus.Text = "Preview a linked record first."; RefreshApps(); return; }
                ReplayCalculation scale = null;
                if (mode == ReplayAppMode.CheckScale)
                {
                    if (!PaintSelected || canvas?.Fits(SelectedApp) != true)
                    { appStatus.Text = "Canvas check expired. Inspect Paint."; RefreshApps(); return; }
                    skill = null;
                }
                else if (mode is ReplayAppMode.ReadScale or ReplayAppMode.PreviewScale ||
                    mode == ReplayAppMode.Apply && preview?.Paint != null)
                {
                    if (!PaintSelected) return;
                    skill = null;
                    if (mode != ReplayAppMode.ReadScale)
                    {
                        scale = mode == ReplayAppMode.Apply ? preview.Paint.Basis : calculation;
                        if (scale == null || mode == ReplayAppMode.PreviewScale && sizeSource == null && scale.ScalePercent == 0) return;
                        try
                        {
                            if (!scale.Same(new ReplayCalculationStore(desk.choiceFolder).Load()) ||
                                mode == ReplayAppMode.Apply && !preview.Fits(null, SelectedApp))
                            { appStatus.Text = "Operation changed or expired. Refresh and preview it again."; RefreshApps(); return; }
                        }
                        catch (Exception) { appStatus.Text = "Could not read the saved operation."; RefreshApps(); return; }
                    }
                }
                else if (text != null || (mode is ReplayAppMode.Apply or ReplayAppMode.TeachAnswer) && preview?.Document != null)
                {
                    try
                    {
                        memory = appStore.Load();
                        if (text?.Calculation != null && !text.Calculation.Same(new ReplayCalculationStore(desk.choiceFolder).Load()))
                        { appStatus.Text = "The calculation changed. Choose it again in Tasks."; RefreshApps(); return; }
                        if (repeat != null)
                        {
                            textPlan = repeat.Plan;
                            bool correcting = mode == ReplayAppMode.Teach && repeat.Correctable != null;
                            if ((!correcting && mode != ReplayAppMode.Preview) || !repeat.CanRead(SelectedApp) ||
                                !textPlan.Current(memory) || !textPlan.ChoiceCurrent(desk.choiceFolder))
                            { appStatus.Text = "The search or its lessons changed. Request it again."; RefreshApps(); return; }
                        }
                        else if (text != null)
                        {
                            textPlan = text.Compose(memory);
                            if (textPlan == null)
                            { appStatus.Text = "Your search lessons disagree. Review Match case and Whole word before searching."; RefreshApps(); return; }
                            if (text.UsesChoice)
                            {
                                var choice = matchStore.Load();
                                if ((text.Trace || text.TeachLink || text.FileCode || text.Status) && !choice.Same(matchChoice))
                                { appStatus.Text = "The key or match choice changed. Preview the task again."; RefreshApps(); return; }
                                textPlan = textPlan.WithChoice(choice);
                            }
                        }
                        else if (!preview.Fits(skill, SelectedApp) || !preview.Current(memory) ||
                            showBeside && (!preview.CanPlace(PositionLesson, SelectedApp) || !preview.Alongside.Current(memory)) ||
                            !preview.Document.Plan.ChoiceCurrent(desk.choiceFolder))
                        { appStatus.Text = "The search preview or its lessons changed. Request it again."; RefreshApps(); return; }
                    }
                    catch (Exception) { appStatus.Text = "Could not read the search lessons."; RefreshApps(); return; }
                    skill = null;
                    recheck = null;
                    start = null;
                }
                else if (mode is ReplayAppMode.Preview or ReplayAppMode.Apply or ReplayAppMode.Suggest or ReplayAppMode.Extend)
                {
                    if (skill == null) return;
                    try
                    {
                        bool suggest = mode == ReplayAppMode.Suggest;
                        memory = (!suggest && skill.IsNavigation ? navigationStore : appStore).Load();
                        if (suggest) examples = appSkills.Items.Cast<ReplayAppLesson>().Where(e => !e.IsNavigation).ToArray();
                        if ((mode == ReplayAppMode.Apply && (preview?.Fits(skill, SelectedApp) != true || !preview.Current(memory))) ||
                            (mode == ReplayAppMode.Extend && start?.Fits(skill, SelectedApp) != true) ||
                            (!suggest && !memory.Contains(skill)) || (examples != null && (memory.Entries.Length != examples.Length ||
                            examples.Any(e => !memory.Contains(e)))))
                        { appStatus.Text = "Preview expired or lesson changed. Refresh and preview again."; RefreshApps(); return; }
                    }
                    catch (Exception) { appStatus.Text = "Could not read the lesson. Refresh and preview again."; RefreshApps(); return; }
                }
                desk.appRun = new ReplayAppRun(mode, SelectedApp, skill, preview, desk.choiceFolder, examples, memory,
                    mode == ReplayAppMode.Preview && skill?.CanSuggest == true && skill.Revision == suggestedRevision, start, recheck,
                    textPlan, repeat, avoid, showBeside, scale, inputWindow, sizeSource, canvas);
                ResumeLookup(lookup);
                desk.Begin(AppTransfer, SelectedApp);
                if (!desk.Busy) desk.ReleaseApp();
                RefreshApps();
            }

            // A placement has its own one-shot approval. Never renew a lookup
            // or carry over its permission to highlight text.
            void ResumeLookup(ReplayAppSurface.RepeatSearch lookup)
            {
                if (lookup?.Fits(SelectedApp) != true) return;
                recentLookup = lookup;
                appExpiry.Start();
            }

            internal string CompleteApp(ReplayAppRun run)
            {
                if (run.Resizing)
                {
                    if (run.VerifiedSizeSource is { } route)
                    {
                        lastSize = route;
                        sizePaint = run.Source;
                    }
                    OfferAppPreview(run.Preview);
                    if (run.Mode == ReplayAppMode.CheckScale)
                    {
                        OfferResultCheck(run);
                        return run.Status;
                    }
                    if (run.NextSearch?.SizeCanvas != null)
                    {
                        SelectBoundWindow(run.NextSearch.Destination.Window);
                        ResumeLookup(run.NextSearch);
                    }
                    else if (run.VerifiedSizeSource != null || lastSize != null && run.RetrySize == lastSize)
                    {
                        // Keep the last verified binding handy after an
                        // invalid next selection. A new task cannot set it.
                        continueSize.Content = lastSize.ByFile ? "Preview next file" : "Preview next size";
                        continueSize.ToolTip = SizeHint + (run.Preview?.Calculation != null ?
                            " This skips saving the current scale." : "");
                        continueSize.Visibility = Visibility.Visible;
                    }
                    return run.Status;
                }
                if (run.Verified && run.NextSearch?.History != null && run.NextSearch.Destination != null)
                    lastPair = new GuidePair(run.NextSearch);
                if (run.Verified && run.DocumentPlan?.History != null && run.DocumentPlan.Request.Trace &&
                    run.DocumentPlan.Choice?.CanGuide == true)
                {
                    lastGuide = run.DocumentPlan.Choice;
                    layoutLesson = lastGuide;
                    guideWindows = new[] { run.DocumentPlan.Request.Through, run.DocumentPlan.History, run.Source };
                    guideRoles = ReplayTarget.GuideRoles(guideWindows);
                }
                if (run.PlacingResult)
                {
                    if (!run.Verified) return run.Status;
                    UsePosition(PositionLesson);
                    OfferAppPreview(run.UndoMove(SelectedSkill));
                    ResumeLookup(run.NextSearch);
                    return $"Verified · {run.NextSearch.Summary}. Selection visible. No overlap. Undo move for one minute.";
                }
                if (run.ReadingDocument)
                {
                    if (run.Learned && run.Mode == ReplayAppMode.TeachAnswer)
                    {
                        try
                        {
                            if (!run.DocumentPlan.Current(appStore.Load())) return "Search options changed. No answer saved.";
                            matchChoice = matchStore.ChangeAnswer(run.DocumentPlan.Choice, run.TaughtAnswer);
                        }
                        catch (Exception) { LoadMatch(); return "The lesson changed or could not be saved. Preview again."; }
                        recentLookup = run.RecheckLesson(matchChoice);
                        if (recentLookup != null) appExpiry.Start();
                        return $"Learned · {matchChoice.Answer} record → other cell. No answer text saved. " +
                            (recentLookup == null ? "Try a new Trace request." : recentLookup.SavedGuide != null ?
                                "Continue to guide for a new preview." : "Change the source and use Check again.");
                    }
                    if (run.Learned && (run.DocumentPlan.Teaching || run.CorrectingMatch))
                    {
                        try
                        {
                            if (!run.DocumentPlan.Current(appStore.Load())) return "Search options changed. No preference saved.";
                            if (run.DocumentPlan.Request.TeachLink)
                                matchChoice = matchStore.LearnLink(run.DocumentPlan, run.TaughtField, run.TaughtRules);
                            else if (run.DocumentPlan.TeachingField)
                            {
                                matchChoice = matchStore.ChangeField(run.DocumentPlan.Choice, run.TaughtField);
                                return $"Learned · {matchChoice.Field} key. Try Trace calculator result or Trace “paid”. No value saved.";
                            }
                            else
                            {
                                if (run.CorrectingMatch && !run.DocumentPlan.ChoiceCurrent(desk.choiceFolder))
                                    return "The lesson changed. No correction saved.";
                                matchChoice = run.TaughtCode ? matchStore.ChangeCode(run.DocumentPlan.Choice, run.Desired) :
                                    matchStore.Change(run.DocumentPlan.Choice, run.Desired);
                                if (run.CorrectingMatch)
                                {
                                    ResumeLookup(run.RecheckLesson(matchChoice));
                                    if (recentLookup?.SizeCanvas != null)
                                        return $"Learned · {matchChoice.CodeDescription}. Choose Preview size to check the canvas.";
                                    return $"Learned · {(run.TaughtCode ? matchChoice.CodeDescription : matchChoice.Description)}. Use Check again for a new preview.";
                                }
                                return $"Learned · {matchChoice.Description}. Try Show “RETRY” in Tasks. No text saved.";
                            }
                        }
                        catch (Exception) { LoadMatch(); return "Could not save this match preference. Try again."; }
                        string learned = $"Learned · {matchChoice.Field} · {ReplayLink.Describe(matchChoice.Rules)}. ";
                        try { recentLookup = run.FollowLink(matchChoice); }
                        catch (ArgumentException) { return learned + "Choose the windows again in Tasks."; }
                        if (recentLookup != null) appExpiry.Start();
                        return learned + (recentLookup != null ? "Use Follow link to find the current record." : "Try Trace “paid” in Tasks.");
                    }
                    OfferAppPreview(run.Preview);
                    recentLookup = run.NextSearch;
                    if (recentLookup != null) appExpiry.Start();
                    return run.Status;
                }
                if (run.KeepClear != null)
                {
                    // This adapted location need not equal the original lesson.
                    // Verify the move but do not count it as an exact replay.
                    var lookup = recentLookup;
                    OfferAppPreview(run.Verified ? run.UndoMove(SelectedSkill) : run.Preview);
                    ResumeLookup(lookup);
                    return run.Verified ? "Position verified. No overlap. Undo is available for one minute." : run.Status;
                }
                if (!run.Learned && !run.Verified)
                {
                    if (run.Mode == ReplayAppMode.Suggest && run.Preview != null)
                    {
                        appSkills.SelectedItem = run.Lesson;
                        // Reopening a preview is not an independent choice.
                        suggestedRevision = run.Lesson.Revision;
                    }
                    OfferAppPreview(run.Preview, run.UnchangedStart);
                    return run.Preview?.Plan == null ? run.Status : $"{run.Status}  ·  {run.Preview.Source.Label}";
                }
                if (run.Restoring) return "Restored the original position. Window size verified.";
                if (run.RemainingOnly && run.FollowUp == null)
                    return $"Verified · {run.VerifiedGoal}. Step 2 verified. Step 1 stayed set. History unchanged.";
                if (run.OnlyOpened) return $"Already set · {run.VerifiedGoal}. Opened Settings only. No option change counted.";
                try
                {
                    var memory = (run.Navigation ? navigationStore : appStore).Load();
                    if (run.Mode == ReplayAppMode.Extend && !run.PreviousStepCurrent(run.Navigation ? appStore.Load() : memory))
                        return "Step 1 changed. No pair saved.";
                    var previous = memory.Entries;
                    ReplayAppLesson saved;
                    if (run.Mode == ReplayAppMode.Position)
                        saved = memory.TeachPosition(run.Position.Horizontal, run.Position.Vertical);
                    else if (run.Learned && run.FirstExample is ReplayAppPart first)
                        saved = memory.TeachPair(first.Action, first.State.Value, run.Action, run.Desired, run.Profile);
                    else if (run.Learned) saved = memory.Teach(run.Action, run.Desired, run.Profile);
                    else
                    {
                        saved = run.Lesson;
                        if (!run.RemainingOnly) memory.Confirm(saved, run.Profile, run.Suggested);
                        if (run.FollowUp != null) memory.Confirm(run.FollowUp, suggested: true);
                    }
                    SaveSkills(memory, run.Navigation, saved);
                    OfferAppPreview(run.UndoMove(SelectedSkill), run.Extension(SelectedSkill));
                    if (appPreview != null) return "Position verified. Size unchanged. Undo is available for one minute.";
                    if (!run.Learned) return $"Verified · {run.VerifiedGoal}. " +
                        (saved.Steps != null || run.Composed || run.FollowUp != null ? run.PairResult : appStart != null ?
                            "Add a step here or use this action in another window." : "The new state held in the selected window.");
                    var prior = previous.FirstOrDefault(saved.SameIntent);
                    string detail = prior == null ? "" : saved.SameGoal(prior) ?
                        $" {ReplayTake.Count(saved.Demonstrations, "example")}." :
                        $" Replaced {prior.Description}. Its history was reset.";
                    return $"Learned · {saved.Description}.{detail} " +
                        (appStart != null ? "Add a step or preview in another window." : "Pick another window to preview.");
                }
                catch (Exception)
                {
                    return run.Learned ? "Observed the change but could not save the lesson." :
                        "Verified the change but could not save the count.";
                }
            }
        }
    }
}
