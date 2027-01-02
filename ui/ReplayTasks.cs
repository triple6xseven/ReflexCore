using System;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Data;
using System.Windows.Input;
using System.Windows.Media;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    sealed partial class ReplayDesk
    {
        TaskPanel taskPanel;
        CancellationTokenSource taskJob;
        bool DoingTask => taskJob != null;
        bool CanSwitch => !Busy && !DoingTask && !choosingOutput && fileJob == null && !disposed;

        enum AppPrompt { None, Open, Suggest, Document, SizeFromText, SizeByFile, NextSize }
        static AppPrompt AppRequest(string text) => text?.Trim().ToLowerInvariant() switch
        {
            "app skills" or "навыки программ" or "навыки приложений" => AppPrompt.Open,
            "size from text" or "resize from text" or "resize paint from selection" or
                "размер из текста" or "подгони размер в paint" => AppPrompt.SizeFromText,
            "size by file" or "resize by file code" or "размер по файлу" or "размер по коду файла" => AppPrompt.SizeByFile,
            "next size" or "следующий размер" => AppPrompt.NextSize,
            "suggest an app skill" or "do what i showed you" or "подбери навык" or
                "сделай как я показывал" or "сделай как я показывала" => AppPrompt.Suggest,
            _ => ReplayTextRequest.Parse(text) != null ? AppPrompt.Document : AppPrompt.None
        };

        internal bool CanPreview(string text) => AppRequest(text) != AppPrompt.None || ReplayTaskFile.HasHeading(text?.TrimStart()) ||
            ReplayRequest.Parse(text, taskPanel?.Previous) != null;

        internal void ReviewTask(ReplayRequest task, string path = null)
        {
            if (!CanSwitch) { studio.ShowLimitNotice("Finish the current Replay action first."); return; }
            Show();
            taskPanel?.Import(task, path);
        }

        internal bool OpenRequest(string text)
        {
            var prompt = AppRequest(text);
            if (prompt != AppPrompt.None)
            {
                if (!CanSwitch) { studio.ShowLimitNotice("Finish the current Replay action first."); return true; }
                Show();
                if (prompt is AppPrompt.SizeFromText or AppPrompt.SizeByFile or AppPrompt.NextSize)
                    taskPanel?.OpenSizeRequest(prompt == AppPrompt.NextSize, prompt == AppPrompt.SizeByFile);
                else taskPanel?.OpenAppList(prompt != AppPrompt.Open,
                    prompt == AppPrompt.Document ? ReplayTextRequest.Parse(text) : null);
                return true;
            }
            if (ReplayTaskFile.HasHeading(text))
            {
                try { ReviewTask(ReplayTaskFile.Decode(text)); }
                catch (InvalidDataException) { studio.ShowLimitNotice("Check the saved Replay task. No action was started."); }
                return true;
            }
            var request = ReplayRequest.Parse(text, taskPanel?.Previous);
            if (request == null) return false;
            if (!CanSwitch) { studio.ShowLimitNotice("Finish the current Replay action first."); return true; }
            Show();
            taskPanel?.Open(text, request);
            return true;
        }

        // All views share the same Replay lifetime, Stop action and theme.
        // Each preview is bound to the exact text, options and selected folders.
        sealed partial class TaskPanel
        {
            readonly ReplayDesk desk;
            readonly StackPanel recordPane, work = new(), inputs = new(), fields = new();
            readonly TextBox ask = Input("Task"), from = Input("Source folder"), to = Input("Destination folder");
            readonly Button files, recording, preview, apply, stop, again, storage, show, review, collect, toggleSelection;
            readonly WrapPanel suggestions = new();
            readonly TextBlock linkHint = Detail("");
            readonly DockPanel linkSources;
            readonly CheckBox throughGuide = new()
            {
                Content = "Go straight to the guide",
                ToolTip = "Choose the input, journal, history and guide. Preview just the explanation. Applies to lookups and calculations in this panel.",
                Visibility = Visibility.Collapsed
            };
            ReplayMatchChoice lastGuide;
            readonly Button saveTask;
            readonly TextBlock status = Heading("What should I find?", 17), detail = Detail("");
            readonly ListBox results = new() { MaxHeight = 178, Background = Brushes.Transparent, BorderThickness = new Thickness(0) };
            readonly CheckBox restrict = new() { Content = "Only copy reports that pass my approved rule" };
            readonly FrameworkElement source, target;
            ReplayFilePlan plan, lastSearch;
            ReplayRequest request;
            string draft;
            bool switching, cleanup;
            double recorderHeight;
            internal ReplayRequest Previous { get; private set; }
            ReplayFileLesson previousCheck;

            void ClearRepeat()
            {
                Previous = null;
                previousCheck = null;
                again.Visibility = Visibility.Collapsed;
            }

            // Editing a follow-up command must keep its source snapshot. A
            // different source or a fresh Find revokes it before the scan,
            // even if that scan stops, fails or returns no usable results.
            void ClearSearch()
            {
                lastSearch = null;
                ClearRepeat();
            }

            void Remember(ReplayRequest task, ReplayFileLesson check)
            {
                Previous = task;
                previousCheck = check;
                again.Content = task.Intent == ReplayIntent.Measure ? "Measure again" :
                    check != null ? $"Repeat {Title(task)} · checked" : $"Repeat {Title(task)}";
                again.ToolTip = check == null ?
                    "Preview fresh files. Try “same for .pdf” or “now from Downloads”." :
                    "Check fresh files against the same reference. Try “same for .tsv” or “now from Downloads”.";
                again.Visibility = Visibility.Visible;
            }

            static TextBox Input(string caption)
            {
                var value = new TextBox { MinHeight = 36, MaxLength = 720, VerticalContentAlignment = VerticalAlignment.Center };
                AutomationProperties.SetName(value, caption);
                value.SetResourceReference(StyleProperty, "LivingInput");
                return value;
            }

            internal TaskPanel(ReplayDesk owner, StackPanel shell, StackPanel recorder)
            {
                desk = owner;
                recordPane = recorder;
                files = desk.Button("Tasks", () => Switch(true));
                recording = desk.Button("Record & check", () => Switch(false));
                apps = desk.Button("Apps", OpenApps);
                shell.Children.Add(Row(Heading("ReflexReplay", 22), files, apps, recording));
                Space(shell, AppPane(), 12);
                work.Visibility = Visibility.Collapsed;
                Space(shell, work, 12);
                inputs.Children.Add(Detail("Describe a task or choose an example. Press Enter to preview."));
                preview = desk.Button("Preview", Preview, true);
                ask.MaxLength = 4096;
                ask.AcceptsReturn = true;
                ask.MaxLines = 3;
                ask.VerticalScrollBarVisibility = ScrollBarVisibility.Auto;
                Space(inputs, Row(ask, preview), 8);
                ask.ToolTip = "Size from text   ·   Размер из текста   ·   Suggest an app skill   ·   Подбери навык   ·   Show last “RETRY”   ·   Посчитай «ошибка»   ·   Find calculator result   ·   Найди выделенное   ·   Find file code   ·   Статус файла   ·   Покажу связь с калькулятором   ·   Свяжи номер из Проводника   ·   Copy .ipa from Downloads to Desktop";
                ask.PreviewKeyDown += (_, e) => { if (e.Key == Key.Enter) { e.Handled = true; Preview(); } };
                ask.TextChanged += (_, _) =>
                {
                    if (switching) return;
                    draft = null;
                    reports = null;
                    reuseCheck.Visibility = Visibility.Collapsed;
                    chooseReports.Visibility = Visibility.Collapsed;
                    suggestions.Visibility = Visibility.Visible;
                    fields.Visibility = Visibility.Collapsed;
                    Invalidate();
                };
                var examples = new WrapPanel();
                examples.Children.Add(suggestions);
                void Suggest(string label, string text) => suggestions.Children.Add(desk.Button(label, () =>
                { ask.Text = text; Preview(); }));
                Suggest("Find .ipa", "Find .ipa in Downloads");
                Suggest("Copy reports", "Copy .csv from Downloads to Desktop");
                Suggest("Cat photos", "Find photos of cats");
                Suggest("Temp size", "Measure Temp");
                var fileStatus = desk.Button("File status", () => { ask.Text = "Find file status"; Preview(); });
                fileStatus.ToolTip = "Use one selected Explorer name. To consult a guide, try Explain file status or Объясни выделенный код in Tasks.";
                suggestions.Children.Add(fileStatus);
                var byFile = desk.Button("Size by file", () => { ask.Text = "Size by file"; Preview(); });
                byFile.ToolTip = "Размер по файлу · Look up a selected file code in a size list, then preview a resize of the open Paint canvas.";
                suggestions.Children.Add(byFile);
                var openTask = desk.Button("Open task…", () => OpenTaskFile(null));
                openTask.ToolTip = "Review a task saved as a .txt file. You can also drop the file on the task box.";
                examples.Children.Add(openTask);
                nextSize = desk.Button("Next size", () => OpenSizeRequest(true));
                nextSize.Visibility = Visibility.Collapsed;
                examples.Children.Add(nextSize);
                AcceptDrop(ask, OpenTaskFile, "Drop one ReflexReplay .txt task here.");
                useNearby = desk.Button("Use task folder", UseNearby);
                examples.Children.Add(useNearby);
                chooseReports = desk.Button("Teach with 3 reports…", ChooseReports);
                chooseReports.Visibility = Visibility.Collapsed;
                AcceptFiles(chooseReports, CheckReports, "Drop CSV or TSV examples here.");
                examples.Children.Add(chooseReports);
                examples.Children.Add(reuseCheck = desk.Button("Reuse check…", () => ReuseCheck(null)));
                reuseCheck.Visibility = Visibility.Collapsed;
                AcceptFiles(reuseCheck, ReuseCheck, "Drop one correct CSV or TSV reference.");
                again = desk.Button("Repeat", () => Open(Title(Previous), Previous));
                again.Visibility = Visibility.Collapsed;
                examples.Children.Add(again);
                Space(inputs, examples, 8);
                // Use the same requests as Overview without replacing a typed draft.
                throughGuide.SetResourceReference(ForegroundProperty, "Text");
                throughGuide.Click += (_, _) => lastGuide = throughGuide.IsChecked == true ? matchChoice : null;
                Space(inputs, throughGuide, 8);
                Button Link(string label, ReplayTextRequest.Input origin) => desk.Button(label, () =>
                    OpenLookup(ReplayTextRequest.LiveLink(origin, matchChoice.Field == ReplayField.None)));
                linkSources = Row(linkHint,
                    Link("File Explorer", ReplayTextRequest.Input.ExplorerNumber),
                    Link("Calculator", ReplayTextRequest.Input.Calculator),
                    Link("Selected text", ReplayTextRequest.Input.Selection));
                linkSources.Visibility = Visibility.Collapsed;
                Space(inputs, linkSources, 6);
                Space(inputs, calculationSources = CalculationRow(), 6);
                AddChoiceControls(inputs);
                fields.Visibility = Visibility.Collapsed;
                source = Folder("source folder", from);
                fields.Children.Add(source);
                target = Folder("destination folder", to);
                Space(fields, target, 6);
                restrict.SetResourceReference(ForegroundProperty, "Text");
                restrict.Click += (_, _) => Preview();
                Space(fields, restrict, 8);
                Space(inputs, fields, 8);
                work.Children.Add(inputs);

                var card = new StackPanel { Margin = new Thickness(14) };
                stop = desk.Button("Stop", Stop);
                stop.Visibility = Visibility.Collapsed;
                status.TextWrapping = TextWrapping.Wrap;
                status.SetResourceReference(ForegroundProperty, "Text");
                AutomationProperties.SetLiveSetting(status, AutomationLiveSetting.Polite);
                toggleSelection = desk.Button("Clear selection", () =>
                {
                    if (cleanup || desk.DoingTask || plan == null) return;
                    bool select = !plan.Files.Any(f => f.Available && f.Selected);
                    foreach (var f in plan.Files) f.Selected = f.Available && select;
                    results.Items.Refresh();
                    HideChoice();
                    UpdateSelection();
                });
                card.Children.Add(Row(status, toggleSelection, stop));
                Space(card, detail, 5);
                Space(card, choiceRow, 5);
                Space(card, compareCopies, 5);
                Space(card, gallery, 5);
                results.SetResourceReference(ForegroundProperty, "Text");
                ScrollViewer.SetHorizontalScrollBarVisibility(results, ScrollBarVisibility.Disabled);
                AutomationProperties.SetName(results, "Matching files");
                results.SelectionChanged += (_, _) => show.IsEnabled = results.SelectedItem != null;
                results.MouseDoubleClick += (_, _) => { if (results.SelectionMode == SelectionMode.Single) Reveal(); };
                Space(card, results, 8);
                var actions = new WrapPanel();
                apply = desk.Button("Copy", Confirm, true);
                show = desk.Button("Show in folder", Reveal);
                collect = desk.Button("Copy to…", () =>
                {
                    if (Previous?.Intent != ReplayIntent.Find || lastSearch != plan) return;
                    string folder = ChooseFolder("Copy search results to", true);
                    if (folder == null) return;
                    string text = "Copy them to \"" + folder + "\"";
                    var copy = ReplayRequest.Parse(text, Previous);
                    if (copy != null) Open(text, copy);
                });
                review = desk.Button("Review old files", () =>
                {
                    if (desk.DoingTask || plan == null || plan.Stale.Count == 0) return;
                    cleanup = true;
                    review.Visibility = storage.Visibility = Visibility.Collapsed;
                    Render(false);
                });
                storage = desk.Button("Windows Storage", () =>
                {
                    try { using var app = Process.Start(new ProcessStartInfo("ms-settings:storagesense") { UseShellExecute = true }); }
                    catch (Exception) { detail.Text = "Open Settings → System → Storage to review temporary files."; }
                });
                saveTask = desk.Button("Save task…", () => SaveTaskFile(false));
                saveSelection = desk.Button("Save selection…", () => SaveTaskFile(true));
                useReports = desk.Button("Use rule & preview", UseReports, true);
                foreach (var b in new[] { apply, useReports, review, collect, studyCopies, show, storage, saveTask, saveSelection }) actions.Children.Add(b);
                Space(card, actions, 8);
                Space(work, desk.studio.LivingCard(card), 14);
                Invalidate();
            }

            void Reveal()
            {
                var path = (results.SelectedItem as ReplayFilePlan.Entry)?.DisplayPath ?? lastPhoto;
                if (desk.DoingTask || path == null) return;
                try
                {
                    string exe = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.Windows), "explorer.exe");
                    using var app = Process.Start(new ProcessStartInfo(exe, "/select,\"" + path + "\"") { UseShellExecute = false });
                }
                catch (Exception) { detail.Text = "Could not show this file. Preview again to update the list."; }
            }

            internal void RefreshMode()
            {
                if (desk.Busy && !desk.UsingApp && recordPane.Visibility != Visibility.Visible) ShowMode(false);
                files.IsEnabled = recording.IsEnabled = apps.IsEnabled = desk.CanSwitch;
                files.SetResourceReference(StyleProperty, work.Visibility == Visibility.Visible ? "LivingPrimary" : "LivingButton");
                recording.SetResourceReference(StyleProperty, recordPane.Visibility == Visibility.Visible ? "LivingPrimary" : "LivingButton");
                apps.SetResourceReference(StyleProperty, InApps ? "LivingPrimary" : "LivingButton");
                if (InApps) RefreshApps();
                if (work.Visibility == Visibility.Visible && !desk.DoingTask && plan?.ApprovedRule != null &&
                    !ReferenceEquals(plan.ApprovedRule, ActiveRule)) Invalidate();
            }

            void ShowMode(bool tasks, bool application = false)
            {
                if (tasks == (work.Visibility == Visibility.Visible) && application == InApps) return;
                var window = desk.panel;
                bool previouslyCompact = work.Visibility == Visibility.Visible || InApps;
                CancelAppRequest();
                ClearAppPreview();
                appPane.Visibility = application ? Visibility.Visible : Visibility.Collapsed;
                recordPane.Visibility = tasks || application ? Visibility.Collapsed : Visibility.Visible;
                work.Visibility = tasks ? Visibility.Visible : Visibility.Collapsed;
                if (window.WindowState != WindowState.Normal) return;
                if (tasks || application)
                {
                    if (!previouslyCompact) recorderHeight = window.Height;
                    window.MaxHeight = Math.Max(window.MinHeight, SystemParameters.WorkArea.Height - 24);
                    window.SizeToContent = SizeToContent.Height;
                }
                else
                {
                    window.SizeToContent = SizeToContent.Manual;
                    window.MaxHeight = double.PositiveInfinity;
                    if (recorderHeight > 0) window.Height = recorderHeight;
                }
            }

            void OpenLookup(ReplayTextRequest request)
            {
                if (throughGuide.IsChecked == true)
                {
                    request = request.ToGuide(matchChoice);
                    if (request == null) { desk.Say("Review the lookup and answer lessons first."); return; }
                }
                OpenAppList(true, request);
            }

            internal void Switch(bool tasks)
            {
                if (!desk.CanSwitch) return;
                desk.PausePreview();
                ShowMode(tasks);
                if (!tasks) desk.RefreshFiles();
                if (tasks)
                {
                    UpdateRule();
                    linkSources.Visibility = Visibility.Collapsed;
                    calculationSources.Visibility = Visibility.Collapsed;
                    throughGuide.Visibility = Visibility.Collapsed;
                    throughGuide.IsChecked = false;
                    if (!desk.blocked && desk.choiceFolder != null)
                    {
                        LoadMatch();
                        LoadCalculation();
                        ShowCalculation();
                        if (matchChoice != null)
                        {
                            if (matchChoice.CanGuide)
                            {
                                throughGuide.Visibility = Visibility.Visible;
                                throughGuide.IsChecked = lastGuide?.Same(matchChoice) == true;
                            }
                            linkHint.Text = matchChoice.Field == ReplayField.None ? "Teach a lookup from" :
                                matchChoice.Answer == ReplayAnswer.None ? $"Look up {matchChoice.Field} from" :
                                $"Find the {matchChoice.Field} answer from";
                            linkSources.Visibility = Visibility.Visible;
                        }
                    }
                    ask.Focus();
                }
                else if (!desk.blocked && desk.windows.ItemsSource == null) desk.RefreshWindows();
                ((ScrollViewer)desk.panel.Content).ScrollToTop();
                RefreshMode();
            }

            void UpdateRule()
            {
                bool table = draft != null && request?.Intent == ReplayIntent.Copy && request.Extension is ".csv" or ".tsv";
                bool offered = table && reports == null && desk.reference?.Mode == ReplayFileLessonMode.StableColumns;
                restrict.Visibility = offered ? Visibility.Visible : Visibility.Collapsed;
                if (!offered) restrict.IsChecked = false;
                else restrict.ToolTip = desk.reference.Description;
                chooseReports.Visibility = table && !offered ? Visibility.Visible : Visibility.Collapsed;
                reuseCheck.Visibility = table && !offered && reports == null && memory.ReportColumns != null
                    ? Visibility.Visible : Visibility.Collapsed;
                reuseCheck.ToolTip = memory.ReportColumns == null ? null :
                    "Choose one reference. Review the saved roles matching its column count and order." + memory.CheckSummary();
                chooseReports.Content = reports?.Approved != null ? "Rule active  ·  Change reference…" :
                    NeedsReference ? "Choose reference…" : "Teach with 3 reports…";
                chooseReports.ToolTip = reports?.Approved?.Description ?? (NeedsReference
                    ? "Choose or drop one correct local report to set the column names, fixed values and row count."
                    : "Choose or drop three correct CSV or TSV reports. Review which columns may change.");
            }

            void Invalidate()
            {
                HideChoice();
                saveSelection.Visibility = Visibility.Collapsed;
                nearby = null;
                useNearby.ToolTip = null;
                useNearby.Visibility = Visibility.Collapsed;
                plan = null;
                cleanup = false;
                lastPhoto = null;
                useReports.Visibility = saveTask.Visibility = toggleSelection.Visibility = collect.Visibility = Visibility.Collapsed;
                ClearGallery();
                apply.IsEnabled = true;
                results.ItemsSource = null;
                results.Visibility = apply.Visibility = review.Visibility = storage.Visibility = show.Visibility = Visibility.Collapsed;
                status.Text = "Ready to preview";
                detail.Text = "Try “Copy .ipa from Downloads to Desktop” or “Найди .pdf в документах”.";
            }

            internal void Open(string text, ReplayRequest next, bool imported = false)
            {
                Switch(true);
                Invalidate();
                switching = true;
                try
                {
                    ask.Text = draft = text;
                    suggestions.Visibility = Visibility.Collapsed;
                    request = next;
                    // Only a continuation of this session can reuse its approved
                    // reference. Opening even an identical recipe starts unbound.
                    reports = next.RequiredColumns == null ? null : new ReportReview
                    {
                        Approved = !imported && previousCheck?.Columns == next.RequiredColumns ? previousCheck : null
                    };
                    restrict.IsChecked = false;
                    if (!next.FromSearch) ClearSearch();
                    from.Text = next.Source;
                    source.IsEnabled = !next.FromSearch;
                    to.Text = next.Destination;
                    fields.Visibility = next.Intent == ReplayIntent.RedditDraft ? Visibility.Collapsed : Visibility.Visible;
                    source.Visibility = next.Intent == ReplayIntent.Photos ? Visibility.Collapsed : Visibility.Visible;
                    target.Visibility = next.Writes || next.Intent == ReplayIntent.Photos ? Visibility.Visible : Visibility.Collapsed;
                    UpdateRule();
                }
                finally { switching = false; }
                if (imported)
                {
                    status.Text = "Review imported task";
                    detail.Text = reports == null ? "Check folders on this PC. Preview builds a fresh list before you choose any files." :
                        "This copy requires a report check. Choose one correct CSV or TSV to set the local reference.";
                    return;
                }
                Preview();
            }

            void Preview()
            {
                if (!desk.CanSwitch) return;
                if (draft != ask.Text)
                {
                    if (AppRequest(ask.Text) != AppPrompt.None || ReplayTaskFile.HasHeading(ask.Text.Trim())) { desk.OpenRequest(ask.Text.Trim()); return; }
                    var parsed = ReplayRequest.Parse(ask.Text, Previous);
                    if (parsed == null)
                    {
                        Invalidate();
                        status.Text = "I couldn’t match this task";
                        if (Previous?.Intent != ReplayIntent.Find && ReplayRequest.RefersToResults(ask.Text))
                        {
                            status.Text = "No current search results";
                            detail.Text = "Find the files first, then ask to copy or move them.";
                        }
                        return;
                    }
                    Open(ask.Text, parsed);
                    return;
                }
                if (request?.Intent == ReplayIntent.Find) ClearSearch();
                Invalidate();
                if (request == null) return;
                if (PreviewWeb()) return;
                if (reports != null && reports.Approved == null)
                {
                    if (reports.Proposal != null) ReviewReports();
                    else NeedReports();
                    return;
                }
                if (string.IsNullOrWhiteSpace(from.Text) || request.Writes && string.IsNullOrWhiteSpace(to.Text))
                {
                    status.Text = "Choose " + (string.IsNullOrWhiteSpace(from.Text) ? "a source" : "a destination");
                    detail.Text = "Use Browse or enter a local folder, then preview again.";
                    return;
                }
                Run(false);
            }

            internal void Stop()
            {
                CancelAppRequest();
                if (InPicker) pickerCancelled = true;
                if (appPreview != null || appStart != null || recentLookup != null)
                {
                    bool extending = appStart != null;
                    ClearAppPreview();
                    appStatus.Text = extending ? "Step 1 kept. No pair added." : "Preview cleared.";
                    if (desk.panel != null) RefreshApps();
                }
                if (!desk.DoingTask) return;
                desk.taskJob.Cancel();
                status.Text = "Stopping…";
                stop.IsEnabled = false;
            }

            bool Current(CancellationTokenSource job) => desk.taskPanel == this && !desk.disposed && desk.taskJob == job;

            CancellationTokenSource StartJob()
            {
                var job = desk.taskJob = new CancellationTokenSource();
                HideChoice();
                inputs.IsEnabled = results.IsEnabled = gallery.IsEnabled = false;
                saveTask.Visibility = saveSelection.Visibility = toggleSelection.Visibility = collect.Visibility = Visibility.Collapsed;
                apply.Visibility = storage.Visibility = show.Visibility = review.Visibility = Visibility.Collapsed;
                stop.Visibility = Visibility.Visible;
                stop.IsEnabled = true;
                desk.Refresh();
                return job;
            }

            void EndJob(CancellationTokenSource job)
            {
                if (desk.taskJob == job) desk.taskJob = null;
                inputs.IsEnabled = results.IsEnabled = gallery.IsEnabled = true;
                stop.Visibility = Visibility.Collapsed;
                desk.Refresh();
            }

            async void Run(bool write)
            {
                if (!desk.CanSwitch || request == null || write && (plan == null ||
                    !ReferenceEquals(plan.ApprovedRule, ActiveRule))) return;
                var rule = ActiveRule;
                if (reports != null && rule == null) return;
                using var job = StartJob();
                var progress = new Progress<string>(text => { if (Current(job) && !job.IsCancellationRequested) status.Text = text; });
                status.Text = cleanup ? "Checking selected files…" : write ? "Verifying files…" : "Scanning local files…";
                detail.Text = cleanup ? "Stop prevents further removals." : write ? "Stop keeps completed files." : "No files changed.";
                try
                {
                    var task = request.WithFolders(from.Text, to.Text);
                    if (rule != null) task = task.RequireColumns(rule.Columns);
                    if (cleanup) await Task.Run(() => plan.RemoveSelected(job.Token));
                    else if (write) await Task.Run(() => plan.Apply(progress, job.Token));
                    else
                    {
                        var scan = await Task.Run(() => request.FromSearch
                            ? (lastSearch ?? throw new InvalidDataException()).Follow(task, job.Token)
                            : ReplayFilePlan.Preview(task, progress, job.Token));
                        if (rule != null) await scan.RestrictAsync(rule, job.Token);
                        job.Token.ThrowIfCancellationRequested();
                        if (!Current(job)) return;
                        plan = scan;
                    }
                    if (!Current(job)) return;
                    Render(write);
                    if (!cleanup && (write && plan.Verified > 0 && plan.Failed == 0 && !plan.Stopped ||
                         !write && !task.Writes && plan.Files.Count > 0) && !plan.Partial)
                    {
                        Remember(plan.AppliedSelection == null ? task : plan.Template, plan.ApprovedRule);
                        if (task.Intent == ReplayIntent.Find)
                        {
                            lastSearch = plan;
                            collect.Content = $"Copy {plan.Files.Count} to…";
                            collect.Visibility = Visibility.Visible;
                        }
                    }
                    if (plan.Template is ReplayRequest recipe)
                    {
                        ShowSaveTask(recipe);
                        if (plan.SuggestedSelection is ReplaySelection suggestion)
                        {
                            saveSelection.Content = $"Save {suggestion.Label}…";
                            saveSelection.ToolTip = "Apply this limit to fresh results " + suggestion.Explanation + ". No file names are saved.";
                            saveSelection.Visibility = Visibility.Visible;
                            detail.Text = $"Your selection matches the {suggestion.Label}. Save this rule for the next preview?";
                        }
                    }
                    if (write && !cleanup && !job.IsCancellationRequested) LearnChoice();
                }
                catch (Exception e)
                {
                    if (!Current(job)) return;
                    bool removing = cleanup;
                    Invalidate();
                    status.Text = e is OperationCanceledException ? "Stopped" : "Could not finish";
                    if (e is ReplaySelection.Unclear) { detail.Text = e.Message; return; }
                    detail.Text = removing ? "Measure the cache again to see the current files." :
                        write ? "Check both folders before trying again." :
                        rule != null ? "Choose an accessible folder with up to 12 reports and a different destination." :
                        "Choose existing local folders on fixed drives. The source and destination must differ.";
                }
                finally { EndJob(job); }
            }

            void ShowSaveTask(ReplayRequest recipe)
            {
                var limit = recipe.Selection;
                saveTask.Content = limit != null ? $"Save {limit.Label}…" :
                    plan.SuggestedSelection == null ? "Save task…" : "Save all matches…";
                string scope = limit != null ? $"Apply the {limit.Label} rule to fresh results." : "Use all matches in the next preview.";
                saveTask.ToolTip = scope + (recipe.RequiredColumns == null
                    ? " No file names or custom paths are saved."
                    : " Keep the column checks. Supply one local reference on the other PC.");
                saveTask.Visibility = Visibility.Visible;
            }

            void Render(bool written)
            {
                bool selectable = (plan.Request.Writes || cleanup) && !written;
                status.Text = written ? $"{(plan.Stopped ? "Stopped   ·   " : "")}{plan.Verified} verified   ·   {plan.Failed} unverified" :
                    $"{(plan.Partial ? "First " : "")}{plan.Found:N0} {(plan.Found == 1 ? "file" : "files")}   ·   {ReplayFilePlan.Size(plan.Bytes)}";
                detail.Text = (plan.Partial ? "Partial scan. Narrow the folder to see more. " : "") +
                    (plan.Request.Selection == null && plan.Found > plan.Files.Count ? $"Showing the largest {plan.Files.Count}. " : "") +
                    (written ? "Preview again to use the current files." : selectable ? "Existing files are never replaced." :
                    plan.Request.Intent == ReplayIntent.Measure ? "Review cleanup in Windows Storage. Nothing was deleted." :
                    plan.Partial ? "Select a file to see its folder." :
                    plan.Files.Count == 0 ? $"No {plan.Request.Extension} files to select. Try another folder or file type." :
                    "Select a file or ask “Copy them to Desktop”.");
                if (!written && request.FromSearch) detail.Text = "Only files from your previous search. Existing files are kept.";
                if (plan.Skipped > 0) detail.Text = $"Skipped {plan.Skipped:N0} inaccessible or excluded items. " + detail.Text;
                if (!written && plan.Request.Selection is ReplaySelection selection)
                {
                    status.Text = $"{plan.Files.Count} of {plan.Found:N0} files   ·   {ReplayFilePlan.Size(plan.Files.Sum(f => f.Bytes))}";
                    detail.Text = $"Ranked {selection.Explanation}. " + detail.Text;
                }
                if (!written && plan.ApprovedRule != null)
                    detail.Text = $"{plan.Files.Count(f => f.Available)} eligible after checks. " + detail.Text;
                if (cleanup)
                {
                    status.Text = written ? $"{(plan.Stopped ? "Stopped   ·   " : "")}{plan.Verified} removed   ·   {plan.Failed} unconfirmed" :
                        $"Review {plan.Stale.Count} old {plan.CacheExtension} files";
                    detail.Text = written ? "Preview again to measure the remaining files." :
                        "File dates are over 14 days old. Selected files will be deleted permanently. Preview again to cancel.";
                }
                if (!written && !cleanup) OfferChoice();
                results.ItemsSource = null;
                var row = new FrameworkElementFactory(selectable ? typeof(CheckBox) : typeof(TextBlock));
                row.SetBinding(selectable ? ContentControl.ContentProperty : TextBlock.TextProperty, new Binding("Summary"));
                row.SetBinding(ToolTipProperty, new Binding("Hint"));
                if (studyCopies.Visibility == Visibility.Visible)
                    row.SetValue(ToolTipService.InitialShowDelayProperty, 1200);
                row.SetResourceReference(ForegroundProperty, "Text");
                if (selectable)
                {
                    row.SetBinding(IsEnabledProperty, new Binding("Available"));
                    row.SetBinding(System.Windows.Controls.Primitives.ToggleButton.IsCheckedProperty,
                        new Binding("Selected") { Mode = BindingMode.TwoWay, UpdateSourceTrigger = UpdateSourceTrigger.PropertyChanged });
                    row.AddHandler(CheckBox.ClickEvent, new RoutedEventHandler((_, _) => { HideChoice(); UpdateSelection(); }));
                }
                results.ItemTemplate = new DataTemplate { VisualTree = row };
                var displayed = cleanup ? plan.Stale : plan.Files;
                results.ItemsSource = displayed;
                results.Visibility = displayed.Count == 0 ? Visibility.Collapsed : Visibility.Visible;
                if (selectable)
                {
                    apply.Visibility = Visibility.Visible;
                    if (!cleanup && plan.Files.Count(f => f.Available) > 1) toggleSelection.Visibility = Visibility.Visible;
                    UpdateSelection();
                }
                else if (plan.Request.Intent == ReplayIntent.Measure)
                {
                    if (!cleanup && plan.Stale.Count > 0)
                    {
                        review.Content = $"Review {plan.Stale.Count} old {plan.CacheExtension}";
                        review.Visibility = Visibility.Visible;
                    }
                    storage.Visibility = Visibility.Visible;
                }
                else if (plan.Files.Count > 0)
                {
                    show.Visibility = Visibility.Visible;
                    results.SelectedItem = plan.Files.FirstOrDefault(f => f.Location != null) ?? plan.Files[0];
                }
            }

            void UpdateSelection()
            {
                var chosen = (cleanup ? plan.Stale : plan.Files).Where(f => f.Available && f.Selected).ToArray();
                long total = chosen.Sum(f => f.Bytes);
                bool enough = plan.Request.Intent != ReplayIntent.Copy || total <= plan.Free;
                toggleSelection.Content = chosen.Length == 0 ? "Select all" : "Clear selection";
                apply.Content = enough ? $"{plan.Request.Intent} {chosen.Length:N0}   ·   {ReplayFilePlan.Size(total)}" :
                    $"Need {ReplayFilePlan.Size(total)}   ·   {ReplayFilePlan.Size(plan.Free)} free";
                apply.IsEnabled = chosen.Length > 0 && enough;
                if (cleanup) apply.Content = chosen.Length == 0 ? "Choose files to remove" :
                    $"Delete {chosen.Length} permanently   ·   {ReplayFilePlan.Size(total)}";
            }
        }
    }
}
