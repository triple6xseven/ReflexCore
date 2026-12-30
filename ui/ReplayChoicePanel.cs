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
            Button forget, useChoice, studyCopies;
            readonly Button reuseCheck;
            ReplayChoiceStore choiceStore;
            ReplayChoiceMemory memory = new();
            ReplayChoiceOffer offer;
            bool showingChoice;

            void AddChoiceControls(StackPanel parent)
            {
                studyCopies = desk.Button("Learn from copies…", ToggleStudy);
                studyCopies.ToolTip = "Choose or drop the folder where you copied some of these files. " +
                    "Replay compares matching names and contents without writing to either folder.";
                studyCopies.Visibility = Visibility.Collapsed;
                AcceptDrop(studyCopies, StudyCopies, "Drop one folder containing your selection.");
                var browse = desk.Button("Browse…", () =>
                {
                    if (!desk.CanSwitch) return;
                    string folder = ChooseFolder("Choose the folder containing your copies", false);
                    if (folder != null) copiesFolder.Text = folder;
                });
                AutomationProperties.SetName(browse, "Browse for existing copies");
                compareCopies.Children.Add(Detail("Choose your folder of copies. Only files with original names and matching contents count."));
                Space(compareCopies, Row(copiesFolder, browse, desk.Button("Learn", () => StudyCopies(copiesFolder.Text), true)), 5);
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
                    (memory.ReportColumns == null ? "" : "   ·   1 report check");
                forget.Visibility = count > 0 || memory.ReportColumns != null ? Visibility.Visible : Visibility.Collapsed;
                learn.ToolTip = "Learn selections and column roles from verified copies and checked exports. " +
                    "Only groups, private batch tags, counts and rules stay on this PC. Switch off to forget." +
                    memory.Summary();
                AutomationProperties.SetHelpText(learn, (string)learn.ToolTip);
                UpdateRule();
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
                if (enabled && plan != null && !cleanup)
                {
                    OfferChoice();
                    results.Items.Refresh();
                }
                detail.Text = clearing ? (enabled ? "Examples cleared." : "Learning off. Examples cleared.") +
                    " The current task and selection are unchanged." :
                    "Copy a selection, or use Find and choose Learn from copies to show an existing selection.";
            }

            internal string LearnExports(params ReplayFileCheck[] results)
            {
                var next = memory.LearnExports(results);
                if (next == null) return "";
                return SaveMemory(next) ? "\nColumn roles saved for Tasks. Use Reuse check with one new reference." :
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
                var required = memory.ReuseCheck(request);
                if (required == null) return;
                Invalidate();
                ClearRepeat();
                request = required;
                reports = new ReportReview();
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
                if (offer == null) return;
                useChoice.Content = "Use " + offer.Rule.Code;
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
                useChoice.Content = showingChoice ? "Undo suggestion" : "Use " + offer.Rule.Code;
                whyChoice.Text = showingChoice ? search ? "Copy them and Save task use only this selection." :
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
                    saveTask.Content = showingChoice ? $"Save {offer.Rule.Code}…" : "Save task…";
                    saveTask.Visibility = Visibility.Visible;
                    return;
                }
                plan.UseChoice(showingChoice ? offer : null);
                results.Items.Refresh();
                UpdateSelection();
                if (showingChoice) results.ScrollIntoView(plan.Files.First(offer.Includes));
            }

            void CloseStudy()
            {
                copiesFolder.Clear();
                compareCopies.Visibility = Visibility.Collapsed;
                studyCopies.Content = "Learn from copies…";
            }

            void ToggleStudy()
            {
                if (!desk.CanSwitch || plan == null || !memory.CanStudy(plan)) return;
                if (compareCopies.Visibility == Visibility.Visible) { CloseStudy(); return; }
                studyCopies.Content = "Cancel lesson";
                compareCopies.Visibility = Visibility.Visible;
                copiesFolder.Dispatcher.BeginInvoke(System.Windows.Threading.DispatcherPriority.Loaded, new Action(() =>
                {
                    if (copiesFolder.IsVisible && desk.panel?.IsActive == true && desk.CanSwitch) copiesFolder.Focus();
                }));
            }

            async void StudyCopies(string folder)
            {
                if (!desk.CanSwitch || plan == null || !memory.CanStudy(plan)) return;
                if (string.IsNullOrWhiteSpace(folder)) { copiesFolder.Focus(); return; }
                var source = plan;
                var previous = memory;
                using var job = StartJob();
                status.Text = "Comparing your copies…";
                detail.Text = "Checking names and file contents. Neither folder will change.";
                try
                {
                    var lesson = await Task.Run(() => previous.Study(source, folder, job.Token), job.Token);
                    if (!Current(job) || source != plan || memory != previous) return;
                    job.Token.ThrowIfCancellationRequested();
                    if (lesson.Learned != null && !SaveMemory(lesson.Learned)) return;
                    var rule = memory.LocalRule(plan);
                    detail.Text = $"{lesson.Count} matching copies. " + (rule == null ?
                        "No single rule fits yet. Show another example from a different set." :
                        $"The pattern is {rule.Code}. Try another folder or file type.");
                }
                catch (Exception e)
                {
                    if (!Current(job) || source != plan) return;
                    detail.Text = job.IsCancellationRequested ? "Stopped. No new example saved." :
                        e is ReplaySelection.Unclear ? e.Message :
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
                    detail.Text = $"Verified the {plan.AppliedSelection.Code}. Repeat will preview the same limit on fresh files.";
                    return;
                }
                if (next == null)
                {
                    if (check != null)
                        detail.Text = "Column roles remembered. Reuse check with one new reference on another CSV or TSV.";
                    return;
                }
                var rule = next.LocalRule(plan);
                detail.Text = rule != null ? $"Learned {rule.Code} for similar files. You still confirm every copy." :
                    plan.Demonstration == ReplaySelection.Match.Both ?
                        "Both newest and largest fit. Another example can distinguish them." :
                        "No consistent pattern yet. Suggestions for similar files are paused.";
            }
        }
    }
}
