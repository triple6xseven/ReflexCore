using ReflexCore.Vision;
using System;
using System.Linq;
using System.Threading;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Threading;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    sealed partial class ReplayDesk
    {
        const int AppTransfer = 9;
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
            Say($"Switch to {target.Name} within 10 seconds. Wait for the next notice.");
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
            readonly TextBlock windowHint = Detail("Select an app window…", 13);
            Button teachApp, teachPair, rememberPosition, previewApp, suggestApp, applyApp, forgetApp, refreshApp, stopApp;
            ReplayAppStore appStore;
            ReplayAppPreview appPreview;
            long suggestedRevision;
            readonly DispatcherTimer appExpiry = new() { Interval = TimeSpan.FromMinutes(1) };
            bool appReady, changingApp;
            internal bool InApps => appPane.Visibility == Visibility.Visible;
            VisionWindowSource SelectedApp => appWindow.SelectedItem as VisionWindowSource;
            ReplayAppLesson SelectedSkill => appSkills.SelectedItem as ReplayAppLesson;

            FrameworkElement AppPane()
            {
                appPane.Children.Add(Heading("Use a skill in another app", 18));
                Space(appPane, Detail("Choose a window to teach a skill or use one you’ve already shown."), 4);
                appExpiry.Tick += (_, _) =>
                {
                    ClearAppPreview();
                    appStatus.Text = "Preview expired. Check the window again.";
                    RefreshApps();
                };
                appWindow.Margin = appSkills.Margin = new Thickness(0, 0, 8, 0);
                appWindow.SelectionChanged += (_, _) => NewAppSelection();
                appSkills.SelectionChanged += (_, _) => NewAppSelection();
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
                teachPair.ToolTip = "First change a search option. Wait for step 2, then use a different option, a tab or the wheel.";
                stopApp = desk.Button("Stop", desk.Stop);
                Space(appPane, Row(Heading("Show Replay", 15), teachApp, teachPair, stopApp), 14);
                Space(appPane, Detail("Wait for Ready. Click a search option, switch tabs or scroll to an edge. For two steps, start with a search option and wait for the next prompt."), 6);
                rememberPosition = desk.Button("Remember position", () => RunApp(ReplayAppMode.Position));
                Space(appPane, Row(Detail("Arrange the window first. Other windows keep their own size and monitor."), rememberPosition), 8);

                var card = new StackPanel { Margin = new Thickness(14) };
                card.Children.Add(Heading("Learned actions", 15));
                forgetApp = desk.Button("Forget action", ForgetApp);
                Space(card, Row(appSkills, forgetApp), 8);
                Space(card, appCounts, 5);
                previewApp = desk.Button("Preview in app", () => RunApp(ReplayAppMode.Preview));
                suggestApp = desk.Button("Suggest", () => RunApp(ReplayAppMode.Suggest));
                suggestApp.ToolTip = "Use recent choices with similar controls, then verified manual choices and examples. A suggestion never starts an action.";
                applyApp = desk.Button("Apply once", () => RunApp(ReplayAppMode.Apply), true);
                Space(card, Row(Detail("Review before applying."), suggestApp, previewApp, applyApp), 10);
                Space(appPane, desk.studio.LivingCard(card), 14);
                AutomationProperties.SetLiveSetting(appStatus, AutomationLiveSetting.Polite);
                appStatus.MinHeight = 38;
                Space(appPane, appStatus, 12);
                Space(appPane, Detail("Esc stops the run. Moving the mouse stops Apply. Supported English and Russian controls include Preview, Settings, History, Match case, Whole word, Wrap search and Regex.", 12), 6);
                Space(appPane, Detail("Replay saves goals, counts and recent choices by control state, encrypted for this Windows user. No search terms or window names. Forget action clears its history.", 12), 6);
                return appPane;
            }

            internal void ShowAppStatus(string text) => appStatus.Text = text;
            void ClearAppPreview()
            {
                appExpiry.Stop();
                appPreview = null;
            }

            void OfferAppPreview(ReplayAppPreview preview)
            {
                ClearAppPreview();
                appPreview = preview;
                if (preview != null) appExpiry.Start();
            }

            void NewAppSelection()
            {
                if (changingApp || desk.Busy) return;
                ClearAppPreview();
                appStatus.Text = SelectedApp == null ? "Choose an app window." :
                    SelectedSkill == null ? "Ready to teach an action." : "Suggest checks which lessons fit this window. Preview checks the selected action.";
                suggestedRevision = 0;
                RefreshApps();
            }

            internal void OpenApps()
            {
                if (!desk.CanSwitch) return;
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
                    var open = ObservationWindows.Choices();
                    appWindow.ItemsSource = open;
                    appWindow.SelectedItem = open.FirstOrDefault(w => w.SameWindow(previous));
                    appStore = new ReplayAppStore(desk.choiceFolder);
                    SetSkills(appStore.Load(), SelectedSkill);
                    appReady = true;
                    appStatus.Text = open.Count == 0 ? "Open an app and refresh the list." :
                        "Choose a window. Only Teach, Apply and Undo switch to it.";
                }
                catch (Exception) { appStatus.Text = "Could not load the app list or local lessons. Nothing changed."; }
                finally { changingApp = false; RefreshMode(); }
            }

            void SetSkills(ReplayAppMemory memory, ReplayAppLesson prefer)
            {
                var entries = memory.Lessons;
                var selected = entries.FirstOrDefault(e => e.SameIntent(prefer)) ?? entries.FirstOrDefault();
                appSkills.ItemsSource = entries;
                appSkills.SelectedItem = selected;
            }

            void RefreshApps()
            {
                bool idle = desk.CanSwitch && !desk.blocked;
                bool selected = idle && appReady && SelectedApp != null;
                appWindow.IsEnabled = idle && appReady;
                windowHint.Visibility = SelectedApp == null ? Visibility.Visible : Visibility.Collapsed;
                refreshApp.IsEnabled = idle;
                teachApp.IsEnabled = teachPair.IsEnabled = rememberPosition.IsEnabled = selected;
                stopApp.IsEnabled = desk.UsingApp;
                var skill = SelectedSkill;
                appSkills.IsEnabled = forgetApp.IsEnabled = idle && appReady && skill != null;
                previewApp.IsEnabled = selected && skill != null;
                suggestApp.IsEnabled = selected && appSkills.Items.Cast<ReplayAppLesson>().Any(e => e.Action != ReplayAppAction.Position);
                applyApp.IsEnabled = selected && skill != null && appPreview?.Fits(skill, SelectedApp) == true;
                applyApp.SetResourceReference(StyleProperty, applyApp.IsEnabled ? "LivingPrimary" : "LivingButton");
                applyApp.Content = appPreview?.Restore == null ? "Apply once" : "Undo move";
                appCounts.Text = skill == null ? "No lessons yet. Teach one action to start." :
                    $"{ReplayTake.Count(skill.Demonstrations, "example")}  ·  {ReplayTake.Count(skill.Verified, "verified change")}" +
                    (skill.SuggestedVerifications == 0 ? "" : $"  ·  {skill.SuggestedVerifications} from suggestions");
            }

            void ForgetApp()
            {
                if (!desk.CanSwitch || !appReady || SelectedSkill == null) return;
                ClearAppPreview();
                try
                {
                    var memory = appStore.Load();
                    memory.Forget(SelectedSkill);
                    appStore.Save(memory);
                    SetSkills(memory, null);
                    appStatus.Text = "Forgot the action on this PC.";
                }
                catch (Exception) { appStatus.Text = "Could not forget the action. Refresh to reload your lessons."; }
                RefreshApps();
            }

            void RunApp(ReplayAppMode mode)
            {
                if (!desk.CanSwitch || !InApps || !appReady || SelectedApp == null) return;
                var skill = SelectedSkill;
                var preview = appPreview;
                ClearAppPreview();
                ReplayAppLesson[] examples = null;
                ReplayAppMemory memory = null;
                if (mode is ReplayAppMode.Preview or ReplayAppMode.Apply or ReplayAppMode.Suggest)
                {
                    if (skill == null) return;
                    try
                    {
                        memory = appStore.Load();
                        if (mode == ReplayAppMode.Suggest) examples = appSkills.Items.Cast<ReplayAppLesson>().ToArray();
                        if ((mode == ReplayAppMode.Apply && preview?.Fits(skill, SelectedApp) != true) ||
                            !memory.Contains(skill) || (examples != null && (memory.Entries.Length != examples.Length ||
                            examples.Any(e => !memory.Contains(e)))))
                        { appStatus.Text = "Preview expired or lesson changed. Refresh and preview again."; RefreshApps(); return; }
                    }
                    catch (Exception) { appStatus.Text = "Could not read the lesson. Refresh and preview again."; RefreshApps(); return; }
                }
                desk.appRun = new ReplayAppRun(mode, SelectedApp, skill, preview, desk.choiceFolder, examples, memory,
                    mode == ReplayAppMode.Preview && skill?.Revision == suggestedRevision);
                desk.Begin(AppTransfer, SelectedApp);
                if (!desk.Busy) desk.ReleaseApp();
                RefreshApps();
            }

            internal string CompleteApp(ReplayAppRun run)
            {
                if (!run.Learned && !run.Verified)
                {
                    if (run.Mode == ReplayAppMode.Suggest && run.Preview != null)
                    {
                        appSkills.SelectedItem = run.Lesson;
                        // Reopening a preview is not an independent choice.
                        suggestedRevision = run.Lesson.Revision;
                    }
                    OfferAppPreview(run.Preview);
                    return run.Status;
                }
                if (run.Restoring) return "Restored the original position. Window size verified.";
                try
                {
                    var memory = appStore.Load();
                    ReplayAppLesson saved;
                    if (run.Mode == ReplayAppMode.Position)
                        saved = memory.TeachPosition(run.Position.Horizontal, run.Position.Vertical);
                    else if (run.Learned && run.FirstExample is ReplayAppPart first)
                        saved = memory.TeachPair(first.Action, first.State.Value, run.Action, run.Desired, run.Profile);
                    else if (run.Learned) saved = memory.Teach(run.Action, run.Desired, run.Profile);
                    else { saved = run.Lesson; memory.Confirm(saved, run.Profile, run.Suggested); }
                    appStore.Save(memory);
                    SetSkills(memory, saved);
                    OfferAppPreview(run.UndoMove(SelectedSkill));
                    if (appPreview != null) return "Position verified. Size unchanged. Undo is available for one minute.";
                    return run.Learned ? $"Learned · {saved.Description}. Pick another window to preview." :
                        saved.Steps != null ? $"Verified · {saved.Description}. {run.PairResult}" :
                        $"Verified · {saved.Description}. The new state held in the selected window.";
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
