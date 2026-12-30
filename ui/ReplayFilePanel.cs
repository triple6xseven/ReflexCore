using System;
using System.IO;
using System.Threading;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    sealed partial class ReplayDesk
    {
        ReplayFileLesson reference;
        ReplayFileLesson.Proposal fileProposal;
        CancellationTokenSource fileJob;
        Button readExample, compareFiles, comparePlayback, forgetExample, cancelFiles, useRule;
        bool showingPlaybackFile;
        ReplayFileLesson.PlaybackExamples playbackExamples = new();
        ComboBox fileRule;
        TextBlock fileStatus, fileDetails, ruleSummary;
        const int FileLimit = ReplayFileLesson.FileLimit;

        FrameworkElement FilePanel()
        {
            var body = new StackPanel { Margin = new Thickness(12) };
            fileRule = Picker("What should match?", "Exact file", "CSV / TSV columns", "CSV / TSV data", "Stable columns");
            fileRule.SelectedIndex = 0;
            fileRule.Width = 172;
            fileRule.Margin = new Thickness(0, 0, 8, 3);
            readExample = Button("Use example…", () => OpenFiles(true));
            compareFiles = Button("Check exports…", () => OpenFiles(false), true);
            comparePlayback = Button("Check last playback file", UsePlaybackFile);
            forgetExample = Button("Forget", () => ForgetFiles());
            cancelFiles = Button("Stop check", CancelFiles);
            useRule = Button("Use rule", ApproveRule, true);
            var actions = new WrapPanel();
            foreach (var b in new FrameworkElement[] { fileRule, readExample, compareFiles, comparePlayback, forgetExample, cancelFiles })
                actions.Children.Add(b);
            body.Children.Add(actions);
            fileStatus = Detail("");
            AutomationProperties.SetLiveSetting(fileStatus, AutomationLiveSetting.Polite);
            fileStatus.SetResourceReference(TextBlock.ForegroundProperty, "Accent2");
            Space(body, fileStatus, 6);
            ruleSummary = Detail("");
            AutomationProperties.SetLiveSetting(ruleSummary, AutomationLiveSetting.Polite);
            Space(body, ruleSummary, 4);
            useRule.HorizontalAlignment = HorizontalAlignment.Left;
            Space(body, useRule, 6);
            fileDetails = Detail("", 12);
            Space(body, fileDetails, 4);
            Space(body, Detail("Read only  ·  Local files up to 4 MiB each. Closing Replay clears the example.", 12), 6);
            fileRule.SelectionChanged += (_, _) => ForgetFiles();
            ForgetFiles();
            var card = new Expander { Header = "Compare exports  ·  Files, columns or table data", Content = body };
            card.SetResourceReference(ForegroundProperty, "Text");
            return card;
        }

        ReplayFileLessonMode ComparisonMode => fileRule.SelectedIndex switch
        {
            1 => ReplayFileLessonMode.Columns,
            2 => ReplayFileLessonMode.TableData,
            3 => ReplayFileLessonMode.StableColumns,
            _ => ReplayFileLessonMode.ExactBytes
        };
        bool Table => ComparisonMode != ReplayFileLessonMode.ExactBytes;
        bool FromExamples => ComparisonMode == ReplayFileLessonMode.StableColumns;

        void RefreshFiles()
        {
            bool idle = !Busy && fileJob == null && !choosingOutput && !disposed;
            fileRule.IsEnabled = readExample.IsEnabled = idle;
            compareFiles.IsEnabled = idle && reference != null;
            bool teach = reference == null && FromExamples && fileProposal == null;
            bool usable = lastPlaybackFile != null && (!Table || ReplayTableShape.Delimiter(lastPlaybackFile.ComparisonPath) != '\0');
            comparePlayback.Visibility = usable && (reference != null || teach) ? Visibility.Visible : Visibility.Collapsed;
            comparePlayback.IsEnabled = idle && usable && !playbackExamples.Contains(lastPlaybackFile);
            comparePlayback.Content = teach ? "Add as correct example" : "Check last playback file";
            comparePlayback.ToolTip = teach
                ? "Review this report yourself first. Add its fingerprints as one correct example for this session."
                : "Compare the file observed by Play + check. No replay or input.";
            forgetExample.IsEnabled = idle && (reference != null || fileProposal != null || playbackExamples.Count != 0);
            cancelFiles.Visibility = fileJob == null ? Visibility.Collapsed : Visibility.Visible;
            readExample.Content = FromExamples ? "Choose 3 files…" : reference == null ? "Use example…" : "Replace example…";
            ruleSummary.Text = fileProposal?.Description ?? reference?.Description ?? "";
            if (playbackExamples.Count is 1 or 2)
                ruleSummary.Text = $"Playback examples  ·  {playbackExamples.Count}/3  ·  Add another correct result or choose three files to start over.";
            ruleSummary.Visibility = ruleSummary.Text.Length == 0 ? Visibility.Collapsed : Visibility.Visible;
            useRule.Visibility = fileProposal == null ? Visibility.Collapsed : Visibility.Visible;
            useRule.IsEnabled = idle && fileProposal != null;
        }

        void ApproveRule()
        {
            if (fileProposal == null || !FromExamples || fileJob != null || Busy || disposed || panel == null) return;
            reference = fileProposal.Approve();
            if (playbackExamples.Count != 0)
            {
                if (playbackExamples.Contains(lastPlaybackFile)) lastPlaybackFile = null;
                playbackExamples = new();
            }
            fileProposal = null;
            fileStatus.Text = "Rule in use. Check other reports with Check exports.";
            fileDetails.Text = "The three examples cannot be used as checks.";
            RefreshFiles();
            compareFiles.Focus();
        }

        void ForgetFiles()
        {
            CancelFiles();
            showingPlaybackFile = false;
            playbackExamples = new();
            taskPanel?.ForgetCheck(reference);
            reference = null;
            fileProposal = null;
            if (fileStatus == null) return;
            fileStatus.Text = FromExamples ? "Choose three correct CSV or TSV reports, then review the proposed rule."
                : "Choose one correct export, then check files from any app.";
            fileDetails.Text = ComparisonMode switch
            {
                ReplayFileLessonMode.Columns => "Match names and column order in UTF-8 CSV or TSV. The data can change.",
                ReplayFileLessonMode.TableData => "Match all columns, values and row order across UTF-8 CSV and TSV files. Keep leading zeros.",
                ReplayFileLessonMode.StableColumns => "Use the same rows and headers. For example, keep the same items in order and vary the prices in all three files.",
                _ => "Compare the complete contents, even if file names differ."
            };
            RefreshFiles();
        }

        void CancelFiles()
        {
            var active = fileJob;
            if (active == null) return;
            fileJob = null;
            active.Cancel();
            if (panel == null) return;
            fileStatus.Text = "Stopped. Unfinished checks have no result.";
            Refresh();
        }

        string FileVerdict(ReplayFileCheck result) => result.State switch
        {
            ReplayFileLessonResult.Confirmed => ComparisonMode switch
            {
                ReplayFileLessonMode.Columns => "Columns match",
                ReplayFileLessonMode.TableData => "Columns and data match",
                ReplayFileLessonMode.StableColumns => "Follows rule",
                _ => "Exact match"
            },
            ReplayFileLessonResult.Mismatch => result.Detail,
            ReplayFileLessonResult.Refused => "Choose a separate, valid local file",
            _ => result.Detail ?? "Could not verify a stable file"
        };

        void ClearLastPlaybackFile()
        {
            lastPlaybackFile = null;
            if (!showingPlaybackFile) return;
            showingPlaybackFile = false;
            fileStatus.Text = "Check exports against the current rule.";
            fileDetails.Text = "";
        }

        void UsePlaybackFile() => OpenFiles(reference == null, true);

        async void OpenFiles(bool learn, bool playback = false)
        {
            if (Busy || fileJob != null || disposed || panel == null || choosingOutput || (!learn && reference == null)) return;
            if (playback && (lastPlaybackFile == null || learn && (!FromExamples || fileProposal != null))) return;
            PausePreview();
            using var job = fileJob = new CancellationTokenSource();
            var local = panel;
            var mode = ComparisonMode;
            try
            {
                Refresh();
                if (playback)
                {
                    var observed = lastPlaybackFile;
                    fileDetails.Text = "";
                    fileStatus.Text = "Checking the file observed during playback…";
                    if (learn)
                    {
                        var series = await playbackExamples.AddAsync(observed, job.Token);
                        if (fileJob != job || observed != lastPlaybackFile) return;
                        playbackExamples = series;
                        fileProposal = series.Review;
                        fileStatus.Text = fileProposal == null ? "Example saved until you close Replay." : "Review the proposed rule before using it.";
                        fileDetails.Text = fileProposal == null ? "Use Play + check with a different report." :
                            "Columns start at 1. Numeric checks cover format only. They place no limit on the amount.";
                        return;
                    }
                    var check = await reference.CheckPlaybackAsync(observed, job.Token);
                    if (fileJob != job || observed != lastPlaybackFile) return;
                    showingPlaybackFile = true;
                    fileStatus.Text = "Last playback file  ·  " + FileVerdict(check);
                    fileDetails.Text = "Separate file comparison. The original screen and byte checks are unchanged.";
                    if (!job.IsCancellationRequested && taskPanel != null)
                        fileDetails.Text += taskPanel.LearnExports(check);
                    return;
                }
                int required = FromExamples ? 3 : 1;
                var picker = new Microsoft.Win32.OpenFileDialog
                {
                    Title = !learn ? $"Choose up to {FileLimit} other exports" :
                        FromExamples ? "Choose three correct CSV or TSV reports" : "Choose one correct export",
                    Multiselect = !learn || FromExamples, CheckFileExists = true, CheckPathExists = true,
                    RestoreDirectory = true, DereferenceLinks = false, AddExtension = false,
                    Filter = Table ? "UTF-8 tables (*.csv, *.tsv)|*.csv;*.tsv" : "All files (*.*)|*.*"
                };
                if (picker.ShowDialog(local) != true || fileJob != job) return;
                showingPlaybackFile = false;
                var files = picker.FileNames;
                // Once a new selection is submitted, a failed or stopped read
                // must never leave the old rule available under the new status.
                if (learn && FromExamples)
                {
                    playbackExamples = new();
                    taskPanel?.ForgetCheck(reference);
                    reference = null;
                    fileProposal = null;
                    fileDetails.Text = "";
                    RefreshFiles();
                }
                if (learn && files.Length != required)
                { fileStatus.Text = FromExamples ? "Select exactly three files together." : "Select one file."; return; }
                if (files.Length is < 1 or > FileLimit)
                { fileStatus.Text = $"Choose up to {FileLimit} files."; return; }
                fileDetails.Text = "";
                if (learn && FromExamples)
                {
                    fileStatus.Text = "Checking three examples for consistent changes…";
                    var draft = await ReplayFileLesson.ProposeAsync(files, job.Token);
                    if (fileJob != job) return;
                    fileProposal = draft;
                    fileStatus.Text = "Review the rule before checking new reports.";
                    fileDetails.Text = "Columns start at 1. Numeric checks cover format only. They place no limit on the amount.";
                    return;
                }
                if (learn)
                {
                    fileStatus.Text = "Checking that the example is stable…";
                    var sample = await ReplayFileLesson.LearnAsync(files[0], mode, job.Token);
                    if (fileJob != job) return;
                    reference = sample;
                    fileStatus.Text = mode switch
                    {
                        ReplayFileLessonMode.Columns => "Columns remembered. Values can change.",
                        ReplayFileLessonMode.TableData => "Table fingerprint ready. All values must match.",
                        _ => "Exact file fingerprint ready."
                    };
                    fileDetails.Text = "Choose separate files with Check exports. The example stays in this panel.";
                    return;
                }
                var checks = reference.StartChecks(files, job.Token);
                var exports = new ReplayFileCheck[checks.Length];
                int matches = 0, different = 0;
                for (int i = 0; i < files.Length; i++)
                {
                    fileStatus.Text = $"Checking exports  ·  {i} of {files.Length} reviewed…";
                    var result = exports[i] = await checks[i];
                    if (fileJob != job) return;
                    if (result.State == ReplayFileLessonResult.Confirmed) matches++;
                    if (result.State == ReplayFileLessonResult.Mismatch) different++;
                    // Selected names are local display only. Do not retain them in activity, history or the lesson.
                    fileDetails.Text += (i == 0 ? "" : "\n") + Path.GetFileName(files[i]) + "  ·  " + FileVerdict(result);
                }
                fileStatus.Text = $"{matches} matched  ·  {different} different  ·  {files.Length - matches - different} unresolved";
                if (!job.IsCancellationRequested && taskPanel != null)
                    fileDetails.Text += taskPanel.LearnExports(exports);
            }
            catch (InvalidDataException ex) when (learn && FromExamples)
            {
                if (fileJob != job) return;
                fileStatus.Text = ex.Message;
                fileDetails.Text = playback ? "Earlier examples are unchanged. Use Forget to start over." : "Choose three reports to try again.";
            }
            catch (Exception)
            {
                if (fileJob == job)
                    fileStatus.Text = (Table ? "Choose a stable UTF-8 CSV or TSV with unique headers and complete rows." : "Choose a stable, nonempty local file.") +
                        (reference == null ? "" : " Previous example kept.");
            }
            finally
            {
                if (fileJob == job) { fileJob = null; Refresh(); }
            }
        }
    }
}
