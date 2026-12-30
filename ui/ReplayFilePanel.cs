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
        CancellationTokenSource fileJob;
        Button readExample, compareFiles, forgetExample, cancelFiles;
        ComboBox fileRule;
        TextBlock fileStatus, fileDetails;
        const int FileLimit = ReplayFileLesson.FileLimit;

        FrameworkElement FilePanel()
        {
            var body = new StackPanel { Margin = new Thickness(12) };
            fileRule = Picker("What should match?", "Exact file", "CSV / TSV columns", "CSV / TSV data");
            fileRule.SelectedIndex = 0;
            fileRule.Width = 172;
            fileRule.Margin = new Thickness(0, 0, 8, 3);
            readExample = Button("Use example…", () => OpenFiles(true));
            compareFiles = Button("Check exports…", () => OpenFiles(false), true);
            forgetExample = Button("Forget", () => ForgetFiles());
            cancelFiles = Button("Stop check", CancelFiles);
            var actions = new WrapPanel();
            foreach (var b in new FrameworkElement[] { fileRule, readExample, compareFiles, forgetExample, cancelFiles })
                actions.Children.Add(b);
            body.Children.Add(actions);
            fileStatus = Detail("");
            AutomationProperties.SetLiveSetting(fileStatus, AutomationLiveSetting.Polite);
            fileStatus.SetResourceReference(TextBlock.ForegroundProperty, "Accent2");
            Space(body, fileStatus, 6);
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
            _ => ReplayFileLessonMode.ExactBytes
        };
        bool Table => ComparisonMode != ReplayFileLessonMode.ExactBytes;

        void RefreshFiles()
        {
            bool idle = !Busy && fileJob == null && !choosingOutput && !disposed;
            fileRule.IsEnabled = readExample.IsEnabled = idle;
            compareFiles.IsEnabled = forgetExample.IsEnabled = idle && reference != null;
            cancelFiles.Visibility = fileJob == null ? Visibility.Collapsed : Visibility.Visible;
            readExample.Content = reference == null ? "Use example…" : "Replace example…";
        }

        void ForgetFiles()
        {
            CancelFiles();
            reference = null;
            if (fileStatus == null) return;
            fileStatus.Text = "Choose one correct export, then check files from any app.";
            fileDetails.Text = ComparisonMode switch
            {
                ReplayFileLessonMode.Columns => "Match names and column order in UTF-8 CSV or TSV. The data can change.",
                ReplayFileLessonMode.TableData => "Match all columns, values and row order across UTF-8 CSV and TSV files. Keep leading zeros.",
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
                _ => "Exact match"
            },
            ReplayFileLessonResult.Mismatch => result.Detail,
            ReplayFileLessonResult.Refused => "Choose a separate, valid local file",
            _ => "Could not verify a stable file"
        };

        async void OpenFiles(bool learn)
        {
            if (Busy || fileJob != null || disposed || panel == null || choosingOutput || (!learn && reference == null)) return;
            PausePreview();
            using var job = fileJob = new CancellationTokenSource();
            var local = panel;
            var mode = ComparisonMode;
            try
            {
                Refresh();
                var picker = new Microsoft.Win32.OpenFileDialog
                {
                    Title = learn ? "Choose one correct export" : $"Choose up to {FileLimit} other exports",
                    Multiselect = !learn, CheckFileExists = true, CheckPathExists = true,
                    RestoreDirectory = true, DereferenceLinks = false, AddExtension = false,
                    Filter = Table ? "UTF-8 tables (*.csv, *.tsv)|*.csv;*.tsv" : "All files (*.*)|*.*"
                };
                if (picker.ShowDialog(local) != true || fileJob != job) return;
                var files = picker.FileNames;
                if (files.Length < 1 || files.Length > (learn ? 1 : FileLimit))
                { fileStatus.Text = $"Choose up to {FileLimit} files."; return; }
                fileDetails.Text = "";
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
                int matches = 0, different = 0;
                for (int i = 0; i < files.Length; i++)
                {
                    fileStatus.Text = $"Checking exports  ·  {i} of {files.Length} reviewed…";
                    var result = await checks[i];
                    if (fileJob != job) return;
                    if (result.State == ReplayFileLessonResult.Confirmed) matches++;
                    if (result.State == ReplayFileLessonResult.Mismatch) different++;
                    // Selected names are local display only. Do not retain them in activity, history or the lesson.
                    fileDetails.Text += (i == 0 ? "" : "\n") + Path.GetFileName(files[i]) + "  ·  " + FileVerdict(result);
                }
                fileStatus.Text = $"{matches} matched  ·  {different} different  ·  {files.Length - matches - different} unresolved";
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
