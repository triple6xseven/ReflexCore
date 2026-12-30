using System;
using System.IO;
using System.Linq;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Input;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    sealed partial class ReplayDesk
    {
        sealed partial class TaskPanel
        {
            readonly CheckBox learn = new() { Content = "Learn from my choices", VerticalAlignment = VerticalAlignment.Center };
            readonly WrapPanel choiceRow = new() { Visibility = Visibility.Collapsed };
            readonly TextBlock whyChoice = Detail("");
            readonly TextBox copiesFolder = Input("Folder of existing copies");
            readonly StackPanel compareCopies = new() { Visibility = Visibility.Collapsed };
            readonly TextBlock lessonHint = Detail("");
            readonly StackPanel folderOption = new();
            Button forget, useChoice, studyCopies;
            Button originals, teachMarked;
            const string TeachSelection = "Teach selection…";
            const string SavedColumns = "Column roles saved. Use Reuse check in Tasks or Compare exports with one new reference.";
            readonly Button reuseCheck;
            ReplayChoiceStore choiceStore;
            ReplayChoiceMemory memory = new();
            internal string[] RememberedColumns => memory.SavedChecks;
            ReplayChoiceOffer offer;
            bool showingChoice;

            void AddChoiceControls(StackPanel parent)
            {
                studyCopies = desk.Button(TeachSelection, ToggleStudy);
                studyCopies.ToolTip = "Drop the originals you would keep, or the folder containing your copies. No files change.";
                studyCopies.Visibility = Visibility.Collapsed;
                AcceptFiles(studyCopies, paths =>
                {
                    if (paths.Length == 1 && plan?.CanCompareCopies == true &&
                        !plan.Files.Any(f => string.Equals(f.Path, paths[0], StringComparison.OrdinalIgnoreCase)))
                        StudyCopies(paths[0]);
                    else StudyOriginals(paths);
                }, "Drop original files from this search or a folder of copies.");
                originals = desk.Button("Choose originals…", ChooseOriginals);
                AcceptFiles(originals, StudyOriginals, "Drop the originals you would keep from this search.");
                teachMarked = desk.Button("Teach", () =>
                    StudyOriginals(results.SelectedItems.Cast<ReplayFilePlan.Entry>().Select(f => f.Path).ToArray()), true);
                results.SelectionChanged += (_, _) => UpdateLessonSize();
                teachMarked.ToolTip = "Replay compares the modification times and sizes of your choices with the other results.";
                compareCopies.Children.Add(Row(lessonHint, teachMarked, originals));
                var browse = desk.Button("Browse…", () =>
                {
                    if (!desk.CanSwitch) return;
                    string folder = ChooseFolder("Choose the folder containing your copies", false);
                    if (folder != null) copiesFolder.Text = folder;
                });
                AutomationProperties.SetName(browse, "Browse for existing copies");
                folderOption.Children.Add(Detail("Or show a folder of existing copies. Names and contents must match."));
                Space(folderOption, Row(copiesFolder, browse, desk.Button("Learn", () => StudyCopies(copiesFolder.Text))), 5);
                Space(compareCopies, folderOption, 5);
                AcceptDrop(copiesFolder, folder => copiesFolder.Text = folder, "Drop one folder containing your selection.");
                copiesFolder.PreviewKeyDown += (_, e) =>
                {
                    if (e.Key != Key.Enter) return;
                    e.Handled = true;
                    StudyCopies(copiesFolder.Text);
                };
                useChoice = desk.Button("Use suggestion", ToggleChoice);
                choiceRow.Children.Add(useChoice);
                whyChoice.VerticalAlignment = VerticalAlignment.Center;
                choiceRow.Children.Add(whyChoice);
                if (desk.choiceFolder == null) return;
                learn.SetResourceReference(ForegroundProperty, "Text");
                AutomationProperties.SetName(learn, "Learn from my choices");
                forget = desk.Button("Forget choices", () => SetLearning(true));
                Space(parent, Row(learn, forget), 6);
                choiceStore = new ReplayChoiceStore(desk.choiceFolder);
                try { memory = choiceStore.Load(); }
                catch (Exception) { DisableLearning(); return; }
                learn.Click += (_, _) => SetLearning(learn.IsChecked == true);
                ShowMemory();
            }

            void ShowMemory()
            {
                learn.IsChecked = memory.Enabled;
                int count = memory.Examples.Count;
                learn.Content = "Learn from my choices" + (count > 0 ? "   ·   " + ReplayTake.Count(count, "example") : "") +
                    (memory.CheckCount == 0 ? "" : "   ·   " + ReplayTake.Count(memory.CheckCount, "report check"));
                forget.Visibility = count > 0 || memory.ReportColumns != null ? Visibility.Visible : Visibility.Collapsed;
                learn.ToolTip = "Learn from selected originals, verified copies and checked exports. " +
                    "Only groups, private batch tags, counts and rules stay on this PC. Switch off to forget." +
                    memory.Summary();
                AutomationProperties.SetHelpText(learn, (string)learn.ToolTip);
                UpdateRule();
            }

            void RefreshPendingChecks()
            {
                // Teaching on either tab can replace a pending check on the other.
                // An approved task keeps its own reference until explicitly changed.
                var saved = memory.SavedChecks;
                if (desk.fileProposal?.AvailableIn(saved) == false) desk.ForgetFiles();
                if (reports?.Reusing != true) return;
                if (saved != null && reports.Proposal?.AvailableIn(saved) != false) return;
                // Keep requiring a check, even when every lesson was forgotten.
                reports = new ReportReview { Reusing = saved != null };
                useReports.Visibility = Visibility.Collapsed;
                NeedReports();
            }

            void DisableLearning()
            {
                HideChoice();
                learn.IsEnabled = false;
                learn.IsChecked = false;
                learn.Content = "Choice memory unavailable  ·  Reopen Replay to retry";
                learn.ToolTip = null;
                AutomationProperties.SetHelpText(learn, "");
                forget.Visibility = Visibility.Collapsed;
                memory = new ReplayChoiceMemory();
                RefreshPendingChecks();
                UpdateRule();
            }

            bool SaveMemory(ReplayChoiceMemory value)
            {
                try { choiceStore.Save(value); }
                catch (Exception)
                {
                    DisableLearning();
                    detail.Text += " Could not update local choices. Your previous memory is unchanged.";
                    return false;
                }
                memory = value;
                RefreshPendingChecks();
                ShowMemory();
                return true;
            }

            void SetLearning(bool enabled)
            {
                if (!desk.CanSwitch) { ShowMemory(); return; }
                // Forgetting examples must never expand an accepted search
                // or tick previously excluded files in an open copy.
                bool clearing = memory.Enabled;
                HideChoice();
                if (!SaveMemory(new ReplayChoiceMemory { Enabled = enabled })) return;
                if (clearing)
                {
                    // An open check can still finish, but rechecking its files must
                    // not silently recreate the lesson the user just removed.
                    desk.reference?.RetireTeaching();
                    reports?.Approved?.RetireTeaching();
                    previousCheck?.RetireTeaching();
                    plan?.ApprovedRule?.RetireTeaching();
                    string saved = "\n" + SavedColumns;
                    if (desk.fileDetails?.Text.EndsWith(saved, StringComparison.Ordinal) == true)
                        desk.fileDetails.Text = desk.fileDetails.Text.Substring(0, desk.fileDetails.Text.Length - saved.Length);
                }
                if (reports != null && reports.Approved == null)
                {
                    if (reports.Proposal != null) ReviewReports();
                    else NeedReports();
                    return;
                }
                if (enabled && plan != null && !cleanup)
                {
                    OfferChoice();
                    results.Items.Refresh();
                }
                detail.Text = clearing ? (enabled ? "Examples cleared." : "Learning off. Examples cleared.") +
                    " The current task and selection are unchanged." :
                    "Copy a selection, or use Find and choose Teach selection to show which files to keep.";
            }

            internal string LearnExports(params ReplayFileCheck[] results)
            {
                var next = memory.LearnExports(results);
                if (next == null) return "";
                return SaveMemory(next) ? "\n" + SavedColumns :
                    "\nCould not save column roles. The file check is unchanged.";
            }

            void HideChoice()
            {
                offer = null;
                showingChoice = false;
                choiceRow.Visibility = Visibility.Collapsed;
                studyCopies.Visibility = Visibility.Collapsed;
                CloseStudy();
            }

            void ReuseCheck(string[] paths)
            {
                if (!desk.CanSwitch || draft == null || reports != null || ActiveRule != null) return;
                if (memory.ChecksFor(request) == null) return;
                Invalidate();
                ClearRepeat();
                reports = new ReportReview { Reusing = true };
                UpdateRule();
                NeedReports();
                if (paths == null) ChooseReports();
                else CheckReports(paths);
            }

            void OfferChoice()
            {
                studyCopies.Visibility = memory.CanStudy(plan) ? Visibility.Visible : Visibility.Collapsed;
                if (memory.Enabled && plan.CanRank)
                {
                    bool nested = plan.Files.Any(f => !string.Equals(f.Parent, plan.Files[0].Parent, StringComparison.OrdinalIgnoreCase));
                    foreach (var f in plan.Files)
                    {
                        f.ShowParent = nested;
                        f.ShowTime = true;
                    }
                }
                if (plan.Request.Intent == ReplayIntent.Copy && plan.Files.Any(f => !f.Selected)) return;
                offer = memory.Suggest(plan);
                if (offer == null && memory.Clarify(plan) is string prompt)
                {
                    useChoice.Visibility = Visibility.Collapsed;
                    whyChoice.Text = prompt;
                    choiceRow.Visibility = Visibility.Visible;
                }
                if (offer == null) return;
                useChoice.Visibility = Visibility.Visible;
                useChoice.Content = "Use " + offer.Rule.Label;
                useChoice.ToolTip = $"Select {offer.Rule.Explanation} in this list. Review before copying.";
                whyChoice.Text = offer.Evidence + "   ·   " + ReplayTake.Count(offer.Count, "file");
                choiceRow.Visibility = Visibility.Visible;
            }

            void ToggleChoice()
            {
                if (!desk.CanSwitch || offer == null || plan == null) return;
                bool search = plan.Request.Intent == ReplayIntent.Find;
                if (offer.Owner != plan && !(showingChoice && search && plan == lastSearch)) return;
                showingChoice = !showingChoice;
                useChoice.Content = showingChoice ? "Undo suggestion" : "Use " + offer.Rule.Label;
                whyChoice.Text = showingChoice ? search ? "Copy and Save task use this selection." :
                    $"Selected {offer.Rule.Explanation}. Confirm Copy to proceed." :
                    offer.Evidence + "   ·   " + ReplayTake.Count(offer.Count, "file");
                if (search)
                {
                    CloseStudy();
                    plan = lastSearch = showingChoice ? offer.Owner.FocusSearch(offer) : offer.Owner;
                    Remember(plan.Request, null);
                    results.ItemsSource = plan.Files;
                    results.SelectedItem = plan.Files[0];
                    status.Text = $"{plan.Files.Count} of {plan.Found} files   ·   {ReplayFilePlan.Size(plan.Files.Sum(f => f.Bytes))}";
                    studyCopies.Visibility = memory.CanStudy(plan) ? Visibility.Visible : Visibility.Collapsed;
                    collect.Content = $"Copy {plan.Files.Count} to…";
                    detail.Text = showingChoice ? $"Selected {offer.Rule.Explanation}." : "All search results are shown.";
                    ShowSaveTask(plan.Request);
                    return;
                }
                plan.UseChoice(showingChoice ? offer : null);
                results.Items.Refresh();
                UpdateSelection();
                if (showingChoice) results.ScrollIntoView(plan.Files.First(offer.Includes));
            }

            void CloseStudy()
            {
                if (results.SelectionMode == SelectionMode.Multiple)
                {
                    results.UnselectAll();
                    results.SelectionMode = SelectionMode.Single;
                    if (results.Items.Count != 0) results.SelectedIndex = 0;
                    detail.Visibility = Visibility.Visible;
                    collect.Visibility = saveTask.Visibility = show.Visibility = Visibility.Visible;
                    choiceRow.IsEnabled = true;
                }
                copiesFolder.Clear();
                compareCopies.Visibility = Visibility.Collapsed;
                studyCopies.Content = TeachSelection;
            }

            void UpdateLessonSize()
            {
                if (results.SelectionMode != SelectionMode.Multiple) return;
                int count = results.SelectedItems.Count;
                teachMarked.Content = count == 0 ? "Teach" : "Teach " + count;
                teachMarked.IsEnabled = count is > 0 and <= 100 && count < results.Items.Count;
                lessonHint.Text = count == 0 ? "Select files below. Nothing will be copied." :
                    count > 100 ? "Pick at most 100 files." : count == results.Items.Count ?
                    "Leave at least one file out for comparison." : $"Teach from {count} of {results.Items.Count} results. No copies.";
            }

            void ToggleStudy()
            {
                if (!desk.CanSwitch || plan == null || !memory.CanStudy(plan)) return;
                if (compareCopies.Visibility == Visibility.Visible) { CloseStudy(); return; }
                studyCopies.Content = "Cancel lesson";
                detail.Visibility = Visibility.Collapsed;
                collect.Visibility = saveTask.Visibility = show.Visibility = Visibility.Collapsed;
                choiceRow.IsEnabled = false;
                results.UnselectAll();
                results.SelectionMode = SelectionMode.Multiple;
                UpdateLessonSize();
                folderOption.Visibility = plan.CanCompareCopies ? Visibility.Visible : Visibility.Collapsed;
                compareCopies.Visibility = Visibility.Visible;
                copiesFolder.Dispatcher.BeginInvoke(System.Windows.Threading.DispatcherPriority.Loaded, new Action(() =>
                {
                    if (originals.IsVisible && desk.panel?.IsActive == true && desk.CanSwitch)
                    {
                        if (copiesFolder.IsVisible) copiesFolder.Focus();
                        else originals.Focus();
                    }
                }));
            }

            void ChooseOriginals()
            {
                if (!desk.CanSwitch || plan == null || !memory.CanStudy(plan)) return;
                var picker = new Microsoft.Win32.OpenFileDialog
                {
                    Title = "Teach Replay which original files to keep",
                    InitialDirectory = plan.Files[0].Parent, Multiselect = true,
                    Filter = $"Search results (*{plan.Request.Extension})|*{plan.Request.Extension}",
                    CheckFileExists = true, RestoreDirectory = true, DereferenceLinks = false
                };
                try
                {
                    if (PickDialog(() => picker.ShowDialog(desk.panel) == true)) StudyOriginals(picker.FileNames);
                }
                catch (Exception) { detail.Text = "Drop the original files on Teach selection instead."; }
            }

            void StudyOriginals(string[] paths) => StudySelection(paths, null);
            void StudyCopies(string folder) => StudySelection(null, folder);

            async void StudySelection(string[] paths, string folder)
            {
                if (!desk.CanSwitch || plan == null || !memory.CanStudy(plan)) return;
                bool direct = paths != null;
                if (!direct && string.IsNullOrWhiteSpace(folder)) { copiesFolder.Focus(); return; }
                var source = plan;
                var previous = memory;
                using var job = StartJob();
                status.Text = direct ? "Checking your selection…" : "Comparing your copies…";
                detail.Text = direct ? "Checking the original file versions. No files will be copied." :
                    "Checking names and file contents. Neither folder will change.";
                try
                {
                    var lesson = await Task.Run(() => direct ? previous.StudyOriginals(source, paths, job.Token) :
                        previous.Study(source, folder, job.Token), job.Token);
                    if (!Current(job) || source != plan || memory != previous) return;
                    job.Token.ThrowIfCancellationRequested();
                    if (lesson.Learned != null && !SaveMemory(lesson.Learned)) return;
                    var rule = memory.LocalRule(plan);
                    detail.Text = (direct ? $"You showed {lesson.Count} of {source.Files.Count}. " :
                        lesson.Count == 1 ? "One matching copy. " : $"{lesson.Count} matching copies. ") +
                        (rule == null ? memory.NextExample(plan) :
                        $"Learned {rule.Label}. The full list is still shown.");
                }
                catch (Exception e)
                {
                    if (!Current(job) || source != plan) return;
                    detail.Text = job.IsCancellationRequested ? "Stopped. No new example saved." :
                        e is ReplaySelection.Unclear ? e.Message : direct ?
                        "Could not verify the displayed files. Run your search again before teaching." :
                        "Could not verify the selection. Check that the originals and copies match, then preview again.";
                }
                finally
                {
                    if (Current(job) && source == plan)
                    {
                        status.Text = $"{plan.Files.Count} files   ·   No files changed";
                        collect.Visibility = saveTask.Visibility = show.Visibility = Visibility.Visible;
                        OfferChoice();
                        results.Items.Refresh();
                    }
                    EndJob(job);
                }
            }

            void LearnChoice()
            {
                if (!memory.Enabled) return;
                // Only a locally taught check can replace the remembered roles.
                // Accepting an imported task does not make it the new default.
                var check = request.RequiredColumns == null ? memory.LearnCheck(plan) : null;
                var next = (check ?? memory).Observe(plan);
                if ((check != null || next != null) && !SaveMemory(next ?? check)) return;
                if (plan.AppliedSelection != null)
                {
                    detail.Text = $"Verified the {plan.AppliedSelection.Label}. Repeat will preview the same rule on fresh files.";
                    return;
                }
                if (next == null)
                {
                    if (check != null) detail.Text = SavedColumns;
                    return;
                }
                var rule = next.LocalRule(plan);
                detail.Text = rule != null ? $"Learned {rule.Label} for similar files. You still confirm every copy." :
                    next.NextExample(plan);
            }
        }
    }
}
